# LIBS-DX · 整机监控

Windows 工控机运行 `telemetry-send`，笔记本运行 `telemetry-watch`。同一个 Rust 可执行程序包含两个角色和独立的网页监控台，不提供仪器控制命令。沿用主程序的 `businessd`：不打开串口、启动采集或加载 AvaSpec SDK。关闭笔记本窗口不影响接收服务。

## 值守 + 交互

借鉴 LaserDX 的常驻层和沟通层，两个入口始终共享所选时段、原始帧和证据。界面不使用客户或地区标签。

- **值守**：后台每半小时处理新的状态帧，自动执行 S0 规则、S1 连续样本复核，有授权的模型配置时运行 S2 异步分析。S1 是连续性规则，不把其他激光器的仿真模型当作本机判定。IPC 的心跳和最后一次正式归档分别显示。
- **交互**：从值守页提问或打开“与 S2 沟通”，按当前窗口查数、解释、追问及转工单。会话以浏览器本地记录保存，最近 30 个会话每个最多 12 轮。切换历史会话会切回原来的帧。模型未启用时仅提供本地预设读数查询和规则结果。
- **调查工单**：对满足确认条件的异常按设备和规则自动跟踪，也可手工创建。保留开始时的时段与证据、后续复核、现场检查结果。连续恢复标记为待确认，不能代替人工关闭。处理记录存放于接收站数据目录 `cases.json`。
- **API 与模型**：在笔记本本机界面选择 DeepSeek 或兼容 Chat Completions 的接口。填写地址、模型 ID 与 API Key，测试只发无设备数据的格式探针。勾选允许发送证据，选择是否自动分析新帧，保存后立即生效。可在值守页手动分析已归档帧。密钥使用 Windows DPAPI 机器范围保护并保存在受限目录，GET 不返回密钥；切换地址需要重新输入密钥。已保存的 `provider.json` 优先于 TOML。此界面也可查询 IPC、状态，下载 OpenAPI。

## 使用界面

在笔记本桌面打开 **LIBS-DX 整机监控**，或在该机浏览器进入 `http://127.0.0.1:8792/`。页面每 30 秒检查一次服务器中是否有新的归档，设备状态按半小时回传，页面刷新不等同于重新采集。

- **整机监控**：读六类设备连接与关键数值，点开卡片查看明细。下方显示最近已存光谱和选定时段的温度、距离、频率、放电计数或置信度趋势。光谱和状态快照各自显示自己的时间，零湿度读数标注待核。
- **光谱归档**：选择采集时刻和通道，移动鼠标读取波长与强度，下载源文件。新旧通道按每次实际归档数据解析。
- **异常与巡检**：按帧列出异常时间、证据、出现次数、恢复情况和核查建议。默认本地规则及简短查数；启用 S2 后可按已归档帧自动复核和追问。模型无设备控制工具。
- **回传记录**：选择半小时窗口和逐分钟快照，展开各分组。下载逻辑 JSON 或重新编码的 LDX2 帧。尚未归档的首条预览与正式窗口分开，不补造安装前的读数。

## 数据流与判断

发送器读取 `status`、`device_diagnostics/read`、`measurement_status`、`spectrum_stream/status`、`param_get` 和系统已枚举串口。每分钟一个缓存快照。参考 `src/telemetry/relay.rs` 的查询白名单。`settings` 是设定值；以 `diagnostics` 为实际回读来源。`status.health.opened` 表示设备接口已打开，若出现业务读取错误仍标记异常。

| 对象 | 当前回传内容 |
|---|---|
| 激光器 | 工作态、光闸、两路联锁、急停、过温、故障位、放电计数 |
| 测距仪 | 有效距离、置信度、采样计数、错误 |
| 电机 | 方向、频率、点动、故障码、DI、已配置的限位、通讯控制与停机回读 |
| 空调 | 柜内温湿度、工作模式、风机、制冷、加热、报警 |
| 光谱仪 | 通道、序列号、像素、波长范围及接口提供的元数据；已保存光谱按文件单独复制 |
| 状态灯 | 目标、执行核验结果及错误，不推定各路灯的物理亮度 |
| 整机 | 就绪条件、设备连接、采集成功/失败、写盘积压、队列丢帧、算法计数、参数组与错误 |

