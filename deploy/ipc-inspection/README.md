# 工控机巡检运行说明

后端使用原设备会话和数据目录；本机用户的开机任务 `LIBS IPC Inspection` 在无人登录时运行 `businessd.exe`。`LIBS IPC Inspection UI` 登录后启动 Qt。两者通过原生产命名管道连接。笔记本、云模型、远程回传均不参与设备调度。

## 现场配置

`site.json` 继续管理站号、串口和设备。新增参数位于安装根目录的 `data/inspection.json`，参考 [inspection.example.json](inspection.example.json)。空值表示未标定。在 Qt 点击「停止巡检」后修改配置，再点「自动巡检」读取；修改 `site.json` 还要在停机后重启后端。`setup` 表示正在等待配置，不能移位或开激光。完成前请保持 `endpoints_verified: false`。

| 参数 | 来源及含义 |
| --- | --- |
| `site.json` 内 `motor.forward_limit_mask`、`reverse_limit_mask`、`limits_active_low` | 分别对应正、反端的变频器输入位掩码和有效极性。必须确认两个输入确实代表 A/B 测点到位，而不是仅用于保护的越程限位。没有唯一反馈不自动寻位。 |
| `forward_to`、`travel_timeout_ms` | 从现场方向测试确定正向到达 A 或 B；100–50000 ms 行程上限，按实际测试确定。提前到位即停，到时未到位报故障。 |
| `empty_a_mm`、`empty_b_mm` | 在各带空带且稳定时分别测定。不得把单个现场读数同时填给两条带。 |
| `valid_min_mm`、`valid_max_mm` | 现场光学可测距离范围。还要满足空带距离减当前距离在 20–100 mm 内。 |
| `listen_ipv4`、`source_ipv4`、`port` | 工控机有线 VPN 内网本地 IPv4，来料发送端 IPv4，UDP 目的端口。仅接受配置源；只在受控网络内按来源放行。未配置时不监听。 |
| `ttl_ms` | 状态保鲜期，500–60000 ms。按双方系统时钟和实际发送间隔确定，默认示例 5000。 |
| `round_s`、`dwell_s` | 单轮累计采集秒数、双带同时来料时的驻留秒数，分别为 900、1800；单带来料不定时换带。 |
| `model_a`、`model_b` | 每带可选 `oxide` 或 `sulfide`，空字符串沿用当前预测设置，未选模型时只采集与留档。 |
| `automatic`、`endpoints_verified` | 前者启用开机值守，后者记录两端反馈已经核实。手动停止和关键故障写入 `data/inspection.hold`，本机排除故障并点击「自动巡检」恢复。 |

## 来料端对接

建议每秒发送一次 UTF-8 JSON，单个 UDP 数据报不超过 1024 字节。只发送两带当前有无来料，不接收远程执行指令。下面是结构示意，站号和时间戳须由发送端替换：

```json
{"station_id":"example-station","sent_ms":1700000000000,"A":true,"B":false}
```

`station_id` 与现场 `site.json` 一致，`sent_ms` 为递增的 Unix 毫秒时间。两端时钟需同步。错误站号、错误来源、重复时间、过期、超前超过 1 秒或非布尔状态均不续期。网络状态失效停止检测；移位中信号失效会停机并要求核实位置。此报文是本版接口约定，现场上游实际格式需联调。

本机 `inspection` 命令支持 `args.action` 为 `status`、`enable`、`stop`，`status` 也包含 `inspection` 对象。`feed_mask` 为 -1 未知、0 无、1 A、2 B、3 双带。`active` 表示值守启用，是否正在测量另看 `measurement_status.running`。每轮汇总和任务结束原因写入 `data/run.jsonl`，光谱、预测分别在 `captures`、`predictions`。

## 安装与恢复

将 `businessd.exe`、本目录脚本和模板放入仪器安装根目录下的 `ipc-inspection-v2`，将 Qt 客户端及匹配运行库放到其 `ui` 子目录。保留上一级的原版程序、`site.json`、`data`、`algorithms` 和 `python`。仅适用原登录任务名与脚本相符的安装；`install.ps1` 使用当前仪器操作账户的开机任务和独立登录界面，不存口令。安装前先确认旧设备空闲。执行 `install.ps1 -Rollback` 可在停机后恢复原任务。
