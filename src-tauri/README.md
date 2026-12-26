# DH Audio Center · Tauri 2 外壳

把现有 Python 服务 + 静态前端包成 Windows 桌面应用。**本仓库只提供源码**；
本机没有 Rust 工具链，构建在装有 Rust 的机器上完成。

## 结构

```text
src-tauri/
├─ Cargo.toml            依赖：tauri 2 / tauri-plugin-shell / serde
├─ build.rs              tauri-build
├─ tauri.conf.json       窗口 1280×860、浅色主题、把 ../app/web 作为前端
├─ capabilities/default.json  默认能力集（core + shell）
├─ icons/                32/128/256/512 PNG + 多尺寸 icon.ico（脚本生成，见下）
└─ src/
   ├─ main.rs            入口
   └─ lib.rs             启动/退出时托管 Python 后端子进程 + backend_status 命令
```

## 运行模型

1. 应用启动 → `lib.rs` 优先使用打包的 `resources/bundle/python/python.exe`（embedded Python 3.13），
   以 `-c` + `runpy` 拉起 `server.py`（解决 `python313._pth` 不把脚本目录加入 `sys.path` 的问题）；
   端口 `127.0.0.1:8737`，启动后 GET `/api/status` 做 8 s 健康检查，
   若端口已有健康后端则复用，不启动第二份。
2. `DH_DATA_DIR` 指向 `%APPDATA%\top.dailing.dh-audio-center`，配置档 / EQ 预设 /
   自动切换 / i18n 语言状态 / 厂商备份均写用户数据目录，不写 Program Files。
3. WebView2 加载 `app/web/index.html`，页面用相对路径请求 `/api/*`。
4. 应用退出 → `RunEvent::Exit` 里 `child.kill()` + `child.wait()`，不留孤儿进程。
5. 开发模式（`tauri dev`）从仓库 `../app/server.py` 启动，便于热改。

后端仍是 Python 的原因：APO 参数写入靠 `spectral_apo_runtime.exe`，
厂商存储读写是纯文件操作，Python 侧已验证；Rust 只做进程托管与窗口，
避免为同样的逻辑维护第二套实现。

## 构建步骤（Windows）

先决条件：Visual Studio Build Tools（C++ 工作负载）、Rust `stable-msvc`、
Tauri 2 CLI；构建 MSI 还需 WiX Toolset v3。WebView2 运行时可用
`embedBootstrapper` 在首次安装时联网拉取。

```powershell
# 1. 安装构建工具（已安装可跳过）
winget install Microsoft.VisualStudio.2022.BuildTools --override "--wait --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"
winget install Rustlang.Rustup
rustup default stable-msvc
cargo install tauri-cli --version "^2" --locked
winget install WiXToolset.WiXToolset --version 3.14.0

# 2. 安装 WebView2（Win11 自带；Win10 需装）
winget install Microsoft.EdgeWebView2Runtime

# 3. 准备免安装 embedded Python（仅标准库 + ctypes，不入库二进制）
python ../scripts/fetch_embedded_python.py

# 4. 构建
cd src-tauri
cargo tauri build --bundles msi,nsis
```

打包资源包含 `server.py`、`vendorstore.py`、`winendpoint.py`、`endpoint_notify.py`、
`hid_status.py`、`bundle/python/*`、厂商只读配置 `data/vendor/*`、`data/i18n.json`、
`scripts/gen_i18n.py`、`docs/features.json` 与 `app/web`。
可写数据不打进包，运行时在 `%APPDATA%\top.dailing.dh-audio-center` 生成。

构建后验证：`bundle/msi/*.msi` 与 `bundle/nsis/*-setup.exe` 存在；
安装后进程树含 embedded `python.exe`，`/api/status`、`/api/i18n`、`/api/endpoint`、
`/api/vendor`、`/api/hid/status` 均 HTTP 200；管理员模式下 `/api/eq` 写入成功；
退出应用后 8737 端口无孤儿进程。

## 已知限制

- 写入 APO（`/api/eq`、`/api/gain`）需要管理员：打包后的应用需以管理员启动，
  或保留 `run-as-admin.bat` 由用户提权。
- `tauri.conf.json` 的 `resources` 显式列出所需文件，构建前确认
  `app/data/vendor/` 里的厂商 JSON 已就位（仓库内已含）。
- 图标由 `work/make_icons.py` 生成（BOSE 风格：#15171a 圆角底 + 白色耳机声波），
  可用 `python work/make_icons.py` 重新生成。全套为 `32x32.png` / `128x128.png` /
  `128x128@2x.png`（256）/ `icon.png`（512）/ `icon.ico`（16·32·48·64·128·256 六个条目），
  全部 RGBA、圆角外 alpha=0。修改配色或图形后重跑脚本即可覆盖，无需 Rust 工具链。
