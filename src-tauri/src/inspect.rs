//! 固件包只读检查 与 离线 ASR 状态（移植自 server.py / asr_local.py）
//!
//! `firmware_inspect` 逐字对齐 `server.py::inspect_firmware`：1 MiB 分块算 SHA256、
//! 只读前 4 MiB、按 latin-1 / utf-16-le 两种解码做正则式字符串启发式提取。
//! `asr_status` 逐字对齐 `asr_local.py::status()`：只读递归找 4 个模型文件，`ready` 恒 false。
//! 本文件自带 SHA-256 与手写扫描器，不引入 sha2 / regex 依赖，也不改 Cargo.toml。

use serde_json::{json, Map, Value};
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};

const FW_FIELDS: [&str; 4] = ["ProjectID", "ModelName", "FirmwareVersion", "FirmwareType"];

// ---------------------------------------------------------------- SHA-256

const SHA256_K: [u32; 64] = [
    0x428a_2f98, 0x7137_4491, 0xb5c0_fbcf, 0xe9b5_dba5, 0x3956_c25b, 0x59f1_11f1, 0x923f_82a4,
    0xab1c_5ed5, 0xd807_aa98, 0x1283_5b01, 0x2431_85be, 0x550c_7dc3, 0x72be_5d74, 0x80de_b1fe,
    0x9bdc_06a7, 0xc19b_f174, 0xe49b_69c1, 0xefbe_4786, 0x0fc1_9dc6, 0x240c_a1cc, 0x2de9_2c6f,
    0x4a74_84aa, 0x5cb0_a9dc, 0x76f9_88da, 0x983e_5152, 0xa831_c66d, 0xb003_27c8, 0xbf59_7fc7,
    0xc6e0_0bf3, 0xd5a7_9147, 0x06ca_6351, 0x1429_2967, 0x27b7_0a85, 0x2e1b_2138, 0x4d2c_6dfc,
    0x5338_0d13, 0x650a_7354, 0x766a_0abb, 0x81c2_c92e, 0x9272_2c85, 0xa2bf_e8a1, 0xa81a_664b,
    0xc24b_8b70, 0xc76c_51a3, 0xd192_e819, 0xd699_0624, 0xf40e_3585, 0x106a_a070, 0x19a4_c116,
    0x1e37_6c08, 0x2748_774c, 0x34b0_bcb5, 0x391c_0cb3, 0x4ed8_aa4a, 0x5b9c_ca4f, 0x682e_6ff3,
    0x748f_82ee, 0x78a5_636f, 0x84c8_7814, 0x8cc7_0208, 0x90be_fffa, 0xa450_6ceb, 0xbef9_a3f7,
    0xc671_78f2,
];

struct Sha256 {
    state: [u32; 8],
    buf: [u8; 64],
    buflen: usize,
    len: u64,
}

impl Sha256 {
    fn new() -> Self {
        Self {
            state: [
                0x6a09_e667,
                0xbb67_ae85,
                0x3c6e_f372,
                0xa54f_f53a,
                0x510e_527f,
                0x9b05_688c,
                0x1f83_d9ab,
                0x5be0_cd19,
            ],
            buf: [0u8; 64],
            buflen: 0,
            len: 0,
        }
    }

    fn compress(&mut self, block: &[u8; 64]) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                block[i * 4],
                block[i * 4 + 1],
                block[i * 4 + 2],
                block[i * 4 + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let mut h = self.state;
        for i in 0..64 {
            let s1 = h[4].rotate_right(6) ^ h[4].rotate_right(11) ^ h[4].rotate_right(25);
            let ch = (h[4] & h[5]) ^ ((!h[4]) & h[6]);
            let t1 = h[7]
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(SHA256_K[i])
                .wrapping_add(w[i]);
            let s0 = h[0].rotate_right(2) ^ h[0].rotate_right(13) ^ h[0].rotate_right(22);
            let maj = (h[0] & h[1]) ^ (h[0] & h[2]) ^ (h[1] & h[2]);
            let t2 = s0.wrapping_add(maj);
            h[7] = h[6];
            h[6] = h[5];
            h[5] = h[4];
            h[4] = h[3].wrapping_add(t1);
            h[3] = h[2];
            h[2] = h[1];
            h[1] = h[0];
            h[0] = t1.wrapping_add(t2);
        }
        for i in 0..8 {
            self.state[i] = self.state[i].wrapping_add(h[i]);
        }
    }

