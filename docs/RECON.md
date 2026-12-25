# RECON — 戴灵 G3 / A HUB 音频栈定位记录

| 项 | 值 |
|---|---|
| 日期 | 2026-12-26 |
| 平台 | Windows x64，管理员 PowerShell |
| 目标 | 确认厂商「耳机插件」的实际组成，判定可复用范围 |
| 路线 | 厂商接口 → 安装包 → 安装记录 → 安装目录 → INF/APO 注册 → 运行态 |
| 结论 | 插件 = 雷柏（Rapoo）/C-Media 授权的 VE3 虚拟音频设备（内核驱动）+ CmApoIce 音效 APO；UI 为 Qt5/QML 的 A HUB |

## 1. 定位链路

| 步骤 | 动作 | 观测 | 结论 |
|---|---|---|---|
| S1 | GET `https://api.dailing.top/front/driverSoftware/list` | 返回 2 条驱动记录 | 官网 `www.dailing.top` 是 Vue SPA，真实分发入口是此 JSON 接口 |
| S2 | 下载 2 个 exe，`innoextract 1.9` 解包 | `Unexpected setup data version: 6.4.3` | 均为 Inno Setup 6.4.3；工具版本落后，静态解包不可行 |
| S3 | 查 `HKCU\...\Uninstall` | `{972ad2f3-af14-407c-83b1-2fe61a8a793b}` → A HUB / 1.1.0 / `D:\A HUB` | 本机已装同源产品，转动态侦察 |
| S4 | 扫描 `D:\A HUB` | Qt5 运行库、QML/QtQuick、Charts、`RapooDevice.dll`、`com.rapoo.*` | UI 层为 Qt5 + QML + QuickControls2 + Charts，品牌为雷柏 |
| S5 | 扫描 `default\AudioDriver` | VE3（DRIVER/APO/01_EXTENSION）、VE5 安装包 | 音频栈随主程序以目录分发，未打进 exe |
| S6 | 读 INF + 端点 `FxProperties` | CompositeMFX 槽位 `{d3993a3f-99c2-4402-b5ec-a92a0367664b},5/,6` 指向 APO CLSID `{C18E2F7E-…}` | APO 由扩展 INF 挂入端点效果链，属系统级注册 |

驱动分发表：

| 文件 | 字节 | 描述 | 系统 |
|---|---|---|---|
| DAILINGCENTER.exe | 16,011,756 | DAILING Audio Center驱动 | Win10/11 |
| dailing_hub_setup_latest.exe | 33,407,631 | 戴灵G3 S-drive版本驱动 | Win10/11 |

## 2. 目录树

```text
D:\A HUB\
├─ A HUB.exe                       330,454,072 B   主程序（Qt5）
├─ RapooDevice.dll                   3,371,560 B   设备通信封装
├─ Qt5*.dll                        17 个，0.14–9.7 MB  Qt5 运行时
├─ opengl32sw.dll                   15,995,904 B   软件 OpenGL 回退
├─ AHUBMaintenanceTool.exe          25,525,248 B   Qt Installer Framework 维护工具
├─ com.rapoo.{game,office,rapoodriver}.{ico,icns}  品牌图标资源
└─ default\
   └─ AudioDriver\
      ├─ VE3\
      │  ├─ DRIVER\      RAPOO_VE3.Inf, rapoo_ve3.cat, x64\RAPOO_VE3.sys, x64\3E46C8A0.crt
      │  └─ APO\
      │     ├─ 01_EXTENSION\  RAPOO_VE3_Ext.inf, CMExt.cat
      │     ├─ 02_APO\        RAPOO_VE3_APO.inf, CMApo.cat, CmApoIce.dll, 3E46C8A0.crt
      │     └─ EasyApoInstall.exe
      └─ VE5\VE5-1.0.17.exe

C:\Program Files\SpectralAudio\CE8042F9300C240B\
├─ SpectralAudio.dll                     APO 本体（sha256 481BA784…D563F6）
└─ spectral_apo_runtime.exe   1,135,104 B  控制 CLI
C:\ProgramData\SpectralAudio\
├─ install.json / session.json / latest-verification.json / latest-runtime.json
└─ endpoints\{9875173b-943b-42d3-9eae-09b8f96cb916}\original-effects.json
```

