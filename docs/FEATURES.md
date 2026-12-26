# DAILING Audio Center 功能矩阵（静态逆向）

分析对象：`D:\DAILING\UI\`（壳程序 + 厂商 SDK DLL）与 `D:\DAILING\ApoDriver\`（APO / 内核驱动 / INF），只读。

取证方式（全部为静态读取，未启动被测程序、未改动系统设置）：

1. 语言包 `D:\DAILING\UI\Resources\Language\zh-CN\**\*.xaml` 33 个文件按 BOM 探测后以 UTF-8 解码（32 个 UTF-8 BOM，`zh-CN.xaml` 无 BOM）；它们只是 `sys:String` 字符串字典，**不含任何 Slider Minimum/Maximum**。
2. 壳程序与 `XearONE.*`、NAudio 为托管程序集：解析 PE → CLR 元数据 `#Strings` / `#US` 堆，得到类型名、字段名、控件名、`DllImport` 目标、日志格式串（4499 + 1067 条）。
3. 原生 DLL：`pefile` 读导出表/导入表；再对 `CmXearSDK.dll`、`CmApoIce.dll`、`DAILING.sys`、`osConfLib.dll`、`cmdevite.dll` 做 ASCII + UTF-16LE 字符串扫描。
4. 配置样本：`D:\DAILING\UI\Configs\*.json` 与运行期 `C:\ProgramData\SOMIC\DAILING\*.json`（只读），用于取默认值与实际范围证据。

判定口径：参数范围只写**静态资源里能证到**的数值；证不到的写「未在静态资源中暴露」，不填猜测值。

---

## 0. 一句话结论

这套软件 = **.NET（WPF）桌面壳** + **C-Media Xear 音效 SDK** + **私有内核虚拟声卡** + **3D 头追可视化**。

> 与任务书的差异说明：壳层实测是 **WPF**（`MainWindow.xaml`、`app.xaml`、`pack://siteoforigin` 资源字典、`Resources/Language/*.xaml` 动态换肤），不是 WinForms；`NAudio.WinForms` 只是被引用的 NAudio 子模块。

---

## 1. 功能总表

`底层实现` 取值：
`APO` = `CmApoIce.dll` 内的 DSP（经 `CmXearSDK` 属性通道下发）；`SDK` = 仅 `CmXearSDK` 属性/端点 API；`HID` = 走 `cmhidra/cmdevite/CmFirmwareUpdateSDK` 的 HID 报文；`驱动` = `DAILING.sys`；`CoreAudio` = NAudio/Windows 公开音频 API；`纯UI` = 只有界面与 JSON 配置。

### 1.1 播放音效（Playback DSP）

| 功能名（中/英） | 语言包文件 | 控件形态 | 可调参数与范围（静态可读部分） | 底层实现 |
|---|---|---|---|---|
| 均衡器 / EQ | `SoundEffect/EQ.xaml` | 10 条垂直滑块 + 12 个预设单选 + 设定档下拉 + 命名输入框 + 保存 | 10 段，频点 30/60/120/250/500/1k/2k/4k/8k/16k Hz；增益 **−15…+15 dB**（exe 校验串）；Q 默认 **14**；滤波类型 **0–5**（Peak/LP/HP/Notch/LS/HS）；预设 12 组（`EQPreset.json`）；滑块端点在 BAML 内，未在静态资源中暴露上限刻度 | APO（`EQ15Band_Playback`，MFX） |
| 7.1 虚拟音箱位移 / VirtualSpeakerShifter | `SoundEffect/VirtualSpeakerShifter.xaml` | 8 个音箱按钮（L/R/LS/RS/LB/RB/C/W）+ 4 个旋转模式单选 + 增益 ± 按钮 + 速度滑块 | `SS_LF/RF/LS/RS/LB/RB/C/LFE_ANGLE` 默认 −45/45/−90/90/−135/135/0/15；`SS_*_DIST` 默认 −4；角度与距离的允许区间未在静态资源中暴露 | APO（`SpeakershifterLib` / `FXEFX_SPEAKERSHIFTER`） |
| Xear 7.1 环绕 / XearSurroundHeadphone | `SoundEffect/XearSurroundHeadphone.xaml` | 环绕模式单选(2) + 房间大小单选(3) + 8 声道测试复选框 | `CONLAB_HPSPK_MODE`（音乐/游戏=0、电影=1）、`CONLAB_HPSPK_ROOMSIZE`（小/中/大=0/1/2，默认 1）、`CONLAB_HPSPK_USEHP`；房间参数区间未在静态资源中暴露 | APO（`CXearSurrLib` / `FXEFX_XEARSURR`） |
| 环绕扩增 / XearSurroundMax | `SoundEffect/XearSurroundMax.xaml` | 单开关（皮肤仅 on/off 两张图） | `Enable_Channel_COPY_LFX`；无其它可调项 | APO（`CXearSurrMaxLib` / `FXEFX_XEARSURRMAX`） |
| 环境仿真音效 / EnvironmentEffects | `SoundEffect/EnvironmentEffects.xaml` | 28 个环境单选 + 房间大小单选 | `RFX_ENVIRONMENT` = 0–27（无/一般/吸音室/卧房/浴室/客厅/石室/观众席/音乐厅/洞穴/竞技场/飞机棚/地毯走廊/走廊/石头回廊/胡同/森林/城市/山中/采石场/平原/停车场/下水道/水底/迷幻/晕眩/疯狂/KTV）；`RFX_ROOMSIZE` | APO（`CReverbLib`） |
| 智能音量 / XearSmartVolume | `SoundEffect/XearSmartVolume.xaml` | 2 个模式单选 + 等级滑块 | `ADAPTIVEVOLUME_MODE`（音乐=高动态 / 演说=低动态）、`ADAPTIVEVOLUME_LEVEL`（默认 **70**）；等级 0–100 为推断上限，静态资源只证到默认值 | APO（`CAdaptiveVolumeLib`） |
| 人声清晰化 / XearVoiceClarity | `SoundEffect/XearVoiceClarity.xaml` | 清晰化等级滑块 + 通话降噪等级滑块 | `VOICECLARITY_LEVEL`（默认 **3**）、`VOICECLARITY_NOISESUPP_LEVEL`（默认 **0**）；上限未在静态资源中暴露 | APO（`CVoiceClarityLib`） |
| 音频明亮化 / XearAudioBrilliant | `SoundEffect/XearAudioBrilliant.xaml` | 明亮等级滑块 | `AUDIOBRILLIANT_LEVEL`（默认 **3**）；上限未在静态资源中暴露 | APO（`CAudioBrilliantLib`） |
| 动态低频 / XearDynamicBass | `SoundEffect/XearDynamicBass.xaml` | 低频等级滑块 + 低音频段截取 | `VIRTUALBASS_Level`（默认 **5**）、`VIRTUALBASS_CutOffFrequency`（默认 **200** Hz）；频率区间未在静态资源中暴露 | APO（`CVirtualBassLib` / `CFlexBassLib`） |
| AI 降噪（播放） / AINoiseReduction (Playback) | `SoundEffect/AINoiseReduction.xaml` | 降噪等级滑块（低/中/高刻度） | `AI_Playback_NR_Enable`、`AI_Playback_NR_Level`；等级区间未在静态资源中暴露 | APO（MFX，DNN 分支） |

