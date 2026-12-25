use crate::device::Outcome;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
pub fn device_label(device: &str) -> &'static str {
    match device {
        "laser" => "激光器",
        "rangefinder" => "测距仪",
        "lamp" => "状态灯",
        "spectrometers" => "光谱仪",
        "vfd" => "变频器",
        "system" => "值守系统",
        _ => "设备",
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Observation {
    pub device: String,
    pub at: String,
    pub outcome: Outcome,
    pub error: Option<String>,
    pub fields: Map<String, Value>,
    pub duration_ms: u128,
    pub raw_sha256: String,
}

impl Observation {
    pub fn ok(&self) -> bool {
        self.outcome == Outcome::Ok
    }
    pub fn get(&self, key: &str) -> Option<&Value> {
        self.fields.get(key)
    }
    pub fn bool(&self, key: &str) -> Option<bool> {
        self.get(key).and_then(Value::as_bool)
    }
    pub fn f64(&self, key: &str) -> Option<f64> {
        self.get(key).and_then(Value::as_f64)
    }
    pub fn str(&self, key: &str) -> Option<&str> {
        self.get(key).and_then(Value::as_str)
    }
    /// Citation id of one field of this observation.
    pub fn cite(&self, key: &str) -> String {
        format!("obs:{}.{}@{}", self.device, key, self.at)
    }
}

impl<'de> Deserialize<'de> for Outcome {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Ok(match String::deserialize(d)?.as_str() {
            "ok" => Outcome::Ok,
            "port_busy" => Outcome::PortBusy,
            "timeout" => Outcome::Timeout,
            "agent_missing" => Outcome::AgentMissing,
            "bad_output" => Outcome::BadOutput,
            _ => Outcome::DeviceError,
        })
    }
}
