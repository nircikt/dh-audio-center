//! 静态规格、官网驱动查询、i18n 与只读检测（原 Python server.py 对应部分）。
use serde_json::{json, Map, Value};
use std::path::PathBuf;
use std::time::{Duration, Instant};
use std::sync::Mutex;

fn app_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
        .unwrap_or_else(|| PathBuf::from("."))
}
fn res_dir() -> PathBuf {
    #[cfg(windows)]
    {
        if let Ok(p) = std::env::var("RESOURCES_DIR") { return PathBuf::from(p); }
        let exe = app_dir();
        for c in [exe.join("resources"), exe.clone()] {
            if c.join("data").is_dir() { return c; }
        }
    }
    app_dir()
}
fn load_json(p: PathBuf, default: Value) -> Value {
    std::fs::read_to_string(&p).ok().and_then(|s| std::fs::File::open(&p).ok().map(|_| s))
        .and_then(|s| serde_json::from_str::<Value>(s.trim_start_matches('\u{feff}')).ok())
        .unwrap_or(default)
}
fn data_dir() -> PathBuf {
    std::env::var("DH_DATA_DIR").map(PathBuf::from).unwrap_or_else(|_| {
        std::env::var("APPDATA").map(|x| PathBuf::from(x).join("top.dailing.dh-audio-center"))
            .unwrap_or_else(|_| app_dir().join("data"))
    })
}
pub fn module_spec() -> Value {
    json!([{"id":"vss","name":"7.1 虚拟音箱位移","scope":"playback","controls":[{"key":"SpeakerShifter","label":"虚拟音箱","type":"switch"},{"key":"LF_ANGLE","label":"LF 角度","type":"int","min":-180,"max":180},{"key":"RF_ANGLE","label":"RF 角度","type":"int","min":-180,"max":180},{"key":"LS_ANGLE","label":"LS 角度","type":"int","min":-180,"max":180},{"key":"RS_ANGLE","label":"RS 角度","type":"int","min":-180,"max":180},{"key":"LB_ANGLE","label":"LB 角度","type":"int","min":-180,"max":180},{"key":"RB_ANGLE","label":"RB 角度","type":"int","min":-180,"max":180},{"key":"C_ANGLE","label":"C 角度","type":"int","min":-180,"max":180},{"key":"LFE_ANGLE","label":"LFE 角度","type":"int","min":-180,"max":180},{"key":"LF_DIST","label":"LF 距离","type":"int","min":-10,"max":10},{"key":"RF_DIST","label":"RF 距离","type":"int","min":-10,"max":10},{"key":"LS_DIST","label":"LS 距离","type":"int","min":-10,"max":10},{"key":"RS_DIST","label":"RS 距离","type":"int","min":-10,"max":10},{"key":"LB_DIST","label":"LB 距离","type":"int","min":-10,"max":10},{"key":"RB_DIST","label":"RB 距离","type":"int","min":-10,"max":10},{"key":"C_DIST","label":"C 距离","type":"int","min":-10,"max":10},{"key":"LFE_DIST","label":"LFE 距离","type":"int","min":-10,"max":10}]},{"id":"environment","name":"环境仿真音效","scope":"playback","controls":[{"key":"EnvironmentEffects","label":"环境音效","type":"switch"},{"key":"EnvironmentEffects_Mode","label":"环境预设(0-27)","type":"int","min":0,"max":27},{"key":"EnvironmentEffects_Room","label":"房间大小","type":"int","min":0,"max":2}]},{"id":"surround_headphone","name":"Xear 7.1 环绕","scope":"playback","controls":[{"key":"XearSurroundHeadphone","label":"环绕","type":"switch"},{"key":"XearSurroundHeadphone_Mode","label":"模式","type":"int","min":0,"max":1},{"key":"XearSurroundHeadphone_Room","label":"房间大小","type":"int","min":0,"max":2}]},{"id":"smart_volume","name":"智能音量","scope":"playback","controls":[{"key":"XearSmartVolume","label":"智能音量","type":"switch"},{"key":"XearSmartVolume_Level","label":"等级","type":"int","min":0,"max":100},{"key":"XearSmartVolume_Mode","label":"模式","type":"int","min":0,"max":1}]},{"id":"voice_clarity","name":"人声清晰化","scope":"playback","controls":[{"key":"XearVoiceClarity","label":"人声清晰化","type":"switch"},{"key":"XearVoiceClarity_Level","label":"等级","type":"int","min":0,"max":10},{"key":"XearVoiceClarity_NSLevel","label":"噪音抑制","type":"int","min":0,"max":10}]},{"id":"audio_brilliant","name":"音频明亮化","scope":"playback","controls":[{"key":"XearAudioBrilliant","label":"明亮化","type":"switch"},{"key":"XearAudioBrilliant_Level","label":"等级","type":"int","min":0,"max":10}]},{"id":"dynamic_bass","name":"动态低频","scope":"playback","controls":[{"key":"XearDynamicBass","label":"动态低频","type":"switch"},{"key":"XearDynamicBass_Level","label":"等级","type":"int","min":0,"max":10},{"key":"XearDynamicBass_Freq","label":"截取频率(Hz)","type":"int","min":50,"max":500}]},{"id":"miceq","name":"麦克风均衡器","scope":"capture","controls":[{"key":"Equalizer10Bands","label":"麦克风 EQ 开关","type":"switch"},{"key":"EqBnad1","label":"63Hz","type":"int","min":-12,"max":12},{"key":"EqBnad2","label":"125Hz","type":"int","min":-12,"max":12},{"key":"EqBnad3","label":"250Hz","type":"int","min":-12,"max":12},{"key":"EqBnad4","label":"500Hz","type":"int","min":-12,"max":12},{"key":"EqBnad5","label":"1k","type":"int","min":-12,"max":12},{"key":"EqBnad6","label":"2k","type":"int","min":-12,"max":12},{"key":"EqBnad7","label":"4k","type":"int","min":-12,"max":12},{"key":"EqBnad8","label":"6k","type":"int","min":-12,"max":12},{"key":"EqBnad9","label":"8k","type":"int","min":-12,"max":12},{"key":"EqBnad10","label":"16k","type":"int","min":-12,"max":12}]},{"id":"noise_reduction","name":"麦克风降噪","scope":"capture","controls":[{"key":"NoiseReduction","label":"降噪","type":"switch"},{"key":"NoiseReduction_Level","label":"强度","type":"int","min":0,"max":30}]},{"id":"hd_noise_reduction","name":"HD 降噪","scope":"capture","controls":[{"key":"HDNoiseReduction","label":"HD 降噪","type":"switch"}]},{"id":"recording_effect","name":"麦克风录音特效","scope":"capture","controls":[{"key":"Compressor","label":"压缩器","type":"switch"},{"key":"NoiseGate","label":"噪声门","type":"switch"},{"key":"LDR","label":"长距离录音","type":"switch"}]},{"id":"singfx_echo","name":"Xear SingFX 回音","scope":"capture","controls":[{"key":"XearSingFX_Echo","label":"回音","type":"switch"},{"key":"XearSingFX_Echo_Level","label":"强度","type":"int","min":0,"max":100}]},{"id":"singfx_keyshifting","name":"Xear SingFX 音阶","scope":"capture","controls":[{"key":"XearSingFX_KeyShifting","label":"音阶升降","type":"switch"},{"key":"XearSingFX_KeyShifting_Level","label":"半音","type":"int","min":-12,"max":12}]},{"id":"singfx_vocalfading","name":"Xear SingFX 原音消除","scope":"capture","controls":[{"key":"XearSingFX_VocalFading","label":"原音消除","type":"switch"},{"key":"XearSingFX_VocalFading_Level","label":"人声↔无人声","type":"int","min":0,"max":100}]},{"id":"xear_magic_voice","name":"Xear 魔幻音效","scope":"capture","controls":[{"key":"XearSingFX_MagicVoice","label":"魔幻音效","type":"switch"},{"key":"XearSingFX_MagicVoice_Mode","label":"模式","type":"int","min":0,"max":3},{"key":"AIMagicVoice","label":"AI 魔幻音效","type":"switch"}]},{"id":"surround_max","name":"环绕扩增","scope":"playback","controls":[{"key":"SurroundMax","label":"环绕扩增","type":"switch"}]},{"id":"ai_nr_playback","name":"AI 降噪（播放）","scope":"playback","controls":[{"key":"AINoiseReduction","label":"AI 降噪","type":"switch"},{"key":"AINoiseReduction_Level","label":"等级 0-3","type":"int","min":0,"max":3}]},{"id":"ai_nr_capture","name":"AI 降噪（录音）","scope":"capture","controls":[{"key":"AINoiseReduction","label":"AI 降噪","type":"switch"},{"key":"AINoiseReduction_Level","label":"等级 0-3","type":"int","min":0,"max":3}]},{"id":"head_tracking","name":"3D 头追","scope":"playback","controls":[{"key":"HeadTracking","label":"头部追踪","type":"switch"},{"key":"HeadTracking_Reverb","label":"空间混响","type":"switch"}]}])
}

