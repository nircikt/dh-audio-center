mod catalog;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use tauri::{Manager, WindowEvent};

mod update;
mod runtime;
mod audio;
mod hid;
mod i18n;
mod eqapply;
mod eqwizard;
mod inspect;
mod modwrite;
mod userprofiles;

// 全部命令一律 `async` + `spawn_blocking`：tauri 的同步命令直接跑在主线程（窗口消息泵）
// 上，一次 COM 端点枚举、一次长轮询 sleep、一次 ureq 请求都会让点击 / 拖动 / 重绘排队，
// 用户看到的就是「点一下慢半拍」。丢到阻塞线程池后主线程只负责窗口消息。
#[tauri::command]
async fn check_update() -> Result<update::UpdateInfo, String> {
    tauri::async_runtime::spawn_blocking(update::check)
        .await
        .map_err(|e| format!("check_update join error: {e}"))?
}

/// 下载并静默覆盖安装；成功后本进程退出，安装器随后拉起新版本。
fn install_update_blocking(app: &tauri::AppHandle, url: Option<String>) -> Result<String, String> {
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
async fn install_update(app: tauri::AppHandle, url: Option<String>) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || install_update_blocking(&app, url))
        .await
        .map_err(|e| format!("install_update join error: {e}"))?
}

/// 当前进程是否已提权：APO 设置写在需要管理员权限的厂商存储里。
#[tauri::command]
async fn elevated() -> bool {
    tauri::async_runtime::spawn_blocking(audio::is_admin)
        .await
        .unwrap_or(false)
}

/// 以管理员身份重启自身（UAC）：ShellExecuteW("runas") 拉起新进程后本进程退出。
///
/// 0.4.4 实测坑：release 是 `panic = "abort"`，在命令线程里直接 `app.exit(0)` 会在在途
/// IPC 响应上触发 0xc0000409（BEX64 / fastfail 7）。改成命令先正常返回，再由独立线程
/// 延时 `ExitProcess(0)`：不走运行时针脚，WebView2 子进程随父进程一起结束。
#[tauri::command]
async fn relaunch_elevated(pending_gain: Option<f64>) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || -> Result<(), String> {
        if audio::is_admin() {
            return Ok(());
        }
        #[cfg(windows)]
        {
            use windows::core::HSTRING;
            use windows::Win32::UI::Shell::ShellExecuteW;
            use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
            let exe = std::env::current_exe().map_err(|e| format!("读取自身路径失败: {e}"))?;
            let verb = HSTRING::from("runas");
            let file = HSTRING::from(exe.to_string_lossy().to_string());
            // 新进程先等旧进程退出再建 WebView2（见 wait_for_previous_instance 的注释）。
            // 待写入的强度直接走命令行：localStorage 在 ExitProcess 时可能还没落盘，
            // 0.4.4 首测就是这么丢的，所以参数比 localStorage 可靠。
            let mut args = format!("--wait-pid={}", std::process::id());
            if let Some(gain) = pending_gain.filter(|v| v.is_finite()) {
                args.push_str(&format!(" --apply-gain={}", gain.clamp(0.0, 200.0)));
            }
            let params = HSTRING::from(args);
            let ret = unsafe { ShellExecuteW(None, &verb, &file, &params, None, SW_SHOWNORMAL) };
            let code = ret.0 as isize;
            if code <= 32 {
                return Err(if code == 5 {
                    "UAC 授权被取消，参数仍未写入".to_string()
                } else {
                    format!("ShellExecuteW(runas) 失败，code={code}")
                });
            }
            std::thread::spawn(|| {
                std::thread::sleep(Duration::from_millis(900));
                unsafe { windows::Win32::System::Threading::ExitProcess(0) };
            });
        }
        Ok(())
    })
    .await
    .map_err(|e| format!("relaunch_elevated join error: {e}"))?
}

use serde_json::{json, Value};