## 3. 文件清单

| 路径（相对 `D:\A HUB\default\AudioDriver`） | 字节 | 作用 |
|---|---|---|
| `VE3\DRIVER\x64\RAPOO_VE3.sys` | 3,470,856 | 内核态虚拟音频设备，创建渲染端点「耳机 (DaiLing G3)」 |
| `VE3\DRIVER\RAPOO_VE3.Inf` | 11,719 | 驱动安装描述（硬件 ID、服务、端点名） |
| `VE3\DRIVER\rapoo_ve3.cat` | 43,025 | 驱动签名目录 |
| `VE3\DRIVER\x64\3E46C8A0.crt` | 532 | 配套证书 |
| `VE3\APO\02_APO\CmApoIce.dll` | 6,606,848 | C-Media 音效 APO，运行在 audiodg 内 |
| `VE3\APO\02_APO\RAPOO_VE3_APO.inf` | 36,610 | APO 组件注册描述 |
| `VE3\APO\02_APO\CMApo.cat` | 11,351 | APO 签名目录 |
| `VE3\APO\01_EXTENSION\RAPOO_VE3_Ext.inf` | 37,907 | 扩展 INF，把 APO CLSID 写入端点 CompositeMFX 槽位 |
| `VE3\APO\01_EXTENSION\CMExt.cat` | 10,931 | 扩展 INF 签名目录 |
| `VE3\APO\EasyApoInstall.exe` | 22,120 | C-Media 的 APO 注册工具 |
| `VE5\VE5-1.0.17.exe` | 2,766,916 | 次代虚拟声卡安装包（未执行） |

主目录补充：`A HUB.exe` 330,454,072 B（315 MB，Qt5 单体，含 QML 资源）、`libRapooDevice.a` 590,610 B（静态库残留）、`AHUBMaintenanceTool.dat` 41,760 B（维护工具清单）。

## 4. 组件职责

| 组件 | 层 | 职责 | 证据 |
|---|---|---|---|
| A HUB.exe | 应用 | 设备与音效设置界面，调用 RapooDevice.dll 下发设备指令 | Qt5/QML 依赖、品牌资源、安装版本 1.1.0 |
| RapooDevice.dll | 应用 | 设备通信封装（HID/串口一类的本机通道） | 与 `Qt5SerialPort.dll`、`Qt5Bluetooth.dll` 同目录 |
| RAPOO_VE3.sys | 内核 | 虚拟音频端点，供游戏以普通播放设备使用 | 端点 `FxProperties` 存在且注册了 APO |
| CmApoIce.dll | 用户态/audiodg | 音效处理（EQ、增益、环绕等 DSP） | 挂在 CompositeMFX 槽位，`audiodg.exe` 加载 |
| RAPOO_VE3_Ext.inf | 安装期 | 把 APO 关联到端点效果链 | CompositeMFX 槽位值来自扩展 INF |
| EasyApoInstall.exe | 安装期 | 注册 APO 组件与端点关联 | 与 `CMApo.cat` 同目录 |
| AHUBMaintenanceTool | 运维 | 组件更新/卸载（Qt Installer Framework） | `components.xml`、`network.xml` |

## 5. 复用判定

| 对象 | 判定 | 依据 |
|---|---|---|
| A HUB.exe（Qt UI） | 不碰 | 闭源单体，无脚本/CLI 接口，进程内无可调用控制面 |
| RAPOO_VE3.sys | 只检测，不替换 | 内核态音频驱动需 EV 代码签名 + WHQL/Attestation，个人项目不可行 |
| CmApoIce.dll / CMApo.cat | 只检测，不分发 | 雷柏/C-Media 授权组件，随厂商安装包分发 |
| RAPOO_VE3*.Inf、CMExt.cat | 只读解析 | 用于判定安装态与端点绑定关系，不重写注册表 |
| VE5-1.0.17.exe | 不执行 | 未验证；与 VE3 可能争用端点 |
| SpectralAudio.dll + runtime CLI | 复用 | 有 `models/init/status/set/drc/eq` 子命令与 JSON 状态文件 |
| WASAPI 端点枚举 | 复用 | 系统 API，只读枚举与默认设备查询 |

