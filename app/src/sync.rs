//! Shared control: what the user does in one selected panel is repeated in the others. Typed text lives
//! only in this module's memory: it never enters state.json, the agent log, notices or error messages.
//!
//! Capture runs in an isolated world with a binding that exists only there, so a page can neither see nor
//! call it (web messages stay off). The state lock is never held while calling into a webview.

use crate::panels::{self, lock, Shared};
use crate::webview2;
use rj_core::policy;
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
/// Keys typed closer together than this go out as one value. A follower that falls behind skips to the newest.
const FILL_PAUSE: Duration = Duration::from_millis(30);
/// A scroll goes on for a while after the app's own wheel, and the capture reports it in 40 ms batches: that echo arrives within this.
const DRIVEN_ECHO: Duration = Duration::from_millis(1200);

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
    /// When the app last moved the pointer or wheel in a follower: the page reports that a moment later, after
    /// `applying` is gone, and it must not be taken for the user's own wheel (which would hand over the lead).
    driven: HashMap<String, Instant>,
    /// The last value mirrored into a field, by (account, field). Memory only.
    mirrored: HashMap<(String, String), String>,
    /// Bumped on every on, off or pause: queued actions of an older round are dropped.
    round: u64,
    /// One line of actions per follower: all of them get an action at the same moment, each in its own order,
    /// and a slow one holds up only itself.
    lanes: HashMap<String, Sender<Queued>>,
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
        s.lanes.clear(); // their threads end after what they are doing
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
    let (want, kind) = (expected["kind"].as_str(), got["kind"].as_str());
    // Hover and wheel are never a follower's own intent while the app drives it.
    if matches!(kind, Some("move" | "wheel")) {
        return true;
    }
    match (want, kind) {
        // By position the app may press another element than the leader did, and a click beside an open
        // dialog may close it, which the capture reports as Escape.
        (Some("click" | "mouse" | "drag" | "key" | "nav"), Some("down" | "click" | "mouse" | "drag" | "key" | "nav" | "escape")) => true,
        (Some("fill"), Some("fill")) | (Some("select"), Some("select")) => got["value"] == expected["value"],
        (Some("escape"), Some("escape")) => true,
        // Enter may add a line to a multi-line box, which is an input of its own.
        (Some("enter"), Some("enter" | "click")) => true,
        (Some("enter"), Some("fill")) => got["value"].as_str().zip(expected["value"].as_str()).is_some_and(|(got, was)| got.starts_with(was)),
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
            None if message["kind"] == "wheel" && s.driven.get(account).is_some_and(|at| at.elapsed() < DRIVEN_ECHO) => Verdict::Ignore,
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

const REASONS: [&str; 20] = [
    "situs berbeda", "teks berbeda", "captcha", "tanpa nama", "tanpa elemen", "lebih dari satu elemen cocok", "elemen tidak ditemukan", "kolom rahasia atau berkas",
    "elemen nonaktif", "kolom sudah berisi nilai lain", "pilihan tidak ada", "elemen tidak bisa diketik", "fokus ditolak", "fokus berbeda", "elemen tertutup",
    "elemen tidak terlihat", "elemen berbeda jenis", "tombol berisiko", "elemen tidak bisa dipakai", "halaman tidak bisa diperiksa",
];

/// The site the follower shows now must be the leader's: hover and wheel never run script in the page.
fn same_site(view: &Webview, page: &Value) -> Result<bool, ()> {
    let tree = call(view, "Page.getFrameTree", json!({}))?;
    let now = tauri::Url::parse(tree["frameTree"]["frame"]["url"].as_str().ok_or(())?).map_err(|_| ())?;
    let then = tauri::Url::parse(page.as_str().ok_or(())?).map_err(|_| ())?;
    Ok(policy::origin(&now) == policy::origin(&then))
}

/// Size of what the follower shows, in CSS pixels: a leader's position is only ever a fraction of it.
fn viewport(view: &Webview) -> Result<(f64, f64), ()> {
    let metrics = call(view, "Page.getLayoutMetrics", json!({}))?;
    let size = &metrics["cssVisualViewport"];
    match (size["clientWidth"].as_f64(), size["clientHeight"].as_f64()) {
        (Some(w), Some(h)) if w >= 1.0 && h >= 1.0 => Ok((w, h)),
        _ => Err(()),
    }
}

fn fraction(value: &Value) -> Result<f64, &'static str> {
    value.as_f64().filter(|f| f.is_finite() && (0.0..1.0).contains(f)).ok_or("elemen tidak terlihat")
}

