//! Investigations retain their opening evidence even if a later window is healthy.
use super::*;
#[derive(Deserialize)]
pub(super) struct Update {
    action: String,
    #[serde(default)]
    id: String,
    #[serde(default)]
    note: String,
    #[serde(default)]
    start: i64,
}
pub(super) fn read_all(w: &Watch) -> Result<Vec<Value>> {
    let p = w.dir.join("cases.json");
    if p.exists() { read(&p) } else { Ok(Vec::new()) }
}
pub(super) async fn list(State(w): State<Shared>) -> Api {
    let _guard = w.cases.lock().await;
    Ok(Json(
        json!({"items":read_all(&w).map_err(io)?.into_iter().rev().collect::<Vec<_>>()}),
    ))
}
fn create(all: &mut Vec<Value>, frame: &Report, title: &str, source: &str) -> Value {
    let id = format!("DX-{:04}", all.len() + 1);
    let case = json!({"id":id,"title":title,"source":source,"start":frame.start,"frame_id":frame.id,"opened":now(),"state":"open","updates":[],"evidence":frame.issues,"last_start":frame.start});
    all.push(case.clone());
    case
}
pub(super) async fn update(State(w): State<Shared>, Json(op): Json<Update>) -> Api {
    let text = op.note.trim();
    if text.is_empty() || text.len() > 3000 {
        return Err((
            StatusCode::BAD_REQUEST,
            "请填写调查问题、检查结果或关闭说明".into(),
        ));
    }
    let _guard = w.cases.lock().await;
    let mut all = read_all(&w).map_err(io)?;
    let updated = if op.action == "open" {
        let entry = w
            .load(op.start)
            .map_err(|_| (StatusCode::NOT_FOUND, "找不到所选帧".into()))?;
        create(&mut all, &entry.report, text, "manual")
    } else {
        let case = all
            .iter_mut()
            .find(|c| c["id"] == op.id)
            .ok_or((StatusCode::NOT_FOUND, "无该工单".into()))?;
        if case["state"] == "closed" {
            return Err((StatusCode::CONFLICT, "工单已经关闭".into()));
        }
        match op.action.as_str() {
            "close" => case["state"] = json!("closed"),
            "note" => case["state"] = json!("review"),
            _ => return Err((StatusCode::BAD_REQUEST, "未知工单操作".into())),
        }
        case["updates"]
            .as_array_mut()
            .ok_or_else(|| io("工单记录格式错误".into()))?
            .push(json!({"at":now(),"action":op.action,"note":text}));
        case.clone()
    };
    save(&w.dir.join("cases.json"), &all).map_err(io)?;
    Ok(Json(updated))
}
pub(super) async fn observe(w: &Watch, report: &Report) -> Result<()> {
    let _guard = w.cases.lock().await;
    let mut all = read_all(w)?;
    let mut changed = false;
    for (rule, i) in &report.issues {
        let observed = json!(i);
        if observed["confirmed"] != true || observed["kind"] == "unknown" {
            continue;
        }
        if let Some(ticket) = all
            .iter_mut()
            .find(|r| r["source"] == *rule && r["state"] != "closed")
        {
            if ticket["last_start"].as_i64().unwrap_or_default() >= report.start {
                continue;
            }
            ticket["last_start"] = json!(report.start);
            ticket["latest_evidence"] = observed.clone();
            if observed["recovered"] == true {
                ticket["state"] = json!("recovered")
            } else if ticket["state"] == "recovered" {
                ticket["state"] = json!("open")
            }
        } else if observed["recovered"] != true
            && !all.iter().any(|r| {
                r["source"] == *rule && r["last_start"].as_i64().unwrap_or(0) >= report.start
            })
        {
            create(
                &mut all,
                report,
                observed["title"].as_str().unwrap_or(rule),
                rule,
            );
        } else {
            continue;
        }
        changed = true;
    }
    if changed {
        save(&w.dir.join("cases.json"), &all)?
    }
    Ok(())
}
