//! Anthropic Messages API with tool use.

use super::{arguments, Config, Spec, Turn};
use serde_json::{json, Value};

const BASE: &str = "https://api.anthropic.com";

pub fn request(config: &Config, system: &str, specs: &[Spec], history: &[Value]) -> (String, Vec<(&'static str, String)>, Value) {
    let base = if config.base_url.is_empty() { BASE } else { config.base_url.as_str() };
    let tools: Vec<Value> = specs.iter().map(|s| json!({ "name": s.name, "description": s.description, "input_schema": s.schema })).collect();
    let mut body = json!({ "model": config.model, "max_tokens": 4096, "system": system, "messages": messages(history) });
    if !tools.is_empty() {
        body["tools"] = json!(tools);
    }
    let headers = vec![("x-api-key", config.key.clone()), ("anthropic-version", "2023-06-01".to_string()), ("content-type", "application/json".to_string())];
    (format!("{base}/v1/messages"), headers, body)
}

/// The neutral history as Anthropic messages. Tool results and a following prompt share one user message.
fn messages(history: &[Value]) -> Vec<Value> {
    let mut out: Vec<Value> = vec![];
    let user = |out: &mut Vec<Value>, block: Value| match out.last_mut() {
        Some(last) if last["role"] == "user" => last["content"].as_array_mut().expect("user content is a list").push(block),
        _ => out.push(json!({ "role": "user", "content": [block] })),
    };
    for entry in history {
        match entry["role"].as_str() {
            Some("user") => user(&mut out, json!({ "type": "text", "text": entry["text"] })),
            Some("assistant") => {
                let mut blocks = vec![];
                if let Some(text) = entry["text"].as_str().filter(|t| !t.trim().is_empty()) {
                    blocks.push(json!({ "type": "text", "text": text }));
                }
                for call in entry["calls"].as_array().into_iter().flatten() {
                    let input = if call["args"].is_object() { call["args"].clone() } else { json!({}) };
                    blocks.push(json!({ "type": "tool_use", "id": call["id"], "name": call["name"], "input": input }));
                }
                if !blocks.is_empty() {
                    out.push(json!({ "role": "assistant", "content": blocks }));
                }
            }
            Some("tool") => {
                let mut content = vec![json!({ "type": "text", "text": entry["text"] })];
                for image in entry["images"].as_array().into_iter().flatten() {
                    content.push(json!({ "type": "image", "source": { "type": "base64", "media_type": image["mime"], "data": image["data"] } }));
                }
                user(&mut out, json!({ "type": "tool_result", "tool_use_id": entry["id"], "content": content, "is_error": entry["error"] }));
            }
            _ => {}
        }
    }
    out
}

pub fn parse(reply: &Value) -> Result<Turn, String> {
    let blocks = reply["content"].as_array().ok_or("Jawaban penyedia tidak dikenali.")?;
    let text: Vec<&str> = blocks.iter().filter(|b| b["type"] == "text").filter_map(|b| b["text"].as_str()).collect();
    let calls = blocks
        .iter()
        .filter(|b| b["type"] == "tool_use")
        .map(|b| json!({ "id": b["id"], "name": b["name"], "args": arguments(b["input"].clone()) }))
        .collect();
    Ok(Turn { text: text.join("\n"), calls })
}
