//! Windows Core Audio endpoint control + local/vendor JSON stores.
//!
//! Rust port of `app/winendpoint.py`, `app/vendorstore.py`, and the storage/watch
//! helpers in `app/server.py` + `app/endpoint_notify.py`. All COM calls happen
//! inside this process via `windows` crate MMDevice interfaces; no external
//! interpreter or script is invoked.

use serde_json::{json, Map, Value};
use std::ffi::c_void;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

#[cfg(windows)]
mod win {
    use std::ffi::c_void;
    use windows::core::GUID;
    use windows::Win32::Media::Audio::EDataFlow;

    #[repr(C)]
    pub(super) struct RawIUnknownVtbl {
        pub query_interface: unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> windows::core::HRESULT,
        pub add_ref: unsafe extern "system" fn(*mut c_void) -> u32,
        pub release: unsafe extern "system" fn(*mut c_void) -> u32,
    }

    pub(super) unsafe fn raw_release(ptr: *mut c_void) -> u32 {
        if ptr.is_null() {
            return 0;
        }
        let vtbl = &*(*(ptr as *mut *const RawIUnknownVtbl));
        unsafe { (vtbl.release)(ptr) }
    }

    pub(super) unsafe fn raw_co_create_instance(
        clsid: *const GUID,
        iid: *const GUID,
        out: *mut *mut c_void,
    ) -> windows::core::HRESULT {
        // 注意：ole32 的真实导出名是 CoCreateInstance（早期写成 CoCreateInstanceRaw
        // 会让加载器在进程映像里找不到入口点，启动即弹 Entry Point Not Found）。
        windows::core::link!("ole32.dll" "system" fn CoCreateInstance(
            rclsid: *const GUID,
            punkouter: *mut c_void,
            dwclscontext: u32,
            riid: *const GUID,
            ppv: *mut *mut c_void,
        ) -> windows::core::HRESULT);
        unsafe { CoCreateInstance(clsid, std::ptr::null_mut(), 1, iid, out) }
    }
    pub(super) const CLSID_MMDEVICE_ENUMERATOR: GUID =
        GUID::from_u128(0xbcde0395_e52f_467c_8e3d_c4579291692e);
    pub(super) const CLSID_POLICY_CONFIG_CLIENT: GUID =
        GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);
    pub(super) const IID_IPOLICY_CONFIG: GUID = GUID::from_u128(0xf8679f50_850a_41cf_9c72_430f290290c8);

    pub(super) const PKEY_FRIENDLY_NAME: windows::Win32::Foundation::PROPERTYKEY =
        windows::Win32::Foundation::PROPERTYKEY {
            fmtid: GUID::from_u128(0xa45c254e_df1c_4efd_8020_67d146a850e0),
            pid: 14,
        };
    pub(super) const PKEY_DEVICE_DESC: windows::Win32::Foundation::PROPERTYKEY =
        windows::Win32::Foundation::PROPERTYKEY {
            fmtid: GUID::from_u128(0xa45c254e_df1c_4efd_8020_67d146a850e0),
            pid: 2,
        };

    pub(super) const E_RENDER: EDataFlow = EDataFlow(0);
}

#[cfg(windows)]
use windows::core::{GUID, PCWSTR, PWSTR};
#[cfg(windows)]
use windows::Win32::Media::Audio::Endpoints::{IAudioEndpointVolume, IAudioMeterInformation};
#[cfg(windows)]
use windows::Win32::Media::Audio::{
    AUDCLNT_SHAREMODE_SHARED, IAudioClient, IMMDevice, IMMDeviceCollection, IMMDeviceEnumerator,
    DEVICE_STATE, DEVICE_STATE_ACTIVE, DEVICE_STATE_DISABLED, DEVICE_STATE_NOTPRESENT,
    DEVICE_STATE_UNPLUGGED, DEVICE_STATEMASK_ALL, ERole, PKEY_AudioEndpoint_Disable_SysFx,
    WAVEFORMATEX,
};
#[cfg(windows)]
use windows::Win32::System::Com::StructuredStorage::PropVariantClear;
#[cfg(windows)]
use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
#[cfg(windows)]
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_INPROC_SERVER,
    COINIT_APARTMENTTHREADED, STGM_READ,
};
#[cfg(windows)]
use windows::Win32::System::Variant::VT_LPWSTR;
#[cfg(windows)]
use win::{
    raw_co_create_instance, raw_release, CLSID_MMDEVICE_ENUMERATOR, CLSID_POLICY_CONFIG_CLIENT,
    E_RENDER, IID_IPOLICY_CONFIG, PKEY_DEVICE_DESC, PKEY_FRIENDLY_NAME,
};
const ROLE_NAMES: [&str; 3] = ["console", "multimedia", "communications"];

fn now_local() -> String {
    #[cfg(windows)]
    {
        use windows::Win32::Foundation::{FILETIME, SYSTEMTIME};
        use windows::Win32::System::Time::{
            GetTimeZoneInformation, SystemTimeToTzSpecificLocalTime, TIME_ZONE_INFORMATION,
        };
        windows::core::link!("kernel32.dll" "system" fn GetSystemTimeAsFileTime(lpfiletime: *mut FILETIME));
        let mut ft = FILETIME::default();
        unsafe { GetSystemTimeAsFileTime(&mut ft) };
        let mut utc = SYSTEMTIME::default();
        if unsafe { windows::Win32::System::Time::FileTimeToSystemTime(&ft, &mut utc) }.is_err() {
            return String::new();
        }
        let mut tzi = TIME_ZONE_INFORMATION::default();
        let _ = unsafe { GetTimeZoneInformation(&mut tzi) };
        let mut local = SYSTEMTIME::default();
        if unsafe { SystemTimeToTzSpecificLocalTime(Some(&tzi), &utc, &mut local) }.is_err() {
            local = utc;
        }
        return format!(
            "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
            local.wYear, local.wMonth, local.wDay, local.wHour, local.wMinute, local.wSecond
        );
    }
    #[cfg(not(windows))]
    {
        let secs = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let mut t = (secs as i64) % 86400;
        if t < 0 {
            t += 86400;
        }
        let days = (secs / 86400) as i64;
        let (y, mo, d) = civil_from_days(days + 719468);
        format!(
            "{y:04}-{mo:02}-{d:02} {:02}:{:02}:{:02}",
            t / 3600,
            (t % 3600) / 60,
            t % 60
        )
    }
}

fn stamp() -> String {
    now_local().replace(['-', ' ', ':'], "")
}

#[cfg(not(windows))]
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = (z - era * 146097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (y + if m <= 2 { 1 } else { 0 }, m as u32, d as u32)
}

// ---------------------------------------------------------------------------
// Data paths / JSON helpers (DH_DATA_DIR, SOMIC_DAILING_ROOT)
// ---------------------------------------------------------------------------

/// Writable application data directory: `DH_DATA_DIR` or `%APPDATA%\top.dailing.dh-audio-center`.
pub fn data_dir() -> PathBuf {
    if let Ok(v) = std::env::var("DH_DATA_DIR") {
        if !v.trim().is_empty() {
            return PathBuf::from(v);
        }
    }
    appdata_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("top.dailing.dh-audio-center")
}

fn appdata_dir() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(PathBuf::from).filter(|p| !p.as_os_str().is_empty())
}

fn program_data_dir() -> PathBuf {
    std::env::var_os("PROGRAMDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\ProgramData"))
}

/// Vendor contract root (`C:\ProgramData\SOMIC\DAILING`, overridable).
pub fn vendor_root() -> PathBuf {
    if let Ok(v) = std::env::var("SOMIC_DAILING_ROOT") {
        if !v.trim().is_empty() {
            return PathBuf::from(v);
        }
    }
    program_data_dir().join("SOMIC").join("DAILING")
}

pub fn vendor_backup_dir() -> PathBuf {
    data_dir().join("vendor_backup")
}

pub fn user_profiles_dir() -> PathBuf {
    data_dir().join("user_profiles")
}