pub fn catalog() -> Value {
    let features = load_json(res_dir().join("docs").join("features.json"), json!({}));
    let mods = features.get("modules").and_then(Value::as_array).cloned().unwrap_or_default();
    let vendor = res_dir().join("data").join("vendor");
    let defprofiles = load_json(vendor.join("DefaultProfiles.json"), json!([]));
    let mut profiles = Vec::new();
    if let Some(arr) = defprofiles.as_array() {
        for p in arr {
            let tpl = p.get("Templates").and_then(Value::as_array).and_then(|a| a.first()).cloned().unwrap_or_else(|| json!({}));
            let pb = tpl.get("PlaybackProperties").cloned().unwrap_or_else(|| json!({}));
            let eq = (1..=10).map(|i| pb.get(format!("EqBnad{}", i)).cloned().unwrap_or(json!(0))).collect::<Vec<_>>();
            profiles.push(json!({
                "name": p.get("ProfileName"), "eq": eq,
                "eq_enabled": pb.get("Equalizer10Bands").cloned().unwrap_or(json!(0)),
                "shifter": pb.get("SpeakerShifter").cloned().unwrap_or(json!(0)),
                "surroundmax": pb.get("SurroundMax").cloned().unwrap_or(json!(0)),
                "brilliant": [pb.get("XearAudioBrilliant"), pb.get("XearAudioBrilliant_Level")],
                "dynamic_bass": [pb.get("XearDynamicBass"), pb.get("XearDynamicBass_Level"), pb.get("XearDynamicBass_Freq")],
                "angles": { "LF_ANGLE": pb.get("LF_ANGLE"), "RF_ANGLE": pb.get("RF_ANGLE"), "C_ANGLE": pb.get("C_ANGLE"),
                            "LS_ANGLE": pb.get("LS_ANGLE"), "RS_ANGLE": pb.get("RS_ANGLE"), "LB_ANGLE": pb.get("LB_ANGLE"), "RB_ANGLE": pb.get("RB_ANGLE") },
            }));
        }
    }
    let counts = json!({
        "rewrite": mods.iter().filter(|m| m.get("reuse").and_then(Value::as_str) == Some("rewrite")).count(),
        "reuse_public_api": mods.iter().filter(|m| m.get("reuse").and_then(Value::as_str) == Some("reuse_public_api")).count(),
        "not_possible": mods.iter().filter(|m| m.get("reuse").and_then(Value::as_str) == Some("not_possible")).count(),
    });
    json!({
        "modules": mods.iter().map(|m| json!({"id": m.get("id"), "name": m.get("name_zh").or(m.get("name")), "source": m.get("source"),
            "impl": m.get("impl"), "reuse": m.get("reuse"), "params": m.get("params")})).collect::<Vec<_>>(),
        "vendor_profiles": profiles,
        "vendor_eq": load_json(vendor.join("EQ2Preset.json"), json!([])),
        "counts": counts,
    })
}