fn mouse(view: &Webview, kind: &str, at: &Value, button: &str, pressed: u32, clicks: u32, mods: i64) -> Result<(), &'static str> {
    let (x, y) = (at["x"].as_f64().ok_or("elemen tidak terlihat")?, at["y"].as_f64().ok_or("elemen tidak terlihat")?);
    call(view, "Input.dispatchMouseEvent", json!({ "type": kind, "x": x, "y": y, "button": button, "buttons": pressed, "clickCount": clicks, "modifiers": mods }))
        .map(|_| ())
        .map_err(|()| "halaman tidak bisa diperiksa")
}

fn key(view: &Webview, kind: &str, key: &str, code: &str, vk: i64, mods: i64, text: &str) -> Result<(), &'static str> {
    let params = json!({ "type": kind, "key": key, "code": code, "windowsVirtualKeyCode": vk, "nativeVirtualKeyCode": vk, "modifiers": mods, "text": text, "unmodifiedText": text });
    call(view, "Input.dispatchKeyEvent", params).map(|_| ()).map_err(|()| "halaman tidak bisa diperiksa")
}

/// Hover, wheel and history need no script in the page: only the site is checked.
/// The keys a follower may press for the leader: moving keys, Space, and Ctrl/Meta with a letter from a short list
/// (select all, find, formatting) or a moving key. Never a deletion, never an F-key (they are browser accelerators:
/// F5, F11, F12, F3...), never Ctrl/Meta with Shift or Alt, and no Ctrl/Meta key that saves, prints, reloads, closes
/// or opens something, or edits text: the follower's selection is not the leader's. `vk` must belong to the key.
fn key_allowed(name: &str, mods: i64, vk: i64) -> bool {
    const MOVING: [(&str, i64); 9] = [("Tab", 9), ("PageUp", 33), ("PageDown", 34), ("End", 35), ("Home", 36), ("ArrowLeft", 37), ("ArrowUp", 38), ("ArrowRight", 39), ("ArrowDown", 40)];
    let moving = MOVING.iter().any(|(n, v)| *n == name && *v == vk);
    if mods & 0b0111 == 0 {
        return moving || (name == " " && vk == 32);
    }
    mods & 0b1001 == 0 && (moving || (name.chars().count() == 1 && "afgkbiue".contains(name.to_lowercase().as_str()) && vk == i64::from(name.to_ascii_uppercase().as_bytes()[0])))
}

fn quick(view: &Webview, kind: &str, action: &Value) -> Result<(), &'static str> {
    let failed = |()| "halaman tidak bisa diperiksa";
    if !same_site(view, &action["page"]).map_err(failed)? {
        return Err("situs berbeda");
    }
    if kind == "nav" {
        let history = call(view, "Page.getNavigationHistory", json!({})).map_err(failed)?;
        let now = history["currentIndex"].as_i64().ok_or("halaman tidak bisa diperiksa")?;
        let to = usize::try_from(if action["to"] == "back" { now - 1 } else { now + 1 }).map_err(|_| "elemen tidak ditemukan")?;
        let entry = history["entries"].get(to).and_then(|e| e["id"].as_i64()).ok_or("elemen tidak ditemukan")?;
        call(view, "Page.navigateToHistoryEntry", json!({ "entryId": entry })).map_err(failed)?;
        return Ok(());
    }
    let (w, h) = viewport(view).map_err(failed)?;
    let at = json!({ "x": fraction(&action["fx"])? * w, "y": fraction(&action["fy"])? * h });
    if kind == "move" {
        return mouse(view, "mouseMoved", &at, "none", 0, 0, 0);
    }
    let delta = |v: &Value| v.as_f64().filter(|d| d.is_finite()).unwrap_or(0.0).clamp(-4000.0, 4000.0);
    let params = json!({ "type": "mouseWheel", "x": at["x"], "y": at["y"], "deltaX": delta(&action["dx"]), "deltaY": delta(&action["dy"]) });
    mouse(view, "mouseMoved", &at, "none", 0, 0, 0)?;
    call(view, "Input.dispatchMouseEvent", params).map(|_| ()).map_err(failed)
}