结论：可复用面只有「已装的虚拟端点 + 已装的 APO + 其控制 CLI + 系统枚举」，剩余部分全部作为外部依赖检测，不进入本仓库分发物。

### 5.1 交叉验证

| 判据 | 验证方式 | 结果 |
|---|---|---|
| APO 是否真的参与处理 | `latest-runtime.json` 中 `audiodg.exe` 持有实例，`latest-verification.json` 记 `audiodg_processing_verified=true` | 是 |
| 端点是否由 VE3 驱动提供 | 端点 `FxProperties` 存在 CompositeMFX 槽位，设备名「耳机 (DaiLing G3)」与 INF 描述一致 | 是 |
| 增益位域是否解对 | 100% ↔ 75% 的 settings 差 8,000，与 `250<<5` 精确吻合 | 是 |
| 是否存在可调用的厂商接口 | 主目录仅 Qt5 运行库与资源/插件子目录，无脚本、无 CLI、无 SDK 头文件 | 否 |

## 6. 可复现检查命令

```powershell
# 1 厂商驱动列表
Invoke-RestMethod 'https://api.dailing.top/front/driverSoftware/list' | ConvertTo-Json -Depth 4

# 2 安装记录
Get-ItemProperty 'HKCU:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\*' |
  Where-Object DisplayName -eq 'A HUB' |
  Select-Object DisplayName, DisplayVersion, InstallLocation

# 3 音频栈清单（含体积）
Get-ChildItem 'D:\A HUB\default\AudioDriver' -Recurse -File |
  Select-Object @{n='Path';e={$_.FullName.Replace('D:\A HUB\default\AudioDriver\','')}}, Length |
  Sort-Object Path

# 4 UI 技术栈
(Get-Item 'D:\A HUB\A HUB.exe').VersionInfo | Select-Object FileVersion, ProductName
Get-ChildItem 'D:\A HUB\Qt5*.dll' | Measure-Object Length -Sum

# 5 端点效果链（CompositeMFX）
$k = 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\MMDevices\Audio\Render\{9875173b-943b-42d3-9eae-09b8f96cb916}\FxProperties'
(Get-ItemProperty $k).PSObject.Properties |
  Where-Object Name -like '{d3993a3f*}*' | Select-Object Name, Value

# 6 APO 运行态
& 'C:\Program Files\SpectralAudio\CE8042F9300C240B\spectral_apo_runtime.exe' status |
  ConvertFrom-Json | Select-Object settings, slots_used, drc, eq
```

命令 2、3、5、6 已实测；命令 1、4 为待复核项，本次未执行。

## 7. 已知缺口

| 缺口 | 影响 |
|---|---|
| innoextract 1.9 无法解 6.4.3 包 | 安装包内部文件布局未静态确认，全部结论来自已安装实例 |
| VE5-1.0.17.exe 未执行 | VE3/VE5 共存策略未知 |
| `latency_verified=false` | 自检报 `Latency capture quality check failed.`，端到端延迟未测 |
| settings bit15/16 语义未定 | 只能整字重算写入，不能安全解析全部字段 |
## 追加：CmXearSDK 属性总线（2026-12-26 静态提取）

`D:\DAILING\UI\DLLs\CmXearSDK.dll`（1,268,904 bytes，x64）导出 15 个符号：

