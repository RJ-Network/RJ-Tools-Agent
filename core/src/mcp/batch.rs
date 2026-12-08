//! `batch`: one action on many panels at once. It is only many ordinary commands: each panel's command goes
//! through the same gate (Stop, human check, queue, parallel limit, log) as a single one. Every requested
//! panel is named in the result with what happened to it.

use super::{content, trim_snapshot, Ask};
use serde_json::{json, Map, Value};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Condvar, Mutex};
use std::time::Duration;

/// What can be done in bulk. Adding, deleting, logging out, closing and uploading stay one panel at a time.
pub const BATCH: [&str; 12] =
    ["snapshot", "wait_for", "media_info", "click", "type", "press", "navigate", "download", "sleep_panel", "wake_panel", "panel_action", "set_category"];
/// "popup" opens an address a page chose: not in bulk.
const PANEL_ACTIONS: [&str; 3] = ["reload", "home", "dismiss-popup"];
/// Connections open at the same time. The app decides how many really work at once.
const IN_FLIGHT: usize = 64;
const FOUND_ELEMENTS: u64 = 10;
const TAIL_CHARS: usize = 200;
/// How long a panel that found its element waits for the others before it acts anyway.
const TOGETHER: Duration = Duration::from_secs(3);

pub const DESCRIPTION: &str = "The same action on many panels at once, in parallel. Choose exactly one of: panels (ids), all: true, or in_category (name or id). tool is the action. click, type and download pick the element by target, its name in each panel's own snapshot (exact, else the only one containing it). wait_for needs text; snapshot with find returns the matches per panel, without find a short summary. The result names EVERY panel as ok, gagal (failed) or dilewati (not done: closed, asleep, needs user, stopped, busy) and lists the ids to retry. For panel_tertutup, call set_view with those ids first. Ask the user once, naming the panels, before a bulk send, post or delete.";

pub fn schema() -> Value {
    let text = json!({ "type": "string" });
    let boolean = json!({ "type": "boolean" });
    json!({
        "type": "object",
        "properties": {
            "tool": { "type": "string", "enum": BATCH },
            "panels": { "type": "array", "items": { "type": "string" } },
            "all": boolean, "in_category": text, "target": text, "text": text, "key": text, "url": text,
            "action": { "type": "string", "enum": PANEL_ACTIONS },
            "category": text, "folder": text, "timeout_ms": { "type": "integer", "minimum": 1, "maximum": 30000 },
            "find": text, "snapshot": boolean,
        },
        "required": ["tool"],
    })
}

/// The arguments a tool takes in bulk: (required, optional). Without `find` and `snapshot`.
fn arguments(tool: &str) -> (&'static [&'static str], &'static [&'static str]) {
    match tool {
        "wait_for" => (&["text"], &["timeout_ms"]),
        "click" => (&["target"], &[]),
        "type" => (&["target", "text"], &[]),
        "download" => (&["target"], &["folder"]),
        "press" => (&["key"], &[]),
        "navigate" => (&["url"], &[]),
        "panel_action" => (&["action"], &[]),
        "set_category" => (&[], &["category"]),
        _ => (&[], &[]),
    }
}

fn acts(tool: &str) -> bool {
    matches!(tool, "click" | "type" | "press" | "navigate" | "download")
}

/// A mistake in the call as a whole: nothing was done on any panel.
fn check(args: &Map<String, Value>) -> Result<&str, String> {
    let tool = args.get("tool").and_then(Value::as_str).ok_or("batch needs tool")?;
    if !BATCH.contains(&tool) {
        return Err(format!("{tool} is not available in bulk; call it for one panel. Bulk: {}", BATCH.join(", ")));
    }
    let (required, optional) = arguments(tool);
    for key in required {
        if args.get(*key).and_then(Value::as_str).is_none_or(str::is_empty) {
            return Err(format!("batch {tool} needs {key}"));
        }
    }
    let common = ["tool", "panels", "all", "in_category", "find", "snapshot"];
    if let Some(extra) = args.keys().find(|k| !common.contains(&k.as_str()) && !required.contains(&k.as_str()) && !optional.contains(&k.as_str())) {
        return Err(format!("batch {tool} does not take {extra}"));
    }
    if tool == "panel_action" && !PANEL_ACTIONS.contains(&args["action"].as_str().unwrap_or("")) {
        return Err(format!("bulk panel_action: {}", PANEL_ACTIONS.join(", ")));
    }
    let chosen = [args.get("panels").is_some(), args.get("all") == Some(&json!(true)), args.get("in_category").is_some()];
    if chosen.iter().filter(|c| **c).count() != 1 {
        return Err("choose exactly one of panels, all: true, or in_category".into());
    }
    Ok(tool)
}

