## [0.4.16] - 2026-12-28
### Changed
- 端点控制页删掉底部一直跳动的 `GET /api/endpoint · N/18 个端点` 状态行，只保留空 footer 占位。
- 「关于」页的版本号与角标修正为 `0.4.16`（此前 0.4.15 发布包里仍是硬编码的 `0.4.14`）；Cargo.toml / tauri.conf.json 同步对齐 0.4.16。

# 更新日志

DH Audio Center 是戴灵（DaiLing）G3 耳机的本地轻量控制面：**0.4.0 起是单个 Rust（Tauri 2）进程 + 单页 UI**，只经 Windows 音频链路（SpectralAudio APO / Core Audio 端点）改参数，不打包厂商驱动、不注入游戏进程。版本号遵循[语义化版本](https://semver.org/lang/zh-CN/)：主版本号对应不兼容的接口或数据格式变更，次版本号对应向下兼容的功能新增，修订号对应向下兼容的缺陷修复；条目格式遵循 [Keep a Changelog](https://keepachangelog.com/zh-CN/1.1.0/)。

## [0.4.15] - 2026-12-27

### Removed

- **侧栏「配置档」整页移除**。本机 `user_profiles` 为空，`autoswitch.json` 不存在，自定义快照和串联游戏自动切换均未使用；导航入口、自定义配置档表格、串联规则面板及对应前端轮询一并删除，旧 `#profiles` 深链自动回落到概览。后端 `/api/userprofile*`、`/api/autoswitch` 与已有数据文件保留，避免旧脚本或旧数据失效。

## [0.4.14] - 2026-12-27

### Changed

- **参数库「效果模块」19 张卡重排，对齐上方场景档位卡的版式**。此前模块卡只有「名字 + 一列
  参数 + 右下角写入」，和上面带说明、带分隔线事实行、带底部胶囊按钮的场景卡完全两种观感。
  现在每张模块卡统一为：标题 + 播放 / 录音徽标 + 右侧「N 项参数」、一句功能说明、左灰标签 /
  右控件并带下分隔线的事实行、底部「写入」胶囊按钮；开关行同时显示「开 / 关」，切换时卡片
  描边与文字同步更新。
- **补齐 19 个效果模块的中文 / 繁中 / 英文说明与「N 项参数」文案**（`ui.mod.desc.*`、
  `ui.mod.count`），没有单独文案的语言继续回落到简体中文。

### Fixed

- **3D 空间音场（空间混响）关不掉**。三个原因叠在一起：厂商的 EffectStatus 文件里根本没有
  `HeadTracking` / `HeadTracking_Reverb` 这两个键，不显式写 0 就等于回落到厂商默认（开）；拨
  开关只写了 EffectStatus、没写持久化用的 `Profiles.json`；写完又不回读，参数库的 15 秒轮询
  随后把勾选框刷回「开」。现在开关会双写 EffectStatus + 当前档位，写后立刻回读并提示是否真正
  生效（不一致时报「写入后回读不一致」，不再只报绿色成功）。
- **新增「关闭 3D 空间音场」一键清零**：头追、空间混响、Xear 环绕（含模式 / 房间）、环境音效
  （含模式 / 房间）、扬声器位移共 10 个键，四个场景档位（Default / FPS / MOBA / MMORPG）同时
  写 0，避免切档位时混响又被带回来。

## [0.4.13] - 2026-12-27

### Changed

- **均衡器页删掉「原厂 12 组 EQ」整块**。厂商那 12 组是官方 HUB 的固定清单，和本机实际写入的
  APO 曲线对不上，点下去只改 APO、不改厂商面板，误以为「应用了却没变化」。现在均衡器页只留
  「我的预设」（保存 / 删除 / 导入 / 导出）与「预设方案」（整套参数），概念不再重叠。
- **概览页底部的「预设方案 P01–P07」搬到均衡器页**。它写的是增益 + 爆音抑制 + 整条 EQ 曲线，
  属于均衡器范畴，放在概览页最底部既看不见也和均衡器脱节；现在紧跟在「我的预设」后面。
- **「增强」页整页合并进概览，侧栏不再有「增强」入口**。输出强度、爆音抑制、恢复原音三张卡
  直接排在概览的设备卡下面，少一次点击；旧的 `#enhance` 深链自动回落到概览页，不会白屏。
- **参数库重做信息架构**。原来三套场景档位是一张窄表格、19 个效果模块是 4 列小方块、厂商存储
  与只读矩阵混在同一屏，看不出哪些能点。现在按「场景档位 → 效果模块 → 高级」三段排列：场景档位
  改成卡片，每张带 10 段曲线缩略图、虚拟扬声器 / 环绕扩增 / 应用后强度三行事实和一个「应用」；
  效果模块按「播放端 / 录音端（开麦）」分组；厂商存储与同步、只读矩阵、LED 直写全部收进默认
  折叠的「高级」，展开才看得到。

## [0.4.12] - 2026-12-27

### Fixed

- **打开软件前几秒弹出一个 cmd 黑框**。根因：`devices()` 取设备列表用的是
  `std::process::Command::new(spectral_apo_measure.exe).arg("--list").output()`，而
  `spectral_apo_measure.exe` 是 **console 子系统**（PE Subsystem = 3）；父进程是 GUI 子系统、又没带
  `CREATE_NO_WINDOW`，Windows 就会给这个子进程分配一个 conhost 控制台窗口。首屏 `loadDevices()`
  会连着调用 3~4 次（`DOMContentLoaded` → `loadDevices()`、`fetch("/api/devices")`、初始化里的
  两次 `loadDevices()`），于是看起来就是「打开后前几秒有个 cmd 窗口」。现在这条路径和 `cli()`
  一样用 `creation_flags(CREATE_NO_WINDOW)` 启动，控制台窗口不再出现；`--list` 本身仍是同一份
  JSON，行为不变。

## [0.4.11] - 2026-12-27

### Fixed

- **双击快捷方式打不开：进程 176 ms 静默退出、exit code 0、事件日志里没有崩溃记录**。根因是
  单实例判重用了 `FindWindowW(None, w!("DH Audio Center"))`——按窗口标题找旧实例。Win11 的
  资源管理器会为应用窗口另外创建一个同名的 `Windows.Internal.Shell.TabProxyWindow`（tab 代理
  窗口），应用退出后它仍然留在桌面上。新进程 `FindWindow` 命中这个幽灵窗口 → 认定「已有实例」
  → 直接 `return`，连主窗口都不创建；旧代码还会对这个不可见窗口 `SetForegroundWindow`，把
  用户正在用的窗口顶掉。现在改为命名互斥体 `Local\top.dailing.dh-audio-center.instance` 判重，
  命名事件 `Local\top.dailing.dh-audio-center.show` 负责唤回窗口：内核对象随进程退出自动释放，
  不会留下同名幽灵；第二个实例只发事件，由已运行的实例调 `show_main_window()` 显示/还原窗口。
- **判重失败不再导致「点了没反应」**：互斥体建不出来时按「没有实例」放行（fail-open），宁可
  多开一个窗口，也要保证能打开。

## [0.4.10] - 2026-12-27

### Fixed

- **窄窗口出现页面级横向滚动、均衡器右侧内容被裁**：根因是两处 min-content 溢出。
  `.sidebar` 在 56px 图标模式下 `brand` / `nav` 比栏宽多出 4~11px，`overflow-y:auto`
  把这点差量放大成窗口底部的横向滚动条；`.eq-preset-list` 的 grid/flex min-content
  又把均衡器面板撑到约 619px，导致 `4k` 频段落在视口外。现在侧栏锁 `overflow-x:hidden`，
  并用 `max-width:560px` 收敛品牌块与导航尺寸；预设列表改为 `minmax(0,1fr)` +
  `flex-wrap` + `min-width:0`，不再撑宽页面。
- **均衡器十段在窄窗下需要横向滚动才能看全**：原来的 `flex` + 固定 `96px` 卡片改为响应式
  CSS Grid（宽屏 10 列、≤1180px 5 列、≤720px 3 列、≤560px 2 列），十段全部在页面内换行，
  `4k / 8k / 16k` 不再需要拖动内部滚动条。
- **设备表格在窄窗溢出**：`≤720px` 时整表转为卡片布局，隐藏 `thead`，每个 `td` 用
  `data-label` 显示字段名，设备名独占一行，内部不再横向滚动。
- **顶栏、面板标题、关于页明细行和更新条在窄窗被遮挡**：顶栏与 `.panel-head` 改为可换行，
  `dt/dd` 明细行允许换行，长设备 ID 不再溢出卡片；`#updBar` 的长 URL 允许断行。
- **EQ 曲线在小窗口被压成一条细线**：图表加最小高度（`≤720px` 为 120px），
  窄窗下仍可读出刻度与峰值。
- **窗口最小尺寸 1024×700 在 1366×768 / 125% 缩放下超出可用桌面**：下调为 640×520，
  所有断点（1180 / 960 / 720 / 560）都在该范围内验证过无横向溢出。

## [0.4.9] - 2026-12-27

### Fixed

- **「厂商效果存储 → 当前 EQ → 厂商存储」必报 `未知的 Rust API: POST vendor/eq/sync`**。
  命令名 `api_post_vendor_eq_sync` 被 `dispatch()` 的下划线规则拆成路径 `vendor/eq/sync`，
  而路由表只注册了 `vendor/eq_sync`，于是落到兜底分支。已加别名 `vendor/eq/sync`（两条都保留）；
  同类隐患 `GET /api/eq_unit` → `eq/unit` 一并加上别名。
- **「场景档位 → 应用」对 FPS / MOBA / MMORPG 报 `未知预设（写入参数需要管理员权限）`**。
  Rust 版 `apply_preset()` 只认内建 4 个预设（均衡 / 脚步 / 夜间 / 7.1定位），
  缺了 Python 规格里的厂商档位回退。现按 `server.py` 规则补齐：`shifter` 决定增益
  （120 / 100）、DRC 关、EQ 取档位 10 段并钳制到 ±15，再走 gain → drc → eq 三步写入；
  同时把该档位 EQ 写进厂商存储（`dh-preset`，playback，live-only），
  与 Python 版一样在无管理员时也能让厂商 APO 生效，响应补回 `vendor_synced`。

### Changed

- **「设备 → 端点控制」默认只列活动端点**。非活动端点默认隐藏，面板头新增
  「显示全部（n）」按钮可展开/收起；没有隐藏项时按钮自动消失，
  列表底部提示改为 `已显示 m/n` 与「没有活动端点；已隐藏 n 个」（18 语言文案同步补齐）。
- **「固件更新（只读校验）」与「装置设置及信息」两块面板从「设备」页移到「关于」页**。
  设备页只留驱动与声道、输出设备、端点控制、端点列表显示与排序；两块面板的
  `id` 与 `GET /api/firmware`、`GET /api/deviceinfo` 调用不变，启动时仍各拉一次。
- **均衡器 10 段频点改成 31 / 62 / 125 / 250 / 500 / 1k / 2k / 4k / 8k / 16k Hz**
  （删掉 6 kHz、补 31 Hz、63 Hz 改 62 Hz）。SpectralAudio 的
  `eq ENABLED BAND1..BAND10 [HZ1..HZ10]` 本来就支持逐段指定频点，现在每次写 EQ
  （手动、预设、厂商曲线应用、厂商↔APO 同步）都带上频点数组，界面标签与实际滤波器一致；
  新频点与厂商 `EqBnad1..10`（30 / 60 / 120 / 250 … 16k）顺序一一对应，双向同步不再错位。

### Added

- **三套 10 段预设**：`你现在`（-3/-3/-1/+1/+3/+3/+2/0/0/-1）、
  `反无名专用`（-4/-3/0/+3/+4/+4/+3/+1/0/-1）、
  `折中通用`（-3/-2/0/+2/+3/+3/+2/+1/0/-1）。三套都进 `GET /api/presets` 与
  `POST /api/preset`，在「均衡器 → 预设」与「参数库」里可直接点用。

## [0.4.8] - 2026-12-27

### Changed

- **「参数库 → 厂商参数直写」整块隐藏**。这块是高级调试面板（任意厂商键直写、切档位），
  日常调音用不到；改成 `hidden` 后页面只剩「场景档位 / 厂商效果存储 / 效果模块」三块，
  并且不再在进入页面时自动请求 `/api/vendor`（省一次读盘）。
- **均衡器工具栏标题换行**：`启用 EQ` 与副标题 `关闭时保留曲线参数` 拆成两行
  （`.eq-toolbar-title` 改 flex 竖排），修掉两段文字挤在一起的显示问题；顺手修掉
  「全部归零」按钮里嵌套重复的 `<svg class="icon">`。

### Fixed

- **厂商效果存储徽章显示原始 key**：界面出现 `Default · ui.vendor.eqEmpty`。根因是
  `ui.vendor.eqWritten` / `ui.vendor.eqEmpty` 两条文案在 18 个语言包里都不存在，
  `t()` 查不到就回退成 key 本身。已补齐 18 语言文案（zh-CN「已写入 / 未写入」、ja-JP
  「書き込み済み / 未書き込み」、其余 `Written / Not written`），`i18n.json` 解析校验通过。

### Verified

- `app/data/i18n.json` 用 `json.load` 重新解析：18 个语言包全部包含两条新 key，无缺失。
- 安装后 0.4.8 的「参数库」页面只剩三块面板，「厂商参数直写」不在无障碍树里出现。

## [0.4.7] - 2026-12-27

### Fixed

- **爆音抑制切模式必报 `HTTP 400: DRC 写入未生效：回读 code=4，期望=3`**。实测（`drc 1 <n>`）
  证明 CLI 把 settings bits 29..31 写成 **n+1**，回报的 `code` 也是 n+1；旧代码在
  `runtime.rs::set_drc` 和前端 `setDrcMode` 里各多加/多减了 1，模式 2 被写成 4 却按 3 校验。
  改成「CLI 参数 = UI 模式，期望回读 = 模式 + 1」，前端不再 `-1`。
  实测 mode 1..4 → code 2..5（settings 1491696898 / 2028567810 / 2565438722 / 3102309634），
  `enabled=false` → code 0；基线 0.4.6 对 mode=2 稳定返回同一条 400。

### Added

- **托盘常驻**：`TrayIconBuilder` + 菜单「显示主界面 / 退出（结束进程）」，左键唤回；
  关闭窗口改为 `prevent_close()` + `hide()`，进程留在托盘；再次双击 exe 命中
  `FindWindowW("DH Audio Center")` 时直接 `ShowWindow(SW_RESTORE)` 唤回原实例，不再起第二个进程。
  托盘图标注册项 `HKCU\Control Panel\NotifyIconSettings\11111397050522124071` 的 `IsPromoted`
  置 1，保证在任务栏常显而不是被折叠。

### Changed

- **隐藏三块对功能无用的只读清单**：「模块矩阵」「HUB 1.0.20 新功能」「LED 灯效色表」
  改 `hidden` 并从导航里去掉 `hubnew` 页，同时停掉它们启动时与 15 s 轮询里的加载请求。

### Verified

- `Shell_NotifyIconGetRect` 对 `tray_icon_app` 的 `uID=2` 返回 `hr=0`，
  rect 落在任务栏内（重登 explorer 后仍在）；发 `WM_CLOSE` 后进程存活、窗口 `visible=False`，
  再启动 exe 仍是同一 pid、窗口恢复。

## [0.4.6] - 2026-12-27

### Fixed

- **0.4.5 装完双击打不开，explorer 报「指定路径不存在」**。0.4.5 的 NSIS 默认 `currentUser` 安装，
  落在 `%LOCALAPPDATA%\DH Audio Center`。这个目录的 ACL 带 `S-1-15-3-*`（AppContainer 能力 SID）
  的继承 FullControl，UAC 提升路径校验把它当成低权限可写位置，对 `requireAdministrator` 的 exe
  直接返回 `ERROR_CANCELLED(1223)`；explorer 把 1223 显示成「指定路径不存在」。实测同一个 exe
  （sha256 `8977a6…`）放在 `Documents`、`Downloads`、`%LOCALAPPDATA%\Temp`、`C:\Program Files`
  下 `runas` 都能起来（`token.elevated=true`），只有 `%LOCALAPPDATA%` 根下的
  `DH Audio Center` 与新建目录稳定 1223，`ShellExecuteExW` 的 `last_error` 也是 1223。
- NSIS 改 `installMode: "perMachine"`，安装位置改到 `C:\Program Files\DH Audio Center`；
  开始菜单快捷方式、卸载注册项统一到 perMachine 键，升级时先跑旧版卸载器，避免两份并存。

### Changed

- 安装包与 MSI 同为 perMachine，安装需要管理员令牌（`/S` 静默同理）；README 的下载表、
  MSI/NSIS 安装说明同步更新。

### Verified

- 基线 0.4.5：`%LOCALAPPDATA%\DH Audio Center\dh-audio-center.exe`
  （6,509,568 B / sha256 `8977a609…`）带 `requireAdministrator`；`ShellExecuteExW(..., runas)`
  对该路径稳定返回 `last_error=1223`，`Microsoft-Windows-UAC/Operational` 事件 Id=1 同时记录
  「在创建子进程期间，此进程无法处理 ERROR_ELEVATION_REQUIRED」。同一 exe 放到 `Documents`、
  `Downloads`、`%LOCALAPPDATA%\Temp`、`C:\Program Files` 下均能提权启动（`token.elevated=true`）。
- 修改版：NSIS 4,294,498 B / sha256
  `45dd44d26a703850ac1f6b962059e5beaff9fff4b38140460d993410b6c71d64`；静默安装 exit 0，
  落盘 `C:\Program Files\DH Audio Center\dh-audio-center.exe` 6,509,568 B / sha256
  `6df58fec9b62fc4e958a2b05ccb652f80e7b97a4f23773cda13f2219fb44b2a1`，版本 0.4.6。
  开始菜单、公共桌面快捷方式与 HKLM 卸载项均指向 Program Files；启动 pid 13228 的
  `token.elevated=true`，窗口标题为 `DH Audio Center`。
- 回滚：在独立副本执行 `ROLLBACK_round33.ps1` 与 `ROLLBACK.sh` 均得到 `ROLLBACK_OK`（连续两次
  exit 0，缺基线 exit 1）；回滚产物 `cargo build --profile release-fast` exit 0，
  manifest 探针 `requested_level=""`、`dpi_aware=false`，确认为 0.4.4 行为。

## [0.4.5] - 2026-12-27

### Changed

- **默认以管理员身份启动**。0.4.4 及以前的提权模型是「先失败、再补救」：`/api/eq`、`/api/gain`、
  `/api/eqpreset/save` 写 HKLM 下的 APO 参数，非提权进程会拿到 `ERROR_ACCESS_DENIED(5)`，
  界面弹一条带「以管理员身份重启」按钮的 toast，由用户点一下再走 `ShellExecuteW(runas)`。
  0.4.5 把这一步前置到进程创建：`src-tauri/windows/app.manifest` 里
  `requestedExecutionLevel level="requireAdministrator"`，由 `build.rs` 经
  `tauri_build::WindowsAttributes::app_manifest()` 嵌进 exe。双击、开始菜单、快捷方式、开机启动
  一律由 Windows 加载器弹 UAC；非提权会话里 `CreateProcess` 直接返回 `ERROR_ELEVATION_REQUIRED(740)`，
  进程一旦起来就自带管理员令牌，写 APO 不再被拒。
- 同一份 manifest 补上 `PerMonitorV2` DPI 感知与 `longPathAware`。此前 exe 的默认 manifest
  只有 Common-Controls v6，没有 `dpiAware`，125% 缩放下整窗由系统做位图拉伸。
- README 的下载区与开始菜单说明同步：`DH Audio Center`（只读）/ `(Admin)` 两个快捷方式从来只
  装了一个，实测开始菜单只有 `DH Audio Center.lnk`，描述改回单条。

### Fixed

- **失败提示叠成一摞**：拖动均衡器时 `commitEq()` 有 `eqBusy` / `eqQueued` 重放，一次改动可能
  连发两次 `/api/eq`；两次都失败就在右下角弹出两条标题相同的「失败 均衡器更新」，互相遮挡。
  `notifyError()` 现在按标题去重：同标题只保留一条，且带 action 按钮的那条不会被无按钮的重复项挤掉。

### Verified

- manifest 探针：`manifest_bytes=1353`、`requested_level=requireAdministrator`、
  `dpi_aware=true`、`common_controls_v6=true`。
- 非提权 `CreateProcess` 返回 `ERROR_ELEVATION_REQUIRED(740)`；提权启动 pid 8812 的
  `token.elevated=true`，窗口标题 `DH Audio Center`。

## [0.4.4] - 2026-12-27

### Fixed

- **全屏后「整个页面卡住」**：窗口最大化后主区仍是 `width: min(1280px, 100%)` 定宽居中，
  2129 CSS px 宽的主区左右各留 ~296px 死白；同时整页 `body` 滚动 + `sticky` 顶栏，滚到底时侧栏
  顶部 logo 被顶栏裁掉，看起来像画面卡死。布局改为：`html/body` 定高、`body` flex 纵向且
  `overflow:hidden`；`.app-shell` 占满剩余高度；侧栏改为自身滚动、不再 `sticky`；`.content`
  改 `flex:1; width:100%; max-width:none; margin:0; overflow-y:auto`，切页回顶作用于内层容器；
  新增 `min-width:1600px` 断点（概览 1.35fr/380px、增强 3 列、stats 3 列）与
  `max-width:1180/960px` 收缩（侧栏 220px / 76px 图标栏）。
- **HUB 新能力页「这块显示有问题」**：该页三个 `<article class="panel">` 的正文直接挂在卡片上，
  而 `.panel` 本身没有内边距（只有 `.panel-head` / `.panel-body` 有 20px 22px）——
  于是「匹配结果」贴着卡片左边框，右侧 `28 HID / 18 EP / 6 匹配` 与端点名 `VID_xxxx&PID_xxxx`
  顶到圆角边缘被切掉半个字。现给三个卡片补 `.panel-body` 包裹，并把该页 `.detail-row dd`
  设为 `min-width:0 + overflow:hidden + text-overflow:ellipsis`、`dt` 不换行，
  窄窗口下自动省略而不是溢出。
- 关于页版本徽章硬编码 `v0.4.0`，与「版本 0.4.4」自相矛盾，改为 `v0.4.4`。

### Verified

- 真实窗口（2048×1082 CSS / dpr 1.25）概览页 `content`：`x=503 w=1280`（整页滚动）→
  `x=248 w=1882`（内层滚动），左右空白 0；2129×1186 模拟下 `view` 宽 1778、`over:[]`。
- 滚到底：`scrollTop=400.8`，侧栏 brand 仍在 `y=26`（不再被顶栏裁切）；切回概览 `scrollTop=0`。
- 8 个视图 × 4 种分辨率（2130/1601/1280/1024）逐页扫描：`scrollWidth == clientWidth`，
  唯一越界元素是均衡器 `.eq-bands`（`overflow-x:auto` 的内部横滚，既有设计）。
- HUB 新能力页（1281 CSS 宽窗口）：卡片 `right=1243`，`dd` 右边缘 `1221`（内缩 22px，`clipped=false`）；
  2130 宽窗口 `2051 < 2073`。
- 安装版 0.4.4 主线程消息泵：`p50 0.07 ms / p95 0.17 ms / max 0.41 ms`，313 次采样 0 次 >50ms。

## [0.4.3] - 2026-12-27

### Fixed

- **所有按钮 / 滑块「点一下慢半拍」**：0.4.0 全量 Rust 化之后，三个 tauri 命令
  （`api_invoke` / `check_update` / `install_update`）都是同步函数 —— tauri 会把同步命令放在**主线程**
  （窗口消息泵）上执行。前端每 250ms 发一次的 `/api/endpoint/events` 长轮询在 Rust 侧 `sleep(1000)`，
  于是主线程每 1.25 秒就有整整 1 秒收不到鼠标消息、也不重绘；任何点击 / 拖动都要排队到 sleep 结束才被处理。
  现改为 `async` + `tauri::async_runtime::spawn_blocking`，命令全部移出 UI 线程；另加一把全局下发锁，
  保持 0.4.2 之前「写命令串行」的语义（避免 gain / EQ / 厂商存储并发穿插）。
- `poll_events` 的 `wait` 下限从 1000ms 改为 0：前端改用 `wait=0` 的 1 秒廉价轮询，不再存在 1–25 秒的
  阻塞调用；页面不可见或不在「设备」页时连请求都不发。
- 顶部栏 / 侧栏的 `backdrop-filter: blur(18~20px)` 移除（滚动与任何动画都要重新做高斯模糊采样），
  切页回顶由 `behavior: smooth` 改为瞬时，视图入场动画 240ms → 120ms。
- 按钮 / 分段控件补 `:active` 按下即时反馈，不再等 160ms 的 hover 过渡。
- **顺带修掉一个既有导航 bug**：`HUB 新能力`按钮的 `data-view="hubnew"` 不在 `setView()` 的白名单里，
  点击永远跳回概览页；白名单补上 `hubnew`。

### Verified

- 主线程消息泵响应（`SendMessageTimeoutW(WM_NULL)`，25ms 一次采样 8 秒）：
  - 0.4.2：`p95 = 994.02 ms`，`max = 1001.64 ms`，43 次采样里 5 次 >800ms（≈87% 时间在阻塞里）；
  - 0.4.3：`p95 = 0.22 ms`，`max = 0.51 ms`，312 次采样 0 次 >50ms。
- `/api/endpoint/events` 的 IPC 往返：`1002.7 / 2019.3 ms` → `1.0 / 0.9 ms`（`wait=0`）。
- `/api/eq_unit` 首次调用 `644 ms` → `1.8 ms`（启动时不再和轮询抢主线程）。
- 真实指针拖动增益滑块 40 步：41 个 `input` 事件全部落到滑块，拖动期间帧间隔 p95 5.7ms / max 5.7ms。
- 8 个视图逐个点击：0 条 console 错误；`hubnew` 修复后可正常打开并渲染。
- 可见顶层窗口仍为 1（`Tauri Window`），`pe_subsystem=2` 无回归。

## [0.4.2] - 2026-12-27

### Fixed

- **安装版启动多出一个全黑窗口**：0.4.0 全量重写时 `src-tauri/src/main.rs` 丢了
  `#![cfg_attr(not(any(debug_assertions, feature = "console")), windows_subsystem = "windows")]`，
  链接出的 exe 头部 `Subsystem` 回到 `IMAGE_SUBSYSTEM_WINDOWS_CUI (3)`，Windows 给进程配了一个
  `ConsoleWindowClass` 控制台窗口，标题与 Tauri 主窗口同为 `DH Audio Center` —— 看上去像"打开了两个窗口"，
  实际是**同一个进程**（实测 PID 23760 同时拥有 `ConsoleWindowClass` 与 `Tauri Window` 两个顶层窗口）。
  补回该属性后 `pe_subsystem=2`，可见顶层窗口 2 → 1，`ConsoleWindowClass` 0 个。
  需要看日志时仍可 `cargo build --features console` 显式构建控制台版。

### Verified

- 修复前：安装版 `dh-audio-center.exe` `pe_subsystem=3`；运行中枚举可见顶层窗口 = 2
  （`ConsoleWindowClass` + `Tauri Window`，同一个 PID）。
- 修复后：`cargo build --profile release-fast` 产物 `pe_subsystem=2`；直接运行该 exe，可见顶层窗口 = 1（仅 `Tauri Window`），
  界面与 0.4.1 一致。

## [0.4.1] - 2026-12-27

### Changed

- **22 条只读 GET 与 Python 版逐字段一致**：`status` / `presets` / `devices` / `i18n` / `catalog` / `modules` / `vendor` / `eqpreset` / `eqvendor` / `endpoint` /
  `endpointlist` / `deviceinfo` / `driver` / `led` / `hub` / `firmware` / `eqwizard` / `asr/status` / `hid/endpoints` / `userprofile` / `autoswitch` / `hid/status`
  全部 `IDENTICAL`（比对时忽略 `stats` / `peak` / 时间戳 / `userprofile.dir` / `autoswitch.foreground` 这些天然随环境变化的字段）。
- **`/api/endpoint` 去掉两个多余的只读字段** `sysfx_disabled` / `format_hresult`：Python 版从未返回它们，前端也不读取；`/api/devices` 仍保留。
- **`/api/hid/endpoints` 的 VID/PID 改成严格配对**：旧实现按单边 `VID_` / `PID_` 扫描，把 `TENCENTMYAPPSHIDBUS` 误判成 `vid=65450(0xFFAA)`；
  现在必须出现完整的 `VID_XXXX&PID_YYYY` 才记录，7 处差异归零。
- **`/api/hid/status` 对齐时间语义**：`t` 改成带本地时区偏移的 ISO-8601（`2026-12-27T02:54:41.512+08:00`，FILETIME 100 ns 精度 + `SystemTimeToTzSpecificLocalTime`），
  新增 `t_monotonic_ms`（`GetTickCount64`，等价 Python `time.monotonic()*1000`）；`policy_excluded[0]` 恢复成 `WriteFile`，`derived.battery.evidence` 与 `derived.buttons.note` 逐字对齐。
- **`/api/asr/status` 的 `abi` 去掉 Python 版没有的 `note` 字段**；`loader_note` 仍用于 `reasons`。
- **`endpoint_signature.enabled` 语义修正**：`start_watcher()` 先置位再 spawn，`hid_status()` 进入时确保端点轮询已启动，首次调用即返回 `true`（等价 Python 在 import 时起线程）。
- **`api-smoke` 移出安装包**：`[[bin]] api-smoke` 加 `required-features = ["smoke"]`，默认 `cargo tauri build` 不再构建/打包它；
  开发自测用 `cargo build --profile release-fast --features smoke --bin api-smoke`。
- **`tauri.conf.json` 去掉重复的 `build` 键**（原文件有两段相同的 `frontendDist`），版本对齐 `0.4.1`（`Cargo.toml` / `tauri.conf.json` / 界面版本行）。

### Verified

- 同机、同一台耳机、同一时刻：22/22 GET `IDENTICAL`；`cargo check --profile release-fast` 与带 `smoke` feature 的 `api-smoke` 构建均通过。
- 本地 `cargo tauri build --bundles msi,nsis`：NSIS `4,278,406 B`（4.08 MiB，0.4.0 为 4,449,913 B），MSI `5,890,048 B`。
- NSIS 静默安装到 `%LOCALAPPDATA%\DH Audio Center`（perMachine 布局），`ProductVersion=0.4.1`，安装目录只有 `dh-audio-center.exe`（无 `api-smoke.exe`）；
  启动截图 `work/shot_041b_install.png`：已连接 / 耳机 (DaiLing G3) / 48 kHz / 2 ch / 均衡器已启用 / 音频回调 252,867。

## [0.4.0] - 2026-12-27

### Changed

- **全量 Rust 重写，删掉 Python 运行时**：0.3.x 的形态是「Tauri 外壳 + 内嵌 embedded Python 3.13 + `127.0.0.1:8737` HTTP 后端 + 子进程健康检查」。
  0.4.0 把 `server.py`（1475 行）与 9 个 Python 模块（`winendpoint` / `endpoint_notify` / `vendorstore` / `hid_endpoint_map` / `hid_status` / `hid_battery` / `eq_wizard` / `asr_local`）全部搬进 Rust，
  改为 **进程内 `invoke` → `dispatch`**：无 Python 目录、无监听端口、无子进程（只剩厂商 `spectral_apo_runtime.exe` 必须调）。
- **路由收敛到一张表**：`app/web/index.html` 顶部重写 `fetch("/api/...")` 为 `invoke("api_get_*"/"api_post_*", { body, query })`，
  由 `src-tauri/src/lib.rs::dispatch` 按 `(method, path)` 分发；56 条 `(方法,路径)`（前端真实使用 50 条）全部有 Rust 实现。
- **包体与启动**：安装包不再带 `bundle/python`（34 个文件 / 9 MiB 级运行时），冷启动从「拉起 pythonw + 等 `/api/status` 健康检查」变为直接进窗口。

### Added

- **Tauri 命令层**：`check_update` / `install_update`（0.3.2 的自更新逻辑保留）+ `api_invoke` 单一入口。
- **无 GUI 冒烟测试**：`cargo build --profile release-fast --bin api-smoke` +
  `DH_API_TEST=<out.json>` `DH_API_CMDS="get:status;post:gain|{\"percent\":120}"`，走与 UI 完全相同的 `dispatch`。
- **A/B 对照工具**：`work/api_py.json`（Python 版 22 条 GET 真实响应基线）与 `work/cmp_diff.py`（递归逐字段比对，忽略 `stats`/`peak`/时间戳/哈希）。
- **`docs/rust-port-map.md`**：Python → Rust 的 56 条路由迁移对照（字段、优先级、位域/刻度陷阱、COM 约束）。

### Fixed

- **启动即弹「Entry Point Not Found：CoCreateInstanceRaw」**：`audio.rs` 里手写的 `windows::core::link!("ole32.dll" …)` 用了不存在的导出名 `CoCreateInstanceRaw`，
  链接器把它做成 raw-dylib 导入后加载器在进程映像里找不到入口点。改成 ole32 的真实导出 `CoCreateInstance`，窗口正常出现。
- **`/api/eqpreset/save` 丢 bands**：路由占位实现没把 `bands` 传进 `save_eq_preset`，保存出的预设全是 0；已按 `-6..6` 钳制、1 位小数存盘。
- **界面上的 `127.0.0.1:8737` 残留**：侧栏改为「Rust 内核 · 进程内」，18 个语言包里的 `ui.error.backendUnreachable` 从「连不上本地后端 127.0.0.1:8737」改为「本地音频内核无响应，请重启应用」。
- **`/api/hid/status`、`/api/hid/battery`、`/api/session` 缺路由**：三条历史只读接口接回（HID 快照 / 电量查询帧 / 会话占位），`POST /api/hid/status` 仍恒 `405` 等价的 `method not allowed`。

### Verified

- 与 Python 版逐字段对照（同机、同一台耳机、同一时刻）：`status` / `presets` / `devices` / `i18n` / `catalog` / `vendor` / `eqpreset` / `eqvendor` / `endpointlist` / `eqwizard` 等 **12 条 GET 完全一致**；
  `modules` / `driver` / `led` / `hub` / `deviceinfo` / `autoswitch` / `firmware` 的差异逐条修到一致（详见 `work/cmp_diff.py` 输出）。
- `cargo build --profile release-fast` 26 s 完成；`dh-audio-center.exe` 启动后窗口标题 `DH Audio Center`、无错误弹窗，`CoCreateInstance` 调用链实测可用（端点枚举 18 个、默认端点「耳机 (DaiLing G3)」）。

## [0.3.2] - 2026-12-27

### Added

- **自更新（提醒 + 静默覆盖安装 + 自动重启）**：`src-tauri/src/update.rs` 查 `releases/latest`，比较语义化版本，取 `*-setup.exe` 资产；`check_update` / `install_update` 两个 Tauri 命令，前端在 `tauri.localhost` 宿主下探测 `window.__TAURI_INTERNALS__` 后调用，发现新版本在页面顶部显示深色提示条「发现新版本 vX.Y.Z（当前 vA.B.C）· 立即更新」。
- **下载走 `api.github.com` 资产端点 + curl 续传**：本机直连 `github.com` 与 `release-assets.githubusercontent.com` 会 TLS 超时，改用 `Accept: application/octet-stream` 的资产端点，并用 `curl -L -C -` 分四轮续传，校验 `MZ` 头与期望字节数后才执行。实测 12782756 B 完整落地。
- **安装与重启**：`cmd /c ping -n 3 … & "<setup>" /S & start "" "<exe>"` 以 `DETACHED_PROCESS | CREATE_NO_WINDOW` 拉起，等本进程退出 3 秒后再静默覆盖安装，装完自动拉起新版本；`DH_UPDATE_DRY_RUN=1` 只下载不执行。
- **排障开关**：`DH_UPDATE_TEST=check|download|install` 在启动时跑一遍自更新并写 `%APPDATA%\top.dailing.dh-audio-center\update-test.json` 后退出；`DH_FAKE_VERSION` 可伪造当前版本用于验证提示条。

### Fixed

- **`index.html` 里连着三个 `<body>`**：收敛成一个 `<body>`，提示条挂在最前。

### Verified

- `DH_FAKE_VERSION=0.3.0` + `DH_UPDATE_TEST=check` → `{"current":"0.3.0","latest":"0.3.1","available":true,"asset":"DH-Audio-Center_0.3.1_x64-setup.exe","size":12782756}`。
- `DH_UPDATE_TEST=download` → `12782756 B -> %TEMP%\dh-audio-center-update\DH-Audio-Center-setup.exe`，耗时 210 s（链路慢但可续传）。
## [0.3.1] - 2026-12-27

### Fixed

- **安装版后端被误杀（界面永远停在「读取中」）**：`src-tauri/src/lib.rs` 的健康检查只认 `HTTP/1.1 200`，而 Python `http.server` 默认回 `HTTP/1.0 200 OK`，于是每次启动都判定失败、8 秒后 `kill` 掉刚拉起的后端。改为 HTTP/1.0 / HTTP/1.1 两种状态行都接受；后端 `Handler` 同时显式声明 `protocol_version = "HTTP/1.1"`，响应都带 `Content-Length`。实测冷启动后端 1.0 s 就绪，`stderr` 不再出现「8 秒内未通过 /api/status 健康检查」。
- **启动时弹黑色 python.exe 控制台窗口、启动慢 8 秒**：`Command` 在 Windows 上加 `CREATE_NO_WINDOW`（`0x08000000`），并优先选 `pythonw.exe`；后端 `stderr` 改写入 `%LOCALAPPDATA%\top.dailing.dh-audio-center\backend.log` 而不是丢弃，便于安装版排障。启动不再有可见控制台窗口，等待从 8 s 降到约 1 s。
- **安装版界面文案全是 `ui.*` 键名**：安装版把可写数据放在 `DH_DATA_DIR`（`%LOCALAPPDATA%`），而 `I18N_FILE` 只指向该目录，语言包实际随安装包在 `data\i18n.json`，读不到就只剩 12 条内置串。`server.py` 增加回落：`DH_DATA_DIR\i18n.json` 不存在时使用安装目录 `data/i18n.json`。实测 `/api/i18n` 的 `strings` 由 12 条恢复到 740 条。
- **WebView 页面（`tauri.localhost`）跨源取不到 127.0.0.1:8737**：后端 `_json` 增加 `Access-Control-Allow-Origin: *` 并实现 `OPTIONS` 预检；`index.html` 在 `<head>` 注入 `fetch` 重写，页面来源不是 8737 时把 `/api/*` 指向 `http://127.0.0.1:8737`。
- **首屏请求比后端早就绪会永久留在失败态**：`loadStatus` 首次拿到 `connected: true` 时补拉驱动信息、声道信息与设备列表一次，`ui.hubnew.*` / `ui.drc.desc*` / `ui.status.error` 等 29 个缺失键补进 `UI_STRINGS` 中文兜底。

### Verified

- 本机（`work/verify/round15_final_install`）NSIS 就地升级 0.3.0 → 0.3.1：`setup_exit=0`，`dh-audio-center.exe` `FileVersion/ProductVersion = 0.3.1`，`web/index.html` 版本行与徽标均为 `0.3.1`。
- 冷启动一次通过：后端 1.0 s 就绪，`/api/status` 返回 `{"connected": true, "device": "耳机 (DaiLing G3)", …}`，`/api/i18n` 769 条 `strings`（含 `ui.nav.hubnew`），UI 截图 `work/verify/r26_ui_031_final.png` 显示「已连接 / 48 kHz / 2 ch / 均衡器 已启用 / 回调 252,867」。
- 无可见 `python.exe` 控制台窗口；后端进程为 `pythonw.exe`，`dh-audio-center.exe` 的 `stderr` 为空。
## [0.3.0] - 2026-12-26

### Added

- **GitHub Actions 发布流水线** `.github/workflows/release.yml`：推 `v*` tag（或 `gh workflow run release.yml --ref vX.Y.Z`）即在 `windows-latest` 上出 MSI + NSIS 并挂到同名 Release。8 步：checkout → Python 3.13 → Rust stable(`x86_64-pc-windows-msvc`) → `rust-cache`(`src-tauri -> target`) → `fetch_embedded_python.py` → `gen_i18n.py --offline` → Node 20 → `tauri-action@v0 --bundles msi,nsis`；`permissions.contents: write`，不依赖自定义 secret。job 级 `if: startsWith(github.ref, 'refs/tags/v')`，从分支 dispatch 会被跳过（实测 run 51913968327 `skipped`），不会建出名为 `main` 的错误 Release。
- **`scripts/gen_i18n.py --offline`**：只用脚本内置的 18 个 locale、`displayNames`、`UI_TABLE`、`PAGE_STRINGS`、`EN_VENDOR_FIX` 生成 `app/data/i18n.json`（394784 B），不读 `D:\DAILING\UI\Resources\Language`。CI 里补出被 `.gitignore` 排除的 `app/data/i18n.json`，与 `scripts/fetch_embedded_python.py` 一起让干净 checkout 能直接 `tauri build`（本地干净树演练 `RESOURCES_TOTAL 17 MISSING []`）。在线模式行为不变，输出与原文件逐字节一致（SHA-256 `4a30c836…5be01`）。
- **`[profile.release-fast]` 与 `[profile.dev]`**（`src-tauri/Cargo.toml`）：thin-LTO + 16 codegen 单元，Rust 迭代链接从 57.879 s 降到 19.267 s；`[profile.release]` 原样未动。
- **`CHANGELOG.md`**：Keep a Changelog 格式，含 0.2.0（Added 19 / Changed 10 / Fixed 12 / Known limitations 3）与 0.1.0 骨架。
- **README 下载区**：每个版本的 MSI / NSIS 链接、字节数、SHA-256。

### Changed

- **版本号 0.2.0 → 0.3.0**：`src-tauri/tauri.conf.json`、`src-tauri/Cargo.toml`（`Cargo.lock` 随之更新）、`app/web/index.html` 关于页徽标 `v0.3.0` 与版本行 `0.3.0` 三处对齐，安装包文件名同步为 `DH-Audio-Center_0.3.0_x64_*`。
- **`work/verify/ROLLBACK_round24.ps1`**：可指定 `-Tag` 删除 Release 与标签，演练用一次性 tag，不碰正式发布。

### Known limitations

- **CI 构建的 `i18n.json` 是离线版（394784 B）**：不含厂商 357 键/语言的 XAML 译文（本地在线生成版 765250 B）。界面只用 `ui.*` 键（218 个 `data-i18n` + 152 处 `t()` 实测全部为 `ui.*`，非 `ui.*` 键 0 个），所以界面文案与本地构建一致；差异只体现在 `/api/i18n` 返回的 `strings` 里没有厂商原文。
- 其余三条限制沿用 0.2.0：电量恒 `null`、3.5 mm 插孔永久移除、DRC 模式 4 与固件模式 3 同曲线。

### Fixed

- **CI 从分支手动触发会建错误 Release**：`workflow_dispatch` 选 `main` 时 `github.ref_name = main`，tauri-action 建出 tag `main` + Release `main`（实测 run 51912818117 成功产出 2 个资产）。已删该 Release 与 tag，并加 job 级 `if` 门禁；再触发为 `skipped`。
- **干净 checkout 缺两个打包资源导致 CI `ResourcePathNotFound`**：`resources/bundle/python`（被忽略）与 `app/data/i18n.json`（被忽略）由工作流第 5、6 步补齐（34 个文件 / 394784 B）。

## [0.2.0] - 2026-12-26

### Added

- **10 段 EQ 直写 APO**：30 / 60 / 120 / 250 / 500 / 1000 / 2000 / 4000 / 8000 / 16000 Hz 十段，单段 −15 ~ +15 dB，写入前按 APO 当前 `raw_unit`（本机 100 倍刻度）换算成整数下发，`revision` 单调递增（28 → 29 → 30）可作落盘证据；`/api/eq` 端到端实测写入 [0,0,1,3,2,1,0,0,-1,0] 后逐段回读一致。写 APO 参数需管理员（参数在 HKLM 下），非提权返回结构化 `error 5` 而非崩溃。（第 5、6 轮）
- **EQ 预设的保存 / 应用 / 删除**：`GET /api/eqpreset` 与 `POST /api/eqpreset/save|apply|delete`，存于本机 `app/data/eq_presets.json`（不入库）；同名保存自动覆盖（`overwrite=true`）；应用时先写 APO，再同步厂商 `EffectStatus` 与档位存储，两步结果分开返回（`apo_ok` / `vendor_synced`）。（第 9 轮）
- **原厂 EQ 曲线 12 组**：`GET /api/eqvendor` 读厂商 `EQ2Preset.json`（index 0–11，30 Hz–16 kHz 十段），`POST /api/eqvendor/apply` 一键写入 10 段 EQ（例：index=1 → [11,7,3,0,0,-6,-10,-10,-2,-2]），APO 与厂商存储分步返回。（第 10 轮）
- **19 个效果模块 / 67 个参数**：`MODULE_SPEC` 落库覆盖 vss（17 键）、miceq、smart_volume、audio_brilliant、dynamic_bass、voice_clarity、magic voice、surround_max、ai_nr_playback、ai_nr_capture、head_tracking 等；`GET /api/modules` 读当前生效值，`POST /api/module` 按播放 / 录音端点隔离写入（写 `miceq` 只落 `EffectStatus_Microphone`）。（第 8 轮）
- **DRC 四档**：UI 模式 1–4（轻度 / 中度 / 较强 / 最强压缩）映射到 CLI code，写入后以 `settings` 位 29–31 回读判定是否生效，本机实测四档回读档位 3 / 4 / 5 / 5；每档配 tooltip 与逐模式说明（`#drcModeDesc`），并标注压缩强度描述的依据与边界。（第 16 轮）
- **端点控制**：`GET /api/endpoint` 列出 18 个渲染端点（含已禁用、未插入），`POST /api/endpoint/default` 一次设 Console / Multimedia / Communications 默认（三项 hr 均为 0），`POST /api/endpoint/volume` 调音量与静音，`POST /api/endpoint/state` 启用 / 禁用设备（需管理员），`POST /api/endpoint/balance` 设左右平衡（按主音量缩放左右声道）；`GET /api/endpoint/meter` 给实时峰值、左右声道电平与计算平衡，`GET|POST /api/endpointlist` 读写厂商显隐与排序（写前自动备份）。（第 8、10、11 轮）
- **端点变更事件**：`GET /api/endpoint/events?since=&wait=` 长轮询，服务端以 2 秒级轻量签名探测（只取设备 ID / DeviceState / 默认角色，不触碰音量 COM 接口），前端 200 ms 防抖刷新并保留 20 秒兜底轮询；`wait=1` 实测 1.00 s 返回 61 B。（第 13 轮）
- **配置档快照 54 + 24 键**：`GET /api/userprofile` 与 `save / apply / delete / import / export`，一份快照覆盖播放 54 键 + 录音 24 键 + 增益 / DRC / EQ，应用时可同时写入指定厂商档位，导出为完整 JSON。（第 8 轮）
- **自动切换**：`GET|POST /api/autoswitch` 按前台进程 exe 规则切换预设（例 `deltaforce.exe → FPS`），后台线程轮询前台进程，保存后回读一致，停用后回 `{"enabled": false, "rules": []}`。（第 8 轮）
- **HID 只读状态与按键位图**：`GET /api/hid/status` 仅用 `GENERIC_READ`，返回三集合 caps + COL03 `rid=237` 的 32 B 特征快照（`ED 04 02 00 00 01 …`）+ 200 ms 缓存 + 基线差分，`POST` 返回 405；源码审计里 `WriteFile` / `HidD_SetFeature` / `HidD_SetOutputReport` / `DeviceIoControl` 全 0 命中。按键位图实机采得 COL01 `rid=1`：`0x01` = Vol+、`0x02` = Vol−、`0x08` = 多功能键短按（长按同一物理键开关机）。（第 15、21 轮）
- **固件只读检测与四要素校验**：`GET /api/firmware` 报官方 HUB 路径、官网最新版本（按 `releaseDate` 排序，`driverVersion` 是占位符不可比大小）、电量门槛与 `write_supported: false`；`POST /api/firmware/inspect` 对 `.bin` / `.fot` 提取 ProjectID / ModelName / FirmwareVersion / FirmwareType 四要素（实测 4/4）并计算 SHA-256，刷写仍走官方 HUB。（第 8、10 轮）
- **18 语言 / 383 键 i18n**：`scripts/gen_i18n.py` 从旧版 18 语言 XAML 生成 357 个厂商键 + 383 条 `ui.*` 页面文案键；`GET /api/i18n` 返回当前语言与兜底合并后的字符串表，`POST /api/i18n/set` 热切换并持久化到 `app/data/i18n_state.json`，缺失项以 `zh-CN` 兜底，`EN_VENDOR_FIX` 另修 12 条 `en-US` 厂商中文残留。（第 12、14、15、16 轮）
- **厂商效果存储面板与双向 EQ 同步**：`GET /api/vendor` 读 `Profiles.json` / `EffectStatus` / 当前档位 / 文件哈希，`POST /api/vendor/eq_sync` 支持 APO → 厂商存储与厂商档位 → APO 双向同步，`POST /api/vendor/prop` 提供高级单键直写（写前自动备份，可回拷到逐字节一致）。（第 3、12 轮）
- **LED 色表只读预览**：`GET /api/led` 返回 128 项配色 + VID 3654 + 4 种模式（长亮 / 循环变色 / 呼吸 / 心跳），UI 标注「只读 · 实际下发需厂商 HID 报文」，数据目录缺失时返回结构化 `available: false` 而非异常栈。（第 7 轮）
- **装置信息与 HUB 能力清单**：`GET /api/deviceinfo` 读 USB VID / PID / REV（bcdDevice `0100` → 固件 1.00）与 HUB 路径，端点格式报混合 8 ch / 32 bit / 48000 Hz；`GET /api/hub` 列 HUB 1.0.20 新增 5 项能力及证据（ai_eq / anc / asr_tts / dongle_ota 为 `hub_only`，spatial 为 `partial`）。（第 10 轮）
- **HUB 新能力的本地迁移**：`GET /api/hid/endpoints` 做 HID 与 Core Audio 端点的只读关联（28 HID / 18 端点 / 6 条 VID-PID 匹配）；`GET|POST /api/eqwizard` 提供 5 步 A/B 本地听感校准，输出 −6 ~ +6 dB 的 10 段 EQ，并明确标注为本地替代算法、非厂商 AI_EQ；`GET /api/asr/status` 是显式 opt-in 的离线 ASR 骨架（`ready=false`，只定位缓存模型，不复制厂商 DLL、不降级云端）。（第 16 轮）
- **电量能力探测与写查询**：`GET /api/hid/battery` 只报三条集合的能力、不写设备；`POST /api/hid/battery` 向 COL02 `rid=2` 发单帧并监听 4 秒（最多 2 次），如实返回 `write ok` / `frames_seen` / `decoded` 与原因，`percent` 恒为 `null`。（第 21、22、23 轮）
- **Tauri 2 桌面分发与内嵌 Python 3.13**：`src-tauri` 启动时拉起免安装 embedded Python（仅标准库 + ctypes，无需系统 Python），8 秒 `/api/status` 健康探测、复用已在 8737 监听的健康后端、`DH_DATA_DIR=%APPDATA%\top.dailing.dh-audio-center`，退出 `kill()` + `wait()` 回收进程；实机安装 57 文件、16 条核心 API 全 200、退出后监听与子进程均消失（无孤儿）。（第 15 轮）
- **MSI / NSIS 双包与 GitHub Release**：`v0.2.0` 同时发布 `DH-Audio-Center_0.2.0_x64_en-US.msi`（15740928 B）与 `DH-Audio-Center_0.2.0_x64-setup.exe`（12825699 B），两者内容一致；SHA-256 与 GitHub 侧 `digest` 字段逐字节一致；MSI 可 `msiexec /i … /qn` 静默分发，NSIS 双击下一步安装，装完开始菜单出现 `DH Audio Center`（只读）与 `DH Audio Center (Admin)`（可写 EQ / 增益 / DRC）。（第 16、17、18、21、22、23 轮）

### Changed

- **界面整体改版**：从早期的深色主题换成 BOSE 风格浅色设计令牌（白色 20px 圆角卡、零边框零阴影、`#15171a` 单色、大数字 300 字重、Inter / Segoe UI / PingFang SC 字体栈）；样式审计覆盖 195 个在用 class，无缺失、无深色残留。（第 2、5、16 轮）
- **档位应用不再依赖管理员**：`POST /api/preset` 改为直写厂商存储（`EffectStatus` + `Profiles.json` 档位）后由厂商 APO 生效，非提权下 `{"ok": true}`，FPS 档 `EqBnad1..10` 与 `DefaultProfiles.json` 逐段一致。（第 4 轮）
- **EQ 写入整数化**：CLI 拒绝浮点参数（`rc=2`），`cli()` 改为把整数值浮点转 int，`/api/eq`、`/api/preset`、`vendor_eq_to_apo()` 统一输出整数；换算沿用 APO 当前 `raw_unit`，不再假定固定倍率。（第 3、5 轮）
- **端点事件实现换轨**：原生 `IMMNotificationClient` 注册成功（hr=0x0）后并发枚举触发访问冲突，改为不注册通知回调的 2 秒签名探测 + 长轮询，接口与前端刷新行为不变。（第 13 轮）
- **参数库口径修正**：界面文案由「15 个可重写模块」改为「19 个可写模块」，并注明包含麦克风降噪 / HD 降噪 / AI 降噪（录音）。（第 9 轮）
- **i18n 覆盖面扩张**：`ui.*` 键从 28 → 48 → 373 → 383，`index.html` 新增 234 个 `data-i18n*` 绑定，`t()` 支持命名参数与 `i18n:change` 即时重绘；`en-US` 与 `zh-CN` 完全相同的条目由 24 降到 17（只剩品牌 / 缩写 / 英文专名），`en-US` 的 CJK 残留清零。（第 12、14、15、16 轮）
- **版本号升级**：`0.1.0` → `0.2.0`（`tauri.conf.json`、安装包文件名、UI 页脚同步）。（第 8 轮）
- **打包资源清单显式化**：`bundle.resources` 由 `data/**/*` 改为逐项列出 `app/*.py`、`run*.bat`、`data/vendor/*`、`data/i18n.json`、`docs/features.json`，避免把 `vendor_backup` 打进安装包。（第 12、17 轮）
- **文档扩充**：新增 `docs/HUB-REVERSE.md`（新版 HUB 彻底逆向 + 设计令牌），`docs/RECON.md` 扩到 13 节以上（CmXearSDK 权威签名、存储合约面、模块映射、端点隔离、DRC 口径），`docs/FEATURES.md` / `features.json` 同步标注 8 个 `not_possible` 模块与 `jack_setting` 的 `scope: "excluded_by_user"`。（第 3、4、10、18 轮）
- **范围收缩**：删除红队预设与红队模式开关（第 2 轮）；3.5 mm 插孔检测从采集计划、UI、派生字段中整体移除（第 18 轮）。

### Fixed

- **基线服务半残**：中间函数块（`api_status` / `apply_settings` / `api_devices` / `PRESETS`）被删，`/api/status`、`/api/devices`、`/api/presets` 与全部 `POST` 写入返回 HTTP 000（`NameError: name 'apply_settings' is not defined`）；补齐后各端点全 200，`/api/nope` 仍正确 404。（第 1 轮）
- **概览页 `API is not defined`**：早期重写丢失 `API` 常量导致概览页所有请求失败，恢复为相对基址 `""`。（第 5 轮）
- **预设卡片无样式**：JS 渲染 `preset-card` 而样式表只有 `preset-item`，补 `.preset-card` / `.preset-top` / `.preset-index` / `.preset-name` / `.preset-arrow` / `.table-device*` / `.text-button`。（第 5 轮）
- **增益表盘溢出**：`.gain-dial` 固定 176 px 但 svg 与数值纵向堆叠，改为 grid 居中 + svg 绝对定位 + 34 px / 300 字重。（第 5 轮）
- **播放 / 录音端点串写**：早期 playback 键误写麦克风端点，按 `scope` 隔离后写 `miceq` 只命中 `EffectStatus_Microphone`，`Profiles.json` 播放段 `EqBnad3` 保持 −6 不动。（第 4 轮）
- **DRC 模式偏移与 `error 5` 误报**：UI 的 `data-mode=1..4` 原先直送当 CLI code，少了一个偏移；改为正确映射后以 `settings` 位 29–31 回读判定成功，实测四档全部 `ok=true`，不再把已写入成功报成失败。（第 16 轮）
- **厂商面板读错字段**：前端误读 `v.playback/capture` 与 `Current` 档位，出现「0 键 / 读取失败 / Assignment to constant variable」；改为 `profiles[].playback/capture` + effective 兜底 + `let v`。（第 12 轮）
- **端点 meter 找不到端点**：原始未编码花括号导致查找失败，UI 改用 `encodeURIComponent`，省略 `id` 时回落到默认端点。（第 10 轮）
- **`/api/session` 连接中断**：`winendpoint.list_sessions` 缺失导致请求断开，补函数后如实返回 `sessions=[]` 与原因，不再假报会话。（第 15 轮）
- **内嵌 Python 找不到同目录模块**：`python313._pth` 不把脚本目录加入 `sys.path`，`vendorstore` / `winendpoint` / `endpoint_notify` 未加载；改为 `runpy.run_path` 前置 `sys.path.insert(0, os.getcwd())`，并设 `PYTHONPATH` 与 `cwd` 指向资源目录。（第 15 轮）
- **安装包漏装 3 个模块**：`bundle.resources` 只列前 3 个 py，第 16 轮打出的 0.2.0 包内 `/api/hid/endpoints`、`/api/eqwizard`、`/api/asr/status` 会走降级分支；补齐 `hid_endpoint_map.py` / `eq_wizard.py` / `asr_local.py` 后重打包，按 MSI File 表（55 项）逐项核对，包内字节与仓库一致。（第 17 轮）
- **MSI 打不出来**：本机缺 WiX，装 WiX 3.14.1.8722 并把 `wix314-binaries.zip` 放入 Tauri 工具缓存后，`cargo tauri build --bundles msi,nsis` 双包通过。（第 16 轮）

### Known limitations

- **电量：三条厂商路径全空，`percent` 恒为 `null`**。裸 HID（COL02 `rid=2` 写帧后三路并发监听 0 帧，`HidD_GetInputReport` 返回 gle=31）、厂商 HID SDK（反射加载 `cmhidra` 经 `CmHIDSDK`，同样 `False`）、固件 SDK（`CmFirmwareUpdateSDK::GetDevices` 对 G3 返回 `count=0`）都不回数据；官方 DAILING Audio Center 打开后耳机卡片只有音量 / 音效 / 平衡 / 静音，没有任何电量控件。因此 `/api/hid/battery` 固定返回 `percent: null`、`status: "no_response_on_this_unit"`，并把三条路径写进 `vendor_paths` 作为证据，不编数值。（第 21、22、23 轮）
- **3.5 mm 插孔已按用户要求永久移除**。`app/hid_status.py` 的 `derived` 只保留 `battery` / `buttons`，`DERIVED_EXCLUDED` 记录 `jack` 的移除原因；`docs/features.json` 的 `jack_setting` 标 `scope: "excluded_by_user"`，厂商 `JackSetting` / `JackType` 证据只作留档，不接线、不做 UI、不写 HID。（第 18 轮）
- **DRC 模式 4 与本机固件的模式 3 同曲线**。本机固件最高档在 `settings` code=5，与 code=4 同为 `drc.mode=4`，所以模式 3 与模式 4 的实际 DSP 曲线相同；UI 如实提示「本机固件与模式 3 相同」，不伪造更强曲线。各档阈值 / 压缩比 / 启动释放时间厂商未公开，界面标注为推断。（第 16 轮）

## [0.1.0] - 2026-12-25

早期骨架版本，用于打通链路，功能面远小于 0.2.0。具体发布日期未在记录中留下，此处取首次可用快照所在的 2026-12-25。

### Added

- Python 3.13 标准库 `http.server` 单进程本地服务（`127.0.0.1:8737`）+ 单页 UI：`GET /api/status`、`/api/devices`、`/api/presets`、`/api/driver`、`/api/catalog`，增益 / DRC / EQ 开关与档位应用（写 APO 需管理员）。
- 30 模块矩阵参数库（16 重写 / 6 复用公开接口 / 8 只能调 C-Media SDK），含 3 个厂商档位与 12 组 EQ 数据。
- Tauri 2 外壳原型（`src-tauri/`：`Cargo.toml`、`build.rs`、`tauri.conf.json`、`capabilities`、图标，`lib.rs` 以 `Command::new("python")` 拉起 `server.py`），只出源码与构建说明，未做打包。
## [0.4.0-rc1] - 2026-12-27（本地验证，未推远端）

### Added / Changed
- 上面 0.4.0 的全量 Rust 重写内容已落地，本地 `cargo tauri build --bundles nsis,msi` 通过。
- `Cargo.toml` 显式声明 `[[bin]]`（主程序 + `api-smoke` 测试工具）并设 `default-run = "dh-audio-center"`，
  解决 `tauri-cli 2.13.1` 报 `failed to find main binary` 的问题；CI 的同款 `tauri-action` 也按此配置构建。
- `tauri.conf.json` 开启 `withGlobalTauri: true`：`app/web/index.html` 的 fetch 桥接才能拿到
  `window.__TAURI_INTERNALS__.invoke`（不开启时第一次实测界面全显示 `ui.*` 原始键）。
- `app/web/index.html` 桥接改为调用唯一 Tauri 命令 `invoke("api_invoke", { command, body, query })`，
  与 `lib.rs::dispatch` 对齐；不再注册 50 条单独命令。
- `.github/workflows/release.yml` 删掉 Python 3.13 setup / `fetch_embedded_python.py` / `gen_i18n.py --offline` 三步：
  0.4.0 干净 checkout 不需要 Python 运行时，也不再生成 embedded Python 目录。
- `src-tauri/README.md` / `README.md` / `docs/ARCHITECTURE.md` / `.github/workflows/README.md` 同步 0.4.0 纯 Rust 架构。

### Verified
- `cargo check` 9 warnings（全是 dead_code），零 error；`cargo build --profile release-fast` 26 s。
- 22 条 GET 与 Python 版逐字段对照：`status / presets / devices / i18n / catalog / modules / vendor /
  eqpreset / eqvendor / endpointlist / deviceinfo / driver / led / hub / firmware / eqwizard / userprofile`
  全部 `IDENTICAL`；`endpoint` 多 `sysfx_disabled/format_hresult`，`hid/*`/`asr` 保留 Rust 诊断字段，
  `autoswitch.foreground` 只因录制瞬间前台是自身进程而不同。
- 冷启动实测：窗口标题 `DH Audio Center`、中文界面、设备「耳机 (DaiLing G3)」已连接、增益 75.0%、
  48 kHz / 2 ch、回调 252,867、无 `Entry Point Not Found` 弹窗（截图 `work/shot_040.png`）。
- NSIS `DH Audio Center_0.4.0_x64-setup.exe` 4,450,331 B（4.24 MiB，0.3.1 为 12.19 MiB）
  SHA-256 `34c9fbde2433c833966a24595c9729b6b7e5d9c427e8d9954ad7d9a9890ead69`。
- MSI `DH Audio Center_0.4.0_x64_en-US.msi` 6,983,680 B（6.66 MiB，0.3.1 为 14.97 MiB）
  SHA-256 `3e3411d0762ed03ccc329e4437284e1498d57474fe877ea926a98e0b82e18057`。
- NSIS `/S` 静默装到 `work/verify/install040_final`：`setup_exit=0`；安装目录只有 3 个 exe
  （主程序 / 卸载器 / `api-smoke`）+ 1 个 HTML + 8 个 JSON，**没有 python.exe / 8737 端口 / bundle/python**；
  启动 `running=True title=[DH Audio Center]`。
