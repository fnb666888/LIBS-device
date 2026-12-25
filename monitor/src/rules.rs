//! S0: deterministic rules over normalized observations. A finding names its cause
//! direction and the registered field checks that can confirm or weaken it; it never
//! claims a confirmed root cause and never leads to a device command.
use crate::config::Config;
use crate::device::Outcome;
use crate::observe::Observation;
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    Info,
    Warning,
    Critical,
}

#[derive(Debug, Clone, Serialize)]
pub struct Finding {
    pub rule: &'static str,
    pub device: String,
    pub severity: Severity,
    pub title: String,
    pub detail: String,
    /// Cause direction to check, never a confirmed root cause.
    pub cause: String,
    pub checks: Vec<&'static str>,
    pub cites: Vec<String>,
}

pub struct RuleInfo {
    pub id: &'static str,
    pub title: &'static str,
    pub cause: &'static str,
    pub checks: &'static [&'static str],
}

/// Registered rules. The UI and the self-check list these with their meaning.
pub const RULES: &[RuleInfo] = &[
    RuleInfo {
        id: "AGENT_MISSING",
        title: "设备访问不可用",
        cause: "本机无法访问设备（不在 Windows 工控机上运行，或设备访问线程异常）",
        checks: &["CHK-ACCESS"],
    },
    RuleInfo {
        id: "COMM_FAIL",
        title: "设备通信失败",
        cause: "通信链路（端口号变化、通信线/转换器、设备供电）",
        checks: &["CHK-COM-MAP", "CHK-CABLE"],
    },
    RuleInfo {
        id: "LASER_FAULT",
        title: "激光器报告故障",
        cause: "激光器自检故障",
        checks: &["CHK-LASER-PANEL", "CHK-COOLING"],
    },
    RuleInfo {
        id: "LASER_ESTOP",
        title: "激光器急停有效",
        cause: "急停按钮或急停回路",
        checks: &["CHK-ESTOP"],
    },
    RuleInfo {
        id: "LASER_INTERLOCK",
        title: "激光器联锁断开",
        cause: "安全联锁回路（门、盖板或外部联锁）",
        checks: &["CHK-INTERLOCK"],
    },
    RuleInfo {
        id: "LASER_OVERTEMP",
        title: "激光器过温",
        cause: "激光器散热（风道、风扇或环境温度）",
        checks: &["CHK-COOLING", "CHK-LASER-PANEL"],
    },
    RuleInfo {
        id: "LASER_UNEXPECTED_DISCHARGE",
        title: "非工作状态下放电计数增加",
        cause: "非预期放电（外部触发、其他程序或现场操作）",
        checks: &["CHK-WHO-OPERATED", "CHK-TRIGGER-WIRING"],
    },
    RuleInfo {
        id: "LASER_COUNTER_RESET",
        title: "放电计数回退",
        cause: "计数被清零、控制板更换或读数异常",
        checks: &["CHK-LASER-PANEL"],
    },
    RuleInfo {
        id: "LASER_SETTINGS_CHANGED",
        title: "激光参数变化",
        cause: "参数被修改",
        checks: &[],
    },
    RuleInfo {
        id: "RANGE_INVALID",
        title: "测距无效",
        cause: "样品不在测量位置、超出量程或光路遮挡",
        checks: &["CHK-SAMPLE-POSITION", "CHK-RANGE-WINDOW-CLEAN"],
    },
    RuleInfo {
        id: "RANGE_WINDOW",
        title: "样品距离偏离工作窗口",
        cause: "样品位置偏离聚焦距离",
        checks: &["CHK-SAMPLE-POSITION"],
    },
    RuleInfo {
        id: "SPEC_MISSING",
        title: "光谱仪缺失或不可用",
        cause: "光谱仪 USB 连接、供电或驱动",
        checks: &["CHK-SPEC-USB"],
    },
    RuleInfo {
        id: "SPEC_RANGE_CHANGED",
        title: "光谱仪波长范围变化",
        cause: "更换光谱仪或标定信息被改写",
        checks: &["CHK-SPEC-SWAP"],
    },
    RuleInfo {
        id: "VFD_FAULT",
        title: "变频器故障",
        cause: "变频器报告的故障",
        checks: &["CHK-VFD-PANEL", "CHK-VFD-LOAD", "CHK-POWER"],
    },
    RuleInfo {
        id: "VFD_BUS_VOLTAGE",
        title: "变频器母线电压保护",
        cause: "进线电源电压异常",
        checks: &["CHK-POWER"],
    },
    RuleInfo {
        id: "VFD_OVERLOAD",
        title: "变频器过载预警",
        cause: "负载过重或机械卡滞",
        checks: &["CHK-VFD-LOAD"],
    },
    RuleInfo {
        id: "VFD_TEMPERATURE",
        title: "变频器温度高",
        cause: "变频器散热",
        checks: &["CHK-VFD-COOLING"],
    },
    RuleInfo {
        id: "VFD_CURRENT",
        title: "电机电流超限",
        cause: "负载过重或机械卡滞",
        checks: &["CHK-VFD-LOAD"],
    },
];

