# LIBS-DX · 整机监控

Windows 工控机运行 `telemetry-send`，笔记本运行 `telemetry-watch`。Rust 服务与 TypeScript 桌面工作台分离，不提供仪器控制命令。沿用主程序的 `businessd`：不打开串口、启动采集或加载 AvaSpec SDK。关闭笔记本窗口不影响接收服务。

[双机部署对照与数据流](docs/deployment-map.md)

## 值守 + 交互

借鉴 LaserDX 的常驻层和沟通层，两个入口始终共享所选时段、状态帧和证据。界面不使用客户或地区标签。

- **值守**：默认读取每分钟最新设备快照，执行 S0 规则和 S1 连续样本复核。超过 100 秒未刷新则显示已过期。半小时正式帧独立归档，有授权的模型配置时运行 S2 异步分析。S1 是连续性规则，不把其他激光器的仿真模型当作本机判定。IPC 的心跳和最后一次正式归档分别显示。
- **交互诊断**：默认每轮问答按当前采样时间取证，答案保留当次采样时间。手动选择历史时段后固定该时段。最近四轮问答用于消解指代，切换时段清空上下文。未启用模型时，检索设备知识和本帧读数，明确标出本地来源。
- **调查工单**：对满足确认条件的异常按设备和规则自动跟踪，也可手工创建。保留开始时的时段与证据、后续复核、现场检查结果。连续恢复标记为待确认，不能代替人工关闭。处理记录存放于接收站数据目录 `cases.json`。
- **模型设置**：在笔记本本机界面选择 DeepSeek 或兼容 Chat Completions 的接口。填写地址、模型 ID 与 API Key，测试只发无设备数据的格式探针。勾选允许发送证据，选择是否自动分析新帧，保存后立即生效。可在值守页手动复核已归档帧。密钥使用 Windows DPAPI 机器范围保护并保存在受限目录，GET 不返回密钥；切换地址需要重新输入密钥。已保存的 `provider.json` 优先于 TOML。

## 问答与巡检摘要

- 问“柜温多少？”等明确单项读数，直接回答所选时段末次读数和单位，采样时间另列。读数缺失、接口错误或湿度为零时如实提示。指定资料、趋势比较和诊断问题交由证据分析。
- 普通提问先看一句结论。点“查看依据”“展开说明”或“查看异常与核查位置”可复核；明确要求“详细”或“Top 3”时直接展开相应内容。工具箱仍可逐项查数。旧巡检原文保留，默认折叠。
- 值守摘要强调故障、重要变化与是否恢复；上个时段遗留的数据不足不等于本时段新故障。云端离线时使用本地结果，服务错误在依据中查看。

## 物理证据约束

对于焦面、机械运动、触发、弱光与能量等常见判断，系统先在所选窗口核对可观测量。回答标为“证据核对”时是本地规则，点“如何验证这个判断”查看缺失的反馈和不同结果对应的下一步；可把核查内容带入工单草稿。未命中规则的综合分析交给模型，模型输出额外检查已知的字段混用和无证据断言。详见[诊断验证办法与反例](docs/diagnostic-evaluation.md)。

## 桌面交互

双击笔记本桌面“LIBS-DX 整机监控”。`desktop/libs-dx-agent.exe` 是 Windows WebView2 宿主，`webapp/src/main.ts` 负责交互、会话和工单，`webapp/src/evidence.ts` 负责只读查询与趋势计算。已安装的 Qt `desktop/libs-dx-monitor.exe` 仍可独立启动，WebView2 不可用时作为备用。静态资源只在本机 8792 提供，组网接收端 8791 不挂载前端。关闭桌面不影响后台值守。

