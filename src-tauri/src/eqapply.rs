//! EQ 预设 / 原厂曲线应用 与 APO<->厂商 EQ 同步（移植自 app/server.py）

use serde_json::{json, Map, Value};

use crate::audio;
use crate::runtime;

fn eq_unit() -> f64 {
    runtime::eq_unit()
}

fn vendor_available() -> bool {
    audio::vendor_root().is_dir()
}

fn pad10(mut v: Vec<f64>) -> Vec<f64> {
    v.truncate(10);
    while v.len() < 10 {
        v.push(0.0);
    }
    v
}

fn bands_of(v: &Value) -> Vec<f64> {
    v.as_array()
        .map(|a| a.iter().filter_map(Value::as_f64).collect())
        .unwrap_or_default()
}

pub(crate) fn eq_props(bands: &[f64], on: bool) -> Map<String, Value> {
    let mut props = Map::new();
    props.insert("Equalizer10Bands".to_string(), json!(if on { 1 } else { 0 }));
    for (i, v) in bands.iter().enumerate().take(10) {
        props.insert(format!("EqBnad{}", i + 1), json!(v.round() as i64));
    }
    props
}

/// APO 归一化分贝 -> 厂商整数（±12 钳制）
fn apo_eq_to_vendor(bands: &[f64]) -> Vec<i64> {
    pad10(bands.to_vec())
        .iter()
        .map(|b| (b.round() as i64).clamp(-12, 12))
        .collect()
}

pub fn apply_eq_preset(name: &str) -> Result<Value, String> {
    let clean = name.trim();
    let store = audio::eq_store();
    let entry = store
        .get(clean)
        .filter(|v| v.is_object())
        .cloned()
        .ok_or_else(|| "预设不存在".to_string())?;
    let bands = pad10(
        bands_of(entry.get("bands").unwrap_or(&Value::Null))
            .iter()
            .map(|x| x.clamp(-6.0, 6.0))
            .collect(),
    );
    let enabled = entry.get("enabled").and_then(Value::as_bool).unwrap_or(false);
    let u = eq_unit();
    let raw: Vec<i64> = bands.iter().map(|x| (x * u).round() as i64).collect();
    let mut argv: Vec<String> = vec!["eq".into(), if enabled { "1".into() } else { "0".into() }];
    argv.extend(raw.iter().map(|v| v.to_string()));
    argv.extend(runtime::EQ_HZ.iter().map(|s| s.to_string()));
    let refs: Vec<&str> = argv.iter().map(|s| s.as_str()).collect();
    let (apo_ok, msg) = match runtime::cli(&refs) {
        Ok(_) => (true, String::new()),
        Err(e) => (false, e),
    };
    let mut vendor_synced = false;
    if vendor_available() {
        let vals = apo_eq_to_vendor(&bands);
        if let Ok(r) = audio::vendor_set_props(
            &eq_props(&bands, enabled),
            true,
            None,
            "dh-eqpreset",
            Some("playback"),
        ) {
            vendor_synced = r.get("ok").and_then(Value::as_bool).unwrap_or(false);
            let _ = vals;
        }
    }
    let ok = apo_ok || vendor_synced;
    let error = if ok {
        String::new()
    } else if msg.is_empty() {
        "写入失败（需要管理员权限）".to_string()
    } else {
        msg
    };
    Ok(json!({
        "ok": ok, "name": clean, "bands": bands, "enabled": enabled,
        "apo_ok": apo_ok, "vendor_synced": vendor_synced, "error": error
    }))
}

