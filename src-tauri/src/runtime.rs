//! SpectralAudio APO 运行时控制面：对齐 `app/server.py` 的状态读写与 `/api/*` 响应形状。
//!
//! 仅使用 `std::process::Command` 调用 `spectral_apo_runtime.exe`，并从
//! `%ProgramData%\SpectralAudio\install.json` 读取设备名；不依赖 Python 后端。

use serde_json::{json, Map, Value};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

const CLI_TIMEOUT: Duration = Duration::from_secs(15);
const RUNTIME_EXE: &str = "spectral_apo_runtime.exe";

/// 10 段均衡器的中心频率（Hz）。SpectralAudio 的 `eq` 命令支持第 11..20 个参数
/// 逐个指定频点，这里固定成 31/62/125/250/500/1k/2k/4k/8k/16k
/// （去掉原来的 6 kHz，补上 31 Hz；与厂商 EqBnad1..10 的 30/60/…/16k 一一对应）。
pub const EQ_HZ: [&str; 10] = [
    "31", "62", "125", "250", "500", "1000", "2000", "4000", "8000", "16000",
];

/// 扫描 `%ProgramFiles%\SpectralAudio\*`，返回含 `spectral_apo_runtime.exe` 的目录。
pub fn find_install_dir() -> Option<PathBuf> {
    let pf = env::var("ProgramFiles").unwrap_or_else(|_| r"C:\Program Files".to_string());
    let root = Path::new(&pf).join("SpectralAudio");
    let mut entries: Vec<PathBuf> = fs::read_dir(&root)
        .ok()?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.is_dir() && p.join(RUNTIME_EXE).is_file())
        .collect();
    entries.sort();
    entries.into_iter().next()
}

fn runtime_exe() -> Result<PathBuf, String> {
    find_install_dir()
        .map(|dir| dir.join(RUNTIME_EXE))
        .ok_or_else(|| "未找到 SpectralAudio 安装目录".to_string())
}

/// 执行 APO 运行时 CLI，捕获 stdout/stderr，超时 15 秒；Windows 下不弹出控制台窗口。
pub fn cli(args: &[&str]) -> Result<String, String> {
    let exe = runtime_exe()?;
    let mut cmd = Command::new(&exe);
    cmd.args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);

    let child = cmd
        .spawn()
        .map_err(|e| format!("无法启动 {}: {}", exe.display(), e))?;
    // 等待线程持有 pid；超时后按 pid 终止，避免留下孤儿进程。
    let pid = child.id();
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let result = child.wait_with_output();
        let _ = tx.send(result);
    });
    let output = match rx.recv_timeout(CLI_TIMEOUT) {
        Ok(Ok(o)) => o,
        Ok(Err(e)) => return Err(format!("等待 CLI 失败: {}", e)),
        Err(_) => {
            kill_by_pid(pid);
            return Err("CLI 执行超时（15 秒）".to_string());
        }
    };
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    if output.status.success() {
        Ok(stdout.trim().to_string())
    } else {
        let err = stderr.trim();
        let out = stdout.trim();
        Err(if !err.is_empty() {
            err.to_string()
        } else if !out.is_empty() {
            out.to_string()
        } else {
            "写入失败（需要管理员权限）".to_string()
        })
    }
}

