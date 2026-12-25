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

1. 应用启动 → `lib.rs` 用 `python server.py` 拉起本地后端（`127.0.0.1:8737`）。
2. WebView2 加载打包进 `resources` 的 `app/web/index.html`，页面用相对路径请求 `/api/*`。
3. 应用退出 → `RunEvent::Exit` 里 `child.kill()`，不留孤儿进程。
4. 开发模式（`tauri dev`）从仓库 `../app/server.py` 启动，便于热改。

后端仍是 Python 的原因：APO 参数写入靠 `spectral_apo_runtime.exe`，
厂商存储读写是纯文件操作，Python 侧已验证；Rust 只做进程托管与窗口，
避免为同样的逻辑维护第二套实现。

## 构建步骤（Windows）

```powershell
# 1. 安装 Rust（含 MSVC 工具链）
winget install Rustlang.Rustup
rustup default stable-msvc

# 2. 安装 WebView2（Win11 自带；Win10 需装）
winget install Microsoft.EdgeWebView2Runtime

# 3. 进入前端资源目录，确认服务脚本齐全
cd app
python -c "import server, vendorstore; print('ok')"

# 4. 构建
cd ..\src-tauri
cargo tauri build
```

产物：`src-tauri/target/release/bundle/msi/*.msi` 与 `.../nsis/*-setup.exe`。

## 打包 Python 后端（可选，免装 Python）

默认要求目标机装有 Python 3.11+。若要免安装：

```powershell
pip install pyinstaller
cd app
pyinstaller --onefile --name dh-server server.py
# 把 dist\dh-server.exe 作为 sidecar 放入 resources，
# 并把 lib.rs 里的 Command::new("python") 改为 sidecar 路径。
```

## 已知限制

- 写入 APO（`/api/eq`、`/api/gain`）需要管理员：打包后的应用需以管理员启动，
  或保留 `run-as-admin.bat` 由用户提权。
- `tauri.conf.json` 的 `resources` 用通配符收集 `app/data/**`，构建前确认
  `app/data/vendor/` 里的厂商 JSON 已就位（仓库内已含）。
- 图标由 `work/make_icons.py` 生成（BOSE 风格：#15171a 圆角底 + 白色耳机声波），
  可用 `python work/make_icons.py` 重新生成。全套为 `32x32.png` / `128x128.png` /
  `128x128@2x.png`（256）/ `icon.png`（512）/ `icon.ico`（16·32·48·64·128·256 六个条目），
  全部 RGBA、圆角外 alpha=0。修改配色或图形后重跑脚本即可覆盖，无需 Rust 工具链。
