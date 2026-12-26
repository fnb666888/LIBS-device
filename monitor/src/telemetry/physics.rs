//! What the installed sensors can establish. Evidence comes only from the selected
//! frame; the user and the model can select a question, not provide measurements.
use super::*;

pub(super) const LIMITS: &str = "测距置信度和读数稳定不代表绝对准确或对焦；给定频率、驱动输出和机械位移分开；门禁与在线状态不证明真实外触发；显示丢帧不证明采集失败；湿度值不是样品含水率；柜温不是激光内部温度；放电计数和相对谱强不证明到样能量。面板与缓存不同只能提示核查，不能直接确认通信故障。单次快照不能代表整个时段。不得将同时发生当作因果。";

#[derive(Serialize, Debug)]
pub(super) struct Assessment {
    pub id: &'static str,
    pub finding: String,
    pub boundary: &'static str,
    pub next: &'static str,
    pub discriminate: &'static str,
    pub cites: Vec<String>,
    route: &'static str,
}
fn check(
    id: &'static str,
    route: &'static str,
    finding: impl Into<String>,
    boundary: &'static str,
    next: &'static str,
    discriminate: &'static str,
    cites: &[&str],
) -> Assessment {
    Assessment {
        id,
        route,
        finding: finding.into(),
        boundary,
        next,
        discriminate,
        cites: cites.iter().map(|s| s.to_string()).collect(),
    }
}
fn contains(q: &str, keys: &[&str]) -> bool {
    keys.iter().any(|x| q.contains(x))
}
fn usable(s: &Sample, name: &str) -> bool {
    let d = &s.diagnostics[name];
    s.status["running"] == true
        && s.status["health"][name]["opened"] == true
        && d["opened"] != false
        && d.is_object()
        && !["error", "status_error", "parameters_error", "last_error"]
            .iter()
            .any(|f| d[*f].as_str().is_some_and(|t| !t.is_empty()))
}
fn number(v: &Value, unit: &str) -> String {
    v.as_f64()
        .map(|n| format!("{}{}", (n * 1000.).round() / 1000., unit))
        .unwrap_or_else(|| "未上报".into())
}
fn missing_after_pipe(s: &Sample) -> bool {
    s.errors
        .iter()
        .any(|x| x.starts_with("param_get:") && x.contains("os error 231"))
        && !s.settings["readiness"]["ready"].is_boolean()
        && s.diagnostics["intensity"]["state"] == "unavailable"
}
pub(super) fn pressure(e: &Entry) -> Option<Assessment> {
    let last = e
        .frame
        .samples
        .iter()
        .rev()
        .find(|s| s.errors.iter().any(|x| x.contains("os error 231")))?;
    let mut refs = vec!["events", "cache", "kb:topology", "observation:pipe"];
    let detail = if let Some(failure) = e.frame.samples.iter().rev().find(|s| missing_after_pipe(s))
    {
        refs.push("intensity");
        refs.push("settings");
        let reset = e
            .frame
            .samples
            .iter()
            .find(|s| s.at / 60 == failure.at / 60 + 1)
            .is_some_and(|s| {
                s.settings["readiness"]["ready"] == true
                    && s.diagnostics["intensity"]["state"] == "reset"
            });
        let mut text = format!(
            "{} 参数查询遇到管道忙，同一分钟缺少参数，强度比较也不可用。",
            context::local_time(failure.at)
        );
        if reset {
            text.push_str("下一分钟参数恢复，强度基线开始重建。");
        }
        text
    } else {
        format!(
            "{} 工控机查询业务接口时，所有管道实例都在使用中。",
            context::local_time(last.at)
        )
    };
    Some(check(
        "pipe_busy",
        "pipe",
        detail,
        "这是工控机进程间通信的证据，不能据此判定 RS485 接反或光谱仪损坏。",
        "先对照同一分钟的服务耗时和客户端请求时间。",
        "若多个查询重叠，先查并发占用；若单个请求长时间未结束，查服务端耗时与释放记录。",
        &refs,
    ))
}
fn light(e: &Entry) -> Assessment {
    let ss = &e.frame.samples;
    let mut ratios = vec![];
    let mut alarms = vec![];
    let mut missing = 0;
    for s in ss {
        let i = &s.diagnostics["intensity"];
        if i["alarm"] == true || i["opened"] == true {
            alarms.push(s.at);
        }
        if i["frames"].as_u64().is_some_and(|n| n > 0)
            && matches!(i["state"].as_str(), Some("weak" | "measured"))
            && let Some(n) = i["min_ratio_pct"].as_f64()
        {
            ratios.push(n);
        }
        if i["state"] == "unavailable" || i["state"].is_null() {
            missing += 1;
        }
    }
    let min = ratios.into_iter().min_by(f64::total_cmp);
    let latest = &e.report.latest.diagnostics["intensity"];
    let mut refs = vec!["intensity", "measurement", "kb:intensity"];
    if min.is_some() {
        refs.push("trend:intensity.min_ratio_pct");
    }
    if e.report.issues.contains_key("intensity.WEAK") {
        refs.push("issue:intensity.WEAK");
    }
    let (id, route, finding) = if !alarms.is_empty() {
        let f = if latest["alarm"] == true && latest["state"] == "idle" {
            "上次弱光告警仍保留，末次没有新谱可供复核。"
        } else if latest["alarm"] == true {
            "末次仍有相对弱光告警。"
        } else if latest["alarm"] == false
            && latest["state"] == "measured"
            && e.report
                .issues
                .get("intensity.WEAK")
                .is_some_and(|i| json!(i)["recovered"] == true)
        {
            "这个时段出现过弱光告警，后续比较已恢复。"
        } else {
            "这个时段记录过弱光告警，恢复情况待核实。"
        };
        ("weak_alarm", "weak", f.to_owned())
    } else if e
        .report
        .issues
        .get("intensity.WEAK")
        .is_some_and(|i| json!(i)["recovered"] != true)
    {
        (
            "weak_alarm",
            "weak",
            "之前的弱光告警仍待复核，不能用缺数证明已恢复。".to_owned(),
        )
    } else if let Some(n) = min {
        (
            "relative_light",
            "weak",
            format!(
                "有效样本的最低相对强度为 {}，未记录弱光告警。",
                number(&json!(n), "%")
            ),
        )
    } else if missing > 0 || ss.len() < 30 {
        (
            "no_comparison",
            "quality",
            "这个时段缺少可比强度数据，无法判断是否弱光。".into(),
        )
    } else if ss.iter().all(|s| {
        s.diagnostics["intensity"]["state"] == "idle" && s.diagnostics["intensity"]["frames"] == 0
    }) {
        (
            "no_comparison",
            "quality",
            "这个时段没有可比较的新光谱，无法判断是否弱光。".into(),
        )
    } else {
        (
            "no_comparison",
            "quality",
            "没有可用的强度基线，无法判断是否弱光。".into(),
        )
    };
    if id == "no_comparison" {
        if ss.iter().any(missing_after_pipe) {
            refs.push("observation:pipe");
            refs.push("events");
            return check(
                id,
                route,
                finding,
                "没有可比数据不能证明激光能量衰减。",
                "先查本地强度比较依赖的参数回读。",
                "同一分钟参数查询遇到管道忙，强度比较不可用。核对后续参数恢复和基线状态，再评估弱光。",
                &refs,
            );
        }
        return check(
            id,
            route,
            finding,
            "没有可比数据不能证明激光能量衰减。",
            "先核对采集任务、已保存帧数和基线状态。",
            "若未采集，等待同条件有效光谱；若已采到谱但没有强度摘要，先查落盘、通道匹配和参数是否齐备。",
            &refs,
        );
    }
    check(
        id,
        route,
        finding,
        "光谱相对强度不是激光脉冲能量，不能据此认定激光衰减。",
        "先核对同批参考样、相同积分和激光参数下的强度。",
        "参考样也变弱时，对照独立能量记录和收光检查；只有现场样变弱时，优先核对样品和焦面。",
        &refs,
    )
}
fn motor(s: &Sample) -> Assessment {
    let m = &s.diagnostics["motor"];
    let finding = if !usable(s, "motor") {
        "末次没有可信的变频器回读。".into()
    } else {
        let mut text = format!(
            "给定频率 {}，输出频率 {}。",
            number(&m["reference_hz"], " Hz"),
            number(&m["frequency_hz"], " Hz")
        );
        if m["stopped"] == true && m["frequency_hz"].as_f64().is_some_and(|n| n != 0.) {
            text.push_str("停机标志与非零输出矛盾，不能确认停稳。");
        } else if m["stopped"] == true && m["frequency_hz"].as_f64() == Some(0.) {
            text.push_str("驱动器回报已停止。");
        }
        if m["fault_code"].as_u64().is_some_and(|n| n != 0) {
            text.push_str(&format!("驱动器报告故障码 {}。", m["fault_code"]));
        }
        text
    };
    check(
        "drive_motion",
        "travel",
        finding,
        "给定和电气输出都不能证明电机轴实际转动或检测头已到位。",
        "核对同一时刻的轴速、编码器或检测头位移。",
        "若轴在转但检测头不动，查传动；若有点动请求却无输出，查使能、限位及驱动器故障码。",
        &["motor", "health", "kb:motor"],
    )
}
fn humidity(e: &Entry) -> Assessment {
    let s = &e.report.latest;
    let d = &s.diagnostics["air_conditioner"];
    let alarm = d["alarms"]
        .as_array()
        .is_some_and(|a| a.iter().any(|x| x == "humidity_sensor_fault"));
    let f = if !usable(s, "air_conditioner") {
        "末次空调回读不可用，不能确认湿度值。".into()
    } else if alarm {
        "空调报告湿度传感器故障，尚不能区分探头、接线与输入通道。".into()
    } else if d["humidity_percent"].as_f64() == Some(0.)
        && e.frame.samples.iter().all(|s| {
            usable(s, "air_conditioner")
                && s.diagnostics["air_conditioner"]["humidity_percent"].as_f64() == Some(0.)
        })
    {
        format!(
            "{} 次采样的湿度读数均为零，不能由此确认探头损坏。",
            e.frame.samples.len()
        )
    } else {
        format!(
            "末次湿度读数为 {}，无法凭单次读数判定探头损坏。",
            number(&d["humidity_percent"], "% RH")
        )
    };
    check(
        "humidity_sensor",
        "humidity",
        f,
        "零值与探头故障报警是两个不同的信号。",
        "先对照同一时刻的空调面板和独立湿度计。",
        "面板有读数时，比较寄存器原始值与缓存；面板也为零时，先查探头是否安装、启用及接线。",
        &[
            "air_conditioner",
            "trend:air_conditioner.humidity_percent",
            "kb:aux",
        ],
    )
}

