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

### HUB 1.0.20 已安装目录实测（`D:\DAILING HUB`）

`dailing_hub_setup_latest.exe` 解包受阻，但新版已装在本机，静态取证直接对安装目录做：

- **技术栈**：Flutter AOT（`data\app.so` 20,595,592 bytes）+ WebView2 外壳（`flutter_windows.dll`、
  `flutter_inappwebview_windows_plugin.dll`、`WebView2Loader.dll`）+ `cnativeapi.dll`（621 个导出，原生能力封装）。
- **UI 不是本地资源**：`app.so` 里没有中文字符串（Dart 字符串为单字节 latin1），界面从
  `https://www.dailing.top` 的 Vue SPA 加载（`dailing.html` + `chunk.js`），本地只剩模型、插件与逻辑。
- **本地推理**：`onnxruntime.dll`（17.8 MB）+ `sherpa-onnx-c-api.dll`（4.6 MB），
  ASR 模型从 `https://cs-zhub-oss.oss-cn-shenzhen.aliyuncs.com/exes/models/x-asr-480ms-zh-en-punct-int8-...`
  拉取并缓存到 `ota_models`。
- **配套插件**：`hid4flutter_plugin.dll` + `hidapi.dll`、`libdongle.dll` / `lib_dongle_bridge.dll`、
  `audioplayers_windows_plugin.dll`、`record_windows_plugin.dll`、`connectivity_plus_plugin.dll`、
  `cs_protocol_plugin.dll`、`tray_manager_plugin.dll`、`pdfium.dll`、`dotlottie_player.dll`、`url_launcher_windows_plugin.dll`。
- **静态提取到的新版功能名（`app.so` 标识符）**：

  | 分类 | 标识符 |
  |---|---|
  | EQ | `advanced_eq_graph`、`eq_tab_button`、`EqBandDto`、`EqBandData`、`EqCurveChart`、`EqGraphPainter`、`EqViewMode`、`ai_eq_state`、`ai_eq_bloc`、`set_eq_preset`、`local_eq_preset_storage`、`EqUserConfigDto`、`EqCategoryDto`、`eq_community`、`dock_eq_config`、`eqSel`、`eqBands`、`app_slider` |
  | ANC / 空间 | `AncMode`、`AncModeSegment`、`spatialAudio`、`AudioSurroundModeNext`、`AudioBassBoostToggle`、`AudioTrebleUp`、`AudioTrebleDown`、`AudioFaderRear` |
  | 音效/录音 | `AudioPage`、`AudioPageState`、`AudioCardAnchorLayout`、`audioplayers`、`record_windows_plugin`、`AudioInterruptionMode`、`Voice`、`noiseSuppress` |
  | 灯光 / 电池 / 外观 | `lighting_settings_view`、`LedMode`、`ledSpeed`、`ledColor`、`AmbientLightingEnabled`、`battery_image`、`batteryIcon`、`theme_settings`、`theme_settings_event` |
  | 加密狗 / 固件 / 场景 | `dongle`、`DongleFfi`、`DongleDeviceInfo`、`DongleFw`、`DongleEvent`、`Firmware`、`FirmwareUpdatePrompt`、`home_mode`、`release_mode`、`ota_models` |
  | AI 语音 | `asr_service`、`AsrService`、`AsrModelManager`、`LocalAsrService`、`SherpaOnnxOfflineSpeakerDiarization*`、`SherpaOnnxOfflineTts*`、`SherpaOnnxOnlineSpeechDenoiser*`、`SherpaOnnxVoiceActivityDetector*`、`SherpaOnnxKeywordSpotter*`、`SherpaOnnxCreateAudioTagging` |
  | 设置与存储 | `FeatureConfig`、`sampleRate`、`micMuted`、`mic_event`、`onMicVolumeChanged`、`audio_settings`、`debug_logging_settings`、`micrografx` |

- **结论**：新版把「厂商 SDK 独占」的那 8 项做成了原生能力（ANC 模式、空间音频、AI EQ、头追、固件、灯光），
  但实现依赖 `app.so` + WebView2 + onnx/sherpa 模型，无法在轻量前端里复刻；
  本项目保持「复用已装驱动 + 自写控制面」边界，这些项标注为调用厂商 SDK。

### 安装包仍不可静态解包

