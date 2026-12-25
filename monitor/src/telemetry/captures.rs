//! Replicate completed businessd files. Never query a spectrum stream or arm an instrument.
use super::*;
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, path::PathBuf, time::Duration};

pub(super) fn digest(b: &[u8]) -> String {
    format!("{:x}", Sha256::digest(b))
}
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
pub(super) fn valid(b: &[u8]) -> Result<()> {
    let frame: Value = serde_json::from_slice(b).map_err(|e| e.to_string())?;
    let groups = frame["scan_groups"]
        .as_array()
        .filter(|a| !a.is_empty())
        .ok_or("缺少扫描组")?;
    for g in groups {
        for ch in g["channels"]
            .as_array()
            .filter(|a| !a.is_empty())
            .ok_or("缺少光谱通道")?
        {
            let n = ch["pixels"].as_u64().filter(|&n| n > 0).ok_or("像素无效")?;
            for key in ["wavelength_nm", "counts"] {
                if !ch[key]
                    .as_array()
                    .is_some_and(|v| v.len() as u64 == n && v.iter().all(Value::is_number))
                {
                    return Err(format!("{key} 与像素数不匹配"));
                }
            }
        }
    }
    Ok(())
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
async fn sync(
    dir: &Path,
    station: &str,
    checkpoint: &Path,
    base: &reqwest::Url,
    client: &reqwest::Client,
    token: &str,
    cutoff: i64,
) -> Result<()> {
    let dir = dir.to_owned();
    let st = station.to_owned();
    let found = tokio::task::spawn_blocking(move || list(&dir, &st))
        .await
        .map_err(|e| e.to_string())??;
    let mut done: BTreeMap<String, u64> = if checkpoint.is_file() {
        read(checkpoint)?
    } else {
        BTreeMap::new()
    };
    let mut changed = 0;
    let mut failed = 0;
    for (id, path) in found.iter().rev() {
        let (ms, _) = parse_id(id).ok_or("采集文件名错误")?;
        if ms >= cutoff * 1000 {
            continue;
        }
        let len = fs::metadata(path).map_err(|e| e.to_string())?.len();
        if done.get(id) == Some(&len) {
            continue;
        }
        if len > MAX_BYTES as u64 {
            eprintln!("采集帧 {id} 超过 2 MiB");
            failed += 1;
            continue;
        }
        let b = fs::read(path).map_err(|e| e.to_string())?;
        if let Err(e) = valid(&b) {
            eprintln!("{id}: {e}");
            failed += 1;
            continue;
        }
        let hash = digest(&b);
        let url = base
            .join(&format!("/v1/captures/{id}"))
            .map_err(|e| e.to_string())?;
        let response = client
            .post(url)
            .header("x-libs-station", station)
            .header("content-type", "application/json")
            .bearer_auth(token)
            .body(b)
            .send()
            .await
            .map_err(|e| e.to_string())?;
        if !response.status().is_success() {
            eprintln!("光谱 {id} 回传失败 {}", response.status());
            failed += 1;
            if matches!(response.status().as_u16(), 401 | 404 | 500..=599) {
                break;
            }
            continue;
        }
        let ack: Value = response.json().await.map_err(|e| e.to_string())?;
        if ack["id"] != *id || ack["accepted"] != true || ack["sha256"] != hash {
            return Err("光谱回执不匹配".into());
        }
        done.insert(id.clone(), len);
        changed += 1;
        if changed % 32 == 0 {
            save(checkpoint, &done)?;
        }
    }
    if changed > 0 {
        save(checkpoint, &done)?;
        println!(
            "{} 归档光谱 {changed} 帧，累计 {}",
            crate::now(),
            done.len()
        )
    }
    if failed > 0 {
        return Err(format!("光谱回传未完成，失败 {failed} 项"));
    }
    Ok(())
}
pub(super) async fn run(
    root: PathBuf,
    station: String,
    checkpoint: PathBuf,
    base: reqwest::Url,
    client: reqwest::Client,
    token: String,
) {
    let mut last = 0;
    loop {
        let cutoff = window(now());
        if cutoff != last {
            match sync(&root, &station, &checkpoint, &base, &client, &token, cutoff).await {
                Ok(()) => last = cutoff,
                Err(e) => eprintln!("{} {e}", crate::now()),
            }
        }
        tokio::time::sleep(Duration::from_secs(60)).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn file_identity_and_channel_length_must_match() {
        assert_eq!(
            id_of("demo", Path::new("cap_demo_belt-1_t1700000000000")).as_deref(),
            Some("1700000000000_0")
        );
        assert_eq!(
            id_of("demo", Path::new("cap_demo_t1700000000000_shot1.json")).as_deref(),
            Some("1700000000000_1")
        );
        assert_eq!(
            id_of("demo", Path::new("cap_other_t1700000000000_shot1.json")),
            None
        );
        assert!(valid(br#"{"scan_groups":[{"channels":[{"pixels":2,"counts":[0],"wavelength_nm":[200,201]}]}]}"#).is_err());
        assert!(parse_id("../frames/123").is_none());
    }
}
