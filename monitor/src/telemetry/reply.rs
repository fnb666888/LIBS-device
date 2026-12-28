//! Chat is scoped to the question. The resident worker still sees the full frame.
use super::*;
use crate::answers::Paragraph;

fn mentions(q: &str, words: &[&str]) -> bool {
    words.iter().any(|w| q.contains(w))
}

#[derive(Clone, Copy, PartialEq)]
enum Topic {
    Air,
    Laser,
    Drive,
    Range,
    Spectrum,
    Light,
    Host,
    Lamp,
    Gate,
    Job,
    Other,
}
use Topic::*;
fn topic(q: &str) -> Topic {
    let mut matched = [
        (Air, &["湿度", "柜温", "空调", "柜内", "温湿度"][..]),
        (Light, &["弱光", "强度", "弱谱", "光谱弱"]),
        (
            Job,
            &["触发", "采集", "采谱", "积分", "丢帧", "写盘", "预测"],
        ),
        (Gate, &["门禁", "联锁", "急停", "布防"]),
        (Laser, &["激光", "光闸", "放电"]),
        (Drive, &["变频", "大电机", "电机", "移位", "su300"]),
        (Range, &["测距", "距离", "置信度"]),
        (Spectrum, &["光谱仪", "波长", "像素"]),
        (
            Host,
            &["工控机", "ipc", "cpu", "内存", "磁盘", "管道", "231"],
        ),
        (Lamp, &["三色灯", "指示灯", "蜂鸣", "声光"]),
    ]
    .into_iter()
    .filter(|(_, words)| mentions(q, words));
    match (matched.next(), matched.next()) {
        (Some((one, _)), None) => one,
        (None, None) if q.contains("温度") => Air,
        _ => Other,
    }
}