    fn update(&mut self, mut data: &[u8]) {
        self.len = self.len.wrapping_add(data.len() as u64);
        if self.buflen > 0 {
            let take = (64 - self.buflen).min(data.len());
            self.buf[self.buflen..self.buflen + take].copy_from_slice(&data[..take]);
            self.buflen += take;
            data = &data[take..];
            if self.buflen == 64 {
                let block = self.buf;
                self.compress(&block);
                self.buflen = 0;
            }
        }
        while data.len() >= 64 {
            let mut block = [0u8; 64];
            block.copy_from_slice(&data[..64]);
            self.compress(&block);
            data = &data[64..];
        }
        if !data.is_empty() {
            self.buf[..data.len()].copy_from_slice(data);
            self.buflen = data.len();
        }
    }

    fn finish(mut self) -> [u8; 32] {
        let bitlen = self.len.wrapping_mul(8);
        self.update(&[0x80]);
        while self.buflen != 56 {
            self.update(&[0x00]);
        }
        self.update(&bitlen.to_be_bytes());
        let mut out = [0u8; 32];
        for (i, w) in self.state.iter().enumerate() {
            out[i * 4..i * 4 + 4].copy_from_slice(&w.to_be_bytes());
        }
        out
    }
}

fn sha256_file(path: &Path) -> std::io::Result<String> {
    let mut f = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    let digest = hasher.finish();
    let mut hex = String::with_capacity(64);
    for b in digest {
        hex.push_str(&format!("{:02x}", b));
    }
    Ok(hex)
}

// ------------------------------------------------- 固件元数据启发式提取

/// Python `\s`：Unicode White_Space 加上 `str.isspace` 额外认可的 0x1C-0x1F。
fn py_space(c: char) -> bool {
    c.is_whitespace() || ('\u{1c}'..='\u{1f}').contains(&c)
}

fn is_value_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '.' || c == '_' || c == '-'
}

/// 等价于 `re.search(key + r'["\']?\s*[:=]\s*["\']?([A-Za-z0-9._\-]{1,48})', text)`
fn search_field(chars: &[char], key: &str) -> Option<String> {
    let k: Vec<char> = key.chars().collect();
    let n = chars.len();
    if k.is_empty() || n < k.len() {
        return None;
    }
    for i in 0..=(n - k.len()) {
        if chars[i..i + k.len()] != k[..] {
            continue;
        }
        let mut j = i + k.len();
        if j < n && (chars[j] == '"' || chars[j] == '\'') {
            j += 1;
        }
        while j < n && py_space(chars[j]) {
            j += 1;
        }
        if j >= n || (chars[j] != ':' && chars[j] != '=') {
            continue;
        }
        j += 1;
        while j < n && py_space(chars[j]) {
            j += 1;
        }
        if j < n && (chars[j] == '"' || chars[j] == '\'') {
            j += 1;
        }
        let start = j;
        while j < n && j - start < 48 && is_value_char(chars[j]) {
            j += 1;
        }
        if j > start {
            return Some(chars[start..j].iter().collect());
        }
    }
    None
}

/// Python `bytes.decode("latin-1")`：逐字节映射到 U+0000..U+00FF。
fn decode_latin1(bytes: &[u8]) -> Vec<char> {
    bytes.iter().map(|&b| b as char).collect()
}

/// Python `bytes.decode("utf-16-le", "ignore")`：小端 u16 组装，孤立代理项丢弃。
fn decode_utf16le(bytes: &[u8]) -> Vec<char> {
    let units = bytes
        .chunks_exact(2)
        .map(|c| u16::from_le_bytes([c[0], c[1]]));
    let mut out = Vec::with_capacity(bytes.len() / 2);
    for r in std::char::decode_utf16(units) {
        if let Ok(c) = r {
            out.push(c);
        }
    }
    out
}

