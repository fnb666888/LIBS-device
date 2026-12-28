# LIBS 双机部署与巡检数据流

同一个 GitHub 仓库 `fnb666888/LIBS-device` 有两条独立开发分支。**运行目录不是源码树**。现场安装了编译产物、脚本和本地配置，不能根据同名旧文件或目录推断当前运行版本。核对依据为 Windows 进程实际路径、启动角色、计划任务、接口回读与归档。

## 工控机：执行仪器业务

| 现场进程或文件 | 仓库分支与入口 | 执行职责 |
| --- | --- | --- |
| `%USERPROFILE%\libs\ipc-inspection-v3\businessd.exe` | `feature/ipc-inspection` · `src/src/businessd/main.cpp`、`src/src/business/app/runtime.cpp`、`facade.cpp` | 开机独立运行，独占串口和光谱仪 SDK。通过本机命名管道 `libs-production` 提供服务。 |
| 同一进程中的巡检协调器 | `src/src/business/app/inspection.cpp`、`inspection_policy.cpp`、`motor_control.cpp` | 处理 A/B 来料开始与结束、位置转换、关激光后移位、到位判矿、计时与分轮。状态 `idle` 只说明巡检停用。 |
| 同一进程中的驱动、门禁与采集 | `src/src/devices/`、`src/src/protocols/`、`src/src/business/readiness/`、`src/src/business/measurement/` | SU300、激光、光谱、测距、空调和灯。启停与开闸复核、光谱缓存、写盘及预测调度都在此执行。 |
| `ipc-inspection-v3\ui\libs-spectrum-ui.exe` | `feature/ipc-inspection` · `ui/src/main_window.cpp`、`parameter_page.cpp`、`calibration_panel.cpp`、`pipe_client.cpp` | 登录启动的 Qt 窗口：左右标定、调参、信号预览、操作与实时光谱。关闭 UI 不会停止后台。 |
| `libs\algorithms\predict_worker.py` 和 `libs\python\python.exe` | `feature/ipc-inspection` · `src/algorithms/`、`measurement/prediction/model_inference.cpp` | 按需启动的本地矿石成分模型，区别于笔记本的故障诊断模型。现场脚本文件与仓库版校验不一致，未做等价性确认。 |
| `%LOCALAPPDATA%\LIBS-DX-Monitor\libs-dx.exe telemetry-send` | `feature/anomaly-monitoring` · [relay.rs](../src/telemetry/relay.rs)、[ipc.rs](../src/telemetry/ipc.rs)、[captures.rs](../src/telemetry/captures.rs)、[wire.rs](../src/telemetry/wire.rs) | 独立只读发送服务。查询 `status`、`device_diagnostics/read`、`measurement_status`、`spectrum_stream/status`、`param_get`。从本地已落盘光谱计算强度。 |

工控机根目录 `%USERPROFILE%\libs` 下 `site.json` 为设备连接，`data/parameters.json` 为工艺参数，`data/inspection.json` 为巡检标定，`data/inspection.hold` 为人工停用或故障保持，`data/run.jsonl` 为事件记录。`data/captures/A`、`B` 和 `data/predictions/A`、`B` 分别存储原谱和成分结果。地址预设 `data/feed-preview-profiles.json` 供参数页选择，保存后静止预览与自动巡检共用 `data/inspection.json` 的收发地址。目录名中的 v3 是安装路径，不能代替对实际版本的核查。

## 笔记本：值守、交互和信号模拟