pub fn modules() -> Value {
    let mut cur = crate::audio::active_vendor_profile();
    if cur.is_empty() {
        cur = "Default".to_string();
    }
    let v = crate::audio::vendor_read_all();
    let allp = v
        .get("profiles")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let find = |n: &str| {
        allp.iter()
            .find(|p| p.get("name").and_then(Value::as_str) == Some(n))
            .cloned()
    };
    // Python 语义：当前档位名不存在于 Profiles.json 时回落到 Default，并把 cur 也改成 Default。
    let mut prof = find(&cur);
    if prof.is_none() {
        prof = find("Default");
        if prof.is_some() {
            cur = "Default".to_string();
        }
    }
    let mut live_play = Map::new();
    let mut live_mic = Map::new();
    if let Some(arr) = v.get("effect_status").and_then(Value::as_array) {
        for es in arr {
            let props = es
                .get("data")
                .and_then(|d| d.get("Properties"))
                .and_then(Value::as_object)
                .cloned()
                .unwrap_or_default();
            let file = es.get("file").and_then(Value::as_str).unwrap_or("");
            let dst = if file.contains("Headphone") { &mut live_play } else { &mut live_mic };
            for (k, val) in props {
                dst.insert(k, val);
            }
        }
    }
    let spec = module_spec();
    let mut out = Vec::new();
    if let Some(arr) = spec.as_array() {
        for m in arr {
            let scope = m.get("scope").and_then(Value::as_str).unwrap_or("playback");
            let live_map = if scope == "capture" { &live_mic } else { &live_play };
            let src = prof
                .as_ref()
                .and_then(|p| p.get(if scope == "capture" { "capture" } else { "playback" }));
            let mut vals = Map::new();
            if let Some(ctrls) = m.get("controls").and_then(Value::as_array) {
                for c in ctrls {
                    let key = c.get("key").and_then(Value::as_str).unwrap_or("").to_string();
                    let v = live_map
                        .get(&key)
                        .cloned()
                        .or_else(|| src.and_then(|s| s.get(&key)).cloned());
                    vals.insert(key, v.unwrap_or(Value::Null));
                }
            }
            out.push(json!({"id": m.get("id"), "name": m.get("name"), "scope": scope,
                "controls": m.get("controls"), "values": vals}));
        }
    }
    json!({"profile": cur, "modules": out})
}

