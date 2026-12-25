//! Same evidence for resident review, operator questions, and the native inspector.
use super::*;
use std::sync::LazyLock;

static KB: LazyLock<Value> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../../config/instrument.json"))
        .expect("instrument knowledge")
});
static FAULTS: LazyLock<Vec<Value>> = LazyLock::new(|| {
    include_str!("../../config/faults.psv").lines().filter(|s|!s.starts_with('#')&&!s.is_empty()).map(|s|{
    let f:Vec<_>=s.split('|').collect();
    assert_eq!(f.len(),6);
    json!({"id":f[0],"group":f[1],"keywords":f[2],"location":f[3],"cause":f[4],"check":f[5]})
}).collect()
});

pub(super) async fn library() -> Json<Value> {
    Json(json!({"version":KB["version"],"knowledge":KB["knowledge"],"faults":*FAULTS}))
}

pub(super) fn lookup_fault(id: &str) -> Option<String> {
    let code = id.strip_prefix("fault:")?;
    FAULTS
        .iter()
        .find(|f| f["id"] == code)
        .map(|f| format!("{}：{}。核对：{}", f["location"], f["cause"], f["check"]))
}

fn clean(v: &Value) -> Value {
    match v {
        Value::Object(o) => Value::Object(
            o.iter()
                .filter(|(k, _)| {
                    !matches!(
                        k.as_str(),
                        "counts"
                            | "wavelength_nm"
                            | "scan_groups"
                            | "hostname"
                            | "summary"
                            | "api_key"
                            | "token"
                            | "password"
                            | "raw"
                            | "secret"
                            | "spectrum"
                            | "latest"
                    )
                })
                .map(|(k, x)| {
                    (
                        k.clone(),
                        if k == "endpoint" && x.as_str().is_some_and(|s| s.contains(['\\', '/'])) {
                            json!("USB / SDK")
                        } else {
                            clean(x)
                        },
                    )
                })
                .collect(),
        ),
        Value::Array(a) => Value::Array(a.iter().take(32).map(clean).collect()),
        Value::String(s) => json!(s.chars().take(600).collect::<String>()),
        _ => v.clone(),
    }
}
fn history(w: &Watch, e: &Entry, rows: &mut Vec<(String, String)>) {
    let t = e.frame.start;
    let mut prev = Vec::new();
    for i in 1..=6 {
        let start = t - i * PERIOD;
        if let Ok(old) = w.load(start) {
            let s = &old.report.latest;
            prev.push(json!({"start":start,"last":s.at,"state":old.report.state,"samples":old.report.samples,"issues":old.report.issues.keys().collect::<Vec<_>>(),"distance_mm":s.diagnostics["rangefinder"]["distance_mm"],"temperature_c":s.diagnostics["air_conditioner"]["temperature_c"],"discharges":s.diagnostics["laser"]["discharge_counter"],"intensity_min_pct":old.frame.samples.iter().filter_map(|s|s.diagnostics["intensity"]["min_ratio_pct"].as_f64()).min_by(f64::total_cmp)}));
            if i == 1 {
                rows.push((
                    "previous".into(),
                    format!("上一帧末次 {} {}", s.at, clean(&s.diagnostics)),
                ))
            }
        } else {
            prev.push(json!({"start":start,"missing":true}));
        }
    }
    rows.push(("history".into(), json!(prev).to_string()));
    if let Ok(tickets) = cases::read_all(w) {
        for v in tickets
            .iter()
            .rev()
            .filter(|v| v["start"].as_i64().is_some_and(|x| x <= t))
            .take(6)
        {
            let notes: Vec<_> = v["updates"]
                .as_array()
                .into_iter()
                .flatten()
                .rev()
                .filter(|u| {
                    u["at"]
                        .as_i64()
                        .is_some_and(|at| at <= e.received || v["start"] == t)
                })
                .take(3)
                .map(clean)
                .collect();
            rows.push((
                format!("case:{}", v["id"].as_str().unwrap_or("")),
                format!(
                    "工单开单帧 {}，{}，人工记录（可能事后补充，不是采样值）{}",
                    v["start"],
                    clean(&v["title"]),
                    json!(notes)
                ),
            ));
        }
    }
}

