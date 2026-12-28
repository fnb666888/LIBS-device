use super::*;
use std::{path::PathBuf, time::Duration};
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufReader};

// Cached businessd queries only. No raw command string comes from the receiver.
const QUERIES: [(&str, &str); 5] = [
    ("status", ""),
    ("device_diagnostics", "read"),
    ("measurement_status", ""),
    ("spectrum_stream", "status"),
    ("param_get", ""),
];
async fn query(
    stream: impl AsyncRead + AsyncWrite + Unpin,
    command: &str,
    action: &str,
) -> Result<Value> {
    let mut stream = stream;
    let args = if action.is_empty() {
        json!({})
    } else {
        json!({"action":action})
    };
    let line = format!("{}\n", json!({"command":command,"args":args}));
    stream
        .write_all(line.as_bytes())
        .await
        .map_err(|e| e.to_string())?;
    let mut bytes = Vec::new();
    BufReader::new(stream.take(1024 * 1024))
        .read_until(b'\n', &mut bytes)
        .await
        .map_err(|e| e.to_string())?;
    if bytes.last() != Some(&b'\n') {
        return Err("响应不完整".into());
    }
    let v: Value = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    if v["ok"] != true || !v["payload"].is_object() {
        return Err(v["error_code"]
            .as_str()
            .unwrap_or("无有效 payload")
            .to_owned());
    }
    Ok(v["payload"].clone())
}
// Windows can report ERROR_PIPE_BUSY between businessd accepting a client and
// posting its next pipe instance. Only retry opening that same pipe, never a sent query.
#[cfg(any(windows, test))]
async fn retry_busy<T>(
    mut result: std::io::Result<T>,
    mut reopen: impl FnMut() -> std::io::Result<T>,
) -> std::io::Result<T> {
    const ERROR_PIPE_BUSY: i32 = 231;
    for delay in [10, 20, 40, 80, 150, 250] {
        if !matches!(&result, Err(e) if e.raw_os_error() == Some(ERROR_PIPE_BUSY)) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(delay)).await;
        result = reopen();
        if result.is_ok() {
            println!("{} 业务管道短时忙 (231)，本次连接已恢复", crate::now());
        }
    }
    result
}
#[cfg(windows)]
async fn connect() -> std::io::Result<tokio::net::windows::named_pipe::NamedPipeClient> {
    use tokio::net::windows::named_pipe::ClientOptions;
    let client = ClientOptions::new();
    let configured = env::var("LIBS_BUSINESSD_PIPE").ok();
    let mut pipe = configured.as_deref().unwrap_or(r"\\.\pipe\libs-production");
    if !pipe.starts_with(r"\\.\pipe\") {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "需要本机业务管道路径",
        ));
    }
    // Only an initially absent, unconfigured production pipe permits the legacy fallback.
    let mut first = client.open(pipe);
    if configured.is_none() && matches!(&first, Err(e) if e.kind() == std::io::ErrorKind::NotFound)
    {
        pipe = r"\\.\pipe\libs-businessd";
        first = client.open(pipe);
    }
    retry_busy(first, || client.open(pipe)).await
}
// Local Unix socket for integration testing / a compatible businessd bridge.
#[cfg(unix)]
async fn connect() -> std::io::Result<tokio::net::UnixStream> {
    tokio::net::UnixStream::connect(env::var("LIBS_DX_SOCKET").unwrap_or_default()).await
}
fn select(v: &Value, keys: &[&str]) -> Value {
    if !v.is_object() {
        return Value::Null;
    }
    Value::Object(
        keys.iter()
            .filter_map(|k| v.get(k).map(|v| (k.to_string(), v.clone())))
            .collect(),
    )
}
async fn collect(at: i64) -> Sample {
    let mut data = [const { Value::Null }; 5];
    let mut errors = vec![];
    for (i, (cmd, act)) in QUERIES.into_iter().enumerate() {
        let result = tokio::time::timeout(Duration::from_secs(4), async {
            let pipe = connect().await.map_err(|e| e.to_string())?;
            query(pipe, cmd, act).await
        })
        .await
        .unwrap_or_else(|_| Err("timeout".into()));
        match result {
            Ok(payload) => data[i] = payload,
            Err(e) => {
                errors.push(format!("{cmd}: {e}"));
                if i == 0 {
                    break;
                }
            }
        }
    }
    let [status, diagnostics, measurement, stream, settings] = data;
    let mut status = select(
        &status,
        &[
            "running",
            "gate",
            "health",
            "indicator",
            "laser_running",
            "stop_confirmation",
            "stop_error",
            "prediction",
            "inspection",
            "log_records",
            "wall_clock_ms",
        ],
    );
    if let Some(state) = status.get_mut("inspection") {
        *state = select(
            state,
            &[
                "active",
                "phase",
                "position_state",
                "position",
                "from_belt",
                "target",
                "feed_mask",
                "round",
                "visit",
                "frames",
                "failed",
                "acquired_ms",
                "remaining_ms",
                "round_ms",
                "dwell_ms",
                "setup_missing",
            ],
        );
    }
    if let Some(p) = status.get_mut("prediction") {
        *p = select(
            p,
            &[
                "available",
                "enabled",
                "branch",
                "state",
                "error_code",
                "processing",
                "completed",
                "ineligible",
                "failed",
                "skipped_frames",
            ],
        );
    }
    let ports = crate::hw::serial::ports();
    let host = ipc::collect(status["running"] == true, &ports).await;
    let mut readings = select(
        &diagnostics,
        &[
            "laser",
            "motor",
            "rangefinder",
            "spectrometer_channels",
            "air_conditioner",
        ],
    );
    readings["ipc"] = host;
    Sample {
        at,
        ports,
        status,
        diagnostics: readings,
        measurement,
        stream: select(
            &stream,
            &[
                "frame_index",
                "subscribers",
                "delivered_frames",
                "dropped_frames",
                "stream_session",
            ],
        ),
        settings: select(&settings, &["groups", "readiness"]),
        errors,
    }
}
fn append(dir: &Path, station: &str, s: Sample) -> Result<()> {
    let start = window(s.at);
    let path = dir.join(format!("{start}.json"));
    let mut frame = if path.exists() {
        read::<Frame>(&path)?
    } else {
        Frame {
            schema: SCHEMA.into(),
            station: station.into(),
            start,
            samples: vec![],
        }
    };
    if frame
        .samples
        .last()
        .is_some_and(|old| old.at / 60 >= s.at / 60)
    {
        return Ok(());
    }
    frame.samples.push(s);
    frame.validate()?;
    save(&path, &frame)
}
fn endpoint(base: &str) -> Result<reqwest::Url> {
    let url = reqwest::Url::parse(base).map_err(|e| e.to_string())?;
    if !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
        || url.path() != "/"
    {
        return Err("只需要服务器根地址".into());
    }
    if !(url.scheme() == "https"
        || (url.scheme() == "http"
            && url
                .host_str()
                .is_some_and(|h| h.trim_matches(['[', ']']).parse().is_ok_and(private_ip))))
    {
        return Err("需使用 HTTPS，或回环 / Tailscale 地址".into());
    }
    url.join("v1/frames").map_err(|e| e.to_string())
}
async fn flush(
    dir: &Path,
    url: &reqwest::Url,
    token: &str,
    client: &reqwest::Client,
    cutoff: i64,
    format: wire::Format,
) -> Result<()> {
    for t in files(dir)?.into_iter().filter(|t| *t < cutoff).take(12) {
        let p = dir.join(format!("{t}.json"));
        let f: Frame = read(&p)?;
        let body = format.pack(&f)?;
        let ack: Value = client
            .post(url.clone())
            .bearer_auth(token)
            .header("Content-Type", format.mime())
            .body(body)
            .send()
            .await
            .and_then(|r| r.error_for_status())
            .map_err(|e| e.to_string())?
            .json()
            .await
            .map_err(|e| e.to_string())?;
        if ack["accepted"] != true || ack["id"] != f.id() {
            return Err("服务器未确认此帧".into());
        }
        fs::remove_file(p).map_err(|e| e.to_string())?;
        println!(
            "{} 已确认 {}，{} 个样本",
            crate::now(),
            f.id(),
            f.samples.len()
        );
    }
    Ok(())
}
pub(super) async fn run(dir: PathBuf, station: String, token: String) -> Result<()> {
    #[cfg(unix)]
    required("LIBS_DX_SOCKET")?;
    let format = wire::Format::parse(&env::var("LIBS_DX_WIRE").unwrap_or_else(|_| "json".into()))?;
    let url = endpoint(&required("LIBS_DX_SERVER")?)?;
    let dir = dir.join("outbox");
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let _lock = super::lock_dir(&dir)?;
    let client = reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(12))
        .build()
        .map_err(|e| e.to_string())?;
    let spectra = env::var_os("LIBS_DX_CAPTURES").map(PathBuf::from);
    let checkpoint = dir.with_file_name("intensity.json");
    let preview_url = url.join("/v1/preview").map_err(|e| e.to_string())?;
    let preview_client = client.clone();
    let preview_token = token.clone();
    let ipc_url = url.join("/v1/ipc").map_err(|e| e.to_string())?;
    let mut send_preview = true;
    let queue = dir.clone();
    let (tx, mut rx) = tokio::sync::watch::channel(window(now()));
    let uploader = tokio::spawn(async move {
        loop {
            let cutoff = *rx.borrow_and_update();
            if let Err(e) = flush(&queue, &url, &token, &client, cutoff, format).await {
                eprintln!("{} 发送失败，保留待传帧：{e}", crate::now())
            }
            if rx.changed().await.is_err() {
                break;
            }
        }
    });
    println!(
        "{station} 每分钟取业务缓存，整点、半点发送。队列 {}",
        dir.display()
    );
    loop {
        let at = now();
        if uploader.is_finished() {
            return Err("发送线程已退出".into());
        }
        tx.send_replace(window(at));
        let mut sample = collect(at).await;
        if let Some(root) = spectra.clone() {
            let (st, path, snapshot) = (station.clone(), checkpoint.clone(), sample.clone());
            let summary =
                tokio::task::spawn_blocking(move || captures::scan(&root, &st, &path, &snapshot))
                    .await
                    .map_err(|e| e.to_string())
                    .and_then(|r| r)
                    .unwrap_or_else(|err| {
                        eprintln!("本地强度分析失败：{err}");
                        json!({"state":"unavailable"})
                    });
            sample.diagnostics["intensity"] = summary;
        }
        if !sample.errors.is_empty() {
            eprintln!("{} {:?}", crate::now(), sample.errors)
        }
        append(&dir, &station, sample.clone())?;
        if env::var("LIBS_DX_IPC_HEARTBEAT").as_deref() == Ok("1") {
            let mut host = sample.diagnostics["ipc"].clone();
            if let Some(i) = sample.diagnostics.get("intensity") {
                host["intensity"] = i.clone();
            }
            // Distinct from the half-hour outbox: one read-only sample, no raw spectra or setpoints.
            let mut current = sample.clone();
            current.settings = select(&sample.settings, &["readiness"]);
            let msg = json!({"station":station,"at":at,"ipc":host,"sample":current});
            let client = preview_client.clone();
            let url = ipc_url.clone();
            let key = preview_token.clone();
            tokio::spawn(async move {
                if let Err(e) = client
                    .post(url)
                    .bearer_auth(key)
                    .json(&msg)
                    .send()
                    .await
                    .and_then(|r| r.error_for_status())
                {
                    eprintln!("IPC 心跳发送失败：{e}")
                }
            });
        }
        if send_preview {
            let f = Frame {
                schema: SCHEMA.into(),
                station: station.clone(),
                start: window(at),
                samples: vec![sample],
            };
            if let Ok(packet) = wire::encode(&f) {
                match preview_client
                    .post(preview_url.clone())
                    .header("Content-Type", wire::MIME)
                    .bearer_auth(&preview_token)
                    .body(packet)
                    .send()
                    .await
                {
                    Ok(r) if r.status().is_success() || r.status() == 404 => send_preview = false,
                    _ => eprintln!("首帧预览未确认，正式归档仍按半小时发送"),
                }
            }
        }
        tokio::time::sleep(Duration::from_secs(
            ((at / 60 + 1) * 60 - now()).max(1) as u64
        ))
        .await;
    }
}

#[cfg(test)]
mod tests {
    use super::retry_busy;
    use std::io::{Error, ErrorKind};

    #[tokio::test]
    async fn busy_open_recovers_without_retrying_other_errors() {
        let busy = || Error::from_raw_os_error(231);
        let mut responses = [Err(busy()), Ok(42)].into_iter();
        let opened = retry_busy(Err(busy()), || responses.next().unwrap()).await;
        assert_eq!(opened.unwrap(), 42);
        for kind in [ErrorKind::NotFound, ErrorKind::PermissionDenied] {
            let result = retry_busy::<()>(Err(kind.into()), || panic!("not busy")).await;
            assert_eq!(result.unwrap_err().kind(), kind);
        }
    }

    #[tokio::test]
    async fn persistent_busy_returns_the_original_error_code() {
        let busy = || Err::<(), _>(Error::from_raw_os_error(231));
        let result =
            tokio::time::timeout(std::time::Duration::from_secs(2), retry_busy(busy(), busy))
                .await
                .expect("busy open must finish within the query budget");
        assert_eq!(result.unwrap_err().raw_os_error(), Some(231));
    }
}