pub fn eq_preset_file() -> PathBuf {
    data_dir().join("eq_presets.json")
}

pub fn autoswitch_file() -> PathBuf {
    data_dir().join("autoswitch.json")
}

pub fn i18n_state_file() -> PathBuf {
    data_dir().join("i18n_state.json")
}

pub fn endpoint_list_paths() -> (PathBuf, PathBuf) {
    let root = vendor_root();
    (
        root.join("EndpointListOrder.json"),
        root.join("EndpointListShow.json"),
    )
}

fn read_text_utf8_bom(path: &Path) -> Result<String, String> {
    let mut bytes = fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        bytes.drain(..3);
    }
    String::from_utf8(bytes).map_err(|e| format!("{}: {e}", path.display()))
}

fn atomic_write(path: &Path, text: &str, bom: bool) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }
    let tmp = PathBuf::from(format!("{}.tmp", path.display()));
    {
        let mut f = File::create(&tmp).map_err(|e| format!("{}: {e}", tmp.display()))?;
        if bom {
            f.write_all(&[0xEF, 0xBB, 0xBF])
                .map_err(|e| format!("{}: {e}", tmp.display()))?;
        }
        f.write_all(text.as_bytes())
            .map_err(|e| format!("{}: {e}", tmp.display()))?;
        f.flush().map_err(|e| format!("{}: {e}", tmp.display()))?;
    }
    fs::rename(&tmp, path).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(())
}

fn to_string_pretty(value: &Value) -> Result<String, String> {
    serde_json::to_string_pretty(value).map(|s| format!("{s}\n")).map_err(|e| e.to_string())
}

/// Load JSON (UTF-8 with optional BOM), returning `default` on missing/invalid files.
pub fn load_json(path: impl AsRef<Path>, default: Value) -> Value {
    let path = path.as_ref();
    match read_text_utf8_bom(path).and_then(|s| {
        serde_json::from_str::<Value>(&s).map_err(|e| format!("{}: {e}", path.display()))
    }) {
        Ok(v) => v,
        Err(_) => default,
    }
}

/// Atomically save JSON with `.tmp` + rename (UTF-8, no BOM).
pub fn save_json(path: impl AsRef<Path>, value: Value) -> Result<(), String> {
    let text = to_string_pretty(&value)?;
    atomic_write(path.as_ref(), &text, false)
}

fn sha256(path: &Path) -> String {
    #[cfg(windows)]
    {
        use windows::Win32::Security::Cryptography::{
            CryptAcquireContextW, CryptCreateHash, CryptDestroyHash, CryptGetHashParam,
            CryptHashData, CryptReleaseContext, CALG_SHA_256, CRYPT_VERIFYCONTEXT,
        };
        let bytes = match fs::read(path) {
            Ok(b) => b,
            Err(_) => return String::new(),
        };
        let mut prov: usize = 0;
        if unsafe { CryptAcquireContextW(&mut prov, None, None, 24, CRYPT_VERIFYCONTEXT) }.is_err() {
            return String::new();
        }
        let mut hash: usize = 0;
        if unsafe { CryptCreateHash(prov, CALG_SHA_256, 0, 0, &mut hash) }.is_err() {
            let _ = unsafe { CryptReleaseContext(prov, 0) };
            return String::new();
        }
        let ok = unsafe { CryptHashData(hash, &bytes, 0) };
        let mut digest = [0u8; 32];
        let mut len = 32u32;
        let got = ok.and_then(|_| {
            unsafe { CryptGetHashParam(hash, 2, Some(digest.as_mut_ptr()), &mut len, 0) }
        });
        let _ = unsafe { CryptDestroyHash(hash) };
        let _ = unsafe { CryptReleaseContext(prov, 0) };
        return match got {
            Ok(()) => digest.iter().map(|b| format!("{b:02x}")).collect(),
            Err(_) => String::new(),
        };
    }
    #[cfg(not(windows))]
    {
        let _ = path;
        String::new()
    }
}

fn sanitize_name(name: &str) -> String {
    name.chars()
        .map(|c| {
            if matches!(c, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|') {
                '_'
            } else {
                c
            }
        })
        .collect::<String>()
        .trim()
        .chars()
        .take(48)
        .collect()
}

// ---------------------------------------------------------------------------
// JSON store operations (profiles, EQ presets, autoswitch, endpointlist, i18n)
// ---------------------------------------------------------------------------

pub fn user_profile_path(name: &str) -> (PathBuf, String) {
    let safe = sanitize_name(name);
    (user_profiles_dir().join(format!("{safe}.json")), safe)
}

pub fn list_user_profiles() -> Value {
    let mut out = Vec::new();
    if let Ok(rd) = fs::read_dir(user_profiles_dir()) {
        let mut paths: Vec<PathBuf> = rd.filter_map(|e| e.ok().map(|e| e.path())).collect();
        paths.sort();
        for p in paths {
            if p.extension().and_then(|s| s.to_str()) != Some("json") {
                continue;
            }
            let d = load_json(&p, Value::Null);
            if !d.is_object() {
                continue;
            }
            let fallback = p
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_string();
            out.push(json!({
                "name": d.get("name").and_then(Value::as_str).unwrap_or(&fallback),
                "saved_at": d.get("saved_at").and_then(Value::as_str).unwrap_or(""),
                "source_profile": d.get("source_profile").and_then(Value::as_str).unwrap_or(""),
                "playback_keys": d.get("playback").and_then(Value::as_object).map(|m| m.len()).unwrap_or(0),
                "capture_keys": d.get("capture").and_then(Value::as_object).map(|m| m.len()).unwrap_or(0),
            }));
        }
    }
    json!(out)
}

pub fn save_user_profile_snapshot(name: &str, snap: Value) -> Result<Value, String> {
    let (path, safe) = user_profile_path(name);
    if safe.is_empty() {
        return Err("配置档名称不能为空".into());
    }
    save_json(&path, snap)?;
    Ok(json!({"ok": true, "name": safe, "path": path.display().to_string()}))
}

