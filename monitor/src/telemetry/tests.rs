use super::*;
const START: i64 = 1_800_000_000;
fn cfg() -> Config {
    let mut c = Config::load(Path::new("config/libs-dx.toml")).unwrap();
    c.devices.spectrometers.expected.clear();
    c
}
pub(super) fn clean() -> Frame {
    let mut health = json!({});
    for name in [
        "laser",
        "indicator",
        "motor",
        "rangefinder",
        "spectrometer",
        "air_conditioner",
    ] {
        health[name] = json!({"configured":true,"opened":true});
    }
    health["motor"]["endpoint"] = json!("COM18");
    let sample = Sample {
        at: START,
        ports: vec!["COM18".to_owned()],
        status: json!({"running":true,"health":health,"indicator":{"intent":"ready_green","applied":true},"gate":{"state":"ready","allowed":true,"blocked_by":[]}}),
        diagnostics: json!({"laser":{"interlock_1":true,"interlock_2":true,"emergency_stop":false,"overtemperature":false,"fault_bits":0,"q_gate_open":false,"work_state":0,"discharge_counter":10},
        "motor":{"opened":true,"stopped":true,"frequency_hz":0,"fault_code":0},"rangefinder":{"distance_mm":200,"sample_counter":2},"spectrometer_channels":[{"serial":"TEST","pixels":100,"wavelength_min_nm":200,"wavelength_max_nm":900}],
        "air_conditioner":{"mode_code":0,"temperature_c":24.0,"humidity_percent":50,"alarms":[],"fault":false}}),
        measurement: json!({"available":true,"running":false,"faulted":false,"shots_failed":0}),
        stream: json!({"frame_index":1,"dropped_frames":0}),
        settings: json!({"readiness":{"ready":true}}),
        errors: vec![],
    };
    Frame {
        schema: SCHEMA.into(),
        station: "demo".into(),
        start: START,
        samples: (0..30)
            .map(|i| Sample {
                at: START + i * 60,
                ..sample.clone()
            })
            .collect(),
    }
}
#[test]
fn late_partial_and_ambiguous_samples() {
    let mut f = clean();
    let c = cfg();
    f.validate().unwrap();
    assert_eq!(agent::analyze(&c, &f, None).state, "normal");
    f.samples[29].diagnostics["laser"]["discharge_counter"] = json!(50);
    assert_eq!(agent::analyze(&c, &f, None).state, "normal");
    f.samples.remove(0);
    assert_eq!(agent::analyze(&c, &f, None).state, "incomplete");
    f.samples[2].at = f.samples[1].at + 1;
    assert!(f.validate().is_err());
    f.samples[2].at = START + PERIOD;
    assert!(f.validate().is_err());
}
#[test]
fn whole_window_captures_transient_and_never_clears_on_missing_data() {
    let mut f = clean();
    let c = cfg();
    f.samples[5].diagnostics["laser"]["overtemperature"] = json!(true);
    let r = agent::analyze(&c, &f, None);
    assert_eq!(r.state, "recovered");
    assert!(r.issues.contains_key("laser.LASER_OVERTEMP"));
    for s in &mut f.samples[6..] {
        s.status = Value::Null;
        s.errors.push("status: timeout".into());
    }
    let r = agent::analyze(&c, &f, None);
    assert_eq!(r.state, "communication");
    assert_eq!(json!(r.issues["laser.LASER_OVERTEMP"])["recovered"], false);
}
#[test]
fn absent_port_not_drive_fault_and_interlocks_use_business_polarity() {
    let mut f = clean();
    let c = cfg();
    f.samples[29].ports = vec!["COM11".into()];
    let r = agent::analyze(&c, &f, None);
    assert_eq!(r.state, "communication");
    assert_eq!(r.issues.len(), 1);
    assert!(r.issues.contains_key("vfd.PORT_ABSENT"));
    f.samples[29].ports = vec!["COM18".into()];
    f.samples[29].diagnostics["laser"]["interlock_1"] = json!(false);
    let r = agent::analyze(&c, &f, None);
    assert_eq!(r.state, "blocked");
    assert!(r.issues.contains_key("laser.LASER_INTERLOCK"));
    f.samples[29].diagnostics["laser"]["fault_bits"] = json!(1);
    f.samples[29].diagnostics["motor"]["fault_code"] = json!(2);
    let r = agent::analyze(&c, &f, None);
    assert_eq!(r.state, "fault");
    assert!(r.issues.contains_key("laser.LASER_FAULT"));
    assert!(r.issues.contains_key("vfd.VFD_FAULT"));
}
#[test]
fn triggers_follow_minutes_not_delivery_time() {
    let mut f = clean();
    let c = cfg();
    f.samples[29].diagnostics["air_conditioner"]["alarms"] = json!(["high_temp_alarm"]);
    let prev = agent::analyze(&c, &f, None);
    let mut next = clean();
    next.start += PERIOD;
    next.samples.truncate(1);
    next.samples[0].at += PERIOD;
    next.samples[0].diagnostics["air_conditioner"]["alarms"] = json!(["high_temp_alarm"]);
    let r = agent::analyze(&c, &next, Some(&prev));
    let i = json!(r.issues["air_conditioner.AIR_ALARM"]);
    assert_eq!(i["consecutive"], 2);
    assert_eq!(i["confirmed"], true);
}

#[test]
fn intensity_warning_requires_real_recovery_and_survives_binary_transport() {
    let mut f = clean();
    let i = json!({"state":"weak","frames":3,"alarm":true,"opened":true,"min_ratio_pct":12.0,"channels":{"TEST":{"net":12.0,"baseline":100.0,"weak_streak":3,"ratio_pct":12.0,"alarm":true,"at_ms":f.start*1000}}});
    f.samples[3].diagnostics["intensity"] = i;
    for s in &mut f.samples[4..] {
        s.diagnostics["intensity"] = json!({"state":"idle","frames":0});
    }
    let decoded = wire::decode(&wire::encode(&f).unwrap()).unwrap();
    let report = agent::analyze(&cfg(), &decoded, None);
    let issue = json!(&report.issues["intensity.WEAK"]);
    assert_eq!(issue["confirmed"], true);
    assert_eq!(issue["recovered"], false);
    f.samples[29].diagnostics["intensity"] = json!({"state":"measured","alarm":false,"frames":3});
    assert_eq!(agent::analyze(&cfg(), &f, None).state, "recovered");
}
