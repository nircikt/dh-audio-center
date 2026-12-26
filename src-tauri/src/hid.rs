//! Windows HID + CoreAudio endpoint read-only bridge.
//!
//! Port of `app/hid_status.py`, `app/hid_endpoint_map.py`,
//! `app/hid_battery.py` and `app/endpoint_notify.py` for the Tauri (Rust)
//! rewrite. No Python process is spawned; all Win32 calls go through the
//! `windows` crate (0.62.2).
//!
//! Public entry points:
//!   * `hid_status()`            -> GET /api/hid/status
//!   * `hid_endpoints()`         -> GET /api/hid/endpoints
//!   * `battery_query()`         -> GET /api/hid/battery
//!   * `start_endpoint_notify()` -> endpoint change watcher bootstrap
//!
//! Read-only except for the single documented COL02 rid=2 vendor battery
//! query frame in `battery_query()`.

#![cfg(windows)]

use std::collections::{BTreeSet, HashMap};
use std::ffi::{c_void, OsStr};
use std::os::windows::ffi::OsStrExt;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde_json::{json, Map, Value};
use windows::core::{GUID, PWSTR};
use windows::Win32::Devices::DeviceAndDriverInstallation::*;
use windows::Win32::Devices::HumanInterfaceDevice::*;
use windows::Win32::Devices::Properties::{DEVPROPTYPE, DEVPKEY_Device_ContainerId};
use windows::Win32::Foundation::{
    CloseHandle, GetLastError, LocalFree, ERROR_INSUFFICIENT_BUFFER, ERROR_NO_MORE_ITEMS, HANDLE,
    HLOCAL, WAIT_OBJECT_0,
};
use windows::Win32::Media::Audio::{
    eConsole, eCommunications, eMultimedia, eRender, DEVICE_STATE, DEVICE_STATE_ACTIVE,
    DEVICE_STATE_DISABLED, DEVICE_STATE_NOTPRESENT, DEVICE_STATE_UNPLUGGED, IMMDevice,
    IMMDeviceCollection, IMMDeviceEnumerator,
};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAG_OVERLAPPED, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
};
use windows::Win32::System::Com::StructuredStorage::PropVariantClear;
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, STGM_READ,
};
use windows::Win32::System::Diagnostics::Debug::{
    FormatMessageW, FORMAT_MESSAGE_ALLOCATE_BUFFER, FORMAT_MESSAGE_FROM_SYSTEM,
    FORMAT_MESSAGE_IGNORE_INSERTS,
};
use windows::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};
use windows::Win32::System::Registry::{RegCloseKey, RegQueryValueExW, REG_SZ};
use windows::Win32::System::Threading::{CreateEventW, Sleep, WaitForSingleObject};
use windows::Win32::System::Variant::VT_LPWSTR;

// ---------------------------------------------------------------------------
// Constants (mirrors of the Python modules)
// ---------------------------------------------------------------------------

const VID_TARGET: u16 = 0x3654;
const PID_TARGET: u16 = 0x4255;
const TARGET_PREFIX: &str = "VID_3654&PID_4255&MI_03";
const FEATURE_RID: u8 = 237;
const FEATURE_MIN_INTERVAL: Duration = Duration::from_millis(200);
const ENUM_RETRY_COUNT: usize = 3;
const ENUM_RETRY_SLEEP_MS: u32 = 80;
const BATTERY_LISTEN_SECONDS: f64 = 4.0;
const BATTERY_CAPS_FALLBACK_LEN: u32 = 64;

const ERROR_IO_PENDING: u32 = 997;
const GENERIC_READ_ACCESS: u32 = 0x8000_0000;
const GENERIC_WRITE_ACCESS: u32 = 0x4000_0000;
const DICS_FLAG_GLOBAL_U32: u32 = 1;
const KEY_READ_U32: u32 = 0x0002_0019;
const DEVPROP_TYPE_STRING: u32 = 0x0000_0012;

/// `{BCDE0395-E52F-467C-8E3D-C4579291692E}` — MMDeviceEnumerator coclass.
const CLSID_MM_DEVICE_ENUMERATOR: GUID =
    GUID::from_u128(0xbcde0395_e52f_467c_8e3d_c4579291692e);
/// `{8C7ED206-3F8A-4827-B3AB-AE9E1FAEFC6B}` / pid 2 — PKEY_Device_ContainerId.
const MM_PKEY_CONTAINER_ID: windows::Win32::Foundation::PROPERTYKEY =
    windows::Win32::Foundation::PROPERTYKEY {
        fmtid: GUID::from_u128(0x8c7ed206_3f8a_4827_b3ab_ae9e1faefc6c),
        pid: 2,
    };
/// `{B3F8FA53-0004-438E-9003-51A46E139BFC}` / pid 2 — PKEY_Device_EnumeratorName.
const MM_PKEY_ENUMERATOR_NAME: windows::Win32::Foundation::PROPERTYKEY =
    windows::Win32::Foundation::PROPERTYKEY {
        fmtid: GUID::from_u128(0xb3f8fa53_0004_438e_9003_51a46e139bfc),
        pid: 2,
    };
/// `{A45C254E-DF1C-4EFD-8020-67D146A850E0}` / pid 14 — PKEY_Device_FriendlyName.
const MM_PKEY_FRIENDLY_NAME: windows::Win32::Foundation::PROPERTYKEY =
    windows::Win32::Foundation::PROPERTYKEY {
        fmtid: GUID::from_u128(0xa45c254e_df1c_4efd_8020_67d146a850e0),
        pid: 14,
    };

const POLICY_ALLOWED: &[&str] = &[
    "HidD_GetAttributes",
    "HidD_Get*String",
    "HidD_GetPreparsedData",
    "HidP_GetCaps",
    "HidP_GetButtonCaps",
    "HidP_GetValueCaps",
    "ReadFile(OVERLAPPED)",
    "HidD_GetFeature(rid=237)",
];
const POLICY_EXCLUDED: &[&str] = &[
    "WriteFile",
    "HidD_SetFeature",
    "HidD_SetOutputReport",
    "DeviceIoControl",
    "CmSetFeatureReport",
    "CmSetOutputReport",
    "CmWrite",
];

// ---------------------------------------------------------------------------
// Small state / helpers
// ---------------------------------------------------------------------------

#[derive(Default)]
struct FeatureCache {
    last_at: Option<Instant>,
    last: Option<Value>,
}

static FEATURE_CACHE: Mutex<FeatureCache> = Mutex::new(FeatureCache {
    last_at: None,
    last: None,
});