- **值守**：看本次观测、恢复与待确认项、历史时间线、当前心跳预警，以及关联的调查工单。默认跟随最新回传。回看旧帧时不把当前强度与告警当作历史证据。
- **对话**：值守下方直接提问或点“新建对话”。首次提交固定观测时段。客户端在当前仪器的本地配置中保存最近 30 个会话；回到历史会话会恢复原选区、资料和引用。仅传同会话此前最多 4 轮，工具计算和本地检索均标注来源。
- **右栏**：上下文显示真实端点与末次回读。工具箱执行整机读数、区间统计、触发与采集链路核对、前六帧对比及相对强度趋势。结果留在对话中；支持展开依据、导出会话或取证记录。知识库可按关键词查找故障位置、原因、验证方法和设备原理。点击“加入对话上下文”后，`POST /v1/ask` 的 `evidence_ids` 指定最多 10 条依据，服务端从所选时段或故障库重新取证。
- **调查工单**：现场可从值守或对话建单，在工单记录检查结果、继续追问、定位原帧及关闭调查。自动排序和工程师确认分别保存。

## 故障定位图谱

从值守页的“故障图谱”、右栏“知识库 → 打开故障定位图谱”或 Top 3 条目中的“查看定位图”进入。图谱锁定打开时的观测窗口；切换时段后重新打开。选“本帧线索”看挂接的事件、已恢复项目和数据质量提示，按部位编号、现象或错误码检索。点击部位，查看原因、核查方式、相关现象及证据；选“加入对话上下文”可继续追问。离线 `fault-atlas.html` 由前端构建生成，只有公共知识，无实际观测或网络依赖。

9 个子系统、28 类现象、79 个候选核查项，共 106 条现象与部位的关联。24 类有关联规则，另 4 类没有对应的专用硬件故障判据。关联图用于指导验证，不是线束图或经过故障注入验证的因果模型。设备端实际图纸、端子和独立实测记录仍需补录。规则仅确认现象；排序是核查顺序，不是故障概率。先匹配完整异常键，再匹配通用规则；有对应路径时只在路径关联项内排序，再结合故障位、设备码、有效读数与反证调整。

`GET /v1/knowledge` 的 `routes` 是关系表；`GET /v1/context?start=...` 的 `signals` 是本帧线索，`events` 保留发生接口读取错误的逐分钟记录。湿度至少两条数值样本且本窗口所有数值均为 0 时添加待核提示，不增加硬件告警或工单。`ipc.SOURCE` 限定到业务进程、服务端与查询客户端。错误 231 不构成 RS485 异常的证据。

### 来源和验证等级

打开图谱，选择一个核查位置 → **这条关系的依据** → 展开来源。`config/fault-sources.json` 保存来源索引、现象判据、部位解释及适用边界。`GET /v1/knowledge` 的 `provenance` 返回相同索引。查看本机工作台能复制来源地址；离线图谱可直接打开链接。代码和仓库资料的出处固定到建图时的提交，不随分支漂移。资料条目按用途索引，同一手册的不同章节可分别登记。

- 参考 IEC 60812:2018（FMEA）从功能到失效模式及影响，IEC 61025:2006（FTA）从异常反查候选条件，IEC 62740:2015（RCA）用于已发生事件的原因复核。仅依据 IEC 公开范围说明组织，不宣称符合标准全部条款或获得认证。
- “状态位/告警/错误/故障码定义”说明设备或系统报告了什么；“软件判据”解释本版本何时触发；“实验机理”说明其他实验支持什么；“待证假设”标明缺少直接依据。整机图纸和装机型号优先于通用机理。均不自动确认根因。
- 现场工单建议记录：仪器与固件版本、时段、候选编号、预期和实际读数、反证、独立测量、处置、同条件复测、复核人及日期。明确写“已确认／已排除／证据不足”，只有独立验证后才作为标注案例。现有工单备注支持记录这些信息；不会因关闭自动把假设转成事实。
- 复核图谱时用独立工单按故障事件去重，按时间留出验证集；统计 Top 3 命中率、误报警数与证据不足率，分别报告有效样本数量。没有本机标注事件时不报告准确率。

