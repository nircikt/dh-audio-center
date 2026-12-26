mod catalog;
use std::time::Duration;
use tauri::Manager;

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
        (false, "vendor/eq_sync") => eqapply::eq_sync(&b),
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

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_shell::init())
        .invoke_handler(tauri::generate_handler![check_update, install_update, api_invoke])
        .setup(move |app| {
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
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while building DH Audio Center")
        .run(|_app_handle, _event| {});
}
