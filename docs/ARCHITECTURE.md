# ARCHITECTURE — 本地音频编排层

## 0. 设计前提

| 约束 | 结论 |
|---|---|
| 自研内核态虚拟声卡需 EV 代码签名 + WHQL/Attestation 签名 | 个人项目不可行，不重写 `RAPOO_VE3.sys` |
| 第三方授权组件不可再分发 | 仓库不打包、不分发 `CmApoIce.dll` / `RAPOO_VE3.sys`，只检测与调用 |
| 已有可用控制面 | 复用已装虚拟设备 + 已装 APO，本项目只做控制面（编排层） |
| 合规边界 | 不注入游戏进程、不读游戏内存、不模拟输入；只操作音频端点与 APO 参数 |

## 1. 分层

```text
UI（静态前端 / 托盘菜单）
  │ Tauri IPC（invoke → dispatch），进程内，无端口无子进程（0.4.0 起）
Rust 内核（同一个 exe，普通权限）
  │
适配层（Provider 统一接口：status / apply / restore / verify）
  ├─ SpectralAudioProvider ── spectral_apo_runtime.exe（stdout JSON）
  ├─ EndpointProvider ─────── WASAPI 枚举、默认端点、设备状态
  └─ VE3Provider ──────────── 检测 RAPOO_VE3.sys / INF / CmApoIce 安装态
```

| Provider | 输入 | 输出 | 写操作 |
|---|---|---|---|
| SpectralAudio | 子命令 + 参数 | `status` JSON（settings/slots/drc/eq） | `set` / `drc` / `eq` / `init` |
| Endpoint（WASAPI） | 端点 id | 名称、状态、是否默认、是否 VE3 | 无（只读） |
| VE3 | 安装目录与注册表 | 驱动/APO/扩展 INF 是否就位 | 无（只读） |

## 2. settings 位域打包（uint32）

| 位 | 字段 | 宽度 | 取值 | 备注 |
|---|---|---|---|---|
| 0–1 | gameId 低位 | 2 | 0–3 | 与 bit13 组成 gameId |
| 2 | level 低位 | 1 | 0/1 | 与 bit14 组成 level |
| 4 | bypass | 1 | 0/1 | 直通开关 |
| 5–14 | gainMilli | 10 | 0–1000 | 增益千分比 |
| 13 | gameId 高位 | 1 | 0/1 | 与 gain 位重叠 |
| 14 | level 高位 | 1 | 0/1 | 与 gain 位重叠 |
| 15–16 | 未解出 | 2 | — | 实测 bit16 常为 1，仅透传 |
| 17–26 | strength×10 | 10 | 0–1000 | 强度千分比 |
| 27 | strength 有效标志 | 1 | 0/1 | 置 1 时强字段生效 |
| 29–31 | drc | 3 | 0–7 | 启用位 + 模式 |

写入规则：settings 整字重算后一次写入，禁止按位 OR 修改（bits13/14 被 gain、gameId、level 共用，逐位改会互相污染）；写后立即回读比对，不一致即判失败；EQ 不在 settings 内，走独立通道与 revision。

实测对齐：

| 场景 | settings | 拆解 |
|---|---|---|
| 100% 强度 | 97,538 | `1000<<5`=32,000 + bit1 + bit16 |
| 75% 强度 | 89,538 | 与上行差值 8,000 = `250<<5`，确认 gain 起于 bit5 |
| gain 100% + strength 75% + bypass + gameId=2 | 232,619,282 | 32,000 + `750<<17`=98,304,000 + bit27=134,217,728 + bit4=16 + bit1=2 + bit16=65,536 |

## 3. API 契约（进程内 dispatch，命令名 `api_get_*` / `api_post_*`）

> 0.4.0 起不再有 HTTP 层：`app/web/index.html` 顶部把 `fetch("/api/x/y")` 重写成
> `invoke("api_post_x_y", { body, query })`，由 `src-tauri/src/lib.rs::dispatch` 分发。
> 下表保留字段契约（历史 HTTP 方法与路径一一对应），方法列仅作语义说明。