两个安装包（`DAILINGCENTER.exe` 15.3 MB、`dailing_hub_setup_latest.exe` 31.9 MB）都是 Inno Setup 6.4.3，
innoextract 1.9（支持到 6.0.5）报 `Unexpected setup loader revision: 2`。
可用替代：直接分析已安装目录（旧版 `D:\DAILING`、新版 `D:\DAILING HUB`），已覆盖本文档全部内容。

## 8. CmXearSDK 权威 P/Invoke 签名（dnfile + .NET 反射实测）

旧版 `D:\DAILING` 的控制总线是 **宽字符串属性**，SDK 为 `CmXearSDK.dll`（15 导出）。
用 dnfile 取 .NET 元数据 + PowerShell 反射取方法签名，得到权威调用形式：

| 函数 | 签名 | 说明 |
|---|---|---|
| `CmXearInit` | `() -> CmErr` | 无参数，0 = 成功 |
| `CmGetProperty` | `(Guid endptUid, String prop, CmDataType inDatType, Int32 inArrLen, IntPtr inArrDat, CmDataType& outDatType, Int32& outArrLen, IntPtr& outArrDat) -> CmErr` | 读属性 |
| `CmSetProperty` | `(Guid, String, CmDataType, Int32, IntPtr) -> CmErr` | 写属性 |
| `CmGetAudioEndpoint` | `(Guid& endptUid) -> CmErr` | 枚举端点 |
| `CmGetLicenseSettings` | `() -> CmErr` | 读许可证 |

枚举值：`CmDataType` None=0 / Guid=1 / Int32=2 / Float=3 / Byte=4 / **CmWString=5**；
`CmErr` CE_OK=0 / **CE_LicenseError=2**。
另有 `CmDevite.CmInit(Int32 vid)`、`CmHidra.CmInit()`、`CmResoDots.CmCalculateEQCurve(Int32, IntPtr, IntPtr)`、
`FirmwareUpdateSDK.CmFirmwareUpdateInit/Deinit`。

**ctypes 实测结论**：预加载 `cmhidra/cmdevite/cmresodots` 后 `CmXearInit -> 0` 成功，
`CmGetAudioEndpoint -> rc=0 type=1(Guid) len=4`；但 **`CmGetProperty` 一律返回 rc=2 = CE_LicenseError**，
`CmGetLicenseSettings` 返回 len=0（无可用许可证）。→ 无许可证，SDK 属性总线不可用，属硬阻塞。

## 9. 活合约面：C:\ProgramData\SOMIC\DAILING（已验证可写）

厂商程序与 APO 之间存在一个**文件合约面**，绕过 SDK 许可证直接读写：

| 文件 | 内容 |
|---|---|
| `Profiles.json` | Default/FPS/MOBA/MMORPG 四档，每档 54 项播放 + 24 项录音参数（含 `EqBnad1..10`、`Equalizer10Bands`） |
| `EffectStatus\EffectStatus_*.json` | 当前设备**已生效**的效果属性 `Properties`（耳机端点 + 麦克风端点） |
| `Settings.json` | `CurrentProfileName`（当前档位） |