/// The requested panel ids in order, each once.
fn select(args: &Map<String, Value>, list: &Value) -> Result<Vec<String>, String> {
    let panels = list["panels"].as_array().ok_or("list_panels gave no panels")?;
    let id = |p: &Value| p["panel"].as_str().unwrap_or("").to_string();
    let mut ids: Vec<String> = if let Some(wanted) = args.get("panels") {
        let wanted = wanted.as_array().ok_or("panels must be a list of ids")?;
        wanted.iter().map(|v| v.as_str().map(str::to_string).ok_or("panels must be a list of ids")).collect::<Result<_, _>>()?
    } else if let Some(category) = args.get("in_category") {
        let category = category.as_str().unwrap_or("");
        let found = list["categories"]
            .as_array()
            .and_then(|all| all.iter().find(|c| c["id"] == category).or_else(|| all.iter().find(|c| c["name"].as_str().is_some_and(|n| n.eq_ignore_ascii_case(category)))))
            .ok_or_else(|| format!("no category {category:?}"))?;
        panels.iter().filter(|p| p["category"] == found["id"]).map(id).collect()
    } else {
        panels.iter().map(id).collect()
    };
    let mut seen = std::collections::HashSet::new();
    ids.retain(|i| seen.insert(i.clone()));
    if ids.is_empty() {
        return Err("that selects no panel".into());
    }
    Ok(ids)
}

/// The one element of this panel's snapshot that `target` means.
fn element(snapshot: &Value, tool: &str, target: &str) -> Result<String, String> {
    let target = target.to_lowercase();
    let name = |e: &Value| e["name"].as_str().unwrap_or("").to_lowercase();
    let typable = |e: &Value| {
        !matches!(e["tag"].as_str(), Some("a" | "button" | "select" | "summary" | "audio" | "video"))
            && !matches!(e["type"].as_str(), Some("checkbox" | "radio" | "button" | "submit" | "reset" | "file"))
    };
    let all: Vec<&Value> = snapshot["elements"].as_array().into_iter().flatten().filter(|e| tool != "type" || typable(e)).collect();
    let mut found: Vec<&Value> = all.iter().filter(|e| name(e) == target).copied().collect();
    if found.is_empty() {
        found = all.iter().filter(|e| name(e).contains(&target)).copied().collect();
    }
    match found[..] {
        [] => Err("target tidak ada di panel ini".into()),
        [one] if one["disabled"] == json!(true) => Err("target ada tetapi nonaktif".into()),
        [one] => one["element"].as_str().map(str::to_string).ok_or_else(|| "target tanpa id".into()),
        _ => Err(format!("{} elemen cocok dengan target; pakai nama yang lebih lengkap atau perintah tunggal", found.len())),
    }
}

/// Lets the panels act at the same moment: finding the element takes longer on some pages than on others.
/// A slow panel holds the others at most `TOGETHER`, then they go without it.
struct Start {
    missing: Mutex<usize>,
    all_there: Condvar,
}

impl Start {
    fn arrive(&self) {
        let mut missing = self.missing.lock().unwrap_or_else(|p| p.into_inner());
        *missing = missing.saturating_sub(1);
        if *missing == 0 {
            self.all_there.notify_all();
        }
    }

    fn wait(&self) {
        let missing = self.missing.lock().unwrap_or_else(|p| p.into_inner());
        let _ = self.all_there.wait_timeout_while(missing, TOGETHER, |missing| *missing > 0);
    }
}

struct Outcome {
    /// "ok", "gagal" or "dilewati".
    status: &'static str,
    note: String,
}

fn outcome(status: &'static str, note: impl Into<String>) -> Outcome {
    Outcome { status, note: note.into() }
}

