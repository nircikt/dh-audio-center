# Rust(Tauri) 全量重写 · API / 模块迁移映射

> 只读基线分析，基于 `app/server.py`（1475 行 / 69,760 B）、9 个 Python 模块（`server.py` 外 8 个业务模块 + `endpoint_notify.py`）以及 `app/web/index.html`（2395 行）、`src-tauri/src/lib.rs` 现状。
> 约定：请求字段均为 JSON body（GET 的 query 单独标注）；`*` 表示前端真实调用；`P0` = 启动即需、核心链路，`P1` = 主要功能页，`P2` = 调试/实验/兼容。
> HTML 顶部已有 `window.fetch` → `invoke("api_get_<path>" / "api_post_<path>", { body })` 桥接（`-` → `_`），因此 Rust 侧 command 名可直接按此表自动生成；桥接把 `data.ok === false` 映射为 HTTP 400/500，且不传递 query string（`/api/endpoint/meter?id=...`、`/api/endpoint/events?since=...&wait=20`、`/api/userprofile/export?name=...` 在 Rust 侧需要从参数/body 读取）。

## 0. 总览与优先级

### 0.1 路由计数

| 分类 | 数量 | 说明 |
| --- | ---: | --- |
| `do_GET` `/api/*` 条目 | 27 | 含 `/api/session`、`/api/hid/status`、`/api/hid/battery` 三个前端未调用 |
| `do_POST` `/api/*` 条目 | 29 | 含 `/api/hid/status`（显式 405）、`/api/hid/battery`、`/api/session` 三个前端未调用 |
| 按 `(method, path)` 合计 | 56 | 前端真实调用 50 条，多余暴露 6 条（涉及 3 个路径） |
| 去重后路径总数 | 54 | 双方法路径：`/api/hid/battery`、`/api/session`、`/api/hid/status`（POST 为 405 守卫） |

### 0.2 模块依赖与移植优先级

| 优先级 | 路由组 | 依赖模块 | 移植要点 |
| --- | --- | --- | --- |
| **P0** | `status/gain/bypass/drc/eq/preset/devices`、`userprofile*`、`autoswitch`、`eqpreset*`、`eqvendor*`、`i18n*` | `server.py` 内建 + `spectral_apo_runtime.exe` / `spectral_apo_measure.exe` CLI | 启动首屏、每 2 s 轮询、全部交互写路径；CLI 位域与 DRC 回读判定必须逐位一致 |
| **P0** | `/api/vendor*`、`/api/modules`、`/api/catalog` | `vendorstore.py` + `app/data/vendor/*.json` + `docs/features.json` | 厂商 JSON 活合约面；写入前按 tag 备份 + `.tmp` 原子替换 + SHA256 |
| **P0** | `/api/endpoint*`（含 meter/events）、`/api/deviceinfo`、`/api/endpointlist` | `winendpoint.py`、`endpoint_notify.py` | 纯 COM vtable ctypes，Rust 需 windows-rs / 手写 vtable；原生 `IMMNotificationClient` 在本机曾崩溃，沿用 2 s 轻量签名轮询 |
| **P1** | `/api/driver`、`/api/firmware`、`/api/firmware/inspect`、`/api/hub`、`/api/led` | `server.py` + 官网 API + 注册表 | 只读检测/文件 SHA256/字符串启发式元数据；无刷写 |
| **P2** | `/api/hid/endpoints`、`/api/eqwizard`、`/api/asr/status` | `hid_endpoint_map.py`、`eq_wizard.py`、`asr_local.py` | 只读映射 / 确定性本地算法 / 骨架状态，全部无云端、无 HID 写 |
| **不移植（前端未用）** | `GET/POST /api/session`、`GET/POST /api/hid/status`、`GET/POST /api/hid/battery` | `winendpoint.py`、`hid_status.py`、`hid_battery.py` | 仅保留供外部脚本/历史探测；`hid_status.py`(32 KB) 与 `hid_battery.py`(14.7 KB) 可整模块略过 |

## 1. GET 路由全表（27 条）