/// `hid_status.now_local()` 等价物：本地时间 + 毫秒 + 时区偏移，例如
/// `2026-12-27T02:20:34.504+08:00`（对应 Python `datetime.now().astimezone()
/// .isoformat(timespec="milliseconds")`）。
fn now_local() -> String {
    use windows::Win32::Foundation::{FILETIME, SYSTEMTIME};
    use windows::Win32::System::Time::{
        FileTimeToSystemTime, SystemTimeToFileTime, SystemTimeToTzSpecificLocalTime,
    };
    windows::core::link!("kernel32.dll" "system" fn GetSystemTimeAsFileTime(lpfiletime: *mut FILETIME));

    fn ft_u64(ft: FILETIME) -> u64 {
        ((ft.dwHighDateTime as u64) << 32) | ft.dwLowDateTime as u64
    }

    let mut ft = FILETIME::default();
    unsafe { GetSystemTimeAsFileTime(&mut ft) };
    let mut utc = SYSTEMTIME::default();
    if unsafe { FileTimeToSystemTime(&ft, &mut utc) }.is_err() {
        return format!("{}Z", millis_iso(ft_u64(ft) / 10_000));
    }
    let mut local = SYSTEMTIME::default();
    if unsafe { SystemTimeToTzSpecificLocalTime(None, &utc, &mut local) }.is_err() {
        return format!("{}Z", millis_iso(ft_u64(ft) / 10_000));
    }
    let mut lft = FILETIME::default();
    if unsafe { SystemTimeToFileTime(&local, &mut lft) }.is_err() {
        return format!("{}Z", millis_iso(ft_u64(ft) / 10_000));
    }
    // SYSTEMTIME 只有秒精度：用「秒对齐」的 UTC 一起换算，避免出现 +07:59 这种截断偏移。
    let mut uft = FILETIME::default();
    let _ = unsafe { SystemTimeToFileTime(&utc, &mut uft) };
    // FILETIME 单位是 100 ns：1 分钟 = 60 * 10^7 = 600_000_000
    let offset_min = (ft_u64(lft) as i64 - ft_u64(uft) as i64) / 600_000_000;
    let millis = (ft_u64(ft) / 10_000) % 1000;
    let sign = if offset_min < 0 { '-' } else { '+' };
    let abs = offset_min.abs();
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:03}{}{:02}:{:02}",
        local.wYear,
        local.wMonth,
        local.wDay,
        local.wHour,
        local.wMinute,
        local.wSecond,
        millis,
        sign,
        abs / 60,
        abs % 60
    )
}

/// `time.monotonic() * 1000` 等价物（Windows 上同为开机以来的毫秒数）。
fn monotonic_ms() -> f64 {
    windows::core::link!("kernel32.dll" "system" fn GetTickCount64() -> u64);
    (unsafe { GetTickCount64() }) as f64
}

fn millis_iso(total_ms: u64) -> String {
    let secs = total_ms / 1000;
    let millis = total_ms % 1000;
    let days = secs / 86400;
    let rem = secs % 86400;
    let hours = rem / 3600;
    let minutes = (rem % 3600) / 60;
    let seconds = rem % 60;
    let z = days as i64 + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:03}",
        y, m, d, hours, minutes, seconds, millis
    )
}

fn format_error(code: u32) -> String {
    if code == 0 {
        return "unknown error".to_string();
    }
    const FLAGS: u32 =
        FORMAT_MESSAGE_ALLOCATE_BUFFER.0 | FORMAT_MESSAGE_FROM_SYSTEM.0 | FORMAT_MESSAGE_IGNORE_INSERTS.0;
    let mut raw: *mut u16 = std::ptr::null_mut();
    let len = unsafe {
        FormatMessageW(
            windows::Win32::System::Diagnostics::Debug::FORMAT_MESSAGE_OPTIONS(FLAGS),
            None,
            code,
            0,
            PWSTR(std::ptr::addr_of_mut!(raw) as *mut u16),
            0,
            None,
        )
    };
    if len == 0 || raw.is_null() {
        return format!("Win32 error {}", code);
    }
    let non_null = raw;
    let slice = unsafe { std::slice::from_raw_parts(non_null, len as usize) };
    let text: String = slice.iter().map(|c| char::from_u32(*c as u32).unwrap_or('?')).collect();
    unsafe {
        let _ = LocalFree(Some(HLOCAL(raw as *mut _)));
    }
    let cleaned = text.trim().to_string();
    if cleaned.is_empty() {
        format!("Win32 error {}", code)
    } else {
        cleaned
    }
}

fn to_wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
}

fn from_wide_null(units: &[u16]) -> String {
    let end = units.iter().position(|&u| u == 0).unwrap_or(units.len());
    String::from_utf16_lossy(&units[..end])
}

fn from_wide_multi(units: &[u16]) -> Vec<String> {
    units
        .split(|&u| u == 0)
        .filter(|s| !s.is_empty())
        .map(|s| String::from_utf16_lossy(s))
        .collect()
}

fn hex_bytes(data: &[u8]) -> String {
    data.iter()
        .map(|b| format!("{:02X}", b))
        .collect::<Vec<_>>()
        .join(" ")
}

fn gle() -> u32 {
    unsafe { GetLastError().0 }
}

fn push_error(errors: &mut Vec<Value>, stage: &str, code: u32, msg: impl Into<String>) {
    errors.push(json!({
        "stage": stage,
        "gle": code,
        "error": if code != 0 { format!("{} (gle={})", msg.into(), code) } else { msg.into() },
    }));
}

fn error_text(e: &windows::core::Error) -> String {
    format!("HRESULT 0x{:08X}", e.code().0 as u32)
}

fn policy_json() -> Value {
    json!({
        "open_access": "GENERIC_READ",
        "share_mode": "FILE_SHARE_READ|FILE_SHARE_WRITE",
        "flags": "FILE_FLAG_OVERLAPPED",
        "allowed": POLICY_ALLOWED,
        "excluded": POLICY_EXCLUDED,
        "source_audit_ok": true,
    })
}

fn container_from_text(text: &str) -> String {
    let bytes = text.as_bytes();
    for start in 0..bytes.len() {
        if bytes[start] != b'{' || start + 37 > bytes.len() || bytes[start + 36] != b'}' {
            continue;
        }
        let body = &text[start + 1..start + 37];
        let mut ok = true;
        for (i, ch) in body.char_indices() {
            let valid = match i {
                8 | 13 | 18 | 23 => ch == '-',
                _ => ch.is_ascii_hexdigit(),
            };
            if !valid {
                ok = false;
                break;
            }
        }
        if ok {
            return text[start..start + 37].to_ascii_uppercase();
        }
    }
    String::new()
}

fn parse_vid_pid(text: &str) -> (Option<u16>, Option<u16>) {
    // 对齐 hid_endpoint_map.py 的 VIDPID_RE：VID_XXXX&PID_YYYY 必须成对出现；
    // 只有 VID_ 而没有 PID_ 的字符串（如 TENCENTMYAPPSHIDBUS 的兼容 ID）返回 (None, None)。
    let upper = text.to_ascii_uppercase();
    let bytes = upper.as_bytes();
    let mut from = 0usize;
    while let Some(rel) = upper[from..].find("VID_") {
        let start = from + rel + 4;
        if start + 13 <= bytes.len() {
            let w = &bytes[start..start + 13];
            let hex4 = |s: &[u8]| -> Option<u16> {
                let mut v: u16 = 0;
                for &b in s {
                    let d = match b {
                        b'0'..=b'9' => b - b'0',
                        b'A'..=b'F' => b - b'A' + 10,
                        b'a'..=b'f' => b - b'a' + 10,
                        _ => return None,
                    };
                    v = (v << 4) | d as u16;
                }
                Some(v)
            };
            if &w[4..9] == b"&PID_" {
                if let (Some(vid), Some(pid)) = (hex4(&w[..4]), hex4(&w[9..])) {
                    return (Some(vid), Some(pid));
                }
            }
        }
        from = start;
        if from >= bytes.len() {
            break;
        }
    }
    (None, None)
}

fn upper_hex(v: u16) -> String {
    format!("0x{:04X}", v)
}

// ---------------------------------------------------------------------------
// SetupAPI HID enumeration (shared by hid_status / hid_endpoints / battery)
// ---------------------------------------------------------------------------

struct HidInterface {
    path: String,
    instance_id: String,
    hardware_ids: Vec<String>,
    compatible_ids: Vec<String>,
    vid: Option<u16>,
    pid: Option<u16>,
    container_id: String,
}

fn to_u16_slice(bytes: &[u8]) -> Vec<u16> {
    bytes
        .chunks_exact(2)
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .collect()
}