/// Python `os.path.basename`（ntpath 语义：`/` 与 `\` 都算分隔符）。
fn basename(path: &str) -> &str {
    match path.rfind(|c| c == '\\' || c == '/') {
        Some(i) => &path[i + 1..],
        None => path,
    }
}

/// Python `os.path.splitext(name)[1].lower()`：前导点不算扩展名分隔。
fn splitext_lower(name: &str) -> String {
    match name.rfind('.') {
        Some(i) if !name[..i].chars().all(|c| c == '.') => name[i..].to_lowercase(),
        _ => String::new(),
    }
}

pub fn firmware_inspect(path: &str) -> Result<Value, String> {
    if path.is_empty() || !Path::new(path).is_file() {
        return Err(format!("文件不存在：{}", path));
    }
    let p = Path::new(path);
    let size = fs::metadata(p).map_err(|e| format!("读取失败：{}", e))?.len();

    let sha256 = sha256_file(p).map_err(|e| format!("读取失败：{}", e))?;

    let mut head = Vec::new();
    {
        let f = File::open(p).map_err(|e| format!("读取失败：{}", e))?;
        f.take(4 << 20)
            .read_to_end(&mut head)
            .map_err(|e| format!("读取失败：{}", e))?;
    }

    let mut found: Map<String, Value> = Map::new();
    for chars in [decode_latin1(&head), decode_utf16le(&head)] {
        for key in FW_FIELDS {
            if found.contains_key(key) {
                continue;
            }
            if let Some(v) = search_field(&chars, key) {
                found.insert(key.to_string(), Value::String(v));
            }
        }
    }

    let name = basename(path).to_string();
    Ok(json!({
        "ok": true,
        "path": path,
        "name": name,
        "size": size,
        "sha256": sha256,
        "ext": splitext_lower(&name),
        "metadata": Value::Object(found.clone()),
        "metadata_complete": found.len() == FW_FIELDS.len(),
        "note": "元数据为文件内字符串启发式提取，仅用于核对；不执行任何刷写。",
    }))
}

// ------------------------------------------------------------- 离线 ASR

const OPT_IN_ENV: &str = "DH_ASR_LOCAL_OPT_IN";
const LIB_ENV: &str = "DH_SHERPA_ONNX_LIB";
const ABI_VERSION_SYMBOL: &str = "SherpaOnnxGetVersion";
const ABI_CREATOR_SYMBOL: &str = "SherpaOnnxCreateOnlineRecognizer";
const ABI_EXPECTED_VERSION: &str = "1.13.8";

const MODEL_FILES: [(&str, &str); 4] = [
    ("encoder", "encoder.int8.onnx"),
    ("decoder", "decoder.onnx"),
    ("joiner", "joiner.int8.onnx"),
    ("tokens", "tokens.txt"),
];

fn cache_roots() -> Vec<PathBuf> {
    let appdata = std::env::var("APPDATA")
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| r"C:\Users\c\AppData\Roaming".to_string());
    vec![
        Path::new(&appdata)
            .join("com.cheerstar")
            .join("dailing_hub")
            .join("asr_models"),
        PathBuf::from(r"D:\DAILING HUB").join("data").join("asr_models"),
    ]
}

/// 等价于 `sorted(glob.glob(root/**/rel, recursive=True))`：只收文件名精确相等者，
/// 不跟随目录符号链接/联接点（与 glob 的 `**` 一致），结果按完整路径字符串排序。
fn collect_matches(dir: &Path, name: &str, depth: usize, out: &mut Vec<String>) {
    if depth > 16 {
        return;
    }
    let rd = match fs::read_dir(dir) {
        Ok(rd) => rd,
        Err(_) => return,
    };
    for entry in rd.filter_map(|e| e.ok()) {
        let fname = entry.file_name().to_string_lossy().to_string();
        let ft = match entry.file_type() {
            Ok(t) => t,
            Err(_) => continue,
        };
        if !ft.is_dir() && fname == name {
            out.push(entry.path().to_string_lossy().to_string());
        }
        if ft.is_dir() && !fname.starts_with('.') {
            collect_matches(&entry.path(), name, depth + 1, out);
        }
    }
}