fn apply(app: &AppHandle, account: &str, view: &Webview, action: &Value) -> Result<(), &'static str> {
    let failed = |()| "halaman tidak bisa diperiksa";
    let kind = action["kind"].as_str().unwrap_or("");
    let mods = action["mods"].as_i64().unwrap_or(0) & 0b1111;
    match kind {
        "escape" => {
            // Like hover and wheel: only on the leader's site.
            if !same_site(view, &action["page"]).map_err(failed)? {
                return Err("situs berbeda");
            }
            key(view, "rawKeyDown", "Escape", "Escape", 27, 0, "")?;
            return key(view, "keyUp", "Escape", "Escape", 27, 0, "");
        }
        "move" | "wheel" | "nav" => return quick(view, kind, action),
        "click" | "mouse" | "drag" | "key" | "enter" | "fill" | "select" => {}
        _ => return Ok(()),
    }
    let context = world(view).map_err(failed)?;
    let field = (account.to_string(), key_of(action));
    let last = with(app, |s| s.mirrored.get(&field).cloned());
    // A page that is still loading, or still writing a reply, gets a few seconds to show the element; nothing is
    // sent meanwhile. Only this follower's own line waits.
    let started = Instant::now();
    let mut context = context;
    // Built once: the ~10 KB script and the action do not change between looks.
    let expression = format!("{SHARED_JS}\n({APPLY_JS})({action}, {})", json!(last));
    let found = loop {
        // The world is kept between looks; a new one is made only when the page has left it (navigation).
        let found = match evaluate(view, context, expression.clone()) {
            Ok(found) => found,
            Err(()) => {
                context = world(view).map_err(failed)?;
                evaluate(view, context, expression.clone()).map_err(failed)?
            }
        };
        if found["skip"] != "elemen tidak ditemukan" || started.elapsed() > Duration::from_secs(10) {
            break found;
        }
        std::thread::sleep(Duration::from_millis(250));
    };
    if let Some(why) = found["skip"].as_str() {
        return Err(REASONS.iter().find(|r| **r == why).copied().unwrap_or("elemen tidak bisa dipakai"));
    }
    if found["done"] != json!(true) {
        match kind {
            "fill" => {
                let value = action["value"].as_str().unwrap_or("");
                if value.is_empty() {
                    key(view, "rawKeyDown", "Delete", "Delete", 46, 0, "")?;
                    key(view, "keyUp", "Delete", "Delete", 46, 0, "")?;
                } else {
                    call(view, "Input.insertText", json!({ "text": value })).map_err(failed)?;
                }
            }
            // Only reached once the follower holds the leader's exact text (checked above).
            "enter" => {
                key(view, "keyDown", "Enter", "Enter", 13, mods & 6, "\r")?;
                key(view, "keyUp", "Enter", "Enter", 13, mods & 6, "")?;
            }
            "click" => {
                let clicks = action["detail"].as_u64().map_or(1, |d| d.clamp(1, 3) as u32);
                mouse(view, "mouseMoved", &found, "none", 0, 0, mods)?;
                mouse(view, "mousePressed", &found, "left", 1, clicks, mods)?;
                mouse(view, "mouseReleased", &found, "left", 0, clicks, mods)?;
            }
            "mouse" => {
                let (button, held) = if action["button"] == "middle" { ("middle", 4) } else { ("right", 2) };
                mouse(view, "mouseMoved", &found, "none", 0, 0, 0)?;
                mouse(view, "mousePressed", &found, button, held, 1, 0)?;
                mouse(view, "mouseReleased", &found, button, 0, 1, 0)?;
            }
            "drag" => {
                let points = found["points"].as_array().filter(|p| !p.is_empty()).ok_or("elemen tidak ditemukan")?;
                mouse(view, "mouseMoved", &points[0], "none", 0, 0, 0)?;
                mouse(view, "mousePressed", &points[0], "left", 1, 1, 0)?;
                for point in &points[1..] {
                    mouse(view, "mouseMoved", point, "left", 1, 0, 0)?;
                }
                mouse(view, "mouseReleased", &points[points.len() - 1], "left", 0, 1, 0)?;
            }
            "key" => {
                let word = |name: &str| action[name].as_str().filter(|w| !w.is_empty() && w.chars().count() <= 20).map(str::to_string);
                let (name, code) = word("key").zip(word("code")).ok_or("elemen tidak bisa dipakai")?;
                let vk = action["vk"].as_i64().unwrap_or(-1);
                if !key_allowed(&name, mods, vk) {
                    return Err("elemen tidak bisa dipakai");
                }
                let vk = action["vk"].as_i64().filter(|v| (0..=255).contains(v)).ok_or("elemen tidak bisa dipakai")?;
                // A character only where the leader typed one outside a text box (a shortcut, or Space).
                let text = if action["edit"] == true && name.chars().count() == 1 { name.as_str() } else { "" };
                key(view, if text.is_empty() { "rawKeyDown" } else { "keyDown" }, &name, &code, vk, mods, text)?;
                key(view, "keyUp", &name, &code, vk, mods, "")?;
            }
            _ => {}
        }
    }
    if let Some(value) = action["value"].as_str().filter(|_| kind != "enter") {
        with(app, |s| s.mirrored.insert(field, value.to_string()));
    }
    // One more round trip so the echo of the input above has arrived. A click may have left the page.
    let _ = evaluate(view, context, "new Promise(r => setTimeout(() => r(true), 50))".into());
    Ok(())
}