## 强度比较与告警

工控机每分钟扫描 `LIBS_DX_CAPTURES` 及一级子目录中的本站新文件。首次启动先记录时间边界，不使用旧档案冒充新测量。筛选时间用文件名中的毫秒值，留两秒给写盘；不读取设备实时流。已标注为背景或不完整的扫描组、通道不匹配、数组长度不正确等不作为测量。原文件缺少逐发参数与样品标识，因此只能按相邻快照中一致的激光参数、光谱仪参数和通道列表近似分组。样品变化需要工程师单独核对。

- 单个通道强度取第 99.5 百分位与中位数之差（counts），降低单个坏像素和背景偏移的影响。它是相对信号指标，不是激光脉冲能量或定量结果。
- 每个序列号的参考为前 12 个合格正强度的中位数，至少 5 个建基线。连续 3 次低于参考 60% 告警，连续 3 次达到 75% 解除。弱值冻结参考，避免持久衰减被学成正常；无新谱不作恢复证据。参数、通道变更或采样间隔超过 125 秒时重建基线。阈值为初始工程值，须用同类样品现场复核。
- `diagnostics.intensity` 随快照归档，`ipc.intensity` 随分钟心跳上报；含 `frames`、`invalid`、`min_ratio_pct`、`channels` 末次净强度/基线/比例和 `alarm`、`opened`、`event`。状态 `idle` 无新谱、`learning` 学习、`reset` 重建、`unavailable` 不可用、`measured` 已比较、`weak` 偏弱。仅回传标量摘要，不提供原谱收发或下载接口。旧版已复制的历史资料不自动删除，也不用于新诊断。

## 诊断依据与后续设计图接入

`config/instrument.json` 是版本化运行上下文，`config/faults.psv` 的列为编号、类别、检索词、位置、假设、核查方法。`config/fault-links.psv` 将每类现象与规则、证据 ID、核查位置、来源和区分方法关联。均编译进 Rust 程序。故障表的条目是排查假设，须与业务代码、厂商资料或现场结果区分。光学链路目前只能定位到功能部位。

自动值守、手工复核和交互使用同一个构建器：设备逻辑、选中窗口、末次回读、接口错误、趋势、前六个窗口和相关工单。模型仅对当前异常的候选 ID 重排；重复、跨异常、缺失的排序保留本地优先级。正文逐段检查引文和数字。排名表示核查顺序，没有套用其他仪器的概率模型。

收到设计图后，在笔记本的 `data/telemetry/<station>/design.json` 添加核实的部件关系，下一次分析读取，不需重编译。模板如下（只填写允许发送给所选模型的摘要）：

```json
{"revision":"图纸版本","parts":[{"unit":"部件名","location":"图号及位置","links":"上游和下游连接","normal":"设计条件与单位","source":"依据页码"}]}
```

`GET /v1/context?start=<UTC秒>&question=<问题>` 查看取证记录、相关候选和本地排序；`GET /v1/knowledge` 查询知识和故障全表。设计依据、故障假设、人工记录和采样值均有不同的引用标识。真实模型需在“模型设置”单独启用。

## 数据流与判断

发送器读取 `status`、`device_diagnostics/read`、`measurement_status`、`spectrum_stream/status`、`param_get` 和系统已枚举串口。每分钟一个缓存快照。参考 `src/telemetry/relay.rs` 的查询白名单。`settings` 是设定值；以 `diagnostics` 为实际回读来源。`status.health.opened` 表示设备接口已打开，若出现业务读取错误仍标记异常。