/// Return the narrowest testable claim. General investigations and multi-topic
/// comparisons still go to S2, with the same measurement limits attached.
pub(super) fn assess(e: &Entry, query: &str) -> Option<Assessment> {
    let q = query.to_lowercase();
    let has = |a: &[&str]| contains(&q, a);
    let s = &e.report.latest;
    let d = &s.diagnostics;
    if has(&[
        "上个时段",
        "上一时段",
        "以前",
        "对比",
        "比较",
        "趋势",
        "再详细",
        "同一批",
        "分别",
        "各设备",
        "操作步骤",
        "原理",
        "编程",
        "算法怎么",
        "手册",
        "定义",
        "怎么算",
        "怎么设置",
        "历史对比",
        "昨天",
        "前六",
        "前一帧",
        "变化趋势",
        "维修记录",
    ]) {
        return None;
    }
    if has(&[
        "管道",
        "231",
        "参数接口",
        "参数读",
        "接口读",
        "参数查询",
        "param_get",
        "spectrum_stream",
    ]) && let Some(a) = pressure(e)
    {
        return Some(a);
    }
    if has(&["湿度", "柜温"]) && has(&["含水", "样品湿", "物料湿", "样品水分"]) {
        return Some(check(
            "sample_water",
            "weak",
            "柜内湿度不能换算成样品含水率。",
            "测点不同，不能靠柜内读数解释样品谱强变化。",
            "核对同批样品的独立含水率测量。",
            "用相同光路和参数的参考样作对照，区分样品差异与仪器变化。",
            &["air_conditioner", "intensity", "kb:aux"],
        ));
    }
    if has(&["激光", "激发源"])
        && has(&["温度", "柜温", "多少度"])
        && !has(&["过温原因", "过温怎么"])
    {
        let alarm = if usable(s, "laser") {
            d["laser"]["overtemperature"].as_bool()
        } else {
            None
        };
        let text = match alarm {
            Some(true) => "激光器报告过温，但没有内部温度数值。",
            Some(false) => "激光器未报过温，记录里没有内部实测温度。",
            None => "激光器的过温状态和内部温度都无法核实。",
        };
        return Some(check(
            "laser_temperature",
            "laserheat",
            text,
            "机柜温度不能代替激光器内部温度。",
            "核对激光器自身的温控显示或内部温度记录。",
            "若柜温正常但激光器过温，优先核查局部散热和温度反馈。",
            &["laser", "air_conditioner", "kb:laser", "kb:aux"],
        ));
    }
    if has(&["焦点", "对焦", "离焦", "焦面", "聚焦"])
        && has(&["测距", "距离", "置信", "毫米", "mm"])
    {
        let r = &d["rangefinder"];
        let f = if usable(s, "rangefinder") && r["distance_mm"].as_f64().is_some_and(|v| v > 0.) {
            format!(
                "末次测距 {}，置信度{}。",
                number(&r["distance_mm"], " mm"),
                number(&r["confidence_percent"], "%")
            )
        } else {
            "末次缺少可用的测距读数。".into()
        };
        return Some(check(
            "range_focus",
            "range",
            f,
            "置信度反映测距信号质量，不能证明样品正好在焦点。",
            "核对本机标定工作距离、允许偏差和样面基准。",
            "先确认测距轴与焦面之间的几何标定，再看样面是否落在允许范围内。",
            &["rangefinder", "kb:aux", "health"],
        ));
    }
    if has(&["弱光", "强度", "光谱弱", "衰减", "能量降低"])
        && !has(&[
            "激光器内部温度",
            "基线怎么算",
            "设置",
            "常见原因",
            "机理",
            "下限",
            "恢复条件",
        ])
        && has(&[
            "能量",
            "激光衰减",
            "激光器衰减",
            "弱光",
            "变弱",
            "强度弱",
            "强度正常",
            "强度低",
            "偏弱",
            "强度不足",
        ])
        && !has(&["阈值", "怎么算", "如何计算", "原理"])
    {
        return Some(light(e));
    }
    if has(&["触发", "物理同步", "硬件同步"])
        && has(&[
            "成功",
            "正常",
            "确认",
            "证明",
            "同步了吗",
            "触发了",
            "通了",
            "信号到了",
        ])
    {
        let f = if s.measurement["available"] != true {
            "没有可用的采集任务记录。".into()
        } else {
            format!(
                "末次作业计数为成功 {}、失败 {}。",
                number(&s.measurement["shots_captured"], " 次"),
                number(&s.measurement["shots_failed"], " 次")
            )
        };
        return Some(check(
            "trigger_sync",
            "trigger",
            f,
            "门禁放行、光谱仪在线和采集计数均不能单独证明外触发同步成功。",
            "把同一次采集的布防时间、触发波形和帧号对齐。",
            "没有布防记录先查采集准备；有布防但没有边沿查同步链路；边沿存在再核对积分窗口和读出。",
            &["measurement", "gate", "health", "kb:spectrometer"],
        ));
    }
    if has(&["变频", "电机", "su300", "检测头"])
        && has(&[
            "在转",
            "不转",
            "转动",
            "转速",
            "位移",
            "到位",
            "停稳",
            "正在运行",
            "卡死",
            "卡住",
            "是否移动",
        ])
    {
        return Some(motor(s));
    }
    if has(&["湿度", "湿感"])
        && !has(&[
            "柜温和",
            "温湿度",
            "柜内温度",
            "激光器",
            "测距仪",
            "变频器",
            "温度和",
            "光谱",
        ])
        && has(&[
            "坏",
            "原因",
            "不准",
            "异常",
            "零",
            "为0",
            "为 0",
            "为什么",
            "故障",
            "不对",
            "正常吗",
            "一直",
        ])
    {
        return Some(humidity(e));
    }
    if has(&["放电", "出光"])
        && has(&["误发", "误出光", "能量", "出光了", "证明", "误放电", "意外"])
    {
        return Some(check(
            "discharge",
            "laserread",
            "累计放电计数不能证明某次激光到达样品。",
            "分钟快照看不到两次采样之间的全部动作，也不能测量到样能量。",
            "核对同一任务的出光事件和独立能量记录。",
            "先对齐任务、计数变化与光电信号；有放电而无光信号时再核光路及测量端。",
            &["laser", "trend:laser.discharge_counter", "kb:laser"],
        ));
    }
    if has(&["丢帧", "丢谱"]) && has(&["失败", "显示", "队列", "丢谱"]) {
        return Some(check(
            "queue",
            "stream",
            format!(
                "显示队列累计丢帧 {}，采集失败计数 {}。",
                number(&s.stream["dropped_frames"], ""),
                number(&s.measurement["shots_failed"], "")
            ),
            "显示队列丢帧不等于采集失败。",
            "对齐同一会话的采集、写盘和显示计数变化。",
            "采集与写盘持续增长但显示丢帧时，优先核对订阅端；采集失败增加时再看采集错误码。",
            &["stream", "measurement", "kb:pipeline"],
        ));
    }
    None
}