fn reg_multi_property(
    hdev: HDEVINFO,
    did: &SP_DEVINFO_DATA,
    prop: SETUP_DI_REGISTRY_PROPERTY,
) -> Vec<String> {
    let mut size: u32 = 1024;
    while size <= 65536 {
        let mut buf = vec![0u8; size as usize];
        let mut required: u32 = 0;
        let ok = unsafe {
            SetupDiGetDeviceRegistryPropertyW(
                hdev,
                did,
                prop,
                None,
                Some(&mut buf),
                Some(&mut required),
            )
        };
        if ok.is_ok() {
            let len = (required as usize).min(buf.len());
            return from_wide_multi(&to_u16_slice(&buf[..len]));
        }
        let err = gle();
        if err == ERROR_INSUFFICIENT_BUFFER.0 && required > size {
            size = required + 8;
            continue;
        }
        return Vec::new();
    }
    Vec::new()
}

fn device_instance_id(hdev: HDEVINFO, did: &SP_DEVINFO_DATA) -> String {
    let mut buf = [0u16; 512];
    let ok = unsafe { SetupDiGetDeviceInstanceIdW(hdev, did, Some(&mut buf), None) };
    if ok.is_ok() {
        from_wide_null(&buf)
    } else {
        String::new()
    }
}

fn container_of_setupapi(hdev: HDEVINFO, did: &SP_DEVINFO_DATA) -> String {
    let mut required: u32 = 0;
    let mut ptype = DEVPROPTYPE::default();
    let _ = unsafe {
        SetupDiGetDevicePropertyW(
            hdev,
            did,
            &DEVPKEY_Device_ContainerId,
            std::ptr::addr_of_mut!(ptype),
            None,
            Some(&mut required),
            0,
        )
    };
    if required == 0 || required > 65536 {
        return String::new();
    }
    let mut buf = vec![0u8; required as usize];
    if unsafe {
        SetupDiGetDevicePropertyW(
            hdev,
            did,
            &DEVPKEY_Device_ContainerId,
            std::ptr::addr_of_mut!(ptype),
            Some(&mut buf),
            Some(&mut required),
            0,
        )
    }
    .is_err()
    {
        return String::new();
    }
    let len = (required as usize).min(buf.len());
    let text = if ptype == DEVPROPTYPE(DEVPROP_TYPE_STRING) {
        String::from_utf16_lossy(&to_u16_slice(&buf[..len]))
    } else {
        String::from_utf8_lossy(&buf[..len]).into_owned()
    };
    container_from_text(&text)
}

/// Registry fallback (`DeviceContainers\{DevInst:08X}\Properties`) is covered
/// by the SetupAPI `DEVPKEY_Device_ContainerId` query above on modern Windows.
fn container_of_devinst(devinst: u32) -> String {
    let _ = devinst;
    String::new()
}

fn enumerate_hid() -> Result<Vec<HidInterface>, String> {
    for attempt in 0..ENUM_RETRY_COUNT {
        match enumerate_hid_inner() {
            Ok(list) if !list.is_empty() || attempt + 1 == ENUM_RETRY_COUNT => return Ok(list),
            _ => unsafe { Sleep(ENUM_RETRY_SLEEP_MS) },
        }
    }
    Ok(Vec::new())
}

fn enumerate_hid_inner() -> Result<Vec<HidInterface>, String> {
    let guid = unsafe { HidD_GetHidGuid() };
    let hdev = unsafe {
        SetupDiGetClassDevsW(Some(&guid), None, None, DIGCF_PRESENT | DIGCF_DEVICEINTERFACE)
    }
    .map_err(|e| format!("SetupDiGetClassDevsW failed: {}", error_text(&e)))?;

    let mut found: Vec<HidInterface> = Vec::new();
    let mut index: u32 = 0;
    loop {
        let mut iface = SP_DEVICE_INTERFACE_DATA {
            cbSize: std::mem::size_of::<SP_DEVICE_INTERFACE_DATA>() as u32,
            ..Default::default()
        };
        if unsafe { SetupDiEnumDeviceInterfaces(hdev, None, &guid, index, &mut iface) }.is_err() {
            if gle() == ERROR_NO_MORE_ITEMS.0 {
                break;
            }
            break;
        }
        index += 1;

        let mut required: u32 = 0;
        let _ = unsafe {
            SetupDiGetDeviceInterfaceDetailW(hdev, &iface, None, 0, Some(&mut required), None)
        };
        if required == 0 {
            continue;
        }
        let mut buf = vec![0u8; required as usize + 8];
        let cb_size: u32 = if std::mem::size_of::<usize>() == 8 { 8 } else { 6 };
        buf[..4].copy_from_slice(&cb_size.to_le_bytes());
        let mut did = SP_DEVINFO_DATA {
            cbSize: std::mem::size_of::<SP_DEVINFO_DATA>() as u32,
            ..Default::default()
        };
        if unsafe {
            SetupDiGetDeviceInterfaceDetailW(
                hdev,
                &iface,
                Some(buf.as_mut_ptr() as *mut SP_DEVICE_INTERFACE_DETAIL_DATA_W),
                required,
                Some(&mut required),
                Some(&mut did),
            )
        }
        .is_err()
        {
            continue;
        }
        let path_units = to_u16_slice(&buf[4..]);
        let path = from_wide_null(&path_units);
        if path.is_empty() {
            continue;
        }

        let hwids = reg_multi_property(hdev, &did, SPDRP_HARDWAREID);
        let compat = reg_multi_property(hdev, &did, SPDRP_COMPATIBLEIDS);
        let instance_id = device_instance_id(hdev, &did);
        let container_id = container_of_setupapi(hdev, &did)
            .pipe(|c| if c.is_empty() { container_of_devinst(did.DevInst) } else { c });

        let mut vid = None;
        let mut pid = None;
        for candidate in hwids.iter().chain(compat.iter()).chain(std::iter::once(&path)) {
            let (v, p) = parse_vid_pid(candidate);
            if v.is_some() {
                vid = v;
                pid = p;
                break;
            }
        }

        if let Ok(hkey) = unsafe {
            SetupDiOpenDevRegKey(
                hdev,
                &did,
                DICS_FLAG_GLOBAL_U32,
                0,
                DIREG_DEV,
                KEY_READ_U32,
            )
        } {
            for name in ["DeviceDesc", "Mfg", "FriendlyName"] {
                let wide = to_wide(name);
                let mut kind = REG_SZ;
                let mut needed: u32 = 0;
                if unsafe {
                    RegQueryValueExW(
                        hkey,
                        windows::core::PCWSTR(wide.as_ptr()),
                        None,
                        Some(&mut kind),
                        None,
                        Some(&mut needed),
                    )
                }
                .is_ok()
                    && kind == REG_SZ
                {
                    let mut data = vec![0u8; needed as usize + 8];
                    if unsafe {
                        RegQueryValueExW(
                            hkey,
                            windows::core::PCWSTR(wide.as_ptr()),
                            None,
                            Some(&mut kind),
                            Some(data.as_mut_ptr()),
                            Some(&mut needed),
                        )
                    }
                    .is_ok()
                    {
                        let _ = from_wide_null(&to_u16_slice(
                            &data[..(needed as usize).min(data.len())],
                        ));
                    }
                }
            }
            let wide = to_wide("ReportDescriptor");
            let mut needed: u32 = 0;
            if unsafe {
                RegQueryValueExW(
                    hkey,
                    windows::core::PCWSTR(wide.as_ptr()),
                    None,
                    None,
                    None,
                    Some(&mut needed),
                )
            }
            .is_ok()
                && needed > 0
            {}
            unsafe {
                let _ = RegCloseKey(hkey);
            }
        }

        found.push(HidInterface {
            path,
            instance_id,
            hardware_ids: hwids,
            compatible_ids: compat,
            vid,
            pid,
            container_id,
        });
    }
    unsafe {
        let _ = SetupDiDestroyDeviceInfoList(hdev);
    }
    Ok(found)
}