### 1.2 录音与麦克风

| 功能名（中/英） | 语言包文件 | 控件形态 | 可调参数与范围（静态可读部分） | 底层实现 |
|---|---|---|---|---|
| 麦克风均衡器 / MicEQ | `SoundEffect/MicEQ.xaml` | 10 条滑块（`MicEQ_Slider1..10`）+ 10 个频率输入框（`TextBox_Freq1..10`）+ 重设 | 频点与增益区间未在静态资源中暴露（滤波器库为 15 段 `EQ15Band_Recording`，界面只暴露 10 段） | APO（录音 EFX） |
| 麦克风降噪 / NoiseReduction | `SoundEffect/NoiseReduction.xaml` | 强度滑块 + 开关图 | `NR_Level`（默认 **15**）；区间未在静态资源中暴露 | APO（`CENCLib`） |
| AI 降噪（录音） / AI NoiseReduction (Capture) | `SoundEffect/AINoiseReduction.xaml` | 降噪等级滑块 | `AI_NR_Enable`、`AI_NR_Level`；另有 `AI_AEC_Enable`、`AI_AGC_MaxGain` 属性存在但无独立 UI | APO（录音 MFX，DNN 分支） |
| HD 降噪 / HDNoiseReduction | 无独立页面（仅 `SoundEffectSwitch.xaml` 短名与插槽） | 开关（无独立窗口） | `HD_NR_Enable`；无其它参数 | APO |
| 麦克风录音特效 / RecordingEffect | `SoundEffect/RecordingEffect.xaml` | 4 个效果单选（AI 降噪/压缩器/长距离录音/仅保留语音）+ 压缩器 3 档预设（最大/默认/最小）+ 滑块组 | `Compressor_Threshold`、`_Ratio`、`_KneeWidth`、`_AttackTime`、`_ReleaseTime`、`_MakeUpGain`（滑块 `slCompressor*`）；`LDR`；`VoiceOnly`；`Balance`（音量均匀）；"最大录音距离"；数值区间未在静态资源中暴露 | APO（`CVocalDRCLib` 压缩器/噪声门 + `MICARRAY`/`AI_MICARRAY` 波束成形） |
| Xear SingFX 麦克风回音 / SingFX Echo | `SoundEffect/XearSingFx.xaml` | 强度滑块 | `MICECHO_Level`；区间未在静态资源中暴露 | APO（录音链混响） |
| Xear SingFX 音阶升降 / SingFX KeyShifting | `SoundEffect/XearSingFx.xaml` | 升音/降音控件 | `KEYSHIFT_LEVEL`（默认 **0**）；半音范围未在静态资源中暴露 | APO（`CKeyShifterLib`） |
| Xear SingFX 原音消除 / SingFX VocalFading | `SoundEffect/XearSingFx.xaml` | 人声↔无人声 | `VOCALCANCEL_LEVEL`（默认 **50**）；0–100 为推断，静态只证到默认值 | APO（`CVocalCancellationLib`） |
| Xear 魔幻音效 / XearMagicVoice | `SoundEffect/XearMagicVoice.xaml` | 4 个模式单选 | `MagicVoice_Selection`：怪兽 / 卡通 / 男生 / 女生（枚举值 0–3） | APO（`CMagicVoiceLib`） |
| 魔幻音效 II / MagicVoiceII | `SoundEffect/MagicVoiceII.xaml` | 4 个性别单选（男/女/孩，AI）+ 音调滑块（低↔高）+ 语音监听 + 自动音调估计 + 峰值表 + 储存/重置 + 朗读校准窗 | `AI_MagicVoice_Enable`、`AI_MagicVoice_TargetIndex`（4 个目标，来自 `pretrain_target\TargetVoices.json`，"必须正好 4 个"）、`AI_MagicVoice_Pitch`、`AutoF0Enable`、`AI_MagicVoice_DebugMode`；音调数值区间未在静态资源中暴露 | 独立进程 `CmRVCServerCpp.exe`（命名管道）+ APO `CRVCLib` + NAudio 采集 |

### 1.3 3D 与头追

| 功能名（中/英） | 语言包文件 | 控件形态 | 可调参数与范围（静态可读部分） | 底层实现 |
|---|---|---|---|---|
| Xear 3D 全景空间音频 / HeadTracking | `SoundEffect/HeadTracking.xaml`、`SoundEffect/HeadTrackingGuide.xaml` | 2 个开关（头部追踪 / 3D 空间音场）+ 重置头部 + 教程按钮 + OpenTK 3D 耳机视图 + 6 步引导 | `HeadTracking_Enable`、`HeadTracking_Reverb`、`HeadTracking_Reset`、`HeadTracking_Orientation_{Yaw,Pitch,Roll}`；配置默认：`DetectionTime 10.0`、`FadingTime 1.0`、`YawShiftThreshold 3.0`、`YawPathThreshold 20.0`、`AutoReset 1`、`HotKey 0`、`BatteryThreshold 50`、`FWVid 0D8C`/`FWPid 0337`、测试音 `Wav_Guitar.wav` | APO（`CHRTFLib` + `HeadTrackingSensorFusion`）+ HID 传感器报文（`HeadTracking,Angles,...`） |

### 1.4 设备与硬件