pub(super) fn render(
    a: Assessment,
    e: &Entry,
    ctx: &context::Context,
    explicit: bool,
    detailed: bool,
) -> Value {
    let mut a = a;
    a.cites.push("limits".into());
    let sources: BTreeMap<_, _> = ctx
        .rows
        .iter()
        .filter(|(id, _)| a.cites.contains(id))
        .cloned()
        .collect();
    a.cites.retain(|id| sources.contains_key(id));
    let mut text = match a.id {
        "humidity_sensor" => format!("{}{}", a.finding, a.next),
        _ => format!("{}{}", a.finding, a.boundary),
    };
    if detailed {
        if a.id == "humidity_sensor" {
            text.push_str(a.boundary)
        } else {
            text.push_str(a.next)
        }
        text.push_str(a.discriminate);
    }
    let groups: Vec<_> = ctx
        .groups
        .iter()
        .filter(|g| context::route_id(g["issue"].as_str().unwrap_or("")) == Some(a.route))
        .collect();
    let related = if explicit && groups.is_empty() && a.id != "no_comparison" {
        context::checks_for(a.route)
    } else {
        Vec::new()
    };
    json!({"mode":"physics","frame_id":e.report.id,"at":now(),"sample_at":e.report.latest.at,"paragraphs":[{"text":text,"cites":a.cites}],"sources":sources,"assessment":a,"investigations":groups,"related":related,"show_checks":explicit,"detailed":detailed,"rejected":0})
}

