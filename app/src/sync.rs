//! Shared control: what the user does in one selected panel is repeated in the others. Typed text lives
//! only in this module's memory: it never enters state.json, the agent log, notices or error messages.
//!
//! Capture runs in an isolated world with a binding that exists only there, so a page can neither see nor
//! call it (web messages stay off). The state lock is never held while calling into a webview.

use crate::panels::{self, lock, Shared};
use crate::webview2;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager, Webview};

const WORLD: &str = "rj-mirror";
const BINDING: &str = "rjMirrorSend";
const SHARED_JS: &str = include_str!("sync_shared.js");
const CAPTURE_JS: &str = include_str!("sync_capture.js");
const APPLY_JS: &str = include_str!("sync_apply.js");
const FILL_PAUSE: Duration = Duration::from_millis(300);

#[derive(Default)]
struct Hook {
    /// The webview already forwards the two protocol events; this cannot be undone while it lives.
    subscribed: bool,
    on: bool,
    script: Option<String>,
    /// Script contexts of our own world in this panel.
    worlds: HashSet<i64>,
}

#[derive(Default)]
struct State {
    enabled: bool,
    paused: bool,
    accounts: Vec<String>,
    leader: Option<String>,
    /// Selected accounts that fell behind, with a fixed reason that holds no page content.
    lagging: HashMap<String, &'static str>,
    hooks: HashMap<String, Hook>,
    /// What the app is doing in a follower right now: its own echo is expected, anything else is not.
    applying: HashMap<String, Value>,
    /// The last value mirrored into a field, by (account, field). Memory only.
    mirrored: HashMap<(String, String), String>,
    /// Bumped on every on, off or pause: queued actions of an older round are dropped.
    round: u64,
}

pub struct Sync {
    state: Mutex<State>,
    queue: Sender<(u64, String, Value)>,
}

pub fn start(app: &AppHandle) {
    let (queue, actions) = channel();
    app.manage(Sync { state: Mutex::default(), queue });
    let app = app.clone();
    std::thread::spawn(move || worker(app, actions));
}

fn with<T>(app: &AppHandle, f: impl FnOnce(&mut State) -> T) -> T {
    f(&mut lock(&app.state::<Sync>().state))
}

pub fn view(app: &AppHandle) -> Value {
    with(app, |s| {
        let statuses: HashMap<&String, &str> = s.accounts.iter().map(|a| (a, if s.lagging.contains_key(a) { "lagging" } else { "synced" })).collect();
        json!({ "enabled": s.enabled, "paused": s.paused, "accounts": s.accounts, "leader": s.leader, "statuses": statuses, "reasons": s.lagging })
    })
}

pub fn set(app: &AppHandle, accounts: Vec<String>, enabled: bool, paused: bool) -> Result<(), String> {
    if !enabled {
        off(app);
        return Ok(());
    }
    let mut wanted: Vec<String> = vec![];
    {
        let shared = app.state::<Shared>();
        let store = lock(&shared.store);
        for id in accounts {
            store.state.account(&id)?;
            if !wanted.contains(&id) {
                wanted.push(id);
            }
        }
    }
    if wanted.len() < 2 {
        off(app);
        return Err("Pilih minimal 2 akun untuk kendali bersama.".into());
    }
    with(app, |s| {
        if !s.enabled || s.accounts != wanted {
            s.lagging.retain(|id, _| s.enabled && wanted.contains(id));
            s.leader = s.leader.take().filter(|id| s.enabled && wanted.contains(id));
        }
        s.enabled = true;
        s.paused = paused;
        s.accounts = wanted;
        s.round += 1;
    });
    reconcile(app);
    panels::changed(app);
    Ok(())
}

/// Off: nothing queued is sent and the capture is removed from every panel.
pub fn off(app: &AppHandle) {
    let was = with(app, |s| {
        let was = s.enabled;
        s.enabled = false;
        s.paused = false;
        s.accounts.clear();
        s.leader = None;
        s.lagging.clear();
        s.mirrored.clear();
        s.round += 1;
        was
    });
    if was {
        // On its own thread: unhooking waits for the engine, and Stop must never wait.
        let app = app.clone();
        std::thread::spawn(move || {
            reconcile(&app);
            panels::changed(&app);
        });
    }
}

/// The account is being logged out or deleted.
pub fn account_removed(app: &AppHandle, account: &str) {
    if with(app, |s| s.accounts.iter().any(|a| a == account)) {
        off(app);
    }
}

