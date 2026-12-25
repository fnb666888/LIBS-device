//! LDX2: a self-contained, lossless 30-minute packet. Dictionary IDs are wire constants.
//! The first sample is complete. Later samples patch only fields that changed in this frame.
use super::*;
use serde_json::Map;

pub(super) const MIME: &str = "application/vnd.libs-dx.v2";
pub(super) const HEX_MIME: &str = "application/vnd.libs-dx.v2+hex";
const MAGIC: &[u8; 4] = b"LDX\x02";
const HEADER: usize = 20;
const MAX_DEPTH: usize = 32;
const FULL: u8 = 0x7f;
const DELETE: u8 = 0x0f;

// IDs never depend on which physical USB port Windows used. 0x00 introduces a literal key.
macro_rules! dictionary {
    ($($id:literal => $key:literal),+ $(,)?) => {
        fn code(name: &str) -> u8 { match name { $($key => $id,)+ _ => 0 } }
        fn name(id: u8) -> Result<&'static str> { match id { $($id => Ok($key),)+ _ => Err(format!("未知字典编号 {id:02X}")) } }
        #[cfg(test)] const DICT: &[(u8, &str)] = &[$(($id, $key)),+];
    };
}
dictionary! {
    0x01 => "opened", 0x02 => "configured", 0x03 => "endpoint", 0x04 => "model",
    0x05 => "note", 0x06 => "error", 0x07 => "running", 0x08 => "available",
    0x09 => "state", 0x0A => "detail", 0x0B => "enabled", 0x0C => "summary",
    0x0D => "health", 0x0E => "all_required_open", 0x0F => "log_records",
    0x10 => "rangefinder", 0x11 => "distance_mm", 0x12 => "confidence_percent", 0x13 => "sample_counter",
    0x20 => "indicator", 0x21 => "intent", 0x22 => "applied", 0x23 => "last_error",
    0x30 => "laser", 0x31 => "work_state", 0x32 => "q_gate_open", 0x33 => "interlock_1",
    0x34 => "interlock_2", 0x35 => "emergency_stop", 0x36 => "overtemperature",
    0x37 => "fault_bits", 0x38 => "discharge_counter", 0x39 => "laser_running",
    0x40 => "motor", 0x41 => "frequency_hz", 0x42 => "reference_hz", 0x43 => "fault_code",
    0x44 => "input_word", 0x45 => "direction", 0x46 => "stopped", 0x47 => "communication_control",
    0x48 => "jogging", 0x49 => "jog_requested", 0x4A => "jog_ms", 0x4B => "stop_pending",
    0x4C => "forward_limit", 0x4D => "reverse_limit", 0x4E => "control_enabled", 0x4F => "jog_error",
    0x50 => "air_conditioner", 0x51 => "temperature_c", 0x52 => "humidity_percent", 0x53 => "mode_code",
    0x54 => "power_on", 0x55 => "cooling", 0x56 => "heating", 0x57 => "indoor_fan_on",
    0x58 => "outdoor_fan_on", 0x59 => "alarms", 0x5A => "fault", 0x5B => "status_error", 0x5C => "parameters_error",
    0x60 => "spectrometer_channels", 0x61 => "serial", 0x62 => "name", 0x63 => "pixels",
    0x64 => "wavelength_min_nm", 0x65 => "wavelength_max_nm", 0x66 => "spectrometer",
    0x70 => "gate", 0x71 => "allowed", 0x72 => "armed", 0x73 => "blocked_by", 0x74 => "warnings",
    0x75 => "laser_readable", 0x76 => "stop_confirmation", 0x77 => "stop_error", 0x78 => "faulted",
    0x79 => "laser_session_active", 0x7A => "shots_captured", 0x7B => "shots_failed", 0x7C => "disk_writes_ok",
    0x7D => "disk_writes_failed", 0x7E => "disk_backlog", 0x7F => "last_error_code",
    0x80 => "frame_index", 0x81 => "delivered_frames", 0x82 => "dropped_frames", 0x83 => "subscribers",
    0x84 => "last_error_message", 0x85 => "prediction", 0x86 => "branch", 0x87 => "error_code",
    0x88 => "processing", 0x89 => "completed", 0x8A => "ineligible", 0x8B => "failed", 0x8C => "skipped_frames",
    0x90 => "groups", 0x91 => "readiness", 0x92 => "values", 0x93 => "complete", 0x94 => "ready",
    0x95 => "integration_ms", 0x96 => "integration_delay_ns", 0x97 => "capture_timeout_ms",
    0x98 => "discharge_current_a", 0x99 => "pulse_width_us", 0x9A => "discharge_delay_us",
    0x9B => "q_delay_us", 0x9C => "q_warmup_s", 0x9D => "min_discharges", 0x9E => "settle_timeout_ms", 0x9F => "emission_hold_ms",
}