/// 前端所有 /api/* 请求的唯一 Tauri 入口：命令名由 fetch 桥接生成
/// （api_get_status / api_post_eq / api_post_endpoint_volume ...）。
#[tauri::command]
async fn api_invoke(
    command: String,
    body: Option<Value>,
    query: Option<Value>,
) -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        // 命令搬到阻塞线程池后可能并发执行；用一把全局锁保持 0.4.2 之前「串行下发」的语义，
        // 避免两条写命令（gain / eq / 厂商存储）互相穿插。锁只在工作线程上竞争，界面不受影响。
        static DISPATCH_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let _guard = DISPATCH_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        dispatch(
            &command,
            body.unwrap_or_else(|| json!({})),
            query.unwrap_or_else(|| json!({})),
        )
        .unwrap_or_else(|e| json!({ "ok": false, "error": e }))
    })
    .await
    .map_err(|e| format!("api_invoke join error: {e}"))
}

/// 与 api_invoke 完全同一条分发路径，供 `DH_API_TEST` 冒烟测试直接调用。
pub fn dispatch(command: &str, body: Value, query: Value) -> Result<Value, String> {
    let b = body;
    let q = query;
    if let Ok(path) = std::env::var("DH_API_LOG") {
        use std::io::Write;
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&path) {
            let _ = writeln!(f, "{}", command);
        }
    }
    let p = command.trim_start_matches("api_").to_string();
    let segs: Vec<&str> = p.split('_').collect();
    let get = segs.first().copied() == Some("get");
    let path = segs.iter().skip(1).copied().collect::<Vec<_>>().join("/");
    let obj = b.as_object().cloned().unwrap_or_default();
    q.as_object().map(|m| m.iter()).into_iter().flatten().for_each(|(k, v)| { /* query 透传在下方 args 中处理 */ let _ = (k, v); });

    fn num(v: Option<&Value>, default: f64) -> f64 {
        v.and_then(Value::as_f64).unwrap_or(default)
    }
    fn strv(v: Option<&Value>) -> String {
        v.and_then(Value::as_str).unwrap_or("").to_string()
    }
    fn arr(v: Option<&Value>) -> Vec<f64> {
        v.and_then(Value::as_array)
            .map(|a| a.iter().filter_map(Value::as_f64).collect())
            .unwrap_or_default()
    }

    let res = match (get, path.as_str()) {
        // ---- P0: 核心 APO 控制 ----
        (true, "status") => Ok(runtime::status()),
        (true, "devices") => Ok(runtime::devices()),
        (true, "presets") => Ok(runtime::presets()),
        (true, "eq_unit") => Ok(json!({"unit": runtime::eq_unit()})),
        // 前端走 /api/eq_unit，命令名 api_get_eq_unit 会被下划线规则拆成 eq/unit，两种写法都认。
        (true, "eq/unit") => Ok(json!({"unit": runtime::eq_unit()})),
        (true, "driver") => Ok(catalog::driver()),
        (true, "catalog") => Ok(catalog::catalog()),
        (true, "modules") => Ok(catalog::modules()),
        (true, "led") => Ok(catalog::led()),
        (true, "hub") => Ok(catalog::hub()),
        (true, "firmware") => Ok(catalog::firmware()),
        (true, "deviceinfo") => Ok(catalog::deviceinfo()),
        (true, "vendor") => Ok(audio::vendor_read_all()),
        (true, "eqpreset") => Ok(json!({"ok": true, "presets": audio::list_eq_presets()})),
        (true, "eqvendor") => Ok(catalog::eqvendor()),
        (true, "endpointlist") => Ok(audio::api_endpointlist()),
        (true, "autoswitch") => Ok(catalog::autoswitch()),
        (true, "userprofile") => Ok(json!({
            "ok": true,
            "profiles": audio::list_user_profiles(),
            "dir": audio::user_profiles_dir().to_string_lossy().to_string()
        })),
        (true, "i18n") => Ok(catalog::i18n()),
        (true, "endpoint") => audio::endpoint_list(),
        (true, "endpoint/meter") => audio::meter(&strv(q.get("id").or(obj.get("id")))),
        (true, "endpoint/events") => Ok(audio::poll_events(num(q.get("since").or(obj.get("since")), 0.0) as u64, num(q.get("wait").or(obj.get("wait")), 20.0) as u64)),
        (true, "hid/endpoints") => Ok(hid::hid_endpoints()),
        (true, "hid/status") => Ok(hid::hid_status()),
        (true, "hid/battery") => Ok(hid::battery_query()),
        (true, "session") => Ok(json!({
            "ok": true, "sessions": [],
            "reason": "音频会话控制未启用（Rust 内核暂无 ISimpleAudioVolume 封装）"
        })),
        (true, "eqwizard") => Ok(eqwizard::steps_metadata()),
        (true, "asr/status") => Ok(inspect::asr_status()),
        (true, "firmware/inspect") => Ok(json!({"ok": true, "found": false})),
        (true, "userprofile/export") => userprofiles::export(&strv(q.get("name").or(obj.get("name")))),

        // ---- P0: 写入 ----
        (false, "gain") => Ok(runtime::set_gain(num(obj.get("percent"), 100.0) as u16)),
        (false, "bypass") => Ok(runtime::set_bypass(obj.get("enabled").and_then(Value::as_bool).unwrap_or(false))),
        (false, "drc") => Ok(runtime::set_drc(obj.get("enabled").and_then(Value::as_bool).unwrap_or(false), num(obj.get("mode"), 1.0) as u8)),
        (false, "eq") => Ok(runtime::set_eq(obj.get("enabled").and_then(Value::as_bool).unwrap_or(false), &arr(obj.get("bands")))),
        (false, "preset") => Ok(runtime::apply_preset(&strv(obj.get("name")))),
        (false, "endpoint/default") => audio::set_default(&strv(obj.get("id"))),
        (false, "endpoint/volume") => audio::set_volume(&strv(obj.get("id")), obj.get("percent").and_then(Value::as_f64).map(|x| x as f32), obj.get("mute").and_then(Value::as_bool)),
        (false, "endpoint/balance") => audio::set_balance(&strv(obj.get("id")), num(obj.get("balance"), 0.0) as f32),
        (false, "endpoint/state") => audio::set_enabled(&strv(obj.get("id")), obj.get("enabled").and_then(Value::as_bool).unwrap_or(true), obj.get("restart").and_then(Value::as_bool).unwrap_or(false)),
        (false, "endpointlist") => audio::save_endpointlist(obj.get("order").unwrap_or(&Value::Null), obj.get("show").unwrap_or(&Value::Null)),
        (false, "i18n/set") => audio::set_i18n_lang(&strv(obj.get("lang"))).map(|lang| json!({"ok": true, "lang": lang})),
        (false, "vendor/prop") => {
            let props = obj.get("props").and_then(Value::as_object).cloned().unwrap_or_default();
            audio::vendor_set_props(&props, obj.get("live_only").and_then(Value::as_bool).unwrap_or(true), obj.get("profile").and_then(Value::as_str), "dh-api", obj.get("scope").and_then(Value::as_str))
        }
        (false, "vendor/profile") => audio::set_active_vendor_profile(&strv(obj.get("name"))),
        (false, "eqpreset/save") => {
            let bands: Vec<f64> = arr(obj.get("bands"));
            let b = if bands.len() >= 10 { Some(bands.as_slice()) } else { None };
            audio::save_eq_preset(&strv(obj.get("name")), b, obj.get("enabled").and_then(Value::as_bool).unwrap_or(true))
        }
        (false, "eqpreset/delete") => audio::delete_eq_preset(&strv(obj.get("name"))),
        (false, "eqpreset/apply") => eqapply::apply_eq_preset(&strv(obj.get("name"))),
        (false, "eqvendor/apply") => {
            let idx = obj.get("index").and_then(|v| v.as_i64().or_else(|| v.as_f64().map(|f| f as i64)));
            match idx {
                Some(i) if (0..=11).contains(&i) => eqapply::apply_vendor_eq(i),
                _ => Err("index 必须是 0-11".to_string()),
            }
        }
        (false, "module") => modwrite::module_write(&b),
        (false, "spatial/off") => Ok(audio::spatial_off()),
        (false, "vendor/eq_sync") => eqapply::eq_sync(&b),
        // 同上：/api/vendor/eq_sync 的命令名会拆成 vendor/eq/sync，保留别名避免落到未知 API。
        (false, "vendor/eq/sync") => eqapply::eq_sync(&b),
        (false, "userprofile/save") => audio::save_user_profile_snapshot(&strv(obj.get("name")), b.clone()).map_err(String::from),
        (false, "userprofile/delete") => audio::delete_user_profile(&strv(obj.get("name"))).map(|n| json!({"ok": true, "name": n})),
        (false, "userprofile/apply") => userprofiles::apply(&b),
        (false, "userprofile/import") => userprofiles::import(&b),
        (false, "autoswitch") => Ok(catalog::save_autoswitch(&b)),
        (false, "hid/battery") => Ok(hid::battery_query()),
        (false, "hid/status") => Err("method not allowed".to_string()),
        (false, "firmware/inspect") => inspect::firmware_inspect(&strv(obj.get("path"))),
        (false, "eqwizard") => eqwizard::recommend(obj.get("answers").unwrap_or(&Value::Null), num(obj.get("gain"), 0.85)),

        _ => Err(format!("未知的 Rust API: {} {}", if get { "GET" } else { "POST" }, path)),
    };
    res
}

