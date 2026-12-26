//! 无 GUI 冒烟测试：把 DH_API_CMDS 里的命令走 lib::dispatch 跑一遍并落盘。
//! 用法：$env:DH_API_TEST="out.json"; $env:DH_API_CMDS="get:status;post:gain|{\"percent\":120}"; .\api-smoke.exe
use serde_json::{json, Value};

fn main() {
    let target = std::env::var("DH_API_TEST").unwrap_or_else(|_| "api_rust.json".into());
    let cmds = std::env::var("DH_API_CMDS").unwrap_or_default();
    let mut results = serde_json::Map::new();
    for spec in cmds.split(';').filter(|s| !s.trim().is_empty()) {
        let (head, body) = match spec.split_once('|') {
            Some((h, b)) => (
                h.trim(),
                serde_json::from_str::<Value>(b).unwrap_or_else(|_| json!({})),
            ),
            None => (spec.trim(), json!({})),
        };
        let (method, path) = head.split_once(':').unwrap_or(("get", head));
        let command = format!(
            "api_{}_{}",
            if method.eq_ignore_ascii_case("post") { "post" } else { "get" },
            path.trim().replace('/', "_").replace('-', "_")
        );
        let value = dh_audio_center_lib::dispatch(&command, body.clone(), json!({}))
            .unwrap_or_else(|e| json!({"ok": false, "error": e}));
        results.insert(head.to_string(), value);
    }
    let payload = Value::Object(results).to_string();
    if let Some(dir) = std::path::Path::new(&target).parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(&target, payload);
    println!("wrote {target}");
}