// ---------- 注册表小工具（与 Python winreg 读取语义对齐：字符串读到第一个 NUL 为止） ----------

fn reg_wide(x: &str) -> Vec<u16> {
    x.encode_utf16().chain(std::iter::once(0)).collect()
}

fn reg_open(
    hive: windows::Win32::System::Registry::HKEY,
    path: &str,
) -> Option<windows::Win32::System::Registry::HKEY> {
    use windows::core::PCWSTR;
    use windows::Win32::System::Registry::{RegOpenKeyExW, KEY_READ};
    let w = reg_wide(path);
    let mut k = windows::Win32::System::Registry::HKEY::default();
    let rc = unsafe { RegOpenKeyExW(hive, PCWSTR(w.as_ptr()), Some(0), KEY_READ, &mut k) };
    if rc.is_ok() { Some(k) } else { None }
}

fn reg_names(h: windows::Win32::System::Registry::HKEY) -> Vec<String> {
    use windows::core::PWSTR;
    use windows::Win32::System::Registry::RegEnumKeyExW;
    let mut out = Vec::new();
    let mut idx = 0u32;
    loop {
        let mut buf = [0u16; 512];
        let mut n = buf.len() as u32;
        let rc = unsafe {
            RegEnumKeyExW(h, idx, Some(PWSTR(buf.as_mut_ptr())), &mut n, None, None, None, None)
        };
        if rc.is_err() {
            break;
        }
        idx += 1;
        out.push(String::from_utf16_lossy(&buf[..n as usize]));
    }
    out
}