pub fn info(id: &str) -> &'static RuleInfo {
    RULES.iter().find(|r| r.id == id).unwrap_or(&RULES[1])
}

fn finding(
    id: &'static str,
    device: &str,
    severity: Severity,
    detail: String,
    cites: Vec<String>,
) -> Finding {
    let r = info(id);
    Finding {
        rule: r.id,
        device: device.into(),
        severity,
        title: r.title.into(),
        detail,
        cause: r.cause.into(),
        checks: r.checks.to_vec(),
        cites,
    }
}

/// Laser B1 setting in plain words, with its unit.
fn setting_name(key: &str) -> (&str, &'static str) {
    match key {
        "set_discharge_current_a" => ("放电电流", " A"),
        "set_discharge_frequency_hz" => ("放电频率", " Hz"),
        "set_pulse_width_us" => ("放电脉宽", " µs"),
        "set_q_delay_us" => ("Q 延时", " µs"),
        "set_voltage_limit_v" => ("电压上限", " V"),
        "set_q_divider" => ("Q 分频", ""),
        other => (other, ""),
    }
}

/// Laser status fault bits (protocol B2 data[2]) in plain words.
pub fn laser_faults_cn(active: Option<&Value>) -> String {
    let names: Vec<&str> = active
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(|f| match f {
            "output_overcurrent" => "输出过流",
            "input_undervoltage" => "输入欠压",
            "adaptation_fault" => "自适应故障",
            "ground_fault" => "接地故障",
            "dc_source_fault" => "直流电源故障",
            "output_overvoltage" => "输出过压",
            "mosfet_fault" => "MOSFET 故障",
            "chip_fault" => "芯片故障",
            other => other,
        })
        .collect();
    if names.is_empty() {
        "故障位已置位".into()
    } else {
        names.join("、")
    }
}

pub fn vfd_fault_cn(label: &str) -> &'static str {
    match label {
        "module_fault" => "模块故障",
        "overvoltage" => "过电压",
        "temperature_fault" => "温度故障",
        "inverter_overload" => "变频器过载",
        "motor_overload" => "电机过载",
        "external_fault" => "外部故障",
        "overcurrent_accelerating" => "加速中过流",
        "overcurrent_decelerating" => "减速中过流",
        "overcurrent_constant_speed" => "恒速中过流",
        "undervoltage" => "欠压",
        "rs485_communication_fault" => "RS485 通讯故障",
        "brake_tube_fault" => "爆管故障",
        "dual_cpu_communication_fault" => "双 CPU 通讯故障",
        "current_detection_fault" => "电流检测故障",
        "output_phase_loss" => "输出缺相",
        _ => "保留或未知故障码",
    }
}

/// Evaluate one fresh observation. `previous` is the device's last successful
/// observation before this one (for counters and changes).
pub fn evaluate(cfg: &Config, obs: &Observation, previous: Option<&Observation>) -> Vec<Finding> {
    let d = obs.device.as_str();
    let mut out = Vec::new();
    match obs.outcome {
        Outcome::Ok => {}
        Outcome::PortBusy => return out, // another program holds the port: not a device fault
        Outcome::AgentMissing => {
            out.push(finding(
                "AGENT_MISSING",
                "system",
                Severity::Critical,
                obs.error.clone().unwrap_or_else(|| "设备访问不可用".into()),
                vec![],
            ));
            return out;
        }
        _ => {
            out.push(finding(
                "COMM_FAIL",
                d,
                Severity::Warning,
                format!(
                    "{}本次查询失败：{}",
                    crate::observe::device_label(d),
                    obs.error.clone().unwrap_or_default()
                ),
                vec![format!("obs:{d}.error@{}", obs.at)],
            ));
            return out;
        }
    }
    match d {
        "laser" => laser(obs, previous, &mut out),
        "rangefinder" => rangefinder(cfg, obs, &mut out),
        "spectrometers" => spectrometers(cfg, obs, &mut out),
        "vfd" => vfd(cfg, obs, &mut out),
        _ => {}
    }
    out
}