pub fn delete_user_profile(name: &str) -> Result<String, String> {
    let (path, safe) = user_profile_path(name);
    if safe.is_empty() {
        return Err("配置档名称不能为空".into());
    }
    if !path.is_file() {
        return Err("配置档不存在".into());
    }
    fs::remove_file(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(safe)
}

pub fn eq_store() -> Map<String, Value> {
    let v = load_json(eq_preset_file(), json!({}));
    v.as_object().cloned().unwrap_or_default()
}

pub fn write_eq_store(store: &Map<String, Value>) -> Result<(), String> {
    save_json(eq_preset_file(), Value::Object(store.clone()))
}

pub fn list_eq_presets() -> Value {
    let mut out: Vec<Value> = eq_store()
        .iter()
        .filter_map(|(name, v)| {
            let v = v.as_object()?;
            Some(json!({
                "name": name,
                "bands": v.get("bands").cloned().unwrap_or_else(|| json!([0,0,0,0,0,0,0,0,0,0])),
                "enabled": v.get("enabled").and_then(Value::as_bool).unwrap_or(false),
                "saved_at": v.get("saved_at").and_then(Value::as_str).unwrap_or(""),
            }))
        })
        .collect();
    out.sort_by(|a, b| {
        b.get("saved_at")
            .and_then(Value::as_str)
            .unwrap_or("")
            .cmp(a.get("saved_at").and_then(Value::as_str).unwrap_or(""))
    });
    json!(out)
}

pub fn save_eq_preset(name: &str, bands: Option<&[f64]>, enabled: bool) -> Result<Value, String> {
    let clean: String = name.trim().chars().take(32).collect();
    if clean.is_empty() {
        return Err("预设名称不能为空".into());
    }
    let mut vals: Vec<f64> = bands
        .unwrap_or(&[])
        .iter()
        .take(10)
        .map(|x| (x.clamp(-6.0, 6.0) * 10.0).round() / 10.0)
        .collect();
    while vals.len() < 10 {
        vals.push(0.0);
    }
    let mut store = eq_store();
    let overwrite = store.contains_key(&clean);
    store.insert(
        clean.clone(),
        json!({"bands": vals, "enabled": enabled, "saved_at": now_local()}),
    );
    write_eq_store(&store)?;
    Ok(json!({
        "ok": true, "name": clean, "bands": vals, "overwrite": overwrite, "count": store.len()
    }))
}

pub fn delete_eq_preset(name: &str) -> Result<Value, String> {
    let clean = name.trim();
    let mut store = eq_store();
    if store.remove(clean).is_none() {
        return Err("预设不存在".into());
    }
    write_eq_store(&store)?;
    Ok(json!({"ok": true, "name": clean, "count": store.len()}))
}

pub fn load_autoswitch() -> Value {
    let mut cfg = load_json(autoswitch_file(), json!({}));
    if let Some(obj) = cfg.as_object_mut() {
        obj.entry("enabled").or_insert_with(|| json!(false));
        obj.entry("rules").or_insert_with(|| json!([]));
    } else {
        cfg = json!({"enabled": false, "rules": []});
    }
    cfg
}

pub fn save_autoswitch(cfg: &Value) -> Result<Value, String> {
    save_json(autoswitch_file(), cfg.clone())?;
    Ok(cfg.clone())
}

pub fn api_endpointlist() -> Value {
    let (order_p, show_p) = endpoint_list_paths();
    json!({
        "ok": true,
        "order": load_json(&order_p, json!({})),
        "show": load_json(&show_p, json!({})),
        "files": {"order": order_p.display().to_string(), "show": show_p.display().to_string()},
    })
}

pub fn save_endpointlist(order: &Value, show: &Value) -> Result<Value, String> {
    if !order.is_object() || !show.is_object() {
        return Err("order/show 必须是对象".into());
    }
    if order.as_object().map(|m| m.len()).unwrap_or(0) > 64
        || show.as_object().map(|m| m.len()).unwrap_or(0) > 64
    {
        return Err("条目过多".into());
    }
    let (order_p, show_p) = endpoint_list_paths();
    let dst = vendor_backup_dir().join(format!("endpointlist-{}", stamp()));
    fs::create_dir_all(&dst).map_err(|e| format!("{}: {e}", dst.display()))?;
    for p in [&order_p, &show_p] {
        if p.is_file() {
            let _ = fs::copy(p, dst.join(p.file_name().unwrap_or_default()));
        }
    }
    for (p, obj) in [(&order_p, order), (&show_p, show)] {
        atomic_write(p, &to_string_pretty(obj)?, true)?;
    }
    Ok(json!({
        "ok": true, "backup": dst.display().to_string(), "order": order, "show": show
    }))
}

pub fn i18n_lang() -> String {
    let st = load_json(i18n_state_file(), json!({}));
    let lang = st.get("lang").and_then(Value::as_str).unwrap_or("zh-CN").to_string();
    if lang == "zh-CN" {
        return lang;
    }
    let locales = i18n_file()
        .and_then(|p| load_json(p, json!({})).get("locales").cloned())
        .and_then(|v| v.as_array().cloned())
        .unwrap_or_default();
    if locales.iter().any(|x| x.as_str() == Some(lang.as_str())) {
        lang
    } else {
        "zh-CN".into()
    }
}

fn i18n_file() -> Option<PathBuf> {
    let candidate = if std::env::var_os("DH_DATA_DIR").is_some() {
        data_dir().join("i18n.json")
    } else {
        std::env::current_exe()
            .ok()
            .and_then(|e| e.parent().map(|p| p.join("data").join("i18n.json")))
            .unwrap_or_else(|| PathBuf::from("data/i18n.json"))
    };
    if candidate.is_file() {
        return Some(candidate);
    }
    let fallback = std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(|p| p.join("data").join("i18n.json")))
        .unwrap_or_else(|| PathBuf::from("data/i18n.json"));
    if fallback.is_file() {
        Some(fallback)
    } else {
        None
    }
}

pub fn set_i18n_lang(lang: &str) -> Result<String, String> {
    let locales = i18n_file()
        .and_then(|p| load_json(p, json!({})).get("locales").cloned())
        .and_then(|v| v.as_array().cloned())
        .unwrap_or_else(|| vec![json!("zh-CN")]);
    if !locales.iter().any(|x| x.as_str() == Some(lang)) {
        return Err(format!("不支持的语言 {lang}"));
    }
    save_json(i18n_state_file(), json!({"lang": lang}))?;
    Ok(lang.to_string())
}

// ---------------------------------------------------------------------------
// vendorstore.py port: C:\ProgramData\SOMIC\DAILING live contract
// ---------------------------------------------------------------------------

pub fn vendor_backup(tag: &str) -> Vec<String> {
    let dst = vendor_backup_dir().join(format!("{tag}-{}", stamp()));
    let mut out = Vec::new();
    for rel in [
        "Profiles.json".to_string(),
        "Settings.json".to_string(),
        r"EffectStatus\EffectStatus_0x3654_0x4255_CJT_Headphone.json".to_string(),
        r"EffectStatus\EffectStatus_0x3654_0x4255_CJT_Microphone.json".to_string(),
    ] {
        let src = vendor_root().join(&rel);
        if src.is_file() {
            let target = dst.join(&rel);
            if let Some(parent) = target.parent() {
                let _ = fs::create_dir_all(parent);
            }
            if fs::copy(&src, &target).is_ok() {
                out.push(target.display().to_string());
            }
        }
    }
    out
}

pub fn vendor_read_all() -> Value {
    let root = vendor_root();
    let mut res = json!({"root": root.display().to_string(), "available": root.is_dir()});

    let prof_p = root.join("Profiles.json");
    match read_text_utf8_bom(&prof_p).and_then(|s| {
        serde_json::from_str::<Value>(&s).map_err(|e| format!("{}: {e}", prof_p.display()))
    }) {
        Ok(Value::Array(items)) => {
            let mut profiles = Vec::new();
            for p in items {
                let tpl = p.get("Templates").and_then(Value::as_array).and_then(|a| a.first());
                profiles.push(json!({
                    "name": p.get("ProfileName"),
                    "vendor_id": tpl.and_then(|t| t.get("VendorID")),
                    "product_id": tpl.and_then(|t| t.get("ProductID")),
                    "playback": tpl.and_then(|t| t.get("PlaybackProperties")).cloned().unwrap_or_else(|| json!({})),
                    "capture": tpl.and_then(|t| t.get("CaptureProperties")).cloned().unwrap_or_else(|| json!({})),
                }));
            }
            res["profiles"] = json!(profiles);
        }
        Ok(_) => res["profiles"] = json!([]),
        Err(e) => {
            res["profiles"] = json!([]);
            res["profiles_error"] = json!(e);
        }
    }

    let mut effect_files: Vec<PathBuf> = fs::read_dir(root.join("EffectStatus"))
        .map(|rd| {
            rd.filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("json"))
                .collect()
        })
        .unwrap_or_default();
    effect_files.sort();
    let mut effects = Vec::new();
    for p in effect_files {
        match read_text_utf8_bom(&p).and_then(|s| {
            serde_json::from_str::<Value>(&s).map_err(|e| format!("{}: {e}", p.display()))
        }) {
            Ok(data) => effects.push(json!({
                "file": p.file_name().and_then(|s| s.to_str()).unwrap_or(""),
                "data": data,
            })),
            Err(e) => {
                res["effect_status_error"] = json!(e);
                break;
            }
        }
    }
    res["effect_status"] = json!(effects);

    let settings_p = root.join("Settings.json");
    match read_text_utf8_bom(&settings_p).and_then(|s| {
        serde_json::from_str::<Value>(&s).map_err(|e| format!("{}: {e}", settings_p.display()))
    }) {
        Ok(v) => res["settings"] = v,
        Err(e) => {
            res["settings"] = json!({});
            res["settings_error"] = json!(e);
        }
    }
    res["hashes"] = json!({
        "Profiles.json": sha256(&prof_p),
        "Settings.json": sha256(&settings_p),
    });
    let names: Vec<&str> = res["profiles"]
        .as_array()
        .map(|a| a.iter().filter_map(|x| x.get("name").and_then(Value::as_str)).collect())
        .unwrap_or_default();
    let cur = res["settings"]
        .get("CurrentProfileName")
        .and_then(Value::as_str)
        .unwrap_or("");
    res["effective_profile"] = json!(if names.contains(&cur) {
        cur
    } else if names.contains(&"Default") {
        "Default"
    } else {
        ""
    });
    res
}