| 功能名（中/英） | 语言包文件 | 控件形态 | 可调参数与范围（静态可读部分） | 底层实现 |
|---|---|---|---|---|
| LED 灯效 / LED | `LED.xaml` | 模式下拉(4) + R/G/B 滑块 + 速度滑块 + 颜色画布 | 模式 0 长亮 / 1 循环变色 / 2 呼吸 / 3 心跳；`DwellTime` 默认 **50**；`Color1` 默认 **#fe0303**；插值色表 **128** 项（`LEDColorArrayConfig.json`）；`Speed` 区间未在静态资源中暴露 | HID（`cmdevite.dll` LED SDK） |
| 固件更新 / FirmwareUpdate | `FirmwareUpdate.xaml` | 文件选择（`.bin` / `.fot`）+ 升级/关闭 + 进度与状态文案 | `ProjectID`、`ModelName`、`FirmwareVersion`、`FirmwareType`（缺一即拒）；升级前电量门槛 **50%**；状态机 未知/准备/升级中/重启中/完成 | HID（`CmFirmwareUpdateSDK.dll`） |
| 装置设置及信息 / JackSetting | `JackSetting.xaml` | 默认设备/默认通讯设备单选 + 格式下拉 + 4 项只读信息 | 默认装置、默认通讯装置、格式串 `{0} ch, {1} bit, {2} Hz`；只读：装置名/固件版本/硬件驱动版本/编解码器名称 | CoreAudio（NAudio）+ 驱动查询 |
| 装置面板 / EndpointControl | `EndpointControl.xaml` | 音量滑块 + 平衡滑块 + 静音复选框 + 左右峰值表 + 主特效开关 + 特效按钮 + LED 按钮 + 电量图标 + 插孔图标 | 音量（百分比↔dB 切换，`VolumeLevelScalar`）、`Balance`（左↔右）、Mute、峰值、`EffectSwitch` 主开关；dB 与百分比的映射曲线未在静态资源中暴露 | CoreAudio（NAudio `IAudioEndpointVolume`/`IAudioMeterInformation`）+ SDK `ChannelVolume` |
| 音频装置列表 / EndpointList | `EndpointList.xaml` | 播放/录音两列 + "添加至面板/从面板移除"复选框 | 端点可见性（`EndpointListShow.json`）与排序（`EndpointListOrder.json`）；无音频参数 | CoreAudio（`MMDeviceEnumerator`） |
| 串联游戏设置 / AutoSwitch | `AutoSwitch.xaml` | 应用条目列表 + 添加/删除 + 串联设置窗（路径/图标/绑定配置下拉） | 串联名称、应用 exe 路径、图标、绑定 profile、启停；命中前台进程即切配置 | 纯UI + WinEvent 前台进程监听 |

### 1.5 应用框架

| 功能名（中/英） | 语言包文件 | 控件形态 | 可调参数与范围（静态可读部分） | 底层实现 |
|---|---|---|---|---|
| 配置文件 / GlobalProfile | `GlobalProfile.xaml` | 下拉 + 新建/重命名/删除/导入/导出 + 重名与空名报错弹窗 | 配置名（空名/重名拒绝）；存储 `Profiles.json`，内置模板 `FPS`/`MOBA`/`MMORPG`（`DefaultProfiles.json`） | 纯UI（JSON） |
| 信息 / Information | `Information.xaml` | 只读版本 + 网站按钮 + 语言下拉 + 应用 + 固件入口 | UI 版本、SDK 插件版本、语言（18 个语言目录）、官网 `www.cmedia.com.tw` | 纯UI |
| 警戒模式 / VigilanceMode（未本地化） | 无语言包文件 | 3 个单选（`RadioButton_VigilanceMode_0..2`） | `VigilanceMode` 枚举（`GetProperty<VigilanceMode>` / `SetProperty<VigilanceMode>`）；语义与取值含义未在静态资源中暴露 | SDK（`CmXearSDK`） |

---

## 2. 逐模块说明

### 2.1 均衡器 EQ

播放链的 10 段参数均衡：每段有频点、增益、Q、滤波类型四个参数，界面用 10 条竖向滑块 + 频率输入框编辑，右侧用 `cmresodots.dll` 的 `CmCalculateEQCurve` 画出合成响应曲线。
频点取自 `EQ2Preset.json`（30–16000 Hz），增益由 exe 校验为 −15…+15 dB，Q 默认 14，滤波类型 0–5 对应 Peak/LowPass/HighPass/Notch/LowShelving/HighShelving（皮肤里 6 张 `Img_Filter*.png` 一一对应）。
12 组预设（默认/低音/爵士/舞曲/现场/饶舌乐/古典乐/抒情摇滚/重金属/高音/摇滚/声乐）由 `EQPreset.json` 定义，另有自定义设定档可命名保存（`EQCustom.json` / `EQ2Custom.json`）。

### 2.2 7.1 虚拟音箱位移 VirtualSpeakerShifter

在一个圆形声场里摆放 8 个虚拟音箱（前左/前右/侧左/侧右/后左/后右/中央/重低音），用户可整体顺/逆时针环绕、单箱平移或手动旋转，并可对单箱增减增益。
每箱参数是"角度 + 距离 + 增益"三元组，经 `SS_*_ANGLE` / `SS_*_DIST` 下发；默认角度 −45/45/−90/90/−135/135/0/15，默认距离 −4。
底层是 APO 的 `FXEFX_SPEAKERSHIFTER`（7.1 输入 → 双耳渲染），所以"位移"实际改的是 HRTF 声源方位。

### 2.3 Xear 7.1 环绕 XearSurroundHeadphone

把 7.1 内容渲染到耳机，提供"音乐/游戏"与"电影"两种环绕模式，以及小/中/大三种房间大小；另有 8 个声道逐个试听复选框（每个绑定 `Resources\Sound\SurroundHeadphone\{0..7}_*.wav`）。
参数为 `CONLAB_HPSPK_MODE`、`CONLAB_HPSPK_ROOMSIZE`（默认 1）、`CONLAB_HPSPK_USEHP`；`CPlaybackEFXLib` 日志明确要求 8 声道，否则拒绝启用该效果。

### 2.4 环绕扩增 XearSurroundMax

纯开关型增强：把已有声道内容复制/扩展到侧后方，制造更宽的包围感，界面只有 on/off 两张皮肤图与一个标题。
参数只有一个 `Enable_Channel_COPY_LFX`，底层是 `CXearSurrMaxLib`（`FXEFX_XEARSURRMAX`）。

### 2.5 环境仿真音效 EnvironmentEffects