fn laser(o: &Observation, prev: Option<&Observation>, out: &mut Vec<Finding>) {
    if o.bool("frames_valid") == Some(false) {
        out.push(finding(
            "COMM_FAIL",
            "laser",
            Severity::Warning,
            "激光器回读帧不完整（设置/TEC/状态帧有无效帧）".into(),
            vec![o.cite("frames_valid")],
        ));
    }
    if o.bool("faults_any") == Some(true) {
        let list = laser_faults_cn(o.get("faults_active"));
        out.push(finding(
            "LASER_FAULT",
            "laser",
            Severity::Critical,
            format!("激光器状态帧报告故障：{list}"),
            vec![o.cite("faults_active")],
        ));
    }
    if o.bool("emergency_stop") == Some(true) {
        out.push(finding(
            "LASER_ESTOP",
            "laser",
            Severity::Critical,
            "激光器报告急停有效".into(),
            vec![o.cite("emergency_stop")],
        ));
    }
    let open: Vec<&str> = [
        ("interlock_1_closed", "联锁 1"),
        ("interlock_2_closed", "联锁 2"),
    ]
    .iter()
    .filter(|(k, _)| o.bool(k) == Some(false))
    .map(|(_, n)| *n)
    .collect();
    if !open.is_empty() {
        out.push(finding(
            "LASER_INTERLOCK",
            "laser",
            Severity::Warning,
            format!("{}断开", open.join("、")),
            vec![o.cite("interlock_1_closed"), o.cite("interlock_2_closed")],
        ));
    }
    if o.bool("overtemperature") == Some(true) {
        out.push(finding(
            "LASER_OVERTEMP",
            "laser",
            Severity::Critical,
            "激光器报告过温".into(),
            vec![o.cite("overtemperature")],
        ));
    }
    let Some(prev) = prev.filter(|p| p.ok()) else {
        return;
    };
    if let (Some(now), Some(before)) = (o.f64("discharge_counter"), prev.f64("discharge_counter")) {
        let discharging = |x: &Observation| x.str("work_state") == Some("working_discharging");
        if now > before && !discharging(o) && !discharging(prev) {
            out.push(finding("LASER_UNEXPECTED_DISCHARGE", "laser", Severity::Critical,
                format!("两次查询间放电计数从 {before:.0} 增加到 {now:.0}（+{:.0}），但两次都不在放电工作状态", now - before),
                vec![prev.cite("discharge_counter"), o.cite("discharge_counter"), o.cite("work_state")]));
        } else if now < before {
            out.push(finding(
                "LASER_COUNTER_RESET",
                "laser",
                Severity::Warning,
                format!("放电计数从 {before:.0} 回退到 {now:.0}"),
                vec![prev.cite("discharge_counter"), o.cite("discharge_counter")],
            ));
        }
    }
    let changed: Vec<String> = o
        .fields
        .iter()
        .filter(|(k, _)| k.starts_with("set_"))
        .filter(|(k, v)| prev.get(k).is_some_and(|p| p != *v))
        .map(|(k, v)| {
            let (name, unit) = setting_name(k);
            let show = |x: &Value| x.as_f64().map_or_else(|| x.to_string(), |n| format!("{n}"));
            format!(
                "{name} {} → {}{unit}",
                prev.get(k).map(show).unwrap_or_default(),
                show(v)
            )
        })
        .collect();
    if !changed.is_empty() {
        out.push(finding(
            "LASER_SETTINGS_CHANGED",
            "laser",
            Severity::Info,
            format!("激光设置变化：{}", changed.join("；")),
            vec![o.cite("settings")],
        ));
    }
}

fn rangefinder(cfg: &Config, o: &Observation, out: &mut Vec<Finding>) {
    if o.bool("distance_valid") == Some(false) {
        out.push(finding(
            "RANGE_INVALID",
            "rangefinder",
            Severity::Warning,
            format!(
                "测距无效（{}）",
                o.str("distance_invalid_reason").unwrap_or("未知原因")
            ),
            vec![o.cite("distance_valid")],
        ));
        return;
    }
    let window = &cfg.devices.rangefinder.window_mm;
    if let (Some(mm), [min, max]) = (o.f64("distance_mm"), window.as_slice())
        && (mm < f64::from(*min) || mm > f64::from(*max))
    {
        out.push(finding(
            "RANGE_WINDOW",
            "rangefinder",
            Severity::Warning,
            format!("距离 {mm:.0} mm，不在工作窗口 {min}–{max} mm 内"),
            vec![o.cite("distance_mm")],
        ));
    }
}

