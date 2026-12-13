//! MCP over stdio for one agent: `rj-mcp --agent <name>`. It only translates between MCP and the app's
//! pipe. The agent's name comes from the command line, never from a tool argument, and every decision is
//! made by the gate inside RJ Tools. Opens no port. Written by hand: four MCP methods need no SDK.
//!
//! Tool calls run in parallel and are answered as they finish; calls about the same panel keep their order.

use rj_core::mcp::{run_tool, tools};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::os::windows::fs::OpenOptionsExt;
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

/// The server may identify this client but not act as it, in case another program took the pipe name.
const SECURITY_IDENTIFICATION: u32 = 0x0001_0000;
const ERROR_PIPE_BUSY: i32 = 231;
const PROTOCOLS: [&str; 4] = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];

fn ask_app(pipe: &str, request: &Value) -> Result<Value, String> {
    let start = Instant::now();
    let mut file = loop {
        match std::fs::OpenOptions::new().read(true).write(true).security_qos_flags(SECURITY_IDENTIFICATION).open(pipe) {
            Ok(file) => break file,
            // Many parallel calls meet here; the app takes them one after another within milliseconds.
            Err(e) if e.raw_os_error() == Some(ERROR_PIPE_BUSY) && start.elapsed() < Duration::from_secs(10) => std::thread::sleep(Duration::from_millis(5)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Err("RJ Tools tidak berjalan. Minta user membukanya.".into()),
            Err(e) => return Err(format!("RJ Tools tidak bisa dihubungi: {e}")),
        }
    };
    file.write_all(format!("{request}\n").as_bytes()).map_err(|e| e.to_string())?;
    let mut line = String::new();
    BufReader::new(file).read_line(&mut line).map_err(|e| e.to_string())?;
    serde_json::from_str(&line).map_err(|_| "RJ Tools menutup sambungan tanpa jawaban.".into())
}

fn handle(agent: &str, pipe: &str, method: &str, params: &Value) -> Result<Value, (i32, String)> {
    Ok(match method {
        "initialize" => {
            let asked = params["protocolVersion"].as_str().unwrap_or("");
            let version = PROTOCOLS.iter().find(|v| **v == asked).copied().unwrap_or(PROTOCOLS[1]);
            json!({ "protocolVersion": version, "capabilities": { "tools": {} }, "serverInfo": { "name": "rj-tools", "version": env!("CARGO_PKG_VERSION") } })
        }
        "ping" => json!({}),
        "tools/list" => json!({ "tools": tools() }),
        "tools/call" => {
            let name = params["name"].as_str().ok_or((-32602, "missing tool name".to_string()))?;
            let args = params["arguments"].as_object().cloned().unwrap_or_default();
            run_tool(&|request| ask_app(pipe, request), agent, name, args)
        }
        _ => return Err((-32601, format!("method not found: {method}"))),
    })
}

/// Which earlier calls a new call waits for: those about the same panel. A call that changes the app or
/// takes a whole selection waits for everything before it, and everything after waits for it.
#[derive(Default)]
struct Order {
    barrier: Option<Arc<OnceLock<()>>>,
    panels: HashMap<String, Vec<Arc<OnceLock<()>>>>,
}

/// The panels a call is about. `None`: all of them.
fn panels_of(params: &Value) -> Option<Vec<String>> {
    let args = &params["arguments"];
    match params["name"].as_str().unwrap_or("") {
        "list_panels" => Some(vec![]),
        "batch" => args["panels"].as_array().map(|all| all.iter().filter_map(|p| p.as_str().map(str::to_string)).collect()),
        "set_view" => None,
        _ => args["panel"].as_str().map(|p| vec![p.to_string()]),
    }
}

impl Order {
    fn enter(&mut self, panels: Option<Vec<String>>) -> (Vec<Arc<OnceLock<()>>>, Arc<OnceLock<()>>) {
        let me = Arc::new(OnceLock::new());
        let mut before: Vec<Arc<OnceLock<()>>> = self.barrier.iter().cloned().collect();
        match panels {
            None => {
                before.extend(self.panels.drain().flat_map(|(_, calls)| calls));
                self.barrier = Some(me.clone());
            }
            Some(panels) => {
                for panel in panels {
                    let calls = self.panels.entry(panel).or_default();
                    // A panel named twice: a call must never wait for itself.
                    if calls.last().is_some_and(|call| Arc::ptr_eq(call, &me)) {
                        continue;
                    }
                    before.append(calls);
                    calls.push(me.clone());
                }
            }
        }
        (before, me)
    }
}

/// Marks a call as finished, also if it ends in a panic.
struct Finished(Arc<OnceLock<()>>);

impl Drop for Finished {
    fn drop(&mut self) {
        let _ = self.0.set(());
    }
}

/// Every client starts its own rj-mcp, often with the same `--agent` (all Claude Code sessions share one
/// config). The process id tells them apart, so the gate keeps a panel for one session, not for all.
fn session_name(agent: &str, pid: u32) -> String {
    format!("{}-{pid}", agent.to_lowercase())
}

fn option(name: &str) -> Option<String> {
    std::env::args().skip_while(|a| a != name).nth(1)
}

fn main() {
    let Some(agent) = option("--agent") else {
        eprintln!("usage: rj-mcp --agent <name> [--data-dir <folder>]");
        std::process::exit(2);
    };
    let agent = session_name(&agent, std::process::id());
    // Without --data-dir: the folder the app uses, also after it was moved in Pengaturan.
    let data = option("--data-dir").map(PathBuf::from).or_else(|| std::env::var_os("LOCALAPPDATA").map(|l| rj_core::data_dir_of(&PathBuf::from(l).join("RJTools"))));
    let Some(data) = data else {
        eprintln!("LOCALAPPDATA tidak ada.");
        std::process::exit(2);
    };
    let pipe = rj_core::agent_pipe_name(&data);
    let out = std::io::stdout();
    let send = |reply: Value| {
        let mut out = out.lock();
        let _ = writeln!(out, "{reply}").and_then(|_| out.flush());
    };
    let mut order = Order::default();
    // The scope ends only when every started call has answered, also after stdin closed.
    std::thread::scope(|scope| {
        for line in std::io::stdin().lock().lines().map_while(Result::ok) {
            let Ok(message) = serde_json::from_str::<Value>(&line) else {
                send(json!({ "jsonrpc": "2.0", "id": null, "error": { "code": -32700, "message": "parse error" } }));
                continue;
            };
            // Notifications (no id) and replies (no method) need no answer.
            let (Some(id), Some(method)) = (message.get("id").cloned(), message["method"].as_str().map(str::to_string)) else { continue };
            let (agent, pipe, send) = (&agent, &pipe, &send);
            let answer = move |id: Value, method: &str, params: &Value| {
                send(match handle(agent, pipe, method, params) {
                    Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
                    Err((code, text)) => json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": text } }),
                });
            };
            if method != "tools/call" {
                answer(id, &method, &message["params"]);
                continue;
            }
            let (before, me) = order.enter(panels_of(&message["params"]));
            scope.spawn(move || {
                let _finished = Finished(me);
                before.iter().for_each(|call| {
                    call.wait();
                });
                answer(id, &method, &message["params"]);
            });
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_calls_about_the_same_panel_wait_for_each_other() {
        let call = |name: &str, args: Value| panels_of(&json!({ "name": name, "arguments": args }));
        let mut order = Order::default();
        let (before, a) = order.enter(call("type", json!({ "panel": "a" })));
        assert!(before.is_empty());
        assert!(order.enter(call("snapshot", json!({ "panel": "b" }))).0.is_empty(), "another panel starts at once");
        let (before, a2) = order.enter(call("press", json!({ "panel": "a" })));
        assert!(before.len() == 1 && Arc::ptr_eq(&before[0], &a));
        let (before, all) = order.enter(call("set_view", json!({})));
        assert!(before.len() == 2 && before.iter().any(|c| Arc::ptr_eq(c, &a2)));
        let (before, _) = order.enter(call("snapshot", json!({ "panel": "c" })));
        assert!(before.len() == 1 && Arc::ptr_eq(&before[0], &all));
        assert_eq!(call("batch", json!({ "all": true })), None);
        assert_eq!(call("batch", json!({ "panels": ["a", "b"] })), Some(vec!["a".into(), "b".into()]));
    }

    #[test]
    fn each_session_gets_its_own_plain_name() {
        assert_eq!(super::session_name("Claude", 4312), "claude-4312");
        assert_eq!(rj_core::gate::caller_name(&super::session_name("Claude", 4312)), "claude-4312");
        assert_ne!(super::session_name("claude", 1), super::session_name("claude", 2));
    }

    #[test]
    fn a_batch_that_names_a_panel_twice_does_not_wait_for_itself() {
        let mut order = Order::default();
        let (before, me) = order.enter(Some(vec!["a".into(), "b".into(), "a".into()]));
        assert!(before.is_empty());
        let (before, _) = order.enter(Some(vec!["a".into()]));
        assert!(before.len() == 1 && Arc::ptr_eq(&before[0], &me));
    }
}