pub fn active_vendor_profile() -> String {
    vendor_read_all()["settings"]
        .get("CurrentProfileName")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string()
}

pub fn vendor_set_props(
    props: &Map<String, Value>,
    live_only: bool,
    profile: Option<&str>,
    tag: &str,
    scope: Option<&str>,
) -> Result<Value, String> {
    let backups = vendor_backup(tag);
    let mut written = Vec::new();
    if live_only {
        let dir = vendor_root().join("EffectStatus");
        let mut files: Vec<PathBuf> = fs::read_dir(&dir)
            .map(|rd| rd.filter_map(|e| e.ok().map(|e| e.path())).collect())
            .unwrap_or_default();
        files.sort();
        for p in files {
            if p.extension().and_then(|s| s.to_str()) != Some("json") {
                continue;
            }
            let name = p.file_name().and_then(|s| s.to_str()).unwrap_or("");
            let is_mic = name.contains("Microphone");
            if scope == Some("playback") && is_mic || scope == Some("capture") && !is_mic {
                continue;
            }
            let mut data = load_json(&p, json!({}));
            if !data.is_object() {
                data = json!({});
            }
            let obj = data.as_object_mut().unwrap();
            let mut pm = obj
                .get("Properties")
                .and_then(Value::as_object)
                .cloned()
                .unwrap_or_default();
            for (k, v) in props {
                pm.insert(k.clone(), v.clone());
            }
            obj.insert("Properties".into(), Value::Object(pm));
            atomic_write(&p, &to_string_pretty(&data)?, false)?;
            written.push(json!(name));
        }
    }
    if let Some(profile_name) = profile {
        let prof_p = vendor_root().join("Profiles.json");
        let mut prof = load_json(&prof_p, json!([]));
        {
            let arr = prof
                .as_array_mut()
                .ok_or_else(|| "Profiles.json 格式错误".to_string())?;
            // "*" = 全部档位。0.4.14 的「关闭 3D 空间音场」要把四个场景档位一起清零，
            // 否则用户切成 MOBA/MMORPG 时混响与 7.1 环绕又会被带回来。
            if profile_name == "*" {
                for item in arr.iter_mut() {
                    apply_profile_props(item, props, scope)?;
                    let name = item
                        .get("ProfileName")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string();
                    written.push(json!(format!("Profiles.json:{name}")));
                }
            } else {
                let hit = arr.iter_mut().find(|x| {
                    x.get("ProfileName").and_then(Value::as_str) == Some(profile_name)
                });
                let Some(hit) = hit else {
                    return Ok(json!({
                        "ok": false,
                        "error": format!("未知档位 {profile_name}"),
                        "backups": backups,
                    }));
                };
                apply_profile_props(hit, props, scope)?;
                written.push(json!(format!("Profiles.json:{profile_name}")));
            }
        }
        atomic_write(&prof_p, &to_string_pretty(&prof)?, false)?;
    }
    Ok(json!({
        "ok": true,
        "written": written,
        "backups": backups,
        "hashes": {"Profiles.json": sha256(&vendor_root().join("Profiles.json"))},
    }))
}

/// 把 props 合并进单个档位模板：只覆盖模板里已存在的键，避免写入厂商不认识的字段。
fn apply_profile_props(
    item: &mut Value,
    props: &Map<String, Value>,
    scope: Option<&str>,
) -> Result<(), String> {
    let tpl = item
        .get_mut("Templates")
        .and_then(Value::as_array_mut)
        .and_then(|a| a.first_mut())
        .ok_or_else(|| "档位缺少 Templates".to_string())?;
    let obj = tpl.as_object_mut().ok_or_else(|| "模板不是对象".to_string())?;
    let mut pb = obj
        .get("PlaybackProperties")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    let mut cap = obj
        .get("CaptureProperties")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    for (k, v) in props {
        let hit_cap = cap.contains_key(k);
        let hit_pb = pb.contains_key(k);
        match scope {
            Some("capture") => {
                if hit_cap {
                    cap.insert(k.clone(), v.clone());
                }
            }
            Some("playback") => {
                if hit_pb {
                    pb.insert(k.clone(), v.clone());
                }
            }
            _ => {
                if hit_pb {
                    pb.insert(k.clone(), v.clone());
                } else if hit_cap {
                    cap.insert(k.clone(), v.clone());
                }
            }
        }
    }
    obj.insert("PlaybackProperties".into(), Value::Object(pb));
    obj.insert("CaptureProperties".into(), Value::Object(cap));
    Ok(())
}

/// 会造成"空旷/混响"的全部播放端键。缺一个都关不干净，所以固定清零。
pub const SPATIAL_KEYS: [&str; 10] = [
    "HeadTracking",
    "HeadTracking_Reverb",
    "EnvironmentEffects",
    "EnvironmentEffects_Mode",
    "EnvironmentEffects_Room",
    "XearSurroundHeadphone",
    "XearSurroundHeadphone_Mode",
    "XearSurroundHeadphone_Room",
    "SurroundMax",
    "SpeakerShifter",
];

pub fn spatial_off_props() -> Map<String, Value> {
    let mut m = Map::new();
    for k in SPATIAL_KEYS {
        m.insert(k.to_string(), json!(0));
    }
    m
}

/// POST /api/spatial/off —— 一键关闭 3D 空间音场（四个档位 + 运行态）。
pub fn spatial_off() -> Value {
    let props = spatial_off_props();
    let mut r = match vendor_set_props(&props, true, Some("*"), "dh-spatial-off", Some("playback")) {
        Ok(v) => v,
        Err(e) => return json!({"ok": false, "error": e}),
    };
    if let Some(o) = r.as_object_mut() {
        o.insert("props".into(), Value::Object(props));
        o.insert("readback".into(), Value::Object(spatial_readback()));
    }
    r
}

/// 回读：从 catalog::modules() 摘出全部空间相关键的当前值。
fn spatial_readback() -> Map<String, Value> {
    let mut out = Map::new();
    let snap = crate::catalog::modules();
    if let Some(mods) = snap.get("modules").and_then(Value::as_array) {
        for m in mods {
            if let Some(vals) = m.get("values").and_then(Value::as_object) {
                for k in SPATIAL_KEYS {
                    if let Some(v) = vals.get(k) {
                        out.insert(k.to_string(), v.clone());
                    }
                }
            }
        }
    }
    out
}

pub fn profile_eq(name: &str) -> Option<Value> {
    let prof = load_json(vendor_root().join("Profiles.json"), json!([]));
    let hit = prof.as_array()?.iter().find(|x| {
        x.get("ProfileName").and_then(Value::as_str) == Some(name)
    })?;
    let pb = hit
        .get("Templates")
        .and_then(Value::as_array)
        .and_then(|a| a.first())
        .and_then(|t| t.get("PlaybackProperties"))
        .and_then(Value::as_object)?;
    let mut vals = Vec::new();
    for i in 1..=10 {
        let key = format!("EqBnad{i}");
        let v = pb.get(&key).and_then(Value::as_f64).unwrap_or(0.0);
        vals.push(v.round() as i64);
    }
    let eq_on = pb
        .get("Equalizer10Bands")
        .and_then(Value::as_f64)
        .unwrap_or(0.0)
        .round() as i64;
    Some(json!({"name": name, "eqbnad": vals, "equalizer10bands": eq_on}))
}