pub(super) struct Question {
    topic: Topic,
    pub diagnosis: bool,
    pub detailed: bool,
    pub explicit_ranks: bool,
    pub overview: bool,
    pub followup: bool,
}
impl Question {
    pub fn parse(req: &Ask) -> Self {
        let q = req.question.to_lowercase();
        let explicit_ranks = mentions(
            &q,
            &[
                "top3",
                "top 3",
                "前三",
                "三个位置",
                "三个故障",
                "三处",
                "三个原因",
                "3个位置",
            ],
        );
        let overview = mentions(&q, &["整机", "全机", "全部设备", "所有设备", "这台仪器"]);
        let followup = !req.previous_questions.is_empty()
            && (mentions(
                &q,
                &[
                    "它",
                    "这个",
                    "刚才",
                    "这些",
                    "那个",
                    "上一条",
                    "详细说",
                    "接着",
                    "还需要",
                    "为什么呢",
                    "怎么判断",
                ],
            ) || topic(&q) == Other
                && !overview
                && !mentions(
                    &q,
                    &[
                        "整台",
                        "哪些故障",
                        "有什么故障",
                        "有哪些异常",
                        "当前异常",
                        "全局",
                    ],
                ));
        let topic = if overview {
            Other
        } else if followup
            && topic(&q) == Other
            && mentions(
                &q,
                &[
                    "它",
                    "这个",
                    "刚才",
                    "这些",
                    "为什么是零",
                    "那为什么",
                    "那怎么",
                ],
            )
        {
            req.previous_questions
                .iter()
                .rev()
                .map(|s| topic(&s.to_lowercase()))
                .find(|t| *t != Other)
                .unwrap_or(Other)
        } else {
            topic(&q)
        };
        let diagnosis = explicit_ranks
            || mentions(
                &q,
                &[
                    "为什么",
                    "怎么",
                    "原因",
                    "排查",
                    "坏",
                    "诊断",
                    "故障",
                    "异常",
                    "不对",
                    "不通",
                    "告警",
                    "报警",
                    "问题",
                    "哪里",
                    "核查",
                    "不转",
                    "没谱",
                    "不亮",
                    "不工作",
                    "不正常",
                    "不准",
                    "一直",
                    "确认",
                    "依据",
                ],
            );
        Self {
            topic,
            diagnosis,
            detailed: mentions(
                &q,
                &[
                    "详细",
                    "逐项",
                    "展开",
                    "完整",
                    "全部参数",
                    "列出所有",
                    "原始字段",
                    "原始数据",
                    "过程",
                    "明细",
                ],
            ),
            explicit_ranks,
            overview,
            followup,
        }
    }
    pub fn instructions(&self) -> &'static str {
        if self.detailed {
            "按用户要求展开相关证据和判断过程，避免重复。"
        } else if self.explicit_ranks {
            "用户明确要看优先排查位置。用简短结论引出排序，位置与检查方法由界面展示；没有对应异常但用户要求假设时，在正文列出至多三个有依据的核查假设。"
        } else if self.topic == Air && self.diagnosis {
            "只用一段。问湿度零值的原因时，若无故障位，先指出读数不能确定根因，然后直接告诉工程师怎样对照空调面板区分探头和通信问题。现场与核查依据一起引用。不重复读数。"
        } else if self.diagnosis {
            "用一段短答，先说结论或尚不能判断的原因，必要时再给最有区分度的一项核查，最多三句。问有哪些故障时只列相关异常及恢复状态；不要列正常项。"
        } else {
            "简单问题只用一句。读数给值和单位，状态说具体状态。没有可比样本就直接说无法判断，不能称为不弱。多个问题逐一回答。"
        }
    }
    fn relevant(&self, key: &str) -> bool {
        let device = key.split('.').next().unwrap_or("");
        match self.topic {
            Air => device == "air_conditioner",
            Laser => device == "laser",
            Drive => device == "vfd",
            Range => device == "rangefinder",
            Spectrum => device == "spectrometers",
            Light => device == "intensity",
            Host => device == "ipc",
            Lamp => device == "lamp",
            Gate => matches!(device, "gate" | "laser"),
            Job => matches!(
                device,
                "measurement" | "stream" | "prediction" | "spectrometers" | "gate"
            ),
            Other => true,
        }
    }
    pub fn scope(&self, ctx: &mut context::Context, req: &Ask) {
        ctx.groups
            .retain(|g| self.diagnosis && self.relevant(g["issue"].as_str().unwrap_or("")));
        if !self.diagnosis || !ctx.groups.is_empty() {
            ctx.related.clear();
        }
        if self.topic == Other || self.detailed || self.followup || self.overview {
            return;
        }
        let topics: &[&str] = match self.topic {
            Air => &["air_conditioner", "aux", "humidity", "climate"],
            Laser => &[
                "laser",
                "gate",
                "settings",
                "laserfault",
                "interlock",
                "laserheat",
            ],
            Drive => &["motor", "gate", "vfd_codes", "drive", "travel"],
            Range => &["rangefinder", "aux", "range"],
            Spectrum => &[
                "spectrometer_channels",
                "spectrometer",
                "settings",
                "measurement",
                "spec",
                "axis",
            ],
            Light => &[
                "intensity",
                "measurement",
                "rangefinder",
                "laser",
                "settings",
                "spectrometer_channels",
                "weak",
                "quality",
            ],
            Host => &["ipc", "health", "ports", "pipe", "host", "storage"],
            Lamp => &["indicator", "gate", "aux", "lamp"],
            Gate | Job => &[
                "gate",
                "measurement",
                "laser",
                "motor",
                "stream",
                "spectrometer_channels",
                "settings",
                "prediction",
                "sequence",
                "pipeline",
                "trigger",
            ],
            Other => &[],
        };
        ctx.rows.retain(|(id, _)| {
            if req.evidence_ids.contains(id)
                || matches!(
                    id.as_str(),
                    "window"
                        | "link"
                        | "cache"
                        | "health"
                        | "ports"
                        | "events"
                        | "version"
                        | "limits"
                        | "observation:pipe"
                )
            {
                return true;
            }
            if let Some(key) = id.strip_prefix("issue:") {
                return self.relevant(key);
            }
            if let Some(code) = id.strip_prefix("fault:") {
                return ctx.groups.iter().any(|g| {
                    g["options"]
                        .as_array()
                        .is_some_and(|a| a.iter().any(|v| v == code))
                }) || ctx.related.iter().any(|v| v["id"] == code)
                    || (req.question.contains("湿度") && matches!(code, "A04" | "A06" | "A07"));
            }
            if id.starts_with("case:")
                || id.starts_with("design:")
                || matches!(
                    id.as_str(),
                    "history" | "previous" | "kb:topology" | "kb:overview"
                )
            {
                return self.diagnosis
                    || mentions(
                        &req.question,
                        &["历史", "以前", "上次", "上个", "变化", "工单", "设计"],
                    );
            }
            id.split([':', '.']).any(|word| topics.contains(&word))
        });
    }
}

fn answer(e: &Entry, text: String, ids: &[&str]) -> Value {
    let paragraphs = [Paragraph {
        text,
        cites: ids.iter().map(|x| x.to_string()).collect(),
    }];
    json!({"frame_id":e.report.id,"at":now(),"mode":"reading","paragraphs":paragraphs,"investigations":[],"rejected":0})
}