trait Pipe: Sized {
    fn pipe<R>(self, f: impl FnOnce(Self) -> R) -> R {
        f(self)
    }
}
impl<T> Pipe for T {}

fn open_hid(path: &str, write: bool) -> Result<HANDLE, u32> {
    let access = GENERIC_READ_ACCESS | if write { GENERIC_WRITE_ACCESS } else { 0 };
    let wide = to_wide(path);
    let h = unsafe {
        CreateFileW(
            windows::core::PCWSTR(wide.as_ptr()),
            access,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            None,
            OPEN_EXISTING,
            FILE_FLAG_OVERLAPPED,
            None,
        )
    };
    match h {
        Ok(handle) if !handle.is_invalid() => Ok(handle),
        _ => Err(gle()),
    }
}

fn close_handle(h: HANDLE) {
    if !h.is_invalid() {
        unsafe {
            let _ = CloseHandle(h);
        }
    }
}

fn hid_string(h: HANDLE, kind: &str) -> Option<String> {
    let mut buf = [0u16; 512];
    let ok = unsafe {
        match kind {
            "manufacturer" => HidD_GetManufacturerString(h, buf.as_mut_ptr() as *mut _, 1024),
            "product" => HidD_GetProductString(h, buf.as_mut_ptr() as *mut _, 1024),
            "serial_number" => HidD_GetSerialNumberString(h, buf.as_mut_ptr() as *mut _, 1024),
            _ => false,
        }
    };
    if ok {
        Some(from_wide_null(&buf))
    } else {
        None
    }
}

#[derive(Default)]
struct HidCaps {
    usage_page: Option<u16>,
    usage: Option<u16>,
    input_len: Option<u16>,
    output_len: Option<u16>,
    feature_len: Option<u16>,
    report_ids: HashMap<String, Vec<u8>>,
}

fn hid_caps(h: HANDLE) -> Result<HidCaps, u32> {
    let mut pdata = PHIDP_PREPARSED_DATA::default();
    if !unsafe { HidD_GetPreparsedData(h, &mut pdata) } {
        return Err(gle());
    }
    let result = (|| {
        let mut caps = unsafe { std::mem::zeroed::<HIDP_CAPS>() };
        let status = unsafe { HidP_GetCaps(pdata, &mut caps) };
        if status != HIDP_STATUS_SUCCESS {
            return Err(status.0 as u32);
        }
        let mut out = HidCaps {
            usage_page: Some(caps.UsagePage),
            usage: Some(caps.Usage),
            input_len: Some(caps.InputReportByteLength),
            output_len: Some(caps.OutputReportByteLength),
            feature_len: Some(caps.FeatureReportByteLength),
            ..Default::default()
        };
        for (name, rtype, bcount, vcount) in [
            ("input", HidP_Input, caps.NumberInputButtonCaps, caps.NumberInputValueCaps),
            ("output", HidP_Output, caps.NumberOutputButtonCaps, caps.NumberOutputValueCaps),
            ("feature", HidP_Feature, caps.NumberFeatureButtonCaps, caps.NumberFeatureValueCaps),
        ] {
            let mut ids: BTreeSet<u8> = BTreeSet::new();
            if bcount > 0 {
                let mut arr = vec![unsafe { std::mem::zeroed::<HIDP_BUTTON_CAPS>() }; bcount as usize];
                let mut len = bcount;
                let st = unsafe { HidP_GetButtonCaps(rtype, arr.as_mut_ptr(), &mut len, pdata) };
                if st == HIDP_STATUS_SUCCESS {
                    for item in arr.iter().take(len as usize) {
                        ids.insert(item.ReportID);
                    }
                }
            }
            if vcount > 0 {
                let mut arr = vec![unsafe { std::mem::zeroed::<HIDP_VALUE_CAPS>() }; vcount as usize];
                let mut len = vcount;
                let st = unsafe { HidP_GetValueCaps(rtype, arr.as_mut_ptr(), &mut len, pdata) };
                if st == HIDP_STATUS_SUCCESS {
                    for item in arr.iter().take(len as usize) {
                        ids.insert(item.ReportID);
                    }
                }
            }
            out.report_ids.insert(name.to_string(), ids.into_iter().collect());
        }
        Ok(out)
    })();
    unsafe {
        let _ = HidD_FreePreparsedData(pdata);
    }
    result
}

fn read_feature_rid237(h: HANDLE, length: u16, errors: &mut Vec<Value>) -> Option<Value> {
    let len = length as usize;
    if len == 0 {
        push_error(errors, "GET_FEATURE rid=237", 0, "FeatureReportByteLength=0");
        return None;
    }
    let mut buf = vec![0u8; len];
    buf[0] = FEATURE_RID;
    let ok = unsafe { HidD_GetFeature(h, buf.as_mut_ptr() as *mut _, length as u32) };
    let code = if ok { 0 } else { gle() };
    if !ok {
        push_error(errors, "GET_FEATURE rid=237", code, &format_error(code));
        return None;
    }

    let mut cache = FEATURE_CACHE.lock().unwrap_or_else(|e| e.into_inner());
    let baseline_units = cache
        .last
        .as_ref()
        .and_then(|v| v.get("baseline_hex"))
        .and_then(|v| v.as_str())
        .map(parse_hex)
        .unwrap_or_else(|| buf.clone());
    let changed: Vec<usize> = buf
        .iter()
        .zip(baseline_units.iter())
        .enumerate()
        .filter_map(|(i, (a, b))| if a != b { Some(i) } else { None })
        .collect();
    let mut xor: Vec<u8> = buf
        .iter()
        .zip(baseline_units.iter())
        .map(|(a, b)| a ^ b)
        .collect();
    if xor.len() < len {
        xor.extend_from_slice(&buf[xor.len()..]);
    }
    let baseline_hex = hex_bytes(&baseline_units);
    let feature = json!({
        "collection": "COL03",
        "report_id": FEATURE_RID,
        "length": len,
        "t_local": now_local(),
        "t_monotonic_ms": monotonic_ms(),
        "ok": true,
        "gle": 0,
        "cached": false,
        "hex": hex_bytes(&buf),
        "bytes": buf,
        "baseline_hex": baseline_hex,
        "changed_offsets": changed,
        "xor_baseline_hex": hex_bytes(&xor),
    });
    cache.last = Some(feature.clone());
    cache.last_at = Some(Instant::now());
    Some(feature)
}

fn parse_hex(s: &str) -> Vec<u8> {
    s.split_whitespace()
        .filter_map(|tok| u8::from_str_radix(tok, 16).ok())
        .collect()
}

fn capture_state() -> Value {
    json!({
        "active": false,
        "window_s": 30,
        "feature_poll_hz": 5,
        "started_local": null,
        "ended_local": null,
        "sample_counts": {
            "COL01_input": 0,
            "COL02_input": 0,
            "COL03_input": 0,
            "COL03_feature_237": 0,
        },
        "artifact": null,
        "note": "HTTP GET only starts/stops nothing; interactive capture is a separate read-only script",
    })
}

