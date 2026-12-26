//! GitHub Release 自更新：查最新版本、下载 NSIS 安装包、静默覆盖安装并重启。
use serde::Serialize;
use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

const REPO: &str = "nircikt/dh-audio-center";
#[cfg(windows)]
const DETACHED: u32 = 0x0000_0008 | 0x0800_0000 | 0x0000_0200;
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Serialize, Clone, Debug)]
pub struct UpdateInfo {
    pub current: String,
    pub latest: String,
    pub available: bool,
    pub asset_name: String,
    pub url: String,
    pub size: u64,
    pub published: String,
    pub notes: String,
}

fn version_now() -> String {
    if let Ok(v) = std::env::var("DH_FAKE_VERSION") {
        if !v.trim().is_empty() {
            return v.trim().to_string();
        }
    }
    env!("CARGO_PKG_VERSION").to_string()
}

fn parts(v: &str) -> (u64, u64, u64) {
    let core = v.trim().trim_start_matches('v').split('-').next().unwrap_or("0");
    let mut it = core.split('.').map(|x| x.parse::<u64>().unwrap_or(0));
    (it.next().unwrap_or(0), it.next().unwrap_or(0), it.next().unwrap_or(0))
}

pub fn newer(latest: &str, current: &str) -> bool {
    parts(latest) > parts(current)
}

pub fn check() -> Result<UpdateInfo, String> {
    let url = format!("https://api.github.com/repos/{}/releases/latest", REPO);
    let resp = ureq::get(&url)
        .set("User-Agent", "DH-Audio-Center")
        .set("Accept", "application/vnd.github+json")
        .timeout(Duration::from_secs(15))
        .call()
        .map_err(|e| format!("GitHub 查询失败: {e}"))?;
    let v: serde_json::Value = resp.into_json().map_err(|e| format!("解析失败: {e}"))?;
    let latest = v["tag_name"].as_str().unwrap_or("").trim_start_matches('v').to_string();
    if latest.is_empty() {
        return Err("Release 没有 tag_name".into());
    }
    let mut asset_name = String::new();
    let mut asset_url = String::new();
    let mut size = 0u64;
    if let Some(list) = v["assets"].as_array() {
        for a in list {
            let name = a["name"].as_str().unwrap_or("");
            if name.ends_with("-setup.exe") {
                asset_name = name.to_string();
                size = a["size"].as_u64().unwrap_or(0);
                // github.com 直连在本机会被重置，走 api.github.com 的资产端点（Accept: octet-stream）。
                asset_url = match a["id"].as_u64() {
                    Some(id) => format!("https://api.github.com/repos/{}/releases/assets/{}", REPO, id),
                    None => a["browser_download_url"].as_str().unwrap_or("").to_string(),
                };
                break;
            }
        }
    }
    let current = version_now();
    Ok(UpdateInfo {
        available: newer(&latest, &current) && !asset_url.is_empty(),
        current,
        latest,
        asset_name,
        url: asset_url,
        size,
        published: v["published_at"].as_str().unwrap_or("").to_string(),
        notes: v["body"].as_str().unwrap_or("").chars().take(600).collect(),
    })
}

pub fn download(url: &str, expected: u64) -> Result<PathBuf, String> {
    let dir = std::env::temp_dir().join("dh-audio-center-update");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = dir.join("DH-Audio-Center-setup.exe");
    let _ = std::fs::remove_file(&path);

    // 本机到 release-assets 的链路会超时，用 curl 的分段续传（-C -）多次拼接，比一次性 TLS 下载稳。
    for attempt in 1..=4 {
        let mut cmd = Command::new("curl.exe");
        cmd.args([
            "-sS", "-L", "-C", "-", "--retry", "2", "--max-time", "240",
            "-H", "Accept: application/octet-stream",
            "-H", "User-Agent: DH-Audio-Center",
            "-o",
        ]);
        cmd.arg(&path).arg(url);
        #[cfg(windows)]
        cmd.creation_flags(CREATE_NO_WINDOW);
        let status = cmd.status().map_err(|e| format!("调用 curl 失败: {e}"))?;
        let got = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        if expected > 0 && got >= expected {
            break;
        }
        if expected == 0 && status.success() && got > 1_000_000 {
            break;
        }
        if attempt == 4 {
            return Err(format!(
                "下载未完成：{got}/{expected} B（curl exit {:?}）",
                status.code()
            ));
        }
    }

    let size = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
    if size < 1_000_000 {
        return Err(format!("安装包过小: {size} B"));
    }
    let mut head = [0u8; 2];
    use std::io::Read as _;
    if let Ok(mut f) = std::fs::File::open(&path) {
        let _ = f.read_exact(&mut head);
    }
    if &head != b"MZ" {
        return Err("下载内容不是 PE 安装包".into());
    }
    Ok(path)
}

pub fn spawn_installer(setup: &PathBuf, exe: &PathBuf) -> Result<(), String> {
    let cmdline = format!(
        "ping -n 3 127.0.0.1 >nul & \"{}\" /S & start \"\" \"{}\"",
        setup.display(),
        exe.display()
    );
    let mut c = Command::new("cmd");
    c.args(["/C", &cmdline]);
    #[cfg(windows)]
    c.creation_flags(DETACHED);
    c.spawn().map_err(|e| e.to_string())?;
    Ok(())
}
