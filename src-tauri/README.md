# DH Audio Center · Tauri 2 应用本体

0.4.0 起这里就是**全部业务逻辑**：单 exe、无 Python 运行时、无本地端口、无子进程（厂商 CLI 除外）。

## 模块划分

```text
src-tauri/
├─ Cargo.toml            依赖：tauri 2 / tauri-plugin-shell / serde_json / ureq / windows 0.62
├─ build.rs              tauri-build
├─ tauri.conf.json       窗口 1280×860、浅色主题、前端 ../app/web、资源 data/vendor + i18n.json + features.json
├─ capabilities/default.json
├─ icons/
└─ src/
   ├─ main.rs            入口（只调 dh_audio_center_lib::run）
   ├─ lib.rs             Tauri builder / 自更新命令 / dispatch 单点路由
   ├─ runtime.rs         spectral_apo_runtime.exe CLI、settings 32 位位域 encode/decode、预设
   ├─ audio.rs           Core Audio（端点/音量/静音/平衡/电平/启用禁用/IPolicyConfig）、厂商存储、本地 JSON 存储、2 s 端点轮询
   ├─ hid.rs             SetupAPI + HID 只读枚举、HID↔端点关联、COL02 电量查询帧
   ├─ catalog.rs         驱动版本 / 参数库 / 模块规格 / LED / HUB / 固件 / 设备 USB 信息 / 自动切换
   ├─ eqapply.rs         EQ 预设与原厂曲线应用、APO↔厂商双向同步
   ├─ eqwizard.rs        本地 EQ 向导（5 步 × 4 选项，确定性算法）
   ├─ modwrite.rs        19 模块 × 67 键白名单写入
   ├─ userprofiles.rs    配置档导出 / 应用 / 导入
   ├─ inspect.rs         固件包只读校验（SHA-256 + 四要素）与离线 ASR 状态
   ├─ i18n.rs            内置兜底字符串
   ├─ update.rs          GitHub Release 自更新（下载 → 静默覆盖安装 → 重启）
   └─ bin/api-smoke.rs   无 GUI 冒烟测试（`smoke` feature，不打进安装包）
```

## 路由分发

`app/web/index.html` 顶部把 `fetch("/api/a/b")` 重写成 `invoke("api_get_a_b" / "api_post_a_b", { body, query })`，
`lib.rs::dispatch(command, body, query)` 用一张 `(method, path)` 表分发到上面各模块；未知路径返回 `{ok:false,error}`。
`/api/endpoint/meter`、`/api/endpoint/events`、`/api/userprofile/export` 三个带 query 的路径从 `query`/`body` 里取参。

## 构建

```powershell
cd src-tauri
cargo check                                          # ~2 s（增量）
cargo build --profile release-fast                    # 开发/自测，秒级增量
cargo tauri build --bundles msi,nsis                  # 出安装包（CI 同款）
```

先决条件：VS Build Tools（C++ 工作负载）、Rust stable-msvc、Tauri 2 CLI、WiX v3（仅 MSI）。
`tauri.conf.json` 的 `resources` 只列厂商 JSON、`i18n.json`、`features.json` 与 `app/web`，**不再包含任何 .py**。

## 接口冒烟测试

```powershell
cargo build --profile release-fast --features smoke --bin api-smoke
$env:DH_API_TEST="C:\path\api_rust.json"
$env:DH_API_CMDS="get:status;get:modules;post:gain|{`"percent`":120}"
.\target\release-fast\api-smoke.exe
```

`api-smoke` 挂了 `required-features = ["smoke"]`，所以 `cargo tauri build` / `cargo build` 默认不会产出它，安装包里也没有这个 exe。
一次跑完写成一个 JSON 对象，键是 `get:status` 这样的 `方法:路径`。
`work/cmp_diff.py` 会把这份输出与 Python 版基线（`work/api_py.json`）逐字段比对，忽略 `stats`/`peak`/时间戳/哈希。

## 已知限制

- 写入 APO（`eq`/`gain`/`drc`）需要管理员：用开始菜单里的 `DH Audio Center (Admin)`，
  或开发时 `cargo run --profile release-fast` 后用管理员终端启动 exe。
- 厂商 `EffectStatus`/`Profiles.json` 是活合约面：写入前按 tag 备份到 `%APPDATA%\top.dailing.dh-audio-center\vendor_backup\<tag>-<时间戳>`。
- 图标由 `work/make_icons.py` 生成（BOSE 风格），改配色后重跑即可覆盖。
