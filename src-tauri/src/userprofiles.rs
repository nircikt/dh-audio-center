//! 用户配置档导出 / 应用 / 导入（移植自 app/server.py 的 userprofile 路由）
//!
//! 对应 Python：
//! - `do_GET /api/userprofile/export`  → [`export`]
//! - `do_POST /api/userprofile/apply`  → [`apply`]（`apply_user_profile`）
//! - `do_POST /api/userprofile/import` → [`import`]（`import_user_profile`）
use serde_json::{json, Map, Value};

use crate::{audio, runtime};

// ---------------------------------------------------------------------------
// Python 语义小工具（真值 / str() / int() / round()）
// ---------------------------------------------------------------------------

/// `bool(x)`：null/false/0/""/[]/{} 为假。
fn truthy(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().map(|x| x != 0.0).unwrap_or(false),
        Some(Value::String(s)) => !s.is_empty(),
        Some(Value::Array(a)) => !a.is_empty(),
        Some(Value::Object(o)) => !o.is_empty(),
    }
}

/// Python `x or default`。
fn or_default(v: Option<&Value>, default: Value) -> Value {
    match v {
        Some(x) if truthy(Some(x)) => x.clone(),
        _ => default,
    }
}

/// Python `str(x)`（只覆盖 JSON 标量）。
fn str_val(v: Option<&Value>) -> String {
    match v {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => n.to_string(),
        Some(Value::Bool(b)) => {
            if *b {
                "True".to_string()
            } else {
                "False".to_string()
            }
        }
        _ => String::new(),
    }
}

/// Python `x or default` 的字符串版；假值返回 None。
fn str_or(v: Option<&Value>) -> Option<String> {
    if truthy(v) {
        Some(str_val(v))
    } else {
        None
    }
}

/// 数值（兼容 JSON 数字与数字字符串）。
fn num_f64(v: Option<&Value>) -> Option<f64> {
    match v? {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().parse::<f64>().ok(),
        Value::Bool(b) => Some(if *b { 1.0 } else { 0.0 }),
        _ => None,
    }
}

/// Python `int(x or 0)`：假值 → 0，浮点截断。
fn int_or_zero(v: Option<&Value>) -> i64 {
    if !truthy(v) {
        return 0;
    }
    num_f64(v).map(|x| x.trunc() as i64).unwrap_or(0)
}

/// 本地时间 `YYYY-MM-DD HH:MM:SS`（Python `time.strftime("%Y-%m-%d %H:%M:%S")`）。
fn now_local_str() -> String {
    #[cfg(windows)]
    {
        use windows::Win32::Foundation::SYSTEMTIME;
        windows::core::link!("kernel32.dll" "system" fn GetLocalTime(lpsystemtime: *mut SYSTEMTIME));
        let mut st = SYSTEMTIME::default();
        unsafe { GetLocalTime(&mut st) };
        format!(
            "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
            st.wYear, st.wMonth, st.wDay, st.wHour, st.wMinute, st.wSecond
        )
    }
    #[cfg(not(windows))]
    {
        let secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0) as i64;
        let days = secs.div_euclid(86400);
        let rem = secs.rem_euclid(86400);
        let z = days + 719468;
        let era = if z >= 0 { z } else { z - 146096 } / 146097;
        let doe = (z - era * 146097) as u64;
        let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let d = doy - (153 * mp + 2) / 5 + 1;
        let m = if mp < 10 { mp + 3 } else { mp - 9 };
        let y = yoe as i64 + era * 400 + if m <= 2 { 1 } else { 0 };
        format!(
            "{y:04}-{m:02}-{d:02} {:02}:{:02}:{:02}",
            rem / 3600,
            (rem % 3600) / 60,
            rem % 60
        )
    }
}

// ---------------------------------------------------------------------------
// APO 写入（等价 server.py 的 cli() / apply_settings()）
// ---------------------------------------------------------------------------

/// 调 `spectral_apo_runtime.exe`，归一成 `(ok, error)`。
fn apo_cli(args: &[String]) -> (bool, String) {
    let refs: Vec<&str> = args.iter().map(String::as_str).collect();
    match runtime::cli(&refs) {
        Ok(_) => (true, String::new()),
        Err(e) => (false, e),
    }
}

/// `apply_settings(lambda d: d.update(strength10=int(round(gain*10))))`：
/// 读 raw settings → decode → 改写 → `set <word>`。
fn apo_set_strength10(strength10: i64) -> (bool, String) {
    let st = runtime::status();
    let Some(word) = st.get("settings").and_then(Value::as_u64) else {
        return (false, "读取状态失败".to_string());
    };
    let mut d = runtime::decode(word as u32);
    d["strength10"] = json!(strength10);
    let encoded = runtime::encode(&d);
    apo_cli(&["set".to_string(), encoded.to_string()])
}

// ---------------------------------------------------------------------------
// 导出 / 应用 / 导入
// ---------------------------------------------------------------------------

/// `GET /api/userprofile/export?name=` → `{ok, name, data}`。
pub fn export(name: &str) -> Result<Value, String> {
    let (path, safe) = audio::user_profile_path(name);
    if !path.is_file() {
        return Err("未找到配置档".to_string());
    }
    let data = audio::load_json(&path, Value::Null);
    if !data.is_object() {
        return Err(format!("配置档无法解析: {}", path.display()));
    }
    Ok(json!({"ok": true, "name": safe, "data": data}))
}