| # | 路由 | 使用 | 优先级 | 依赖 | 请求参数 | 响应字段 | 实现难点 |
| ---: | --- | --- | --- | --- | --- | --- | --- |
| 1 | `/api/status` | `*index.html:1112` | P0 | `server.py::api_status`, `cli("status")`, `ProgramData\SpectralAudio\install.json` | 无 | `connected`, `device`, `rate`, `channels`, `gain`, `bypass`, `drc{enabled,mode,code}`, `eq{enabled,bands[10],raw_unit}`, `stats{callbacks,faults,max_callback_us}`, `settings?`（离线时返回默认冻结构造值，无 `settings`） | `decode(settings)` 位域：`game=(w&3)\|((w>>13)&4)`、`level=((w>>2)&3)\|((w>>14)&4)`、`bypass=(w>>4)&1`、`gain=(w>>5)&1023`、`strength10=1000` 或 `((w>>17)&1023)\|((w>>18)&1024)`（bit27 为覆盖标志）；`gain=strength10/10`；`drc.code=(w>>29)&7`；`live_instance` 取 `frames` 最大实例；EQ `raw_unit` 启发式：任一段 `abs(b)>6` → 100.0 否则 1.0，返回归一化 dB |
| 2 | `/api/devices` | `*index.html:1251,1394` | P0 | `server.py::api_devices`, `spectral_apo_measure.exe --list` | 无 | JSON 数组（失败/未安装返回 `[]`）：`id`, `name`, `rate`, `channels`, `is_default`, `sysfx_disabled` | CLI stdout 从第一个 `[` 起截到末尾解析 JSON；20 s 超时；按 `ProgramFiles\SpectralAudio\*\spectral_apo_measure.exe` 探测安装目录 |
| 3 | `/api/presets` | `*index.html:1235` | P0 | `PRESETS` 常量 | 无 | 以预设名为键的对象：`均衡/脚步/夜间/7.1定位 → {gain, drc:[bool,mode], eq:[10], eq_enabled}` | 纯静态；与 `api_catalog()["vendor_profiles"]` 的厂商档位共用 `/api/preset` 应用入口 |
| 4 | `/api/driver` | `*index.html:1376` | P1 | `api_driver`, `winreg`, `DRIVER_API` (6 h 内存缓存) | 无 | `installed{name,version,location,install_date}`, `latest{driverName,driverVersion,fileSize,releaseDate,downloadUrl,...}`, `update_available: bool`, `catalog[{name,version,size_mb,date,url}]` | 官网 `driverVersion` 为占位符不可比大小，按 `releaseDate` 字符串排序取最新，`releaseDate.replace("-","") > install_date` 判更新；需 HTTP 客户端 + 12 s 超时 + 缓存降级 |
| 5 | `/api/catalog` | `*index.html:1888` | P0 | `docs/features.json`, `data/vendor/DefaultProfiles.json`, `EQ2Preset.json` | 无 | `modules[{id,name,source,impl,reuse,params}]`, `vendor_profiles[{name,eq[10],eq_enabled,shifter,surroundmax,brilliant[2],dynamic_bass[3],angles{7}}]`, `vendor_eq`, `counts{rewrite,reuse_public_api,not_possible}` | 静态 JSON 打包进 Tauri 资源；`DefaultProfiles` 首模板 `PlaybackProperties` 提取 `EqBnad1..10` 与开关；占位键名须与 Python 逐字一致 |
| 6 | `/api/vendor` | `*index.html:1754,2025,2162` | P0 | `vendorstore::read_all` | 无 | `root`, `available`, `profiles[{name,vendor_id,product_id,playback{},capture{}}]`, `effect_status[{file,data{Properties}}]`, `settings{}`, `hashes{Profiles.json,Settings.json}`, `effective_profile`, `*_error?` | 读 `C:\ProgramData\SOMIC\DAILING`（可由 `SOMIC_DAILING_ROOT` 覆盖）；`utf-8-sig`；`effective_profile` = `Settings.json::CurrentProfileName` 若存在于 profiles 否则 `Default`；`effect_status` 按文件名排序；缺目录返回 `available:false` 而非 500 |
| 7 | `/api/modules` | `*index.html:1931` | P0 | `api_modules`, `MODULE_SPEC`(19 项), `vendorstore` | 无 | `profile`, `modules[{id,name,scope,controls[{key,label,type,min?,max?}],values{}}]` | 19 模块 × 50+ 控制键静态规格表必须逐项移植；值优先级：`effect_status` 实时 `Properties` 优先，缺失回落 `profiles` 对应档位；文件名含 `Headphone` 进 `live`，其余进 `live_mic`，按 `scope` 选择 |
| 8 | `/api/led` | `*index.html:2069` | P1 | `api_led`, `LEDColorArrayConfig.json`, `Settings.json` | 无 | `available`, `colors[128]`(字符串), `vid`, `modes[{id,name}]`, `error?` | 仅只读预览；`ColorArray` 缺字段时 `available:false`；实际下发需厂商 HID 协议，本应用不持有 |
| 9 | `/api/endpoint` | `*index.html:1490` | P0 | `api_endpoints` → `winendpoint::list_endpoints` | 无 | `ok`, `devices[{id,name,state,is_default,default_roles,volume,mute,channels,channel_volumes,balance,peak,mix{rate,channels,bits,tag},supported_formats}]` | **最高风险 COM 模块**：`IMMDeviceEnumerator`/`IMMDevice`/`IPropertyStore`/`IAudioEndpointVolume`/`IAudioMeterInformation`/`IAudioClient` 手工 vtable 调用；`state` 映射 `1 active/2 disabled/4 notpresent/8 unplugged`；对无 `IAudioEndpointVolume` 的拔出端点禁止继续 QueryInterface（曾致 COM 崩溃）；仅 active 默认端点算 `supported_formats`（2/6/8 ch × 16/24/32 bit @48000）；与 `endpoint_notify._enum_lock` 共享串行锁 |
| 10 | `/api/endpoint/meter` | `*index.html:1567` | P0 | `winendpoint::meter` | query `id`（桥接不传 query，Rust 需读参数/body） | `ok`, `id`, `peak`(0..1, 4 位), `channels`, `channel_volumes[0..8]`, `balance`(-100..100 或 null) | `IAudioMeterInformation::GetPeakValue` + `IAudioEndpointVolume::GetChannelVolumeLevelScalar`；`balance` 由 `(R-L)/(R+L)*100` 推算；`we=None` 时 HTTP 500 |
| 11 | `/api/endpoint/events` | `*index.html:1681` | P0 | `endpoint_notify::poll_events` + `start()` | query `since`(默认 0), `wait`(默认 20，钳 1..25) | `ok`, `version`, `changed`, `event{version,kind,summary,at}?`, `enabled` | 长轮询，前端循环间隔 250 ms；2 s 签名轮询（默认角色 0/1/2 + 全端点 ID/state），变化事件 `kind="default"` 或 `"state"`；`Condition::wait` 分片 0.25 s；Rust 用 tokio `Notify`/`watch` + 2 s 后台任务实现，避免原生 `IMMNotificationClient` 回调崩溃 |
| 12 | `/api/session` | 未调用 | 不移植 | `winendpoint` stub | 无 | `ok:true, sessions:[], reason:"音频会话控制未启用（枚举 vtable 与本机 Windows 11 构建不一致）"`（`we` 缺失则 500） | 恒空占位，无实际会话枚举；前端 0 引用 |
| 13 | `/api/hid/status` | 未调用 | 不移植 | `hid_status::status`(32 KB) | 无 | `ok, mode:"read-only", method:"GET", generated_local, generated_monotonic_ms, policy{...}, target{vid,pid,version,manufacturer,...}, device{present,hid_interfaces_total,matched_collections,instance_prefix,hardware_id_match}, collections[3], feature{hex,bytes,baseline_hex,changed_offsets,xor_baseline_hex,cached,...}, derived{battery,buttons}, endpoint_signature, capture, errors[]` | SetupAPI 枚举 + `HidD_GetAttributes`/`HidD_Get*String`/`HidP_GetCaps` + `HidD_GetFeature(rid=237)`，200 ms 节流缓存、源码禁用词审计、抓帧文件只读摘要；`POST` 同路径恒 405 |
| 14 | `/api/hid/endpoints` | `*index.html:2341` | P2 | `hid_endpoint_map::map_endpoints` + `winendpoint::list_endpoints` | 无 | `ok`, `mode:"read-only"`, `method`, `no_hid_write`, `no_cloud_upload`, `target{vid,pid,hid_pattern}`, `hid_count`, `endpoint_count`, `matches[{confidence,source,evidence,hid{...},endpoint{id,name,state,is_default}}]`, `hid_devices[]`, `warnings[]`, `error?` | SetupAPI HID 实例枚举 + `MMDevices\Audio\{Render,Capture}` 注册表 `ContainerID`（`DEVPKEY_DEVICE_CONTAINER_ID`）与 `PKEY_Device_EnumeratorName`；四级匹配：ContainerID/hidLoc=high，VID/PID 或 USB instance=medium，token 交集=low；按 confidence+source 排序 |
| 15 | `/api/hid/battery` | 未调用 | 不移植 | `hid_battery::probe` | 无（仅能力探测、不写 HID） | `ok`, `mode:"probe (no write)"`, `collections[{collection,usage_page,in_len,out_len,feature_len,open_error?}]`, `protocol`, `last_known{percent,charge_state,status,evidence,vendor_paths}` | 只读打开 COL01..03；已知本机无可读电量通道（1480 次样本无变化、厂商 SDK 亦无返回）；真正查询走 POST |
| 16 | `/api/eqwizard` | `*index.html:2342` | P2 | `eq_wizard::steps_metadata` | 无 | `ok`, `label`, `disclaimer`, `local_only`, `no_cloud_upload`, `vendor_ai_eq:false`, `algorithm`, `band_count:10`, `frequencies_hz[10]`, `range_db:[-6,6]`, `steps[5]{id,title,question,options[4]{id,label,bands[10]}}` | 纯静态元数据，直接以 Rust 常量/JSON 资源提供 |
| 17 | `/api/asr/status` | `*index.html:2343` | P2 | `asr_local::status` | 无 | `ok`, `mode:"offline-skeleton"`, `ready:false`, `label`, `no_cloud_upload`, `no_vendor_dll_copy`, `no_remote_fallback`, `cache_roots[]`, `models{encoder,decoder,joiner,tokens}`(各 `{path,size,readable}` 或 null), `model_files_present`, `missing_model_files[]`, `archive`, `abi{library,expected_version,observed_version,symbols,opt_in,library_supplied,library_path,loaded}`, `tts{ready:false,note}`, `reasons[]` | 只读递归查找 `%APPDATA%\com.cheerstar\dailing_hub\asr_models` 与 `D:\DAILING HUB\data\asr_models` 下 4 个模型文件；仅当 `DH_ASR_LOCAL_OPT_IN=1` 且 `DH_SHERPA_ONNX_LIB` 指向已提供 DLL 时用 `LoadLibrary`/`GetProcAddress` 读 `SherpaOnnxGetVersion`；`ready` 恒 false |
| 18 | `/api/firmware` | `*index.html:1629` | P1 | `api_firmware` → `api_driver`, `hub_exe` | 无 | `hub`, `hub_found`, `latest{name,version,date,url}`, `fields:["ProjectID","ModelName","FirmwareVersion","FirmwareType"]`, `battery:null`, `battery_threshold:50`, `write_supported:false`, `note` | 依赖 `/api/driver` 的官网缓存；HUB 路径探测 `D:\DAILING HUB\dailing_hub.exe` 与两处 `Program Files` 变体；只做检测/下载/校验，无刷写 |
| 19 | `/api/userprofile` | `*index.html:1742` | P0 | `list_user_profiles`, `DH_DATA_DIR/user_profiles` | 无 | `ok`, `profiles[{name,saved_at,source_profile,playback_keys,capture_keys}]`, `dir` | 扫描 `*.json` 文件名排序并读取每张快照；坏 JSON 跳过 |
| 20 | `/api/userprofile/export` | `*index.html:1769` | P0 | `_user_path`, `_readable` | query `name`（桥接需转入参数/body） | `ok`, `name`(清洗后), `data`(完整快照 JSON)；不存在时 404 | 文件名清洗 `re.sub(r'[\\/:*?"<>\|]+',"_",name).strip()[:48]`；Rust 需同样规则防止路径穿越 |
| 21 | `/api/autoswitch` | `*index.html:1820` | P0 | `load_autoswitch`, `foreground_exe`, `PRESETS`, `api_catalog` | 无 | `ok`, `config{enabled,rules[{exe,preset}],last?{exe,preset,at,ok,error}}`, `foreground`, `presets[]` | 3 s 后台线程（`start_autoswitch`）用 `GetForegroundWindow` + `GetWindowThreadProcessId` + `OpenProcess(0x1000)` + `QueryFullProcessImageNameW` 取前台 exe 名，命中规则调用 `apply_preset` 并把结果写回 `autoswitch.json`；Rust 需同样后台循环与文件锁 |
| 22 | `/api/eqpreset` | `*index.html:1182,1335` | P0 | `list_eq_presets`, `data/eq_presets.json` | 无 | `ok`, `presets[{name,bands[10],enabled,saved_at}]`（按 `saved_at` 倒序） | 本机 JSON 存储；非 dict 条目跳过 |
| 23 | `/api/eqvendor` | `*index.html:1202` | P0 | `api_eqvendor`, `EQ2Preset.json` | 无 | `ok`, `presets[{index,gain[10],freq[],q[],filter[]}]`（按 `index` 升序） | 原厂 12 组 EQ 曲线静态 JSON |
| 24 | `/api/hub` | `*index.html:2048` | P1 | `api_hub`, `HUB_FEATURES`, `hub_exe` | 无 | `ok`, `exe`, `found`, `features[5]{id,name,status,evidence,note}`, `size?`, `mtime?` | `HUB_FEATURES` 常量描述 `ai_eq/anc/spatial/asr_tts/dongle_ota` 的 hub_only/partial 边界 |
| 25 | `/api/endpointlist` | `*index.html:1599` | P0 | `api_endpointlist`, `vendorstore.ROOT` | 无 | `ok`, `order{}`, `show{}`, `files{order,show}` | 读 `%ProgramData%\SOMIC\DAILING\EndpointListOrder.json` 与 `EndpointListShow.json`；UTF-8 BOM |
| 26 | `/api/deviceinfo` | `*index.html:1522` | P0 | `usb_info`, `hub_exe` | 无 | `ok`, `usb{ok,id,instance,rev,firmware,error?}`, `hub` | 注册表 `HKLM\SYSTEM\CurrentControlSet\Enum\USB` 下匹配 `VID_3654` 项，从 `HardwareID` 正则 `REV_([0-9A-Fa-f]{4})` 解 firmware=`major.minor` |
| 27 | `/api/i18n` | `*index.html:2229` | P0 | `api_i18n`, `data/i18n.json`, `I18N_STATE`, `UI_STRINGS` | 无 | `ok`, `lang`, `languages[]`, `displayNames{}`, `strings{}` | 内置 `UI_STRINGS` 基线，依次叠加 `strings.zh-CN`、`strings.<lang>`、`ui.zh-CN`、`ui.<lang>`；`i18n_state.json` 非法语言回落 `zh-CN`；`DH_DATA_DIR` 存在时优先 `%DH_DATA_DIR%\i18n.json`，缺文件回落安装目录 |