| ord | 符号 |
|---|---|
| 0 | CmFreeData |
| 1-2 | CmGetLogSettings / CmSetLogSettings |
| 3-4 | CmXearDeinit / CmXearInit |
| 5-7 | CmGetLicenseSettings / CmDeactivateLicense / CmActivateLicense |
| 8-9 | CmGetEventSettings / CmSetEventSettings |
| 10 | CmGetAudioEndpoint |
| 11-12 | CmGetProperty / CmSetProperty |
| 13-14 | CmStopAudio / CmPlayAudio |

- `CmXearInit` 不保存 rcx/rdx/r8/r9（入口即被 `lea rcx,[rip+..]` 覆盖）→ 视为 `int CmXearInit(void)`。
- `CmGetProperty` / `CmSetProperty` 是 x64 8 参数形态：`rcx`=会话句柄、`rdx`=宽字符串属性名
  （函数内用 `cmp word ptr [rdx+r8*2],0` 求 wcslen 后转 std::string），`r8`/`r9` 为 int，
  其余 4 个参数走栈（`[rsp+0x90..0xA8]`），实际语义需动态验证。
- 属性名为 UTF-16 明文，已提取 273 条，覆盖：
  `Enable_EQ_GFX` / `EQ_Slider1..10` / `EQ_BandFreq|Q|FilterType1..10` /
  `Enable_VIRTUALBASS_LFX` / `VIRTUALBASS_Mode|Level|CutOffFrequency` /
  `Enable_RFX_GFX` / `RFX_ENVIRONMENT` / `RFX_ROOMSIZE` /
  `Enable_MAGICVOICE` / `AI_MagicVoice_Pitch|TargetIndex|InfMode` /
  `VOICECLARITY_LEVEL` / `Enable_VOICECLARITY_LFX` /
  `Microphone`：`MicEQ_*`、`NR_Enable|NR_Level`、`HD_NR_Enable`、`AI_NR_Enable|AI_NR_Level`、
  `AI_MicArray_Enable|BeamWidth|MicDist`、`NoiseGate_MaxNR` /
  `HeadTracking_*`（PositionFront/Top/Right、OrientationYaw/Pitch/Roll、Reverb_*、AutoReset_DetectTime）/
  `MultiChannelEQ_*`（LF/RF/C/LS/RS/LB/RB）/ `BM_Slider_BassLevel|Frequency` / `AmbientLightingEnabled`。
- 设备定位：`SOFTWARE\Microsoft\Windows\CurrentVersion\MMDevices\Audio\{endpoint}\FxProperties`
  + `USBDeviceInstanceID` + `DefaultDevice`（SDK 自解析端点）。
- 驱动侧无 HKLM 参数镜像：`HKLM\SOFTWARE\C-Media` 不存在，`HKLM\SYSTEM\CurrentControlSet\Services\DAILING`
  只有 ImagePath/Enum（VID_3654&PID_4255）→ 属性经 IOCTL 进入 `DAILING.sys` 的效果链，不落注册表。

### 厂商配置（可直接复用的数据）

| 文件 | 内容 |
|---|---|
| `Configs\EQPreset.json` | 12 组预设，仅 10 段增益 |
| `Configs\EQ2Preset.json` | 12 组，含 Frequency / Quality Factor / Filter Type |
| `Configs\DefaultProfiles.json` | FPS / MOBA / MMORPG 三档，含播放 + 录音全套参数（EqBnad1..10、LF/RF/C/LS/RS/LB/RB_ANGLE、SurroundMax、XearAudioBrilliant、XearDynamicBass、SingFX…） |
| `Configs\HeadTracking.json` | 头追初始化参数 |
| `Configs\LEDColorArrayConfig.json` | LED 颜色表（VID 3654） |

以上 5 个文件已复制到 `app\data\vendor\`，`/api/catalog` 直接对外提供。

### 官网新版（HUB 1.0.20）

`dailing_hub_setup_latest.exe` = Inno Setup 6.4.3，innoextract 1.9 上限 6.0.5，
报 `Unexpected setup loader revision: 2` / `Could not determine setup data version` → 静态解包受阻。
替代取证：本机 `dailing_hub` 进程在运行（窗口 `DAILING HUB`），可直接对已安装目录做同样分析。