pub fn set_active_vendor_profile(name: &str) -> Result<Value, String> {
    let backups = vendor_backup("profile");
    let p = vendor_root().join("Settings.json");
    let mut st = load_json(&p, json!({}));
    if !st.is_object() {
        st = json!({});
    }
    st.as_object_mut().unwrap().insert("CurrentProfileName".into(), json!(name));
    atomic_write(&p, &to_string_pretty(&st)?, false)?;
    Ok(json!({
        "ok": true,
        "current": name,
        "backups": backups,
        "hashes": {"Settings.json": sha256(&p)},
    }))
}

// ---------------------------------------------------------------------------
// Windows Core Audio (MMDeviceEnumerator / IMMDevice / IAudioEndpointVolume)
// ---------------------------------------------------------------------------

#[cfg(not(windows))]
fn unsupported() -> String {
    "Windows Core Audio 仅在 Windows 上可用".into()
}

#[cfg(not(windows))]
pub fn devices() -> Result<Value, String> {
    Err(unsupported())
}

#[cfg(not(windows))]
pub fn endpoint_list() -> Result<Value, String> {
    Err(unsupported())
}

#[cfg(not(windows))]
pub fn system_status() -> Value {
    json!({"ok": false, "error": unsupported(), "devices": []})
}

#[cfg(not(windows))]
pub fn set_default(_device_id: &str) -> Result<Value, String> {
    Err(unsupported())
}

#[cfg(not(windows))]
pub fn set_volume(_device_id: &str, _percent: Option<f32>, _mute: Option<bool>) -> Result<Value, String> {
    Err(unsupported())
}

#[cfg(not(windows))]
pub fn set_balance(_device_id: &str, _balance: f32) -> Result<Value, String> {
    Err(unsupported())
}

#[cfg(not(windows))]
pub fn meter(_device_id: &str) -> Result<Value, String> {
    Err(unsupported())
}

#[cfg(not(windows))]
pub fn set_enabled(_device_id: &str, _enabled: bool, _restart: bool) -> Result<Value, String> {
    Err(unsupported())
}

#[cfg(not(windows))]
pub fn endpoint_signature() -> Option<(Vec<(i32, String)>, Vec<(String, u32)>)> {
    None
}

#[cfg(windows)]
struct ComApartment {
    initialized: bool,
}

#[cfg(windows)]
impl ComApartment {
    fn new() -> Self {
    let hr = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        Self {
            initialized: hr.is_ok() || hr.0 == 1, // S_FALSE = already initialized
        }
    }
}

#[cfg(windows)]
impl Drop for ComApartment {
    fn drop(&mut self) {
        if self.initialized {
            unsafe { CoUninitialize() };
        }
    }
}

#[cfg(windows)]
fn hr_u32(hr: windows::core::HRESULT) -> u32 {
    hr.0 as u32
}

#[cfg(windows)]
fn err_hr(e: &windows::core::Error) -> u32 {
    e.code().0 as u32
}

#[cfg(windows)]
fn pwstr_to_string(p: PWSTR) -> String {
    if p.is_null() {
        return String::new();
    }
    let s = unsafe { p.to_string() }.unwrap_or_default();
    unsafe { CoTaskMemFree(Some(p.as_ptr() as *const c_void)) };
    s
}

#[cfg(windows)]
fn device_id(dev: &IMMDevice) -> String {
    match unsafe { dev.GetId() } {
        Ok(p) => pwstr_to_string(p),
        Err(_) => String::new(),
    }
}

#[cfg(windows)]
fn get_device_id(dev: &IMMDevice) -> String {
    device_id(dev)
}

#[cfg(windows)]
fn friendly_name(dev: &IMMDevice) -> String {
    let Ok(store) = (unsafe { dev.OpenPropertyStore(STGM_READ) }) else {
        return String::new();
    };
    for key in [&PKEY_FRIENDLY_NAME, &PKEY_DEVICE_DESC] {
        let Ok(pv) = (unsafe { store.GetValue(key) }) else {
            continue;
        };
        // `PROPVARIANT::Anonymous` is packed; read fields via byte offsets.
        let bytes = unsafe {
            std::slice::from_raw_parts(
                std::ptr::addr_of!(pv) as *const u8,
                std::mem::size_of::<PROPVARIANT>(),
            )
        };
        let vt = u16::from_le_bytes([bytes[0], bytes[1]]);
        let mut result = String::new();
        if vt == VT_LPWSTR.0 {
            let bits = u64::from_le_bytes(bytes[8..16].try_into().unwrap());
            let ptr = PWSTR(bits as *mut u16);
            if !ptr.is_null() {
                result = unsafe { ptr.to_string() }.unwrap_or_default();
            }
        }
        let mut pv_mut = pv;
        let _ = unsafe { PropVariantClear(&mut pv_mut) };
        if !result.is_empty() {
            return result;
        }
    }
    String::new()
}

#[cfg(windows)]
fn state_name(state: u32) -> &'static str {
    match DEVICE_STATE(state) {
        DEVICE_STATE_ACTIVE => "active",
        DEVICE_STATE_DISABLED => "disabled",
        DEVICE_STATE_NOTPRESENT => "notpresent",
        DEVICE_STATE_UNPLUGGED => "unplugged",
        _ => "unknown",
    }
}

#[cfg(windows)]
fn prop_bool(dev: &IMMDevice, key: &windows::Win32::Foundation::PROPERTYKEY) -> Option<bool> {
    let store = unsafe { dev.OpenPropertyStore(STGM_READ) }.ok()?;
    let pv = unsafe { store.GetValue(key) }.ok()?;
    let bytes = unsafe {
        std::slice::from_raw_parts(
            std::ptr::addr_of!(pv) as *const u8,
            std::mem::size_of::<PROPVARIANT>(),
        )
    };
    let vt = u16::from_le_bytes([bytes[0], bytes[1]]);
    // VT_BOOL = 11, VT_UI4 = 19
    let result = match vt {
        11 => Some(i16::from_le_bytes([bytes[8], bytes[9]]) != 0),
        19 => Some(u32::from_le_bytes(bytes[8..12].try_into().unwrap()) != 0),
        _ => None,
    };
    let mut pv_mut = pv;
    let _ = unsafe { PropVariantClear(&mut pv_mut) };
    result
}

/// Reads WAVEFORMATEX (or WAVEFORMATEXTENSIBLE header) into a JSON object.
#[cfg(windows)]
fn wave_format_json(p: *const WAVEFORMATEX) -> Value {
    if p.is_null() {
        return Value::Null;
    }
        // WAVEFORMATEX is packed, so read each field through unaligned loads.
        let base = p as *const u8;
        let read_u16 = |off: usize| unsafe { std::ptr::read_unaligned(base.add(off) as *const u16) };
        let read_u32 = |off: usize| unsafe { std::ptr::read_unaligned(base.add(off) as *const u32) };
        json!({
            "rate": read_u32(4),
            "channels": read_u16(2),
            "bits": read_u16(14),
            "tag": read_u16(0),
        })
}

#[cfg(windows)]
fn mix_format(dev: &IMMDevice) -> Option<Value> {
    let client: IAudioClient = unsafe { dev.Activate(CLSCTX_INPROC_SERVER, None) }.ok()?;
    let p = unsafe { client.GetMixFormat() }.ok()?;
    let v = wave_format_json(p);
    unsafe { CoTaskMemFree(Some(p as *const c_void)) };
    Some(v)
}