硬件驱动未发布至上述缓存的字段、未落盘的原始采集或两次采样间即消失的事件无法恢复。数据源中断时仍可回传串口列表和错误，不将未知解释为正常。严重异常当次标记；普通异常按相邻样本统计，默认 2 次确认、连续 3 次正常后恢复。缺帧超过应收时刻 5 分钟时标注失联。半小时监测不承担实时安全保护。

## 构建与安装

在 `monitor/` 目录执行 `cargo build --release --locked`。Windows 安装包可用 `python scripts/package.py target/release/libs-dx.exe dist/monitor.zip` 生成。解压到两台电脑各自的专用程序目录，建议放在当前 Windows 用户的 `%LOCALAPPDATA%\LIBS-DX-Monitor`。包中不含站点配置、上传令牌、查看令牌或历史帧。升级前保留 `station.local.json`、`config/` 和 `data/`，不要覆盖现有站点配置。

在程序目录创建 `station.local.json`，仅允许部署用户、SYSTEM 和管理员访问。两端的 `LIBS_DX_STATION` 必须与工控机现有 `site.json` 的 `station_id` 完全一致，保持单实例单仪器。两个令牌为不同的随机字符串，长度至少 24 个可见 ASCII 字符。真实值不得提交。

笔记本示例（替换占位符）：

```json
{
  "LIBS_DX_STATION":"<station_id>",
  "LIBS_DX_LISTEN":"<笔记本 Tailscale IPv4>:8791",
  "LIBS_DX_LOCAL_UI":"127.0.0.1:8792",
  "LIBS_DX_TOKEN":"<上传令牌>",
  "LIBS_DX_VIEW_TOKEN":"<查看令牌>"
}
```

工控机示例：

```json
{
  "LIBS_DX_STATION":"<station_id>",
  "LIBS_DX_SERVER":"http://<笔记本 Tailscale IPv4>:8791",
  "LIBS_DX_WIRE":"ldx2",
  "LIBS_DX_IPC_HEARTBEAT":"1",
  "LIBS_DX_TOKEN":"<上传令牌>",
  "LIBS_BUSINESSD_PIPE":"\\\\.\\pipe\\libs-production",
  "LIBS_DX_CAPTURES":"<实际的光谱归档目录，Windows 路径反斜杠需转义>"
}
```

先在笔记本管理员 PowerShell 的安装目录运行：

```powershell
powershell.exe -NoProfile -ExecutionPolicy RemoteSigned -File .\install-monitor.ps1 -Role watch
powershell.exe -NoProfile -ExecutionPolicy RemoteSigned -File .\install-viewer.ps1 -Open
```

仅向工控机在 Tailscale 网卡上允许入站 TCP 8791。`127.0.0.1:8792` 仅本机，不提供上传；该机本地用户可查看监控。联网接口的上传和查看使用独立令牌。笔记本需在接电时保持唤醒，Tailscale 设为无人值守。

在运行 `businessd` 的 Windows 用户下，在工控机管理员 PowerShell 的安装目录运行：

```powershell
powershell.exe -NoProfile -ExecutionPolicy RemoteSigned -File .\install-monitor.ps1 -Role send
```

`LIBS-DX Monitor watch` 和 `LIBS-DX Monitor send` 为系统启动和登录触发的 S4U 任务，遇故障按分钟重启。`LIBS-DX Monitor UI` 在笔记本用户登录后显示界面。工控机的原操作软件是单独的数据源；使用该机原有 `Launch-LIBS.ps1` 登录启动，避免重复开两份。关闭原操作软件会停止 `businessd`，回传会报告数据源不可用，监控不会私自重开设备。日志在 `logs/`。安装任务只更新监控程序，不修改任何硬件参数。

