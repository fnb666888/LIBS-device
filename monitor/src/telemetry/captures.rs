//! Local intensity only. This module has no network client.
use super::*;
use std::{collections::BTreeMap, path::PathBuf};
pub(super) fn parse_id(id: &str) -> Option<(i64, u32)> {
    let (t, n) = id.split_once('_')?;
    let ms = t.parse::<i64>().ok()?;
    let shot = n.parse::<u32>().ok()?;
    (t.len() == 13 && ms > 0 && format!("{ms}_{shot}") == id).then_some((ms, shot))
}
fn id_of(station: &str, path: &Path) -> Option<String> {
    let name = path.file_name()?.to_str()?;
    let s = name
        .strip_suffix(".json")
        .unwrap_or(name)
        .strip_prefix(&format!("cap_{station}_"))?;
    // Legacy four-channel files use belt-1_t<ms> without a shot suffix.
    // Reserve 0 for that filename convention; the original scan group IDs stay in the JSON.
    let id = if let Some(ms) = s.strip_prefix("belt-1_t") {
        format!("{ms}_0")
    } else {
        let (ms, shot) = s.strip_prefix('t')?.split_once("_shot")?;
        format!("{ms}_{shot}")
    };
    parse_id(&id)?;
    Some(id)
}
fn list(dir: &Path, station: &str) -> Result<BTreeMap<String, PathBuf>> {
    let mut found = BTreeMap::new();
    let mut dirs = vec![dir.to_path_buf()];
    while let Some(d) = dirs.pop() {
        for ent in fs::read_dir(&d).map_err(|e| e.to_string())? {
            let entry = ent.map_err(|e| e.to_string())?;
            let path = entry.path();
            let ty = entry.file_type().map_err(|e| e.to_string())?;
            if ty.is_dir() && d == dir {
                dirs.push(path)
            } else if ty.is_file()
                && let Some(id) = id_of(station, &path)
            {
                found.insert(id, path);
            }
        }
    }
    Ok(found)
}

// Provisional commissioning policy, not an absolute energy threshold.
const MIN_BASE: usize = 5;
const HISTORY: usize = 12;
const TRIP: f64 = 60.;
const CLEAR: f64 = 75.;
const STREAK: u32 = 3;

#[derive(Default, Serialize, Deserialize)]
struct Channel {
    history: Vec<f64>,
    low: u32,
    good: u32,
    alarm: bool,
}
#[derive(Default, Serialize, Deserialize)]
struct State {
    before: i64,
    profile: String,
    channels: BTreeMap<String, Channel>,
}
fn intensity(v: &Value) -> Option<f64> {
    let mut a: Vec<_> = v["counts"]
        .as_array()?
        .iter()
        .map(Value::as_f64)
        .collect::<Option<_>>()?;
    let n = a.len();
    if n < 3 || v["pixels"].as_u64()? != n as u64 || v["wavelength_nm"].as_array()?.len() != n {
        return None;
    }
    a.sort_unstable_by(f64::total_cmp);
    // Upper percentile suppresses isolated hot pixels. Median estimates the continuum pedestal.
    Some(a[(n * 995).div_ceil(1000) - 1] - a[n / 2])
}
impl Channel {
    fn push(&mut self, value: f64, ms: i64) -> Value {
        let mut hist = self.history.clone();
        hist.sort_unstable_by(f64::total_cmp);
        let n = hist.len();
        let baseline = (n >= MIN_BASE).then(|| (hist[n / 2] + hist[(n - 1) / 2]) / 2.);
        let ratio = baseline.map(|b| 100. * value / b);
        if ratio.is_some_and(|r| r < TRIP) {
            self.low += 1;
            self.good = 0;
        } else {
            self.low = 0;
            self.good = if ratio.is_some_and(|r| r >= CLEAR) {
                self.good + 1
            } else {
                0
            };
        }
        let opened = !self.alarm && self.low >= STREAK;
        if opened {
            self.alarm = true;
        }
        if self.good >= STREAK {
            self.alarm = false;
        }
        if value > 0. && !self.alarm && ratio.is_none_or(|r| r >= CLEAR) {
            if n >= HISTORY {
                self.history.remove(0);
            }
            self.history.push(value);
        }
        json!({"at_ms":ms,"net":value,"baseline":baseline,"baseline_n":n,"ratio_pct":ratio,"weak_streak":self.low,"alarm":self.alarm,"opened":opened})
    }
}