**写入实测**：`vs.set_props()` 写 `EqBnad1..10` + `Equalizer10Bands` 到 EffectStatus 与指定档位，
8 秒内厂商程序未回滚、值稳定保留；写入前自动备份到 `app\data\vendor_backup\`。
**恢复实测**：从备份回拷后 `Profiles.json` sha256 `2094d227…`、EffectStatus sha256 `812a393c…` 与基线逐字节一致。

**注意**：厂商程序运行时（`DAILING Audio Center` / `dailing_hub` 在后台）会接管 `Settings.json`，
把 `CurrentProfileName` 改回 `Current`。本应用只写 `Profiles.json` / `EffectStatus`，不写 `Settings.json` 档位切换。

**双向同步**：`POST /api/vendor/eq_sync` 支持 `to=vendor`（当前 APO EQ → EqBnad）与 `to=apo`
（厂商档位 EqBnad → APO EQ）。单位换算沿用 APO 当前 `raw_unit`（实测 100 倍刻度），避免单位错配。
APO 写操作（`/api/eq`、`/api/gain`）需管理员权限，非管理员下 APO 返回 `{"error":5,"instances":[]}`。

## 10. 效果模块映射层（15 个 rewrite 模块 → 厂商存储键）

在 `server.py` 建立 `MODULE_SPEC`：每个 rewrite 模块声明 `scope`（playback / capture）与控件
（键名、类型、范围），由 `/api/modules` 返回规格 + 当前生效值，`/api/module` 按模块写入。

| 模块 | scope | 键 |
|---|---|---|
| vss 7.1 虚拟音箱位移 | playback | `SpeakerShifter`、`{LF,RF,LS,RS,LB,RB,C,LFE}_ANGLE` |
| environment 环境仿真 | playback | `EnvironmentEffects`、`_Mode`(0-27)、`_Room` |
| surround_headphone Xear 7.1 环绕 | playback | `XearSurroundHeadphone`、`_Mode`、`_Room` |
| smart_volume 智能音量 | playback | `XearSmartVolume`、`_Level`、`_Mode` |
| voice_clarity 人声清晰化 | playback | `XearVoiceClarity`、`_Level`、`_NSLevel` |
| audio_brilliant 音频明亮化 | playback | `XearAudioBrilliant`、`_Level` |
| dynamic_bass 动态低频 | playback | `XearDynamicBass`、`_Level`、`_Freq` |
| miceq 麦克风均衡器 | capture | `Equalizer10Bands`、`EqBnad1..10` |
| noise_reduction 麦克风降噪 | capture | `NoiseReduction`、`_Level` |
| hd_noise_reduction HD 降噪 | capture | `HDNoiseReduction` |
| recording_effect 录音特效 | capture | `Compressor`、`NoiseGate`、`LDR` |
| singfx_echo 回音 | capture | `XearSingFX_Echo`、`_Level` |
| singfx_keyshifting 音阶 | capture | `XearSingFX_KeyShifting`、`_Level` |
| singfx_vocalfading 原音消除 | capture | `XearSingFX_VocalFading`、`_Level` |
| xear_magic_voice 魔幻音效 | capture | `XearSingFX_MagicVoice`、`_Mode` |

**端点隔离（实测）**：`scope=playback` 只写 `EffectStatus_*_Headphone.json` 与档位 `PlaybackProperties`；
`scope=capture` 只写 `EffectStatus_*_Microphone.json` 与 `CaptureProperties`。
早期版本把 playback 键同时写进麦克风端点，已修正并复测（麦克风 `EqBnad3=4` 时播放侧保持 `-6`）。

**免管理员生效**：`/api/preset` 应用厂商档位时，除尝试写 APO 外，同步把 `EqBnad1..10` +
`Equalizer10Bands` 写入 SOMIC 存储 → 厂商 APO 读取同一合约面，非管理员也能听到变化（实测 FPS 档写入后
EffectStatus 回读 EqBnad 全段与 `DefaultProfiles.json` 一致）。

**范围标注**：证到的写实测值（角度 ±180、智能音量 0-100、环境预设 0-27 等），未证到的按保守刻度并在
UI 标"未证"；不编造厂商真实上下限。

## 11. APO 直写实测（管理员）与 CLI 参数约束

用 `Start-Process -Verb RunAs` 提权跑 `work\admin_verify.py`，结果（`work\admin_verify.json`）：

| 操作 | 调用 | 结果 |
|---|---|---|
| 读状态 | `spectral_apo_runtime status` | `settings=232619282`、`eq.enabled=true`、`bands=[0,0,1,0,0,0,0,0,-1,0]`、`raw_unit=100` |
| 写增益 | `set` + `strength10=1200` | `ok=true`，回读 `gain=120.0`（**75 → 120 实测生效**） |
| 恢复增益 | `set` + `strength10=1000` | `ok=true`，回读 `gain=100.0` |
| 写 EQ（浮点） | `eq 1 0.0 100.0 …` | **`rc=2` 失败**，stderr 空 |
| 写 EQ（整数） | `eq 1 0 100 200 100 0 0 0 0 -100 0` | `rc=0`，`{"error":0,"eq_revision":26}` |

**关键结论**：`spectral_apo_runtime.exe eq` **只接受整数参数**，浮点会被 usage 校验拒绝（`rc=2`）。
早期 `/api/eq` 传入 `round(x*u, 2)` 的浮点值，因此恒失败。修复：`cli()` 把整数值浮点转 int，
`/api/eq`、`/api/preset`、`vendor_eq_to_apo()` 全部输出整数。

CLI 权威用法（`--help` 实测）：

```text
spectral_apo_runtime models | init | status | set PACKED
                   | drc ENABLED MODE(0..4)
                   | eq ENABLED BAND1 ... BAND10 [HZ1 ... HZ10]