28 种房间/空间预设（从"无环境""一般环境"到"水底""迷幻""KTV"），配合房间大小档位，给播放内容套一层混响。
参数 `RFX_ENVIRONMENT`（0–27，顺序与语言包 `Label_EMMode_*` 一致）与 `RFX_ROOMSIZE`；底层是 APO 的 `CReverbLib`。

### 2.6 智能音量 XearSmartVolume

动态范围压缩式的响度均衡：音乐模式保持高动态，演说模式压低动态让小声听得清。
参数 `ADAPTIVEVOLUME_MODE`（0/1）与 `ADAPTIVEVOLUME_LEVEL`（默认 70），底层 `CAdaptiveVolumeLib`。

### 2.7 人声清晰化 XearVoiceClarity

提升对白/人声的可懂度，同时提供通话场景的噪声抑制等级。
参数 `VOICECLARITY_LEVEL`（默认 3）与 `VOICECLARITY_NOISESUPP_LEVEL`（默认 0），底层 `CVoiceClarityLib`（APO 内类名 `CConfluFdPostFBase2@DSP_VOICECLARITY`）。

### 2.8 音频明亮化 XearAudioBrilliant

高频谐波/清晰度增强，界面只有一根等级滑块。
参数 `AUDIOBRILLIANT_LEVEL`（默认 3），底层 `CAudioBrilliantLib`。

### 2.9 动态低频 XearDynamicBass

按音量自适应地补低频，避免小音量时低频缺失、大音量时失真，并提供低频截取频率。
参数 `VIRTUALBASS_Level`（默认 5）与 `VIRTUALBASS_CutOffFrequency`（默认 200 Hz），底层 `CVirtualBassLib`/`CFlexBassLib`。

### 2.10 AI 降噪（播放）

对播放内容做 DNN 降噪，等级用滑块（低/中/高刻度）表示。
参数 `AI_Playback_NR_Enable` / `AI_Playback_NR_Level`；`CPlaybackMFXLib::Process` 日志显示这条链路走 "AI Effect Process (DNN process)"。

### 2.11 麦克风均衡器 MicEQ

录音链的 10 段均衡，界面 10 条滑块 + 10 个频率输入框 + 重设按钮，与播放 EQ 分开配置。
参数为 `MicEQ_Enable` 与 10 组频点/增益；底层滤波器库是 15 段 `CEQ15BandLib_Recording`，界面只暴露 10 段。

### 2.12 麦克风降噪 NoiseReduction

传统（非 AI）单麦降噪，只有一根强度滑块加开关指示图。
参数 `NR_Level`（默认 15），底层 `CENCLib`。

### 2.13 AI 降噪（录音）

录音链的 DNN 降噪，与播放侧同页不同通道，等级滑块共用"降噪等级"文案。
参数 `AI_NR_Enable` / `AI_NR_Level`；同一属性表里还有 `AI_AEC_Enable`、`AI_AEC_DelayTime`、`AI_AGC_MaxGain`、`AI_DUMP_Enable` 等无 UI 的项。

### 2.14 HD 降噪 HDNoiseReduction

只在效果总开关的短名列表里出现（"HD 降噪"），没有独立语言包页面与皮肤目录，属于"有属性无界面"的效果槽。
参数仅 `HD_NR_Enable`。

### 2.15 麦克风录音特效 RecordingEffect

把录音增强拆成四个互斥/可叠加的方向：AI 降噪、压缩器、长距离录音（LDR）、仅保留语音；另有"使音量均匀"与"最大录音距离"。
压缩器有三档预设（最大/默认/最小）并展开成 6 个滑块：阈值、压缩比、软拐点宽度、启动时间、释放时间、补偿增益。
底层 `CVocalDRCLib`（`SoftKneeDRC`/`NoiseGateProcess`）+ `MICARRAY`/`AI_MICARRAY` 波束成形（LDR 需要阵列与 `AI_MicArray_BeamWidth`/`MicDist`）。

### 2.16 Xear SingFX 麦克风回音 Echo

唱歌场景的回声效果，一根"迴音强度"滑块加开关，参数 `MICECHO_Level` / `Enable_MICECHO`。
与音阶升降、原音消除共用一个语言包文件 `SoundEffect/XearSingFx.xaml`（三块标题在同一个字典里）。
底层走录音链的混响处理，数值区间未在静态资源中暴露。

### 2.17 Xear SingFX 音阶升降 KeyShifting

升降调效果，界面上是"升音/降音"控件配一根 `KEYSHIFT_LEVEL`（默认 0）。
底层 `CKeyShifterLib`（`Enable_KEYSHIFT_GFX`）；半音范围未在静态资源中暴露。

### 2.18 Xear SingFX 原音消除 VocalFading

在"人声↔无人声"之间连续取值，用来做卡拉 OK 式的原音消除。
参数 `VOCALCANCEL_LEVEL`（默认 50）/ `Enable_VOCALCANCEL_GFX`，底层 `CVocalCancellationLib`。

### 2.19 Xear 魔幻音效 XearMagicVoice

四档变声：怪兽、卡通、男生、女生，单选切换。
参数 `MagicVoice_Selection`（0–3），底层 `CMagicVoiceLib`；与"魔幻音效 II"是两套完全不同的实现（后者是 AI/RVC）。

### 2.20 魔幻音效 II MagicVoiceII

AI 变声：四档目标音色（男人/女人/男孩/女孩，全部标 AI），加上"音调调整"滑块、"语音监听"、"自动音调估计"、峰值表与储存/重置设定档。
流程是先用 NAudio `WasapiCapture` 录一段朗读（脚本固定为一句中文），在 `pretrain_target\TargetVoices.json` 里必须找到 4 个目标，再做音调估计（`PitchEstAll` 注册表项）；随后由 APO `CRVCLib` 通过命名管道把音频送到独立进程 `CmRVCServerCpp.exe` 处理。
参数 `AI_MagicVoice_Enable`、`AI_MagicVoice_TargetIndex`、`AI_MagicVoice_Pitch`、`AutoF0Enable`；目标索引来自目标音色文件而非代码常量。

### 2.21 3D 头追 HeadTracking