/// 0.4.4：提权重启时，旧进程必须先退出，新进程再创建 WebView2。
///
/// 同机两个实例共用一个 WebView2 user data folder：后启动的实例会挂到先启动者的
/// 浏览器进程上，先启动者一退出就把浏览器进程带走，后启动者当场 0xc0000409
/// （release 是 panic = "abort"，fastfail 7）。所以新进程带 `--wait-pid=<旧 PID>`，
/// 在建窗之前先等旧进程句柄信号，再留 600ms 给 WebView2 收尾。
fn wait_for_previous_instance() {
    #[cfg(windows)]
    {
        let pid = std::env::args().find_map(|arg| {
            arg.strip_prefix("--wait-pid=")
                .and_then(|value| value.trim().parse::<u32>().ok())
        });
        if let Some(pid) = pid {
            use windows::Win32::Foundation::CloseHandle;
            use windows::Win32::System::Threading::{
                OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE,
            };
            unsafe {
                if let Ok(handle) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) {
                    let _ = WaitForSingleObject(handle, 15_000);
                    let _ = CloseHandle(handle);
                }
            }
            std::thread::sleep(Duration::from_millis(600));
        }
    }
}

/// 「关窗口」只是收进托盘，`QUITTING` 为 true 时才是真退出。
static QUITTING: AtomicBool = AtomicBool::new(false);