```

`eq` 返回 `{"error":0,"eq_revision":N}`，每次写入 revision 递增，可用于确认实际落盘。
测试后已用整数调用把 EQ 恢复为原始 `[0,0,100,0,0,0,0,0,-100,0]`（即归一化 `[0,0,1,0,0,0,0,0,-1,0]`），
`gain=75.0`、`bypass=true`、`settings=232619282` 与测试前一致。

## 12. LED 灯效色表（只读预览，不含 HID 下发）

`app/data/vendor/LEDColorArrayConfig.json` 只有一个键 `ColorArray`，共 **128 项** `#rrggbb`，
是从 `#c80a00` 起按色相匀速插值的 RGB 环（红→黄→绿→青→蓝→紫→品红→红）。
`app/data/vendor/Settings.json` 记录 `LEDControlDevice_VID = "3654"`（0x0E46）。

模式枚举来自 features.json 的 led 模块：`0 长亮 / 1 循环变色 / 2 呼吸 / 3 心跳`。

**边界**：实际下发走厂商 HID 报文（`ledKeys`、`LedMode`、`DwellTime`、`Speed`、`CmGetLedColorLerp`），
本应用不持有该报文协议，因此 `GET /api/led` 只做**只读预览**：`available` / `colors[128]` /
`vid` / `modes`，UI 明确标注「只读 · 实际下发需厂商 HID 报文」。

**实测**：`available=True count=128 vid=3654 modes=4`；色表末 4 项在厂商配置里本身就是
`#c80000`（数据如此，不是渲染重复）；UI 128 格 hover 显示 `索引 N · #rrggbb`。

## 13. 控制面扩展（v0.2.0，全部实测）

### 13.1 厂商存储键补全（16 键 → 6 个模块）

对 `Profiles.json` 的 54 播放键 / 24 录音键与 `MODULE_SPEC` 做集合差，剩下的 16 键已全部接入：

| 模块 | 键 | 实测 |
|---|---|---|
| 7.1 虚拟音箱位移 | `LF/RF/LS/RS/LB/RB/C/LFE_DIST` 8 键 | 写入回读全为 `-4`，17 键规格 |
| 环绕扩增 | `SurroundMax` | 写入 `0`，回读一致 |
| AI 降噪（播放） | `AINoiseReduction`、`_Level` | 写入 `0/0`，回读一致 |
| AI 降噪（录音） | `AINoiseReduction`、`_Level` | 写入 `1/1` 后麦克风 `Properties` 命中，耳机侧保持 `{}` |
| 3D 头追 | `HeadTracking`、`HeadTracking_Reverb` | 写入 `0/0`，回读一致 |
| 魔幻音效 | `AIMagicVoice` | 写入 `0`，回读一致 |

`MODULE_SPEC` 现为 **19 模块 / 67 键**。端点隔离复测：`ai_nr_capture` 写入后
`EffectStatus_*_Headphone.json` 的 `Properties` 仍为 `{}`，`*_Microphone.json` 为
`{"AINoiseReduction":1,"AINoiseReduction_Level":1}`。

### 13.2 Windows Core Audio 端点控制

`app/winendpoint.py` 纯 ctypes 实现，无第三方库：

- 枚举：`IMMDeviceEnumerator::EnumAudioEndpoints(eRender, 0xF)`，含 active/disabled/notpresent/unplugged。
- 默认：`IPolicyConfig::SetDefaultEndpoint`（CLSID `870AF99C-171D-4F9E-AF0D-E63DF40C2BC9`，vtable 10），一次写 Console/Multimedia/Communications 三角色。
- 音量/静音：`IAudioEndpointVolume::SetMasterVolumeLevelScalar` / `SetMute`（返回 `S_FALSE=1` 视为成功）。
- 启用/禁用：写 `HKLM\...\MMDevices\Audio\Render\{guid}\DeviceState`（1 / `0x10000001`），需管理员，可选重启 `AudioEndpointBuilder` + `Audiosrv`。

实测：18 个端点；默认 `耳机 (DaiLing G3)`；重复设默认返回三角色 `hr=0`；音量写回 `56.0%`、静音 `false` 不变。

### 13.3 自定义配置档