/// Hand the action to every follower's line. Returns without waiting for any of them.
fn send(app: &AppHandle, round: u64, leader: &str, action: &Value) {
    for account in followers(app, round, leader) {
        let item = (round, leader.to_string(), action.clone());
        with(app, |s| {
            let lane = s.lanes.entry(account.clone()).or_insert_with(|| {
                let (line, actions) = channel();
                let (app, account) = (app.clone(), account.clone());
                std::thread::spawn(move || lane(app, account, actions));
                line
            });
            let _ = lane.send(item);
        });
    }
}

fn lane(app: AppHandle, account: String, actions: Receiver<Queued>) {
    while let Ok(first) = actions.recv() {
        for (round, leader, action) in coalesce(std::iter::once(first).chain(std::iter::from_fn(|| actions.try_recv().ok()))) {
            deliver(&app, round, &leader, &account, &action);
        }
    }
}

/// Repeat one action in one follower.
fn deliver(app: &AppHandle, round: u64, leader: &str, account: &str, action: &Value) {
    // Best effort: a follower that misses a hover, a wheel, a key or a history step is not marked behind.
    let quiet = matches!(action["kind"].as_str(), Some("move" | "wheel" | "key" | "nav"));
    // A press on plain text that finds a control in the follower is skipped, not a failure: it did nothing there.
    let plain_press = action["kind"] == "click" && action["target"].is_null();
    // Checked when its turn comes: Stop, pause or off must also cut off what is still waiting.
    if !followers(app, round, leader).iter().any(|f| f == account) {
        return;
    }
    let result = match panel_state(app, account) {
        Panel::Closed => Err("panel belum dibuka"),
        Panel::Asleep => Err("panel sedang tidur"),
        Panel::Awake if agent_busy(app, account) => Err("sedang dipakai agent"),
        Panel::Awake => {
            let shared = app.state::<Shared>();
            // The agent gate's own reservation: no agent command starts while the app types here.
            let result = match (shared.gate.reserve(account), panels::webview(app, account)) {
                (Some(_hold), Some(view)) => {
                    with(app, |s| s.applying.insert(account.to_string(), action.clone()));
                    let result = apply(app, account, &view, action);
                    with(app, |s| {
                        s.applying.remove(account);
                        if action["kind"] == "wheel" {
                            s.driven.insert(account.to_string(), Instant::now());
                        }
                    });
                    result
                }
                _ => Err("sedang dipakai agent"),
            };
            result
        }
    };
    if let Err(why) = result {
        if !quiet && !(plain_press && why == "elemen berbeda jenis") {
            lag(app, account, why);
        }
    }
}

type Queued = (u64, String, Value);
type Typed = Option<(u64, String, Value, Instant)>;