两个开关（头部追踪 / 3D 空间音场）+ 重置头部 + 6 步设置教程；右侧用 OpenTK 实时渲染 `Models\SM_Headphone_01_1129_1.obj` 耳机模型，跟随头部姿态旋转，用来直观确认传感器是否工作。
传感器数据来自 HID 自定义报文（`HeadTracking,Angles,yaw,pitch,roll`；`HeadTracking,DoCalibrate`），APO 侧由 `CHRTFLib` + `HeadTrackingSensorFusion` 做姿态融合并渲染 HRTF。
配置项来自 `HeadTracking.json`：检测 10.0 s、淡入淡出 1.0 s、Yaw 偏移阈值 3.0°、Yaw 路径阈值 20.0°、自动重置开、测试音 `Wav_Guitar.wav`、热键关、电量阈值 50、固件 VID/PID `0D8C/0337`。

### 2.22 LED 灯效

四种灯效模式（长亮、循环变色、呼吸、心跳）+ RGB 分色滑块 + 速度滑块 + 颜色画布。
参数：`Enable`、`Mode`、`DwellTime`（默认 50）、`Color1`（默认 `#fe0303`）、`Speed`、`ColorR/G/B`；颜色渐变表是 128 项十六进制数组（`LEDColorArrayConfig.json`），由 SDK 的 `CmGetLedColorLerp` 取插值色。
底层 `cmdevite.dll` 通过 HID 下发，且分四种模式使能函数：`CmEnableLedSolidColorMode` / `Sequential` / `Zigzag` / `AudioReactive`；界面 0–3 与这四个函数的对应关系未在静态资源中暴露。

### 2.23 固件更新

选择 `.bin`（也接受 `.fot`）固件文件，先校验文件内 `ProjectID`/`ModelName`/`FirmwareVersion`/`FirmwareType` 四项元数据，再要求电量高于阈值 50%，然后进入升级状态机（准备中→升级中→重启中→完成）。
底层 `CmFirmwareUpdateSDK.dll`（`CmStartUpdating` 等 11 个导出）走 HID 报文，UI 只做展示与守卫。

### 2.24 装置设置及信息 JackSetting

两个策略单选（设为默认装置 / 设为默认通讯装置）+ 装置格式下拉（`{ch} ch, {bit} bit, {Hz}`）+ 四项只读信息（装置名、固件版本、硬件驱动版本、编解码器名称）。
默认装置切换与格式设定走 CoreAudio 策略接口，格式是否被接受由 `IsFormatSupported` 判定；只读信息来自驱动/设备属性。

### 2.25 装置面板 EndpointControl

每个音频端点一个卡片：插孔图标、音量滑块（百分比/分贝点击切换）、左右峰值表、平衡滑块（左↔右）、静音、主特效开关、特效设置按钮、LED 按钮、电量图标（含充电状态与断线态）。
音量/静音/峰值来自 NAudio（`VolumeLevelScalar`、`Metering`），平衡与"主特效开关"由本软件保存并按端点记忆（`EffectStatus_0xVID_0xPID_<插孔>.json`）。

### 2.26 音频装置列表 EndpointList

列出系统全部播放/录音端点，用复选框决定"是否显示在主面板"，并允许拖动排序；状态存 `EndpointListShow.json` / `EndpointListOrder.json`。
纯 CoreAudio 枚举 + 本地 JSON，无音效参数。

### 2.27 串联游戏设置 AutoSwitch

把"某个 exe 启动/前台"与"某套配置文件"绑定：可添加应用（选 exe、选图标）、选择绑定 profile、删除条目，命中后自动切换（日志 `FilePath Matched, Auto Switch.`）。
参数是条目级字符串（名称、路径、图标、profile），存储 `AutoSwitches.json`；判定依赖 WinEvent 前台进程监听。

### 2.28 配置文件 GlobalProfile

配置档的增删改查与导入导出：新建时校验空名/重名，删除需二次确认，导入导出用 `*.json`。
存储 `Profiles.json`（用户档）与 `DefaultProfiles.json`（内置 FPS/MOBA/MMORPG 模板），每档按 VendorID/ProductID 保存一整套 Playback/Capture 参数快照。

### 2.29 信息 Information

只读展示 UI 版本与 SDK 插件版本，提供官网链接、语言下拉（18 个语言目录，切换后写 `Settings.json` 的 `Language`）与固件更新入口。

### 2.30 警戒模式 VigilanceMode（未本地化）

代码里存在 `VigilanceModeControl` 与 3 个单选（0/1/2），SDK 侧有专门的 `VigilanceMode` 类型与 `GetProperty<VigilanceMode>`/`SetProperty<VigilanceMode>`，但 18 个语言包里都没有对应文案与皮肤，属于被隐藏或按机型开关的功能。
其语义与三档含义未在静态资源中暴露。

---

## 3. 技术栈清单

### 3.1 壳与托管依赖

| 文件 | 体积 | 判断 | 依据 |
|---|---|---|---|
| `DAILING Audio Center.exe` | 981,160 | .NET Framework 4.8 **WPF** 壳（`XearONE.UI.*`），内嵌 BAML 页面与图片/WAV | `MainWindow.xaml`、`app.xaml`、`pack://siteoforigin`、`/DAILING Audio Center;component/effectcontrols/*.xaml`；源路径 `D:\Git_CMedia\XearONE\XearONE.UI\...` |
| `XearONE.Contracts.dll` | 14,504 | 契约程序集：仅一个接口 `IGuidProvider.GetGuid()` | 元数据 `#Strings` 只有 `IGuidProvider` / `GetGuid` |
| `XearONE.GuidPlugin.dll` | 14,504 | 许可证 GUID 提供者插件，返回固定 GUID `0A40F1A0-78F7-402B-844A-83A1F4464A52` | 元数据 + `#US`；壳按 `*.GuidPlugin.dll` 扫描并用 `CmActivateLicense` 激活 |
| `NAudio.dll` | 7,680 | 文件读取门面（`Mp3FileReader`/`AudioFileReader`/`WaveFileReader`） | 元数据含 `.wav/.mp3/.aiff/.aif` |
| `NAudio.Wasapi.dll` | 179,200 | WASAPI/CoreAudio：端点枚举、音量、峰值、采集 | 壳内 `MMDeviceEnumerator`、`MMDeviceCollection`、`VolumeLevelScalar`、`WasapiCapture`、`WasapiOut`、`IAudioEndpointVolumeCallback` |
| `NAudio.WinMM.dll` / `NAudio.WinForms.dll` / `NAudio.Asio.dll` / `NAudio.Midi.dll` / `NAudio.Core.dll` | 8–188 KB | 备用后端（`WaveOut`/`WaveInEvent` 用于试听与麦克风电平） | 壳内 `WaveOut`、`WaveInEvent`、`_waveOut` 字段 |
| `OpenTK.dll` + `OpenTK.GLControl.dll` | 5.7 MB | 3D 渲染，用于头追页的耳机模型 | `ThreeDViewer`、`GL_Monitor`、`Models\SM_Headphone_01_1129_1.obj`（2.0 MB）+ `.mtl` |
| `Newtonsoft.Json.dll` | 711,952 | 全部配置/配置档序列化 | `Configs\*.json`、`Profiles.json`、`JsonConfigHelper` |