pub(super) fn scan(root: &Path, station: &str, checkpoint: &Path, s: &Sample) -> Result<Value> {
    use sha2::{Digest, Sha256};
    let mut state: State = if checkpoint.exists() {
        read(checkpoint)?
    } else {
        State::default()
    };
    let groups = &s.settings["groups"];
    let devices = &s.diagnostics["spectrometer_channels"];
    let profile = format!(
        "{:x}",
        Sha256::digest(json!([groups["laser"], groups["spectrometer"], devices]).to_string())
    );
    // Allow two seconds for the business writer to close the file. Never replay earlier archives as live shots.
    let end = (s.at - 2) * 1000;
    let start = state.before;
    let mut result =
        json!({"state":"idle","frames":0,"invalid":0,"channels":{},"alarm":false,"opened":false});
    let ready = s.settings["readiness"]["ready"] == true
        && groups["laser"]["values"].is_object()
        && groups["spectrometer"]["values"].is_object()
        && devices.as_array().is_some_and(|d| !d.is_empty());
    if !root.is_dir() {
        return Err("未找到本地归档目录".into());
    }
    if !ready || state.profile != profile || start == 0 || end - start > 125_000 || end < start {
        state.channels.clear();
        result["state"] = json!(if ready { "reset" } else { "unavailable" });
    } else {
        let mut frames = 0;
        let mut invalid = 0;
        let mut min_ratio: Option<f64> = None;
        for (id, path) in list(root, station)? {
            let Some((ms, _)) = parse_id(&id) else {
                continue;
            };
            if ms < start || ms >= end {
                continue;
            }
            let Ok(v) = read::<Value>(&path) else {
                invalid += 1;
                continue;
            };
            let mut accepted = false;
            for group in v["scan_groups"].as_array().into_iter().flatten() {
                if group["complete"] == false || group["laser_shot"] == false {
                    continue;
                }
                for ch in group["channels"].as_array().into_iter().flatten() {
                    let Some(serial) = ch["serial"].as_str() else {
                        continue;
                    };
                    if !devices
                        .as_array()
                        .unwrap()
                        .iter()
                        .any(|d| d["serial"] == serial && d["pixels"] == ch["pixels"])
                    {
                        continue;
                    }
                    let Some(net) = intensity(ch) else { continue };
                    let row = state
                        .channels
                        .entry(serial.into())
                        .or_default()
                        .push(net, ms);
                    if row["opened"] == true {
                        result["opened"] = json!(true);
                        result["event"] = json!({"serial":serial,"reading":row});
                    }
                    if let Some(r) = row["ratio_pct"].as_f64() {
                        min_ratio = Some(min_ratio.map_or(r, |x| x.min(r)));
                    }
                    result["channels"][serial] = row;
                    accepted = true;
                }
            }
            if accepted {
                frames += 1;
            } else {
                invalid += 1;
            }
        }
        let alarm = state.channels.values().any(|ch| ch.alarm);
        result["alarm"] = json!(alarm);
        result["min_ratio_pct"] = json!(min_ratio);
        result["frames"] = json!(frames);
        result["invalid"] = json!(invalid);
        result["state"] = json!(if frames == 0 {
            if invalid > 0 { "unavailable" } else { "idle" }
        } else if alarm {
            "weak"
        } else if min_ratio.is_none() {
            "learning"
        } else {
            "measured"
        });
    }
    state.before = end;
    state.profile = if ready { profile } else { String::new() };
    save(checkpoint, &state)?;
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn local_only_weak_series_recovery_and_settings_reset() {
        let dir = env::temp_dir().join(format!("libs-intensity-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("summary.json");
        let mut s = super::super::tests::clean().samples.remove(0);
        s.settings["groups"] = json!({"laser":{"values":{"frequency_hz":1}},"spectrometer":{"values":{"integration_ms":1.05}}});
        s.diagnostics["spectrometer_channels"] = json!([{"serial":"CH1","pixels":5}]);
        let put = |at: i64, n: i64, peak: i32| {
            let f = dir.join(format!("cap_demo_t{}_shot{n}.json", (at + n) * 1000));
            save(&f,&json!({"scan_groups":[{"complete":true,"channels":[{"serial":"CH1","pixels":5,"counts":[10,10,10,10,10+peak],"wavelength_nm":[100,200,300,400,500]}]}]})).unwrap();
        };
        put(s.at - 100, 1, 2);
        let inspect = |s: &Sample| scan(&dir, "demo", &path, s).unwrap();
        assert_eq!(inspect(&s)["state"], "reset");
        for n in 1..=7 {
            put(s.at, n, if n <= 5 { 100 } else { 40 });
        }
        s.at += 60;
        let a = inspect(&s);
        assert_eq!(a["frames"], 7);
        assert_eq!(a["alarm"], false);
        assert_eq!(a["channels"]["CH1"]["baseline"], 100.0);
        put(s.at, 1, 0);
        s.at += 60;
        let a = inspect(&s);
        assert_eq!(a["opened"], true);
        assert_eq!(a["min_ratio_pct"], 0.0);
        assert!(!a.to_string().contains("counts"));
        assert!(!a.to_string().contains("wavelength"));
        s.at += 60;
        let idle = inspect(&s);
        assert_eq!(idle["frames"], 0);
        assert_eq!(idle["alarm"], true);
        for n in 1..=3 {
            put(s.at, n, 80);
        }
        s.at += 60;
        assert_eq!(inspect(&s)["alarm"], false);
        s.settings["groups"]["spectrometer"]["values"]["integration_ms"] = json!(0.5);
        s.at += 60;
        assert_eq!(inspect(&s)["state"], "reset");
        put(s.at, 1, 4);
        s.at += 60;
        assert_eq!(inspect(&s)["state"], "learning");
        fs::remove_dir_all(dir).unwrap();
    }
}