#[cfg(windows)]
fn supported_formats(dev: &IMMDevice) -> Vec<String> {
    let Ok(client) = (unsafe { dev.Activate::<IAudioClient>(CLSCTX_INPROC_SERVER, None) }) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for ch in [2u16, 6, 8] {
        for bits in [16u16, 24, 32] {
            let wf = WAVEFORMATEX {
                wFormatTag: 1,
                nChannels: ch,
                nSamplesPerSec: 48000,
                nAvgBytesPerSec: 48000 * (ch as u32) * (bits as u32) / 8,
                nBlockAlign: ch * bits / 8,
                wBitsPerSample: bits,
                cbSize: 0,
            };
            let mut closest: *mut WAVEFORMATEX = std::ptr::null_mut();
            let hr = unsafe {
                client.IsFormatSupported(
                    AUDCLNT_SHAREMODE_SHARED,
                    &wf,
                    Some(&mut closest),
                )
            };
            if !closest.is_null() {
                unsafe { CoTaskMemFree(Some(closest as *const c_void)) };
            }
            if hr.is_ok() {
                out.push(format!("{ch} ch / {bits} bit / 48000 Hz"));
            }
        }
    }
    out
}

#[cfg(windows)]
fn volume_data(dev: &IMMDevice) -> (Option<f64>, Option<bool>, u32, Vec<f64>) {
    let Ok(vp) = (unsafe { dev.Activate::<IAudioEndpointVolume>(CLSCTX_INPROC_SERVER, None) })
    else {
        return (None, None, 0, Vec::new());
    };
    let vol = unsafe { vp.GetMasterVolumeLevelScalar() }
        .ok()
        .map(|v| (v as f64 * 100.0 * 10.0).round() / 10.0);
    let mute = unsafe { vp.GetMute() }.ok().map(|v| v.as_bool());
    let count = unsafe { vp.GetChannelCount() }.unwrap_or(0);
    let mut vals = Vec::new();
    for ch in 0..count.min(8) {
        if let Ok(lv) = unsafe { vp.GetChannelVolumeLevelScalar(ch) } {
            vals.push((lv as f64 * 100.0 * 10.0).round() / 10.0);
        }
    }
    (vol, mute, count, vals)
}

#[cfg(windows)]
fn peak_data(dev: &IMMDevice) -> Option<f64> {
    let meter: IAudioMeterInformation =
        unsafe { dev.Activate(CLSCTX_INPROC_SERVER, None) }.ok()?;
    let peak = unsafe { meter.GetPeakValue() }.ok()?;
    Some((peak as f64 * 10000.0).round() / 10000.0)
}

#[cfg(windows)]
fn balance_from_channels(ch: &[f64]) -> Option<i64> {
    if ch.len() >= 2 && (ch[0] + ch[1]) > 0.0 {
        Some(((ch[1] - ch[0]) / (ch[0] + ch[1]) * 100.0).round() as i64)
    } else {
        None
    }
}

#[cfg(windows)]
fn enumerator() -> Result<IMMDeviceEnumerator, String> {
    unsafe { CoCreateInstance(&CLSID_MMDEVICE_ENUMERATOR, None, CLSCTX_INPROC_SERVER) }
        .map_err(|e| format!("MMDeviceEnumerator 创建失败 0x{:08X}", err_hr(&e)))
}

#[cfg(windows)]
fn default_ids(en: &IMMDeviceEnumerator) -> std::collections::HashMap<String, Vec<&'static str>> {
    let mut map: std::collections::HashMap<String, Vec<&'static str>> = Default::default();
    for (role, name) in ROLE_NAMES.iter().enumerate() {
        if let Ok(dev) = unsafe { en.GetDefaultAudioEndpoint(E_RENDER, ERole(role as i32)) } {
            let id = device_id(&dev);
            if !id.is_empty() {
                map.entry(id).or_default().push(name);
            }
        }
    }
    map
}

#[cfg(windows)]
fn collect_devices(en: &IMMDeviceEnumerator) -> Result<Vec<IMMDevice>, String> {
    let coll: IMMDeviceCollection = unsafe {
        en.EnumAudioEndpoints(E_RENDER, DEVICE_STATE(DEVICE_STATEMASK_ALL))
    }
    .map_err(|e| format!("EnumAudioEndpoints 失败 0x{:08X}", err_hr(&e)))?;
    let count = unsafe { coll.GetCount() }.map_err(|e| e.to_string())?;
    let mut out = Vec::with_capacity(count as usize);
    for i in 0..count {
        if let Ok(dev) = unsafe { coll.Item(i) } {
            out.push(dev);
        }
    }
    Ok(out)
}

/// Lightweight signature of default roles + endpoint (id, state), used for change polling.
#[cfg(windows)]
pub fn endpoint_signature() -> Option<(Vec<(i32, String)>, Vec<(String, u32)>)> {
    let _com = ComApartment::new();
    let en = enumerator().ok()?;
    let mut defaults = Vec::new();
    for role in 0..3 {
        if let Ok(dev) = unsafe { en.GetDefaultAudioEndpoint(E_RENDER, ERole(role)) } {
            defaults.push((role, device_id(&dev)));
        }
    }
    let devs = collect_devices(&en).ok()?;
    let mut items = Vec::new();
    for dev in devs {
        let id = device_id(&dev);
        let st = unsafe { dev.GetState() }.map(|s| s.0).unwrap_or(0);
        items.push((id, st));
    }
    defaults.sort();
    items.sort();
    Some((defaults, items))
}

/// Full endpoint enumeration (`GET /api/endpoint`, JSON shape compatible with `winendpoint.py`).
#[cfg(windows)]
pub fn endpoint_list() -> Result<Value, String> {
    let _com = ComApartment::new();
    let en = enumerator()?;
    let defaults = default_ids(&en);
    let devs = collect_devices(&en)?;
    let mut out = Vec::new();
    for dev in devs {
        let did = device_id(&dev);
        let state = unsafe { dev.GetState() }.map(|s| s.0).unwrap_or(0);
        let (vol, mute, count, ch_vols) = volume_data(&dev);
        let active = state == DEVICE_STATE_ACTIVE.0 && vol.is_some();
        let state = if vol.is_none() && state != 0 && state != 1 && state != 2 && state != 4 && state != 8 {
            4
        } else {
            state
        };
        let (count, ch_vols, peak, mix) = if active {
            (count, ch_vols, peak_data(&dev), mix_format(&dev))
        } else {
            (0, Vec::new(), None, None)
        };
        // `/api/endpoint` 与 winendpoint.py 逐字段一致：sysfx_disabled / format_hresult
        // 只属于 `/api/devices` 的精简视图，这里不输出。
        let mut entry = json!({
            "id": did,
            "name": friendly_name(&dev),
            "state": state_name(state),
            "is_default": defaults.contains_key(&did),
            "default_roles": defaults.get(&did).cloned().unwrap_or_default(),
            "volume": vol,
            "mute": mute,
            "channels": if count > 0 { json!(count) } else { Value::Null },
            "channel_volumes": ch_vols,
            "balance": balance_from_channels(&ch_vols),
            "peak": peak,
            "mix": mix,
        });
        if defaults.contains_key(&did) && state == DEVICE_STATE_ACTIVE.0 {
            entry["supported_formats"] = json!(supported_formats(&dev));
        }
        out.push(entry);
    }
    Ok(json!({"ok": true, "devices": out}))
}

/// `GET /api/devices` equivalent: compact device list with rate/channels/sysfx/format_hresult.
#[cfg(windows)]
pub fn devices() -> Result<Value, String> {
    let _com = ComApartment::new();
    let en = enumerator()?;
    let defaults = default_ids(&en);
    let devs = collect_devices(&en)?;
    let mut out = Vec::new();
    for dev in devs {
        let did = device_id(&dev);
        let state = unsafe { dev.GetState() }.map(|s| s.0).unwrap_or(0);
        if state != DEVICE_STATE_ACTIVE.0 {
            continue;
        }
        let mix = mix_format(&dev);
        let rate = mix.as_ref().and_then(|m| m.get("rate")).and_then(Value::as_u64).unwrap_or(0);
        let channels = mix.as_ref().and_then(|m| m.get("channels")).and_then(Value::as_u64).unwrap_or(0);
        let sysfx = prop_bool(&dev, &PKEY_AudioEndpoint_Disable_SysFx).unwrap_or(false);
        let format_hresult = if mix.is_some() { 0 } else { -2147467259i64 };
        out.push(json!({
            "id": did,
            "name": friendly_name(&dev),
            "is_default": defaults.contains_key(&did),
            "rate": rate,
            "channels": channels,
            "sysfx_disabled": sysfx,
            "format_hresult": format_hresult,
        }));
    }
    Ok(json!(out))
}