/// The account's webview is going away. A new one has the same label but none of the hooks.
pub fn panel_closed(app: &AppHandle, account: &str) {
    with(app, |s| {
        s.hooks.remove(account);
        s.applying.remove(account);
        s.mirrored.retain(|(a, _), _| a != account);
        if s.leader.as_deref() == Some(account) {
            s.leader = None;
        }
    });
}

pub fn resync(app: &AppHandle, account: &str) -> Result<(), String> {
    if !with(app, |s| s.enabled && s.accounts.iter().any(|a| a == account)) {
        return Err("Akun ini tidak sedang ikut kendali bersama.".into());
    }
    match panel_state(app, account) {
        Panel::Closed => return Err("Panel belum dibuka. Tampilkan panelnya dulu, lalu ikutkan lagi.".into()),
        Panel::Asleep => return Err("Panel sedang tidur. Bangunkan dulu, lalu ikutkan lagi.".into()),
        Panel::Awake => {}
    }
    unhook(app, account);
    hook(app, account).map_err(|_| "Penangkap input tidak bisa dipasang di panel ini.".to_string())?;
    with(app, |s| s.lagging.remove(account));
    panels::changed(app);
    Ok(())
}

enum Panel {
    Closed,
    Asleep,
    Awake,
}

fn panel_state(app: &AppHandle, account: &str) -> Panel {
    match lock(&app.state::<Shared>().live).panels.get(account) {
        Some(p) if p.ready && p.asleep => Panel::Asleep,
        Some(p) if p.ready => Panel::Awake,
        _ => Panel::Closed,
    }
}

/// An agent acts on this panel, or did a moment ago.
fn agent_busy(app: &AppHandle, account: &str) -> bool {
    let shared = app.state::<Shared>();
    if shared.gate.status(account).agent.is_some() {
        return true;
    }
    let live = lock(&shared.live);
    live.panels.get(account).and_then(|p| p.agent_guard.as_ref()).is_some_and(|g| g.until.is_none_or(|until| Instant::now() < until))
}

fn lag(app: &AppHandle, account: &str, why: &'static str) {
    let new = with(app, |s| {
        let selected = s.enabled && s.accounts.iter().any(|a| a == account);
        if s.leader.as_deref() == Some(account) {
            s.leader = None;
        }
        selected && s.lagging.insert(account.to_string(), why).is_none()
    });
    if new {
        panels::changed(app);
    }
}

/// Capture is on exactly in the selected panels that are open and awake.
fn reconcile(app: &AppHandle) {
    let (wanted, stale): (Vec<String>, Vec<String>) = with(app, |s| {
        let hooked = |id: &String| s.hooks.get(id).is_some_and(|h| h.on);
        let selected = if s.enabled { s.accounts.clone() } else { vec![] };
        (selected.iter().filter(|id| !hooked(id)).cloned().collect(), s.hooks.keys().filter(|id| hooked(id) && !selected.contains(id)).cloned().collect())
    });
    for id in stale {
        if matches!(panel_state(app, &id), Panel::Awake) {
            unhook(app, &id);
        }
    }
    for id in wanted {
        if matches!(panel_state(app, &id), Panel::Awake) && !agent_busy(app, &id) && hook(app, &id).is_err() {
            lag(app, &id, "penangkap input gagal dipasang");
        }
    }
}

fn call(view: &Webview, method: &'static str, params: Value) -> Result<Value, ()> {
    // The engine's error text is dropped: the parameters may hold typed text.
    webview2::devtools(view, method, params).map_err(|_| ())
}

