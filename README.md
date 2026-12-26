# DH Audio Center

戴灵（DaiLing）G3 耳机驱动的**轻量控制面**：单个 Rust（Tauri 2）进程 + 单页 UI，不打包厂商驱动、不注入游戏进程，只通过 Windows 音频链路（SpectralAudio APO / 端点枚举）改参数。

面向三角洲这类 FPS 的脚步声、方位感与响度平衡，直接改写 10 段 EQ 与响度。
不含红队模式——那是 DSH 的概念，本应用不提供。

## 下载

发布页：<https://github.com/nircikt/dh-audio-center/releases/tag/v0.4.3>（两个包由 GitHub Actions 从该 tag 构建）

| 包 | 大小 | SHA-256 |
|---|---|---|
| [DH.Audio.Center_0.4.3_x64_en-US.msi](https://github.com/nircikt/dh-audio-center/releases/download/v0.4.3/DH.Audio.Center_0.4.3_x64_en-US.msi) | 5582848 B（5.32 MiB） | `73d080f070a52f3f35151cfc4e73546aad71c5de38007f4f5ea1a7b96fd2b503` |
| [DH.Audio.Center_0.4.3_x64-setup.exe](https://github.com/nircikt/dh-audio-center/releases/download/v0.4.3/DH.Audio.Center_0.4.3_x64-setup.exe) | 4284222 B（4.09 MiB） | `e1c5eca6b4d74b3c1509bf98df72c779a099faa844833cbbafca173eb5e72d33` |

MSI 适合静默分发（`msiexec /i "DH.Audio.Center_0.4.3_x64_en-US.msi" /qn`，需要管理员令牌：perMachine 安装普通权限会返回 1603 / Error 1925）；单机自用直接跑 NSIS 安装包（`/S` 静默，按当前用户装）。
两者内容一致，装完开始菜单出现 `DH Audio Center`（只读）与 `DH Audio Center (Admin)`（可写 EQ / 增益 / DRC）。
0.4.3 修掉「所有按钮 / 滑块点一下慢半拍」：tauri 的同步命令跑在主线程（窗口消息泵）上，而前端每 250ms 的长轮询
会在 Rust 侧 `sleep(1000)` —— 主线程每 1.25 秒就有 1 秒完全不响应鼠标。现在三个命令全部改成
`async` + `spawn_blocking`，主线程消息泵 p95 从 `994 ms` 降到 `0.22 ms`（详见 CHANGELOG）。
0.4.2 修掉安装版启动多出的全黑窗口（`windows_subsystem` 缺失导致多一个 `ConsoleWindowClass`）。
表中 SHA-256 取自 GitHub Release 资产的 `digest` 字段。上一版 v0.4.2 仍在 <https://github.com/nircikt/dh-audio-center/releases/tag/v0.4.2>。

## 现状

| 项 | 值 |
|---|---|
| 内核 | 纯 Rust（Tauri 2，0.4.0 起全量 Rust）：无 Python 运行时、无本地端口、无子进程，前端经 `invoke` 直调 |
| 接口对齐 | 22/22 只读 GET 与 Python 版逐字段一致（0.4.1，忽略 `stats`/`peak`/时间戳等环境字段） |
| 前端 | 单文件 `app/web/index.html`（BOSE 风格设计令牌：`#f4f4f5` 底、白色 20px 圆角卡、零边框零阴影、`#15171a` 单色、大数字 300 字重、Inter / Segoe UI / PingFang SC） |
| 写参数 | 需要管理员（APO 参数在 HKLM 下），非提权时返回结构化 `error 5` |
| 覆盖 | 19 个效果模块 / 67 个参数已接（原厂 30 模块矩阵：16 重写 / 6 复用公开接口 / 8 只能调 C-Media SDK） |
| 端点 | Windows Core Audio 直控：设默认、音量、静音、启用/禁用（禁用需管理员） |
| 配置档 | 自定义快照保存 / 应用 / 导入导出；按前台进程自动切换预设 |
| 固件 | 只读检测 + 官方安装包下载 + `.bin/.fot` 四要素与 SHA-256 校验（刷写仍走官方 HUB） |
| 数据 | 厂商 `EQPreset.json`（12 组）、`DefaultProfiles.json`（FPS/MOBA/MMORPG）、LED/头追配置 |

## 运行

装完直接跑 `DH Audio Center`（只读）或 `DH Audio Center (Admin)`（可写 EQ / 增益 / DRC）。
开发态：`cd src-tauri && cargo run --profile release-fast`。
`app/server.py` 与 9 个 Python 模块仅作为 0.4.0 重写前的**行为规格**留档，安装包不再包含它们。

## API

0.4.0 起这些路径不再走 HTTP：`app/web/index.html` 顶部把 `fetch("/api/...")` 重写成
`invoke("api_get_*" / "api_post_*")`，由 `src-tauri/src/lib.rs::dispatch` 单点分发。下表描述同一套语义。

`GET /api/hid/status` 为纯只读 HID 状态快照（`GENERIC_READ` + COL03 `rid=237` `HidD_GetFeature`，200 ms 缓存），
电量 / 插孔 / 物理按键字段在未完成交互差分前均为 `unconfirmed`，`POST` 返回 `405`。
交互捕获工具见 `work/agents/hid_capture.py`（30 s 并发只读，不写设备）。

| 方法 | 路径 | 说明 |
|---|---|---|
| GET | `/api/status` | 增益、DRC、EQ、回调统计 |
| GET | `/api/devices` | WASAPI 输出端点（采样率 / 声道 / 是否默认） |
| GET | `/api/presets` | 内置预设 |
| GET | `/api/driver` | 本机驱动版本 vs 官网最新（按 `releaseDate`） |
| GET | `/api/catalog` | 30 模块矩阵 + 厂商 3 档位 + 12 组 EQ |
| POST | `/api/gain` | `{"percent":75}` |
| POST | `/api/drc` | `{"enabled":true,"mode":1}` |
| POST | `/api/eq` | `{"enabled":true,"bands":[0,0,1,2,3,2,1,0,-1,-1]}` |
| GET | `/api/eqpreset` | EQ 预设列表（本机 `app/data/eq_presets.json`） |
| POST | `/api/eqpreset/save` | `{"name":"脚步增强","bands":[...10],"enabled":true}`，同名覆盖 |
| POST | `/api/eqpreset/apply` | `{"name":"脚步增强"}`，写 APO + 同步厂商存储 |
| POST | `/api/eqpreset/delete` | `{"name":"脚步增强"}` |
| POST | `/api/preset` | `{"name":"脚步"}` / `{"name":"FPS"}` |
| POST | `/api/bypass` | `{"enabled":true}` |
| GET | `/api/vendor` | 厂商效果存储（`Profiles.json` / `EffectStatus` / 当前档位 / 哈希） |
| POST | `/api/vendor/prop` | `{"props":{"EqBnad1":3},"profile":"FPS"}` 写厂商参数（自动备份） |
| POST | `/api/vendor/eq_sync` | `{"to":"vendor"}` 当前 EQ → 厂商存储 / `{"to":"apo"}` 厂商档位 → 当前 EQ |
| POST | `/api/vendor/profile` | `{"name":"FPS"}` 切换当前档位 |
| GET | `/api/modules` | 19 个效果模块规格 + 当前生效值 |
| POST | `/api/module` | `{"id":"smart_volume","values":{"XearSmartVolume":1,"XearSmartVolume_Level":55},"profile":"FPS"}` |
| GET | `/api/led` | LED 色表只读预览（128 项 + VID + 4 模式） |
| GET | `/api/endpoint` | 全部渲染端点：状态 / 默认 / 音量 / 静音（含已禁用、未插入） |
| POST | `/api/endpoint/default` | `{"id":"{0.0.0...}"}` 设为 Console/Multimedia/Communications 默认 |
| POST | `/api/endpoint/volume` | `{"id":"...","percent":56}` / `{"id":"...","mute":true}` |
| POST | `/api/endpoint/state` | `{"id":"...","enabled":false,"restart":true}` 写 DeviceState（需管理员） |
| GET | `/api/userprofile` | 自定义配置档列表 |
| POST | `/api/userprofile/save` | `{"name":"夜间 FPS"}` 快照当前播放 54 键 + 录音 24 键 + 增益/DRC/EQ |
| POST | `/api/userprofile/apply` | `{"name":"夜间 FPS","profile":"FPS"}` 应用并写入指定厂商档位 |
| POST | `/api/userprofile/delete` | `{"name":"夜间 FPS"}` |
| POST | `/api/userprofile/import` | `{"name":"...","data":{...},"apply":false}` |
| GET | `/api/userprofile/export?name=...` | 导出完整 JSON |
| GET | `/api/autoswitch` | 自动切换配置 + 当前前台进程 + 可用预设 |
| POST | `/api/autoswitch` | `{"enabled":true,"rules":[{"exe":"deltaforce.exe","preset":"FPS"}]}` |
| GET | `/api/firmware` | 官方 HUB 路径 / 官网最新版本 / 电量门槛 / 是否支持刷写 |
| POST | `/api/firmware/inspect` | `{"path":"D:\\fw.bin"}` 返回大小、SHA-256、四要素提取结果 |
| GET | `/api/eqvendor` | 原厂 `EQ2Preset.json` 的 12 组 EQ 曲线（0–11） |
| POST | `/api/eqvendor/apply` | `{"index":1}` 写入原厂 10 段 EQ（APO + 厂商存储分步返回） |
| GET | `/api/hub` | HUB 1.0.20 新增 5 项功能清单与证据（3 项 hub_only / 1 项 partial） |
| GET | `/api/endpointlist` | 厂商 `EndpointListOrder/Show.json` 显隐与排序 |
| POST | `/api/endpointlist` | `{"order":{...},"show":{...}}` 写前自动备份 |
| GET | `/api/deviceinfo` | USB VID/PID/REV(bcdDevice → 固件 1.00) + HUB 路径 |
| GET | `/api/endpoint/meter?id=...` | 实时峰值表 + 左右声道音量 + 计算平衡（省略 id 用默认端点） |
| GET | `/api/endpoint/events?since=0&wait=20` | 端点状态 / 默认设备变更长轮询；2 秒轻量签名探测，前端 200 ms 防抖刷新并保留 20 秒兜底轮询 |
| POST | `/api/endpoint/balance` | `{"id":"...","balance":-20}` 左右平衡 [-100,100]（按主音量缩放左右） |
| GET | `/api/session` | 音频会话列表（当前本机 0 条；枚举 vtable 与 Windows 11 构建不一致时如实返回空） |
| POST | `/api/session` | 按 PID 控制应用会话音量/静音（当前未启用，返回 400 与原因） |
| GET | `/api/i18n` | 当前语言、18 语言列表、zh-CN 兜底合并后的字符串表 |
| POST | `/api/i18n/set` | `{"lang":"en-US"}` 热切换并持久化到 `app/data/i18n_state.json` |
| GET | `/api/hid/status` | 只读 HID 三集合 caps + COL03 `rid=237` 32 B 快照 + 基线差分；派生字段 `unconfirmed` |

i18n 资源由 `python scripts/gen_i18n.py` 从旧版 `D:\DAILING\UI\Resources\Language` 的 18 语言 XAML 生成 `app/data/i18n.json`（运行时文件，不入库）：18 语言 × 357 个厂商键 + 373 个 `ui.*` 页面文案键（含 `en-US` 与 `ja-JP` 译文，其余语言回退英文，缺失项以 `zh-CN` 兜底；`EN_VENDOR_FIX` 另修正 12 条 `en-US` 厂商中文残留）。`app/web/index.html` 的静态说明、表头、占位符、aria/title 属性与四段脚本中的动态状态、提示和确认文案均通过 `data-i18n*` / `t()` 绑定，切换语言时通过 `i18n:change` 事件即时重绘；后端返回的错误原文不受此绑定影响。

## 桌面外壳（Tauri 2，纯 Rust）

`src-tauri/` 就是应用本体，0.4.0 已把全部业务搬进 Rust：APO 位域编解码与 CLI 调用（`runtime.rs`）、
Core Audio 端点 / 会话 / 策略配置（`audio.rs`）、SetupAPI + HID 只读枚举与电池查询（`hid.rs`）、
厂商 `ProgramData` 存储与预设（`audio.rs` / `eqapply.rs`）、模块白名单写入（`modwrite.rs`）、
配置档（`userprofiles.rs`）、EQ 向导（`eqwizard.rs`）、固件校验与离线 ASR 探测（`inspect.rs`）、
官网驱动/HUB/LED/参数库静态资源（`catalog.rs`）、自更新（`update.rs`）。

数据目录保持 `%APPDATA%\top.dailing.dh-audio-center`（可用 `DH_DATA_DIR` 覆盖），厂商存储仍读写
`C:\ProgramData\SOMIC\DAILING`（可用 `SOMIC_DAILING_ROOT` 覆盖）。

```powershell
cd src-tauri
cargo build --profile release-fast          # 秒级增量
cargo tauri build --bundles nsis,msi        # 出安装包（CI 同款命令）
```

无 GUI 的接口冒烟测试：`cargo build --profile release-fast --features smoke --bin api-smoke`，
再用 `DH_API_TEST=<输出.json>` + `DH_API_CMDS="get:status;post:gain|{\"percent\":120}"` 跑一遍 `dispatch`。
写 APO 参数仍需管理员权限。

## 逆向结论（静态分析，未执行厂商安装包）

- 官网驱动接口 `https://api.dailing.top/front/driverSoftware/list` 返回 2 条：`DAILINGCENTER.exe`（1.0.0.5 / 15.3 MB）与 `dailing_hub_setup_latest.exe`（`DaiLing HUB驱动` / 31.9 MB，2026-10-12）。
- `driverVersion` 是占位符（`public-ip-*`），不能比大小，只能按 `releaseDate` 排序。
- 旧版安装在 `D:\DAILING`：.NET WinForms + `CmXearSDK.dll`（15 个导出）+ `CmApoIce.dll`（5 个 APO）+ `DAILING.sys`。
- 控制总线是**字符串属性**：`CmXearInit` / `CmGetProperty` / `CmSetProperty`（x64，属性名宽字符串）。
  已提取 273 个属性键，例如 `Enable_MAGICVOICE`、`VIRTUALBASS_Mode`、`RFX_ENVIRONMENT`、
  `HeadTracking_OrientationYaw`、`MultiChannelEQ_LF`、`AI_MagicVoice_Pitch`、`MicEQ_PreGain`。
- 效果参数以 `Configs\*.json` 落盘：`EQPreset.json`、`EQ2Preset.json`（含 Freq/Q/FilterType）、
  `DefaultProfiles.json`（FPS/MOBA/MMORPG 全套播放/录音参数）、`HeadTracking.json`、`LEDColorArrayConfig.json`。

## 边界

- 不分发厂商 DLL/驱动/APO 二进制，仓库只含配置文件与自写代码。
- 不注入游戏进程、不读游戏内存、不模拟输入。
- 仍无协议/许可证的项：LED HID 下发、固件刷写、电量/插孔/按键、录音压缩器 6 参数、魔幻音效 II（RVC）、警戒模式。对应 UI 明确标注只读或厂商独占。

## 目录

```text
src-tauri/      Rust 应用本体（0.4.0 起全部业务逻辑）
app/            单页 UI + 厂商配置数据 + Python 版行为规格（仅留档，不打包）
docs/           RECON.md（旧版驱动逆向）、HUB-REVERSE.md（新版 HUB 彻底逆向 + 设计令牌）、
                FEATURES.md / features.json（30 模块矩阵）、ARCHITECTURE.md、
                rust-port-map.md（Python → Rust 的 56 条路由迁移对照）
scripts/        辅助脚本
```

MIT License.