/// 超时兜底：仅终止本次启动的 CLI 子进程。
#[cfg(windows)]
fn kill_by_pid(pid: u32) {
    // windows-sys / winapi 未在 Cargo.toml 中直连，调用系统 taskkill 结束该 pid。
    let _ = Command::new("taskkill")
        .args(["/PID", &pid.to_string(), "/F", "/T"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .status();
}

#[cfg(not(windows))]
fn kill_by_pid(_pid: u32) {}

/// `server.py::decode` 第 82-92 行的位域公式。
pub fn decode(word: u32) -> Value {
    let w = word & 0xFFFF_FFFF;
    let strength10 = if (w >> 27) & 1 == 0 {
        1000
    } else {
        ((w >> 17) & 1023) | ((w >> 18) & 1024)
    };
    json!({
        "game": (w & 3) | ((w >> 13) & 4),
        "level": ((w >> 2) & 3) | ((w >> 14) & 4),
        "bypass": ((w >> 4) & 1) != 0,
        "gain": (w >> 5) & 1023,
        "strength10": strength10,
    })
}

/// `server.py::encode` 第 94-103 行的位域公式。
pub fn encode(d: &Value) -> u32 {
    fn num_of(v: Option<&Value>) -> u32 {
        v.and_then(Value::as_i64)
            .map(|x| x as u32)
            .or_else(|| v.and_then(Value::as_u64).map(|x| x as u32))
            .unwrap_or(0)
    }
    let num = |k: &str| -> u32 { num_of(d.get(k)) };
    let g = num("game");
    let lv = num("level");
    let mut w = (g & 3) | ((g & 4) << 13) | ((lv & 3) << 2) | ((lv & 4) << 14);
    if d.get("bypass").and_then(Value::as_bool).unwrap_or(false) {
        w |= 1 << 4;
    }
    w |= (num("gain") & 1023) << 5;
    let s10 = d
        .get("strength10")
        .map(|v| num_of(Some(v)))
        .unwrap_or(1000);
    if s10 != 1000 {
        w |= ((s10 & 1023) << 17) | ((s10 & 1024) << 18) | (1 << 27);
    }
    w & 0xFFFF_FFFF
}

fn status_raw() -> Option<Value> {
    let out = cli(&["status"]).ok()?;
    if out.is_empty() {
        return None;
    }
    serde_json::from_str(&out).ok()
}

fn read_install_meta() -> Value {
    let program_data =
        env::var("ProgramData").unwrap_or_else(|_| r"C:\ProgramData".to_string());
    let path = Path::new(&program_data)
        .join("SpectralAudio")
        .join("install.json");
    fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str::<Value>(s.trim_start_matches('\u{feff}')).ok())
        .unwrap_or_else(|| Value::Object(Map::new()))
}

fn num_or(v: Option<&Value>, default: i64) -> i64 {
    v.and_then(Value::as_i64)
        .or_else(|| v.and_then(Value::as_u64).map(|x| x as i64))
        .or_else(|| v.and_then(Value::as_f64).map(|x| x as i64))
        .unwrap_or(default)
}

/// 单个 `Value` → f64（兼容整数与浮点）。
fn val_f64(v: &Value) -> Option<f64> {
    v.as_f64()
        .or_else(|| v.as_i64().map(|x| x as f64))
        .or_else(|| v.as_u64().map(|x| x as f64))
}

fn bands_f64(v: Option<&Value>) -> Vec<f64> {
    v.and_then(Value::as_array)
        .map(|arr| arr.iter().filter_map(val_f64).collect())
        .unwrap_or_default()
}

/// Python `round()`（银行家舍入，half-to-even）。
fn py_round(x: f64) -> f64 {
    if !x.is_finite() {
        return 0.0;
    }
    let r = x.round();
    if (x - x.trunc()).abs() == 0.5 && (r % 2.0) != 0.0 {
        r - x.signum()
    } else {
        r
    }
}

fn py_round_i64(x: f64) -> i64 {
    py_round(x) as i64
}

fn round2(x: f64) -> f64 {
    py_round(x * 100.0) / 100.0
}

fn value_or_zero(v: Option<&Value>) -> Value {
    v.cloned().unwrap_or(Value::from(0))
}

fn live_instance(st: &Value) -> Option<&Value> {
    st.get("instances")
        .and_then(Value::as_array)?
        .iter()
        .filter(|i| num_or(i.get("frames"), 0) > 0)
        .max_by_key(|i| num_or(i.get("frames"), 0))
}

/// 根据当前 APO EQ 刻度推断倍率：有 |band| > 6 时为 100，否则为 1。
pub fn eq_unit() -> f64 {
    let st = status_raw().unwrap_or_else(|| Value::Object(Map::new()));
    let mut raw = bands_f64(st.get("eq").and_then(|v| v.get("bands")));
    if raw.is_empty() {
        raw = vec![0.0; 10];
    }
    if raw.iter().any(|b| b.abs() > 6.0) {
        100.0
    } else {
        1.0
    }
}

/// `server.py::api_status()` 第 129-156 行。
pub fn status() -> Value {
    let meta = read_install_meta();
    let device = meta
        .get("endpoint_name")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let st = match status_raw() {
        Some(s) if !s.get("error").map_or(false, |e| !e.is_null() && e != 0) => s,
        _ => {
            return json!({
                "connected": false,
                "device": device,
                "rate": 48000,
                "channels": 2,
                "gain": 100.0,
                "bypass": false,
                "drc": {"enabled": false, "mode": 0},
                "eq": {"enabled": false, "bands": [0, 0, 0, 0, 0, 0, 0, 0, 0, 0], "raw_unit": 1.0},
                "stats": {"callbacks": 0, "faults": 0, "max_callback_us": 0},
            });
        }
    };

    let settings_raw = value_or_zero(st.get("settings"));
    let settings_num = num_or(st.get("settings"), 0) as u32;
    let d = decode(settings_num);
    let li = live_instance(&st).cloned().unwrap_or_else(|| Value::Object(Map::new()));
    let eq = st
        .get("eq")
        .filter(|v| !v.is_null())
        .cloned()
        .unwrap_or_else(|| Value::Object(Map::new()));

    let mut raw_bands: Vec<f64> = bands_f64(eq.get("bands"));
    if raw_bands.is_empty() {
        raw_bands = vec![0.0; 10];
    }
    raw_bands.truncate(10);
    let unit = if raw_bands.iter().any(|b| b.abs() > 6.0) {
        100.0
    } else {
        1.0
    };
    let mut bands: Vec<f64> = raw_bands.iter().map(|b| round2(b / unit)).collect();
    while bands.len() < 10 {
        bands.push(0.0);
    }

    let drc_obj = st
        .get("drc")
        .filter(|v| !v.is_null())
        .cloned()
        .unwrap_or_else(|| Value::Object(Map::new()));
    let rate = num_or(li.get("rate"), 48000);
    let rate = if rate == 0 { 48000 } else { rate };
    let channels = num_or(li.get("channels"), 2);
    let channels = if channels == 0 { 2 } else { channels };
    let strength10 = num_or(d.get("strength10"), 1000);

    json!({
        "connected": true,
        "device": device,
        "rate": rate,
        "channels": channels,
        "gain": round2(strength10 as f64 / 10.0),
        "bypass": d.get("bypass").and_then(Value::as_bool).unwrap_or(false),
        "drc": {
            "enabled": drc_obj.get("enabled").and_then(Value::as_bool).unwrap_or(false),
            "mode": num_or(drc_obj.get("mode"), 0),
            "code": (settings_num >> 29) & 7,
        },
        "eq": {
            "enabled": eq.get("enabled").and_then(Value::as_bool).unwrap_or(false),
            "bands": bands,
            "raw_unit": unit,
        },
        "stats": {
            "callbacks": value_or_zero(li.get("callbacks")),
            "faults": value_or_zero(li.get("faults")),
            "max_callback_us": value_or_zero(li.get("max_callback_us")),
        },
        "settings": settings_raw,
    })
}

/// 与 `apply_settings(mutator)` 等价：读 raw status → decode → 改写 → `set <word>`。
fn apply_settings<F>(mutator: F) -> Result<(), String>
where
    F: FnOnce(&mut Value),
{
    let st = status_raw().ok_or_else(|| "读取状态失败".to_string())?;
    let mut d = decode(num_or(st.get("settings"), 0) as u32);
    mutator(&mut d);
    let word = encode(&d);
    cli(&["set", &word.to_string()])?;
    Ok(())
}

fn ok_response() -> Value {
    json!({"ok": true, "error": null, "status": status()})
}

fn err_response(msg: impl Into<String>) -> Value {
    let msg = msg.into();
    json!({"ok": false, "error": if msg.is_empty() { "写入失败（需要管理员权限）" } else { &msg }, "status": status()})
}

pub fn set_gain(percent: u16) -> Value {
    let pct = (percent as f64).clamp(0.0, 200.0);
    let strength10 = py_round_i64(pct * 10.0);
    match apply_settings(|d| {
        d["strength10"] = json!(strength10);
    }) {
        Ok(()) => ok_response(),
        Err(e) => err_response(e),
    }
}

pub fn set_bypass(enabled: bool) -> Value {
    match apply_settings(|d| {
        d["bypass"] = json!(enabled);
    }) {
        Ok(()) => ok_response(),
        Err(e) => err_response(e),
    }
}

pub fn set_drc(enabled: bool, mode: u8) -> Value {
    let mode = (mode as i64).clamp(1, 4);
    // 实测映射（work\verify\r34_drc_map.out）：CLI `drc 1 <n>` 把 settings bits 29..31 写成 n+1，
    // CLI 自己回报的 code 也是 n+1。所以 UI 模式 1..4 == CLI 参数 1..4 == 回读 code 2..5；
    // `drc 1 5` / `drc 1 6` 会 exit 2 且不改位域，不能发。
    let code = if enabled { mode + 1 } else { 0 };
    let arg = if enabled { mode } else { 0 };
    let c = arg.to_string();
    let flag = if enabled { "1" } else { "0" };
    let cli_res = cli(&["drc", flag, &c]);
    let applied = status_raw()
        .map(|st| (num_or(st.get("settings"), 0) as u32 >> 29) & 7)
        .unwrap_or(0);
    if applied == code as u32 {
        ok_response()
    } else {
        let msg = match cli_res {
            Err(e) if !e.is_empty() => e,
            _ => format!("DRC 写入未生效：回读 code={}，期望={}", applied, code),
        };
        err_response(msg)
    }
}

pub fn set_eq(enabled: bool, bands: &[f64]) -> Value {
    let mut clamped: Vec<f64> = bands
        .iter()
        .take(10)
        .map(|b| b.clamp(-6.0, 6.0))
        .collect();
    while clamped.len() < 10 {
        clamped.push(0.0);
    }
    let u = eq_unit();
    let mut args: Vec<String> = Vec::with_capacity(22);
    args.push("eq".to_string());
    args.push(if enabled { "1" } else { "0" }.to_string());
    for b in &clamped {
        args.push(py_round_i64(b * u).to_string());
    }
    args.extend(EQ_HZ.iter().map(|s| s.to_string()));
    let refs: Vec<&str> = args.iter().map(String::as_str).collect();
    match cli(&refs) {
        Ok(_) => ok_response(),
        Err(e) => err_response(e),
    }
}

pub fn preset(name: &str) -> Option<(&'static str, i64, bool, u8, [f64; 10], bool)> {
    match name {
        "均衡" => Some(("均衡", 100, false, 0, [0.0; 10], false)),
        "脚步" => Some((
            "脚步",
            120,
            false,
            0,
            [0.0, 0.0, 1.0, 2.0, 2.0, 1.0, 0.0, -1.0, -1.0, 0.0],
            true,
        )),
        "夜间" => Some((
            "夜间",
            80,
            true,
            1,
            [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, -2.0, -2.0, -1.0],
            true,
        )),
        "7.1定位" => Some((
            "7.1定位",
            120,
            false,
            0,
            [0.0, 0.0, 1.0, 2.0, 3.0, 2.0, 1.0, 0.0, -1.0, -1.0],
            true,
        )),
        // 用户导入的三套 10 段曲线（31/62/125/250/500/1k/2k/4k/8k/16k）
        "你现在" => Some((
            "你现在",
            100,
            false,
            0,
            [-3.0, -3.0, -1.0, 1.0, 3.0, 3.0, 2.0, 0.0, 0.0, -1.0],
            true,
        )),
        "反无名专用" => Some((
            "反无名专用",
            100,
            false,
            0,
            [-4.0, -3.0, 0.0, 3.0, 4.0, 4.0, 3.0, 1.0, 0.0, -1.0],
            true,
        )),
        "折中通用" => Some((
            "折中通用",
            100,
            false,
            0,
            [-3.0, -2.0, 0.0, 2.0, 3.0, 3.0, 2.0, 1.0, 0.0, -1.0],
            true,
        )),
        _ => None,
    }
}

/// `server.py::apply_preset()`：gain → drc → eq 三步写入；对应 `/api/preset` 响应形状。
pub fn apply_preset(name: &str) -> Value {
    // 内建 4 个预设之外，回退到官网厂商档位（FPS / MOBA / MMORPG …），
    // 与 app/server.py::apply_preset() 的规格一致：shifter 决定增益，DRC 关，EQ 按档位。
    let mut is_vendor = false;
    let spec = match preset(name) {
        Some(p) => p,
        None => {
            let cat = crate::catalog::catalog();
            let hit = cat
                .get("vendor_profiles")
                .and_then(Value::as_array)
                .and_then(|a| {
                    a.iter()
                        .find(|p| p.get("name").and_then(Value::as_str) == Some(name))
                })
                .cloned();
            let Some(vp) = hit else {
                return json!({"ok": false, "error": "未知预设", "name": name});
            };
            is_vendor = true;
            let truthy = |v: Option<&Value>| {
                v.map(|x| {
                    x.as_f64().unwrap_or(0.0) != 0.0 || x.as_bool().unwrap_or(false)
                })
                .unwrap_or(false)
            };
            let shifter = truthy(vp.get("shifter"));
            let eq_enabled = truthy(vp.get("eq_enabled"));
            let mut bands = [0.0f64; 10];
            if let Some(arr) = vp.get("eq").and_then(Value::as_array) {
                for (i, x) in arr.iter().take(10).enumerate() {
                    let v = x.as_f64().unwrap_or(0.0).trunc();
                    bands[i] = v.clamp(-15.0, 15.0);
                }
            }
            (
                "__vendor",
                if shifter { 120 } else { 100 },
                false,
                0u8,
                bands,
                eq_enabled,
            )
        }
    };
    let (_, gain, drc_enabled, drc_mode, eq_bands, eq_enabled) = spec;
    let strength10 = gain * 10;
    let r1 = apply_settings(|d| {
        d["strength10"] = json!(strength10);
    });
    let m1 = r1.as_ref().err().cloned().unwrap_or_default();
    let ok2 = set_drc(drc_enabled, drc_mode);
    let u = eq_unit();
    let mut args: Vec<String> = Vec::with_capacity(22);
    args.push("eq".to_string());
    args.push(if eq_enabled { "1" } else { "0" }.to_string());
    for b in &eq_bands {
        args.push(py_round_i64(b * u).to_string());
    }
    args.extend(EQ_HZ.iter().map(|s| s.to_string()));
    let refs: Vec<&str> = args.iter().map(String::as_str).collect();
    let r3 = cli(&refs);
    let (ok3, e3) = match r3 {
        Ok(_) => (true, String::new()),
        Err(e) => (false, e),
    };
    let ok2_bool = ok2
        .get("ok")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let e2 = ok2
        .get("error")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let mut ok = r1.is_ok() && ok2_bool && ok3;
    let mut msg = [m1, e2, e3]
        .into_iter()
        .find(|s| !s.is_empty())
        .unwrap_or_default();
    // 厂商档位：同时写厂商存储（不需要管理员），与 Python 版一致。
    let mut synced = false;
    if is_vendor {
        let vals: Vec<i64> = eq_bands.iter().map(|x| (x.round() as i64).clamp(-12, 12)).collect();
        let bands: Vec<f64> = vals.iter().map(|v| *v as f64).collect();
        let any = vals.iter().any(|v| *v != 0);
        let props = crate::eqapply::eq_props(&bands, any);
        match crate::audio::vendor_set_props(&props, true, None, "dh-preset", Some("playback")) {
            Ok(v) => {
                synced = v.get("ok").and_then(Value::as_bool).unwrap_or(false);
                if synced {
                    ok = true;
                    msg = if ok3 {
                        "已同步厂商存储".to_string()
                    } else {
                        "已同步厂商存储 · APO 写入失败（需管理员）".to_string()
                    };
                }
            }
            Err(e) => {
                if msg.is_empty() {
                    msg = e;
                }
            }
        }
    }
    json!({
        "ok": ok,
        "error": if ok { String::new() } else { msg },
        "name": name,
        "vendor_synced": synced,
        "apo_ok": r1.is_ok() && ok2_bool && ok3,
    })
}

fn arg_str<'a>(args: &'a Value, key: &str) -> &'a str {
    args.get(key).and_then(Value::as_str).unwrap_or("")
}