fn crc32(bytes: &[u8]) -> u32 {
    const TABLE: [u32; 256] = {
        let mut a = [0; 256];
        let mut i = 0;
        while i < 256 {
            let mut n = i as u32;
            let mut j = 0;
            while j < 8 {
                n = if n & 1 != 0 {
                    (n >> 1) ^ 0xedb88320
                } else {
                    n >> 1
                };
                j += 1
            }
            a[i] = n;
            i += 1;
        }
        a
    };
    !bytes
        .iter()
        .fold(!0u32, |c, b| (c >> 8) ^ TABLE[((c as u8) ^ b) as usize])
}
fn count(out: &mut Vec<u8>, n: usize) -> Result<()> {
    out.extend(u16::try_from(n).map_err(|_| "集合过大")?.to_be_bytes());
    Ok(())
}
fn text(out: &mut Vec<u8>, s: &str) -> Result<()> {
    if s.len() > MAX_BYTES {
        return Err("字符串过长".into());
    }
    out.extend((s.len() as u32).to_be_bytes());
    out.extend(s.as_bytes());
    Ok(())
}
fn key(out: &mut Vec<u8>, k: &str) -> Result<()> {
    let id = code(k);
    out.push(id);
    if id == 0 {
        text(out, k)?
    }
    Ok(())
}
fn strings(out: &mut Vec<u8>, a: &[String]) -> Result<()> {
    count(out, a.len())?;
    for s in a {
        text(out, s)?
    }
    Ok(())
}
fn number(out: &mut Vec<u8>, k: &str, n: &serde_json::Number) {
    if let Some(i) = n.as_u64() {
        let (tag, len) = match i {
            0..=255 => (3, 1),
            256..=65535 => (4, 2),
            65536..=4294967295 => (5, 4),
            _ => (6, 8),
        };
        out.push(tag);
        out.extend(&i.to_be_bytes()[8 - len..]);
    } else if let Some(i) = n.as_i64() {
        out.push(7);
        out.extend(i.to_be_bytes())
    } else {
        let f = n.as_f64().unwrap();
        if matches!(k, "temperature_c" | "humidity_percent") {
            let i = (f * 10.).round() as i16;
            if (i as f64 / 10.).to_bits() == f.to_bits() {
                out.push(9);
                out.extend(i.to_be_bytes());
                return;
            }
        }
        if matches!(k, "frequency_hz" | "reference_hz") {
            let i = (f * 100.).round() as u16;
            if (i as f64 / 100.).to_bits() == f.to_bits() {
                out.push(10);
                out.extend(i.to_be_bytes());
                return;
            }
        }
        out.push(8);
        out.extend(f.to_be_bytes());
    }
}
fn put(out: &mut Vec<u8>, k: &str, v: &Value, prev: Option<&Value>, depth: usize) -> Result<()> {
    if depth > MAX_DEPTH {
        return Err("嵌套过深".into());
    }
    match v {
        Value::Null => out.push(0),
        Value::Bool(b) => out.push(1 + u8::from(*b)),
        Value::Number(n) => number(out, k, n),
        Value::String(s) => {
            out.push(11);
            text(out, s)?
        }
        Value::Array(items) => {
            out.push(12);
            count(out, items.len())?;
            for item in items {
                put(out, "", item, None, depth + 1)?
            }
        }
        Value::Object(map) => {
            let old = prev.and_then(Value::as_object);
            out.push(if old.is_some() { 14 } else { 13 });
            let pos = out.len();
            out.extend([0; 2]);
            let mut n = 0u16;
            // Merge sorted keys, including tombstones for fields that disappeared on timeout.
            let mut removed = old
                .into_iter()
                .flat_map(|m| m.keys())
                .filter(|name| !map.contains_key(*name))
                .peekable();
            let remove = |out: &mut Vec<u8>, n: &mut u16, name: &str| -> Result<()> {
                key(out, name)?;
                out.push(DELETE);
                *n = n.checked_add(1).ok_or("字段过多")?;
                Ok(())
            };
            for (name, field) in map {
                let before = old.and_then(|x| x.get(name));
                if Some(field) == before {
                    continue;
                }
                while let Some(k) = removed.next_if(|k| *k < name) {
                    remove(out, &mut n, k)?;
                }
                key(out, name)?;
                put(out, name, field, before, depth + 1)?;
                n = n.checked_add(1).ok_or("字段过多")?;
            }
            for name in removed {
                remove(out, &mut n, name)?;
            }
            out[pos..pos + 2].copy_from_slice(&n.to_be_bytes());
        }
    }
    Ok(())
}
fn sections(s: &Sample) -> [&Value; 5] {
    [
        &s.status,
        &s.diagnostics,
        &s.measurement,
        &s.stream,
        &s.settings,
    ]
}
pub(super) fn encode(f: &Frame) -> Result<Vec<u8>> {
    f.validate()?;
    let mut out = Vec::with_capacity(4096);
    out.extend(MAGIC);
    out.extend([1, f.samples.len() as u8, f.station.len() as u8, 0]);
    out.extend(f.start.to_be_bytes());
    out.extend([0; 4]);
    out.extend(f.station.as_bytes());
    let mut last: Option<&Sample> = None;
    let mut budget = MAX_BYTES;
    for s in &f.samples {
        budget = budget.checked_sub(sample_cost(s)).ok_or("展开后数据过大")?;
        out.extend(((s.at - f.start) as u16).to_be_bytes());
        let pos = out.len();
        out.push(0);
        if last.is_none_or(|prev| s.ports != prev.ports) {
            out[pos] |= 1;
            strings(&mut out, &s.ports)?
        }
        let before = last.map(sections);
        for (i, v) in sections(s).into_iter().enumerate() {
            let old = before.map(|prev| prev[i]);
            if old != Some(v) {
                out[pos] |= 2 << i;
                put(&mut out, "", v, old, 0)?
            }
        }
        if last.is_none_or(|prev| s.errors != prev.errors) {
            out[pos] |= 64;
            strings(&mut out, &s.errors)?
        }
        last = Some(s);
    }
    if out.len() + 4 > MAX_BYTES {
        return Err("超过帧长上限".into());
    }
    let len = (out.len() - HEADER - f.station.len()) as u32;
    out[16..20].copy_from_slice(&len.to_be_bytes());
    out.extend(crc32(&out).to_be_bytes());
    Ok(out)
}