fn candidates(e: &Entry, key: &str, q: &str) -> Vec<Value> {
    let (dev, rule) = key.split_once('.').unwrap_or(("", ""));
    let issue = json!(e.report.issues.get(key));
    let detail = issue["detail"].as_str().unwrap_or("");
    let at = issue["last"].as_i64();
    let s = e
        .frame
        .samples
        .iter()
        .find(|s| Some(s.at) == at)
        .unwrap_or(&e.report.latest);
    let d = &s.diagnostics;
    let expected = match dev {
        "intensity" => "O",
        "vfd" => "M",
        "laser" => "L",
        "air_conditioner" => "A",
        "rangefinder" => "R",
        "lamp" => "I",
        "spectrometers" | "gate" | "measurement" => "S",
        "ipc" | "prediction" | "stream" => "P",
        _ => "",
    };
    let code = d["motor"]["fault_code"].as_u64();
    let bits = d["laser"]["fault_bits"].as_u64().unwrap_or(0);
    let selected = match code {
        Some(2 | 14) => "M01",
        Some(4 | 5 | 10..=12) => "M02",
        Some(1 | 22 | 25) => "M03",
        Some(16) => "M04",
        Some(3) => "M05",
        Some(6) => "M10",
        Some(17) => "M11",
        Some(19) => "M12",
        _ => "",
    };
    let mut list = Vec::new();
    for entry in FAULTS.iter() {
        let id = entry["id"].as_str().unwrap();
        let mut score = 0;
        if rule == "LASER_INTERLOCK"
            && ((id == "L01" && d["laser"]["interlock_1"] == true)
                || (id == "L02" && d["laser"]["interlock_2"] == true))
        {
            continue;
        }
        if rule == "VFD_FAULT"
            && !selected.is_empty()
            && id != selected
            && matches!(
                id,
                "M01" | "M02" | "M03" | "M04" | "M05" | "M10" | "M11" | "M12"
            )
        {
            continue;
        }
        if rule == "VFD_FAULT" && matches!(id, "M07" | "M08" | "C04" | "C05") {
            score += 5;
        }
        if dev == "gate" && matches!(id, "S09" | "L11" | "L12") {
            score += 5;
        }
        if dev == "measurement" && rule == "JOB_FAULT" && matches!(id, "S04" | "S05" | "S06") {
            score += 5;
        }
        if rule == "MISMATCH" && id == "I02" {
            score += 5;
        }
        if rule == "PORT_ABSENT" && id == "C03" {
            score += 10;
        }
        if !expected.is_empty() && id.starts_with(expected) {
            score += 1;
        }
        for tag in entry["keywords"].as_str().unwrap().split_whitespace() {
            if tag == rule {
                score += 20;
            }
            if tag.len() > 4 && detail.contains(tag) {
                score += 35;
            }
            if q.to_lowercase().contains(&tag.to_lowercase()) {
                score += 10;
            }
        }
        if rule == "VFD_FAULT" && id == selected {
            score += 70;
        }
        if rule == "LASER_FAULT"
            && match id {
                "L06" => bits & 18 != 0,
                "L07" => bits & 97 != 0,
                "L08" => bits & 140 != 0,
                _ => false,
            }
        {
            score += 70;
        }
        if rule == "LASER_INTERLOCK"
            && ((id == "L01" && d["laser"]["interlock_1"] == false)
                || (id == "L02" && d["laser"]["interlock_2"] == false))
        {
            score += 70;
        }
        if rule == "WEAK"
            && id == "O02"
            && e.report
                .issues
                .keys()
                .any(|k| k.starts_with("rangefinder."))
        {
            score += 30;
        }
        if rule == "WEAK" && id == "O07" && e.report.issues.contains_key("measurement.shots_failed")
        {
            score += 30;
        }
        if score > 0 {
            list.push((score, entry.clone()));
        }
    }
    list.sort_by_key(|(score, _)| std::cmp::Reverse(*score));
    list.into_iter().take(10).map(|(_, v)| v).collect()
}

pub(super) struct Context {
    pub rows: Vec<(String, String)>,
    pub groups: Vec<Value>,
    pub related: Vec<Value>,
}
impl Context {
    pub fn view(&self, e: &Entry) -> Value {
        json!({"frame_id":e.report.id,"version":KB["version"],"fault_count":FAULTS.len(),"investigations":self.groups,"related":self.related,"records":self.rows.iter().map(|(id,text)|json!({"id":id,"text":text})).collect::<Vec<_>>()})
    }
}

