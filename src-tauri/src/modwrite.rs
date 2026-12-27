//! 厂商模块写入（MODULE_SPEC 白名单校验 + vendor_set_props）
use serde_json::{json, Map, Value};

/// Python `float(v)` 语义：数字、数字字符串（含首尾空白）可转，其余失败；bool 视作 0/1。
fn as_float(v: &Value) -> Option<f64> {
    match v {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().parse::<f64>().ok(),
        Value::Bool(b) => Some(if *b { 1.0 } else { 0.0 }),
        _ => None,
    }
}

/// Python `bool(v)` 语义（false / 0 / 空串 / null / 空容器为假）。
fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().map(|f| f != 0.0).unwrap_or(true),
        Value::String(s) => !s.is_empty(),
        Value::Array(a) => !a.is_empty(),
        Value::Object(o) => !o.is_empty(),
    }
}

/// POST /api/module —— 按 MODULE_SPEC 白名单过滤后写入厂商 EffectStatus / Profile。
pub fn module_write(body: &Value) -> Result<Value, String> {
    let id = match body.get("id") {
        Some(Value::String(s)) => s.trim().to_string(),
        Some(Value::Null) | None => String::new(),
        Some(other) => other.to_string(),
    };
    let spec = crate::catalog::module_spec();
    let module = spec
        .as_array()
        .and_then(|arr| {
            arr.iter()
                .find(|m| m.get("id").and_then(Value::as_str) == Some(id.as_str()))
        })
        .cloned()
        .ok_or_else(|| "未知模块".to_string())?;
    let scope = module
        .get("scope")
        .and_then(Value::as_str)
        .unwrap_or("playback")
        .to_string();
    let allowed: Vec<String> = module
        .get("controls")
        .and_then(Value::as_array)
        .map(|cs| {
            cs.iter()
                .filter_map(|c| c.get("key").and_then(Value::as_str).map(str::to_string))
                .collect()
        })
        .unwrap_or_default();

    let mut props: Map<String, Value> = Map::new();
    if let Some(Value::Object(values)) = body.get("values") {
        for (k, v) in values {
            if !allowed.iter().any(|a| a == k) {
                continue;
            }
            let Some(f) = as_float(v) else { continue };
            if !f.is_finite() {
                continue;
            }
            props.insert(k.clone(), json!(f.round() as i64));
        }
    }
    if props.is_empty() {
        return Err("没有可写参数".into());
    }

    let live_only = body.get("live_only").map(truthy).unwrap_or(true);
    // 0.4.14：档位留空时回落到当前档位。0.4.13 只有显式选了档位才写 Profiles.json，
    // 于是拨开关只在 EffectStatus 留一笔，15 秒后回读又变回旧值 —— 用户看到的「关不掉」。
    let profile = body
        .get("profile")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .or_else(|| {
            let cur = crate::audio::active_vendor_profile();
            if cur.trim().is_empty() {
                None
            } else {
                Some(cur)
            }
        });
    let scope_opt = if scope.is_empty() {
        None
    } else {
        Some(scope.as_str())
    };

    let mut r = crate::audio::vendor_set_props(
        &props,
        live_only,
        profile.as_deref(),
        &format!("dh-mod-{id}"),
        scope_opt,
    )?;
    if !r.is_object() {
        r = json!({});
    }
    // 写后立刻回读：把「写入返回成功、运行态没接受」暴露给前端，而不是只报绿色成功。
    let mut readback = Map::new();
    let snap = crate::catalog::modules();
    if let Some(mods) = snap.get("modules").and_then(Value::as_array) {
        if let Some(m) = mods
            .iter()
            .find(|m| m.get("id").and_then(Value::as_str) == Some(id.as_str()))
        {
            if let Some(vals) = m.get("values").and_then(Value::as_object) {
                readback = vals.clone();
            }
        }
    }
    let applied = props.iter().all(|(k, v)| match readback.get(k) {
        Some(Value::Number(n)) => n
            .as_f64()
            .map(|f| f == v.as_f64().unwrap_or(f64::NAN))
            .unwrap_or(false),
        _ => false,
    });
    let obj = r.as_object_mut().unwrap();
    obj.insert("module".into(), json!(id));
    obj.insert("props".into(), Value::Object(props));
    obj.insert("readback".into(), Value::Object(readback));
    obj.insert("applied".into(), json!(applied));
    Ok(r)
}