struct Cursor<'a>(&'a [u8]);
impl<'a> Cursor<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        let (v, next) = self.0.split_at_checked(n).ok_or("帧被截断")?;
        self.0 = next;
        Ok(v)
    }
    fn bytes<const N: usize>(&mut self) -> Result<[u8; N]> {
        Ok(self.take(N)?.try_into().unwrap())
    }
    fn u8(&mut self) -> Result<u8> {
        Ok(self.take(1)?[0])
    }
    fn u16(&mut self) -> Result<u16> {
        Ok(u16::from_be_bytes(self.bytes()?))
    }
    fn text(&mut self, n: usize) -> Result<&'a str> {
        std::str::from_utf8(self.take(n)?).map_err(|_| "无效 UTF-8".into())
    }
    fn string(&mut self) -> Result<&'a str> {
        let n = u32::from_be_bytes(self.bytes()?);
        self.text(n as usize)
    }
    fn strings(&mut self) -> Result<Vec<String>> {
        (0..self.u16()?)
            .map(|_| self.string().map(str::to_owned))
            .collect()
    }
    fn value(&mut self, tag: u8, old: Option<Value>, depth: usize) -> Result<Value> {
        if depth > MAX_DEPTH {
            return Err("嵌套过深".into());
        }
        Ok(match tag {
            0 => Value::Null,
            1 => Value::Bool(false),
            2 => Value::Bool(true),
            3 => self.u8()?.into(),
            4 => self.u16()?.into(),
            5 => u32::from_be_bytes(self.bytes()?).into(),
            6 => u64::from_be_bytes(self.bytes()?).into(),
            7 => i64::from_be_bytes(self.bytes()?).into(),
            8 => Value::Number(
                serde_json::Number::from_f64(f64::from_be_bytes(self.bytes()?))
                    .ok_or("非有限浮点数")?,
            ),
            9 => (i16::from_be_bytes(self.bytes()?) as f64 / 10.).into(),
            10 => (self.u16()? as f64 / 100.).into(),
            11 => Value::String(self.string()?.into()),
            12 => {
                let mut items = Vec::new();
                for _ in 0..self.u16()? {
                    let t = self.u8()?;
                    items.push(self.value(t, None, depth + 1)?)
                }
                Value::Array(items)
            }
            13 | 14 => {
                let mut obj = match (tag, old) {
                    (13, _) => Map::new(),
                    (14, Some(Value::Object(m))) => m,
                    _ => return Err("增量缺少对象基准".into()),
                };
                let mut last: Option<&str> = None;
                for _ in 0..self.u16()? {
                    let id = self.u8()?;
                    let key = if id == 0 { self.string()? } else { name(id)? };
                    if last.is_some_and(|prev| prev >= key) {
                        return Err("重复或乱序字段".into());
                    }
                    last = Some(key);
                    let t = self.u8()?;
                    if t == DELETE {
                        if tag != 14 || obj.remove(key).is_none() {
                            return Err("删除了不存在的字段".into());
                        }
                    } else if let Some(val) = obj.get_mut(key) {
                        *val = self.value(t, Some(val.take()), depth + 1)?
                    } else {
                        obj.insert(key.to_owned(), self.value(t, None, depth + 1)?);
                    }
                }
                Value::Object(obj)
            }
            _ => return Err(format!("未知值类型 {tag:02X}")),
        })
    }
}

