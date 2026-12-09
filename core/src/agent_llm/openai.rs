//! OpenAI-compatible chat completions with `tools`. The user gives the base address up to `/v1`.

use super::{arguments, Config, Spec, Turn};
use serde_json::{json, Value};

const NO_IMAGES: &str = "(gambar tidak dikirim ke penyedia ini)";

pub fn request(config: &Config, system: &str, specs: &[Spec], history: &[Value]) -> (String, Vec<(&'static str, String)>, Value) {
    let tools: Vec<Value> = specs
        .iter()
        .map(|s| json!({ "type": "function", "function": { "name": s.name, "description": s.description, "parameters": s.schema } }))
        .collect();
    let mut messages = vec![json!({ "role": "system", "content": system })];
    for entry in history {
        match entry["role"].as_str() {
            Some("user") => messages.push(json!({ "role": "user", "content": entry["text"] })),
            Some("assistant") => {
                let text = entry["text"].as_str().filter(|t| !t.is_empty());
                let mut message = json!({ "role": "assistant", "content": text });
                let calls: Vec<Value> = entry["calls"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|c| {
                        let arguments = if c["args"].is_object() { c["args"].to_string() } else { "{}".to_string() };
                        json!({ "id": c["id"], "type": "function", "function": { "name": c["name"], "arguments": arguments } })
                    })
                    .collect();
                if !calls.is_empty() {
                    message["tool_calls"] = json!(calls);
                }
                messages.push(message);
            }
            Some("tool") => {
                let mut text = entry["text"].as_str().unwrap_or("").to_string();
                if entry["images"].as_array().is_some_and(|i| !i.is_empty()) {
                    text.push_str(&format!("\n{NO_IMAGES}"));
                }
                messages.push(json!({ "role": "tool", "tool_call_id": entry["id"], "content": text }));
            }
            _ => {}
        }
    }
    // An empty tool list is refused by OpenAI-compatible servers; plain text (Teks AI) sends none.
    let mut body = json!({ "model": config.model, "messages": messages });
    if !tools.is_empty() {
        body["tools"] = json!(tools);
    }
    let headers = vec![("authorization", format!("Bearer {}", config.key)), ("content-type", "application/json".to_string())];
    (format!("{}/chat/completions", config.base_url), headers, body)
}

pub fn parse(reply: &Value) -> Result<Turn, String> {
    let message = reply["choices"][0]["message"].as_object().ok_or("Jawaban penyedia tidak dikenali.")?;
    let text = message.get("content").and_then(Value::as_str).unwrap_or("").to_string();
    let calls = message
        .get("tool_calls")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .map(|c| {
            let raw = c["function"]["arguments"].as_str().unwrap_or("{}");
            // Arguments that are not JSON go back to the model as an error, never to the app.
            let args = serde_json::from_str(raw).unwrap_or(Value::String(raw.to_string()));
            json!({ "id": c["id"], "name": c["function"]["name"], "args": arguments(args) })
        })
        .collect();
    Ok(Turn { text, calls })
}
