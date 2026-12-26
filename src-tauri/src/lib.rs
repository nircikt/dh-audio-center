use std::io::{Read, Write};
use std::net::TcpStream;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};
use std::sync::Mutex;
use tauri::{Manager, RunEvent, State};

mod update;

#[cfg(windows)]
use std::os::windows::process::CommandExt;
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// 后端子进程句柄：Tauri 退出时一并结束，避免留下孤儿 Python 进程。
struct Backend(Mutex<Option<Child>>);

const BACKEND_HOST: &str = "127.0.0.1";
const BACKEND_PORT: u16 = 8737;
const HEALTH_PATH: &str = "/api/status";

fn backend_healthy() -> bool {
    let addr = format!("{}:{}", BACKEND_HOST, BACKEND_PORT);
    if let Ok(mut stream) = TcpStream::connect_timeout(
        &addr.parse().unwrap_or_else(|_| "127.0.0.1:8737".parse().unwrap()),
        Duration::from_millis(300),
    ) {
        let _ = stream.set_read_timeout(Some(Duration::from_millis(500)));
        let req = format!(
            "GET {} HTTP/1.1\r\nHost: {}\r\nConnection: close\r\n\r\n",
            HEALTH_PATH, addr
        );
        if stream.write_all(req.as_bytes()).is_ok() {
            let mut resp = String::new();
            if stream.read_to_string(&mut resp).is_ok() {
                // Python http.server 默认回 HTTP/1.0，这里两种协议版本都接受。
                let head = resp.lines().next().unwrap_or("");
                let ok_status = head.starts_with("HTTP/1.1 200") || head.starts_with("HTTP/1.0 200");
                return ok_status && resp.contains("\"connected\"");
            }
        }
    }
    false
}

fn wait_backend_healthy(timeout: Duration) -> bool {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if backend_healthy() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(120));
    }
    backend_healthy()
}

fn bundled_python(res_dir: Option<&std::path::Path>) -> Option<std::path::PathBuf> {
    let dir = res_dir?;
    for candidate in [
        dir.join("resources").join("bundle").join("python").join("pythonw.exe"),
        dir.join("bundle").join("python").join("pythonw.exe"),
        dir.join("python").join("pythonw.exe"),
        dir.join("resources").join("bundle").join("python").join("python.exe"),
        dir.join("bundle").join("python").join("python.exe"),
        dir.join("python").join("python.exe"),
    ] {
        if candidate.exists() {
            return Some(candidate);
        }
    }
    None
}

fn spawn_backend(app: &tauri::AppHandle) -> Option<Child> {
    // Tauri 2 会把 resources 里的 "../app/x" 落成 <resource_dir>/app/x，
    // 也兼容扁平布局 <resource_dir>/x，两种都探测。
    let res_dir = app.path().resource_dir().ok();
    let python = bundled_python(res_dir.as_deref())
        .unwrap_or_else(|| std::path::PathBuf::from("python"));
    let candidates: Vec<std::path::PathBuf> = res_dir
        .iter()
        .flat_map(|d| [d.join("app").join("server.py"), d.join("server.py")])
        .collect();
    let dev = std::path::PathBuf::from("../app/server.py");

    let (server, workdir) = candidates
        .iter()
        .find(|p| p.exists())
        .map(|p| {
            let dir = p.parent().unwrap_or(std::path::Path::new(".")).to_path_buf();
            (p.clone(), dir)
        })
        .or_else(|| {
            if dev.exists() {
                Some((dev.clone(), std::path::PathBuf::from("../app")))
            } else {
                None
            }
        })?;

    if backend_healthy() {
        eprintln!("[dh] 端口 {} 已有健康后端，复用现有进程", BACKEND_PORT);
        return None;
    }

    // embedded Python 的 python313._pth 不把脚本自身目录加入 sys.path，
    // 这里显式用 -c + runpy 以 __main__ 启动，保证同目录的
    // vendorstore / winendpoint / endpoint_notify 可被正常导入。
    let bootstrap = "import os, runpy, sys; sys.path.insert(0, os.getcwd()); runpy.run_path('server.py', run_name='__main__')";
    // 后端 stderr 落盘，便于安装版排障（GUI 进程没有控制台）。
    let log_path = app
        .path()
        .app_data_dir()
        .unwrap_or_else(|_| workdir.clone())
        .join("backend.log");
    let log = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&log_path)
        .ok();
    let mut cmd = Command::new(&python);
    cmd.args(["-c", bootstrap])
        .current_dir(&workdir)
        .env("DH_SERVER_SOURCE", &server)
        .env("DH_DATA_DIR", app.path().app_data_dir().unwrap_or_else(|_| workdir.join("data")))
        .env("PYTHONPATH", &workdir)
        .stdout(Stdio::null());
    cmd.stderr(match log.as_ref().and_then(|f| f.try_clone().ok()) {
        Some(handle) => Stdio::from(handle),
        None => Stdio::null(),
    });
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    let mut child = cmd
        .spawn()
        .map_err(|e| {
            eprintln!("[dh] 启动后端失败: {e}（python={}）", python.display());
            e
        })
        .ok()?;

    if wait_backend_healthy(Duration::from_secs(8)) {
        Some(child)
    } else {
        let _ = child.kill();
        let _ = child.wait();
        eprintln!("[dh] 后端 8 秒内未通过 /api/status 健康检查");
        None
    }
}