// Budget the expanded form as well as the packet, before cloning each subsequent snapshot.
fn weight(v: &Value) -> usize {
    match v {
        Value::Array(a) => a.iter().map(weight).sum::<usize>() + 1,
        Value::Object(o) => {
            o.iter()
                .map(|(k, v)| k.len() + weight(v) + 3)
                .sum::<usize>()
                + 1
        }
        Value::String(t) => t.len() + 2,
        _ => 1,
    }
}
fn sample_cost(s: &Sample) -> usize {
    sections(s).into_iter().map(weight).sum::<usize>()
        + s.ports
            .iter()
            .chain(&s.errors)
            .map(|v| v.len() + 3)
            .sum::<usize>()
}
pub(super) fn decode(data: &[u8]) -> Result<Frame> {
    if data.len() < HEADER + 4 || data.len() > MAX_BYTES {
        return Err("帧长不合法".into());
    }
    let (body, check) = data.split_at(data.len() - 4);
    if crc32(body).to_be_bytes() != check {
        return Err("LDX2 CRC32 校验失败".into());
    }
    let mut c = Cursor(body);
    if c.take(4)? != MAGIC || c.u8()? != 1 {
        return Err("不支持的帧版本或消息类型".into());
    }
    let n = c.u8()?;
    let slen = c.u8()? as usize;
    if !(1..=30).contains(&n) || !(1..=64).contains(&slen) || c.u8()? != 0 {
        return Err("帧头字段不合法".into());
    }
    let start = i64::from_be_bytes(c.bytes()?);
    let len = u32::from_be_bytes(c.bytes()?) as usize;
    let station = c.text(slen)?.to_owned();
    if c.0.len() != len {
        return Err("载荷长度不符".into());
    }
    let mut samples: Vec<Sample> = Vec::with_capacity(n as usize);
    let mut budget = MAX_BYTES;
    for i in 0..n {
        let at = start.checked_add(c.u16()? as i64).ok_or("采样时间溢出")?;
        let mask = c.u8()?;
        if (i == 0 && mask != FULL) || mask & !FULL != 0 {
            return Err("首条快照不完整或存在未知分区".into());
        }
        let mut s = samples.last().cloned().unwrap_or_default();
        s.at = at;
        if mask & 1 != 0 {
            s.ports = c.strings()?
        }
        for (j, dst) in [
            &mut s.status,
            &mut s.diagnostics,
            &mut s.measurement,
            &mut s.stream,
            &mut s.settings,
        ]
        .into_iter()
        .enumerate()
        {
            if mask & (2 << j) != 0 {
                let t = c.u8()?;
                *dst = c.value(t, Some(dst.take()), 0)?
            }
        }
        if mask & 64 != 0 {
            s.errors = c.strings()?
        }
        budget = budget
            .checked_sub(sample_cost(&s))
            .ok_or("展开后数据过大")?;
        samples.push(s);
    }
    if !c.0.is_empty() {
        return Err("帧尾多余数据".into());
    }
    let f = Frame {
        schema: SCHEMA.into(),
        station,
        start,
        samples,
    };
    f.validate()?;
    Ok(f)
}