fn hook(app: &AppHandle, account: &str) -> Result<(), ()> {
    let view = panels::webview(app, account).ok_or(())?;
    if !with(app, |s| s.hooks.entry(account.to_string()).or_default().subscribed) {
        let (handle, id) = (app.clone(), account.to_string());
        webview2::on_devtools_event(&view, "Runtime.executionContextCreated", move |event| {
            let context = &event["context"];
            if context["name"] == WORLD {
                if let Some(context) = context["id"].as_i64() {
                    with(&handle, |s| s.hooks.entry(id.clone()).or_default().worlds.insert(context));
                }
            }
        })
        .map_err(|_| ())?;
        let (handle, id) = (app.clone(), account.to_string());
        // Runs on the UI thread in protocol order: the echo of an input call arrives before its reply.
        webview2::on_devtools_event(&view, "Runtime.bindingCalled", move |event| captured(&handle, &id, &event)).map_err(|_| ())?;
        with(app, |s| s.hooks.entry(account.to_string()).or_default().subscribed = true);
    }
    call(&view, "Page.enable", json!({}))?;
    call(&view, "Runtime.enable", json!({}))?;
    call(&view, "Runtime.addBinding", json!({ "name": BINDING, "executionContextName": WORLD }))?;
    let source = format!("{SHARED_JS}\n{CAPTURE_JS}");
    let added = call(&view, "Page.addScriptToEvaluateOnNewDocument", json!({ "source": source, "worldName": WORLD, "runImmediately": true }))?;
    with(app, |s| {
        let hook = s.hooks.entry(account.to_string()).or_default();
        hook.on = true;
        hook.script = added["identifier"].as_str().map(str::to_string);
    });
    Ok(())
}

fn unhook(app: &AppHandle, account: &str) {
    let script = with(app, |s| {
        let hook = s.hooks.get_mut(account)?;
        hook.on = false;
        hook.worlds.clear();
        hook.script.take()
    });
    let Some(view) = panels::webview(app, account) else { return };
    if let Some(identifier) = script {
        let _ = call(&view, "Page.removeScriptToEvaluateOnNewDocument", json!({ "identifier": identifier }));
        let _ = call(&view, "Runtime.removeBinding", json!({ "name": BINDING }));
        // Disabled so that the next enable reports the existing worlds again.
        let _ = call(&view, "Runtime.disable", json!({}));
    }
}

/// Whether a captured event is what the app's own input in that follower must produce.
fn is_echo(expected: &Value, got: &Value) -> bool {
    match (expected["kind"].as_str(), got["kind"].as_str()) {
        (Some("click"), Some("down")) => true,
        (Some("click"), Some("click")) => got["target"]["tag"] == expected["target"]["tag"] && got["target"]["name"] == expected["target"]["name"],
        (Some("fill"), Some("fill")) | (Some("select"), Some("select")) => got["value"] == expected["value"],
        (Some("escape"), Some("escape")) => true,
        _ => false,
    }
}

fn captured(app: &AppHandle, account: &str, event: &Value) {
    if event["name"] != BINDING {
        return;
    }
    let Some(message) = event["payload"].as_str().filter(|p| p.len() <= 32_768).and_then(|p| serde_json::from_str::<Value>(p).ok()) else { return };
    enum Verdict {
        Ignore,
        Lag,
        User(u64),
    }
    let agent = agent_busy(app, account);
    let verdict = with(app, |s| {
        let ours = event["executionContextId"].as_i64().is_some_and(|c| s.hooks.get(account).is_some_and(|h| h.worlds.contains(&c)));
        if !ours || !s.enabled || !s.accounts.iter().any(|a| a == account) {
            return Verdict::Ignore;
        }
        match s.applying.get(account) {
            Some(expected) if is_echo(expected, &message) => Verdict::Ignore,
            // The user (or the page) did something else while the app was typing there.
            Some(_) => Verdict::Lag,
            None if agent || s.paused || s.lagging.contains_key(account) => Verdict::Ignore,
            None => Verdict::User(s.round),
        }
    });
    match verdict {
        Verdict::Ignore => {}
        Verdict::Lag => lag(app, account, "ada input lain saat meniru"),
        Verdict::User(round) => {
            let _ = app.state::<Sync>().queue.send((round, account.to_string(), message));
        }
    }
}

/// Selected followers that may receive an action from `leader` now. Empty while off, paused or maximized.
fn followers(app: &AppHandle, round: u64, leader: &str) -> Vec<String> {
    if lock(&app.state::<Shared>().store).state.view.maximized.is_some() {
        return vec![];
    }
    with(app, |s| {
        if !s.enabled || s.paused || s.round != round || s.lagging.contains_key(leader) {
            return vec![];
        }
        s.accounts.iter().filter(|id| *id != leader && !s.lagging.contains_key(*id)).cloned().collect()
    })
}

fn evaluate(view: &Webview, context: i64, expression: String) -> Result<Value, ()> {
    let out = call(view, "Runtime.evaluate", json!({ "expression": expression, "contextId": context, "returnByValue": true, "awaitPromise": true }))?;
    if out.get("exceptionDetails").is_some() {
        return Err(());
    }
    Ok(out["result"]["value"].clone())
}

