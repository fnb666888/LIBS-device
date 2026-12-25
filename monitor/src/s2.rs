//! Optional S2 on DeepSeek (no local model). Local Q&A and remote telemetry review
//! use the same evidence checks, only after the operator enables it, consents to
//! sending device status, and provides a key. The model sees records, not devices;
//! it has no tools and its paragraphs are published only if their citations and
//! numbers check out against those records.
use crate::answers::Paragraph;
use crate::config::S2;
use serde_json::{Value, json};
use std::path::Path;
use std::time::Duration;

const PROMPT: &str = "你是 LIBS-DX（激光诱导击穿光谱仪）值守助手 S2。只根据 records 回答用户问题，用简洁的中文。\
每段必须在 cites 中列出所依据记录的 id（只能用 records 里给出的 id）。数值、时间必须原样来自所引用记录，不得估算或换算。\
records 中没有的信息直接说明查不到，不要推测原因。候选原因不等于确认根因。不得给出设备控制、停机、发射或参数修改指令；处置由授权人员决定。\
kb: 与 design: 是原理和设计依据，fault: 是候选故障，不是现场观测。previous、history 与 case: 不证明本帧状态。\
仪器异常须引用对应 issue: 或当帧观测；仅引用知识的段落一律以“原理：”开头，不作现场断言。按时序核对共同上游、反证与缺数。\
逐个异常从对应 issue 的 candidates 中按证据强弱给出恰好三个不同 ID，放入 rankings，键为去掉 issue: 前缀的完整异常键；用正文解释为什么优先、具体部位和区分性核查，附现场与候选引用。无异常返回空 rankings，不能编造概率。\
只返回 JSON：{\"paragraphs\":[{\"text\":\"...\",\"cites\":[\"...\"]}],\"rankings\":{}}";

pub fn key(data: &Path) -> Option<String> {
    if let Ok(k) = std::env::var("DEEPSEEK_API_KEY")
        && !k.trim().is_empty()
    {
        return Some(k.trim().to_owned());
    }
    std::fs::read_to_string(data.join("credentials").join("deepseek.key"))
        .ok()
        .map(|k| k.trim().to_owned())
        .filter(|k| !k.is_empty())
}

/// Numbers written in a paragraph, ignoring layer names such as S0/S2.
fn numbers(text: &str) -> Vec<String> {
    let cleaned = text
        .replace("S0", "")
        .replace("S1", "")
        .replace("S2", "")
        .replace("LIBS-DX", "");
    let mut out = Vec::new();
    let mut cur = String::new();
    for ch in cleaned.chars() {
        if ch.is_ascii_digit() || (ch == '.' && !cur.is_empty()) {
            cur.push(ch);
        } else if !cur.is_empty() {
            out.push(cur.trim_end_matches('.').to_owned());
            cur.clear();
        }
    }
    if !cur.is_empty() {
        out.push(cur.trim_end_matches('.').to_owned());
    }
    out
}

/// Keep only paragraphs whose citations exist and whose numbers appear in them.
pub fn verify(answer: &Value, records: &[(String, String)]) -> (Vec<Paragraph>, Vec<String>) {
    let mut kept = Vec::new();
    let mut dropped = Vec::new();
    for p in answer["paragraphs"].as_array().into_iter().flatten() {
        let text = p["text"].as_str().unwrap_or("").trim().to_owned();
        let cites: Vec<String> = p["cites"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|c| c.as_str().map(str::to_owned))
            .collect();
        if text.is_empty() {
            continue;
        }
        let cited: Vec<&str> = cites
            .iter()
            .filter_map(|c| {
                records
                    .iter()
                    .find(|(id, _)| id == c)
                    .map(|(_, t)| t.as_str())
            })
            .collect();
        if cites.is_empty() || cited.len() != cites.len() {
            dropped.push(format!("引用不存在：{text}"));
            continue;
        }
        if cites.iter().all(|id| {
            id.starts_with("kb:") || id.starts_with("fault:") || id.starts_with("design:")
        }) && !text.starts_with("原理：")
        {
            dropped.push(format!("知识不能单独证明本帧状态：{text}"));
            continue;
        }
        let joined = cited.join("\n");
        let allowed = numbers(&joined);
        if let Some(n) = numbers(&text).into_iter().find(|n| !allowed.contains(n)) {
            dropped.push(format!("数字 {n} 不在所引用记录中：{text}"));
            continue;
        }
        kept.push(Paragraph { text, cites });
    }
    (kept, dropped)
}

pub async fn ask(
    s2: &S2,
    key: &str,
    question: &str,
    records: &[(String, String)],
) -> Result<(Vec<Paragraph>, Vec<String>, Value), String> {
    let body = json!({
        "model": s2.model,
        "temperature": 0.2,
        "response_format": {"type": "json_object"},
        "messages": [
            {"role": "system", "content": PROMPT},
            {"role": "user", "content": json!({"question": question,
                "records": records.iter().map(|(id, text)| json!({"id": id, "text": text})).collect::<Vec<_>>()}).to_string()}
        ]
    });
    let response = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|_| "无法创建模型客户端")?
        .post(&s2.endpoint)
        .bearer_auth(key)
        .json(&body)
        .timeout(Duration::from_secs(s2.timeout_s.max(10)))
        .send()
        .await
        .map_err(|e| format!("S2 API 连接失败：{}", e.without_url()))?;
    let status = response.status();
    let value: Value = response
        .json()
        .await
        .map_err(|_| "S2 API 返回的不是 JSON".to_string())?;
    if !status.is_success() {
        return Err(format!(
            "S2 API 返回 {status}，请核对接口、模型 ID 和账号权限"
        ));
    }
    if value["choices"][0]["finish_reason"] != "stop" {
        return Err("S2 回答不完整（被截断）".into());
    }
    let content = value["choices"][0]["message"]["content"]
        .as_str()
        .unwrap_or("");
    let answer: Value =
        serde_json::from_str(content).map_err(|_| "S2 回答不是约定的 JSON".to_string())?;
    let (kept, dropped) = verify(&answer, records);
    Ok((kept, dropped, answer["rankings"].clone()))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unsupported_numbers_and_unknown_citations_are_dropped() {
        let records = vec![(
            "obs:laser.summary@t".to_string(),
            "待机，无故障，放电计数 289650".to_string(),
        )];
        let answer = json!({"paragraphs":[
            {"text":"激光器待机，放电计数 289650。","cites":["obs:laser.summary@t"]},
            {"text":"激光器温度 33 °C。","cites":["obs:laser.summary@t"]},
            {"text":"光谱仪正常。","cites":["obs:spec@t"]},
            {"text":"S2 认为无需处理。","cites":["obs:laser.summary@t"]}]});
        let (kept, dropped) = verify(&answer, &records);
        assert_eq!(kept.len(), 2, "{dropped:?}");
        assert_eq!(dropped.len(), 2);
        assert!(dropped[0].contains("33"));
        let partial =
            json!({"paragraphs":[{"text":"放电计数 2896。","cites":["obs:laser.summary@t"]}]});
        assert!(verify(&partial, &records).0.is_empty());
    }
}