快照 `PlaybackProperties` + `CaptureProperties` 全量键值 + 当前增益/DRC/EQ，写入
`app/data/user_profiles/<name>.json`（不入库）。实测保存返回 `54 / 24` 键，列表、导出、导入、
应用、删除全通；应用时 APO 三步因非管理员返回 `ok=false`，厂商存储两步 `ok=true`，接口如实分步返回。

### 13.4 串联游戏自动切换

`app/data/autoswitch.json` 保存 `{enabled, rules:[{exe,preset}]}`，后台线程每 3 秒取前台进程名匹配，
命中变化时调用与 `/api/preset` 相同的 `apply_preset()`。不改厂商 `AutoSwitches.json`（该文件仍为 `[]`）。

实测：保存 `definitely-not-running.exe → 均衡` 后 `GET /api/autoswitch` 回读一致；关闭并清空规则后
配置文件为 `{"enabled": false, "rules": []}`。

### 13.5 固件更新边界

官网接口只返回驱动安装包清单（`driverName/driverVersion/downloadUrl/fileSize`），没有固件字段；
HUB `app.so` 全库 `firmware` 仅 1 处字符串，无固件接口 URL；`CmFirmwareUpdateSDK.dll`（603,304 B）
只导出 HID 原语（`CmSetFeatureReport` / `CmWrite` / `CmRegisterEvent`）。

因此 `/api/firmware` 只做检测，`/api/firmware/inspect` 做文件校验：实测 2,131 B 测试文件返回
`sha256=ee458645a40cc54f…`，四要素 `ProjectID=CMA196 / ModelName=DaiLing-G3 / FirmwareVersion=1.0.7 / FirmwareType=APP` 全命中。
刷写仍由官方 HUB 完成，本应用不发 HID 烧写报文。

### 13.6 EQ 预设（保存 / 应用 / 删除）

`app/data/eq_presets.json` 保存 `{name, bands[10], enabled, saved_at}`，同名保存覆盖，删除直接移除本机条目。

| 路由 | 行为 |
|---|---|
| `GET /api/eqpreset` | 列出预设，按保存时间倒序 |
| `POST /api/eqpreset/save` | 10 段曲线夹到 ±6 dB，名称限 32 字符 |
| `POST /api/eqpreset/apply` | 先写 APO `eq`；同时把 `EqBnad1..10` + `Equalizer10Bands` 写入厂商存储（免管理员也生效） |
| `POST /api/eqpreset/delete` | 删除条目 |

实测：保存 `脚步增强 [0,0,1,2,2,1,0,-1,-1,0]` → 同名再存 `overwrite=true` 且 count 仍为 1；
非管理员应用返回 `apo_ok=false / vendor_synced=true`，`EffectStatus_*_Headphone.json` 的 `EqBnad3..9` 命中
`1,2,2,1,0,-1,-1`、`ceffaroz=1`；测试后四文件回拷，哈希回到 `2094d227 / 812a393c`。

### 13.7 原厂 EQ / HUB 功能矩阵 / 装置信息（第 10 轮）

- `GET /api/eqvendor` 读 `app/data/vendor/EQ2Preset.json` 的 12 组 10 段增益（±14 dB），`POST /api/eqvendor/apply {"index":1}` 夹到 APO ±6 dB 并把 `EqBnad1..10` + 开关写厂商存储；非管理员时 `apo_ok=false / vendor_synced=true`，如实返回。实测 index=1 与 index=0 后回拷 `EffectStatus_*_Headphone.json`，四哈希与基线一致。
- `GET /api/hub` 给出新版 HUB 的 5 项能力：`ai_eq / anc / asr_tts / dongle_ota` 为 `hub_only`（有 `app.so`、`onnxruntime.dll`、`sherpa-onnx-c-api.dll`、`libdongle.dll` 证据），`spatial` 已用 VSS + 头追 + 环境仿真等价覆盖。UI 在「参数库」页展示，不伪造未实现能力。
- `GET /api/endpointlist` / `POST /api/endpointlist` 读写 `EndpointListOrder.json` / `EndpointListShow.json`（写前备份至 `app/data/vendor_backup/`），第 11 轮已接入前端显隐/排序面板。
- `GET /api/deviceinfo` 从 `HKLM\SYSTEM\CurrentControlSet\Enum\USB\VID_3654&PID_4255` 的 HardwareID `REV_0100` 读出 USB 固件版本 `1.00`；`GET /api/endpoint` 新增 `channels / channel_volumes / balance / peak / mix / supported_formats`；`POST /api/endpoint/balance` 用 `IAudioEndpointVolume::SetChannelVolumeLevelScalar`；`GET /api/endpoint/meter` 用 `IAudioMeterInformation::GetPeakValue`。
- 实测默认端点 `耳机 (DaiLing G3)`：`2 ch`、混合格式 `8 ch / 32 bit / 48000 Hz`，支持 `2 ch 16/24/32 bit 48000 Hz`；平衡写 `-20` → 左右 `56.0 / 44.8`，峰值表回读 `balance=-11`，还原 `0` → `56.0 / 56.0`、`balance=0`。