## 2. POST 路由全表（29 条）

> 除表中特别注明外，所有 POST 成功统一返回 `{ok: true, error: null, status: api_status()}`，失败返回 `{ok: false, error: <string>}` 并带对应 HTTP 状态码；`vendorstore` / `winendpoint` 未加载返回 500。

| # | 路由 | 使用 | 优先级 | 依赖 | 请求字段 | 响应字段/状态 | 实现难点 |
| ---: | --- | --- | --- | --- | --- | --- | --- |
| 1 | `/api/gain` | `*index.html:1267` | P0 | `apply_settings`, `cli("set", encode(d))` | `percent`(0..200, 钳制) | `ok`, `error`, `status` | 读状态 → `decode` → `strength10=round(percent*10)` → `encode` → `cli set`；写入失败提示“写入失败（需要管理员权限）” |
| 2 | `/api/bypass` | `*index.html:1292` | P0 | `apply_settings` | `enabled: bool` | 同上 | `encode` bit4；其余位域原样保留 |
| 3 | `/api/drc` | `*index.html:1275,1284` | P0 | `cli("drc", ...)`, `get_status_raw` | `enabled: bool`, `mode`(1..4 钳制) | 同上 | `code = (mode+1) if enabled else 0`（code 1=默认曲线，2..4=模式 1..3）；**CLI 可能返回 error 5 但 bits29..31 已写入**，必须以回读 `settings>>29 & 7 == code` 判定成功，否则报“DRC 写入未生效：回读 code=%d，期望=%d” |
| 4 | `/api/eq` | `*index.html:1154,1302` | P0 | `eq_unit`, `cli("eq", ...)` | `enabled: bool`, `bands[10]`（每项 -6..6 钳制，不足补 0） | 同上 | 用 `eq_unit()` 把归一化 dB 乘刻度（1 或 100）取整调用 `cli eq 0\|1 <10 ints>`；**与 `/api/eqvendor/apply`、`/api/vendor/eq_sync` 的刻度策略不同**，见 §4 |
| 5 | `/api/preset` | `*index.html:1360,1411,1873` | P0 | `apply_preset`, `apply_settings`, `cli("drc"/"eq")`, `vendorstore` | `name: string` | `ok`, `error`, `name`, `vendor_synced`, `apo_ok`（200/400） | 内置 4 预设或 `api_catalog().vendor_profiles` 厂商档位；依次写 gain、drc、eq（eq 乘 `eq_unit()`，内置预设 eq 为 dB），若 `vs` 且为厂商档位则同步写 `EffectStatus`（`EqBnad1..10` 钳 -12..12 + 开关，tag=`dh-preset`, scope=`playback`），此时即使 APO 失败也可 `ok:true` 并提示“已同步厂商存储 · APO 写入失败（需管理员）” |
| 6 | `/api/eqpreset/save` | `*index.html:1193` | P0 | `_eq_store/_eq_write` | `name`(trim, 截断 32 字符), `bands[10]`(-6..6, 1 位小数), `enabled`(默认 true) | `ok`, `name`, `bands`, `overwrite`, `count` | `.tmp` + `os.replace` 原子写 `data/eq_presets.json` |
| 7 | `/api/eqpreset/delete` | `*index.html:1345` | P0 | `_eq_store/_eq_write` | `name` | `ok`, `name`, `count`（不存在 400） | 同上 |
| 8 | `/api/eqpreset/apply` | `*index.html:1330` | P0 | `apply_eq_preset`, `eq_unit`, `cli("eq")`, `vendorstore` | `name` | `ok`, `name`, `bands`, `enabled`, `apo_ok`, `vendor_synced`, `error` | 存盘 dB（-6..6）→ APO 用 `x*eq_unit()`；厂商同步用 `round(x)` 钳 -12..12（tag=`dh-eqpreset`, `live_only:true`, scope=`playback`）；`ok = apo_ok OR vendor_synced` |
| 9 | `/api/eqvendor/apply` | `*index.html:1215` | P0 | `apply_vendor_eq`, `eq_unit`, `cli("eq")`, `vendorstore` | `index: int`(0..11，非法 400) | `ok`, `index`, `bands`, `enabled`, `apo_ok`, `vendor_synced`, `error` | 取 `EQ2Preset.json` `Gain` 钳 -12..12；APO 写入时对 `x` 再钳 -6..6 后乘 `eq_unit()`；厂商同步 `round(x)` 钳 -12..12（tag=`dh-eqvendor`）；`enabled=any(abs(v)>0.01)` |
| 10 | `/api/vendor/prop` | `*index.html:2165` | P0 | `vendorstore::set_props` | `props: {key: int}`, `live_only`(默认 true), `profile: string?` | `ok`, `written[]`, `backups[]`, `hashes{Profiles.json}` | 写前 `backup("dh-api")` 复制 4 个文件到 `data\vendor_backup\dh-api-<时间戳>`；`live_only` 遍历 `EffectStatus\*.json` 更新 `Properties`；`profile` 指定时仅覆盖已存在的同键（按 `scope` 选择）；无 `scope` 参数，写全部 effect_status |
| 11 | `/api/vendor/eq_sync` | `*index.html:2033` | P0 | `vendorstore::profile_eq/set_props`, `eq_unit`, `cli("eq")` | `to`: `"vendor"`（默认）或 `"apo"`；`live_only`, `profile` | `to="vendor"`: `ok`, `written`, `backups`, `hashes`, `eqbnad[10]`；`to="apo"`: `ok`, `error`, `profile`, `eqbnad[10]`, `apo_raw[10]`, `unit` | 双向刻度不同：`apo→vendor` 用 `apo_eq_to_vendor(raw/unit)`（round 后钳 -12..12）；`vendor→apo` 用 `vendor_eq_to_apo(eqbnad, unit)`（沿用当前刻度，不额外钳 -6）；全 0 档位返回 400 |
| 12 | `/api/module` | `*index.html:1967` | P0 | `MODULE_SPEC`, `module_lookup`, `vendorstore::set_props` | `id`, `values: {key: num}`, `live_only`(默认 true), `profile: string?` | `ok`, `written`, `backups`, `hashes`, `module`, `props`（200/400） | 只接受 `MODULE_SPEC` 中该模块白名单键，统一 `round(float(v))` 转 int；tag=`dh-mod-<id>`；`scope` 由模块定义（playback=Headphone / capture=Microphone 文件） |
| 13 | `/api/vendor/profile` | `*index.html:2152` | P0 | `vendorstore::set_active_profile` | `name: string` | `ok`, `current`, `backups[]`, `hashes{Settings.json}` | `backup("profile")` 后改 `Settings.json::CurrentProfileName`；Rust 需保持与厂商程序同目录同 BOM 兼容 |
| 14 | `/api/endpoint/default` | `*index.html:1540` | P0 | `winendpoint::set_default` | `id: string` | `ok`, `roles[{role,hr,ok}]`, `error` | `IPolicyConfig::SetDefaultEndpoint` 对 console/multimedia/communications 三角色逐一调用，要求全部成功（CLSID_CPolicyConfigClient 私有接口） |
| 15 | `/api/endpoint/volume` | `*index.html:1541,1549` | P0 | `winendpoint::set_volume` | `id`, `percent?`(0..100), `mute?: bool` | `ok`, `error` | `IAudioEndpointVolume::SetMasterVolumeLevelScalar(percent/100)` / `SetMute`；二者可单独传 |
| 16 | `/api/endpoint/state` | `*index.html:1542` | P0 | `winendpoint::set_enabled` | `id`, `enabled: bool`, `restart`(默认 false；前端恒 true) | `ok`, `error`, `device_state`, `restarted`, `note` | 需管理员；从 device id 尾段取 GUID，写 `HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\MMDevices\Audio\Render\<guid>\DeviceState`（启用=1，禁用=0x10000001）；`restart` 时 PowerShell `Restart-Service AudioEndpointBuilder -Force; Restart-Service Audiosrv -Force`（40 s 超时） |
| 17 | `/api/endpoint/balance` | `*index.html:1558` | P0 | `winendpoint::set_balance` | `id`, `balance`(-100..100) | `ok`, `left`, `right`, `error` | 要求 ≥2 通道；读主音量标量后 `left=master*(1-max(0,b))`, `right=master*(1-max(0,-b))`，写 `SetChannelVolumeLevelScalar(0/1)`；返回百分比 1 位小数 |
| 18 | `/api/endpointlist` | `*index.html:1621` | P0 | `save_endpointlist` | `order: {DeviceNN: endpoint_id}`, `show: {endpoint_id: 0\|1}` | `ok`, `backup`, `order`, `show`（200/400） | 两对象各 ≤64 项；先复制两个原文件到 `vendor_backup\endpointlist-<时间戳>`，再 `.tmp` + `os.replace` UTF-8 BOM 写入 |
| 19 | `/api/userprofile/save` | `*index.html:1789` | P0 | `save_user_profile`, `api_status`, `vendorstore` | `name` | `ok`, `name`, `path`, `playback_keys`, `capture_keys` | 对当前 `effective_profile` 快照 `playback`/`capture` + `apo{gain,drc,eq,bypass}`；名称清洗后写 `user_profiles\<safe>.json` |
| 20 | `/api/userprofile/apply` | `*index.html:1765` | P0 | `apply_user_profile`, `vendorstore::set_props`, `apply_settings`, `cli("drc"/"eq")` | `name`, `profile?: string` | `ok`, `name`, `target`, `steps{playback?,capture?,gain?,drc?,eq?}`, `error` | 分别回写 playback/capture（tag=`dh-userprofile`）与 APO 三项；**`ok` 仅取决于 `playback` 或 `capture` 厂商写入成功**，APO 步骤失败只体现在 `steps` |
| 21 | `/api/userprofile/delete` | `*index.html:1778` | P0 | `_user_path` | `name` | `ok`, `name`（不存在 404） | 删除前同样名称清洗 |
| 22 | `/api/userprofile/import` | `*index.html:1801` | P0 | `import_user_profile` | `name?`, `data: {name?,source_profile?,playback?,capture?,apo?}`, `apply: bool` | `ok`, `name`, `path`, `apply?` | `data` 必须是对象；`apply:true` 时嵌套调用 `apply_user_profile` |
| 23 | `/api/autoswitch` | `*index.html:1838` | P0 | `load_autoswitch/save_autoswitch` | `enabled?: bool`, `rules?: [{exe,preset}]`（最多 50 条） | `ok`, `config` | `exe` 做 `basename`，丢弃 `exe` 或 `preset` 为空的规则；只更新请求中出现的字段 |
| 24 | `/api/firmware/inspect` | `*index.html:1650` | P1 | `inspect_firmware` | `path: string` | `ok`, `path`, `name`, `size`, `sha256`, `ext`, `metadata{4 字段}`, `metadata_complete`, `note`（不存在 400） | 分块 1 MiB SHA256；读前 4 MiB 按 `latin-1` 与 `utf-16-le` 解码，正则 `Field["']?\s*[:=]\s*["']?([A-Za-z0-9._\-]{1,48})` 提取 4 字段；纯只读校验，不刷写 |
| 25 | `/api/i18n/set` | `*index.html:2243` | P0 | `i18n_data`, `I18N_STATE` | `lang: string` | `ok`, `lang`（不支持 400） | 校验 `lang ∈ i18n.json::locales`（或默认 `["zh-CN"]`），原子写 `i18n_state.json` |
| 26 | `/api/hid/battery` | 未调用 | 不移植 | `hid_battery::query` | 无 | `ok`, `mode`, `frame`, `write`, `frames_seen`, `vendor_frames[]`, `decoded{percent,charge_code,charge_state}?`, `reason`（失败 HTTP 202） | **唯一写 HID 的接口**：COL02 rid=2 发送 64 B 探测帧 + 4 s 监听 `55 65 PP CC`；本机实测无响应，前端 0 引用 |
| 27 | `/api/hid/status` | 未调用 | 不移植 | 无 | 任意 | 恒 `{"ok": false, "error": "method not allowed"}` HTTP 405 | 仅方法守卫 |
| 28 | `/api/session` | 未调用 | 不移植 | `winendpoint::set_session` | `pid: int`, `endpoint_id`, `percent?`, `mute?` | `ok`, `error` | `ISimpleAudioVolume` 按 PID 设置会话音量；前端 0 引用，后端 `GET` 恒空 |
| 29 | `/api/eqwizard` | `*index.html:2313` | P2 | `eq_wizard::recommend` | `answers: {step_id: option_id}`, `gain`(默认 0.85，钳 0.2..1.5) | `ok`, `label`, `disclaimer`, `local_only`, `no_cloud_upload`, `vendor_ai_eq:false`, `algorithm`, `frequencies_hz`, `range_db`, `answers[{step,title,option,label}]`, `bands[10]`(-6..6, 2 位), `explanation`（400 若未知键/选项或空答案） | 5 步确定性偏置线性叠加 × `gain`，相邻 0.15/0.70/0.15 平滑、端点 0.85/0.15，钳 -6..6，`abs(x)<0.05` 归零；纯本地算法，非厂商 AI_EQ |

