use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use tauri::{Manager, RunEvent, State};

/// 后端子进程句柄：Tauri 退出时一并结束，避免留下孤儿 Python 进程。
struct Backend(Mutex<Option<Child>>);

const BACKEND_HOST: &str = "127.0.0.1";
const BACKEND_PORT: u16 = 8737;

fn spawn_backend(app: &tauri::AppHandle) -> Option<Child> {
    // Tauri 2 会把 resources 里的 "../app/x" 落成 <resource_dir>/app/x，
    // 也兼容扁平布局 <resource_dir>/x，两种都探测。
    let res_dir = app.path().resource_dir().ok();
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

    Command::new("python")
        .arg("server.py")
        .current_dir(&workdir)
        .env("DH_SERVER_SOURCE", &server)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| {
            eprintln!("[dh] 启动后端失败: {e}（确认 python 在 PATH 中）");
            e
        })
        .ok()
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
        "url": format!("http://{}:{}/", BACKEND_HOST, BACKEND_PORT)
    })
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_shell::init())
        .manage(Backend(Mutex::new(None)))
        .invoke_handler(tauri::generate_handler![backend_status])
        .setup(|app| {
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
                    }
                }
            }
        });
}