/// Combined snapshot used by `system_status`.
pub fn system_status() -> Value {
    let endpoint = endpoint_list();
    let devs = devices();
    let dev_array = match &devs {
        Ok(Value::Array(a)) => a.clone(),
        _ => Vec::new(),
    };
    let default = dev_array
        .iter()
        .find(|d| d.get("is_default").and_then(Value::as_bool) == Some(true))
        .cloned()
        .unwrap_or_else(|| json!({}));
    json!({
        "ok": endpoint.is_ok() && devs.is_ok(),
        "error": endpoint.as_ref().err().or_else(|| devs.as_ref().err()).cloned(),
        "endpoint": endpoint.unwrap_or_else(|e| json!({"ok": false, "error": e, "devices": []})),
        "devices": dev_array,
        "default_device": default,
        "rate": default.get("rate"),
        "channels": default.get("channels"),
        "sysfx_disabled": default.get("sysfx_disabled"),
        "format_hresult": default.get("format_hresult"),
    })
}

#[cfg(windows)]
fn get_device(en: &IMMDeviceEnumerator, id: &str) -> Result<IMMDevice, String> {
    let wide: Vec<u16> = id.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe { en.GetDevice(PCWSTR(wide.as_ptr())) }
        .map_err(|_| "找不到端点".into())
}

/// `IPolicyConfig::SetDefaultEndpoint` via minimal vtable (slot 10 after IUnknown).
#[cfg(windows)]
#[repr(C)]
struct PolicyConfigVtbl {
    query_interface: unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> windows::core::HRESULT,
    add_ref: unsafe extern "system" fn(*mut c_void) -> u32,
    release: unsafe extern "system" fn(*mut c_void) -> u32,
    _0: usize,
    _1: usize,
    _2: usize,
    _3: usize,
    _4: usize,
    _5: usize,
    _6: usize,
    _7: usize,
    _8: usize,
    _9: usize,
    set_default_endpoint: unsafe extern "system" fn(*mut c_void, *const u16, i32) -> windows::core::HRESULT,
}

#[cfg(windows)]
pub fn set_default(device_id: &str) -> Result<Value, String> {
    if device_id.is_empty() {
        return Err("缺少 device id".into());
    }
    let _com = ComApartment::new();
    let mut raw: *mut c_void = std::ptr::null_mut();
    let hr = unsafe {
        raw_co_create_instance(
            &CLSID_POLICY_CONFIG_CLIENT,
            &IID_IPOLICY_CONFIG as *const GUID,
            &mut raw,
        )
    };
    if hr.is_err() {
        return Err(format!("IPolicyConfig 创建失败 0x{:08X}", hr_u32(hr)));
    }
    if raw.is_null() {
        return Err("IPolicyConfig 创建失败：空指针".into());
    }
    let vtbl = unsafe { &*(*(raw as *mut *const PolicyConfigVtbl)) };
    let wide: Vec<u16> = device_id.encode_utf16().chain(std::iter::once(0)).collect();
    let mut roles = Vec::new();
    let mut ok = true;
    for (role, name) in ROLE_NAMES.iter().enumerate() {
        let h = unsafe { (vtbl.set_default_endpoint)(raw, wide.as_ptr(), role as i32) };
        let success = h.is_ok();
        ok &= success;
        roles.push(json!({"role": name, "hr": hr_u32(h), "ok": success}));
    }
    unsafe { raw_release(raw) };
    let error = if ok {
        String::new()
    } else {
        let failed: Vec<&str> = roles
            .iter()
            .filter(|r| r.get("ok").and_then(Value::as_bool) != Some(true))
            .filter_map(|r| r.get("role").and_then(Value::as_str))
            .collect();
        format!("SetDefaultEndpoint 失败（角色 {}）", failed.join(", "))
    };
    Ok(json!({"ok": ok, "roles": roles, "error": error}))
}

#[cfg(windows)]
pub fn set_volume(
    device_id: &str,
    percent: Option<f32>,
    mute: Option<bool>,
) -> Result<Value, String> {
    let _com = ComApartment::new();
    let en = enumerator()?;
    let dev = get_device(&en, device_id)?;
    let vp: IAudioEndpointVolume =
        unsafe { dev.Activate(CLSCTX_INPROC_SERVER, None) }
            .map_err(|_| "IAudioEndpointVolume 不可用".to_string())?;
    if let Some(pct) = percent {
        let level = pct.clamp(0.0, 100.0) / 100.0;
        unsafe { vp.SetMasterVolumeLevelScalar(level, std::ptr::null()) }
            .map_err(|_| "SetMasterVolumeLevelScalar 失败".to_string())?;
    }
    if let Some(m) = mute {
        unsafe { vp.SetMute(m, std::ptr::null()) }.map_err(|_| "SetMute 失败".to_string())?;
    }
    Ok(json!({"ok": true}))
}

#[cfg(windows)]
pub fn set_balance(device_id: &str, balance: f32) -> Result<Value, String> {
    let _com = ComApartment::new();
    let en = enumerator()?;
    let dev = get_device(&en, device_id)?;
    let vp: IAudioEndpointVolume =
        unsafe { dev.Activate(CLSCTX_INPROC_SERVER, None) }
            .map_err(|_| "IAudioEndpointVolume 不可用".to_string())?;
    let count = unsafe { vp.GetChannelCount() }.unwrap_or(0);
    if count < 2 {
        return Err("该端点不是立体声，无法调平衡".into());
    }
    let b = balance.clamp(-100.0, 100.0) / 100.0;
    let master = unsafe { vp.GetMasterVolumeLevelScalar() }
        .map_err(|_| "读取主音量失败".to_string())?;
    let left = master * (1.0 - b.max(0.0));
    let right = master * (1.0 - (-b).max(0.0));
    unsafe { vp.SetChannelVolumeLevelScalar(0, left, std::ptr::null()) }
        .map_err(|_| "SetChannelVolumeLevelScalar 失败".to_string())?;
    unsafe { vp.SetChannelVolumeLevelScalar(1, right, std::ptr::null()) }
        .map_err(|_| "SetChannelVolumeLevelScalar 失败".to_string())?;
    Ok(json!({
        "ok": true,
        "left": (left as f64 * 100.0 * 10.0).round() / 10.0,
        "right": (right as f64 * 100.0 * 10.0).round() / 10.0,
    }))
}

#[cfg(windows)]
pub fn meter(device_id: &str) -> Result<Value, String> {
    let _com = ComApartment::new();
    let en = enumerator()?;
    let dev = if device_id.is_empty() {
        unsafe { en.GetDefaultAudioEndpoint(E_RENDER, ERole(0)) }
            .map_err(|_| "找不到端点".to_string())?
    } else {
        get_device(&en, device_id)?
    };
    let (_, _, count, ch) = volume_data(&dev);
    Ok(json!({
        "ok": true,
        "id": get_device_id(&dev),
        "peak": peak_data(&dev),
        "channels": count,
        "channel_volumes": ch,
        "balance": balance_from_channels(&ch),
    }))
}

#[cfg(windows)]
pub fn is_admin() -> bool {
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::Security::{GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY};
    use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
    let mut token = HANDLE::default();
    if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) }.is_err() {
        return false;
    }
    let mut elevation = TOKEN_ELEVATION::default();
    let mut size = std::mem::size_of::<TOKEN_ELEVATION>() as u32;
    let ok = unsafe {
        GetTokenInformation(
            token,
            TokenElevation,
            Some(&mut elevation as *mut _ as *mut c_void),
            size,
            &mut size,
        )
    };
    let _ = unsafe { windows::Win32::Foundation::CloseHandle(token) };
    ok.is_ok() && elevation.TokenIsElevated != 0
}