/// `POST /api/userprofile/apply` → 回写厂商属性 + APO（gain/drc/eq）。
pub fn apply(body: &Value) -> Result<Value, String> {
    let name = str_val(body.get("name"));
    let target = str_or(body.get("profile"));
    let (path, safe) = audio::user_profile_path(&name);
    if !path.is_file() {
        return Ok(json!({
            "ok": false,
            "name": safe,
            "target": target.unwrap_or_default(),
            "steps": Value::Object(Map::new()),
            "error": "配置档不存在",
        }));
    }
    let snap = audio::load_json(&path, Value::Null);
    if !snap.is_object() {
        return Err(format!("配置档无法解析: {}", path.display()));
    }

    let mut steps = Map::new();

    // 厂商属性：playback / capture（live_only，tag=dh-userprofile）
    for (key, scope) in [("playback", "playback"), ("capture", "capture")] {
        let src = snap.get(key);
        if !truthy(src) {
            continue;
        }
        match src {
            Some(Value::Object(props)) => {
                let r = audio::vendor_set_props(
                    props,
                    true,
                    target.as_deref(),
                    "dh-userprofile",
                    Some(scope),
                )?;
                steps.insert(key.to_string(), r);
            }
            _ => {
                steps.insert(
                    key.to_string(),
                    json!({"ok": false, "error": format!("{key} 不是对象")}),
                );
            }
        }
    }

    let apo = or_default(snap.get("apo"), json!({}));

    // gain → strength10（round 半远离零，与 Python round 一致）
    if let Some(g) = apo.get("gain").filter(|v| !v.is_null()) {
        let (ok, error) = match num_f64(Some(g)) {
            Some(x) => apo_set_strength10((x * 10.0).round() as i64),
            None => (false, "gain 不是数字".to_string()),
        };
        steps.insert("gain".to_string(), json!({"ok": ok, "error": error}));
    }

    // drc → `drc <0|1> <mode>`
    if let Some(drc) = apo.get("drc").filter(|v| truthy(Some(v))) {
        let enabled = truthy(drc.get("enabled"));
        let mode = int_or_zero(drc.get("mode"));
        let (ok, error) = apo_cli(&[
            "drc".to_string(),
            if enabled { "1" } else { "0" }.to_string(),
            mode.to_string(),
        ]);
        steps.insert("drc".to_string(), json!({"ok": ok, "error": error}));
    }

    // eq → `eq <0|1> b1..b10`（换算倍率只乘一次 eq_unit）
    if let Some(eq) = apo.get("eq").filter(|v| truthy(Some(v))) {
        let bands = eq.get("bands");
        if truthy(bands) {
            let unit = runtime::eq_unit();
            let raw: Vec<i64> = bands
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .take(10)
                        .filter_map(|b| num_f64(Some(b)))
                        .map(|x| (x * unit).round() as i64)
                        .collect()
                })
                .unwrap_or_default();
            let mut args: Vec<String> = vec![
                "eq".to_string(),
                if truthy(eq.get("enabled")) { "1" } else { "0" }.to_string(),
            ];
            args.extend(raw.iter().map(i64::to_string));
            let (ok, error) = apo_cli(&args);
            steps.insert("eq".to_string(), json!({"ok": ok, "error": error}));
        }
    }

    let vendor_ok = ["playback", "capture"].iter().any(|k| {
        steps
            .get(*k)
            .and_then(|v| v.get("ok"))
            .and_then(Value::as_bool)
            .unwrap_or(false)
    });
    Ok(json!({
        "ok": vendor_ok,
        "name": safe,
        "target": target.unwrap_or_default(),
        "steps": Value::Object(steps),
        "error": if vendor_ok { "" } else { "厂商存储写入失败" },
    }))
}

/// `POST /api/userprofile/import` → 写配置档文件，可选立即应用。
pub fn import(body: &Value) -> Result<Value, String> {
    let data = match body.get("data") {
        Some(v) if truthy(Some(v)) => v.clone(),
        _ => json!({}),
    };
    if !data.is_object() {
        return Err("data 必须是 JSON 对象".to_string());
    }

    let mut name = str_val(body.get("name"));
    if name.is_empty() {
        name = str_val(data.get("name"));
    }
    let (path, safe) = audio::user_profile_path(&name);
    if safe.is_empty() {
        return Err("配置档名称不能为空".to_string());
    }

    let snap = json!({
        "name": safe,
        "saved_at": now_local_str(),
        "source_profile": str_or(data.get("source_profile")).unwrap_or_else(|| "import".to_string()),
        "playback": or_default(data.get("playback"), json!({})),
        "capture": or_default(data.get("capture"), json!({})),
        "apo": or_default(data.get("apo"), json!({})),
    });
    audio::save_json(&path, snap)?;

    let mut res = json!({"ok": true, "name": safe.clone(), "path": path.display().to_string()});
    if truthy(body.get("apply")) {
        let applied = apply(&json!({"name": safe}))?;
        res["apply"] = applied;
    }
    Ok(res)
}