fn show_main_window(app: &tauri::AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

/// 托盘常驻：图标固定留在通知区，菜单「显示主界面 / 退出」，左键图标直接唤回窗口。
fn setup_tray(app: &tauri::AppHandle) -> tauri::Result<()> {
    use tauri::menu::{Menu, MenuItem};
    use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};

    let show = MenuItem::with_id(app, "show", "显示主界面", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "退出（结束进程）", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&show, &quit])?;
    let mut tray = TrayIconBuilder::with_id("dh-tray")
        .tooltip("DH Audio Center")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.0.as_str() {
            "show" => show_main_window(app),
            "quit" => {
                QUITTING.store(true, Ordering::SeqCst);
                app.exit(0);
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_main_window(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)?;
    Ok(())
}

/// 单实例：命名互斥体判「是否已有实例在跑」，命名事件负责把已有实例的窗口叫回来。
///
/// 0.4.10 及以前用 `FindWindowW(None, w!("DH Audio Center"))` 按窗口标题判重。
/// Win11 的资源管理器会为应用窗口另建一个同名的
/// `Windows.Internal.Shell.TabProxyWindow`（tab 代理窗口），应用退出后它仍然留在桌面
/// 上。FindWindow 命中这个幽灵窗口 → 新进程认定「已有实例」→ 直接 return。用户看到的
/// 就是双击毫无反应：进程 176 ms 退出、exit code 0、事件日志没有崩溃记录；旧代码还会
/// 对那个不可见的代理窗口 `SetForegroundWindow`，把用户正在用的窗口顶掉。
/// 互斥体/事件是内核对象，进程一退出就自动释放，不会留下同名幽灵，从根上不会再「打不开」。
#[cfg(windows)]
mod single_instance {
    use windows::core::{w, PCWSTR};
    use windows::Win32::Foundation::{
        CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE, WAIT_OBJECT_0,
    };
    use windows::Win32::System::Threading::{
        CreateEventW, CreateMutexW, SetEvent, WaitForSingleObject, INFINITE,
    };

    const MUTEX_NAME: PCWSTR = w!("Local\\top.dailing.dh-audio-center.instance");
    const SHOW_EVENT_NAME: PCWSTR = w!("Local\\top.dailing.dh-audio-center.show");

    pub enum Claim {
        /// 本进程拿到了单实例锁；句柄必须活到进程结束。
        Acquired(HANDLE),
        /// 已有实例在跑。
        AlreadyRunning,
        /// 内核对象建不出来（极少见）：放行，宁可多开一个窗口，也不要打不开。
        Unavailable,
    }

    pub fn claim() -> Claim {
        unsafe {
            match CreateMutexW(None, true, MUTEX_NAME) {
                Ok(handle) => {
                    if GetLastError() == ERROR_ALREADY_EXISTS {
                        let _ = CloseHandle(handle);
                        Claim::AlreadyRunning
                    } else {
                        Claim::Acquired(handle)
                    }
                }
                Err(_) => Claim::Unavailable,
            }
        }
    }

    /// 通知已在运行的实例把主窗口显示/还原到前台。
    pub fn signal_show() {
        unsafe {
            if let Ok(event) = CreateEventW(None, false, false, SHOW_EVENT_NAME) {
                let _ = SetEvent(event);
                let _ = CloseHandle(event);
            }
        }
    }

    /// 常驻线程：收到 signal_show 就把窗口叫回来（关到托盘后再双击快捷方式走的就是这条路）。
    pub fn spawn_show_watcher(app: tauri::AppHandle) {
        std::thread::spawn(move || unsafe {
            let Ok(event) = CreateEventW(None, false, false, SHOW_EVENT_NAME) else {
                return;
            };
            loop {
                if WaitForSingleObject(event, INFINITE) != WAIT_OBJECT_0 {
                    break;
                }
                crate::show_main_window(&app);
            }
            let _ = CloseHandle(event);
        });
    }
}

pub fn run() {
    // 提权重启（--wait-pid=）必须放行：那一刻旧进程还活着，不能当成「已有实例」。
    let relaunching = std::env::args().any(|arg| arg.starts_with("--wait-pid="));

    // 锁句柄要活到进程结束：声明在最外层，`run()` 里 tauri 的事件循环阻塞期间一直有效。
    #[cfg(windows)]
    let mut instance_guard = None;
    #[cfg(windows)]
    if !relaunching {
        match single_instance::claim() {
            single_instance::Claim::AlreadyRunning => {
                // 已有实例：叫它把窗口拿出来，本进程立刻退出（不再建第二个 WebView2）。
                single_instance::signal_show();
                return;
            }
            single_instance::Claim::Acquired(handle) => instance_guard = Some(handle),
            single_instance::Claim::Unavailable => {}
        }
    }

    wait_for_previous_instance();

    // 提权重启：旧进程要 ~900 ms 才 ExitProcess，互斥体得等它释放。等不到也照常启动，
    // 宁可多开一个窗口，也不要出现「点了没反应」。
    #[cfg(windows)]
    if relaunching && instance_guard.is_none() {
        for _ in 0..40 {
            match single_instance::claim() {
                single_instance::Claim::Acquired(handle) => {
                    instance_guard = Some(handle);
                    break;
                }
                single_instance::Claim::AlreadyRunning => std::thread::sleep(Duration::from_millis(100)),
                single_instance::Claim::Unavailable => break,
            }
        }
    }

    // 锁句柄随 `_instance_guard` 活到 `run()` 结束（tauri 事件循环退出时自动释放）。
    #[cfg(windows)]
    let _instance_guard = instance_guard;
    // `--apply-gain=<v>`：提权重启时旧进程通过命令行把「刚才没写进去的强度」带过来。
    let apply_gain = std::env::args().find_map(|arg| {
        arg.strip_prefix("--apply-gain=")
            .and_then(|value| value.trim().parse::<f64>().ok())
    });
    tauri::Builder::default()
        .plugin(tauri_plugin_shell::init())
        .invoke_handler(tauri::generate_handler![
            check_update,
            install_update,
            elevated,
            relaunch_elevated,
            api_invoke
        ])
        .setup(move |app| {
            let handle = app.handle().clone();
            let out = app
                .path()
                .app_data_dir()
                .unwrap_or_else(|_| std::env::temp_dir())
                .join("update-test.json");
            if std::env::var("DH_UPDATE_TEST").is_ok() {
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
                if let Some(dir) = out.parent() { let _ = std::fs::create_dir_all(dir); }
                let _ = std::fs::write(&out, payload);
                std::process::exit(0);
            }
            audio::start_watcher();
            if let Err(error) = setup_tray(&handle) {
                // 托盘建不起来不该挡住主界面：记一笔，窗口照常显示。
                let _ = std::fs::write(
                    handle
                        .path()
                        .app_data_dir()
                        .unwrap_or_else(|_| std::env::temp_dir())
                        .join("tray-error.log"),
                    format!("{error}"),
                );
            }
            // 单实例：第二个进程用命名事件通知这里把窗口唤回来（替代旧的按窗口标题查找）。
            single_instance::spawn_show_watcher(handle.clone());
            if let Some(gain) = apply_gain {
                // 提权实例启动后自己把值补写进去；结果追加到 elevate.log 方便排查。
                let dir = app
                    .path()
                    .app_data_dir()
                    .unwrap_or_else(|_| std::env::temp_dir());
                std::thread::spawn(move || {
                    use std::io::Write;
                    std::thread::sleep(Duration::from_millis(500));
                    let detail = match dispatch(
                        "api_post_gain",
                        json!({ "percent": gain }),
                        json!({}),
                    ) {
                        Ok(value) => value.to_string(),
                        Err(error) => format!("ERR {error}"),
                    };
                    let stamp = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|d| d.as_secs())
                        .unwrap_or(0);
                    let _ = std::fs::create_dir_all(&dir);
                    if let Ok(mut file) = std::fs::OpenOptions::new()
                        .create(true)
                        .append(true)
                        .open(dir.join("elevate.log"))
                    {
                        let _ = writeln!(
                            file,
                            "epoch={stamp} pid={} gain={gain} {detail}",
                            std::process::id()
                        );
                    }
                });
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            // 点 X = 收进托盘；只有托盘菜单「退出（结束进程）」才真的结束。
            if let WindowEvent::CloseRequested { api, .. } = event {
                if !QUITTING.load(Ordering::SeqCst) {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .build(tauri::generate_context!())
        .expect("error while building DH Audio Center")
        .run(|_app_handle, _event| {});
}
