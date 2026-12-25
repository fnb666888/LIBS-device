//! Configuration file (TOML) plus the runtime S2 settings saved by the UI.
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    #[serde(default)]
    pub server: Server,
    pub access: Access,
    pub devices: Devices,
    #[serde(default)]
    pub resident: Resident,
    #[serde(default)]
    pub s2: S2,
    /// Directory of the configuration file; relative paths resolve against its parent.
    #[serde(skip)]
    pub base: PathBuf,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Server {
    #[serde(default = "default_bind")]
    pub bind: String,
    /// Empty: %LOCALAPPDATA%\LIBS-DX\data on Windows, ./data elsewhere.
    #[serde(default)]
    pub data_dir: String,
}
impl Default for Server {
    fn default() -> Self {
        Self {
            bind: default_bind(),
            data_dir: String::new(),
        }
    }
}
fn default_bind() -> String {
    "127.0.0.1:8790".into()
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Access {
    /// AvaSpec x64 SDK DLL used for spectrometer enumeration.
    #[serde(default = "default_sdk")]
    pub sdk: String,
    /// Upper bound for one device read before it is reported as a timeout.
    #[serde(default = "default_timeout")]
    pub timeout_s: u64,
}
fn default_sdk() -> String {
    "C:/Avantes/AvaSpecX64-DLL_9.14.0.0/avaspecx64.dll".into()
}
fn default_timeout() -> u64 {
    20
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Devices {
    pub laser: Laser,
    pub rangefinder: Rangefinder,
    pub lamp: Lamp,
    pub spectrometers: Spectrometers,
    pub vfd: Vfd,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Laser {
    pub enabled: bool,
    pub port: String,
    pub interval_s: u64,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Rangefinder {
    pub enabled: bool,
    pub port: String,
    #[serde(default = "one")]
    pub address: u8,
    #[serde(default = "baud_9600")]
    pub baud: u32,
    pub interval_s: u64,
    /// Accepted working distance [min, max] in mm. Empty until calibrated on site.
    #[serde(default)]
    pub window_mm: Vec<u32>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Lamp {
    pub enabled: bool,
    pub port: String,
    #[serde(default = "default_lamp_model")]
    pub model: String,
    #[serde(default = "one")]
    pub address: u8,
    #[serde(default = "red")]
    pub channel: String,
    pub interval_s: u64,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Spectrometers {
    pub enabled: bool,
    pub interval_s: u64,
    #[serde(default)]
    pub expected: Vec<ExpectedSpectrometer>,
    /// Allowed drift of the reported wavelength range, nm.
    #[serde(default = "half_nm")]
    pub range_tolerance_nm: f64,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ExpectedSpectrometer {
    pub serial: String,
    pub min_nm: f64,
    pub max_nm: f64,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Vfd {
    pub enabled: bool,
    pub port: String,
    #[serde(default = "one")]
    pub address: u8,
    #[serde(default = "baud_9600")]
    pub baud: u32,
    #[serde(default = "none_parity")]
    pub parity: String,
    pub interval_s: u64,
    /// 0 disables the check; set from the motor nameplate on site.
    #[serde(default)]
    pub current_limit_a: f64,
    #[serde(default = "seventy")]
    pub temperature_limit_c: f64,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Resident {
    /// Consecutive abnormal polls before a warning opens a ticket (critical opens at once).
    #[serde(default = "two")]
    pub open_after: u32,
    /// Consecutive normal polls before an episode is considered recovered.
    #[serde(default = "three")]
    pub clear_after: u32,
}
impl Default for Resident {
    fn default() -> Self {
        Self {
            open_after: 2,
            clear_after: 3,
        }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct S2 {
    /// Off by default: every resident function works without a language model.
    #[serde(default)]
    pub enabled: bool,
    #[serde(default = "deepseek_endpoint")]
    pub endpoint: String,
    #[serde(default = "deepseek_model")]
    pub model: String,
    /// Device status and tickets are sent to the API only after explicit consent.
    #[serde(default)]
    pub allow_data_send: bool,
    #[serde(default = "s2_timeout")]
    pub timeout_s: u64,
}
impl Default for S2 {
    fn default() -> Self {
        Self {
            enabled: false,
            endpoint: deepseek_endpoint(),
            model: deepseek_model(),
            allow_data_send: false,
            timeout_s: s2_timeout(),
        }
    }
}
fn deepseek_endpoint() -> String {
    "https://api.deepseek.com/chat/completions".into()
}
fn deepseek_model() -> String {
    "deepseek-v4-flash".into()
}
fn s2_timeout() -> u64 {
    60
}
fn one() -> u8 {
    1
}
fn two() -> u32 {
    2
}
fn three() -> u32 {
    3
}
fn baud_9600() -> u32 {
    9600
}
fn red() -> String {
    "red".into()
}
fn default_lamp_model() -> String {
    "CL50S-USB-5V".into()
}
fn none_parity() -> String {
    "none".into()
}
fn half_nm() -> f64 {
    0.5
}
fn seventy() -> f64 {
    70.0
}

impl Config {
    pub fn load(path: &Path) -> Result<Self, String> {
        let text = std::fs::read_to_string(path)
            .map_err(|e| format!("无法读取配置 {}：{e}", path.display()))?;
        let mut cfg: Config =
            toml::from_str(&text).map_err(|e| format!("配置格式错误 {}：{e}", path.display()))?;
        // Absolute without the Windows \\?\ prefix that canonicalize() adds.
        let path = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
        let dir = path.parent().unwrap_or(Path::new("."));
        // config/libs-dx.toml → install root is the parent of config/.
        cfg.base = if dir.file_name().is_some_and(|n| n == "config") {
            dir.parent().unwrap_or(dir).to_path_buf()
        } else {
            dir.to_path_buf()
        };
        cfg.validate()?;
        Ok(cfg)
    }

    fn validate(&self) -> Result<(), String> {
        let d = &self.devices;
        for (name, interval) in [
            ("laser", d.laser.interval_s),
            ("rangefinder", d.rangefinder.interval_s),
            ("lamp", d.lamp.interval_s),
            ("spectrometers", d.spectrometers.interval_s),
            ("vfd", d.vfd.interval_s),
        ] {
            if interval < 5 {
                return Err(format!("devices.{name}.interval_s 至少 5 秒"));
            }
        }
        if !d.rangefinder.window_mm.is_empty()
            && (d.rangefinder.window_mm.len() != 2
                || d.rangefinder.window_mm[0] >= d.rangefinder.window_mm[1])
        {
            return Err("devices.rangefinder.window_mm 必须为空或 [最小, 最大]".into());
        }
        if !["none", "even"].contains(&d.vfd.parity.as_str()) {
            return Err("devices.vfd.parity 只能是 none 或 even".into());
        }
        if self.resident.open_after == 0 || self.resident.clear_after == 0 {
            return Err("resident.open_after / clear_after 必须大于 0".into());
        }
        Ok(())
    }

    pub fn resolve(&self, path: &str) -> PathBuf {
        let p = Path::new(path);
        if p.is_absolute() {
            p.to_path_buf()
        } else {
            self.base.join(p)
        }
    }

    pub fn data_dir(&self) -> PathBuf {
        if !self.server.data_dir.is_empty() {
            return self.resolve(&self.server.data_dir);
        }
        if cfg!(windows)
            && let Some(local) = std::env::var_os("LOCALAPPDATA")
        {
            return PathBuf::from(local).join("LIBS-DX").join("data");
        }
        self.base.join("data")
    }
}