#[tauri::command]
fn check_update() -> Result<update::UpdateInfo, String> {
    update::check()
}

/// 下载并静默覆盖安装；成功后本进程退出，安装器随后拉起新版本。
#[tauri::command]
fn install_update(app: tauri::AppHandle, url: Option<String>) -> Result<String, String> {
    let info = update::check()?;
    let target = url.unwrap_or_else(|| info.url.clone());
    if target.is_empty() {
        return Err("没有可用的安装包地址".into());
    }
    let path = update::download(&target, info.size)?;
    let size = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
    if std::env::var("DH_UPDATE_DRY_RUN").as_deref() == Ok("1") {
        return Ok(format!("dry-run {size} B -> {}", path.display()));
    }
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    update::spawn_installer(&path, &exe)?;
    let handle = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(500));
        handle.exit(0);
    });
    Ok(format!("安装器已启动: {} ({size} B)", path.display()))
}

#[tauri::command]
fn backend_status(state: State<'_, Backend>) -> serde_json::Value {
    let running = state
        .0
        .lock()
        .map(|g| g.as_ref().map(|c| c.id()).is_some())
        .unwrap_or(false);
    serde_json::json!({
        "running": running,
        "healthy": backend_healthy(),
        "url": format!("http://{}:{}/", BACKEND_HOST, BACKEND_PORT)
    })
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_shell::init())
        .manage(Backend(Mutex::new(None)))
        .invoke_handler(tauri::generate_handler![backend_status, check_update, install_update])
        .setup(|app| {
            if std::env::var("DH_UPDATE_TEST").is_ok() {
                let out = app
                    .path()
                    .app_data_dir()
                    .unwrap_or_else(|_| std::env::temp_dir())
                    .join("update-test.json");
                let mode = std::env::var("DH_UPDATE_TEST").unwrap_or_default();
                let payload = match update::check() {
                    Ok(info) => {
                        let mut downloaded = String::new();
                        if mode == "install" || mode == "download" {
                            match update::download(&info.url, info.size) {
                                Ok(p) => {
                                    downloaded = format!("{} B -> {}", std::fs::metadata(&p).map(|m| m.len()).unwrap_or(0), p.display());
                                    if mode == "install" {
                                        match std::env::current_exe() {
                                            Ok(exe) => match update::spawn_installer(&p, &exe) {
                                                Ok(_) => downloaded.push_str(" ; installer spawned"),
                                                Err(e) => downloaded.push_str(&format!(" ; spawn error {e}")),
                                            },
                                            Err(e) => downloaded.push_str(&format!(" ; exe error {e}")),
                                        }
                                    }
                                }
                                Err(e) => downloaded = format!("ERROR {e}"),
                            }
                        }
                        format!(
                            "{{\"mode\":\"{mode}\",\"current\":\"{}\",\"latest\":\"{}\",\"available\":{},\"asset\":\"{}\",\"size\":{},\"download\":\"{}\"}}",
                            info.current, info.latest, info.available, info.asset_name, info.size, downloaded.replace('\\', "\\\\")
                        )
                    }
                    Err(e) => format!("{{\"mode\":\"{mode}\",\"error\":\"{}\"}}", e.replace('\\', "\\\\")),
                };
                if let Some(dir) = out.parent() {
                    let _ = std::fs::create_dir_all(dir);
                }
                let _ = std::fs::write(&out, payload);
                std::process::exit(0);
            }
            let child = spawn_backend(app.handle());

            let state = app.state::<Backend>();
            if let Ok(mut slot) = state.0.lock() {
                *slot = child;
            }
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while building DH Audio Center")
        .run(|app_handle, event| {
            if let RunEvent::Exit = event {
                let state = app_handle.state::<Backend>();
                if let Ok(mut slot) = state.0.lock() {
                    if let Some(child) = slot.as_mut() {
                        let _ = child.kill();
                        let _ = child.wait();
                    }
                };
            }
        });
}