fn reg_raw(h: windows::Win32::System::Registry::HKEY, field: &str) -> String {
    use windows::core::PCWSTR;
    use windows::Win32::System::Registry::{RegQueryValueExW, REG_VALUE_TYPE};
    let f = reg_wide(field);
    let mut buf = [0u16; 2048];
    let mut sz = (buf.len() * 2) as u32;
    let mut ty = REG_VALUE_TYPE::default();
    let rc = unsafe {
        RegQueryValueExW(
            h,
            PCWSTR(f.as_ptr()),
            None,
            Some(&mut ty),
            Some(buf.as_mut_ptr() as *mut u8),
            Some(&mut sz),
        )
    };
    if rc.is_err() {
        return String::new();
    }
    let n = ((sz as usize) / 2).min(buf.len());
    let end = buf[..n].iter().position(|&c| c == 0).unwrap_or(n);
    String::from_utf16_lossy(&buf[..end])
}

fn reg_str(path: &str, field: &str) -> String {
    use windows::Win32::System::Registry::{RegCloseKey, HKEY_LOCAL_MACHINE};
    match reg_open(HKEY_LOCAL_MACHINE, path) {
        Some(k) => {
            let s = reg_raw(k, field);
            unsafe { let _ = RegCloseKey(k); };
            s
        }
        None => String::new(),
    }
}

static DRIVER_CACHE: Mutex<Option<(Instant, Value)>> = Mutex::new(None);

pub fn driver() -> Value {
    {
        if let Ok(g) = DRIVER_CACHE.lock() {
            if let Some((ts, data)) = g.as_ref() {
                if ts.elapsed() < Duration::from_secs(6 * 3600) { return data.clone(); }
            }
        }
    }
    let rows = ureq::get("https://api.dailing.top/front/driverSoftware/list")
        .set("User-Agent", "DHAudioCenter/0.1")
        .timeout(Duration::from_secs(12))
        .call().ok()
        .and_then(|r| r.into_json::<Value>().ok())
        .and_then(|v| v.get("rows").and_then(Value::as_array).cloned())
        .unwrap_or_default();
    let installed = installed_driver();
    let mut sorted = rows.clone();
    sorted.sort_by(|a, b| a.get("releaseDate").and_then(Value::as_str).unwrap_or("").cmp(b.get("releaseDate").and_then(Value::as_str).unwrap_or("")));
    let latest = sorted.last().cloned().unwrap_or(Value::Null);
    let rel = latest.get("releaseDate").and_then(Value::as_str).unwrap_or("").replace('-', "");
    let ins = installed.get("install_date").and_then(Value::as_str).unwrap_or("").to_string();
    let out = json!({
        "installed": installed, "latest": latest,
        "update_available": !rel.is_empty() && !ins.is_empty() && rel > ins,
        "catalog": rows.iter().map(|r| json!({"name": r.get("driverName"), "version": r.get("driverVersion"),
            "size_mb": ((r.get("fileSize").and_then(Value::as_f64).unwrap_or(0.0) / 1048576.0) * 10.0).round() / 10.0,
            "date": r.get("releaseDate"), "url": r.get("downloadUrl")})).collect::<Vec<_>>(),
    });
    if let Ok(mut g) = DRIVER_CACHE.lock() { *g = Some((Instant::now(), out.clone())); }
    out
}

fn installed_driver() -> Value {
    use windows::Win32::System::Registry::{RegCloseKey, HKEY_LOCAL_MACHINE};
    let mut best = json!({});
    for root in [
        r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall",
        r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall",
    ] {
        let k = match reg_open(HKEY_LOCAL_MACHINE, root) { Some(k) => k, None => continue };
        for sub in reg_names(k) {
            if best.get("name").is_some() { break; }
            let sp = format!("{root}\\{sub}");
            let dn = reg_str(&sp, "DisplayName");
            if !dn.to_uppercase().contains("DAILING") { continue; }
            best = json!({"name": dn, "version": reg_str(&sp, "DisplayVersion"),
                "location": reg_str(&sp, "InstallLocation"),
                "install_date": reg_str(&sp, "InstallDate")});
        }
        unsafe { let _ = RegCloseKey(k); };
    }
    best
}