## 3. 前端真实调用 vs 后端多余暴露

### 3.1 前端真实调用清单（50 条 `(method, path)`）

| 分组 | GET | POST |
| --- | --- | --- |
| 概览/核心 | `/api/status`, `/api/presets`, `/api/devices`, `/api/driver`, `/api/i18n` | `/api/gain`, `/api/bypass`, `/api/drc`, `/api/eq`, `/api/preset`, `/api/i18n/set` |
| 均衡器 | `/api/eqpreset`, `/api/eqvendor` | `/api/eqpreset/save`, `/api/eqpreset/delete`, `/api/eqpreset/apply`, `/api/eqvendor/apply` |
| 端点/设备 | `/api/endpoint`, `/api/endpoint/meter`, `/api/endpoint/events`, `/api/deviceinfo`, `/api/endpointlist`, `/api/firmware` | `/api/endpoint/default`, `/api/endpoint/volume`, `/api/endpoint/state`, `/api/endpoint/balance`, `/api/endpointlist`, `/api/firmware/inspect` |
| 配置档/自动切换 | `/api/userprofile`, `/api/userprofile/export`, `/api/autoswitch`, `/api/vendor` | `/api/userprofile/save`, `/api/userprofile/apply`, `/api/userprofile/delete`, `/api/userprofile/import`, `/api/autoswitch` |
| 参数库/厂商 | `/api/catalog`, `/api/modules`, `/api/led`, `/api/hub` | `/api/module`, `/api/vendor/prop`, `/api/vendor/profile`, `/api/vendor/eq_sync` |
| HUB 新能力 | `/api/hid/endpoints`, `/api/eqwizard`, `/api/asr/status` | `/api/eqwizard` |