fn spectrometers(cfg: &Config, o: &Observation, out: &mut Vec<Finding>) {
    let devices = o
        .get("devices")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let spec = &cfg.devices.spectrometers;
    for expected in &spec.expected {
        let found = devices
            .iter()
            .find(|d| d["serial"] == expected.serial.as_str());
        match found {
            None => out.push(finding(
                "SPEC_MISSING",
                "spectrometers",
                Severity::Critical,
                format!("光谱仪 {} 未枚举到", expected.serial),
                vec![o.cite("devices")],
            )),
            Some(d) if d["status"] != "usb_available" => out.push(finding(
                "SPEC_MISSING",
                "spectrometers",
                Severity::Critical,
                format!(
                    "光谱仪 {} 状态为 {}",
                    expected.serial,
                    d["status"].as_str().unwrap_or("未知")
                ),
                vec![o.cite("devices")],
            )),
            Some(d) => {
                let (min, max) = (d["min_nm"].as_f64(), d["max_nm"].as_f64());
                if let (Some(min), Some(max)) = (min, max)
                    && ((min - expected.min_nm).abs() > spec.range_tolerance_nm
                        || (max - expected.max_nm).abs() > spec.range_tolerance_nm)
                {
                    out.push(finding(
                        "SPEC_RANGE_CHANGED",
                        "spectrometers",
                        Severity::Warning,
                        format!(
                            "光谱仪 {} 波长范围 {min:.3}–{max:.3} nm，登记为 {:.3}–{:.3} nm",
                            expected.serial, expected.min_nm, expected.max_nm
                        ),
                        vec![o.cite("devices")],
                    ));
                }
            }
        }
    }
}

fn vfd(cfg: &Config, o: &Observation, out: &mut Vec<Finding>) {
    if let Some(code) = o.f64("fault_code").filter(|c| *c > 0.0) {
        let label = vfd_fault_cn(o.str("fault_label").unwrap_or(""));
        let mut f = finding(
            "VFD_FAULT",
            "vfd",
            Severity::Critical,
            format!("变频器故障码 {code:.0}：{label}"),
            vec![o.cite("fault_code")],
        );
        f.cause = format!("变频器报告：{label}");
        out.push(f);
    }
    match o.str("bus_voltage_state") {
        Some("undervoltage_protection") | Some("overvoltage_protection") => out.push(finding(
            "VFD_BUS_VOLTAGE",
            "vfd",
            Severity::Warning,
            format!(
                "母线电压状态：{}{}",
                if o.str("bus_voltage_state") == Some("undervoltage_protection") {
                    "低压保护"
                } else {
                    "超压保护"
                },
                o.f64("bus_voltage_v")
                    .map(|v| format!("，母线电压 {v:.1} V"))
                    .unwrap_or_default()
            ),
            vec![o.cite("bus_voltage_state")],
        )),
        _ => {}
    }
    if o.bool("overload_warning") == Some(true) {
        out.push(finding(
            "VFD_OVERLOAD",
            "vfd",
            Severity::Warning,
            "变频器过载预警位有效".into(),
            vec![o.cite("overload_warning")],
        ));
    }
    let v = &cfg.devices.vfd;
    if let Some(t) = o
        .f64("inverter_temperature_c")
        .filter(|t| *t > v.temperature_limit_c)
    {
        out.push(finding(
            "VFD_TEMPERATURE",
            "vfd",
            Severity::Warning,
            format!("变频器温度 {t:.1} °C，超过 {:.0} °C", v.temperature_limit_c),
            vec![o.cite("inverter_temperature_c")],
        ));
    }
    if v.current_limit_a > 0.0
        && let Some(a) = o.f64("output_current_a").filter(|a| *a > v.current_limit_a)
    {
        out.push(finding(
            "VFD_CURRENT",
            "vfd",
            Severity::Warning,
            format!("输出电流 {a:.1} A，超过设定 {:.1} A", v.current_limit_a),
            vec![o.cite("output_current_a")],
        ));
    }
}