pub fn led() -> Value {
    let cfg = load_json(res_dir().join("data").join("vendor").join("LEDColorArrayConfig.json"), json!({}));
    let raw = cfg.get("ColorArray").and_then(Value::as_array).cloned().unwrap_or_default();
    let colors: Vec<Value> = raw
        .iter()
        .map(|x| match x {
            Value::String(s) => json!(s),
            other => json!(other.to_string()),
        })
        .collect();
    let mut out = json!({"available": !colors.is_empty(), "colors": colors,
        "vid": Value::Null,
        "modes": [{"id":0,"name":"长亮"},{"id":1,"name":"循环变色"},{"id":2,"name":"呼吸"},{"id":3,"name":"心跳"}]});
    if colors.is_empty() {
        out["error"] = json!("LEDColorArrayConfig.json 缺少 ColorArray");
    }
    let st = load_json(res_dir().join("data").join("vendor").join("Settings.json"), json!({}));
    if let Some(v) = st.get("LEDControlDevice_VID") {
        out["vid"] = v.clone();
    }
    out
}

pub fn eqvendor() -> Value {
    let rows = load_json(res_dir().join("data").join("vendor").join("EQ2Preset.json"), json!([]));
    let mut out = rows.as_array().cloned().unwrap_or_default().iter().map(|r| json!({
        "index": r.get("Index"), "gain": r.get("Gain"), "freq": r.get("Frequency"),
        "q": r.get("Quality Factor"), "filter": r.get("Filter Type")})).collect::<Vec<_>>();
    out.sort_by(|a, b| a.get("index").and_then(Value::as_i64).unwrap_or(0).cmp(&b.get("index").and_then(Value::as_i64).unwrap_or(0)));
    json!({"ok": true, "presets": out})
}

fn hub_exe() -> String {
    let pf = std::env::var("ProgramFiles").unwrap_or_else(|_| r"C:\Program Files".to_string());
    let pf86 = std::env::var("ProgramFiles(x86)").unwrap_or_else(|_| r"C:\Program Files (x86)".to_string());
    let mut cands = vec![
        r"D:\DAILING HUB\dailing_hub.exe".to_string(),
        format!(r"{pf}\DAILING HUB\dailing_hub.exe"),
        format!(r"{pf}\DaiLing HUB\dailing_hub.exe"),
        format!(r"{pf86}\DAILING HUB\dailing_hub.exe"),
        format!(r"{pf86}\DaiLing HUB\dailing_hub.exe"),
    ];
    cands.dedup();
    for p in cands {
        if std::path::Path::new(&p).is_file() { return p; }
    }
    String::new()
}

fn hub_features() -> Value {
    json!([
        {"id": "ai_eq", "name": "AI EQ", "status": "hub_only",
         "evidence": "app.so: ai_eq_state / ai_eq_bloc / EqUserConfigDto / eq_community",
         "note": "曲线推荐与社区配置由 HUB 的云端/模型提供；本应用已有 10 段 EQ + 原厂 12 组 + 自定义预设。"},
        {"id": "anc", "name": "ANC 模式段", "status": "hub_only",
         "evidence": "app.so: AncMode / AncModeSegment",
         "note": "走 HUB 自有 HID 报文，旧版 DAILING Audio Center 无此功能。"},
        {"id": "spatial", "name": "空间音频页", "status": "partial",
         "evidence": "app.so: spatialAudio / spatialRoomSize / spatial_page.dart",
         "note": "本应用用「7.1 虚拟音箱位移 + 头追开关 + 环境仿真」覆盖同等能力。"},
        {"id": "asr_tts", "name": "离线 ASR / TTS", "status": "hub_only",
         "evidence": "onnxruntime.dll + sherpa-onnx-c-api.dll；模型从阿里云 OSS ota_models 拉取",
         "note": "需要 HUB 的 onnx/sherpa 模型与推理管线。"},
        {"id": "dongle_ota", "name": "加密狗固件 OTA", "status": "hub_only",
         "evidence": "libdongle.dll: ota_update_client / ota_update_dongle / ota_update_dongle_single_post",
         "note": "需加密狗 HID 分块协议与官方固件包。"},
    ])
}