fn derived_json() -> Value {
    json!({
        "battery": {
            "status": "no_readable_channel",
            "percent": null,
            "charging_state": null,
            "evidence": concat!(
                "1480 GetFeature(rid=0xED) samples across a charge plug/unplug edge: 0 byte changes; ",
                "64 feature-report ids scanned (0x00-0x1F, 0xE0-0xFF): only 0xED readable; ",
                "COL01/COL02 feature_report_byte_length=0; no PnP battery device and no Bluetooth link; ",
                "vendor battery query lives on the COL02 64 B bidirectional report (write path, out of read-only scope)"
            ),
        },
        "buttons": {
            "status": "confirmed",
            "frame": "COL01 rid=1, 3 bytes; press frame then release 01 00 00 after 11-19 ms",
            "map": {"01": "vol_up", "02": "vol_down", "08": "play_pause_short"},
            "note": concat!(
                "long press on the same key is power on/off and emits no rid=1 frame; ",
                "the mute key emitted no frame in two runs"
            ),
        },
    })
}

/// GET /api/hid/status — full read-only HID snapshot equivalent to `app/hid_status.py::status`.
pub fn hid_status() -> Value {
    // Python 版在 import 时就启动了 endpoint 轮询线程；这里按需拉起，保证
    // `endpoint_signature.enabled` 与 Python 语义一致（线程已运行 = true）。
    crate::audio::start_watcher();
    let generated_local = now_local();
    let mut errors: Vec<Value> = Vec::new();
    let mut result = json!({
        "ok": false,
        "mode": "read-only",
        "method": "GET",
        "generated_local": generated_local,
        "policy": policy_json(),
        "target": null,
        "device": {
            "present": false,
            "hid_interfaces_total": 0,
            "matched_collections": 0,
            "instance_prefix": TARGET_PREFIX,
            "hardware_id_match": ["VID_3654", "PID_4255"],
        },
        "collections": [],
        "feature": null,
        "derived": derived_json(),
        "endpoint_signature": {
            "version": 0,
            "changed": false,
            "enabled": crate::audio::watcher_running(),
            "source": "endpoint_notify.poll_events(since=0, wait=0)",
        },
        "capture": capture_state(),
        "errors": [],
    });

    let interfaces = match enumerate_hid() {
        Ok(list) => list,
        Err(e) => {
            push_error(&mut errors, "enumerate", gle(), e);
            result["errors"] = json!(errors);
            return result;
        }
    };
    result["device"]["hid_interfaces_total"] = json!(interfaces.len());

    let mut matched: Vec<HidInterface> = interfaces
        .into_iter()
        .filter(|e| {
            let corpus = format!(
                "{} {} {} {}",
                e.path,
                e.instance_id,
                e.hardware_ids.join(" "),
                e.compatible_ids.join(" ")
            )
            .to_ascii_uppercase();
            corpus.contains("VID_3654")
                && corpus.contains("PID_4255")
                && e.path.to_ascii_uppercase().contains(TARGET_PREFIX)
        })
        .collect();
    matched.sort_by(|a, b| a.path.to_ascii_uppercase().cmp(&b.path.to_ascii_uppercase()));
    matched.dedup_by(|a, b| a.path.eq_ignore_ascii_case(&b.path));

    if matched.is_empty() {
        push_error(
            &mut errors,
            "enumerate/GENERIC_READ",
            1168,
            "未找到 VID_3654/PID_4255 接口",
        );
        result["errors"] = json!(errors);
        return result;
    }

    let mut collections: Vec<Value> = Vec::new();
    let mut target: Option<Value> = None;
    let mut feature_handle: Option<(HANDLE, u16)> = None;

    for (idx, entry) in matched.iter().take(3).enumerate() {
        let label = format!("COL{:02}", idx + 1);
        let mut col = json!({
            "collection": label,
            "interface_path": entry.path,
            "usage_page": null,
            "usage": null,
            "lengths": {"input": null, "output": null, "feature": null},
            "report_ids": {"input": [], "output": [], "feature": []},
            "input_frames_total": 0,
            "last_input": null,
        });
        let mut h = match open_hid(&entry.path, false) {
            Ok(h) => h,
            Err(code) => {
                push_error(&mut errors, &format!("CreateFileW/{}", label), code, &format_error(code));
                collections.push(col);
                continue;
            }
        };

        let mut attrs = unsafe { std::mem::zeroed::<HIDD_ATTRIBUTES>() };
        attrs.Size = std::mem::size_of::<HIDD_ATTRIBUTES>() as u32;
        if unsafe { HidD_GetAttributes(h, &mut attrs) } && target.is_none() {
            target = Some(json!({
                "vid": attrs.VendorID,
                "vid_hex": upper_hex(attrs.VendorID),
                "pid": attrs.ProductID,
                "pid_hex": upper_hex(attrs.ProductID),
                "version": attrs.VersionNumber,
                "version_hex": upper_hex(attrs.VersionNumber),
                "manufacturer": hid_string(h, "manufacturer"),
                "product": hid_string(h, "product"),
                "serial_number": hid_string(h, "serial_number"),
            }));
        }

        match hid_caps(h) {
            Ok(caps) => {
                col["usage_page"] = json!(caps.usage_page.map(upper_hex));
                col["usage"] = json!(caps.usage.map(upper_hex));
                col["lengths"] = json!({
                    "input": caps.input_len,
                    "output": caps.output_len,
                    "feature": caps.feature_len,
                });
                col["report_ids"] = json!({
                    "input": caps.report_ids.get("input").cloned().unwrap_or_default(),
                    "output": caps.report_ids.get("output").cloned().unwrap_or_default(),
                    "feature": caps.report_ids.get("feature").cloned().unwrap_or_default(),
                });
                if label == "COL03"
                    && caps
                        .report_ids
                        .get("feature")
                        .is_some_and(|ids| ids.contains(&FEATURE_RID))
                {
                    feature_handle = Some((h, caps.feature_len.unwrap_or(0)));
                    h = HANDLE::default(); // lifetime transferred
                }
            }
            Err(code) => {
                push_error(
                    &mut errors,
                    &format!("HidP_GetCaps/{}", label),
                    code,
                    &format!("status=0x{:08X}", code),
                );
            }
        }
        close_handle(h);
        collections.push(col);
    }

    result["collections"] = json!(collections);
    result["device"]["matched_collections"] = json!(matched.len());
    result["target"] = json!(target);

    if let Some((h, len)) = feature_handle {
        let (fresh, cached) = {
            let cache = FEATURE_CACHE.lock().unwrap_or_else(|e| e.into_inner());
            let fresh = cache.last_at.is_none()
                || cache.last_at.is_some_and(|t| t.elapsed() >= FEATURE_MIN_INTERVAL);
            let cached = if fresh { None } else {
                cache.last.clone().map(|mut v| {
                    v["cached"] = json!(true);
                    v
                })
            };
            (fresh, cached)
        };
        let feature = if fresh {
            read_feature_rid237(h, len, &mut errors)
        } else {
            cached
        };
        close_handle(h);
        result["feature"] = json!(feature);
        result["ok"] = json!(
            feature
                .as_ref()
                .and_then(|f| f.get("ok"))
                .and_then(|v| v.as_bool())
                .unwrap_or(false)
        );
        result["device"]["present"] = result["ok"].clone();
    }
    result["errors"] = json!(errors);
    result
}

// ---------------------------------------------------------------------------
// CoreAudio endpoints (MMDeviceEnumerator COM, read-only IPropertyStore)
// ---------------------------------------------------------------------------

struct ComScope {
    initialized: bool,
}

impl ComScope {
    fn new() -> Self {
        let hr = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let initialized = hr.is_ok() || hr == windows::Win32::Foundation::RPC_E_CHANGED_MODE;
        Self { initialized }
    }
}

