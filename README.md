# DH Audio Center

戴灵（DaiLing）G3 耳机驱动的**轻量控制面**：单进程本地服务 + 单页 UI，不打包厂商驱动、不注入游戏进程，只通过 Windows 音频链路（SpectralAudio APO / 端点枚举）改参数。

面向三角洲这类 FPS 的脚步声、方位感与响度平衡，直接改写 10 段 EQ 与响度。
不含红队模式——那是 DSH 的概念，本应用不提供。

## 现状

| 项 | 值 |
|---|---|
| 后端 | Python 3.13 标准库 `http.server`，`127.0.0.1:8737` |
| 前端 | 单文件 `app/web/index.html`（BOSE 风格设计令牌：`#f4f4f5` 底、白色 20px 圆角卡、零边框零阴影、`#15171a` 单色、大数字 300 字重、Inter / Segoe UI / PingFang SC） |
| 写参数 | 需要管理员（APO 参数在 HKLM 下），非提权时返回结构化 `error 5` |
| 覆盖 | 19 个效果模块 / 67 个参数已接（原厂 30 模块矩阵：16 重写 / 6 复用公开接口 / 8 只能调 C-Media SDK） |
| 端点 | Windows Core Audio 直控：设默认、音量、静音、启用/禁用（禁用需管理员） |
| 配置档 | 自定义快照保存 / 应用 / 导入导出；按前台进程自动切换预设 |
| 固件 | 只读检测 + 官方安装包下载 + `.bin/.fot` 四要素与 SHA-256 校验（刷写仍走官方 HUB） |
| 数据 | 厂商 `EQPreset.json`（12 组）、`DefaultProfiles.json`（FPS/MOBA/MMORPG）、LED/头追配置 |

## 运行

```bat
rem 普通权限：只读（状态、设备、参数库）
app\run.bat
rem 管理员：可写入 EQ / 增益 / DRC
app\run-as-admin.bat
```

浏览器打开 <http://127.0.0.1:8737/>。

## API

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

i18n 资源由 `python scripts/gen_i18n.py` 从旧版 `D:\DAILING\UI\Resources\Language` 的 18 语言 XAML 生成 `app/data/i18n.json`（运行时文件，不入库）；导航、页面标题与 `ui.*` 文案随所选语言切换，未覆盖文案以 `zh-CN` 兜底。

## 桌面外壳（Tauri 2，可选）

`src-tauri/` 提供 Tauri 2 骨架：WebView2 承载现有前端，启动时托管 Python 后端，退出时回收进程。
本机无 Rust 工具链，源码可直接在装有 Rust 的机器上 `cargo tauri build`。
详见 [src-tauri/README.md](src-tauri/README.md)。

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
app/            本地服务 + 单页 UI + 厂商配置数据
docs/           RECON.md（旧版驱动逆向）、HUB-REVERSE.md（新版 HUB 彻底逆向 + 设计令牌）、
                FEATURES.md / features.json（30 模块矩阵）、ARCHITECTURE.md
scripts/        辅助脚本
```

MIT License.