### 3.2 后端多余暴露（前端 0 调用，6 条 / 3 个路径）

| 方法 + 路径 | Python 实现 | 建议 |
| --- | --- | --- |
| `GET /api/session` | `server.py:1181`，恒返回空 `sessions` + 说明字符串 | 不移植；如外部工具依赖，仅保留同文案 stub |
| `POST /api/session` | `server.py:1439` → `winendpoint::set_session`（`ISimpleAudioVolume`） | 不移植；若后续开放应用音量，单独设计 P2 command |
| `GET /api/hid/status` | `hid_status.py`（32 KB）全量 SetupAPI/HID Feature 快照 + 源码审计 + 抓帧摘要 | 整模块不移植 |
| `POST /api/hid/status` | `server.py:1242` 恒 405 | 不移植 |
| `GET /api/hid/battery` | `hid_battery.py::probe`（能力探测，不写 HID） | 整模块不移植 |
| `POST /api/hid/battery` | `hid_battery.py::query`（唯一写 HID 帧；本机实测无响应） | 整模块不移植 |

## 4. 共享原生/文件合约（Rust 实现要点）

| 合约 | 关键常量/规则 | 风险与对策 |
| --- | --- | --- |
| `spectral_apo_runtime.exe` CLI | `status` 输出 JSON；`set <uint32>`；`drc <0\|1> <code>`；`eq <0\|1> <10 ints>`；15 s 超时；浮点整数参数去 `.0` | `cli` 通过 `Program Files\SpectralAudio\*\` 探测；`drc` 写入需**回读 settings bits29..31 确认**；写操作常因非管理员失败，须保留厂商存储降级路径 |
| settings 32 位位域 | bit0..1 + bit15 `game`；bit2..3 + bit16 `level`；bit4 `bypass`；bit5..14 `gain`；bit17..26 + bit27 `strength10`（bit27=0 时强制 1000）；bit29..31 `drc code` | 编码/解码必须对称，未触及位保持原值；`strength10=1000` 表示默认，不写 bit27 |
| EQ 单位 | `eq_unit()`：当前 raw bands 有 `abs>6` → 100.0，否则 1.0 | 前端始终 ±6 dB；`POST /api/eq` 与 `eqpreset/apply` 乘 `eq_unit()`，`eqvendor/apply` 先钳 ±6 再乘，`vendor/eq_sync` 双向保留各自刻度；混用会导致音量差 100 倍 |
| 厂商存储目录 | `C:\ProgramData\SOMIC\DAILING`（`SOMIC_DAILING_ROOT` 可覆盖）；`Profiles.json`, `Settings.json`, `EffectStatus\EffectStatus_*_{Headphone,Microphone}.json`, `EndpointList{Order,Show}.json` | UTF-8 BOM 读取、`.tmp` + `os.replace` 原子写、按 tag 备份至 `DH_DATA_DIR\vendor_backup\<tag>-<YYYYMMDD-HHMMSS>`；`EffectStatus` 按 `Headphone`/`Microphone` 文件名区分 scope |
| `data` 可写目录 | `DH_DATA_DIR` 或 `app\data`；`user_profiles/`, `eq_presets.json`, `autoswitch.json`, `i18n_state.json`, `vendor_backup/` | Tauri 安装版应指向 `%LOCALAPPDATA%` 等可写位置；`i18n.json` 缺文件时回落安装包目录 |
| COM 端点枚举 | `winendpoint.py`(22 KB) + `endpoint_notify.py`(6 KB) 手工 vtable；线程需 `CoInitializeEx(COINIT_APARTMENTTHREADED)` + `CoUninitialize`；枚举与通知共用 `_enum_lock` | Windows-rs `windows::Win32::Media::Audio` 可替代手写 vtable，但需保留“拔出端点不 QueryInterface”、三角色默认、2 s 签名轮询、无 `IMMNotificationClient` 回调的实测约束 |
| 后台任务 | `dh-autoswitch` 3 s 前台检测；`dh-endpoint-watch` 2 s 签名轮询 + 长轮询条件变量 | 需在 Tauri setup 启动、退出时 stop；Rust 用 tokio 任务 + `Arc<RwLock<...>>` + `Notify` |
| 静态数据资源 | `app/data/vendor/{DefaultProfiles,EQ2Preset,LEDColorArrayConfig,Settings,HeadTracking}.json`, `docs/features.json`, `app/data/i18n.json`, `MODULE_SPEC`(19 模块), `PRESETS`(4), `LED_MODES`(4), `HUB_FEATURES`(5), `UI_STRINGS`(38) | 统一打包为 Tauri 资源并在启动时解析；常量中的占位符键名须与 Python 版本逐字一致，否则读写不命中 |
| HTTP/桥接遗留 | 原 `127.0.0.1:8737` + CORS `*` + HTTP/1.1 `Content-Length`；HTML 顶部已桥接为 `invoke("api_get_*"/"api_post_*", { body })` | Rust command 命名须与 `/api/<seg>/<seg>` 一一对应（`-`→`_`）；3 个带 query 的 GET 路径（`endpoint/meter`, `endpoint/events`, `userprofile/export`）需在 Rust 侧兼容从参数/body 读取 |