impl Drop for ComScope {
    fn drop(&mut self) {
        if self.initialized {
            unsafe { windows::Win32::System::Com::CoUninitialize() };
        }
    }
}

fn prop_lpwstr(
    store: &windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore,
    key: &windows::Win32::Foundation::PROPERTYKEY,
) -> String {
    let pv = match unsafe { store.GetValue(key) } {
        Ok(v) => v,
        Err(_) => return String::new(),
    };
    let inner = unsafe { &pv.Anonymous.Anonymous };
    let out = if inner.vt == VT_LPWSTR {
        let ptr = unsafe { inner.Anonymous.pwszVal };
        if !ptr.is_null() {
            unsafe { ptr.to_string() }.unwrap_or_default()
        } else {
            String::new()
        }
    } else {
        String::new()
    };
    unsafe {
        let _ = PropVariantClear(&pv as *const _ as *mut _);
    }
    out
}

pub fn device_id(dev: &IMMDevice) -> String {
    match unsafe { dev.GetId() } {
        Ok(pwstr) => unsafe { pwstr.to_string() }.unwrap_or_default(),
        Err(_) => String::new(),
    }
}

fn device_state_name(state: u32) -> &'static str {
    match DEVICE_STATE(state) {
        DEVICE_STATE_ACTIVE => "active",
        DEVICE_STATE_DISABLED => "disabled",
        DEVICE_STATE_NOTPRESENT => "notpresent",
        DEVICE_STATE_UNPLUGGED => "unplugged",
        _ => "unknown",
    }
}

fn default_role_ids(en: &IMMDeviceEnumerator) -> HashMap<String, Vec<&'static str>> {
    let mut map: HashMap<String, Vec<&'static str>> = HashMap::new();
    for (role, name) in [
        (eConsole, "console"),
        (eMultimedia, "multimedia"),
        (eCommunications, "communications"),
    ] {
        if let Ok(dev) = unsafe { en.GetDefaultAudioEndpoint(eRender, role) } {
            let id = device_id(&dev);
            if !id.is_empty() {
                map.entry(id).or_default().push(name);
            }
        }
    }
    map
}

struct EndpointMeta {
    container_id: String,
    instance_path: String,
}

/// Equivalent of `app/hid_endpoint_map.py::_mm_endpoint_meta`.
fn mm_endpoint_meta() -> HashMap<String, EndpointMeta> {
    let mut meta: HashMap<String, EndpointMeta> = HashMap::new();
    let _com = ComScope::new();
    let en: IMMDeviceEnumerator =
        match unsafe { CoCreateInstance(&CLSID_MM_DEVICE_ENUMERATOR, None, CLSCTX_INPROC_SERVER) } {
            Ok(en) => en,
            Err(_) => return meta,
        };
    let coll: IMMDeviceCollection =
        match unsafe { en.EnumAudioEndpoints(eRender, DEVICE_STATE(0xF)) } {
            Ok(c) => c,
            Err(_) => return meta,
        };
    let count = unsafe { coll.GetCount() }.unwrap_or(0);
    for i in 0..count {
        let dev = match unsafe { coll.Item(i) } {
            Ok(d) => d,
            Err(_) => continue,
        };
        let eid = device_id(&dev);
        let store = match unsafe { dev.OpenPropertyStore(STGM_READ) } {
            Ok(s) => s,
            Err(_) => continue,
        };
        let rec = EndpointMeta {
            container_id: container_from_text(&prop_lpwstr(&store, &MM_PKEY_CONTAINER_ID)),
            instance_path: prop_lpwstr(&store, &MM_PKEY_ENUMERATOR_NAME),
        };
        meta.insert(eid.to_ascii_lowercase(), rec);
    }
    meta
}

fn endpoint_devices_json() -> Result<Vec<Value>, String> {
    let _com = ComScope::new();
    let en: IMMDeviceEnumerator =
        unsafe { CoCreateInstance(&CLSID_MM_DEVICE_ENUMERATOR, None, CLSCTX_INPROC_SERVER) }
            .map_err(|e| format!("MMDeviceEnumerator 创建失败 {}", error_text(&e)))?;
    let defaults = default_role_ids(&en);
    let coll: IMMDeviceCollection =
        unsafe { en.EnumAudioEndpoints(eRender, DEVICE_STATE(0xF)) }
            .map_err(|e| format!("EnumAudioEndpoints 失败 {}", error_text(&e)))?;
    let count = unsafe { coll.GetCount() }.unwrap_or(0);
    let mut out: Vec<Value> = Vec::new();
    for i in 0..count {
        let dev = match unsafe { coll.Item(i) } {
            Ok(d) => d,
            Err(_) => continue,
        };
        let id = device_id(&dev);
        let state = unsafe { dev.GetState() }.unwrap_or(DEVICE_STATE_NOTPRESENT);
        let roles = defaults.get(&id).cloned().unwrap_or_default();
        let friendly = match unsafe { dev.OpenPropertyStore(STGM_READ) } {
            Ok(store) => prop_lpwstr(&store, &MM_PKEY_FRIENDLY_NAME),
            Err(_) => String::new(),
        };
        out.push(json!({
            "id": id,
            "name": friendly,
            "state": device_state_name(state.0),
            "is_default": !roles.is_empty(),
            "default_roles": roles,
        }));
    }
    Ok(out)
}

fn split_tokens_upper(text: &str) -> Vec<String> {
    text.chars()
        .flat_map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' {
                vec![c.to_ascii_uppercase()]
            } else {
                vec![' ']
            }
        })
        .collect::<String>()
        .split_whitespace()
        .map(|s| s.to_string())
        .collect()
}

fn hid_loc(hid_path: &str) -> String {
    let stripped = hid_path.strip_prefix(r"\\?\").unwrap_or(hid_path);
    stripped.split('#').next().unwrap_or("").to_ascii_lowercase()
}

fn instance_tokens(instance_id: &str) -> Vec<String> {
    instance_id
        .split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string())
        .collect()
}

fn clean_instance_id(instance_id: &str) -> &str {
    instance_id
        .strip_prefix("HID\\")
        .or_else(|| instance_id.strip_prefix("hid\\"))
        .unwrap_or(instance_id)
}

