//! S0: interpret one cached businessd sample. S1: keep evidence across consecutive minutes.
use super::*;
use crate::{
    device::Outcome,
    observe::Observation,
    rules::{self, Severity},
};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Serialize, Deserialize, Debug)]
pub(super) struct Issue {
    device: String,
    rule: String,
    kind: String,
    title: String,
    detail: String,
    check: String,
    first: i64,
    last: i64,
    hits: u32,
    consecutive: u32,
    normal: u32,
    confirmed: bool,
    recovered: bool,
}
#[derive(Serialize, Deserialize, Debug)]
pub(super) struct Report {
    pub id: String,
    pub start: i64,
    pub state: String,
    pub samples: usize,
    missing_minutes: usize,
    pub latest: Sample,
    pub issues: BTreeMap<String, Issue>,
    pub summary: String,
}
#[derive(Default)]
struct Check {
    at: i64,
    hits: BTreeMap<String, Issue>,
    unknown: BTreeSet<String>,
}
impl Check {
    fn add(
        &mut self,
        device: &str,
        rule: &str,
        kind: &str,
        title: &str,
        detail: impl Into<String>,
        check: &str,
    ) {
        if matches!(kind, "unknown" | "communication") {
            self.unknown.insert(device.into());
        }
        self.hits.insert(
            format!("{device}.{rule}"),
            Issue {
                device: device.into(),
                rule: rule.into(),
                kind: kind.into(),
                title: title.into(),
                detail: detail.into(),
                check: check.into(),
                first: self.at,
                last: self.at,
                hits: 1,
                consecutive: 1,
                normal: 0,
                confirmed: kind == "fault",
                recovered: false,
            },
        );
    }
    fn missing(&mut self, device: &str, detail: &str) {
        self.add(
            device,
            "INCOMPLETE",
            "unknown",
            "数据不足",
            detail,
            "核对设备是否启用、缓存是否有效",
        )
    }
    fn s0(&mut self, cfg: &Config, device: &str, fields: Value) {
        let obs = Observation {
            device: device.into(),
            at: self.at.to_string(),
            outcome: Outcome::Ok,
            error: None,
            fields: fields.as_object().cloned().unwrap_or_default(),
            duration_ms: 0,
            raw_sha256: String::new(),
        };
        // Never infer an unrequested discharge from two idle snapshots a minute apart.
        for f in rules::evaluate(cfg, &obs, None) {
            let kind = match f.rule {
                "LASER_ESTOP" | "LASER_INTERLOCK" => "interlock",
                _ if f.severity == Severity::Critical => "fault",
                _ => "warning",
            };
            self.add(device, f.rule, kind, &f.title, f.detail, &f.cause);
            if f.severity == Severity::Critical {
                self.hits
                    .get_mut(&format!("{device}.{}", f.rule))
                    .unwrap()
                    .confirmed = true;
            }
        }
    }
}
fn inspect(cfg: &Config, s: &Sample, prev: Option<&Sample>) -> Check {
    let mut c = Check {
        at: s.at,
        ..Check::default()
    };
    let st = &s.status;
    let diag = &s.diagnostics;
    let inspection = &st["inspection"];
    if inspection["phase"] == "fault" {
        c.add(
            "inspection",
            "STOPPED",
            "fault",
            "巡检因异常停止",
            "工控机巡检状态为 fault",
            "查看工控机停机记录和两侧反馈",
        );
    }
    let intensity = &diag["intensity"];
    if intensity["opened"] == true || intensity["alarm"] == true {
        c.add(
            "intensity",
            "WEAK",
            "warning",
            "光谱相对强度偏弱",
            intensity.to_string(),
            "对照同条件历史强度，核对收光、焦点和激发链路",
        );
        let issue = c.hits.get_mut("intensity.WEAK").unwrap();
        issue.confirmed = true;
        issue.recovered = intensity["alarm"] == false;
    }
    if intensity["state"] != "measured" {
        c.unknown.insert("intensity".into());
    }
    if intensity["state"] == "unavailable" || intensity["invalid"].as_u64().is_some_and(|n| n > 0) {
        c.missing("intensity", "本地强度样本不完整或参数不可用，不能当作弱光");
    }
    let ipc = &diag["ipc"];
    for (field, rule, title, threshold) in [
        ("cpu_pct", "CPU_HIGH", "工控机 CPU 高负载", 90.),
        ("memory_pct", "MEMORY_HIGH", "工控机内存占用偏高", 90.),
    ] {
        if let Some(n) = ipc[field].as_f64().filter(|v| *v >= threshold) {
            c.add(
                "ipc",
                rule,
                "warning",
                title,
                format!("{n:.1}%"),
                "核对连续样本和工控机任务管理器",
            )
        }
    }
    if let Some(n) = ipc["disk_free_bytes"]
        .as_u64()
        .filter(|v| *v < 5 * 1024 * 1024 * 1024)
    {
        c.add(
            "ipc",
            "DISK_LOW",
            "warning",
            "工控机系统盘可用空间不足",
            format!("{:.2} GiB", n as f64 / 1073741824.),
            "检查采集存储空间和写盘积压",
        )
    }
    if !s.errors.is_empty() {
        c.add(
            "ipc",
            "SOURCE",
            "communication",
            "业务接口读取失败",
            s.errors.join("；"),
            "检查 businessd 进程和命名管道",
        )
    }
    if st["running"] != true {
        c.missing("ipc", "未取得运行中的 businessd 快照");
        return c;
    }
    for (name, key) in [
        ("laser", "laser"),
        ("motor", "vfd"),
        ("air_conditioner", "air_conditioner"),
        ("rangefinder", "rangefinder"),
        ("spectrometer", "spectrometers"),
        ("indicator", "lamp"),
    ] {
        let h = &st["health"][name];
        if h["configured"] != true {
            c.missing(key, "未配置或未上报该设备");
            continue;
        }
        let endpoint = h["endpoint"].as_str().unwrap_or("");
        let d = match name {
            "indicator" => &st["indicator"],
            "spectrometer" => &diag["spectrometer_channels"],
            _ => &diag[name],
        };
        if !s.ports.is_empty()
            && endpoint.starts_with("COM")
            && endpoint[3..].parse::<u16>().is_ok()
            && !s.ports.iter().any(|p| p.eq_ignore_ascii_case(endpoint))
        {
            c.add(
                key,
                "PORT_ABSENT",
                "communication",
                "配置的串口未枚举",
                format!("{endpoint} 不在串口列表中"),
                "核对 USB 模块、上游集线器和端口映射",
            );
        }
        if h["opened"] != true || d["opened"] == false {
            c.add(
                key,
                "NOT_OPEN",
                "communication",
                "设备接口未打开",
                format!("{endpoint} {}", h["note"].as_str().unwrap_or("")),
                "核对设备供电、端口及占用情况",
            );
            continue;
        }
        for field in ["error", "status_error", "parameters_error", "last_error"] {
            if let Some(e) = d[field].as_str().filter(|x| !x.is_empty()) {
                c.add(
                    key,
                    field,
                    "communication",
                    "未取得有效回读",
                    format!("{endpoint} {e}"),
                    "检查通讯及设备响应，不能据此断定硬件损坏",
                )
            }
        }
        match name {
            "laser" => {
                let bits = d["fault_bits"].as_u64().and_then(|x| u8::try_from(x).ok());
                if bits.is_none()
                    || [
                        "interlock_1",
                        "interlock_2",
                        "emergency_stop",
                        "overtemperature",
                        "q_gate_open",
                    ]
                    .iter()
                    .any(|f| !d[*f].is_boolean())
                    || !d["work_state"].is_u64()
                    || !d["discharge_counter"].is_u64()
                {
                    c.missing(key, "缺少激光器状态或联锁回读")
                }
                c.s0(cfg,key,json!({"faults_any":bits.map(|n|n!=0),"faults_active":bits.map(crate::hw::laser::fault_names),"interlock_1_closed":d["interlock_1"],"interlock_2_closed":d["interlock_2"],"emergency_stop":d["emergency_stop"],"overtemperature":d["overtemperature"]}));
            }
            "motor" => {
                let code = d["fault_code"].as_u64().and_then(|v| u16::try_from(v).ok());
                if code.is_none() || !d["frequency_hz"].is_number() || !d["stopped"].is_boolean() {
                    c.missing(key, "缺少变频器故障码、频率或停机回读")
                }
                c.s0(cfg,key,json!({"fault_code":code,"fault_label":code.map(crate::hw::modbus::vfd_fault_label)}));
                if d["forward_limit"] == true && d["reverse_limit"] == true {
                    c.add(
                        key,
                        "LIMITS",
                        "warning",
                        "两侧限位同时触发",
                        format!("DI={}", d["input_word"]),
                        "核对限位开关与有效电平配置",
                    )
                }
                if let Some(err) = d["jog_error"].as_str().filter(|x| !x.is_empty()) {
                    c.add(
                        key,
                        "JOG",
                        "warning",
                        "点动异常",
                        err,
                        "检查点动和方向回读记录",
                    )
                }
            }
            "rangefinder" => {
                if !d["sample_counter"].is_u64() {
                    c.missing(key, "无有效的测距采样计数")
                } else {
                    c.s0(cfg,key,json!({"distance_valid":d["distance_mm"].is_number(),"distance_mm":d["distance_mm"],"distance_invalid_reason":"读到计数但距离无效"}));
                }
            }
            "spectrometer" => {
                if let Some(channels) = d.as_array() {
                    let devices:Vec<_>=channels.iter().filter(|v|v["serial"].is_string() && v["pixels"].as_u64().is_some_and(|n|n>0) && v["wavelength_min_nm"].is_number() && v["wavelength_max_nm"].is_number()).map(|v|json!({"serial":v["serial"],"min_nm":v["wavelength_min_nm"],"max_nm":v["wavelength_max_nm"],"status":"usb_available"})).collect();
                    if devices.is_empty() || devices.len() != channels.len() {
                        c.add(
                            key,
                            "CHANNELS",
                            "communication",
                            "光谱通道未就绪",
                            format!("有效 {}/{}", devices.len(), channels.len()),
                            "检查 USB 和 SDK 枚举结果",
                        )
                    }
                    c.s0(cfg, key, json!({"devices":devices}));
                } else {
                    c.missing(key, "缺少通道列表")
                }
            }
            "air_conditioner" => {
                if !d["temperature_c"].is_number()
                    || !d["humidity_percent"].is_number()
                    || !d["mode_code"].is_number()
                    || !d["alarms"].is_array()
                    || !d["fault"].is_boolean()
                {
                    c.missing(key, "空调温湿度、模式或告警回读不完整")
                }
                if d["fault"] == true || d["alarms"].as_array().is_some_and(|a| !a.is_empty()) {
                    c.add(
                        key,
                        "AIR_ALARM",
                        if d["fault"] == true {
                            "fault"
                        } else {
                            "warning"
                        },
                        "空调报告异常",
                        format!("fault={} alarms={}", d["fault"], d["alarms"]),
                        "按报警名核对相应传感器、风道或制冷系统",
                    )
                }
            }
            "indicator" => match d["applied"].as_bool() {
                Some(false) => c.add(
                    key,
                    "MISMATCH",
                    "warning",
                    "灯态未确认",
                    d["intent"].to_string(),
                    "核对目标灯态与设备反馈",
                ),
                None => c.missing(key, "缺少灯态核验结果"),
                _ => {}
            },
            _ => unreachable!(),
        }
    }
    let m = &s.measurement;
    if m["available"] != true
        || !m["faulted"].is_boolean()
        || !m["running"].is_boolean()
        || !s.stream["frame_index"].is_u64()
    {
        c.missing("measurement", "测量作业或帧队列状态不完整")
    }
    if m["faulted"] == true
        || m["stop_confirmation"] == "unconfirmed"
        || st["stop_confirmation"] == "unconfirmed"
    {
        c.add(
            "measurement",
            "JOB_FAULT",
            "fault",
            "测量故障或停机未确认",
            format!(
                "{} {} {}",
                m["last_error_code"], m["last_error_message"], m["stop_error"]
            ),
            "对照采集日志与停机回读",
        )
    }
    if !st["gate"]["allowed"].is_boolean()
        || !st["gate"]["state"].is_string()
        || !s.settings["readiness"]["ready"].is_boolean()
    {
        c.missing("gate", "缺少门禁或参数齐备状态")
    }
    if st["gate"]["allowed"] == false
        || st["gate"]["state"] == "fault"
        || s.settings["readiness"]["ready"] == false
    {
        c.add(
            "gate",
            "BLOCKED",
            "interlock",
            "测量条件未满足",
            format!("{} {}", st["gate"]["blocked_by"], st["gate"]["detail"]),
            "查看门禁原因和参数齐备状态",
        )
    }
    if let Some(prev) = prev {
        for (name, old, new, key, title) in [
            (
                "measurement",
                &prev.measurement,
                m,
                "shots_failed",
                "采集失败增加",
            ),
            (
                "measurement",
                &prev.measurement,
                m,
                "disk_writes_failed",
                "写盘失败增加",
            ),
            (
                "stream",
                &prev.stream,
                &s.stream,
                "dropped_frames",
                "显示队列丢帧增加",
            ),
            (
                "prediction",
                &prev.status["prediction"],
                &st["prediction"],
                "failed",
                "算法运行失败增加",
            ),
        ] {
            if let (Some(a), Some(b)) = (old[key].as_u64(), new[key].as_u64())
                && b > a
            {
                c.add(
                    name,
                    key,
                    "warning",
                    title,
                    format!("{key}: {a} → {b}"),
                    "核对本时段任务日志，区分采集与显示端",
                )
            }
        }
    }
    c
}