pub(super) fn live_status(e: &Entry, q: &Ask) -> Option<Value> {
    let s = &e.report.latest;
    let query = q.question.trim().trim_end_matches(['？', '?', '。']);
    let key = ["现在", "当前", "目前", "最新"]
        .iter()
        .find_map(|p| query.strip_prefix(p))
        .unwrap_or(query)
        .trim_start_matches('的');
    let overview = matches!(
        key,
        "设备状态"
            | "设备状态怎么样"
            | "设备状态如何"
            | "整机状态"
            | "巡检状态"
            | "巡检状态怎么样"
            | "仪器状态"
            | "仪器状态怎么样"
            | "在巡检吗"
            | "在检测吗"
            | "仪器在做什么"
            | "业务状态"
            | "运行状态"
    );
    let position = matches!(
        key,
        "在哪条带" | "仪器在哪条带" | "在哪个位置" | "仪器位置" | "位置" | "在哪条带上"
    );
    let feed = matches!(key, "哪条带来料" | "有料吗" | "有来料吗" | "来料状态");
    if !overview && !position && !feed {
        return None;
    }
    let v = &s.status["inspection"];
    let pos = match v["position_state"].as_str() {
        Some("at_A") => "已到 A 带",
        Some("at_B") => "已到 B 带",
        Some("moving_A_to_B") => "正从 A 带移向 B 带",
        Some("moving_B_to_A") => "正从 B 带移向 A 带",
        _ => "位置未确认",
    };
    let material = match v["feed_mask"].as_i64() {
        Some(0) => "两带无来料",
        Some(1) => "A 带报来料",
        Some(2) => "B 带报来料",
        Some(3) => "两带都报来料",
        _ => "来料信号未知",
    };
    let phase = match v["phase"].as_str() {
        Some("idle") => "自动巡检已停用",
        Some("setup") => "巡检等待配置",
        Some("waiting_feed") => "巡检待料",
        Some("waiting_position") => "等待到位反馈",
        Some("waiting_signal") => "等待来料信号",
        Some("waiting_range") => "等待新测距",
        Some("waiting_material") => "料层或距离超窗",
        Some("moving") => "正在换带",
        Some("preparing") => "测量准备中",
        Some("measuring") => "检测作业中",
        Some("fault") => "巡检异常停止",
        Some("round_end") => "本轮结束",
        Some("starting") => "巡检启动中",
        _ => "巡检状态未知",
    };
    let capture = match s.measurement["running"].as_bool() {
        Some(true) => "测量作业运行中",
        Some(false) => "未在采集",
        _ => "采集状态未知",
    };
    let text = if s.status["running"] != true {
        "本次未读到工控机业务状态，不能确认设备当前状态。".into()
    } else if position {
        format!("{pos}。")
    } else if feed {
        format!("{material}。网络信号不等同于现场判矿。")
    } else {
        format!("{phase}，{capture}。{pos}，{material}。")
    };
    let mut val = answer(e, text, &["inspection", "measurement", "cache"]);
    val["sample_at"] = json!(s.at);
    val["sources"] = json!({"inspection":context::reading_source(v),"measurement":context::reading_source(&s.measurement),"cache":format!("业务进程：{}",s.status["running"])});
    Some(val)
}