pub fn hub() -> Value {
    let exe = hub_exe();
    let mut info = json!({"ok": true, "exe": exe, "found": !exe.is_empty(), "features": hub_features()});
    if !exe.is_empty() {
        if let Ok(m) = std::fs::metadata(&exe) {
            info["size"] = json!(m.len());
            if let Ok(t) = m.modified() {
                info["mtime"] = json!(fmt_local_time(t));
            }
        }
    }
    info
}

fn fmt_local_time(t: std::time::SystemTime) -> String {
    use windows::Win32::Foundation::{FILETIME, SYSTEMTIME};
    use windows::Win32::Storage::FileSystem::FileTimeToLocalFileTime;
    use windows::Win32::System::Time::FileTimeToSystemTime;
    let secs = t.duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0) as i128;
    let ft100 = (secs + 11_644_473_600) as u64 * 10_000_000;
    let ft = FILETIME { dwLowDateTime: (ft100 & 0xFFFF_FFFF) as u32, dwHighDateTime: (ft100 >> 32) as u32 };
    let mut local = FILETIME::default();
    let mut st = SYSTEMTIME::default();
    unsafe {
        let _ = FileTimeToLocalFileTime(&ft, &mut local);
        let _ = FileTimeToSystemTime(&local, &mut st);
    }
    format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}", st.wYear, st.wMonth, st.wDay, st.wHour, st.wMinute, st.wSecond)
}

pub fn firmware() -> Value {
    let h = hub();
    let d = driver();
    let latest = d.get("latest").cloned().unwrap_or(Value::Null);
    json!({"hub": h.get("exe").cloned().unwrap_or(json!("")),
        "hub_found": h.get("found").cloned().unwrap_or(json!(false)),
        "latest": {"name": latest.get("driverName"), "version": latest.get("driverVersion"), "date": latest.get("releaseDate"), "url": latest.get("downloadUrl")},
        "fields": ["ProjectID","ModelName","FirmwareVersion","FirmwareType"], "battery": null, "battery_threshold": 50,
        "write_supported": false,
        "note": "只做检测、下载与文件校验。刷写走厂商 HID（CmFirmwareUpdateSDK / Bootloader），本应用不持有该协议。"})
}

/// 从注册表 USB 枚举里取第一个 DAILING 复合设备的 VID/PID/REV（bcdDevice → major.minor）。
pub fn usb_info() -> Value {
    use windows::Win32::System::Registry::{RegCloseKey, HKEY_LOCAL_MACHINE};
    let base = r"SYSTEM\CurrentControlSet\Enum\USB";
    let root = match reg_open(HKEY_LOCAL_MACHINE, base) {
        Some(k) => k,
        None => return json!({"ok": false, "error": "无法打开注册表 SYSTEM\\CurrentControlSet\\Enum\\USB"}),
    };
    let needle = "VID_3654".to_uppercase();
    let names = reg_names(root);
    let mut hit: Option<Value> = None;
    for name in names {
        if !name.to_uppercase().contains(&needle) { continue; }
        let sub_path = format!(r"{base}\{name}");
        let sub = match reg_open(HKEY_LOCAL_MACHINE, &sub_path) { Some(k) => k, None => continue };
        for inst in reg_names(sub) {
            let ik = match reg_open(HKEY_LOCAL_MACHINE, &format!(r"{sub_path}\{inst}")) { Some(k) => k, None => continue };
            let hw = reg_raw(ik, "HardwareID");
            unsafe { let _ = RegCloseKey(ik); };
            let (rev, fw) = parse_rev(&hw);
            hit = Some(json!({"ok": true, "id": name, "instance": inst, "rev": rev, "firmware": fw}));
            break;
        }
        unsafe { let _ = RegCloseKey(sub); };
        if hit.is_some() { break; }
    }
    unsafe { let _ = RegCloseKey(root); };
    hit.unwrap_or_else(|| json!({"ok": false, "error": format!("未找到 {needle} USB 设备")}))
}