/// Reject known unsupported propositions even when the cited number occurs in a
/// different field. A rejected model sentence is never displayed as an observation.
pub(super) fn conflict(text: &str, cites: &[String], e: &Entry) -> Option<&'static str> {
    let s = &e.report.latest;
    let d = &s.diagnostics;
    let cited = |k: &str| cites.iter().any(|id| id == k);
    let history = cites
        .iter()
        .any(|id| id == "history" || id == "previous" || id.starts_with("case:"));
    if !text.starts_with("原理：")
        && cites.iter().all(|id| {
            matches!(id.as_str(), "limits" | "version")
                || id.starts_with("fault:")
                || id.starts_with("kb:")
                || id.starts_with("design:")
        })
    {
        return Some("只有背景资料");
    }
    if history
        && cites
            .iter()
            .all(|id| id == "history" || id == "previous" || id.starts_with("case:"))
        && contains(text, &["目前", "当前", "现在", "本时段", "此刻", "本次"])
    {
        return Some("历史资料不能证明当前状态");
    }
    for clause in text.split(['。', '！', '；', '\n', '，', ';']) {
        let c = clause.replace([' ', '\t'], "");
        let has = |words: &[&str]| contains(&c, words);
        if has(&[
            "无法",
            "不能",
            "不可",
            "不代表",
            "未证实",
            "未确认",
            "不能据此",
            "无法得出",
            "不表示",
            "未必",
            "不能确定",
            "并不",
            "不证明",
            "不支持",
            "未发现",
            "不等同",
            "不意味着",
            "不构成",
            "不应",
            "不足",
            "没有证据",
            "不确认",
            "不是",
            "不足以",
            "不等于",
            "不说明",
            "不意味着",
            "并非",
            "尚无",
            "不一定",
            "待核",
            "如果",
            "假如",
            "若",
            "是否",
            "？",
            "?",
        ]) {
            continue;
        }
        if has(&["激光器内部温度", "激光内部温度", "激光器温度", "激光头温度"])
            && has(&["℃", "°C", "摄氏度"])
        {
            return Some("缺少激光内部测温");
        }
        if has(&[
            "已对焦",
            "确认对焦",
            "对焦成功",
            "说明测距准确",
            "测距稳定可靠",
            "正好在焦点",
            "已经聚焦",
            "测距绝对准确",
            "测距准确无误",
            "样品在焦点上",
            "确认离焦",
            "已确认焦点",
        ]) {
            return Some("缺少焦面标定证据");
        }
        if has(&[
            "外触发成功",
            "触发已成功",
            "外触发正常",
            "已经同步",
            "触发同步成功",
            "同步已经成功",
            "已成功触发",
            "确认触发成功",
        ]) {
            return Some("缺少同步波形证据");
        }
        if has(&[
            "激光能量已衰减",
            "激光能量衰减了",
            "激光功率已下降",
            "实测脉冲能量",
            "到样能量为",
            "脉冲能量为",
            "样品含水率为",
            "样品含水量为",
        ]) {
            return Some("缺少独立物理测量");
        }
        if has(&[
            "电机正在转",
            "电机正在以",
            "电机实际转速",
            "检测头已经到位",
            "检测头已到位",
            "确认电机在转",
        ]) {
            return Some("缺少机械反馈");
        }
        if has(&[
            "探头已损坏",
            "探头已坏",
            "探头确实损坏",
            "确认湿度探头损坏",
            "湿度传感器坏了",
            "湿度探头坏了",
            "探头肯定坏",
            "确定湿度传感器损坏",
            "探头损坏已确认",
            "485线接反了",
            "确认接反",
            "确认线路反接",
        ]) {
            return Some("未做独立部件核查");
        }
        if has(&[
            "已经确认弱光",
            "出现弱光报警",
            "发生了弱光",
            "检测到弱光",
            "确认光谱变弱",
        ]) && !e.report.issues.contains_key("intensity.WEAK")
        {
            return Some("没有对应的弱光事件");
        }
        if has(&["没有故障", "无任何故障", "全部正常", "整机正常"])
            && matches!(
                e.report.state.as_str(),
                "fault" | "blocked" | "communication" | "incomplete"
            )
        {
            return Some("状态与整机报告冲突");
        }
        if has(&["输出频率", "变频器输出"])
            && !has(&[
                "给定", "参考", "设定", "历史", "趋势", "此前", "曾经", "变化", "最高", "最低",
            ])
            && let Some((prefix, _)) = c.split_once("Hz")
        {
            let num = prefix
                .rsplit(|ch: char| !(ch.is_ascii_digit() || matches!(ch, '.' | '-' | '+')))
                .next()
                .and_then(|v| v.parse::<f64>().ok());
            if let Some(n) = num
                && (!cited("motor")
                    || !usable(s, "motor")
                    || d["motor"]["frequency_hz"].as_f64() != Some(n))
            {
                return Some("频率与末次输出回读不符");
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::super::super::tests::clean;
    use super::*;
    fn fixture() -> Entry {
        let mut frame = clean();
        for s in &mut frame.samples {
            s.diagnostics["motor"]["reference_hz"] = json!(42.5);
            s.diagnostics["intensity"] = json!({"state":"idle","frames":0,"alarm":false});
            s.diagnostics["rangefinder"]["confidence_percent"] = json!(100);
        }
        let cfg = Config::load(Path::new("config/libs-dx.toml")).unwrap();
        let report = agent::analyze(&cfg, &frame, None);
        Entry {
            received: frame.start + PERIOD,
            frame,
            report,
        }
    }
    #[test]
    fn a_real_number_with_the_wrong_physical_meaning_is_not_evidence() {
        let e = fixture();
        for (text, id) in [
            ("激光器内部温度为 24 ℃。", "air_conditioner"),
            ("输出频率 42.5 Hz。", "motor"),
            ("外触发成功。", "gate"),
            ("样品含水率为 50%。", "air_conditioner"),
            ("测距准确无误。", "rangefinder"),
            ("当前温度 24 ℃。", "history"),
        ] {
            assert!(conflict(text, &[id.to_owned()], &e).is_some(), "{text}");
        }
        for text in [
            "变频器输出频率为 0 Hz。",
            "不能证明外触发成功。",
            "不能判定湿度探头已损坏。",
        ] {
            assert!(conflict(text, &["motor".into()], &e).is_none(), "{text}");
        }
    }
    #[test]
    fn same_request_changes_when_measurement_or_contradiction_changes() {
        let mut e = fixture();
        let q = "能确认电机转动吗";
        assert!(assess(&e, q).unwrap().finding.contains("已停止"));
        e.report.latest.diagnostics["motor"]["frequency_hz"] = json!(42.5);
        assert!(assess(&e, q).unwrap().finding.contains("矛盾"));
        e.report.latest.diagnostics["motor"]["stopped"] = json!(false);
        let run = assess(&e, q).unwrap();
        assert!(!run.finding.contains("已停止"));
        assert!(run.boundary.contains("不能证明"));
        e.report.latest.diagnostics["motor"]["status_error"] = json!("timeout");
        assert!(!assess(&e, q).unwrap().finding.contains("42.5"));
        assert!(
            !assess(&e, "湿度传感器坏了吗")
                .unwrap()
                .finding
                .contains("报告湿度传感器故障")
        );
        e.report.latest.diagnostics["air_conditioner"]["alarms"] = json!(["humidity_sensor_fault"]);
        assert!(
            assess(&e, "湿度传感器坏了吗")
                .unwrap()
                .finding
                .contains("报告湿度传感器故障")
        );
    }
    #[test]
    fn pressure_needs_observed_order_and_is_not_a_bus_diagnosis() {
        let mut e = fixture();
        assert!(pressure(&e).is_none());
        e.frame.samples[3]
            .errors
            .push("param_get: (os error 231)".into());
        e.frame.samples[3].settings = Value::Null;
        e.frame.samples[3].diagnostics["intensity"]["state"] = json!("unavailable");
        assert!(!pressure(&e).unwrap().finding.contains("下一分钟"));
        e.frame.samples[4].diagnostics["intensity"]["state"] = json!("reset");
        let a = pressure(&e).unwrap();
        assert!(a.finding.contains("下一分钟"));
        assert!(a.boundary.contains("不能据此"));
        e.frame.samples.remove(4);
        assert!(!pressure(&e).unwrap().finding.contains("下一分钟"));
    }
    #[test]
    fn single_low_comparison_is_not_an_alarm_and_idle_does_not_clear_one() {
        let mut e = fixture();
        assert_eq!(light(&e).id, "no_comparison");
        e.frame.samples[7].diagnostics["intensity"] =
            json!({"state":"measured","frames":1,"min_ratio_pct":12.0});
        assert_eq!(light(&e).id, "relative_light");
        e.frame.samples[8].diagnostics["intensity"] =
            json!({"state":"weak","opened":true,"frames":3,"min_ratio_pct":11.0});
        e.report.latest.diagnostics["intensity"]["alarm"] = json!(true);
        assert!(light(&e).finding.contains("保留"));
    }
}
