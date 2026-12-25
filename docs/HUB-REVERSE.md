# HUB（dailing_hub.exe 1.0.20）彻底逆向记录

取证方式：**静态分析已安装目录 `D:\DAILING HUB`**（安装包是 Inno Setup 6.4.3，innoextract 1.9 解不开，见 RECON.md）。
全程未执行厂商安装包、未启动任何写操作。

## 1. 技术栈

| 层 | 证据 |
|---|---|
| 应用外壳 | `dailing_hub.exe`（76 KB，Flutter AOT 宿主）+ `flutter_windows.dll`（21.3 MB）+ `dartjni.dll` |
| 业务逻辑 | `data\app.so`（20,595,592 bytes，Dart AOT 快照） |
| UI | WebView2（`flutter_inappwebview_windows_plugin.dll`、`WebView2Loader.dll`），**内容从 `https://www.dailing.top` 的 Vue SPA 加载** |
| 原生插件 | `cnativeapi.dll`（621 导出，通用桌面插件 API）、`hid4flutter_plugin.dll`、`cs_protocol_plugin.dll`、`libdongle.dll`、`audioplayers_windows_plugin.dll`、`record_windows_plugin.dll`、`connectivity_plus_plugin.dll`、`tray_manager_plugin.dll`、`url_launcher_windows_plugin.dll`、`pdfium.dll`、`dotlottie_player.dll`、`windows_single_instance_plugin.dll` |
| 本地推理 | `onnxruntime.dll`（17.8 MB）+ `sherpa-onnx-c-api.dll`（4.6 MB），ASR 模型从阿里云 OSS `exes/models/x-asr-480ms-zh-en-punct-int8-...` 拉取并缓存到 `ota_models` |

`app.so` 里**没有中文字符串**（Dart 字符串为单字节 latin1），所以界面文案、配色全部来自远端 SPA —— 这也是能拿到精确设计令牌的原因。

## 2. UI 设计令牌（实测自 `www.dailing.top/static/css/app.52b54beb.css`）

| 令牌 | 值 |
|---|---|
| 品牌主色 / 悬停 | `#ec7347` / `#d4622f` |
| 主文字 / 次文字 / 弱文字 | `#1d1d1f` / `#6e6e73` / `#86868b` |
| 页面底 / 区块底 / 卡片 | `#fbfbfd` / `#f5f5f7` / `#ffffff` |
| 边框 / 分隔线 | `#d2d2d7` / `rgba(0,0,0,.08)` |
| 圆角 | 按钮 `9999px`（胶囊）、卡片 `18px`、输入框 `8px`、小卡 `12px` |
| 按钮 | 胶囊、`padding:12px 22px`、`font-size:17px`、无边框、白字 |
| 顶栏 | `height:48px`、`rgba(251,251,253,.8)` 毛玻璃、滚动后 `.92` + `0 1px 0 rgba(0,0,0,.1)` |
| 内容宽 | `max-width:1280px`，左右 `32px` |
| 导航 | `gap:32px`，悬停 `rgba(0,0,0,.04)`，激活 `rgba(236,115,71,.1)` |
| 字体栈 | `-apple-system, BlinkMacSystemFont, SF Pro Display / SF Pro SC, PingFang SC, Helvetica Neue, Microsoft YaHei, sans-serif` |
| 阴影 | 卡片 `0 16px 48px rgba(0,0,0,.16)`（悬停抬升） |
| 页脚 | `#f5f5f7`，`padding:120px 0 48px`，分隔线 `rgba(0,0,0,.08)` |
| 组件库 | Element UI（`chunk-vendors.1cd88a87.css`：`.el-button/.el-input__inner/.el-pagination`），主色被覆写为 `#ec7347` |
| `theme-color` | `#EC7347`（`hub_index.html` meta 实测） |

本应用 `app/web/index.html` 已按这套令牌重写样式（浅色、`#ec7347` 主色、胶囊按钮、18px 卡片、SF Pro/PingFang 字体栈），
原「红队模式」开关与「红队」预设已删除（那是 DSH 的概念，本应用没有红队模式）。

## 3. Dart 侧功能面（`app.so` 标识符）