/// 复刻 `re.search(r"REV_([0-9A-Fa-f]{4})")`，并把 4 位十六进制拆成 major.minor（major 取高字节）。
fn parse_rev(s: &str) -> (String, String) {
    let b: Vec<char> = s.chars().collect();
    let mut i = 0usize;
    while i + 8 <= b.len() {
        if b[i] == 'R' && b[i + 1] == 'E' && b[i + 2] == 'V' && b[i + 3] == '_' {
            let hex: String = b[i + 4..i + 8].iter().collect();
            if hex.chars().all(|c| c.is_ascii_hexdigit()) {
                let v = u32::from_str_radix(&hex, 16).unwrap_or(0);
                return (hex, format!("{}.{:02}", v >> 8, v & 0xFF));
            }
        }
        i += 1;
    }
    (String::new(), String::new())
}

pub fn deviceinfo() -> Value {
    json!({"ok": true, "usb": usb_info(), "hub": hub().get("exe").cloned().unwrap_or(json!(""))})
}

/// 当前前台窗口的进程映像名（Python foreground_exe 的等价实现）。
fn foreground_exe() -> String {
    use windows::core::PWSTR;
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
    unsafe {
        let hwnd = GetForegroundWindow();
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == 0 { return String::new(); }
        let h = match OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
            Ok(h) => h,
            Err(_) => return String::new(),
        };
        let mut buf = [0u16; 1024];
        let mut n = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut n).is_ok();
        let _ = CloseHandle(h);
        if !ok || n == 0 { return String::new(); }
        let full = String::from_utf16_lossy(&buf[..n as usize]);
        std::path::Path::new(&full)
            .file_name()
            .map(|x| x.to_string_lossy().to_string())
            .unwrap_or_default()
    }
}

pub fn autoswitch() -> Value {
    let mut names: Vec<String> = Vec::new();
    if let Some(o) = crate::runtime::presets().as_object() {
        names.extend(o.keys().cloned());
    }
    if let Some(arr) = catalog().get("vendor_profiles").and_then(Value::as_array) {
        for p in arr {
            if let Some(n) = p.get("name").and_then(Value::as_str) {
                names.push(n.to_string());
            }
        }
    }
    names.sort();
    names.dedup();
    json!({"ok": true, "config": crate::audio::load_autoswitch(),
        "foreground": foreground_exe(), "presets": names})
}
pub fn save_autoswitch(cfg: &Value) -> Value {
    match crate::audio::save_autoswitch(cfg) { Ok(v) => v, Err(e) => json!({"ok": false, "error": e}) }
}

pub fn i18n() -> Value {
    let lang = crate::audio::i18n_lang();
    let path = res_dir().join("data").join("i18n.json");
    let data = load_json(path, json!({}));
    let locales = data.get("locales").and_then(Value::as_array).cloned().unwrap_or_else(|| vec![json!("zh-CN")]);
    let mut strings = crate::i18n::fallback_strings();
    for k in ["zh-CN", &lang] {
        if let Some(o) = data.get("strings").and_then(|s| s.get(k)).and_then(Value::as_object) {
            for (key, val) in o { strings.insert(key.clone(), val.clone()); }
        }
        if let Some(o) = data.get("ui").and_then(|s| s.get(k)).and_then(Value::as_object) {
            for (key, val) in o { strings.insert(key.clone(), val.clone()); }
        }
    }
    json!({"ok": true, "lang": lang, "languages": locales, "displayNames": data.get("displayNames").cloned().unwrap_or(json!({})), "strings": strings})
}