/// Write MMDevices `DeviceState` (requires admin), optionally restart audio services.
#[cfg(windows)]
pub fn set_enabled(device_id: &str, enabled: bool, restart: bool) -> Result<Value, String> {
    if !is_admin() {
        return Err("写 DeviceState 需要管理员权限（run-as-admin.bat）".into());
    }
    let guid = if let Some((_, tail)) = device_id.rsplit_once('.') {
        tail
    } else {
        device_id
    };
    let path = format!(
        r"SOFTWARE\Microsoft\Windows\CurrentVersion\MMDevices\Audio\Render\{guid}"
    );
    let value: u32 = if enabled { 1 } else { 0x1000_0001 };
    use windows::Win32::System::Registry::{
        RegOpenKeyExW, RegSetValueExW, HKEY, HKEY_LOCAL_MACHINE, KEY_SET_VALUE, REG_DWORD,
    };
    let wide_path: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
    let mut key = HKEY::default();
    let status = unsafe {
        RegOpenKeyExW(
            HKEY_LOCAL_MACHINE,
            PCWSTR(wide_path.as_ptr()),
            None,
            KEY_SET_VALUE,
            &mut key,
        )
    };
    if status != windows::Win32::Foundation::WIN32_ERROR(0) {
        return Err(format!("写注册表失败：{path} (0x{:08X})", status.0));
    }
    let val_name: Vec<u16> = "DeviceState".encode_utf16().chain(std::iter::once(0)).collect();
    let status = unsafe {
        RegSetValueExW(
            key,
            PCWSTR(val_name.as_ptr()),
            None,
            REG_DWORD,
            Some(std::slice::from_raw_parts(
                &value as *const u32 as *const u8,
                4,
            )),
        )
    };
    let _ = unsafe { windows::Win32::System::Registry::RegCloseKey(key) };
    if status != windows::Win32::Foundation::WIN32_ERROR(0) {
        return Err(format!("写注册表失败：{path} (0x{:08X})", status.0));
    }
    let mut restarted = false;
    if restart {
    // Service control via Windows SCM inside this Rust process.
        use windows::Win32::System::Services::{
            CloseServiceHandle, ControlService, OpenSCManagerW, OpenServiceW, StartServiceW,
            SC_MANAGER_CONNECT, SERVICE_CONTROL_STOP, SERVICE_QUERY_STATUS, SERVICE_START,
            SERVICES_ACTIVE_DATABASEW, SERVICE_STATUS,
        };
        let db: Vec<u16> = unsafe { SERVICES_ACTIVE_DATABASEW.as_wide() }.to_vec();
        if let Ok(scm) = unsafe { OpenSCManagerW(PCWSTR(db.as_ptr()), None, SC_MANAGER_CONNECT) } {
            for svc in ["AudioEndpointBuilder", "Audiosrv"] {
                let wide: Vec<u16> = svc.encode_utf16().chain(std::iter::once(0)).collect();
                if let Ok(handle) = unsafe {
                    OpenServiceW(
                        scm,
                        PCWSTR(wide.as_ptr()),
                        SERVICE_CONTROL_STOP | SERVICE_START | SERVICE_QUERY_STATUS,
                    )
                } {
                    let mut status = SERVICE_STATUS::default();
                    let _ = unsafe { ControlService(handle, SERVICE_CONTROL_STOP, &mut status) };
                    restarted |= unsafe { StartServiceW(handle, None) }.is_ok();
                    let _ = unsafe { CloseServiceHandle(handle) };
                }
            }
            let _ = unsafe { CloseServiceHandle(scm) };
        }
    }
    Ok(json!({
        "ok": true,
        "device_state": value,
        "restarted": restarted,
        "note": format!(
            "已写入 DeviceState；音频服务重启{}",
            if restarted { "成功" } else { "未完成，需手动重启 Audiosrv/AudioEndpointBuilder" }
        ),
    }))
}

// ---------------------------------------------------------------------------
// Lightweight endpoint-change watcher (2 s signature poll; no native COM callback)
// ---------------------------------------------------------------------------

static WATCH_VERSION: AtomicU64 = AtomicU64::new(0);
static WATCH_RUNNING: AtomicBool = AtomicBool::new(false);
static WATCH_EVENT: OnceLock<Mutex<Option<Value>>> = OnceLock::new();

fn watch_event_slot() -> &'static Mutex<Option<Value>> {
    WATCH_EVENT.get_or_init(|| Mutex::new(None))
}

/// `endpoint_notify.poll_events(...)["enabled"]` 的等价物：轮询线程是否已起来。
pub fn watcher_running() -> bool {
    WATCH_RUNNING.load(Ordering::SeqCst)
}

pub fn poll_events(since: u64, wait_ms: u64) -> Value {
    // wait_ms = 0 表示「立刻返回当前版本」，前端据此做 1s 一次的廉价轮询，
    // 不再让一个请求把调用线程按住 1–25 秒。>0 时保留长轮询能力（最小 100ms）。
    let wait_ms = wait_ms.min(25_000);
    let deadline = Instant::now() + Duration::from_millis(wait_ms);
    loop {
        let version = WATCH_VERSION.load(Ordering::SeqCst);
        if version > since {
            let event = watch_event_slot()
                .lock()
                .ok()
                .and_then(|g| g.clone())
                .unwrap_or(Value::Null);
            return json!({
                "ok": true, "version": version, "changed": true, "event": event, "enabled": true
            });
        }
        if Instant::now() >= deadline {
            return json!({
                "ok": true, "version": version, "changed": false, "enabled": true
            });
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Spawn the background signature poll (safe to call multiple times).
pub fn start_watcher() {
    static STARTED: OnceLock<()> = OnceLock::new();
    if STARTED.set(()).is_err() {
        return;
    }
    // 先置位再起线程：`hid/status` 可能紧跟着 `start_watcher()` 读取该标志。
    WATCH_RUNNING.store(true, Ordering::SeqCst);
    let spawned = std::thread::Builder::new()
        .name("dh-endpoint-watch".into())
        .spawn(|| {
            let mut prev = endpoint_signature();
            loop {
                std::thread::sleep(Duration::from_secs(2));
                let sig = endpoint_signature();
                if sig.is_none() {
                    continue;
                }
                if let (Some(before), Some(after)) = (&prev, &sig) {
                    if before.0 != after.0 {
                        let mut defaults = Map::new();
                        for (role, id) in &before.0 {
                            defaults.insert(role.to_string(), json!(id));
                        }
                        let mut after_map = Map::new();
                        for (role, id) in &after.0 {
                            after_map.insert(role.to_string(), json!(id));
                        }
                        emit_event("default", json!({"before": defaults, "after": after_map}));
                    } else if before.1 != after.1 {
                        let mut b = Map::new();
                        for (id, st) in &before.1 {
                            b.insert(id.clone(), json!(st));
                        }
                        let mut a = Map::new();
                        for (id, st) in &after.1 {
                            a.insert(id.clone(), json!(st));
                        }
                        let changed: Vec<String> = b
                            .keys()
                            .chain(a.keys())
                            .filter(|k| b.get(*k) != a.get(*k))
                            .take(8)
                            .cloned()
                            .collect();
                        let count = b
                            .keys()
                            .chain(a.keys())
                            .filter(|k| b.get(*k) != a.get(*k))
                            .count();
                        emit_event("state", json!({"devices": changed, "count": count}));
                    }
                }
                prev = sig;
            }
        })
        .is_ok();
    if !spawned {
        WATCH_RUNNING.store(false, Ordering::SeqCst);
    }
}

fn emit_event(kind: &str, summary: Value) {
    let version = WATCH_VERSION.fetch_add(1, Ordering::SeqCst) + 1;
    let event = json!({
        "version": version,
        "kind": kind,
        "summary": summary,
        "at": SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs_f64())
            .unwrap_or(0.0),
    });
    if let Ok(mut slot) = watch_event_slot().lock() {
        *slot = Some(event);
    }
}
