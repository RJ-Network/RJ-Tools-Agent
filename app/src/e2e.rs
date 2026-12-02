//! TEST BUILD ONLY (`--features e2e`). Newline-delimited JSON over stdin/stdout: no port, no pipe.
//! Used by tests/e2e/run.mjs to click the real UI and to inspect panels on local test pages.

use crate::panels::{self, lock, Shared, SHELL};
use crate::webview2::{self, devtools};
use serde_json::{json, Value};
use std::io::{BufRead, Write};
use tauri::{AppHandle, Manager, Webview};

fn target(app: &AppHandle, name: &str) -> Result<Webview, String> {
    if name == SHELL {
        return app.get_webview(SHELL).ok_or("no shell".into());
    }
    panels::webview(app, name).ok_or_else(|| format!("panel not live: {name}"))
}

fn evaluate(view: &Webview, expr: &str) -> Result<Value, String> {
    let params = json!({ "expression": expr, "awaitPromise": true, "returnByValue": true, "userGesture": true });
    let out = devtools(view, "Runtime.evaluate", params)?;
    match out.get("exceptionDetails") {
        Some(x) => Err(format!("js: {x}")),
        None => Ok(out["result"]["value"].clone()),
    }
}

/// URLs of every frame the engine knows for this webview, including out-of-process frames.
fn frames(view: &Webview) -> Result<Value, String> {
    fn walk(node: &Value, out: &mut Vec<Value>) {
        out.push(node["frame"]["url"].clone());
        for child in node["childFrames"].as_array().into_iter().flatten() {
            walk(child, out);
        }
    }
    let mut out = vec![];
    walk(&devtools(view, "Page.getFrameTree", json!({}))?["frameTree"], &mut out);
    for target in devtools(view, "Target.getTargets", json!({}))?["targetInfos"].as_array().into_iter().flatten() {
        if target["type"] == "iframe" {
            out.push(target["url"].clone());
        }
    }
    Ok(Value::Array(out))
}

fn emit(v: Value) {
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "E2E {v}");
    let _ = out.flush();
}

pub fn serve(app: AppHandle) {
    emit(json!({ "ready": true, "pid": std::process::id() }));
    for line in std::io::stdin().lock().lines().map_while(Result::ok) {
        let Ok(request) = serde_json::from_str::<Value>(&line) else { continue };
        let name = request["target"].as_str().unwrap_or(SHELL).to_string();
        // The second, non-MCP caller of the agent gate. On its own thread, so a long command can be stopped.
        if request["op"] == "agent" {
            let app = app.clone();
            std::thread::spawn(move || {
                let text = |key: &str| request[key].as_str().unwrap_or("");
                let reply = crate::agent::call(&app, text("agent"), text("tool"), request["panel"].as_str(), &request["args"]);
                emit(json!({ "id": request["id"], "ok": reply }));
            });
            continue;
        }
        let result: Result<Value, String> = match request["op"].as_str().unwrap_or("") {
            "eval" => target(&app, &name).and_then(|v| evaluate(&v, request["expr"].as_str().unwrap_or(""))),
            "info" => target(&app, &name).and_then(|view| {
                let mut info = webview2::describe(&view)?;
                let scale = view.window().scale_factor().map_err(|e| e.to_string())?;
                let (position, size) = (view.position().map_err(|e| e.to_string())?, view.size().map_err(|e| e.to_string())?);
                info["rect"] = json!([position.x as f64 / scale, position.y as f64 / scale, size.width as f64 / scale, size.height as f64 / scale]);
                if info["visible"] == false {
                    info["suspended"] = json!(webview2::is_suspended(&view)?);
                }
                Ok(info)
            }),
            // Real engine-level input (keyboard) and media emulation for the test build.
            "cdp" => target(&app, &name).and_then(|v| {
                let method = match request["method"].as_str() {
                    Some("Input.dispatchKeyEvent") => "Input.dispatchKeyEvent",
                    Some("Input.insertText") => "Input.insertText",
                    Some("Input.dispatchMouseEvent") => "Input.dispatchMouseEvent",
                    Some("Emulation.setEmulatedMedia") => "Emulation.setEmulatedMedia",
                    Some("Page.getLayoutMetrics") => "Page.getLayoutMetrics",
                    Some("Page.captureScreenshot") => "Page.captureScreenshot",
                    Some("Emulation.setDeviceMetricsOverride") => "Emulation.setDeviceMetricsOverride",
                    other => return Err(format!("method not allowed: {other:?}")),
                };
                devtools(&v, method, request["params"].clone())
            }),
            "frames" => target(&app, &name).and_then(|v| frames(&v)),
            "labels" => Ok(json!(app.webviews().keys().cloned().collect::<Vec<_>>())),
            "live" => Ok(json!(lock(&app.state::<Shared>().live).panels.keys().cloned().collect::<Vec<_>>())),
            // Windows' own answer, without the test stand-in.
            "startup" => Ok(json!(webview2::startup_folders())),
            "resize" => app.get_window("main").ok_or("no window".to_string()).and_then(|w| {
                w.set_size(tauri::LogicalSize::new(request["w"].as_f64().unwrap_or(1280.0), request["h"].as_f64().unwrap_or(820.0))).map_err(|e| e.to_string()).map(|_| Value::Null)
            }),
            "window_visible" => app.get_window("main").ok_or("no window".to_string()).and_then(|w| w.is_visible().map(|v| json!(v)).map_err(|e| e.to_string())),
            "quit" => app.get_window("main").ok_or("no window".to_string()).and_then(|w| w.close().map(|_| Value::Null).map_err(|e| e.to_string())),
            other => Err(format!("unknown op {other}")),
        };
        emit(match result {
            Ok(value) => json!({ "id": request["id"], "ok": value }),
            Err(error) => json!({ "id": request["id"], "error": error }),
        });
    }
}