/// One action from a leader. Typed text waits for a short pause and always goes out before the next other action.
fn handle(app: &AppHandle, typed: &mut Typed, (round, from, action): Queued) {
    let kind = action["kind"].as_str().unwrap_or("").to_string();
    // Only hover is passive. A wheel is a deliberate act on that panel: it takes the lead like a click does, so a
    // scroll works before anything was clicked and in a panel that was not the leader.
    let passive = kind == "move";
    let flush = |typed: &mut Typed| {
        if let Some((round, from, action, _)) = typed.take() {
            send(app, round, &from, &action);
        }
    };
    let same_field = typed.as_ref().is_some_and(|(_, p, a, _)| *p == from && kind == "fill" && a["target"] == action["target"]);
    if !same_field && !passive {
        flush(typed);
    }
    // Hover never moves the lead; only the leader's own is repeated.
    let led = with(app, |s| {
        if s.round != round || !s.enabled || s.paused || s.lagging.contains_key(&from) {
            return None;
        }
        if passive {
            return Some((false, s.leader.as_deref() == Some(from.as_str())));
        }
        let moved = s.leader.as_deref() != Some(from.as_str());
        s.leader = Some(from.clone());
        Some((moved, true))
    });
    let Some((moved, true)) = led else { return };
    if moved {
        panels::changed(app);
    }
    match kind.as_str() {
        "fill" => *typed = Some((round, from, action, Instant::now() + FILL_PAUSE)),
        "click" | "select" | "enter" | "escape" | "move" | "wheel" | "mouse" | "drag" | "key" | "nav" => send(app, round, &from, &action),
        _ => {}
    }
}

/// Hover and wheel arrive faster than a follower can follow: of a run from one leader only the last position
/// (and the sum of the wheel) is sent, and nothing else is reordered.
fn coalesce(items: impl Iterator<Item = Queued>) -> Vec<Queued> {
    let mut out: Vec<Queued> = vec![];
    for item in items {
        if let Some(last) = out.last_mut() {
            let same = last.0 == item.0 && last.1 == item.1 && last.2["kind"] == item.2["kind"];
            // A newer value of the same field replaces the one not yet typed.
            if same && (item.2["kind"] == "move" || (item.2["kind"] == "fill" && last.2["target"] == item.2["target"])) {
                *last = item;
                continue;
            }
            if same && item.2["kind"] == "wheel" {
                for axis in ["dx", "dy"] {
                    last.2[axis] = json!(last.2[axis].as_f64().unwrap_or(0.0) + item.2[axis].as_f64().unwrap_or(0.0));
                }
                continue;
            }
        }
        out.push(item);
    }
    out
}

/// Followers that were behind only because the app could not reach them (closed, asleep, an agent) come back
/// by themselves once they can be reached. Anything about the page itself stays until "Ikutkan lagi".
fn recover(app: &AppHandle) {
    const TRANSIENT: [&str; 5] = ["panel belum dibuka", "panel sedang tidur", "sedang dipakai agent", "penangkap input gagal dipasang", "muat ulang atau beranda tidak dijalankan"];
    let waiting: Vec<String> = with(app, |s| s.lagging.iter().filter(|(_, why)| TRANSIENT.contains(why)).map(|(id, _)| id.clone()).collect());
    let mut any = false;
    for id in waiting {
        if matches!(panel_state(app, &id), Panel::Awake) && !agent_busy(app, &id) {
            any |= with(app, |s| s.lagging.remove(&id).is_some());
        }
    }
    if any {
        reconcile(app);
        panels::changed(app);
    }
}