pub(super) fn build(w: &Watch, e: &Entry, q: &str) -> Context {
    let r = &e.report;
    let s = &r.latest;
    let mut rows = vec![
        (
            "window".into(),
            format!(
                "{} UTC起点={} 结束={} 末次={} 接收={}。{}",
                r.id,
                r.start,
                r.start + PERIOD,
                s.at,
                e.received,
                r.summary
            ),
        ),
        ("version".into(), KB["version"].to_string()),
    ];
    for (k, v) in KB["knowledge"].as_object().unwrap() {
        rows.push((format!("kb:{k}"), v.as_str().unwrap().into()));
    }
    let design = w.dir.join("design.json");
    if let Ok(v) = read::<Value>(&design)
        && let (Some(rev), Some(parts)) = (v["revision"].as_str(), v["parts"].as_array())
    {
        for (n, p) in parts.iter().take(40).enumerate() {
            rows.push((format!("design:{n}"),clean(&json!({"revision":rev,"unit":p["unit"],"location":p["location"],"links":p["links"],"normal":p["normal"],"source":p["source"]})).to_string()));
        }
    } else {
        rows.push((
            "design:status".into(),
            "尚无现场设计图，位置只定位到功能部位，未核实器件、线号不得补猜。".into(),
        ));
    }
    let mut groups = Vec::new();
    let mut add = |list: &[Value]| {
        for v in list {
            let id = format!("fault:{}", v["id"].as_str().unwrap());
            if !rows.iter().any(|(k, _)| k == &id) {
                rows.push((
                    id,
                    format!("{}：{}。核对：{}", v["location"], v["cause"], v["check"]),
                ));
            }
        }
    };
    let related = candidates(e, "", q);
    add(&related);
    for (k, i) in &r.issues {
        let issue = json!(i);
        if issue["kind"] == "unknown" {
            continue;
        }
        let options = candidates(e, k, "");
        add(&options);
        groups.push(json!({"issue":k,"title":issue["title"],"confirmed":issue["confirmed"],"recovered":issue["recovered"],"at":issue["last"],"basis":issue["detail"],"source":"rules","top3":options.iter().take(3).collect::<Vec<_>>(),"options":options.iter().map(|o|&o["id"]).collect::<Vec<_>>()}));
    }
    groups.sort_by_key(|v| (v["recovered"] == true, v["confirmed"] != true));
    for (key, i) in &r.issues {
        let mut issue = clean(&json!(i));
        if let Some(g) = groups.iter().find(|g| g["issue"] == *key) {
            issue["candidates"] = g["options"].clone();
        }
        rows.push((format!("issue:{key}"), issue.to_string()));
    }
    rows.push(("ports".into(), json!(s.ports).to_string()));
    rows.push(("cache".into(),json!({"businessd":s.status["running"],"wall_clock_ms":s.status["wall_clock_ms"],"laser_running":s.status["laser_running"],"errors":s.errors,"stop_confirmation":s.status["stop_confirmation"]}).to_string()));
    for (k, v) in [
        ("gate", &s.status["gate"]),
        ("indicator", &s.status["indicator"]),
        ("health", &s.status["health"]),
        ("measurement", &s.measurement),
        ("prediction", &s.status["prediction"]),
        ("stream", &s.stream),
        ("settings", &s.settings),
    ] {
        rows.push((k.into(), clean(v).to_string()));
    }
    for key in [
        "laser",
        "motor",
        "rangefinder",
        "spectrometer_channels",
        "air_conditioner",
        "ipc",
        "intensity",
    ] {
        rows.push((key.into(), clean(&s.diagnostics[key]).to_string()));
    }
    for (dev, field) in [
        ("laser", "discharge_counter"),
        ("laser", "work_state"),
        ("air_conditioner", "temperature_c"),
        ("air_conditioner", "humidity_percent"),
        ("motor", "frequency_hz"),
        ("rangefinder", "distance_mm"),
        ("rangefinder", "sample_counter"),
        ("rangefinder", "confidence_percent"),
        ("ipc", "cpu_pct"),
        ("ipc", "memory_pct"),
        ("ipc", "disk_free_bytes"),
        ("intensity", "min_ratio_pct"),
        ("measurement", "shots_captured"),
        ("measurement", "shots_failed"),
        ("measurement", "disk_writes_failed"),
        ("stream", "dropped_frames"),
        ("prediction", "completed"),
    ] {
        let series: Vec<_> = e
            .frame
            .samples
            .iter()
            .filter_map(|s| {
                let src = match dev {
                    "measurement" => &s.measurement,
                    "stream" => &s.stream,
                    "prediction" => &s.status["prediction"],
                    _ => &s.diagnostics[dev],
                };
                src[field].as_f64().map(|v| (s.at, v))
            })
            .collect();
        if !series.is_empty() {
            rows.push((
                format!("trend:{dev}.{field}"),
                format!(
                    "有效 {}/{} [UTC秒,值] {}",
                    series.len(),
                    r.samples,
                    json!(series)
                ),
            ));
        }
    }
    history(w, e, &mut rows);
    Context {
        rows,
        groups,
        related,
    }
}

// A model may reorder known candidates, never create a location or rank a non-existent issue.
pub(super) fn live_weak(i: &Value) -> Value {
    if i["alarm"] != true && i["opened"] != true {
        return Value::Null;
    }
    json!({"title":"光谱相对强度偏弱","issue":"intensity.WEAK","source":"rules","basis":i.to_string(),"confirmed":true,"recovered":i["alarm"]==false,"top3":FAULTS.iter().filter(|v|matches!(v["id"].as_str(),Some("O01"|"O02"|"O03"))).collect::<Vec<_>>()})
}
pub(super) fn rerank(groups: &mut [Value], rankings: &Value) {
    for g in groups {
        let Some(ids) = rankings[g["issue"].as_str().unwrap()].as_array() else {
            continue;
        };
        let opts = g["options"].as_array().unwrap();
        if ids.len() != 3
            || ids
                .iter()
                .enumerate()
                .any(|(n, id)| !opts.contains(id) || ids[..n].contains(id))
        {
            continue;
        }
        g["top3"] = json!(
            ids.iter()
                .filter_map(|id| FAULTS.iter().find(|f| f["id"] == *id))
                .collect::<Vec<_>>()
        );
        g["source"] = json!("model");
    }
}