// Exact, unambiguous lookups never require a language model. Leave comparisons,
// compound questions, diagnosis and references to the normal evidence path.
pub(super) fn reading(e: &Entry, req: &Ask, kind: &Question) -> Option<Value> {
    if kind.diagnosis
        || kind.overview
        || kind.detailed
        || kind.followup
        || !req.evidence_ids.is_empty()
    {
        return None;
    }
    let q = req.question.trim().to_lowercase();
    let mut core = q.trim_end_matches(['？', '?', '。', '！', '!']).trim();
    for prefix in [
        "请问",
        "帮我查一下",
        "请查一下",
        "看一下",
        "现在的",
        "目前的",
        "当前的",
        "现在",
        "目前",
        "当前",
        "最新的",
        "最新",
    ] {
        core = core.strip_prefix(prefix).unwrap_or(core).trim();
    }
    for suffix in [
        "是多少",
        "有多少",
        "是多少度",
        "多少度",
        "多少",
        "怎么样",
        "是什么",
        "呢",
        "的值",
    ] {
        if let Some(trim) = core.strip_suffix(suffix) {
            core = trim.trim();
            break;
        }
    }
    let s = &e.report.latest;
    let d = &s.diagnostics;
    if matches!(
        core,
        "光谱强度弱吗"
            | "强度弱吗"
            | "光谱强度"
            | "光谱强度正常吗"
            | "有没有弱光"
            | "光谱弱吗"
            | "光谱强度如何"
    ) {
        let idle = e.frame.samples.iter().all(|sample| {
            let light = &sample.diagnostics["intensity"];
            light["state"] == "idle"
                && light["alarm"] != true
                && light["opened"] != true
                && light["frames"] == 0
                && sample.measurement["running"] == false
        });
        if idle && !e.report.issues.contains_key("intensity.WEAK") {
            let mut response = answer(
                e,
                "这个时段没有新光谱，无法判断强度是否偏弱。".into(),
                &["intensity", "measurement"],
            );
            response["sample_at"] = json!(s.at);
            response["sources"] = json!({"intensity":context::reading_source(&d["intensity"]),"measurement":context::reading_source(&s.measurement)});
            return Some(response);
        }
        return None;
    }
    let (device, field, name, unit) = match core {
        "柜温" | "柜内温度" | "机柜温度" | "空调温度" | "柜子里温度" | "柜内的温度" => {
            ("air_conditioner", "temperature_c", "柜内温度", " ℃")
        }
        "湿度" | "柜内湿度" | "空调湿度" | "机柜湿度" => {
            ("air_conditioner", "humidity_percent", "柜内湿度", "% RH")
        }
        "距离" | "测距" | "测距仪读数" | "测距距离" => {
            ("rangefinder", "distance_mm", "测距仪读数", " mm")
        }
        "测距置信度" | "置信度" => ("rangefinder", "confidence_percent", "测距置信度", "%"),
        "放电计数" | "累计放电次数" | "激光器放电次数" => {
            ("laser", "discharge_counter", "激光器累计放电", " 次")
        }
        "变频器输出频率" | "电机输出频率" => {
            ("motor", "frequency_hz", "变频器输出频率", " Hz")
        }
        "变频器给定频率" => ("motor", "reference_hz", "变频器给定频率", " Hz"),
        "cpu占用" | "cpu使用率" | "工控机cpu占用" => {
            ("ipc", "cpu_pct", "工控机 CPU 占用率", "%")
        }
        "内存占用" | "内存使用率" => ("ipc", "memory_pct", "工控机内存占用率", "%"),
        _ => return None,
    };
    let row = &d[device];
    let valid = (device == "ipc"
        || (s.status["running"] == true && s.status["health"][device]["opened"] != false))
        && row["opened"] != false
        && !["error", "status_error", "parameters_error", "last_error"]
            .iter()
            .any(|k| row[*k].as_str().is_some_and(|x| !x.is_empty()));
    let text = match row[field].as_f64().filter(|_| valid) {
        None => format!("末次采样没有可用的{name}读数。"),
        Some(0.) if field == "humidity_percent" => "湿度读数为 0% RH，实际湿度待核实。".to_owned(),
        Some(x) => format!("{name} {}{unit}。", (x * 1000.).round() / 1000.),
    };
    let mut response = answer(e, text, &[device]);
    response["sample_at"] = json!(s.at);
    response["sources"] = json!({(device):context::reading_source(row)});
    Some(response)
}

#[cfg(test)]
mod tests {
    use super::super::super::tests::clean;
    use super::*;
    fn request(q: &str) -> Ask {
        serde_json::from_value(json!({"question":q})).unwrap()
    }
    #[test]
    fn no_light_verdict_without_measurements_or_when_an_alarm_is_latched() {
        let mut f = clean();
        let cfg = Config::load(Path::new("config/libs-dx.toml")).unwrap();
        for s in &mut f.samples {
            s.diagnostics["intensity"] = json!({"state":"idle","frames":0,"alarm":false});
        }
        let report = agent::analyze(&cfg, &f, None);
        let mut e = Entry {
            received: f.start + PERIOD,
            frame: f,
            report,
        };
        let req = request("光谱强度弱吗？");
        let kind = Question::parse(&req);
        let row = reading(&e, &req, &kind).unwrap();
        assert!(
            row["paragraphs"][0]["text"]
                .as_str()
                .unwrap()
                .contains("无法判断")
        );
        e.frame.samples[2].diagnostics["intensity"]["alarm"] = json!(true);
        assert!(reading(&e, &req, &kind).is_none());
        let req = request("柜温多少？");
        e.report.latest.diagnostics["air_conditioner"]["parameters_error"] = json!("timeout");
        let row = reading(&e, &req, &Question::parse(&req)).unwrap();
        assert!(
            row["paragraphs"][0]["text"]
                .as_str()
                .unwrap()
                .contains("没有可用")
        );
    }
}