pub fn apply_vendor_eq(index: i64) -> Result<Value, String> {
    let rows = crate::catalog::eqvendor();
    let list = rows.get("presets").and_then(Value::as_array).cloned().unwrap_or_default();
    let hit = list
        .iter()
        .find(|x| x.get("index").and_then(Value::as_i64) == Some(index))
        .cloned()
        .ok_or_else(|| "原厂 EQ 序号不存在".to_string())?;
    let bands = pad10(
        bands_of(hit.get("gain").unwrap_or(&Value::Null))
            .iter()
            .map(|v| v.clamp(-12.0, 12.0))
            .collect(),
    );
    let enabled = bands.iter().any(|v| v.abs() > 0.01);
    let u = eq_unit();
    let raw: Vec<i64> = bands
        .iter()
        .map(|v| (v.clamp(-6.0, 6.0) * u).round() as i64)
        .collect();
    let mut argv: Vec<String> = vec!["eq".into(), if enabled { "1".into() } else { "0".into() }];
    argv.extend(raw.iter().map(|v| v.to_string()));
    let refs: Vec<&str> = argv.iter().map(|s| s.as_str()).collect();
    let (apo_ok, msg) = match runtime::cli(&refs) {
        Ok(_) => (true, String::new()),
        Err(e) => (false, e),
    };
    let mut vendor_synced = false;
    if vendor_available() {
        let any = bands.iter().any(|v| v.round() as i64 != 0);
        if let Ok(r) =
            audio::vendor_set_props(&eq_props(&bands, any), true, None, "dh-eqvendor", Some("playback"))
        {
            vendor_synced = r.get("ok").and_then(Value::as_bool).unwrap_or(false);
        }
    }
    let ok = apo_ok || vendor_synced;
    let error = if ok {
        String::new()
    } else if msg.is_empty() {
        "写入失败（需要管理员权限）".to_string()
    } else {
        msg
    };
    Ok(json!({
        "ok": ok, "index": index, "bands": bands, "enabled": enabled,
        "apo_ok": apo_ok, "vendor_synced": vendor_synced, "error": error
    }))
}

pub fn eq_sync(body: &Value) -> Result<Value, String> {
    let dest = body.get("to").and_then(Value::as_str).unwrap_or("vendor");
    let live_only = body.get("live_only").and_then(Value::as_bool).unwrap_or(true);
    let profile = body.get("profile").and_then(Value::as_str);
    if dest == "vendor" {
        let st = runtime::status();
        let raw = bands_of(
            st.get("eq")
                .and_then(|e| e.get("bands"))
                .unwrap_or(&Value::Null),
        );
        let u = eq_unit();
        let vals = apo_eq_to_vendor(&raw.iter().map(|x| x / u).collect::<Vec<f64>>());
        let bands: Vec<f64> = vals.iter().map(|v| *v as f64).collect();
        let any = vals.iter().any(|v| *v != 0);
        let mut r = audio::vendor_set_props(
            &eq_props(&bands, any),
            live_only,
            profile,
            "dh-eqsync",
            Some("playback"),
        )?;
        if let Some(m) = r.as_object_mut() {
            m.insert("eqbnad".into(), json!(vals));
        }
        return Ok(r);
    }
    let name = profile
        .map(|s| s.to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| {
            let a = audio::active_vendor_profile();
            if a.is_empty() { "Default".to_string() } else { a }
        });
    let prof = audio::profile_eq(&name).ok_or_else(|| format!("未知档位 {name}"))?;
    let eqbnad = bands_of(prof.get("eqbnad").unwrap_or(&Value::Null));
    let eq_on = prof
        .get("equalizer10bands")
        .and_then(Value::as_i64)
        .unwrap_or(0);
    if eq_on == 0 && !eqbnad.iter().any(|v| v.abs() > 0.001) {
        return Ok(json!({"ok": false, "error": "该档位 EQ 全为 0，无需写入", "profile": name}));
    }
    let unit = eq_unit();
    let raw: Vec<i64> = pad10(eqbnad.clone())
        .iter()
        .map(|v| (v * unit).round() as i64)
        .collect();
    let mut argv: Vec<String> = vec!["eq".into(), "1".into()];
    argv.extend(raw.iter().map(|v| v.to_string()));
    argv.extend(runtime::EQ_HZ.iter().map(|s| s.to_string()));
    let refs: Vec<&str> = argv.iter().map(|s| s.as_str()).collect();
    let (ok, err) = match runtime::cli(&refs) {
        Ok(_) => (true, String::new()),
        Err(e) => (false, if e.is_empty() { "写入失败（需要管理员权限）".to_string() } else { e }),
    };
    Ok(json!({
        "ok": ok, "error": err, "profile": name, "eqbnad": eqbnad,
        "apo_raw": raw, "unit": unit
    }))
}