fn arg_bool(args: &Value, key: &str) -> bool {
    args.get(key)
        .and_then(Value::as_bool)
        .or_else(|| args.get(key).and_then(Value::as_i64).map(|v| v != 0))
        .unwrap_or(false)
}

fn arg_u16(args: &Value, key: &str, default: u16) -> u16 {
    args.get(key)
        .and_then(Value::as_f64)
        .map(|v| v.round().clamp(0.0, u16::MAX as f64) as u16)
        .unwrap_or(default)
}

fn arg_bands(args: &Value) -> Vec<f64> {
    let mut bands = bands_f64(args.get("bands"));
    if bands.is_empty() {
        bands = vec![0.0; 10];
    }
    bands
}

/// Tauri `invoke` 分发入口：命令名对齐 Python `/api/*` 路径。
pub fn invoke(command: &str, args: &Value) -> Result<Value, String> {
    let a = args
        .as_object()
        .map(|m| Value::Object(m.clone()))
        .unwrap_or_else(|| Value::Object(Map::new()));
    let cmd = command.trim_start_matches('/');
    let cmd = cmd.strip_prefix("api/").unwrap_or(cmd);
    Ok(match cmd {
        "status" => status(),
        "gain" => set_gain(arg_u16(&a, "percent", 100)),
        "bypass" => set_bypass(arg_bool(&a, "enabled")),
        "drc" => set_drc(arg_bool(&a, "enabled"), arg_u16(&a, "mode", 1) as u8),
        "eq" => set_eq(arg_bool(&a, "enabled"), &arg_bands(&a)),
        "preset" => apply_preset(arg_str(&a, "name")),
        "presets" => json!({
            "均衡": {"gain": 100, "drc": [false, 0], "eq": [0, 0, 0, 0, 0, 0, 0, 0, 0, 0], "eq_enabled": false},
            "脚步": {"gain": 120, "drc": [false, 0], "eq": [0, 0, 1, 2, 2, 1, 0, -1, -1, 0], "eq_enabled": true},
            "夜间": {"gain": 80, "drc": [true, 1], "eq": [0, 0, 0, 0, 0, 0, 0, -2, -2, -1], "eq_enabled": true},
            "7.1定位": {"gain": 120, "drc": [false, 0], "eq": [0, 0, 1, 2, 3, 2, 1, 0, -1, -1], "eq_enabled": true},
        }),
        "eq_unit" => json!({"unit": eq_unit()}),
        _ => return Err(format!("未知命令: {}", command)),
    })
}