pub(super) fn hex(bytes: &[u8]) -> Vec<u8> {
    const ALPHABET: &[u8; 16] = b"0123456789ABCDEF";
    let mut text = Vec::with_capacity(bytes.len() * 2);
    for &b in bytes {
        text.push(ALPHABET[(b >> 4) as usize]);
        text.push(ALPHABET[(b & 15) as usize]);
    }
    text
}
pub(super) fn unhex(s: &[u8]) -> Result<Vec<u8>> {
    fn nibble(b: u8) -> Result<u8> {
        match b {
            b'0'..=b'9' => Ok(b - b'0'),
            b'a'..=b'f' => Ok(b - b'a' + 10),
            b'A'..=b'F' => Ok(b - b'A' + 10),
            _ => Err("HEX 字符非法".into()),
        }
    }
    if !s.len().is_multiple_of(2) || s.len() > 2 * MAX_BYTES {
        return Err("HEX 长度不合法".into());
    }
    s.as_chunks::<2>()
        .0
        .iter()
        .map(|p| Ok(nibble(p[0])? << 4 | nibble(p[1])?))
        .collect()
}
#[derive(Clone, Copy)]
pub(super) enum Format {
    Json,
    Binary,
    Hex,
}
impl Format {
    pub(super) fn parse(s: &str) -> Result<Self> {
        match s {
            "json" => Ok(Self::Json),
            "ldx2" => Ok(Self::Binary),
            "hex" => Ok(Self::Hex),
            _ => Err("编码格式仅支持 json、ldx2、hex".into()),
        }
    }
    pub(super) fn mime(self) -> &'static str {
        match self {
            Self::Json => "application/json",
            Self::Binary => MIME,
            Self::Hex => HEX_MIME,
        }
    }
    pub(super) fn pack(self, f: &Frame) -> Result<Vec<u8>> {
        match self {
            Self::Json => {
                f.validate()?;
                serde_json::to_vec(f).map_err(|e| e.to_string())
            }
            Self::Binary => encode(f),
            Self::Hex => {
                let v = encode(f)?;
                if v.len() > MAX_BYTES / 2 {
                    return Err("HEX 正文超出 2 MiB，改用 ldx2".into());
                }
                Ok(hex(&v))
            }
        }
    }
    pub(super) fn unpack(self, b: &[u8]) -> Result<Frame> {
        match self {
            Self::Binary => decode(b),
            Self::Hex => decode(&unhex(b)?),
            Self::Json => {
                let f: Frame = serde_json::from_slice(b).map_err(|e| e.to_string())?;
                f.validate()?;
                Ok(f)
            }
        }
    }
}
pub(super) fn load(path: &Path) -> Result<Frame> {
    let b = fs::read(path).map_err(|e| e.to_string())?;
    if b.starts_with(MAGIC) {
        decode(&b)
    } else if b.trim_ascii().starts_with(b"{") {
        Format::Json.unpack(&b)
    } else {
        Format::Hex.unpack(b.trim_ascii())
    }
}