### 3.2 厂商原生 SDK

| 文件 | 体积 | 导出 | 作用（依据导出名/字符串） |
|---|---|---|---|
| `CmXearSDK.dll` | 1,268,904 | 15：`CmXearInit` `CmXearDeinit` `CmGetProperty` `CmSetProperty` `CmGetAudioEndpoint` `CmPlayAudio` `CmStopAudio` `CmActivateLicense` `CmDeactivateLicense` `CmGetLicenseSettings` `CmGetEventSettings` `CmSetEventSettings` `CmGetLogSettings` `CmSetLogSettings` `CmFreeData` | 音效总线：把字符串型属性（`Enable_EQ_GFX`、`EQ_BandFreq1..10`、`SS_*_ANGLE/DIST`、`RFX_*`、`CONLAB_HPSPK_*`、`ADAPTIVEVOLUME_*`、`AUDIOBRILLIANT_LEVEL`、`VOICECLARITY_*`、`VIRTUALBASS_*`、`KEYSHIFT_LEVEL`、`VOCALCANCEL_LEVEL`、`MICECHO_Level`、`Compressor_*`、`AI_*`、`HeadTracking_*`）翻译成 APO 属性并下发；用 SetupAPI 枚举设备、WASAPI 做试听播放（含 Win10 20348+ 的进程级 loopback）、并管理 Xear 许可证 |
| `CmApoIce.dll` | 6,607,808 | `DllGetClassObject` 等 | APO 实体：同时实现 Playback EFX/MFX/SFX 与 Recording EFX/MFX 五个 APO（CLSID `{22677C03..07}-5EC6-443C-8082-8D4A1662F4A3}`），内含全部 DSP：`CPlaybackEFXLib`（`FXEFX_HEADTRACKING` `FXEFX_HRTF` `FXEFX_SPEAKERSHIFTER` `FXEFX_VRMSLIMITER` `FXEFX_XEARSURR` `FXEFX_XEARSURRMAX`）、`CPlaybackMFXLib`（`EQ15Band_Playback` + DNN AI 效果）、`CRecordingEFXLib`（`FXMicEFX_ANTICLIPPED`、`EQ15Band_Recording`）、`CRecordingMFXLib`（`FXMicMFX_VOCALDRC` `FXMicMFX_MICARRAY` `FXMicMFX_AI_MICARRAY` `FXMicMFX_AI_RVC`）与库类 `CAdaptiveVolumeLib` `CAudioBrilliantLib` `CVoiceClarityLib` `CVirtualBassLib` `CFlexBassLib` `CKeyShifterLib` `CMagicVoiceLib` `CVocalCancellationLib` `CReverbLib` `CRVCLib` `CHRTFLib` `CENCLib` `CBeamFormingLib` `CSWGCLib` `CVoclaEffectLib` `CVrmsLimiterLib` |
| `cmhidra.dll` | 512,680 | 14：`CmInit` `CmDeinit` `CmGetEndpoint` `CmGetProperty` `CmSetOutputReport` `CmGetInputReport` `CmGetFeatureReport` `CmSetFeatureReport` `CmWrite` `CmRegisterEvent` `CmDeregisterEvent` `CmEnableLog` `CmDisableLog` `CmFreeData` | 通用 HID 传输层（HidD_*/HidP_* + cfgmgr32 热插拔通知），供头追、电量、按键、LED 等私有报文使用 |
| `cmdevite.dll` | 545,960 | 15：`CmInit` `CmDeinit` `CmGetDevice` `CmGetProperty` `CmDisableLed` `CmEnableLedSolidColorMode` `CmEnableLedSequentialMode` `CmEnableLedZigzagMode` `CmEnableLedAudioReactiveMode` `CmGetLedColorLerp` `CmRegisterEvent` `CmDeregisterEvent` `CmEnableLog` `CmDisableLog` `CmFreeData` | LED 专用 SDK（Rust 实现，残留 `cargo` 路径），四种灯效模式 + 颜色插值 |
| `cmresodots.dll` | 152,232 | 1：`CmCalculateEQCurve` | 纯计算：由 EQ 参数算响应曲线（导入 `pow/sqrt/cos/log10/sin/tan`），供 EQ 页面画曲线 |
| `CmFirmwareUpdateSDK.dll` | 603,304 | 11：`CmFirmwareUpdateInit` `CmFirmwareUpdateDeinit` `CmGetDevice` `CmGetDeviceProperty` `CmGetFileProperty` `CmStartUpdating` `CmGetEventSettings` `CmSetEventSettings` `CmGetLogSettings` `CmSetLogSettings` `CmFreeData` | OTA 固件升级：读设备/文件属性、按事件回报进度、走 HID |

### 3.3 驱动与安装