pub fn devices() -> Value {
    let Some(dir) = find_install_dir() else { return json!([]); };
    let exe = dir.join("spectral_apo_measure.exe");
    if !exe.is_file() { return json!([]); }
    // `spectral_apo_measure.exe` 是 console 子系统（PE Subsystem=3）。从 GUI 进程直接
    // `Command::new(..).output()` 又没带 CREATE_NO_WINDOW 时，Windows 会为它分配一个
    // conhost 控制台窗口——首屏 `loadDevices()` 会连着调用好几次，用户看到的就是
    // 「打开软件前几秒弹出一个 cmd 黑框」。和 `cli()` 一样按无窗口方式起。
    let mut cmd = Command::new(exe);
    cmd.arg("--list").stdout(Stdio::piped()).stderr(Stdio::piped());
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    let out = cmd.output();
    if let Ok(o) = out {
        let txt = String::from_utf8_lossy(&o.stdout);
        if let Some(i) = txt.find('[') {
            if let Ok(v) = serde_json::from_str::<Value>(&txt[i..]) { return v; }
        }
    }
    json!([])
}

pub fn presets() -> Value {
    json!({
        "均衡": {"gain": 100, "drc": [false, 0], "eq": [0,0,0,0,0,0,0,0,0,0], "eq_enabled": false},
        "脚步": {"gain": 120, "drc": [false, 0], "eq": [0,0,1,2,2,1,0,-1,-1,0], "eq_enabled": true},
        "夜间": {"gain": 80,  "drc": [true, 1], "eq": [0,0,0,0,0,0,0,-2,-2,-1], "eq_enabled": true},
        "7.1定位": {"gain": 120, "drc": [false, 0], "eq": [0,0,1,2,3,2,1,0,-1,-1], "eq_enabled": true},
        "你现在": {"gain": 100, "drc": [false, 0], "eq": [-3,-3,-1,1,3,3,2,0,0,-1], "eq_enabled": true},
        "反无名专用": {"gain": 100, "drc": [false, 0], "eq": [-4,-3,0,3,4,4,3,1,0,-1], "eq_enabled": true},
        "折中通用": {"gain": 100, "drc": [false, 0], "eq": [-3,-2,0,2,3,3,2,1,0,-1], "eq_enabled": true},
    })
}