/// Same in-memory Frame in every case, including validating the decoded object.
pub(super) fn bench(f: &Frame) -> Result<()> {
    use std::{hint::black_box, time::Instant};
    fn measure<T>(mut op: impl FnMut() -> Result<T>) -> Result<Value> {
        for _ in 0..20 {
            black_box(op()?);
        }
        let mut ns = Vec::with_capacity(501);
        for _ in 0..501 {
            let t = Instant::now();
            let result = black_box(op()?);
            ns.push(t.elapsed().as_nanos());
            drop(result)
        }
        ns.sort_unstable();
        Ok(json!({"median_us":ns[250] as f64/1000.,"p95_us":ns[475] as f64/1000.}))
    }
    let mut results = vec![];
    for (label, format) in [
        ("json", Format::Json),
        ("ldx2", Format::Binary),
        ("hex", Format::Hex),
    ] {
        let bytes = format.pack(f)?;
        let back = format.unpack(&bytes)?;
        if serde_json::to_vec(f).unwrap() != serde_json::to_vec(&back).unwrap() {
            return Err(format!("{label} 往返内容不一致"));
        }
        let enc = measure(|| format.pack(black_box(f)))?;
        let dec = measure(|| format.unpack(black_box(&bytes)))?;
        results.push(json!({"format":label,"bytes":bytes.len(),"encode":enc,"decode":dec}));
    }
    println!(
        "{}",
        json!({"samples":f.samples.len(),"debug":cfg!(debug_assertions),"runs":501,"results":results})
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::super::tests::clean;
    use super::*;
    #[test]
    fn cross_platform_vectors() {
        assert_eq!(crc32(b"123456789"), 0xcbf43926);
        for &(id, k) in DICT {
            assert_eq!(code(k), id);
            assert_eq!(name(id).unwrap(), k);
        }
        let mut values = vec![];
        for (k, v) in [
            ("distance_mm", json!(521)),
            ("reference_hz", json!(46.1)),
            ("temperature_c", json!(23.5)),
            ("discharge_counter", json!(296058)),
        ] {
            key(&mut values, k).unwrap();
            put(&mut values, k, &v, None, 0).unwrap();
        }
        assert_eq!(hex(&values), b"11040209420A1202510900EB38050004847A");
        assert_eq!(unhex(b"fFa0").unwrap(), [255, 160]);
        assert!(unhex(b"001").is_err());
        assert!(unhex(b"XX").is_err());
    }
    #[test]
    fn dropout_never_carries_stale_readings() {
        let mut f = clean();
        let d = &mut f.samples[1].diagnostics;
        d["rangefinder"] = json!({"error":"超时", "confidence_percent":null,"sample_counter":0});
        d["air_conditioner"]["temperature_c"] = json!(-2.5);
        d["motor"]["frequency_hz"] = json!(0.000001);
        d["future_extension"] = json!([null, -12, 0, 65536, 4294967296u64, u64::MAX, {}, ["待查"]]);
        f.samples[2].diagnostics = Value::Null;
        f.samples[2].errors = vec!["diagnostics: timeout".into()];
        f.samples.remove(3);
        f.samples[4].ports.clear();
        for fmt in [Format::Binary, Format::Hex, Format::Json] {
            let encoded = fmt.pack(&f).unwrap();
            let decoded = fmt.unpack(&encoded).unwrap();
            assert_eq!(
                serde_json::to_vec(&decoded).unwrap(),
                serde_json::to_vec(&f).unwrap()
            );
            let rf = &decoded.samples[1].diagnostics["rangefinder"];
            assert!(rf.get("distance_mm").is_none());
            assert_eq!(rf.get("confidence_percent"), Some(&Value::Null));
            assert_eq!(rf["sample_counter"], 0);
        }
    }
    #[test]
    fn reject_corrupt_and_invalid_layout_even_with_correct_checksum() {
        let f = clean();
        let original = encode(&f).unwrap();
        let mut flipped = original.clone();
        flipped[33] ^= 1;
        assert!(decode(&flipped).unwrap_err().contains("CRC"));
        for n in 0..original.len() {
            assert!(decode(&original[..n]).is_err());
        }
        for (pos, val) in [
            (3, 9),
            (5, 0),
            (5, 31),
            (6, 0),
            (7, 1),
            (19, 0),
            (HEADER + f.station.len() + 2, 0),
            (HEADER + f.station.len() + 1, 61),
        ] {
            let mut b = original.clone();
            b[pos] = val;
            let end = b.len() - 4;
            let crc = crc32(&b[..end]);
            b[end..].copy_from_slice(&crc.to_be_bytes());
            assert!(decode(&b).is_err(), "accepted mutation at {pos}");
        }
    }
}