fn world(view: &Webview) -> Result<i64, ()> {
    let tree = call(view, "Page.getFrameTree", json!({}))?;
    let made = call(view, "Page.createIsolatedWorld", json!({ "frameId": tree["frameTree"]["frame"]["id"], "worldName": "rj-apply" }))?;
    made["executionContextId"].as_i64().ok_or(())
}

fn key_of(action: &Value) -> String {
    let t = &action["target"];
    json!([t["tag"], t["type"], t["role"], t["name"], t["form"]]).to_string()
}

fn apply(app: &AppHandle, account: &str, view: &Webview, action: &Value) -> Result<(), &'static str> {
    let failed = |()| "halaman tidak bisa diperiksa";
    let kind = action["kind"].as_str().unwrap_or("");
    if kind == "escape" {
        for event in ["rawKeyDown", "keyUp"] {
            call(view, "Input.dispatchKeyEvent", json!({ "type": event, "key": "Escape", "code": "Escape", "windowsVirtualKeyCode": 27 })).map_err(failed)?;
        }
        return Ok(());
    }
    let context = world(view).map_err(failed)?;
    if kind == "scroll" {
        let percent = action["percent"].as_f64().filter(|p| p.is_finite()).unwrap_or(0.0).clamp(0.0, 1.0);
        let _ = evaluate(view, context, format!("(()=>{{const d=document.scrollingElement;d.scrollTo({{top:(d.scrollHeight-d.clientHeight)*{percent},behavior:'instant'}})}})()"));
        return Ok(());
    }
    let field = (account.to_string(), key_of(action));
    let last = with(app, |s| s.mirrored.get(&field).cloned());
    // A page that is still loading gets a few seconds to show the element; nothing is sent meanwhile.
    let started = Instant::now();
    let mut context = context;
    let found = loop {
        let found = evaluate(view, context, format!("{SHARED_JS}\n({APPLY_JS})({action}, {})", json!(last))).map_err(failed)?;
        if found["skip"] != "elemen tidak ditemukan" || started.elapsed() > Duration::from_secs(5) {
            break found;
        }
        std::thread::sleep(Duration::from_millis(250));
        context = world(view).map_err(failed)?;
    };
    if let Some(why) = found["skip"].as_str() {
        const REASONS: [&str; 12] = ["situs berbeda", "captcha", "tanpa nama", "lebih dari satu elemen cocok", "elemen tidak ditemukan", "kolom rahasia atau berkas", "elemen nonaktif", "kolom sudah berisi nilai lain", "pilihan tidak ada", "elemen tidak bisa diketik", "fokus ditolak", "elemen tertutup"];
        return Err(REASONS.iter().find(|r| **r == why).copied().unwrap_or("elemen tidak bisa dipakai"));
    }
    if found["done"] != json!(true) {
        if kind == "fill" {
            let value = action["value"].as_str().unwrap_or("");
            if value.is_empty() {
                for event in ["rawKeyDown", "keyUp"] {
                    call(view, "Input.dispatchKeyEvent", json!({ "type": event, "key": "Delete", "code": "Delete", "windowsVirtualKeyCode": 46 })).map_err(failed)?;
                }
            } else {
                call(view, "Input.insertText", json!({ "text": value })).map_err(failed)?;
            }
        } else if kind == "click" {
            for event in ["mousePressed", "mouseReleased"] {
                call(view, "Input.dispatchMouseEvent", json!({ "type": event, "x": found["x"], "y": found["y"], "button": "left", "clickCount": 1 })).map_err(failed)?;
            }
        }
    }
    if let Some(value) = action["value"].as_str() {
        with(app, |s| s.mirrored.insert(field, value.to_string()));
    }
    // One more round trip so the echo of the input above has arrived. A click may have left the page.
    let _ = evaluate(view, context, "new Promise(r => setTimeout(() => r(true), 50))".into());
    Ok(())
}