### 13.8 REA 逆向与 G3 HID 只读探测（智能体协作）

- `morluto/rea` 在本机已实跑：`rea-agents@7.1.0` 自带 `dist/` 与运行时依赖，用 `node v24.22.3` 执行 `scripts/rea.mjs`；已有 `GHIDRA_INSTALL_DIR`（Ghidra 12.2 原生反编译器）与 JDK 25，`doctor --provider ghidra` 全绿，`decompile cmdevite.dll --procedure CmInit` 返回真实 C 伪代码与 Rust 源路径 `api_impl.rs`。Windows 上 Ghidra 为只读 P0；.NET 主程序静态读出 71 个 P/Invoke，C# 反编译需 ILSpy self-contained 包。报告：`work/agents/rea-assessment.md`。
- `work/agents/hid_probe.py` 纯 ctypes 只读（`GENERIC_READ` / `ReadFile` 超时 / `HidD_GetFeature`，10/10 自检通过），枚举 28 个 HID 接口，命中 3 个 `VID_3654&PID_4255&MI_03` 集合：COL01 Consumer rid=1（16 键位）、COL02 供应商 rid=2（64 B 入/出）、COL03 参数 rid=237/253（32 B，含 GET_FEATURE）。24 s 输入监听 0 帧；唯一有效只读 Feature 为 COL03 rid=237：`ED 04 02 00 00 01 00 ...`（32 B）。单次快照无法确证电量/插孔/按键语义，需用户实际按键/插拔时再次只读对比。报告：`work/agents/hid-probe.md`。

### 13.9 端点列表 UI 与音频会话边界（第 11 轮）

- `app/web/index.html` 在「设备」页接入 `GET/POST /api/endpointlist`：5 条 `Device00..04` 显隐开关 + 顺序输入框 + 保存（后端写前备份至 `app/data/vendor_backup/endpointlist-*`）。实测翻转/还原 `EndpointListShow.json` 一条记录回读一致，最终按字节回拷基线（`d652b0bd / e1a1fe7a`）。
- `IAudioSessionManager2` / `IAudioSessionEnumerator` 按本机 Windows 11 22631 实测：`IMMDeviceEnumerator` 枚举到 3 个 active 渲染端点，但 `GetSessionEnumerator` 返回的枚举器 `GetCount=0`、`GetSession(0)=0x80004003 E_POINTER`，且多个 vtable 索引行为与 SDK 预期不一致（0x0000000100000007 访问冲突）。为避免崩溃，`GET /api/session` 返回 `{"ok":true,"sessions":[]}`，`POST /api/session` 返回 400 + 原因，不伪造应用级会话控制。

### 13.10 第 12 轮：智能体规格落地

- `/api/vendor/prop`、`/api/vendor/profile` 已接入「参数库 → 厂商参数直写」高级面板：读取 `GET /api/vendor` 的 `profiles[].playback/capture` + `effect_status`，单键整数写入需二次确认，写前由 `vendorstore.set_props` 自动备份；常规参数仍走 `/api/module` 白名单（见 `work/agents/vendor-panel-spec.md`）。
- `app/data/i18n.json`（运行时生成，不入库）从 `D:\DAILING\UI\Resources\Language` 提取 18 语言 × 357 键；`GET /api/i18n` 以 `zh-CN` 兜底合并当前语言，`POST /api/i18n/set` 校验 18 语言白名单并写 `app/data/i18n_state.json`。顶栏语言选择器热切换导航与页面标题（见 `work/agents/i18n-spec.md`）。
- `src-tauri/tauri.conf.json` 补齐 `winendpoint.py`、`run.bat`、`run-as-admin.bat`、`data/vendor/*`、`data/i18n.json`、`docs/features.json`，移除会把备份/运行时文件打进包的 `data/**/*`；`src-tauri/README.md` 补齐 VS Build Tools / Tauri CLI / WiX v3 与脱离外部 Python 的两种方案（见 `work/agents/tauri-packaging.md`）。
- 端点热插拔通知方案已出规格（`work/agents/endpoint-notify-spec.md`）：常驻 COM STA 线程 + 8 槽 `IMMNotificationClient` vtable + `/api/endpoint/events` 长轮询；本轮尚未编码。