fn find_models(roots: &[PathBuf]) -> (Map<String, Value>, Value) {
    let mut found: Map<String, Value> = Map::new();
    for root in roots {
        if !root.is_dir() {
            continue;
        }
        for (name, rel) in MODEL_FILES {
            if found.contains_key(name) {
                continue;
            }
            let mut hits: Vec<String> = Vec::new();
            collect_matches(root, rel, 0, &mut hits);
            hits.sort();
            for hit in hits {
                let hp = Path::new(&hit);
                if !hp.is_file() {
                    continue;
                }
                let size = fs::metadata(hp).map(|m| m.len()).unwrap_or(0);
                let readable = File::open(hp).is_ok();
                found.insert(
                    name.to_string(),
                    json!({"path": hit, "size": size, "readable": readable}),
                );
                break;
            }
        }
    }

    let mut archive = Value::Null;
    for root in roots {
        let zp = root.join("asr_model.zip");
        if zp.is_file() {
            let size = fs::metadata(&zp).map(|m| m.len()).unwrap_or(0);
            archive = json!({"path": zp.to_string_lossy(), "size": size});
            break;
        }
    }
    (found, archive)
}

pub fn asr_status() -> Value {
    let roots = cache_roots();
    let (models, archive) = find_models(&roots);

    let opt_in = std::env::var(OPT_IN_ENV).map(|v| v == "1").unwrap_or(false);
    let lib_path = std::env::var(LIB_ENV).unwrap_or_default();
    let supplied = !lib_path.is_empty() && Path::new(&lib_path).is_file();
    // Cargo.toml 未启用 Win32_System_LibraryLoader：不调用 LoadLibrary，恒不加载。
    let loader_note = "本构建未启用 Win32_System_LibraryLoader，Rust 版不调用 LoadLibrary（未加载）";

    let missing: Vec<String> = MODEL_FILES
        .iter()
        .filter(|(n, _)| !models.contains_key(*n))
        .map(|(_, rel)| rel.to_string())
        .collect();
    let complete = missing.is_empty();

    let mut reasons: Vec<String> = Vec::new();
    if !complete {
        reasons.push(format!("缓存模型文件缺失: {}", missing.join(", ")));
    }
    if !opt_in {
        reasons.push(format!("未开启显式 opt-in（设置 {}=1）", OPT_IN_ENV));
    }
    if !supplied {
        reasons.push(format!("尚未由用户提供公开 Sherpa-onnx 共享库（{}）", LIB_ENV));
    }
    if opt_in && supplied {
        reasons.push(format!("Sherpa ABI 无法读取: {}", loader_note));
    }
    reasons.push("推理配置与公开模型许可仍需独立确认；未实现识别调用".to_string());

    let mut models_out = Map::new();
    for (name, _) in MODEL_FILES {
        models_out.insert(
            name.to_string(),
            models.get(name).cloned().unwrap_or(Value::Null),
        );
    }

    json!({
        "ok": true,
        "mode": "offline-skeleton",
        "ready": false,
        "label": "离线 ASR 适配骨架（需显式 opt-in）",
        "no_cloud_upload": true,
        "no_vendor_dll_copy": true,
        "no_remote_fallback": true,
        "cache_roots": roots.iter().map(|p| p.to_string_lossy().to_string()).collect::<Vec<_>>(),
        "models": Value::Object(models_out),
        "model_files_present": complete,
        "missing_model_files": missing,
        "archive": archive,
        "abi": {
            "library": "sherpa-onnx-c-api (public C ABI)",
            "expected_version": ABI_EXPECTED_VERSION,
            "observed_version": Value::Null,
            "symbols": [ABI_VERSION_SYMBOL, ABI_CREATOR_SYMBOL],
            "opt_in": opt_in,
            "library_supplied": supplied,
            "library_path": if lib_path.is_empty() { Value::Null } else { Value::String(lib_path.clone()) },
            "loaded": false,
            "note": loader_note,
        },
        "tts": {"ready": false, "note": "未发现本地 TTS 模型；TTS 保持 hub_only"},
        "reasons": reasons,
    })
}