fn send(app: &AppHandle, round: u64, leader: &str, action: &Value) {
    for account in followers(app, round, leader) {
        // Checked again per follower: Stop, pause or off must also cut off the rest of this action.
        if !followers(app, round, leader).contains(&account) {
            continue;
        }
        let quiet = action["kind"] == "scroll";
        let result = match panel_state(app, &account) {
            Panel::Closed => Err("panel belum dibuka"),
            Panel::Asleep => Err("panel sedang tidur"),
            Panel::Awake if agent_busy(app, &account) => Err("sedang dipakai agent"),
            Panel::Awake => {
                let shared = app.state::<Shared>();
                // The agent gate's own reservation: no agent command starts while the app types here.
                let result = match (shared.gate.reserve(&account), panels::webview(app, &account)) {
                    (Some(_hold), Some(view)) => {
                        with(app, |s| s.applying.insert(account.clone(), action.clone()));
                        let result = apply(app, &account, &view, action);
                        with(app, |s| s.applying.remove(&account));
                        result
                    }
                    _ => Err("sedang dipakai agent"),
                };
                result
            }
        };
        if let Err(why) = result {
            if !quiet {
                lag(app, &account, why);
            }
        }
    }
}

fn worker(app: AppHandle, actions: Receiver<(u64, String, Value)>) {
    // Typed text waits for a short pause, and always goes out before the next other action.
    let mut typed: Option<(u64, String, Value, Instant)> = None;
    let mut checked = Instant::now();
    loop {
        let flush = |typed: &mut Option<(u64, String, Value, Instant)>| {
            if let Some((round, from, action, _)) = typed.take() {
                send(&app, round, &from, &action);
            }
        };
        match actions.recv_timeout(Duration::from_millis(50)) {
            Ok((round, from, action)) => {
                let kind = action["kind"].as_str().unwrap_or("").to_string();
                let same_field = typed.as_ref().is_some_and(|(_, p, a, _)| *p == from && kind == "fill" && a["target"] == action["target"]);
                if !same_field {
                    flush(&mut typed);
                }
                // The wheel never moves the lead; only the leader's own scrolling is repeated.
                let led = with(&app, |s| {
                    if s.round != round || !s.enabled || s.paused || s.lagging.contains_key(&from) {
                        return None;
                    }
                    if kind == "scroll" {
                        return Some((false, s.leader.as_deref() == Some(from.as_str())));
                    }
                    let moved = s.leader.as_deref() != Some(from.as_str());
                    s.leader = Some(from.clone());
                    Some((moved, true))
                });
                let Some((moved, true)) = led else { continue };
                if moved {
                    panels::changed(&app);
                }
                match kind.as_str() {
                    "fill" => typed = Some((round, from, action, Instant::now() + FILL_PAUSE)),
                    "click" | "select" | "escape" | "scroll" => send(&app, round, &from, &action),
                    _ => {}
                }
            }
            Err(RecvTimeoutError::Timeout) => {
                if typed.as_ref().is_some_and(|t| Instant::now() >= t.3) {
                    flush(&mut typed);
                }
            }
            Err(RecvTimeoutError::Disconnected) => return,
        }
        // Panels opened or woken after the start get the capture too.
        if checked.elapsed() > Duration::from_secs(1) {
            checked = Instant::now();
            if with(&app, |s| s.enabled) {
                reconcile(&app);
            }
        }
    }
}

/// `reload` and `home` of a synced panel also run in the synced followers that are open and awake.
pub fn mirror_panel_action(app: &AppHandle, source: &str, action: &str) {
    if !matches!(action, "reload" | "home") {
        return;
    }
    let Some(round) = with(app, |s| (s.enabled && s.accounts.iter().any(|a| a == source)).then_some(s.round)) else { return };
    for account in followers(app, round, source) {
        let shared = app.state::<Shared>();
        let ok = match panel_state(app, &account) {
            Panel::Awake if !agent_busy(app, &account) => shared.gate.reserve(&account).is_some_and(|_hold| panels::action(app, &account, action).is_ok()),
            _ => false,
        };
        if !ok {
            lag(app, &account, "muat ulang atau beranda tidak dijalankan");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_apps_own_input_counts_as_echo() {
        let click = json!({ "kind": "click", "target": { "tag": "BUTTON", "name": "Simpan" } });
        assert!(is_echo(&click, &json!({ "kind": "down" })));
        assert!(is_echo(&click, &click));
        assert!(!is_echo(&click, &json!({ "kind": "click", "target": { "tag": "BUTTON", "name": "Hapus" } })));
        let fill = json!({ "kind": "fill", "value": "abc" });
        assert!(is_echo(&fill, &fill));
        assert!(!is_echo(&fill, &json!({ "kind": "fill", "value": "abcd" })));
        assert!(!is_echo(&fill, &json!({ "kind": "down" })));
    }
}