| 对象 | 当前回传内容 |
|---|---|
| 激光器 | 工作态、光闸、两路联锁、急停、过温、故障位、放电计数 |
| 测距仪 | 有效距离、置信度、采样计数、错误 |
| 电机 | 方向、频率、点动、故障码、DI、已配置的限位、通讯控制与停机回读 |
| 空调 | 柜内温湿度、工作模式、风机、制冷、加热、报警 |
| 光谱仪 | 通道、序列号、像素、波长范围及接口提供的元数据；本地计算相对强度、参考与告警 |
| 状态灯 | 目标、执行核验结果及错误，不推定各路灯的物理亮度 |
| 整机 | 就绪条件、设备连接、采集成功/失败、写盘积压、队列丢帧、算法计数、参数组与错误 |

硬件驱动未发布至上述缓存的字段、未落盘的原始采集或两次采样间即消失的事件无法恢复。数据源中断时仍可回传串口列表和错误，不将未知解释为正常。严重异常当次标记；普通异常按相邻样本统计，默认 2 次确认、连续 3 次正常后恢复。缺帧超过应收时刻 5 分钟时标注失联。半小时监测不承担实时安全保护。

## 构建与安装

在 `monitor/` 目录执行 `cargo build --release --locked`。前端使用 Node.js 24 和 pnpm。桌面宿主使用 Microsoft.Web.WebView2 NuGet SDK（本次验证 1.0.2903.40），运行需要 WebView2 Runtime；备用桌面使用 Qt 6.5+ Widgets、Network。用同一 Windows x64 工具链构建两入口，`WEBVIEW2_SDK` 指向已解包 NuGet 包的根目录。

```powershell
pnpm --dir webapp install --frozen-lockfile
pnpm --dir webapp run build
pnpm --dir webapp test
cmake -S desktop -B build-qt -DCMAKE_BUILD_TYPE=Release -DWEBVIEW2_SDK="$env:WEBVIEW2_SDK"
cmake --build build-qt --config Release
# 将生成的 libs-dx-agent.exe、WebView2Loader.dll、libs-dx-monitor.exe 放进 runtime 后部署 Qt 运行库
windeployqt --release --no-translations runtime/libs-dx-monitor.exe
python scripts/package.py target/release/libs-dx.exe dist/monitor.zip --desktop runtime
```

发布包使用 Windows x64 LLVM-MinGW 及 Qt 6.8.1 的对应发行版，包含 Qt 平台插件。解压到两台电脑各自的专用程序目录，建议放在当前 Windows 用户的 `%LOCALAPPDATA%\LIBS-DX-Monitor`。包中不含站点配置、上传令牌、查看令牌或历史帧。升级前保留 `station.local.json`、`config/` 和 `data/`，不要覆盖现有站点配置。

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
- `GET /v1/status`、`/v1/history`、`/v1/frames/{start}`、`/v1/packets/{start}`；`POST /v1/ask`。历史窗口列表最近 336 帧，接收目录 `data/telemetry/<station>/` 持久化。
- 未保存过界面配置时，也可在服务器配置云模型：`config/libs-dx.toml` 的 `[s2]` 设置 `enabled` 和 `allow_data_send` 为 `true`，选择可用的 `endpoint` 和 `model`，将密钥配置在服务器服务环境 `DEEPSEEK_API_KEY` 或 `data/credentials/deepseek.key`。默认关闭，原始光谱不发给模型。

## 验收

- `cargo test --locked` 和 `cargo clippy --all-targets --locked -- -D warnings`。macOS / Linux 使用 `cargo build --locked` 后运行 `python3 scripts/test-telemetry.py target/debug/libs-dx`，模拟断网、去重、模型回复、错误帧和新旧谱文件。
- 在工控机确认 `logs/send.log` 有匹配 ACK，笔记本 `logs/watch.log` 和历史帧 ID 一致。导出二进制帧，以 `python docs/ldx2/decode.py file.ldx2` 独立检查。核对本地强度窗口和心跳摘要，确认不含波长数组与原始强度数组。首帧可不完整，下一完整时段应含 30 条快照。
- 异常监测开发规则见根目录 `AGENTS.md`。不要把站点私有参数、现场截图、原始帧或部署凭据推送到 Git。