| 分类 | 标识符 |
|---|---|
| EQ | `advanced_eq_graph`、`eq_tab_button`、`EqBandDto`、`EqBandData`、`EqCurveChart`、`EqGraphPainter`、`EqViewMode`、`ai_eq_state`、`ai_eq_bloc`、`set_eq_preset`、`local_eq_preset_storage`、`EqUserConfigDto`、`EqCategoryDto`、`eq_community`、`dock_eq_config`、`eqSel`、`eqBands`、`app_slider`、`set_eq_view.dart`、`eq_event.dart` |
| ANC / 空间 | `AncMode`、`AncModeSegment`、`spatialAudio`、`spatialRoomSize`、`spatial_page.dart`、`AudioSurroundModeNext`、`AudioBassBoostToggle`、`AudioTrebleUp`、`AudioTrebleDown`、`AudioFaderRear` |
| 页面 / 录音 | `AudioPage`、`AudioPageState`、`AudioCardAnchorLayout`、`audioplayers`、`record_windows_plugin`、`AudioInterruptionMode`、`Voice`、`noiseSuppress` |
| 灯光 / 电池 | `lighting_settings_view`、`LedMode`、`ledSpeed`、`ledColor`、`ledKeys`、`battery_image.dart`、`batteryIcon`、`batteryInfo` |
| 加密狗 / 固件 | `dongle`、`DongleFfi`、`DongleDeviceInfo`、`DongleFw`、`DongleEvent`、`Firmware`、`FirmwareUpdatePrompt`、`home_mode`、`release_mode`、`ota_models`、`magic_number.dart` |
| AI 语音 | `asr_service`、`AsrService`、`AsrModelManager`、`LocalAsrService`、`SherpaOnnx*`（离线 ASR / 说话人分离 / TTS / 降噪 / VAD / 关键词唤醒 / 音频标签） |
| 设备与通道 | `cs_hid`、`hidapi_ffi.dart`、`hidapi.dll`、`micrografx`、`FeatureConfig`、`sampleRate`、`micMuted`、`mic_event`、`onMicVolumeChanged`、`audio_settings`、`debug_logging_settings` |

## 4. 原生侧接口

### `libdongle.dll`（11 个导出，加密狗 / OTA 通道）

| ord | 符号 |
|---|---|
| 0 | `CreateExecutorHandle` |
| 1 | `DestroyDeviceInfo` |
| 2 | `DestroyExecutorHandle` |
| 3 | `FreeString` |
| 4 | `getUtf16` |
| 5 | `iterAllHidDevice` |
| 6 | `ota_update_client` |
| 7 | `ota_update_dongle` |
| 8 | `ota_update_dongle_single_post` |
| 9 | `read_online_device` |
| 10 | `runAllTask` |

→ 加密狗走 HID 枚举（`iterAllHidDevice`）+ OTA 分块更新，`app.so` 里可见
`Dongle: ignored 0x60 for USB direct device`（0x60 = HID Feature Report 通道）与 `dongle device connected`。

### `hid4flutter_plugin.dll` / `cs_protocol_plugin.dll`
各 1 个导出，均为 Flutter 插件注册入口：`Hid4flutterPluginCApiRegisterWithRegistrar`、
`SystemVolumePluginCApiRegisterWithRegistrar`。真正的 HID 读写由 `hidapi.dll` + Dart `cs_hid` 承担。

### `cnativeapi.dll`（621 导出）
通用 Flutter 桌面能力（窗口、菜单、剪贴板、单实例、启动自启、设备信息、显示、可访问性），
**不含音频参数接口** → 音频参数仍由旧版同一套 `CmXearSDK.dll` 字符串属性总线 + `DAILING.sys` 提供。

## 5. 与本应用的关系

- 可复用：EQ 预设/档位数据、设计令牌、端点与 APO 控制面。
- 不可复刻（需 `app.so` + WebView2 + onnx/sherpa 模型 + 加密狗 HID）：AI EQ、ANC 模式段、空间音频页、
  离线 ASR/TTS、灯光/电池、加密狗与固件 OTA。这些在 UI 中标注为「厂商 SDK 独占」，仅提供跳转。

## 6. BOSE 风格 UI 令牌（2026-12-26 复刻）

参考页面：本地演示站 `http://127.0.0.1:3425/a/...`（BOSE QC 网页版），静态抓取 `work/bose.html`（236 KB）。

| 令牌 | 值 |
|---|---|
| 页面底色 | `#f4f4f5` |
| 卡片 | `#fff`、`border-radius: 20px`、**无边框无阴影** |
| 主文字 | `#15171a`（唯一深色，兼作强调色） |
| 次级文字 | `#a3a8b2` / `#b3b8c1`（小写字母间距 `.16em` 的卡标题） |
| 分隔线 | `#ebebee` / `#eef0f3` |
| 选中态 | 背景 `#f2f2f4` + `inset 0 0 0 1px #e7e7ea` |
| 开关 | 轨道 `#e9ebef`，开启 `#15171a`，把手 20px 白圆 + 阴影 |
| 大数字 | `font-weight: 300`、`letter-spacing: -.045em`、`tabular-nums` |
| 圆角控件 | 胶囊按钮 9999px，卡内 tile 14px |
| 字体 | `Inter, "Segoe UI", "PingFang SC", system-ui` |
| 栅格 | 主区 `1fr` + 侧栏 `300px`，`gap: 16px` |

实现方式：在 `app/web/index.html` 追加“BOSE 主题层”，重定义 `:root` 变量并覆盖关键组件
（`.panel` / `.button` / `.badge` / `.nav-button` / `.preset-card` / `.mod-card`），
结构类名不变，因此原有六页与所有交互逻辑无需改写。

同时修复了三处历史问题：
1. `API` 常量在早期重写中丢失（`API is not defined`）→ 恢复为相对基址 `""`。
2. JS 渲染 `preset-card`，CSS 只定义了 `preset-item`，预设按钮落回浏览器默认深灰样式 → 补 `.preset-card` 全量样式。
3. 概览页 `.gain-dial` 固定 176px 但内部纵向堆叠，数值溢出卡外 → 改为 grid 居中 + 绝对定位 svg。
