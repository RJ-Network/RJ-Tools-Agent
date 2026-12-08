//! The one place the built-in agent talks to a model provider. Errors never carry the API key.

use serde_json::Value;
use std::sync::OnceLock;
use std::time::Duration;

fn client() -> Result<&'static reqwest::blocking::Client, String> {
    static CLIENT: OnceLock<Result<reqwest::blocking::Client, String>> = OnceLock::new();
    CLIENT
        .get_or_init(|| {
            // ring, not aws-lc-rs: no CMake or NASM needed to build. No redirects: they would carry the key elsewhere.
            let _ = rustls::crypto::ring::default_provider().install_default();
            reqwest::blocking::Client::builder().timeout(Duration::from_secs(120)).redirect(reqwest::redirect::Policy::none()).build().map_err(|e| format!("Klien HTTP tidak bisa dibuat: {e}"))
        })
        .as_ref()
        .map_err(Clone::clone)
}

/// POST a JSON body, answer the JSON reply. Matches `rj_core::agent_llm::Post`.
pub fn post(url: &str, headers: &[(&str, String)], body: &Value) -> Result<Value, String> {
    let key = headers.iter().find(|(name, _)| matches!(*name, "x-api-key" | "authorization")).map(|(_, v)| v.trim_start_matches("Bearer ").to_string()).unwrap_or_default();
    let mut request = client()?.post(url).json(body);
    for (name, value) in headers {
        request = request.header(*name, value);
    }
    let response = request.send().map_err(|e| hide(&format!("Penyedia tidak bisa dihubungi: {e}"), &key))?;
    let status = response.status().as_u16();
    let text = response.text().map_err(|e| hide(&format!("Jawaban penyedia terputus: {e}"), &key))?;
    if !(200..300).contains(&status) {
        return Err(error_text(status, &text, &key));
    }
    serde_json::from_str(&text).map_err(|_| "Jawaban penyedia bukan JSON.".into())
}

fn hide(text: &str, key: &str) -> String {
    let text = if key.len() >= 4 { text.replace(key, "***") } else { text.to_string() };
    text.chars().take(300).collect()
}

/// A short message for a failed reply: fixed wording for the common cases, else the provider's own message.
fn error_text(status: u16, body: &str, key: &str) -> String {
    match status {
        401 | 403 => format!("API key ditolak penyedia ({status})."),
        429 => "Penyedia membatasi permintaan (429). Coba lagi nanti.".into(),
        _ => {
            let message = serde_json::from_str::<Value>(body).ok().and_then(|v| v["error"]["message"].as_str().map(String::from)).unwrap_or_default();
            hide(&format!("Penyedia menolak permintaan ({status}). {message}").trim_end().to_string(), key)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};

    /// A provider's redirect would carry `x-api-key` to wherever it points: the reply is an error, the other host
    /// is never asked.
    #[test]
    fn redirects_are_not_followed() {
        use std::io::{Read, Write};
        use std::net::TcpListener;
        let (first, other) = (TcpListener::bind("127.0.0.1:0").unwrap(), TcpListener::bind("127.0.0.1:0").unwrap());
        let (from, target) = (first.local_addr().unwrap(), other.local_addr().unwrap());
        let reply = |mut stream: std::net::TcpStream, head: String| {
            let _ = stream.read(&mut [0u8; 8192]);
            let _ = stream.write_all(head.as_bytes());
        };
        std::thread::spawn(move || reply(first.accept().unwrap().0, format!("HTTP/1.1 307 Temporary Redirect\r\nLocation: http://{target}/v1\r\nContent-Length: 0\r\n\r\n")));
        let asked = std::sync::Arc::new(AtomicBool::new(false));
        let seen = asked.clone();
        std::thread::spawn(move || {
            let stream = other.accept().unwrap().0;
            seen.store(true, Ordering::SeqCst);
            reply(stream, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 2\r\n\r\n{}".into());
        });
        let result = post(&format!("http://{from}/v1"), &[("x-api-key", "sk-rahasia-123".into())], &serde_json::json!({}));
        std::thread::sleep(Duration::from_millis(200));
        assert!(result.is_err(), "a redirect is not an answer");
        assert!(!asked.load(Ordering::SeqCst), "the key went to the other host");
    }

    #[test]
    fn error_text_never_holds_the_key() {
        let key = "sk-rahasia-123";
        let body = format!(r#"{{"error":{{"message":"bad key {key} for model"}}}}"#);
        for status in [400, 401, 403, 429, 500] {
            let text = error_text(status, &body, key);
            assert!(!text.contains(key), "{status}: {text}");
        }
        assert_eq!(error_text(401, &body, key), "API key ditolak penyedia (401).");
        assert!(error_text(400, &body, key).contains("bad key *** for model"));
        assert!(error_text(500, &"x".repeat(1000), key).chars().count() <= 300);
    }
}