| 方法 | 路径 | 请求体 | 响应（200） |
|---|---|---|---|
| GET | `/api/status` | — | `{ok, provider, endpoint:{id,name}, apo:{dll_sha256,settings,gain_pct,strength_pct,bypass}, drc:{enabled,mode}, eq:{enabled,revision,bands[10]}, verify:{complete,audiodg_processing_verified,gain_ratio,latency_verified}}` |
| PUT | `/api/gain` | `{percent:0–100}` | `{settings, gain_pct, gain_ratio}` |
| PUT | `/api/drc` | `{enabled:bool, mode:0–4}` | `{drc, settings}` |
| PUT | `/api/eq` | `{enabled:bool, bands[10]:-100–100, frequencies_hz[10]}` | `{eq:{enabled,revision,bands}}` |
| GET/PUT | `/api/preset` | `{name}` / `{name, gain, strength, drc, eq}` | `{preset, applied:[...]}` |
| GET | `/api/devices` | — | `[{id,name,state,is_ve3,has_apo,is_default}]` |
| PUT | `/api/bypass` | `{enabled:bool}` | `{bypass, settings}` |
| GET/PUT | `/api/models` | — / `{game,level}` | `[{game,level,available}]` / `{selected,available}` |

通用约定：错误体 `{ok:false, error:{code,message,hint}}`；400 参数越界、409 provider 未就绪、424 APO 会话失效、500 CLI 非零退出；写接口同步等待回读校验后返回，超时 3 s；`models` 当前仅 `(game=2, level=4)` 可用。

### 3.1 启动与访问控制

| 阶段 | 动作 | 失败处理 |
|---|---|---|
| 启动 | 读 `install.json` 取端点与 DLL 哈希 → 探测 CLI → 只读采集一次 `status` | 哈希不符或端点缺失：以 degraded 模式起服务，仅提供 `/api/status`、`/api/devices` |
| 绑定 | 无监听端口；IPC 只在本进程内可达，写操作依赖 Windows 权限（非管理员返回结构化 `error 5`） | 越权提示回 UI |
| 退出 | 不还原、不重置参数，保持用户当前音效状态 | — |

## 4. 失败与回滚

| 场景 | 检测信号 | 动作 | 恢复判据 |
|---|---|---|---|
| APO 会话失效 | `latest-runtime` 实例全零 / `session.json.phase=inactive` / `owner_pid` 与进程不符 | 重跑 `init`；仍失败提示重启 audiodg，不自动结束进程 | `slots_used>0` 且 settings 回读等于期望 |
| 增益校验不达标 | `verify.gain_ratio` 偏离目标 >5% | 回写上一次成功的 settings 整字 | 连续两次测量在容差内，否则置 bypass |
| 设备切换 | `/api/devices` 默认端点 id 变化 | 重新绑定 endpoint，读取 `endpoints\{guid}\original-effects.json` 快照，旧端点不自动改写 | 新端点 `audiodg_processing_verified=true` |
| 恢复原音 | 用户触发「还原」 | 依 `original-effects.json` 逐值恢复 `FxProperties` 的 CompositeMFX 槽位，再调用 runtime 还原路径 | 效果链与快照逐项一致，settings=0 |
| CLI 卡死 | >3 s 无输出 | 结束子进程，provider 标记 degraded，缓存转只读 | 下次 `status` 正常 |

## 5. 路线图

| 版本 | 范围 | 出口条件 |
|---|---|---|
| v0.1 | 只读：status / devices / models 映射 | 三接口可展示，全程无注册表写入 |
| v0.2 | gain / bypass 写入 + 回读 | 100%↔75% 切换的 settings 与实测字一致 |
| v0.3 | drc / eq（含 revision 冲突重试） | 10 段 EQ 写入后 revision 单调递增 |
| v0.5 | preset 本地存储与切换 | 冷启动可恢复上次 preset |
| v0.8 | 设备热插拔、会话自愈、错误面板 | 拔插 10 次无残留效果链 |
| v1.0 | 安装包（不含第三方组件，安装时检测）+ 诊断导出 | 干净机安装后成功检测并驱动已装 APO |

## 6. 未决项

| 项 | 现状 |
|---|---|
| 延迟验证 | `latency_verified=false`，自检 `Latency capture quality check failed.` |
| 模型覆盖 | `models` 仅 `(2,4)` 可用 |
| 位域预留位 | bit15/16 语义未知 |
| EQ 频点 | 实测 `frequencies_hz` 全 0，频点映射未确认 |