/// A refusal or an unreachable app. "dilewati": the gate did not carry it out.
fn refused(tool: &str, reply: Result<Value, String>) -> Result<Value, Outcome> {
    let mut reply = reply.map_err(|error| outcome("gagal", if acts(tool) { format!("{error} (mungkin sempat terjadi; cek dulu)") } else { error }))?;
    let Some(code) = reply["denied"].as_str().map(str::to_string) else { return Ok(reply["ok"].take()) };
    let message = reply["message"].as_str().unwrap_or("");
    Err(match code.as_str() {
        "dihentikan" if acts(tool) => outcome("dilewati", "dihentikan (bila sudah berjalan, mungkin sempat terjadi; cek dulu)"),
        "dihentikan" | "tidur" | "panel_tertutup" | "perlu_user" | "sibuk" | "panel_tak_dikenal" => outcome("dilewati", code),
        // The app's own panel commands say it as a message, not as a code.
        "gagal" if message.starts_with("Panel belum dibuka") => outcome("dilewati", "panel_tertutup"),
        _ => outcome("gagal", format!("{code}: {message}")),
    })
}

/// A snapshot as one short line: the matches with `find`, else a summary.
fn short(mut snapshot: Value, find: Option<&str>) -> String {
    match find {
        Some(find) => {
            let options = json!({ "find": find, "limit": FOUND_ELEMENTS });
            trim_snapshot(&mut snapshot, options.as_object().expect("object"));
            json!({ "elements": snapshot["elements"], "text": snapshot["text"] }).to_string()
        }
        None => {
            let text: Vec<char> = snapshot["text"].as_str().unwrap_or("").split_whitespace().collect::<Vec<_>>().join(" ").chars().collect();
            let tail: String = text[text.len().saturating_sub(TAIL_CHARS)..].iter().collect();
            let mut summary = json!({ "title": snapshot["title"], "url": snapshot["url"], "elements": snapshot["elements"].as_array().map_or(0, Vec::len), "text_end": tail });
            if !snapshot["status"].is_null() {
                summary["status"] = snapshot["status"].clone();
            }
            summary.to_string()
        }
    }
}

fn media(info: &Value) -> String {
    let all: Vec<&Value> = info["media"].as_array().into_iter().flatten().collect();
    let count = |kind: &str| all.iter().filter(|m| m["kind"] == kind).count();
    let videos: Vec<Value> = all.iter().filter(|m| m["kind"] == "video").take(5).map(|m| json!({ "ready": m["ready"], "ended": m["ended"], "duration": m["duration"] })).collect();
    json!({ "img": count("img"), "audio": count("audio"), "video": videos }).to_string()
}

fn one(ask: &Ask<'_>, agent: &str, tool: &str, panel: &str, args: &Map<String, Value>, start: Option<&Start>) -> Outcome {
    let request = |tool: &str, args: Value| ask(&json!({ "agent": agent, "tool": tool, "panel": panel, "args": args }));
    let text = |key: &str| args.get(key).and_then(Value::as_str);
    let find = text("find").filter(|s| !s.is_empty());
    let (required, optional) = arguments(tool);
    let mut given: Map<String, Value> = required.iter().chain(optional).filter(|k| **k != "target").filter_map(|k| Some((k.to_string(), args.get(*k)?.clone()))).collect();
    let mut arrived = false;
    let mut run = || -> Result<Outcome, Outcome> {
        if let Some(target) = text("target") {
            let snapshot = refused("snapshot", request("snapshot", json!({})))?;
            given.insert("element".into(), json!(element(&snapshot, tool, target).map_err(|why| outcome("gagal", why))?));
        }
        if let Some(start) = start {
            arrived = true;
            start.arrive();
            start.wait();
        }
        let result = refused(tool, request(tool, Value::Object(std::mem::take(&mut given))))?;
        let mut note = match tool {
            "wait_for" if result["found"] != json!(true) => return Err(outcome("gagal", "waktu habis: teks tidak muncul")),
            "snapshot" => short(result, find),
            "media_info" => media(&result),
            "download" => result.to_string(),
            _ => String::new(),
        };
        if args.get("snapshot") == Some(&json!(true)) && (acts(tool) || tool == "wait_for") {
            if acts(tool) {
                std::thread::sleep(Duration::from_millis(300)); // let the page react before it is read
            }
            // The action is done whatever happens next, so a refused snapshot is a note, not a failure.
            let after = match refused("snapshot", request("snapshot", json!({}))) {
                Ok(snapshot) => short(snapshot, find),
                Err(why) => format!("snapshot sesudahnya tidak didapat: {}", why.note),
            };
            // A download's own result (the saved file) stays in front of the page.
            note = if note.is_empty() { after } else { format!("{note}\n{after}") };
        }
        Ok(outcome("ok", note))
    };
    let result = run().unwrap_or_else(|failed| failed);
    // A panel that cannot act must not be waited for.
    if let (Some(start), false) = (start, arrived) {
        start.arrive();
    }
    result
}