| 现场进程或文件 | 仓库分支与入口 | 执行职责 |
| --- | --- | --- |
| `%LOCALAPPDATA%\LIBS-DX-Monitor\libs-dx.exe telemetry-watch` | `feature/anomaly-monitoring` · [watch.rs](../src/telemetry/watch.rs)、[agent.rs](../src/telemetry/agent.rs) | 在组网接口接收心跳、设备快照和 LDX2 帧，验证、归档并做规则巡检。 |
| 同一个 Rust 服务 | [context.rs](../src/telemetry/context.rs)、[reply.rs](../src/telemetry/reply.rs)、[physics.rs](../src/telemetry/physics.rs)、[watch_provider.rs](../src/telemetry/watch_provider.rs)、[watch_cases.rs](../src/telemetry/watch_cases.rs) | 证据、物理约束、问答、模型接入、故障候选与工单。按授权配置使用模型，设备控制不依赖云端。 |
| `desktop\libs-dx-agent.exe` 和 `workspace\*.js` | [agent.cpp](../desktop/agent.cpp)、[main.ts](../webapp/src/main.ts)、[evidence.ts](../webapp/src/evidence.ts)、[fault-map.ts](../webapp/src/fault-map.ts) | WebView2 桌面窗口和 TypeScript 工作台。另有 `desktop\libs-dx-monitor.exe` 备用 Qt 客户端，不能把它当作工控机的 Qt 程序。 |
| `%LOCALAPPDATA%\LIBS-Feed-Preview-v3\FeedABEvent.exe` | `feature/ipc-inspection` · `deploy/ipc-inspection/FeedPreview.cs` | 独立的 A/B 来料测试工具。发出 `test:true`，只进标定预览，不下发运动或出光命令。工控机安装包带有源码不表示工具在工控机运行。 |

## 四条不同的数据链路

1. **工控机本机**：Qt ↔ 命名管道 ↔ `businessd` ↔ 设备。现场控制依据本机实时回读，不等网络巡检。
2. **工控机 → 笔记本**：`telemetry-send` → Tailscale TCP 8791。每分钟 `POST /v1/ipc` 带主机状态和同一次设备快照；每半小时 `POST /v1/frames` 上传独立 LDX2 正式帧，掉线补传，匹配归档回执后才清理。`/v1/preview` 仅用于首次接入预览。
3. **笔记本本机**：WebView2 ↔ `127.0.0.1:8792`。默认 `GET /v1/status?current=1` 读取最新分钟 `current.json`，采样时间或接收时间超过 100 秒即不显示为当前状态；`/v1/context?live_at=...` 与 `/v1/ask` 用同一采样时间。若读数已换帧则提示刷新。指定 `start` 回看归档，模型自动复核与工单仍以正式半小时帧为准。
4. **笔记本 → 工控机**：测试工具经 Tailscale 或网线 UDP 45130 发送 A/B 开始、结束事件。每个事件发一次，单独回执。没有持续来料心跳；与每分钟设备回传是不同方向、不同目的的两件事。

笔记本 `data/telemetry/<站号>/` 下的 `ipc.json`、`current.json`、`preview.json`、`frames/`、`cloud/`、`cases.json` 分别表示主机心跳、分钟观测、首次预览、正式帧、模型复核、工单。当前回传程序只发送光谱强度摘要，不从历史 `captures` 目录读取当前状态。既有文件不作为当前回传原谱的证据。

## 区分未收到信号与设备读取失败

- 先看笔记本本机状态接口的 `fresh`、`sample_at`、`received` 和 `link.missed`。`fresh=true` 只代表分钟快照及时收到，仍需检查 `ipc.businessd_reachable` 与当次 `errors`。本机 8792 接口由工作台附带 `X-Libs-Monitor: local` 请求头访问；直接粘贴到地址栏可能得到 403。
- 如果 `status` 报 Windows 231，表示本机业务管道实例正忙。工控机发送程序只在建立连接时短暂等待，最多 6 次、合计 550 ms，仍在单次查询 4 秒超时内。恢复后读当次数据，记录恢复日志；若仍忙，保留原错误及缺测状态。已发送的查询不重放。
- 笔记本模拟器收不到回执时，检查工控机「仪器参数 → 来料联调」是否显示「监听中 · 仅预览」，并核对收发地址、端口和时间。`businessd` 在已配置的地址上常驻监听，退出 Qt、离开参数页、保存非网络标定均不会中断。`status.inspection.feed_input` 显示实际绑定状态与最近 8 条已受理事件，`ack_sent` 仅说明本机已发送回执。模拟器只发测试事件，一条开始、一条结束；启用自动巡检后，旧信号清空，需重新发送正式事件。