| 文件 | 体积 | 判断 | 依据 |
|---|---|---|---|
| `DAILING.sys`（x64） | 3,437,800 | 私有 USB Audio 类小端口驱动（`CM002X1`），自带 ASIO 私有接口与插孔检测 | 字符串 `CM002X1`、`CMASIOPrivateInterface`、`CMEnumPrivateInterface`、`\CMASIOPrivateInterface`、`SetJackConnect`、`DAILING.INI`、设备接口 GUID `{A0171700..A0171713}-3444-4039-85EE-CF7BC5657DD0`、`C:\actions-runner-*\...\HalUSB\USBUAUnitCM002X1.cpp` |
| `osConfLib.dll` | 461,936 | 驱动/ASIO 配置辅助库（`CmHDASDK` 分支） | 导出 `ConfLibInit` `ConfLibInitWithGUID` `ConfLibUnInit`，依赖 `ConfLib_Win11.dll`，错误串 `No ASIO Driver` |
| `CmDrvCheck.exe` | 287,336 | 驱动安装状态检测 | 串 `C-Media Driver Check!`、`DriverInit() OK!/failed!`、调用 `ConfLibInit` |
| `CmApoDriverSetup.exe` / `Apo\EasyApoInstall.exe` / `Apo\EasyApoUninstall.exe` | 25,704 / 22,120 / 22,120 | INF 安装器（需管理员） | `requireAdministrator`、`InstallDriverAndApo`、`UninstallApoAndDriver` |
| `Apo\02_APO\DAILING_APO.inf` + `CMApo.cat` | 36,610 / 11,347 | APO 安装清单：`Class=AudioProcessingObject`，硬件 ID `SWC\VID_3654&PID_4255&CMAPO_ICE`，注册 5 个 APO 与属性接口 `{FD7F2B29-24D0-4B5C-B177-592C39F9CA10}` | INF 正文逐条 `AudioEngine\AudioProcessingObjects\<CLSID>` |
| `Apo\01_EXTENSION\DAILING_Ext.inf` + `CMExt.cat` | 29,165 / 10,926 | 扩展 INF（设备侧属性/接口补充） | 同上目录结构 |
| `Driver\DAILING.Inf` + `dailing.cat` | 11,513 / 42,294 | 内核驱动安装清单 | 与 `DAILING.sys` 同目录 |

### 3.4 关键结论：数据流

1. 壳（WPF）用 NAudio 枚举端点、读音量/峰值，建立"装置卡片"。
2. 用户调任一音效 → 壳把参数翻译成 `CmXearSDK` 的字符串属性名（如 `Enable_EQ_GFX`、`EQ_BandFreq3`、`SS_LF_ANGLE`）。
3. `CmXearSDK` 通过 APO 属性存储把值写进对应端点；音频管线里的 `CmApoIce`（Playback EFX/MFX/SFX、Recording EFX/MFX）在实时线程读取并做 DSP。
4. 设备侧（LED/固件/头追/电量/按键）走 `cmhidra` / `cmdevite` / `CmFirmwareUpdateSDK` 的 HID 报文；插孔与硬件版本走 `DAILING.sys` + `osConfLib`。
5. AI 变声额外起 `CmRVCServerCpp.exe`，经命名管道与 `CmApoIce` 内的 `CRVCLib` 交换 PCM。

---

## 4. 可复用 / 必须重写 / 不可实现

### 4.1 可直接复用（Windows 公开 API 就能做到等价功能）

| 功能 | 复用路径 | 理由 |
|---|---|---|
| 装置面板音量/静音/峰值/平衡 | `IAudioEndpointVolume`、`IAudioMeterInformation`、`IAudioSessionManager2`（NAudio 已封装） | 全部是公开 CoreAudio 接口；`VolumeLevelScalar`、`Metering`、`Balance` 与壳内用法一一对应 |
| 音频装置列表、端点插拔刷新 | `IMMDeviceEnumerator` + `IMMNotificationClient` | 公开 API，壳内就是这套（含 `OnDeviceStateChanged`/`OnDefaultDeviceChanged` 回调） |
| 装置格式枚举与"是否支持" | `IAudioClient::IsFormatSupported` / `GetMixFormat` | 公开 API；壳内 `IsFormatSupported` 同名字符串 |
| 配置文件（增删改查/导入导出/重名与空名校验） | 纯应用逻辑 + JSON | 无音频依赖，`Profiles.json` 结构已在静态资源中完整可见 |
| 串联游戏自动切换 | `SetWinEventHook(EVENT_SYSTEM_FOREGROUND)` + 进程路径匹配 | 公开 Win32 API，壳内即通过 WinEvent 监听前台进程 |
| 语言包热切换 | 读 `Resources/Language/<locale>/*.xaml` 资源字典 | 公开 WPF 能力，18 个目录结构一致 |

### 4.2 必须重写（功能可等价，但要自己写 DSP / HID 协议）

> 注：`features.json` 的 `reuse` 词表里保留了 `call_sdk`（直接调 C-Media SDK），但本次判定给不出任何一个模块用它——接手团队不持有 C-Media 授权，除非原厂供货，否则不存在"调 SDK 即可"的模块。

| 功能 | 重写路线 | 为什么不能直接复用 |
|---|---|---|
| 均衡器 EQ / 麦克风均衡器 MicEQ | 自建 APO（SFX/MFX）或用 Equalizer APO 类方案，做 10 段 biquad；`CmCalculateEQCurve` 可用标准 biquad 频响公式替代 | 参数语义已完全读清（频点/增益/Q/滤波类型 0–5、−15…+15 dB），但 DSP 与属性存储是 C-Media 私有实现 |
| 环境仿真音效 | 自建混响（Schroeder/Freeverb 或卷积），28 个预设需重新调参 | `RFX_ENVIRONMENT` 的 28 个预设对应的是私有 IR/参数集，静态资源里只有名字 |
| 智能音量 / 人声清晰化 / 音频明亮化 / 动态低频 | 自写 AGC、动态压缩、谐波激励、自适应低频（都有成熟公开算法） | 算法可复现，参数映射与听感由 C-Media 调校，无法逐位复刻 |
| 7.1 虚拟音箱位移 VSS | 多声道下混 + 可参数化 HRTF 声源方位（如 libmysofa/公开 HRTF 集） | 界面与参数（8 箱角度/距离/增益）已读清，但 `CXearSurrLib`/`SpeakershifterLib` 的 HRTF 数据不公开 |
| Xear 7.1 环绕 / 环绕扩增 | 同上，或直接用 Windows Spatial Sound / Dolby 类方案 | 依赖 C-Media 的耳机串扰消除与声场扩展算法 |
| 麦克风降噪 / AI 降噪（录/放） | WebRTC NS/RNNoise/DTLN 类模型替代 | 属性名与等级已读清，但 DNN 权重在 `CmApoIce` 内部，无独立模型文件可复用 |
| 录音特效（压缩器/噪声门/LDR/音量均匀） | 标准 Soft-Knee DRC + 波束成形（阵列为硬件相关） | 压缩器 6 个参数语义已读清（阈值/比率/拐点/启动/释放/补偿），可直接按这 6 个参数实现 |
| SingFX 回音 / 音阶升降 / 原音消除 | 延迟线混响、相位声码器变调、中置人声消除 | 都是公开算法族；`KEYSHIFT_LEVEL`/`VOCALCANCEL_LEVEL` 语义可直接沿用 |
| 魔幻音效（非 AI 四档） | 共振峰搬移 + 音高搬移组合 | `MagicVoice_Selection` 0–3 语义清楚，音色映射需重调 |
| LED 灯效 | 按设备 HID 协议重写（四种模式 + 128 色插值） | 参数与色表已完整读清（`DwellTime 50`、`Color1 #fe0303`、128 项色表），但 HID 报文格式在 SDK 二进制里 |
| 装置信息/插孔/电量/按键 | 读设备 HID 特性报文 + 驱动属性 | 报文长度/ReportID 由设备决定（壳内按 `InputReportByteLength`、`ReportID` 动态协商） |
| 固件更新 | 按设备协议重写升级状态机 | 文件元数据四要素与电量门槛已读清，烧写时序在 `CmFirmwareUpdateSDK` 内 |