fn report(tool: &str, labels: &[(String, String)], outcomes: &[Outcome]) -> Value {
    let count = |status: &str| outcomes.iter().filter(|o| o.status == status).count();
    let (ok, failed, skipped) = (count("ok"), count("gagal"), count("dilewati"));
    let mut lines = vec![format!("batch {tool}: {ok} ok, {failed} gagal, {skipped} dilewati, dari {} panel diminta", outcomes.len())];
    for ((id, label), result) in labels.iter().zip(outcomes) {
        let note = if result.note.is_empty() { String::new() } else { format!(": {}", result.note) };
        lines.push(format!("{} {id} {label:?}{note}", result.status));
    }
    let retry: Vec<&String> = labels.iter().zip(outcomes).filter(|(_, o)| o.status != "ok").map(|((id, _), _)| id).collect();
    if !retry.is_empty() {
        lines.push(format!("ulangi hanya yang belum ok, sesudah sebabnya diatasi: panels={}", json!(retry)));
    }
    json!({ "isError": ok == 0, "content": [{ "type": "text", "text": lines.join("\n") }] })
}

pub fn run(ask: &Ask<'_>, agent: &str, args: &Map<String, Value>) -> Value {
    let wrong = |why: String| json!({ "isError": true, "content": [{ "type": "text", "text": format!("tidak ada yang dijalankan: {why}") }] });
    let tool = match check(args) {
        Ok(tool) => tool,
        Err(why) => return wrong(why),
    };
    let list = match ask(&json!({ "agent": agent, "tool": "list_panels", "panel": null, "args": {} })) {
        Ok(reply) if reply["denied"].is_null() => reply["ok"].clone(),
        Ok(reply) => return content(&reply),
        Err(error) => return wrong(error),
    };
    let ids = match select(args, &list) {
        Ok(ids) => ids,
        Err(why) => return wrong(why),
    };
    let labels: Vec<(String, String)> = ids
        .iter()
        .map(|id| {
            let label = list["panels"].as_array().and_then(|all| all.iter().find(|p| p["panel"] == id.as_str())).and_then(|p| p["label"].as_str());
            (id.clone(), label.unwrap_or("(tidak dikenal)").to_string())
        })
        .collect();
    // All at once, so that every command is already with the app when the user presses Stop.
    let next = AtomicUsize::new(0);
    let done: Vec<Mutex<Option<Outcome>>> = ids.iter().map(|_| Mutex::new(None)).collect();
    // Only with a target is there a step before the action, and only then can all panels be waiting together.
    let start = (args.contains_key("target") && ids.len() <= IN_FLIGHT).then(|| Start { missing: Mutex::new(ids.len()), all_there: Condvar::new() });
    std::thread::scope(|scope| {
        for _ in 0..ids.len().min(IN_FLIGHT) {
            scope.spawn(|| loop {
                let i = next.fetch_add(1, Ordering::SeqCst);
                let Some(id) = ids.get(i) else { break };
                let result = one(ask, agent, tool, id, args, start.as_ref());
                *done[i].lock().unwrap_or_else(|p| p.into_inner()) = Some(result);
            });
        }
    });
    let outcomes: Vec<Outcome> = done
        .into_iter()
        .map(|slot| slot.into_inner().unwrap_or_else(|p| p.into_inner()).unwrap_or_else(|| outcome("gagal", "tidak ada hasil")))
        .collect();
    report(tool, &labels, &outcomes)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn object(v: Value) -> Map<String, Value> {
        v.as_object().cloned().unwrap()
    }

    /// Five panels: p1 and p2 fine, p3 closed, p4 has two buttons of that name, p5 unreachable.
    fn app(request: &Value) -> Result<Value, String> {
        let panel = request["panel"].as_str().unwrap_or("");
        let button = |id: &str, name: &str| json!({ "element": id, "tag": "button", "name": name });
        Ok(match request["tool"].as_str().unwrap() {
            "list_panels" => json!({ "ok": {
                "panels": (1..=5).map(|i| json!({ "panel": format!("p{i}"), "label": format!("A{i}"), "category": if i < 3 { json!("c1") } else { Value::Null } })).collect::<Vec<_>>(),
                "categories": [{ "id": "c1", "name": "Kerja" }] } }),
            _ if panel == "p3" => json!({ "denied": "panel_tertutup", "message": "x" }),
            _ if panel == "p5" => return Err("putus".into()),
            "snapshot" if panel == "p4" => json!({ "ok": { "elements": [button("e1", "Kirim"), button("e2", "Kirim")], "text": "" } }),
            "snapshot" => json!({ "ok": { "elements": [button("e7", "Kirim ulang"), button("e9", "kirim")], "text": "halo", "title": "t", "url": "u" } }),
            "click" => json!({ "ok": { "done": true } }),
            _ => json!({ "ok": { "found": panel == "p1" } }),
        })
    }

    fn text(result: &Value) -> &str {
        result["content"][0]["text"].as_str().unwrap()
    }

    #[test]
    fn every_requested_panel_is_named_with_what_happened() {
        let seen = Mutex::new(vec![]);
        let ask = |request: &Value| {
            // One panel reads slowly: the others still click only once it has found its element.
            if request["panel"] == "p2" && request["tool"] == "snapshot" {
                std::thread::sleep(Duration::from_millis(200));
            }
            seen.lock().unwrap().push(request.clone());
            app(request)
        };
        let began = std::time::Instant::now();
        let result = run(&ask, "a", &object(json!({ "tool": "click", "all": true, "target": "Kirim" })));
        assert!(began.elapsed() < TOGETHER, "panels that cannot act are not waited for");
        let lines: Vec<&str> = text(&result).lines().collect();
        assert_eq!(lines[0], "batch click: 2 ok, 2 gagal, 1 dilewati, dari 5 panel diminta");
        assert_eq!(lines[1], "ok p1 \"A1\"");
        assert!(lines[3].starts_with("dilewati p3 \"A3\": panel_tertutup"), "{}", lines[3]);
        assert!(lines[4].starts_with("gagal p4 \"A4\": 2 elemen"), "{}", lines[4]);
        assert!(lines[5].starts_with("gagal p5") && lines[6].ends_with("panels=[\"p3\",\"p4\",\"p5\"]"), "{lines:?}");
        assert_eq!(result["isError"], false);
        let seen = seen.into_inner().unwrap();
        // The exact name wins over a longer one; a panel without one clear target is not clicked.
        let clicks: Vec<&Value> = seen.iter().filter(|r| r["tool"] == "click").collect();
        assert_eq!(clicks.len(), 2);
        assert!(clicks.iter().all(|r| r["args"] == json!({ "element": "e9" })), "{clicks:?}");
        let slow = seen.iter().position(|r| r["panel"] == "p2" && r["tool"] == "snapshot").unwrap();
        assert!(seen.iter().position(|r| r["tool"] == "click").unwrap() > slow, "{seen:?}");
    }

    #[test]
    fn selection_waiting_and_what_is_refused_as_a_whole() {
        let result = run(&app, "a", &object(json!({ "tool": "wait_for", "in_category": "kerja", "text": "x" })));
        assert!(text(&result).starts_with("batch wait_for: 1 ok, 1 gagal, 0 dilewati, dari 2"), "{}", text(&result));
        let result = run(&app, "a", &object(json!({ "tool": "press", "panels": ["p3", "p3"], "key": "Enter" })));
        assert!(text(&result).contains("dari 1 panel") && result["isError"] == true);
        let never = |_: &Value| -> Result<Value, String> { panic!("nothing may reach the app") };
        for tool in ["delete_account", "logout_account", "delete_category", "add_account", "upload_file", "close_panel", "set_view", "screenshot"] {
            let result = run(&never, "a", &object(json!({ "tool": tool, "all": true })));
            assert!(text(&result).starts_with("tidak ada yang dijalankan"), "{tool}");
        }
        for args in [
            json!({ "tool": "click", "all": true }),
            json!({ "tool": "click", "all": true, "element": "e1", "target": "x" }),
            json!({ "tool": "snapshot" }),
            json!({ "tool": "snapshot", "all": true, "panels": ["p1"] }),
            json!({ "tool": "panel_action", "all": true, "action": "popup" }),
        ] {
            assert!(text(&run(&never, "a", &object(args.clone()))).starts_with("tidak ada yang dijalankan"), "{args}");
        }
    }
}