pub(super) fn analyze(cfg: &Config, f: &Frame, before: Option<&Report>) -> Report {
    analyze_window(cfg, f, before, false)
}

pub(super) fn current(cfg: &Config, f: &Frame) -> Report {
    analyze_window(cfg, f, None, true)
}

fn analyze_window(cfg: &Config, f: &Frame, before: Option<&Report>, live: bool) -> Report {
    let mut prev = before.map(|r| &r.latest);
    let mut issues = before.map(|r| r.issues.clone()).unwrap_or_default();
    issues.retain(|_, x| !x.recovered);
    for s in &f.samples {
        let contiguous = prev.is_some_and(|p| s.at / 60 == p.at / 60 + 1);
        let c = inspect(cfg, s, prev.filter(|_| contiguous));
        for (key, issue) in &mut issues {
            if c.hits.contains_key(key) || issue.recovered {
                continue;
            }
            issue.consecutive = 0;
            if !contiguous {
                issue.normal = 0
            }
            if c.unknown.contains(&issue.device)
                || c.unknown.contains("ipc")
                || (issue.device == "stream" && !s.stream.is_object())
                || (issue.device == "prediction" && !s.status["prediction"].is_object())
            {
                issue.normal = 0;
                continue;
            }
            if key == "intensity.WEAK" {
                issue.recovered = true;
                continue;
            }
            issue.normal += 1;
            issue.recovered = issue.normal >= cfg.resident.clear_after;
        }
        for (key, mut hit) in c.hits {
            if let Some(old) = issues.get(&key) {
                hit.first = old.first;
                hit.hits += old.hits;
                if contiguous {
                    hit.consecutive += old.consecutive;
                }
                hit.confirmed |= old.confirmed && !old.recovered;
            }
            hit.confirmed |= hit.consecutive >= cfg.resident.open_after;
            issues.insert(key, hit);
        }
        prev = Some(s);
    }
    let latest = f.samples.last().expect("validated nonempty frame").clone();
    let missing_minutes = if live { 0 } else { 30 - f.samples.len() };
    let mut state = "normal";
    let mut text = "已上报的监测项未见异常";
    let has = |kind: &str| {
        issues
            .values()
            .any(|i| i.kind == kind && !i.recovered && i.last == latest.at)
    };
    if has("fault") {
        state = "fault";
        text = "设备或测量任务报告故障"
    } else if has("communication") {
        state = "communication";
        text = "通讯异常，相关设备状态待核实"
    } else if has("interlock") {
        state = "blocked";
        text = "联锁或测量条件未满足"
    } else if has("warning") {
        state = "warning";
        text = "发现异常指标"
    } else if has("unknown") || missing_minutes != 0 {
        state = "incomplete";
        text = "监测数据不足，无法确认整机正常"
    } else if issues.values().any(|i| !i.recovered) {
        state = "pending";
        text = "既有异常尚未确认恢复"
    } else if !issues.is_empty() {
        state = "recovered";
        text = "本时段曾有异常，后续采样已恢复"
    }
    let summary = if live {
        format!("{text}。按最新分钟快照判定。")
    } else {
        format!(
            "{text}。本帧 {}/30 个快照，{} 项异常记录。",
            f.samples.len(),
            issues.len()
        )
    };
    Report {
        id: if live {
            format!("{}:live:{}", f.station, latest.at)
        } else {
            f.id()
        },
        start: f.start,
        state: state.into(),
        samples: f.samples.len(),
        missing_minutes,
        latest,
        issues,
        summary,
    }
}