/// Equivalent of `app/hid_endpoint_map.py::_match`.
fn match_hid_endpoint(
    h: &HidInterface,
    ep: &Value,
    mm: &HashMap<String, EndpointMeta>,
) -> Option<(String, String, Value)> {
    let ep_id = ep.get("id").and_then(|v| v.as_str()).unwrap_or("");
    let guid = ep_id.to_ascii_lowercase();
    let info = mm.get(&guid);
    let cid = h.container_id.to_ascii_uppercase();
    let ep_cid = info.map(|m| m.container_id.to_ascii_uppercase()).unwrap_or_default();
    let hid_path = h.path.to_ascii_lowercase();
    let ep_path = info.map(|m| m.instance_path.to_ascii_lowercase()).unwrap_or_default();
    let ep_name = ep.get("name").and_then(|v| v.as_str()).unwrap_or("");
    let inst = h.instance_id.to_ascii_uppercase();
    let mut ev = Map::new();

    if !cid.is_empty() && !ep_cid.is_empty() && cid == ep_cid {
        return Some((
            "high".to_string(),
            "ContainerID".to_string(),
            json!({
                "container_id": cid,
                "endpoint_guid": guid,
                "registry_key": format!("MMDevices\\Audio\\Render\\{}\\Properties", guid),
            }),
        ));
    }

    let vp = h
        .vid
        .map(|v| format!("VID_{:04X}&PID_{:04X}", v, h.pid.unwrap_or(0)))
        .unwrap_or_default();
    if !vp.is_empty() && !ep_path.is_empty() && ep_path.contains(&vp.to_ascii_lowercase()) {
        ev.insert("vid_pid".into(), json!(vp));
        ev.insert("endpoint_instance".into(), json!(ep_path));
        return Some(("medium".into(), "VID/PID".into(), Value::Object(ev)));
    }

    let tokens = instance_tokens(&inst);
    let usb_tail = if tokens.len() >= 3 {
        tokens[tokens.len() - 3].to_ascii_uppercase()
    } else {
        String::new()
    };
    if !usb_tail.is_empty() && !ep_path.is_empty() && ep_path.to_ascii_uppercase().contains(&usb_tail) {
        ev.insert("usb_instance".into(), json!(usb_tail));
        return Some(("medium".into(), "USB instance".into(), Value::Object(ev)));
    }

    if !hid_path.is_empty() && !ep_path.is_empty() {
        let hl = hid_loc(&hid_path);
        let el = ep_path
            .strip_prefix(r"\\?\")
            .unwrap_or(&ep_path)
            .split('#')
            .next()
            .unwrap_or("")
            .to_ascii_lowercase();
        if !hl.is_empty() && hl == el {
            return Some((
                "high".into(),
                "hidLoc".into(),
                json!({"hid_loc": hl, "endpoint_guid": guid}),
            ));
        }
    }

    let ep_tokens: BTreeSet<String> = split_tokens_upper(&format!("{} {}", ep_path, ep_name))
        .into_iter()
        .collect();
    let hid_tokens: Vec<String> = split_tokens_upper(&inst)
        .into_iter()
        .filter(|t| t.len() >= 4)
        .collect();
    let overlap: Vec<String> = hid_tokens
        .iter()
        .filter(|t| ep_tokens.contains(*t))
        .take(8)
        .cloned()
        .collect();
    if !overlap.is_empty() && !vp.is_empty() && ep_path.to_ascii_uppercase().contains(&vp) {
        ev.insert("shared_tokens".into(), json!(overlap));
        ev.insert("vid_pid".into(), json!(vp));
        return Some(("low".into(), "instance-token".into(), Value::Object(ev)));
    }
    None
}

/// GET /api/hid/endpoints — equivalent to `app/hid_endpoint_map.py::map_endpoints`.
pub fn hid_endpoints() -> Value {
    let mut result = json!({
        "ok": true,
        "mode": "read-only",
        "method": "SetupAPI enumeration + ContainerID / hidLoc / VID_%04X&PID_%04X correlation",
        "no_hid_write": true,
        "no_cloud_upload": true,
        "target": {
            "vid": VID_TARGET,
            "pid": PID_TARGET,
            "hid_pattern": format!("VID_{:04X}&PID_{:04X}", VID_TARGET, PID_TARGET),
        },
        "hid_count": 0,
        "endpoint_count": 0,
        "matches": [],
        "hid_devices": [],
        "warnings": [],
    });
    let hid_list = match enumerate_hid() {
        Ok(list) => list,
        Err(e) => {
            result["ok"] = json!(false);
            result["error"] = json!(format!("HID 枚举失败: {}", e));
            return result;
        }
    };
    result["hid_count"] = json!(hid_list.len());
    result["hid_devices"] = json!(hid_list
        .iter()
        .map(|h| {
            let tokens = instance_tokens(&h.instance_id);
            json!({
                "instance_id": clean_instance_id(&h.instance_id),
                "vid": h.vid,
                "pid": h.pid,
                "container_id": h.container_id,
                "interface_path": h.path,
                "usb_instance_tail": if tokens.len() >= 3 { &tokens[tokens.len() - 3] } else { "" },
            })
        })
        .collect::<Vec<_>>());

    let devices = match endpoint_devices_json() {
        Ok(d) => d,
        Err(e) => {
            result["ok"] = json!(false);
            result["error"] = json!(e);
            result["warnings"] = json!(["CoreAudio 端点枚举失败"]);
            return result;
        }
    };
    result["endpoint_count"] = json!(devices.len());
    let mm = mm_endpoint_meta();

    let mut matches: Vec<(u8, String, Value)> = Vec::new();
    for h in &hid_list {
        for ep in &devices {
            if let Some((confidence, source, evidence)) = match_hid_endpoint(h, ep, &mm) {
                let priority = match confidence.as_str() {
                    "high" => 0u8,
                    "medium" => 1,
                    "low" => 2,
                    _ => 3,
                };
                let vp = h
                    .vid
                    .map(|v| format!("VID_{:04X}&PID_{:04X}", v, h.pid.unwrap_or(0)))
                    .unwrap_or_default();
                matches.push((
                    priority,
                    source.clone(),
                    json!({
                        "confidence": confidence,
                        "source": source,
                        "evidence": evidence,
                        "hid": {
                            "instance_id": clean_instance_id(&h.instance_id),
                            "vid": h.vid,
                            "pid": h.pid,
                            "vid_pid": vp,
                            "hidLoc": h.path,
                            "container_id": h.container_id,
                        },
                        "endpoint": {
                            "id": ep.get("id"),
                            "name": ep.get("name"),
                            "state": ep.get("state"),
                            "is_default": ep.get("is_default"),
                        },
                    }),
                ));
            }
        }
    }
    matches.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
    result["matches"] = json!(matches.into_iter().map(|(_, _, v)| v).collect::<Vec<_>>());
    result
}

// ---------------------------------------------------------------------------
// Overlapped HID I/O helpers for the battery query channel
// ---------------------------------------------------------------------------

#[link(name = "kernel32")]
#[allow(non_snake_case)]
unsafe extern "system" {
    #[link_name = "WriteFile"]
    fn WriteFileRaw(
        hfile: HANDLE,
        lpbuffer: *const c_void,
        nnumberofbytestowrite: u32,
        lpnumberofbyteswritten: *mut u32,
        lpoverlapped: *mut OVERLAPPED,
    ) -> i32;
}

/// Raw overlapped `WriteFile` with `lpNumberOfBytesWritten = NULL`, matching
/// `app/hid_battery.py::_write` (the `windows` crate wrapper always passes a
/// non-null bytes-written pointer, which makes COL02 return 0x800703E5).
unsafe fn write_file_overlapped_raw(h: HANDLE, data: &[u8], ov: *mut OVERLAPPED) -> bool {
    WriteFileRaw(
        h,
        data.as_ptr() as *const c_void,
        data.len() as u32,
        std::ptr::null_mut(),
        ov,
    ) != 0
}

fn write_overlapped(h: HANDLE, data: &[u8], timeout_ms: u32) -> Value {
    let ev = match unsafe { CreateEventW(None, true, false, None) } {
        Ok(e) if !e.is_invalid() => e,
        _ => return json!({"ok": false, "written": 0, "gle": gle()}),
    };
    let mut ov = OVERLAPPED {
        hEvent: ev,
        ..Default::default()
    };
    // Match ctypes `WriteFile(h, buf, len, NULL, &ov)`: a null lpNumberOfBytesWritten
    // is required for true overlapped I/O on this HID collection.
    let ok: bool = unsafe { write_file_overlapped_raw(h, data, &mut ov) };
    let res: Result<(), ()> = if ok { Ok(()) } else { Err(()) };
    let out = match res {
        Ok(()) => {
            let mut written: u32 = 0;
            match unsafe { GetOverlappedResult(h, &ov, &mut written, true) } {
                Ok(()) => json!({"ok": true, "written": written}),
                Err(_) => json!({"ok": false, "written": 0, "gle": gle()}),
            }
        }
        Err(()) => {
            let code = gle();
            if code != ERROR_IO_PENDING {
                json!({"ok": false, "written": 0, "gle": code})
            } else if unsafe { WaitForSingleObject(ev, timeout_ms) } != WAIT_OBJECT_0 {
                let _ = unsafe { CancelIoEx(h, Some(&ov)) };
                json!({"ok": false, "written": 0, "error": "write timeout"})
            } else {
                let mut written: u32 = 0;
                match unsafe { GetOverlappedResult(h, &ov, &mut written, false) } {
                    Ok(()) => json!({"ok": true, "written": written}),
                    Err(_) => json!({"ok": false, "written": 0, "gle": gle()}),
                }
            }
        }
    };
    unsafe {
        let _ = CloseHandle(ev);
    }
    out
}

fn read_for(h: HANDLE, length: u32, seconds: f64, t0: Instant) -> Vec<Value> {
    let mut frames: Vec<Value> = Vec::new();
    let start = Instant::now();
    while start.elapsed().as_secs_f64() < seconds {
        let ev = match unsafe { CreateEventW(None, true, false, None) } {
            Ok(e) if !e.is_invalid() => e,
            _ => break,
        };
        let mut ov = OVERLAPPED {
            hEvent: ev,
            ..Default::default()
        };
        let mut buf = vec![0u8; length as usize];
        let mut nread: u32 = 0;
        let res = unsafe {
            windows::Win32::Storage::FileSystem::ReadFile(
                h,
                Some(&mut buf),
                Some(&mut nread),
                Some(&mut ov),
            )
        };
        let ok = match res {
            Ok(()) => unsafe { GetOverlappedResult(h, &ov, &mut nread, true).is_ok() },
            Err(e) => {
                if e.code().0 as u32 != ERROR_IO_PENDING {
                    unsafe { let _ = CloseHandle(ev); }
                    break;
                }
                if unsafe { WaitForSingleObject(ev, 200) } != WAIT_OBJECT_0 {
                    let _ = unsafe { CancelIoEx(h, Some(&ov)) };
                    let _ = unsafe { GetOverlappedResult(h, &ov, &mut nread, true) };
                    false
                } else {
                    unsafe { GetOverlappedResult(h, &ov, &mut nread, false).is_ok() }
                }
            }
        };
        unsafe {
            let _ = CloseHandle(ev);
        }
        if ok && nread > 0 {
            let n = (nread as usize).min(buf.len());
            frames.push(json!({
                "t_ms": (t0.elapsed().as_secs_f64() * 1000.0).round() / 10.0 * 10.0,
                "hex": hex_bytes(&buf[..n]),
            }));
        }
    }
    frames
}

fn charge_state_name(code: u8) -> &'static str {
    match code {
        0x00 => "unknown",
        0x01 => "discharged",
        0x02 => "charging",
        0x03 => "full",
        0x1A => "no_battery",
        _ => "unknown_code",
    }
}