## 传输约定

- `POST /v1/frames`：LDX2 二进制（`application/vnd.libs-dx.v2`）、HEX 或 JSON。每半小时一个窗口，每帧独立解码，首条全量，之后增量。站号、起始秒组成去重键。服务器保存逻辑帧和规则报告后回 `accepted` 与 `id`。匹配才清理 `outbox`；掉线每分钟重试，按最旧优先，每轮最多 12 帧。持续 4xx 时检查队首文件。
- `POST /v1/ipc`：启用 `LIBS_DX_IPC_HEARTBEAT=1` 时每分钟发送最新主机心跳，接收端只保存最新心跳。`GET /v1/ipc` 在超过 150 秒未收到时标记过期。主机名、启动时长、300 ms CPU 抽样、内存、系统盘、枚举端口及业务响应状态也写入每个正式样本的 `diagnostics.ipc`。CPU 或内存占用达到 90%、系统盘剩余低于 5 GiB 记为警告。此处 `businessd_reachable` 表示接口应答，并非单凭进程名存在。
- `GET /v1/cases` 列出工单；`POST /v1/cases` 本机开单、回传检查和关闭。`POST /v1/analysis` 分析指定 `start`，独立于新帧自动复核。`GET/POST /v1/model-provider` 是笔记本回环地址专有的模型配置接口。`GET /v1/openapi.json` 在本机下载接口定义。回环 API 需 `X-Libs-Monitor: local` 请求头，配置只允许本机，不向组网端开放。
- `POST /v1/preview`：启动后的独立预览，不参与历史去重和正式巡检；只在没有正式帧时显示。服务端校验两端时间差不超过 180 秒。
- `POST /v1/captures/{ms}_{shot}`：原始光谱 JSON，不做重采样，附 `X-Libs-Station`。检查每个通道波长与强度的长度，依据 SHA-256 回执确认。程序在启动和窗口结束时扫描配置的存档目录及一级日期目录。兼容 `cap_<station>_t<ms>_shot<n>[.json]` 和历史 `cap_<station>_belt-1_t<ms>`（文件标识额外使用 `_0`，不改组内 shot_id）。源文件只读；按不可变文件处理，已确认的同名同长度文件不重复上传。单个请求上限 2 MiB。
- `GET /v1/status`、`/v1/history`、`/v1/frames/{start}`、`/v1/packets/{start}`、`/v1/captures`、`/v1/captures/{id}`；`POST /v1/ask`。历史窗口列表最近 336 帧，光谱每页 200 个，`before` 分页。接收目录 `data/telemetry/<station>/` 持久化，当前不自动删除。须按采集频次安排磁盘容量和备份。
- 未保存过界面配置时，也可在服务器配置云模型：`config/libs-dx.toml` 的 `[s2]` 设置 `enabled` 和 `allow_data_send` 为 `true`，选择可用的 `endpoint` 和 `model`，将密钥配置在服务器服务环境 `DEEPSEEK_API_KEY` 或 `data/credentials/deepseek.key`。默认关闭，原始光谱不发给模型。

## 验收

- `cargo test --locked` 和 `cargo clippy --all-targets --locked -- -D warnings`。macOS / Linux 使用 `cargo build --locked` 后运行 `python3 scripts/test-telemetry.py target/debug/libs-dx`，模拟断网、去重、模型回复、错误帧和新旧谱文件。
- 在工控机确认 `logs/send.log` 有匹配 ACK，笔记本 `logs/watch.log` 和历史帧 ID 一致。导出二进制帧，以 `python docs/ldx2/decode.py file.ldx2` 独立检查。核对光谱源文件个数、采集时间及哈希。首帧可不完整，下一完整时段应含 30 条快照。
- 异常监测开发规则见根目录 `AGENTS.md`。不要把站点私有参数、现场截图、原始帧或部署凭据推送到 Git。