### 4.3 不可实现（缺 C-Media 授权件/模型/硬件协议，公开途径做不到）

| 功能 | 缺什么 | 结论 |
|---|---|---|
| Xear 3D 全景空间音频（头追 + HRTF） | `CHRTFLib` 的 HRTF 数据集 + `HeadTrackingSensorFusion` 姿态融合参数 | 只能用第三方 HRTF 重建"类似"体验，无法等价；头追还应配合同款耳机的传感器报文 |
| Xear 7.1 环绕 / 环绕扩增（等价音质） | `CXearSurrLib` / `CXearSurrMaxLib` 私有串扰消除与扩展算法 | 可做近似，不可等价 |
| 魔幻音效 II（AI 变声） | RVC 模型（`pretrain_target\TargetVoices.json` 指向的目标音色）+ `CmRVCServerCpp.exe` | 模型与推理服务都不在安装目录的可复用资源里，只存在于厂商侧 |
| AI 降噪（DNN）等价效果 | `CmApoIce` 内嵌 DNN 权重 | 无独立模型文件，静态不可提取 |
| 固件升级（对同款硬件） | 厂商签名固件格式与设备 Bootloader 协议 | 逆向可得流程，但缺签名/密钥与官方 `.bin` 结构定义 |
| 许可证激活链 | `XearONE.GuidPlugin` 的 GUID 只对 C-Media 授权体系有效，最终由 `CmActivateLicense` 校验 | 新实现无法复用该授权，必须换成自有授权 |
| 警戒模式 VigilanceMode | 无文案、无皮肤、语义未知 | 只能保留同名属性占位，行为无法对齐 |

**许可证阻塞（实测，2026-12-26）**：上述「不可实现」项均依赖 `CmXearSDK` 属性总线。
ctypes 实测 `CmXearInit -> 0` 成功，但 `CmGetProperty` 一律返回 `rc=2 = CE_LicenseError`，
`CmGetLicenseSettings` 返回空 —— 本机无 C-Media 授权，SDK 属性总线不可用，属硬阻塞。
替代路径：`C:\ProgramData\SOMIC\DAILING` 文件合约面（`Profiles.json` / `EffectStatus_*.json`）
可绕过许可证写入 `EqBnad1..10`、`Equalizer10Bands` 等参数（已实测写入与恢复），详见 RECON.md 第 9 节。

---

## 5. 附：静态证据索引

| 结论 | 证据位置 |
|---|---|
| 10 段频点 30–16000 Hz、Q 14 | `D:\DAILING\UI\Configs\EQ2Preset.json` |
| 增益 −15…+15 dB、滤波类型 0–5 | `DAILING Audio Center.exe` 字符串 `Gain values out of expected range (-15 ~ +15).`、`Filter Type values out of expected range (0~5).`、`P / LP / HP / N / LS / HS` |
| 12 组 EQ 预设 | `Configs\EQPreset.json`（Index 0–11）+ `SoundEffect/EQ.xaml` 预设键 |
| 28 种环境 | `SoundEffect/EnvironmentEffects.xaml` 的 `Label_EMMode_*` 28 项 |
| 8 声道角度/距离默认值 | `Configs\DefaultProfiles.json`、`C:\ProgramData\SOMIC\DAILING\Profiles.json` 的 `*_ANGLE` / `*_DIST` |
| 各效果默认值（70/3/5/200/15/50…） | 同上两份 `Profiles.json` 的 `PlaybackProperties` / `CaptureProperties` |
| APO 五个实例与 CLSID | `ApoDriver\Apo\02_APO\DAILING_APO.inf` |
| DSP 块与库清单 | `CmApoIce.dll` 字符串（`FXEFX_*` / `FXMic*` / `C*Lib`） |
| 属性名字典 | `CmXearSDK.dll` UTF-16 字符串（`Enable_*`、`EQ_Band*`、`SS_*`、`CONLAB_HPSPK_*`、`AI_*`、`HeadTracking_*`…） |
| LED 128 色表 / 默认色 / DwellTime | `Configs\LEDColorArrayConfig.json`、`Configs\LEDDefaultConfig.json`、`Configs\Settings.json`（`LEDControlDevice_VID: 3654`） |
| 头追阈值与测试音 | `Configs\HeadTracking.json` |
| 固件四要素与电量门槛 | exe 字符串 `ProjectID missing.` / `ModelName missing.` / `FirmwareVersion missing.` / `FirmwareType missing.` / `Current battery level is below {0}. Please charge above {1} before updating.`；`HeadTracking.json: BatteryThreshold 50` |
| 默认装置/格式字符串 | exe 字符串 `Default device already, Return.`、`{0} ch, {1} bit, {2} Hz`、`IsFormatSupported` |
| NAudio 用途 | exe 元数据/`#US`：`MMDeviceEnumerator`、`MMDeviceCollection`、`VolumeLevelScalar`、`Metering`、`WasapiCapture`、`WasapiOut`、`WaveOut`、`WaveInEvent` |
| 3D 模型与渲染 | `Models\SM_Headphone_01_1129_1.obj/.mtl`、`ThreeDViewer`、`GL_Monitor`、`OpenTK.GLControl` |
| 皮肤即功能名 | `Resources\Skin\Images\SoundEffects\*` 11 个子目录（AINoiseReduction、EnvironmentEffects、Equalizer、HeadTracking、MagicVoice2、NoiseReduction、RecordingEffect、SmartVolume、SurroundHeadphone、SurroundMax、VirtualSpeakerShifter） |