### 13.11 端点变更事件（第 13 轮）

- 实测原生 `IMMNotificationClient` 8 槽 vtable：注册槽修正为 `IMMDeviceEnumerator` vtable **6/7**（规格文档的 8/9 有误）后，注册返回 `S_OK`；但通知回调一注册，并发调用 `winendpoint.list_endpoints()`（STA 枚举 + `IAudioEndpointVolume::QueryInterface`）即出现 `Windows fatal exception: access violation`，MTA/STA、串行锁、先注销等多种组合均复现。
- 改为**只读轻量签名探测**：`app/endpoint_notify.py` 每 2 秒只枚举设备 ID / `DeviceState` / 3 个默认角色，不触碰音量或混音 COM 接口；与 `winendpoint.list_endpoints()` 共用 `_enum_lock` 串行化。签名变化递增 `_version`，唤醒 `GET /api/endpoint/events?since=&wait=` 长轮询；前端 `watchEndpointEvents()` 按版本号去重、`queueEndpointRefresh()` 200 ms 防抖并联用 `epBusy` 单飞，同时保留 20 秒兜底轮询。
- 实测服务重启后连续交替调用 `/api/endpoint` 与 `/api/endpoint/events?since=0&wait=1` 各 4 次均 200；`/api/endpoint` 0.17–0.19 s、5639 B，`/api/endpoint/events` 1.00 s、61 B `{"ok": true, "version": 0, "changed": false, "enabled": true}`；`python work\_ast.py` → `AST_OK`。厂商存储 7 文件 SHA-256 前 12 位与 `round10_before` 全等。
- `winendpoint.list_endpoints()` 额外用 `_enum_lock` 与探测串行化，并先读 `_state(dev)` 再取 `_volume(dev)`：已拔出/未插入端点缺少 `IAudioEndpointVolume` 时不继续后续 COM 查询。

### 13.12 18 语言生成脚本与页面文案（第 14 轮）

- `scripts/gen_i18n.py` 递归解析 `D:\DAILING\UI\Resources\Language` 的 18 语言 × 33 XAML，生成 `app/data/i18n.json`：厂商 357 键/语言 + 本应用 373 个 `ui.*` 键（导航、页面 h1/h2、静态说明、表头、占位符、按钮、状态、提示与确认文案），`en-US`/`ja-JP` 逐条翻译，`EN_VENDOR_FIX` 补全 12 条厂商 `en-US` 中文残留（24→17 条同串），其余语言回退英文，并保留 `LanguageDisplayName.json` 的语言显示名；实测 `GEN_I18N_OK locales=18 vendor_keys=357..357 ui_keys=373 bytes=744518`。
- `api_i18n()` 合并顺序改为 `zh-CN` 兜底 → 当前语言厂商键 → `ui.zh-CN` → `ui.<当前语言>`，消除原先 `ui.*` 恒为中文覆盖英文的问题；`GET /api/i18n` 现返回 405 键。实测 `en-US` 导航 `Overview / Enhancement / Equalizer / Devices / Profiles / Parameter Catalog / About`、`ja-JP` `概要 / イコライザー / デバイス`、`zh-CN` `概览 / 均衡器 / 端点控制`，切回 `zh-CN` 后厂商存储 7 文件哈希仍与基线全等。
- `index.html` 234 个 `data-i18n*` 静态绑定与 327 个 `ui.*` 键（4 段业务脚本中的 `t()` 动态文案）在 18 种语言下缺失计数均为 0；`i18n:change` 触发纯渲染函数重绘，保留原有 API 调用与 BOSE 风格 token，`work/check_js.py` / `work/audit_style.py` 均通过。
- `src-tauri/tauri.conf.json` resources 补齐 `../app/endpoint_notify.py` 与 `../scripts/gen_i18n.py`。