fn worker(app: AppHandle, actions: Receiver<Queued>) {
    let mut typed: Typed = None;
    let mut checked = Instant::now();
    loop {
        let wait = typed.as_ref().map_or(Duration::from_millis(50), |t| t.3.saturating_duration_since(Instant::now()).min(Duration::from_millis(50)));
        match actions.recv_timeout(wait) {
            Ok(first) => {
                let batch = coalesce(std::iter::once(first).chain(std::iter::from_fn(|| actions.try_recv().ok())));
                for item in batch {
                    handle(&app, &mut typed, item);
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        if typed.as_ref().is_some_and(|t| Instant::now() >= t.3) {
            if let Some((round, from, action, _)) = typed.take() {
                send(&app, round, &from, &action);
            }
        }
        // Panels opened or woken after the start get the capture too.
        if checked.elapsed() > Duration::from_secs(1) {
            checked = Instant::now();
            if with(&app, |s| s.enabled) {
                recover(&app);
                reconcile(&app);
            }
        }
    }
}

/// `reload` and `home` of the leading panel (or of any synced panel before there is a leader) also run in the
/// synced followers that are open and awake. A control on a follower acts on that follower only.
pub fn mirror_panel_action(app: &AppHandle, source: &str, action: &str) {
    if !matches!(action, "reload" | "home") {
        return;
    }
    let Some(round) = with(app, |s| (s.enabled && s.accounts.iter().any(|a| a == source) && s.leader.as_deref().is_none_or(|l| l == source)).then_some(s.round)) else { return };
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
        // By position the app may press another element than the one the leader pressed.
        assert!(is_echo(&click, &json!({ "kind": "click", "target": { "tag": "BUTTON", "name": "Hapus" } })));
        assert!(is_echo(&click, &json!({ "kind": "escape" })));
        assert!(!is_echo(&json!({ "kind": "fill", "value": "abc" }), &json!({ "kind": "escape" })));
        let fill = json!({ "kind": "fill", "value": "abc" });
        assert!(is_echo(&fill, &fill));
        assert!(!is_echo(&fill, &json!({ "kind": "fill", "value": "abcd" })));
        assert!(!is_echo(&fill, &json!({ "kind": "down" })));
        assert!(!is_echo(&fill, &json!({ "kind": "click" })));
        let enter = json!({ "kind": "enter", "value": "abc" });
        assert!(is_echo(&enter, &enter));
        assert!(is_echo(&enter, &json!({ "kind": "fill", "value": "abc\n" })));
        assert!(!is_echo(&enter, &json!({ "kind": "fill", "value": "xyz" })));
        // Hover and wheel are never a follower's own intent while the app drives it.
        for kind in ["move", "wheel"] {
            assert!(is_echo(&fill, &json!({ "kind": kind })));
        }
        assert!(is_echo(&json!({ "kind": "key" }), &json!({ "kind": "key" })));
        assert!(is_echo(&json!({ "kind": "drag" }), &json!({ "kind": "mouse" })));
    }

    fn item(from: &str, value: Value) -> Queued {
        (1, from.into(), value)
    }

    #[test]
    fn only_harmless_keys_are_pressed_for_the_leader() {
        for ok in [("Tab", 0, 9), ("ArrowDown", 0, 40), (" ", 0, 32), ("a", 2, 65), ("A", 4, 65), ("f", 2, 70), ("ArrowLeft", 2, 37), ("Tab", 8, 9)] {
            assert!(key_allowed(ok.0, ok.1, ok.2), "{ok:?}");
        }
        for no in [("Delete", 0, 46), ("Backspace", 0, 8), ("x", 0, 88), ("a", 0, 65), ("Enter", 0, 13), ("w", 2, 87), ("p", 2, 80), ("s", 2, 83), ("r", 2, 82), ("n", 2, 78), ("t", 2, 84), ("Delete", 2, 46),
            ("Backspace", 2, 8), ("z", 2, 90), ("c", 2, 67), ("v", 2, 86), ("a", 1, 65), ("F5", 0, 116), ("F12", 0, 123), ("F", 0, 70), ("a", 10, 65), ("A", 12, 65), ("ArrowLeft", 10, 37),
            ("a", 2, 66), ("Tab", 0, 40), (" ", 0, 13)] {
            assert!(!key_allowed(no.0, no.1, no.2), "{no:?}");
        }
    }

    #[test]
    fn a_run_of_hovers_and_wheels_is_one_action_and_nothing_is_reordered() {
        let moves = |x: f64| json!({ "kind": "move", "fx": x });
        let wheel = |dy: f64| json!({ "kind": "wheel", "dx": 0.0, "dy": dy });
        let batch = coalesce(vec![item("a", moves(0.1)), item("a", moves(0.2)), item("a", json!({ "kind": "click" })), item("a", moves(0.3)), item("b", moves(0.4)), item("b", wheel(10.0)), item("b", wheel(5.0))].into_iter());
        let shape: Vec<(String, String)> = batch.iter().map(|(_, from, a)| (from.clone(), a["kind"].as_str().unwrap().to_string())).collect();
        assert_eq!(shape, [("a", "move"), ("a", "click"), ("a", "move"), ("b", "move"), ("b", "wheel")].map(|(a, b)| (a.to_string(), b.to_string())));
        assert_eq!(batch[0].2["fx"], 0.2);
        let fill = |name: &str, value: &str| json!({ "kind": "fill", "target": { "name": name }, "value": value });
        let typed = coalesce(vec![item("a", fill("x", "a")), item("a", fill("x", "ab")), item("a", fill("y", "c")), item("a", json!({ "kind": "enter" })), item("a", fill("y", "d"))].into_iter());
        let values: Vec<&str> = typed.iter().filter_map(|(_, _, a)| a["value"].as_str()).collect();
        assert_eq!(values, ["ab", "c", "d"]);
        assert_eq!(batch[4].2["dy"], 15.0);
    }
}
