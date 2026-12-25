//! One read-only station per server instance. No hardware control router is mounted here.
mod agent;
mod captures;
mod ipc;
mod relay;
#[cfg(test)]
mod tests;
mod watch;
mod wire;

use crate::{config::Config, store};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{env, fs, path::Path};

const SCHEMA: &str = "libs-dx.telemetry.v1";
const PERIOD: i64 = 1800;
const GRACE: i64 = 300;
const MAX_BYTES: usize = 2 * 1024 * 1024;
type Result<T> = std::result::Result<T, String>;
fn now() -> i64 {
    jiff::Timestamp::now().as_second()
}
fn window(t: i64) -> i64 {
    t.div_euclid(PERIOD) * PERIOD
}
fn valid_station(s: &str) -> bool {
    (1..=64).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}
fn read<T: serde::de::DeserializeOwned>(p: &Path) -> Result<T> {
    let b = fs::read(p).map_err(|e| format!("{}: {e}", p.display()))?;
    serde_json::from_slice(&b).map_err(|e| format!("{}: {e}", p.display()))
}
fn save(p: &Path, v: &impl Serialize) -> Result<()> {
    store::write_atomic(p, &serde_json::to_vec(v).map_err(|e| e.to_string())?)
}
fn files(dir: &Path) -> Result<Vec<i64>> {
    let mut times = vec![];
    for f in fs::read_dir(dir).map_err(|e| e.to_string())? {
        let path = f.map_err(|e| e.to_string())?.path();
        if path.extension().is_some_and(|e| e == "json")
            && let Some(t) = path
                .file_stem()
                .and_then(|x| x.to_str())
                .and_then(|x| x.parse().ok())
        {
            times.push(t)
        }
    }
    times.sort_unstable();
    Ok(times)
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Frame {
    schema: String,
    station: String,
    start: i64,
    samples: Vec<Sample>,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Sample {
    at: i64,
    ports: Vec<String>,
    status: Value,
    diagnostics: Value,
    measurement: Value,
    stream: Value,
    settings: Value,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    errors: Vec<String>,
}
impl Frame {
    fn id(&self) -> String {
        format!("{}:{}", self.station, self.start)
    }
    fn validate(&self) -> Result<()> {
        if self.schema != SCHEMA
            || !valid_station(&self.station)
            || self.start <= 0
            || self.start > 253402300799 - PERIOD
            || self.start % PERIOD != 0
            || !(1..=30).contains(&self.samples.len())
        {
            return Err("帧版本、站号、起始时间或样本数错误".into());
        }
        let mut prev = -1;
        for s in &self.samples {
            if !(self.start..self.start + PERIOD).contains(&s.at) || s.at / 60 <= prev {
                return Err("采样越窗、乱序或同一分钟重复".into());
            }
            if [
                &s.status,
                &s.diagnostics,
                &s.measurement,
                &s.stream,
                &s.settings,
            ]
            .iter()
            .any(|v| !v.is_object() && !v.is_null())
                || (s.status.is_null() && s.errors.is_empty())
            {
                return Err("快照结构不正确或未注明数据源失联".into());
            }
            prev = s.at / 60;
        }
        Ok(())
    }
}
fn private_ip(ip: std::net::IpAddr) -> bool {
    ip.is_loopback()
        || matches!(ip,std::net::IpAddr::V4(v) if v.octets()[0]==100 && (64..=127).contains(&v.octets()[1]))
}
fn required(key: &str) -> Result<String> {
    env::var(key)
        .ok()
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| format!("请设置 {key}，见 docs/TELEMETRY.md"))
}

pub async fn run(command: &str, args: &[String], mut cfg: Config) -> Result<()> {
    // The old four-channel local profile must never be applied to a replacement AvaSpec by default.
    if env::var("LIBS_DX_USE_SITE_SPECTRA").as_deref() != Ok("1") {
        cfg.devices.spectrometers.expected.clear();
    }
    if matches!(
        command,
        "telemetry-decode" | "telemetry-convert" | "telemetry-bench"
    ) {
        let file = args
            .windows(2)
            .find(|a| a[0] == "--frame")
            .ok_or("缺少 --frame FILE")?;
        let frame = wire::load(Path::new(&file[1]))?;
        if command == "telemetry-bench" {
            return wire::bench(&frame);
        }
        if command == "telemetry-convert" {
            let arg = |k: &str| {
                args.windows(2)
                    .find(|a| a[0] == k)
                    .map(|a| a[1].as_str())
                    .ok_or_else(|| format!("缺少 {k}"))
            };
            let fmt = wire::Format::parse(arg("--format")?)?;
            let output = Path::new(arg("--output")?);
            if output.exists() {
                return Err("输出文件已存在，请指定新路径".into());
            }
            let bytes = fmt.pack(&frame)?;
            fs::write(output, &bytes).map_err(|e| e.to_string())?;
            println!("{} {} bytes", frame.id(), bytes.len());
            return Ok(());
        }
        println!(
            "{}",
            serde_json::to_string_pretty(&agent::analyze(&cfg, &frame, None))
                .map_err(|e| e.to_string())?
        );
        return Ok(());
    }
    let station = required("LIBS_DX_STATION")?;
    if !valid_station(&station) {
        return Err("站号限 1–64 个字母、数字、下划线、短横线".into());
    }
    let token = required("LIBS_DX_TOKEN")?;
    if token.len() < 24 || !token.bytes().all(|b| b.is_ascii_graphic()) {
        return Err("LIBS_DX_TOKEN 至少 24 个可见 ASCII 字符".into());
    }
    let dir = cfg.data_dir().join("telemetry").join(&station);
    match command {
        "telemetry-watch" => watch::serve(cfg, dir, station, token).await,
        "telemetry-send" => relay::run(dir, station, token).await,
        _ => Err("未知遥测命令".into()),
    }
}

fn lock_dir(dir: &Path) -> Result<fs::File> {
    let f = fs::File::options()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(dir.join("service.lock"))
        .map_err(|e| e.to_string())?;
    f.try_lock()
        .map_err(|e| format!("{} 已锁定或不支持独占锁：{e}", dir.display()))?;
    Ok(f)
}