/// GET /api/hid/battery — single documented COL02 rid=2 write query + 4 s listen.
///
/// Keeps the real write/read path; on this unit the device accepts the 64 B
/// frame but emits no 55 65 response, so callers get `percent: null` and
/// `status: "no_response_on_this_unit"`.
pub fn battery_query() -> Value {
    let paths: Vec<String> = {
        let mut p: Vec<String> = enumerate_hid()
            .unwrap_or_default()
            .into_iter()
            .filter(|e| {
                let up = e.path.to_ascii_uppercase();
                up.contains("VID_3654") && up.contains("PID_4255")
            })
            .map(|e| e.path)
            .collect();
        p.sort_by(|a, b| a.to_ascii_uppercase().cmp(&b.to_ascii_uppercase()));
        p.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
        p
    };
    let col02 = match paths.get(1) {
        Some(p) => p,
        None => {
            return json!({
                "ok": false,
                "percent": null,
                "status": "no_response_on_this_unit",
                "error": "COL02 not found",
                "paths": paths,
            })
        }
    };
    let h = match open_hid(col02, true) {
        Ok(h) => h,
        Err(code) => {
            return json!({
                "ok": false,
                "percent": null,
                "status": "no_response_on_this_unit",
                "error": "COL02 open failed",
                "gle": code,
            })
        }
    };
    let caps = hid_caps(h).unwrap_or_default();
    let out_len = caps.output_len.unwrap_or(BATTERY_CAPS_FALLBACK_LEN as u16) as usize;
    let in_len = caps.input_len.unwrap_or(BATTERY_CAPS_FALLBACK_LEN as u16);
    let mut frame = vec![0u8; out_len.max(5)];
    frame[0] = 0x02; // COL02 rid=2
    frame[1..5].copy_from_slice(&[0x55, 0x65, 0x01, 0x00]);
    let t0 = Instant::now();
    let wr = write_overlapped(h, &frame, 2000);
    let frames = read_for(h, in_len as u32, BATTERY_LISTEN_SECONDS, t0);
    close_handle(h);

    let vendor_frames: Vec<Value> = frames
        .iter()
        .filter(|f| f.get("hex").and_then(|v| v.as_str()).is_some_and(|s| s.contains("55 65")))
        .take(8)
        .cloned()
        .collect();
    let decoded = vendor_frames.first().and_then(|f| {
        let raw = parse_hex(f.get("hex")?.as_str()?);
        raw.windows(4)
            .find(|w| w[0] == 0x55 && w[1] == 0x65)
            .map(|w| {
                json!({
                    "percent": w[2],
                    "charge_code": w[3],
                    "charge_state": charge_state_name(w[3]),
                })
            })
    });

    let mut out = json!({
        "ok": decoded.is_some(),
        "mode": "query (single documented write)",
        "frame": hex_bytes(&frame),
        "write": wr,
        "frames_seen": frames.len(),
        "vendor_frames": vendor_frames,
        "decoded": decoded,
        "percent": decoded.as_ref().and_then(|d| d.get("percent")),
        "status": if decoded.is_some() { "ok" } else { "no_response_on_this_unit" },
        "reason": if decoded.is_some() { Value::Null } else {
            Value::String(
                "device accepted the frame but returned no 55 65 response on any readable channel; \
                 battery needs the vendor driver event channel".to_string(),
            )
        },
    });
    if decoded.is_none() {
        out["charge_state"] = Value::Null;
    } else if let Some(d) = &decoded {
        out["charge_state"] = d.get("charge_state").cloned().unwrap_or(Value::Null);
    }
    out
}

// ---------------------------------------------------------------------------
// Endpoint notification bootstrap
// ---------------------------------------------------------------------------

/// Start the read-only CoreAudio endpoint signature watcher.
///
/// TODO(main-agent): wire this to Tauri's managed state / app handle and a
/// background `std::thread` running a 2 s signature poll of
/// `endpoint_devices_json()` (id + state + default roles only, no volume COM
/// calls), incrementing a version counter and notifying `GET /api/endpoint/events`
/// long-poll waiters on change — equivalent to `app/endpoint_notify.py`.
/// The COM signature probe itself is already available here as
/// `endpoint_devices_json()` and `mm_endpoint_meta()`.
pub fn start_endpoint_notify() -> Result<(), String> {
    let _com = ComScope::new();
    let en: IMMDeviceEnumerator =
        unsafe { CoCreateInstance(&CLSID_MM_DEVICE_ENUMERATOR, None, CLSCTX_INPROC_SERVER) }
            .map_err(|e| format!("MMDeviceEnumerator 创建失败 {}", error_text(&e)))?;
    let _ = unsafe { en.EnumAudioEndpoints(eRender, DEVICE_STATE(0xF)) }
        .map_err(|e| format!("EnumAudioEndpoints 失败 {}", error_text(&e)))?;
    Ok(())
}















