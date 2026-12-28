use super::{agent::Report, *};
use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, Path as Param, Query, Request, State},
    http::StatusCode,
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use std::collections::BTreeMap;
use std::{net::SocketAddr, path::PathBuf, sync::Arc, time::Duration};
use tokio::sync::{Mutex, Notify};

#[derive(Serialize, Deserialize)]
struct Entry {
    received: i64,
    frame: Frame,
    report: Report,
}
#[path = "watch_cases.rs"]
mod cases;
#[path = "context.rs"]
mod context;
#[path = "physics.rs"]
mod physics;
#[path = "watch_provider.rs"]
mod provider;
#[path = "reply.rs"]
mod reply;
struct Watch {
    provider: std::sync::RwLock<provider::Provider>,
    edit_provider: Mutex<()>,
    cases: Mutex<()>,
    analysis: Mutex<()>,
    cfg: Config,
    dir: PathBuf,
    station: String,
    token: String,
    viewer: String,
    latest: Mutex<Option<i64>>,
    since: i64,
    wake: Notify,
    _lock: fs::File,
}
type Shared = Arc<Watch>;
type Api = std::result::Result<Json<Value>, (StatusCode, String)>;
fn io(e: String) -> (StatusCode, String) {
    eprintln!("值守存储失败：{e}");
    (StatusCode::INTERNAL_SERVER_ERROR, "值守存储失败".into())
}
impl Watch {
    fn open(
        cfg: Config,
        dir: PathBuf,
        station: String,
        token: String,
        viewer: String,
    ) -> Result<Shared> {
        for part in ["frames", "cloud", "pending"] {
            fs::create_dir_all(dir.join(part)).map_err(|e| e.to_string())?;
        }
        let lock = super::lock_dir(&dir)?;
        let times = files(&dir.join("frames"))?;
        let since_file = dir.join("started.json");
        if !since_file.exists() {
            save(&since_file, &now())?;
        }
        let since = read(&since_file)?;
        let provider = std::sync::RwLock::new(provider::Provider::load(&dir, &cfg)?);
        Ok(Arc::new(Self {
            provider,
            edit_provider: Mutex::new(()),
            cases: Mutex::new(()),
            analysis: Mutex::new(()),
            cfg,
            dir,
            station,
            token,
            viewer,
            latest: Mutex::new(times.last().copied()),
            since,
            wake: Notify::new(),
            _lock: lock,
        }))
    }
    fn path(&self, part: &str, t: i64) -> PathBuf {
        self.dir.join(part).join(format!("{t}.json"))
    }
    fn load(&self, t: i64) -> Result<Entry> {
        read(&self.path("frames", t))
    }
    fn provider(&self) -> provider::Provider {
        self.provider
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }
    fn cloud_enabled(&self) -> bool {
        let p = self.provider();
        p.config.enabled && p.config.allow_data_send
    }
    fn automatic(&self) -> bool {
        self.cloud_enabled() && self.provider().auto
    }
    fn link(&self, latest: Option<i64>, t: i64) -> Value {
        let due = latest.map_or(window(self.since) + PERIOD, |v| v + 2 * PERIOD);
        let state = if t > due + GRACE {
            "overdue"
        } else if latest.is_none() {
            "waiting"
        } else {
            "received"
        };
        json!({"state":state,"expected_by":due,"grace_s":GRACE,"latest_start":latest,"missed":(t-due-GRACE-1).div_euclid(PERIOD).saturating_add(1).max(0)})
    }
    async fn accept(&self, f: Frame, t: i64) -> Api {
        if f.station != self.station || f.start + PERIOD > t + 30 {
            return Err((StatusCode::BAD_REQUEST, "站号不匹配或窗口尚未结束".into()));
        }
        let mut latest = self.latest.lock().await;
        let start = f.start;
        let id = f.id();
        let path = self.path("frames", start);
        let duplicate = path.exists();
        if duplicate {
            let old = self.load(start).map_err(io)?;
            if json!(old.frame) != json!(f) {
                return Err((StatusCode::CONFLICT, "同一窗口内容冲突".into()));
            }
        } else {
            let prior_path = self.path("frames", start - PERIOD);
            let prev = if prior_path.exists() {
                Some(self.load(start - PERIOD).map_err(io)?)
            } else {
                None
            };
            let report = agent::analyze(&self.cfg, &f, prev.as_ref().map(|v| &v.report));
            println!("{} 收帧 {id} {}", crate::now(), report.summary);
            // The frame and its rule verdict commit together, before acknowledging the sender.
            save(
                &path,
                &Entry {
                    received: t,
                    frame: f,
                    report,
                },
            )
            .map_err(io)?;
            *latest = Some(latest.map_or(start, |old| old.max(start)));
        }
        if latest.is_some_and(|t| t == start) {
            let e = self.load(start).map_err(io)?;
            cases::observe(self, &e.report).await.map_err(io)?;
        }
        if self.automatic()
            && !self.path("cloud", start).exists()
            && !self.path("pending", start).exists()
        {
            save(&self.path("pending", start), &json!({"next":0})).map_err(io)?;
        }
        self.wake.notify_one();
        Ok(Json(json!({"accepted":true,"id":id,"duplicate":duplicate})))
    }
}
async fn auth(State(w): State<Shared>, req: Request, next: Next) -> Response {
    let token = if matches!(req.uri().path(), "/v1/frames" | "/v1/preview" | "/v1/ipc")
        && req.method() == "POST"
    {
        &w.token
    } else {
        &w.viewer
    };
    if req
        .headers()
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        != Some(token.as_str())
    {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    next.run(req).await
}
async fn ingest(
    State(w): State<Shared>,
    headers: axum::http::HeaderMap,
    body: axum::body::Bytes,
) -> Api {
    let mime = headers
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .split(';')
        .next()
        .unwrap_or("")
        .trim();
    let format = match mime {
        "application/json" => wire::Format::Json,
        wire::MIME => wire::Format::Binary,
        wire::HEX_MIME => wire::Format::Hex,
        _ => return Err((StatusCode::UNSUPPORTED_MEDIA_TYPE, "不支持的帧类型".into())),
    };
    let f = format
        .unpack(&body)
        .map_err(|e| (StatusCode::BAD_REQUEST, e))?;
    w.accept(f, now()).await
}
#[derive(Deserialize, Default)]
struct Selection {
    start: Option<i64>,
    current: Option<u8>,
}
// A heartbeat proves neither the presence nor the validity of a device measurement.
const LIVE_AGE: u64 = 100;
fn fresh(e: &Entry, t: i64) -> bool {
    let at = e.report.latest.at;
    at <= t + 10
        && e.received <= t + 10
        && t.abs_diff(at) <= LIVE_AGE
        && t.abs_diff(e.received) <= LIVE_AGE
}
fn live_entry(w: &Watch, expected: i64) -> std::result::Result<Entry, (StatusCode, String)> {
    let e: Entry = read(&w.dir.join("current.json")).map_err(|_| {
        (
            StatusCode::SERVICE_UNAVAILABLE,
            "尚无当前设备快照".to_string(),
        )
    })?;
    if !fresh(&e, now()) {
        return Err((
            StatusCode::SERVICE_UNAVAILABLE,
            "设备快照已过期，请等待新采样".into(),
        ));
    }
    if expected != 0 && e.report.latest.at != expected {
        return Err((StatusCode::CONFLICT, "当前快照已更新，请刷新后重试".into()));
    }
    Ok(e)
}
async fn snapshot(State(w): State<Shared>, Query(sel): Query<Selection>) -> Api {
    let latest = *w.latest.lock().await;
    let selected = sel.start.or(latest);
    let mut out = json!({"station":w.station,"link":w.link(latest,now()),"cloud_enabled":w.cloud_enabled(),"auto_review":w.automatic(),"at":now()});
    if sel.current == Some(1) && sel.start.is_none() {
        out["live"] = json!(true);
        out["fresh"] = json!(false);
        if let Ok(e) = read::<Entry>(&w.dir.join("current.json")) {
            out["received"] = json!(e.received);
            out["sample_at"] = json!(e.report.latest.at);
            if fresh(&e, now()) {
                out["fresh"] = json!(true);
                out["report"] = json!(e.report);
            }
        }
        return Ok(Json(out));
    }
    if sel.start.is_none()
        && let Ok(v) = read::<Value>(&w.dir.join("ipc.json"))
    {
        out["ipc_heartbeat"] = v;
    }
    if selected.is_none()
        && let Ok(e) = read::<Entry>(&w.dir.join("preview.json"))
    {
        out["preview"] = json!(true);
        out["received"] = json!(e.received);
        out["report"] = json!(e.report);
    }
    if let Some(t) = selected {
        let e = w
            .load(t)
            .map_err(|_| (StatusCode::NOT_FOUND, "无该时段记录".into()))?;
        out["received"] = json!(e.received);
        out["report"] = json!(e.report);
        let pending = w.path("pending", t);
        if let Ok(job) = read::<Value>(&pending) {
            out["pending"] = job;
        }
        let completed = w.path("cloud", t);
        if completed.exists() {
            out["cloud"] = read(&completed).map_err(io)?;
            out["pending"] = Value::Null;
        }
    }
    Ok(Json(out))
}
async fn history(State(w): State<Shared>) -> Api {
    let times = files(&w.dir.join("frames")).map_err(io)?;
    Ok(Json(
        json!({"windows":times.iter().rev().take(336).collect::<Vec<_>>()}),
    ))
}
async fn frame(State(w): State<Shared>, Param(t): Param<i64>) -> Api {
    let entry = w
        .load(t)
        .map_err(|_| (StatusCode::NOT_FOUND, "无该时段记录".into()))?;
    Ok(Json(json!(entry.frame)))
}

#[derive(Deserialize)]
struct Inspect {
    start: Option<i64>,
    live_at: Option<i64>,
    #[serde(default)]
    question: String,
}
async fn inspect(State(w): State<Shared>, Query(sel): Query<Inspect>) -> Api {
    if let Some(at) = sel.live_at {
        let e = live_entry(&w, at)?;
        return Ok(Json(context::build(&w, &e, &sel.question).view(&e)));
    }
    let start = sel
        .start
        .or(*w.latest.lock().await)
        .ok_or((StatusCode::NOT_FOUND, "尚无正式归档".into()))?;
    let e = w
        .load(start)
        .map_err(|_| (StatusCode::NOT_FOUND, "无该时段记录".into()))?;
    Ok(Json(context::build(&w, &e, &sel.question).view(&e)))
}
async fn model(w: &Watch, e: &Entry, q: &str, mut ctx: context::Context) -> Result<Value> {
    let provider = w.provider();
    let key = provider.ready(w)?;
    let rows = ctx.rows;
    let prompt = if e.report.id.contains(":live:") {
        format!(
            "按标注的当前采样时刻分析仪器。旧归档仅作背景；缺项说未知。区分值守服务、巡检任务、来料、到位、出光与采集。{q}"
        )
    } else {
        format!("仅分析指定半小时的观测，不能当作实时状态。{q}")
    };
    let (mut paragraphs, dropped, rankings) =
        crate::s2::ask(&provider.config, &key, &prompt, &rows).await?;
    let mut conflicts = Vec::new();
    paragraphs.retain(|p| {
        if let Some(reason) = physics::conflict(&p.text, &p.cites, e) {
            conflicts.push(reason);
            false
        } else {
            true
        }
    });
    if paragraphs.is_empty() {
        if !conflicts.is_empty() {
            return Err(format!("模型结论未通过核对：{}", conflicts.join("；")));
        }
        return Err("云端没有通过证据校验的段落".into());
    }
    context::rerank(&mut ctx.groups, &rankings);
    let sources: BTreeMap<_, _> = rows
        .into_iter()
        .filter(|(id, _)| paragraphs.iter().any(|p| p.cites.contains(id)))
        .collect();
    Ok(
        json!({"frame_id":e.report.id,"at":now(),"style":"brief-v1","model":provider.config.model,"investigations":ctx.groups,"paragraphs":paragraphs,"sources":sources,"rejected":dropped.len()+conflicts.len(),"conflicts":conflicts}),
    )
}
#[derive(Deserialize)]
struct Ask {
    start: Option<i64>,
    live_at: Option<i64>,
    question: String,
    #[serde(default)]
    previous_questions: Vec<String>,
    #[serde(default)]
    previous_answers: Vec<String>,
    #[serde(default)]
    evidence_ids: Vec<String>,
}
async fn ask(State(w): State<Shared>, Json(q): Json<Ask>) -> Api {
    if q.evidence_ids.len() > 10
        || q.evidence_ids.iter().any(|id| id.len() > 100)
        || q.question.trim().is_empty()
        || q.question.len() > 3000
        || q.previous_answers.len() > 4
        || q.previous_answers.iter().any(|x| x.len() > 6000)
        || q.previous_questions.len() > 4
        || q.previous_questions.iter().any(|x| x.len() > 3000)
    {
        return Err((StatusCode::BAD_REQUEST, "问题或上下文长度不正确".into()));
    }
    let latest = *w.latest.lock().await;
    let e = if let Some(start) = q.start {
        if q.live_at.is_some() {
            return Err((StatusCode::BAD_REQUEST, "不能同时选择历史与当前快照".into()));
        }
        w.load(start)
            .map_err(|_| (StatusCode::NOT_FOUND, "无该时段记录".into()))?
    } else {
        live_entry(&w, q.live_at.unwrap_or_default())?
    };
    if e.report.id.contains(":live:")
        && let Some(mut answer) = reply::live_status(&e, &q)
    {
        answer["link"] = w.link(latest, now());
        return Ok(Json(answer));
    }
    let kind = reply::Question::parse(&q);
    let link = w.link(latest, now());
    if let Some(mut answer) = reply::reading(&e, &q, &kind) {
        answer["link"] = link;
        return Ok(Json(answer));
    }
    let search = if kind.followup && q.question.chars().count() < 18 {
        format!(
            "{} {}",
            q.previous_questions.last().map_or("", String::as_str),
            q.question
        )
    } else {
        q.question.clone()
    };
    let mut ctx = context::build(&w, &e, &search);
    for id in &q.evidence_ids {
        if ctx.rows.iter().any(|(k, _)| k == id) {
            continue;
        }
        if let Some(text) = context::lookup_fault(id) {
            ctx.rows.push((id.clone(), text));
        } else {
            return Err((StatusCode::BAD_REQUEST, "所选资料不属于该观测时段".into()));
        }
    }
    if !kind.overview
        && let Some(check) = physics::assess(&e, &search)
        && q.evidence_ids.iter().all(|id| check.cites.contains(id))
    {
        let mut answer = physics::render(check, &e, &ctx, kind.explicit_ranks, kind.detailed);
        answer["link"] = link;
        return Ok(Json(answer));
    }
    kind.scope(&mut ctx, &q);
    if let Some(check) = physics::assess(&e, &search) {
        ctx.rows
            .push(("constraint:measurement".into(), json!(check).to_string()));
    }
    let mut context = format!("交互问答。{}", kind.instructions());
    if kind.followup {
        let history:Vec<_>=q.previous_questions.iter().enumerate().map(|(i,question)|json!({"question":question,"answer":q.previous_answers.get(i).map(|s|s.chars().take(280).collect::<String>())})).collect();
        context.push_str(&format!(
            "同一时段的对话仅用于理解指代：{}。",
            json!(history)
        ));
    }
    if !q.evidence_ids.is_empty() {
        context.push_str(&format!(
            "优先参考选中资料 {}，无需逐条介绍。",
            json!(q.evidence_ids)
        ));
    }
    context.push_str(&format!("本次提问：{}", q.question));
    ctx.rows.push((
        "link".into(),
        format!("当前回传状态，仅描述网络，不属于历史测量：{link}"),
    ));
    let related = ctx.related.clone();
    let groups = ctx.groups.clone();
    let mut answer = match model(&w, &e, &context, ctx).await {
        Ok(v) => v,
        Err(error) => {
            json!({"frame_id":e.report.id,"fallback":true,"related":related,"investigations":groups,"reason":error,"summary":e.report.summary,"issues":e.report.issues,"link":link})
        }
    };
    answer["show_checks"] = json!(kind.explicit_ranks);
    answer["link"] = link;
    answer["detailed"] = json!(kind.detailed);
    Ok(Json(answer))
}
const REVIEW: &str = "值守巡检。正文只写一段，最多两句。先写仍在发生的故障或联锁，再交代重要变化。已恢复的读取失败只写时间、影响和已恢复，不要列正常设备、快照数量、错误原文或无关的排除项。无新光谱时用‘强度待复核’表示遗留缺数。无异常用一句话。候选位置只放在结构化排序中。";
async fn analyze_frame(State(w): State<Shared>, Json(sel): Json<Selection>) -> Api {
    let t = sel
        .start
        .ok_or((StatusCode::BAD_REQUEST, "需要时段起点".into()))?;
    let _single = w.analysis.lock().await;
    let e = w
        .load(t)
        .map_err(|_| (StatusCode::NOT_FOUND, "没有这一帧".into()))?;
    let result = model(&w, &e, REVIEW, context::build(&w, &e, ""))
        .await
        .map_err(|e| (StatusCode::BAD_GATEWAY, e))?;
    save(&w.path("cloud", t), &result).map_err(io)?;
    Ok(Json(result))
}
async fn review(w: &Watch) -> Result<()> {
    if !w.automatic() {
        return Ok(());
    }
    let times = files(&w.dir.join("pending"))?;
    for t in times.into_iter().rev() {
        if !w.automatic() {
            break;
        }
        let _single = w.analysis.lock().await;
        let file = w.path("pending", t);
        if w.path("cloud", t).exists() {
            fs::remove_file(file).map_err(|e| e.to_string())?;
            continue;
        }
        let job: Value = read(&file)?;
        if job["next"].as_i64().unwrap_or(0) > now() {
            continue;
        }
        let entry = w.load(t)?;
        match model(w, &entry, REVIEW, context::build(w, &entry, "")).await {
            Ok(result) => {
                save(&w.path("cloud", t), &result)?;
                fs::remove_file(file).map_err(|e| e.to_string())?;
            }
            Err(error) => {
                save(&file, &json!({"next":now()+300,"error":error}))?;
                break;
            }
        }
    }
    Ok(())
}
async fn worker(w: Shared) {
    loop {
        if let Err(e) = review(&w).await {
            eprintln!("云端值守：{e}")
        }
        tokio::select! {_=w.wake.notified()=>{},_=tokio::time::sleep(Duration::from_secs(60))=>{}}
    }
}
async fn heartbeat(w: Shared) {
    let mut last = Value::Null;
    loop {
        let link = w.link(*w.latest.lock().await, now());
        if last != link {
            println!("{} 回传状态 {}", crate::now(), link);
            match save(&w.dir.join("link.json"), &json!({"at":now(),"link":link})) {
                Ok(()) => last = link,
                Err(e) => eprintln!("{e}"),
            }
        }
        tokio::time::sleep(Duration::from_secs(15)).await;
    }
}
async fn packet(
    State(w): State<Shared>,
    Param(t): Param<i64>,
) -> std::result::Result<Response, (StatusCode, String)> {
    let entry = w
        .load(t)
        .map_err(|_| (StatusCode::NOT_FOUND, "无该时段记录".into()))?;
    let raw = wire::encode(&entry.frame).map_err(io)?;
    Ok(([(axum::http::header::CONTENT_TYPE, wire::MIME)], raw).into_response())
}
async fn preview(State(w): State<Shared>, body: axum::body::Bytes) -> Api {
    let f = wire::decode(&body).map_err(|e| (StatusCode::BAD_REQUEST, e))?;
    let t = now();
    if f.station != w.station || f.samples.len() != 1 || (f.samples[0].at - t).abs() > 180 {
        return Err((StatusCode::BAD_REQUEST, "预览帧时间或站号无效".into()));
    }
    let id = f.id();
    let _lock = w.latest.lock().await;
    save(
        &w.dir.join("preview.json"),
        &Entry {
            received: t,
            report: agent::analyze(&w.cfg, &f, None),
            frame: f,
        },
    )
    .map_err(io)?;
    Ok(Json(json!({"id":id,"preview":true})))
}
async fn host_heartbeat(State(w): State<Shared>, Json(m): Json<Value>) -> Api {
    let t = now();
    let at = m["at"].as_i64().unwrap_or(0);
    if m["station"] != w.station
        || at.abs_diff(t) > 180
        || !m["ipc"]["businessd_reachable"].is_boolean()
    {
        return Err((StatusCode::BAD_REQUEST, "无效 IPC 心跳".into()));
    }
    let _lock = w.latest.lock().await;
    let file = w.dir.join("ipc.json");
    if !read::<Value>(&file).is_ok_and(|v| v["at"].as_i64().unwrap_or_default() >= at) {
        let current = w.dir.join("current.json");
        if let Some(raw) = m.get("sample") {
            let sample: Sample = serde_json::from_value(raw.clone())
                .map_err(|_| (StatusCode::BAD_REQUEST, "当前快照格式错误".to_string()))?;
            if sample.at != at
                || sample.diagnostics["ipc"]["businessd_reachable"]
                    != m["ipc"]["businessd_reachable"]
            {
                return Err((StatusCode::BAD_REQUEST, "快照与心跳不一致".into()));
            }
            let mut f = Frame {
                schema: SCHEMA.into(),
                station: w.station.clone(),
                start: window(at),
                samples: vec![sample],
            };
            f.validate().map_err(|e| (StatusCode::BAD_REQUEST, e))?;
            // Keep only contiguous observations in the current, unarchived half-hour. No carry-forward of values.
            if let Ok(prev) = read::<Entry>(&current)
                && prev.frame.start == f.start
                && prev.report.latest.at / 60 + 1 == at / 60
            {
                let mut samples = prev.frame.samples;
                samples.append(&mut f.samples);
                f.samples = samples;
            }
            let report = agent::current(&w.cfg, &f);
            save(
                &current,
                &Entry {
                    received: t,
                    frame: f,
                    report,
                },
            )
            .map_err(io)?;
        } else if current.exists() {
            fs::remove_file(current).map_err(|e| io(e.to_string()))?;
        }
        save(&file, &json!({"at":at,"received":t,"ipc":m["ipc"]})).map_err(io)?;
    }
    Ok(Json(json!({"accepted":true,"at":at})))
}
async fn host_state(State(w): State<Shared>) -> Api {
    let v = read::<Value>(&w.dir.join("ipc.json")).unwrap_or_default();
    let t = now();
    let fresh = v["received"]
        .as_i64()
        .is_some_and(|stamp| stamp.abs_diff(t) <= 150)
        && v["at"]
            .as_i64()
            .is_some_and(|stamp| stamp.abs_diff(t) <= 150);
    let mut alert = if fresh {
        context::live_weak(&v["ipc"]["intensity"])
    } else {
        Value::Null
    };
    if alert.is_object() {
        alert["at"] = v["at"].clone();
    }
    Ok(Json(
        json!({"station":w.station,"received":v["received"],"at":v["at"],"fresh":fresh,"ipc":v["ipc"],"alert":alert}),
    ))
}
async fn local_only(req: Request, next: Next) -> Response {
    let h = req.headers();
    if h.get("host").and_then(|v| v.to_str().ok()) != Some("127.0.0.1:8792")
        || h.get("x-libs-monitor").and_then(|v| v.to_str().ok()) != Some("local")
        || h.get("origin")
            .is_some_and(|o| o != "http://127.0.0.1:8792")
    {
        return StatusCode::FORBIDDEN.into_response();
    }
    next.run(req).await
}
// Static workspace assets are loopback-only. All data still requires the existing local header.
async fn workspace(req: Request) -> Response {
    if req.headers().get("host").and_then(|h| h.to_str().ok()) != Some("127.0.0.1:8792") {
        return StatusCode::FORBIDDEN.into_response();
    }
    let (name, mime) = match req.uri().path() {
        "/" => ("index.html", "text/html; charset=utf-8"),
        "/main.js" => ("main.js", "text/javascript; charset=utf-8"),
        "/evidence.js" => ("evidence.js", "text/javascript; charset=utf-8"),
        "/fault-map.js" => ("fault-map.js", "text/javascript; charset=utf-8"),
        "/style.css" => ("style.css", "text/css; charset=utf-8"),
        _ => return StatusCode::NOT_FOUND.into_response(),
    };
    let bytes = env::current_exe()
        .ok()
        .and_then(|p| fs::read(p.parent()?.join("workspace").join(name)).ok());
    let Some(body) = bytes else {
        return (StatusCode::SERVICE_UNAVAILABLE, "未安装仪器智能体前端").into_response();
    };
    ([("content-type",mime),("cache-control","no-store"),("x-content-type-options","nosniff"),("content-security-policy","default-src 'self'; img-src 'self' data:; object-src 'none'; base-uri 'none'; frame-ancestors 'none'")],body).into_response()
}
fn views() -> Router<Shared> {
    Router::new()
        .route("/v1/packets/{start}", get(packet))
        .route("/v1/frames/{start}", get(frame))
        .route("/v1/history", get(history))
        .route("/v1/status", get(snapshot))
        .route("/v1/context", get(inspect))
        .route("/v1/knowledge", get(context::library))
        .route("/v1/ipc", get(host_state))
        .route("/v1/ask", post(ask))
        .route("/v1/analysis", post(analyze_frame))
        .route("/v1/cases", get(cases::list))
}
fn routes(w: Shared) -> Router {
    views()
        .route("/v1/frames", post(ingest))
        .route("/v1/preview", post(preview))
        .route("/v1/ipc", post(host_heartbeat))
        .layer(DefaultBodyLimit::max(MAX_BYTES))
        .route_layer(middleware::from_fn_with_state(w.clone(), auth))
        .with_state(w)
}
pub(super) async fn serve(cfg: Config, dir: PathBuf, station: String, token: String) -> Result<()> {
    let viewer = required("LIBS_DX_VIEW_TOKEN")?;
    if viewer == token || viewer.len() < 24 || !viewer.bytes().all(|b| b.is_ascii_graphic()) {
        return Err("值守台和回传端需分别设置不同令牌，至少 24 个可见 ASCII 字符".into());
    }
    let addr: SocketAddr = env::var("LIBS_DX_LISTEN")
        .unwrap_or_else(|_| "127.0.0.1:8791".into())
        .parse()
        .map_err(|_| "无效监听地址")?;
    if !private_ip(addr.ip()) {
        return Err("绑定本机或 Tailscale 接口，其他网络由 HTTPS 反代接入".into());
    }
    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .map_err(|e| e.to_string())?;
    let w = Watch::open(cfg, dir, station, token, viewer)?;
    println!(
        "{} 服务器值守台 http://{addr}，云端复核：{}",
        w.station,
        w.cloud_enabled()
    );
    if env::var("LIBS_DX_LOCAL_UI").as_deref() == Ok("127.0.0.1:8792") {
        let local = tokio::net::TcpListener::bind("127.0.0.1:8792")
            .await
            .map_err(|e| e.to_string())?;
        let desktop = views()
            .route("/v1/cases", post(cases::update))
            .route(
                "/v1/model-provider",
                get(provider::settings).post(provider::edit),
            )
            .route(
                "/v1/openapi.json",
                get(|| async {
                    (
                        [(axum::http::header::CONTENT_TYPE, "application/json")],
                        include_str!("../../docs/ldx2/openapi.json"),
                    )
                }),
            )
            .route_layer(middleware::from_fn(local_only))
            .route("/", get(workspace))
            .route("/main.js", get(workspace))
            .route("/evidence.js", get(workspace))
            .route("/fault-map.js", get(workspace))
            .route("/style.css", get(workspace))
            .with_state(w.clone());
        tokio::spawn(async move {
            if let Err(e) = axum::serve(local, desktop).await {
                eprintln!("本地监控界面：{e}")
            }
        });
    }
    tokio::spawn(heartbeat(w.clone()));
    tokio::spawn(worker(w.clone()));
    axum::serve(listener, routes(w))
        .await
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stale_measurement_cannot_become_live_just_by_arriving_late() {
        let f = super::super::tests::clean();
        let cfg = Config::load(Path::new("config/libs-dx.toml")).unwrap();
        let report = agent::current(&cfg, &f);
        let now = report.latest.at;
        let mut e = Entry {
            received: now,
            report,
            frame: f,
        };
        assert!(fresh(&e, now + 100));
        assert!(!fresh(&e, now + 101));
        e.received = now + 125;
        assert!(!fresh(&e, now + 125));
    }
    #[test]
    fn missing_windows_are_station_silence_not_machine_failure() {
        let t = 1_800_000_000;
        let cfg = Config::load(Path::new("config/libs-dx.toml")).unwrap();
        let dir = env::temp_dir().join(format!("dx-link-{}", std::process::id()));
        let w = Watch::open(
            cfg,
            dir.clone(),
            "test".into(),
            "send".into(),
            "read".into(),
        )
        .unwrap();
        assert_eq!(
            w.link(None, window(w.since) + PERIOD + GRACE + 1)["state"],
            "overdue"
        );
        assert_eq!(w.link(Some(t), t + 2 * PERIOD + GRACE)["state"], "received");
        let lost = w.link(Some(t), t + 3 * PERIOD + GRACE + 1);
        assert_eq!(lost["state"], "overdue");
        assert_eq!(lost["missed"], 2);
        drop(w);
        fs::remove_dir_all(dir).unwrap();
    }
}

#[cfg(test)]
mod workspace_tests {
    use super::super::tests::clean;
    use super::*;
    use axum::body::Body;
    use tower::ServiceExt;
    #[tokio::test]
    async fn review_and_close_persist_across_frames() {
        let root = env::temp_dir().join(format!("libs-monitor-cases-{}", std::process::id()));
        let mut cfg = Config::load(Path::new("config/libs-dx.toml")).unwrap();
        cfg.devices.spectrometers.expected.clear();
        let open = || {
            Watch::open(
                cfg.clone(),
                root.clone(),
                "demo".into(),
                "sender".into(),
                "viewer".into(),
            )
            .unwrap()
        };
        let w = open();
        let mut f = clean();
        let t = f.start;
        f.samples[29].diagnostics["laser"]["overtemperature"] = json!(true);
        let _ = w.accept(f.clone(), t + PERIOD).await.unwrap();
        let _ = w.accept(f, t + PERIOD).await.unwrap();
        let items = cases::read_all(&w).unwrap();
        assert_eq!(items.len(), 1);
        let id = items[0]["id"].clone();
        let mut recovered = clean();
        recovered.start += PERIOD;
        for s in &mut recovered.samples {
            s.at += PERIOD;
        }
        let _ = w.accept(recovered, t + 2 * PERIOD).await.unwrap();
        assert_eq!(cases::read_all(&w).unwrap()[0]["state"], "recovered");
        for action in ["note", "close"] {
            let op =
                serde_json::from_value(json!({"id":id,"action":action,"note":"现场复核"})).unwrap();
            let _ = cases::update(State(w.clone()), Json(op)).await.unwrap();
        }
        drop(w);
        let restored = open();
        let items = cases::read_all(&restored).unwrap();
        assert_eq!(items[0]["state"], "closed");
        assert_eq!(items[0]["updates"].as_array().unwrap().len(), 2);
        let local = views()
            .route(
                "/v1/model-provider",
                get(provider::settings).post(provider::edit),
            )
            .route_layer(middleware::from_fn(local_only))
            .with_state(restored.clone());
        for (host, expected) in [("localhost:6000", 403), ("127.0.0.1:8792", 200)] {
            let req = Request::builder()
                .uri("/v1/model-provider")
                .header("host", host)
                .header("x-libs-monitor", "local")
                .body(Body::empty())
                .unwrap();
            let response = local.clone().oneshot(req).await.unwrap();
            assert_eq!(response.status().as_u16(), expected);
        }
        drop(local);
        drop(restored);
        fs::remove_dir_all(root).unwrap();
    }
}
