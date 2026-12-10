//! The panels as the agent gate sees them. All decisions are in `rj_core::gate`; this file only carries
//! out an already permitted action. The engine's DevTools protocol is called inside the process (no port),
//! with fixed methods and app-written scripts only: a caller can never name a method or send a script.

use crate::commands;
use crate::panels::{self, lock, AgentGuard, Shared};
use crate::engine;
use base64::Engine;
use rj_core::agentlog::Entry;
use rj_core::gate::{Action, Denial, Host, Manage, Page, Presence, Reason};
use rj_core::protocol::{self, Source};
use rj_core::sites::Site;
use rj_core::store::State;
use serde_json::{json, Value};
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, LogicalPosition, Manager};
use crate::engine::View;

/// How long after an agent action a download of that panel still counts as caused by the agent.
/// shortcut: a page that waits longer than this saves into the normal download folder like any page.
const DOWNLOAD_GRACE: Duration = Duration::from_secs(3);

pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// One request line from a transport. The reply is `{"ok": …}` or `{"denied": code, "message": …}`.
pub fn serve_line(app: &AppHandle, source: &Source, line: &str) -> Value {
    let shared = app.state::<Shared>();
    protocol::serve(&shared.gate, &AppHost { app, shared: shared.inner() }, source, line)
}

/// Straight into the gate, without a transport: the test build's second caller.
#[cfg(feature = "e2e")]
pub fn call(app: &AppHandle, agent: &str, tool: &str, panel: Option<&str>, args: &Value) -> Value {
    let shared = app.state::<Shared>();
    protocol::reply(shared.gate.call(&AppHost { app, shared: shared.inner() }, agent, tool, panel, args))
}

/// The same, for the holder of a lease on the panel (a workflow run): see `Gate::call_held`.
pub fn call_held(app: &AppHandle, agent: &str, lease: u64, tool: &str, panel: Option<&str>, args: &Value) -> Value {
    let shared = app.state::<Shared>();
    protocol::reply(shared.gate.call_held(&AppHost { app, shared: shared.inner() }, agent, lease, tool, panel, args))
}

struct AppHost<'a> {
    app: &'a AppHandle,
    shared: &'a Shared,
}

impl Host for AppHost<'_> {
    fn data(&self) -> State {
        lock(&self.shared.store).state.clone()
    }
    fn sites(&self) -> &[Site] {
        &self.shared.sites
    }
    fn download_dir(&self) -> String {
        self.shared.download_dir().to_string_lossy().into_owned()
    }
    fn startup_folders(&self) -> Option<Vec<PathBuf>> {
        panels::startup_folders()
    }
    fn manage(&self, account: Option<&str>, command: &Manage) -> Result<Value, Denial> {
        manage(self.app, self.shared, account.unwrap_or(""), command).map_err(Denial::failed)
    }
    fn log(&self, entry: Entry) -> Result<(), String> {
        lock(&self.shared.agent_log).as_mut().ok_or("log agent tidak terbuka")?.add(&entry).map_err(|e| e.to_string())
    }
    fn now(&self) -> u64 {
        now()
    }
    fn presence(&self, account: &str) -> Presence {
        match lock(&self.shared.live).panels.get(account) {
            None => Presence::Closed,
            Some(p) if !p.ready => Presence::Closed,
            Some(p) if p.asleep => Presence::Asleep,
            Some(_) => Presence::Open,
        }
    }
    fn page(&self, account: &str) -> Result<Page, Denial> {
        let view = view(self.app, account)?;
        let found = World::open(&view)?.eval(&script(PAGE_CHECK))?;
        // Anything unexpected counts as "needs the user".
        Ok(Page { url: found["url"].as_str().unwrap_or("").to_string(), needs_user: found["needsUser"] != json!(false) })
    }
    fn run(&self, account: &str, action: &Action, cancelled: &dyn Fn() -> bool) -> Result<Value, Denial> {
        let view = view(self.app, account)?;
        if action.reads() {
            return perform(self.app, account, &view, action, cancelled);
        }
        // While an agent acts, the page cannot save a file anywhere but the folder of a `download` call.
        let folder = match action {
            Action::Download { folder, .. } => Some(folder.clone().unwrap_or_else(|| self.shared.download_dir())),
            _ => None,
        };
        if let Some(panel) = lock(&self.shared.live).panels.get_mut(account) {
            panel.agent_guard = Some(AgentGuard { folder, taken: None, until: None });
        }
        let result = perform(self.app, account, &view, action, cancelled);
        if let Some(guard) = lock(&self.shared.live).panels.get_mut(account).and_then(|p| p.agent_guard.as_mut()) {
            guard.until = Some(Instant::now() + DOWNLOAD_GRACE);
            guard.folder = None;
        }
        result
    }
    fn changed(&self) {
        panels::changed(self.app);
    }
}

/// The app commands, through the same code as the shell's own buttons.
fn manage(app: &AppHandle, shared: &Shared, id: &str, command: &Manage) -> Result<Value, String> {
    let _ops = panels::exclusive(&shared.ops);
    let done = json!({ "done": true });
    Ok(match command {
        // The first tab has the account's id.
        Manage::AddAccount { label, site } => {
            let id = commands::create_account(shared, site, label, "", "")?;
            json!({ "account": id, "panel": id })
        }
        Manage::OpenTab { account, site } => {
            // Shown as the shell's "+" shows it: beside the account's panel in the grid, or in its cell when full.
            let (panel, placed, next_to) = lock(&shared.store).change(|s| {
                let tab = s.add_tab(account, site)?;
                let (placed, next_to) = s.open_beside(&tab)?;
                Ok((tab, placed, next_to))
            })?;
            // Opened at once and parked until the shell places it, so the agent can work in it straight away.
            if placed != "none" && panels::ensure_live(app, &panel).and_then(|_| panels::park(app, &panel)).is_err() {
                return Ok(json!({ "panel": panel, "placed": placed, "next_to": next_to, "not_opened": true }));
            }
            match next_to {
                Some(next_to) => json!({ "panel": panel, "placed": placed, "next_to": next_to }),
                None => json!({ "panel": panel, "placed": placed }),
            }
        }
        Manage::CloseTab => {
            panels::close_tab(app, id)?;
            done
        }
        Manage::DeleteAccount => json!({ "done": true, "session_data_removed": panels::delete(app, id)? }),
        // Logout ends the session of every tab of the account, also those the agent never asked for: that stays the user's choice.
        Manage::LogoutAccount if panels::tabs_of(app, id)?.len() > 1 => return Err("Akun panel ini punya beberapa tab yang ikut logout; logout hanya oleh user.".into()),
        Manage::LogoutAccount => json!({ "done": true, "session_data_removed": panels::logout(app, id)? }),
        Manage::SetView { view } => {
            let saved = lock(&shared.store).change(|s| {
                s.set_view(view);
                Ok(s.view.clone())
            })?;
            // The shell places what is on screen. A panel further down the grid is opened here and parked,
            // so that every listed panel can be controlled without anyone scrolling to it.
            let on_screen = |id: &str| lock(&shared.live).panels.get(id).is_some_and(|p| p.visible);
            let not_opened: Vec<&String> = saved
                .panels
                .iter()
                .filter(|id| panels::ensure_live(app, id).and_then(|_| if on_screen(id) { Ok(()) } else { panels::park(app, id) }).is_err())
                .collect();
            match not_opened.is_empty() {
                true => json!({ "view": saved }),
                false => json!({ "view": saved, "not_opened": not_opened }),
            }
        }
        // The gate holds the panel for this command, so no other one starts while it falls asleep.
        Manage::Sleep => panels::sleep(app, id).map(|_| done)?,
        Manage::Wake => panels::wake(app, id).map(|_| done)?,
        Manage::Close => {
            // Off the saved grid first, as the shell's own button does: its next read must not place the panel again.
            lock(&shared.store).change(|s| {
                s.remove_from_view(id);
                Ok(())
            })?;
            panels::close(app, id).map(|_| done)?
        }
        Manage::PanelAction { action } => panels::action(app, id, action).map(|_| done)?,
        Manage::AddCategory { name } => json!({ "category": lock(&shared.store).change(|s| s.add_category(name))? }),
        Manage::RenameCategory { category, name } => lock(&shared.store).change(|s| s.rename_category(category, name)).map(|_| done)?,
        Manage::DeleteCategory { category } => lock(&shared.store).change(|s| s.delete_category(category)).map(|_| done)?,
        Manage::SetCategory { category } => lock(&shared.store).change(|s| s.set_account_category(id, category.as_deref())).map(|_| done)?,
        Manage::TakeTask { agent } => json!({ "task": lock(&shared.store).change(|s| Ok::<_, String>(s.take_task(agent, now())))? }),
        Manage::ListMaterials => json!({ "materials": lock(&shared.store).state.materials.iter()
            .map(|m| json!({ "material": m.id, "name": m.name, "kind": m.kind })).collect::<Vec<_>>() }),
        Manage::GetMaterial { material } => {
            let store = lock(&shared.store);
            let m = store.state.material(material)?;
            json!({ "name": m.name, "kind": m.kind, (if m.kind == "file" { "path" } else { "text" }): m.value })
        }
        Manage::FinishTask { task, ok, result, agent } => lock(&shared.store).change(|s| s.finish_task(task, agent, *ok, result, now())).map(|_| done)?,
    })
}

/// Also asked after the gate's checks: the panel may have been closed and re-created since.
fn view(app: &AppHandle, account: &str) -> Result<View, Denial> {
    let ready = lock(&app.state::<Shared>().live).panels.get(account).is_some_and(|p| p.ready);
    panels::webview(app, account).filter(|_| ready).ok_or_else(|| Denial::failed("Panel sudah ditutup."))
}

/// A JavaScript world of our own in the panel's document: it shares the DOM but not the page's script,
/// so a page cannot change what the app's checks see by replacing built-in functions.
struct World<'a> {
    view: &'a View,
    context: i64,
}

const STALE: &str = "Id elemen sudah tidak berlaku. Ambil snapshot lagi.";

fn devtools(view: &View, method: &'static str, params: Value) -> Result<Value, Denial> {
    engine::devtools(view, method, params).map_err(|e| Denial::failed(format!("Mesin web: {e}")))
}

impl<'a> World<'a> {
    fn open(view: &'a View) -> Result<World<'a>, Denial> {
        let tree = devtools(view, "Page.getFrameTree", json!({}))?;
        let made = devtools(view, "Page.createIsolatedWorld", json!({ "frameId": tree["frameTree"]["frame"]["id"], "worldName": "rj-agent" }))?;
        let context = made["executionContextId"].as_i64().ok_or_else(|| Denial::failed("Halaman belum siap."))?;
        Ok(World { view, context })
    }

    fn raw(&self, expression: &str, by_value: bool) -> Result<Value, Denial> {
        let out = devtools(self.view, "Runtime.evaluate", json!({ "expression": expression, "contextId": self.context, "returnByValue": by_value }))?;
        if out.get("exceptionDetails").is_some() {
            return Err(Denial::failed("Skrip aplikasi gagal di halaman ini."));
        }
        Ok(out["result"].clone())
    }

    fn eval(&self, expression: &str) -> Result<Value, Denial> {
        Ok(self.raw(expression, true)?["value"].clone())
    }
}

/// Data: the text of every table on a panel's page, read in our own world. Capped so a huge page cannot stall the app.
pub fn read_tables(app: &AppHandle, account: &str) -> Result<Vec<Vec<Vec<String>>>, String> {
    const TABLES: &str = r#"[...document.querySelectorAll('table')].slice(0, 20)
  .map(t => [...t.rows].slice(0, 5000).map(r => [...r.cells].slice(0, 100).map(c => c.innerText.replace(/\s+/g, ' ').trim().slice(0, 2000))))
  .filter(rows => rows.some(cells => cells.length))"#;
    let view = view(app, account).map_err(|d| d.message)?;
    #[cfg(target_os = "android")]
    {
        // shortcut: tanpa dunia terisolasi di Android, skrip halaman bisa mengubah prototipe; pindah ke addDocumentStartJavaScript di tahap 3
        serde_json::from_str(&view.evaluate(TABLES)?).map_err(|e| e.to_string())
    }
    #[cfg(not(target_os = "android"))]
    {
        let world = World::open(&view).map_err(|d| d.message)?;
        serde_json::from_value(world.eval(TABLES).map_err(|d| d.message)?).map_err(|e| e.to_string())
    }
}

/// Elements are searched through open shadow roots too. A closed shadow root or a cross-site frame
/// cannot be seen from here.
const HELPERS: &str = r#"
const all = (root, out) => { for (const n of root.querySelectorAll('*')) { out.push(n); if (n.shadowRoot) all(n.shadowRoot, out); } return out; };
const visible = n => { const r = n.getBoundingClientRect(); return r.width > 1 && r.height > 1 && n.checkVisibility({ opacityProperty: true, visibilityProperty: true }); };
const autocomplete = n => (n.getAttribute('autocomplete') || '').toLowerCase();
const secret = n => n.tagName === 'INPUT' && (n.type === 'password' || /one-time-code|current-password|new-password|(^|\s)cc-/.test(autocomplete(n)));
const widget = n => n.tagName === 'IFRAME' && /recaptcha|hcaptcha\.com|challenges\.cloudflare\.com|arkoselabs|funcaptcha/i.test(n.src);
const pageText = () => !document.body ? '' : [document.body.innerText, ...all(document, []).filter(n => n.shadowRoot).flatMap(n => [...n.shadowRoot.children].filter(c => !/^(STYLE|SCRIPT|TEMPLATE)$/.test(c.tagName) && visible(c)).map(c => c.innerText || ''))].join('\n');
const focused = () => { let n = document.activeElement; while (n && n.shadowRoot && n.shadowRoot.activeElement) n = n.shadowRoot.activeElement; return n; };
"#;

/// The current address, and whether the page shows a verification (CAPTCHA), which is the user's.
const PAGE_CHECK: &str = "return { url: location.href, needsUser: all(document, []).some(n => widget(n) && visible(n)) };";

/// Never includes hidden fields, secret fields' values, link addresses or URL queries. The agent may fill
/// secret fields, but what already is in one is not read back.
const SNAPSHOT: &str = r#"
const wanted = 'a[href],button,input:not([type=hidden]),select,textarea,summary,audio,video,[role=button],[role=link],[role=checkbox],[role=switch],[role=radio],[role=option],[role=combobox],[role=tab],[role=menuitem],[role=menuitemcheckbox],[role=menuitemradio],[contenteditable=""],[contenteditable=true]';
const nodes = all(document, []);
const semantic = new Set(nodes.filter(n => n.matches(wanted) && (visible(n) || (n.tagName === 'INPUT' && n.type === 'file'))));
// Many sites build buttons, date and time fields, dropdown items and switches from plain divs that only show a
// pointer. The outermost such element counts, and an element with its own text (an item in a pointer list),
// but not one inside a real control, and not a wrapper around another listed element.
const pointer = n => !!n && n.nodeType === 1 && getComputedStyle(n).cursor === 'pointer';
const ownText = n => [...n.childNodes].some(c => c.nodeType === 3 && c.textContent.trim());
const loose = nodes.filter(n => !semantic.has(n) && !(n.parentElement && n.parentElement.closest(wanted)) && pointer(n) && (!pointer(n.parentElement) || ownText(n)) && visible(n));
const clickable = new Set(loose.filter(n => !loose.some(m => m !== n && n.contains(m)) && ![...semantic].some(m => n.contains(m))));
// File fields and download links stay past the limit: a workflow picks the only field and the newest link.
const kept = n => (n.tagName === 'INPUT' && n.type === 'file') || (n.tagName === 'A' && n.hasAttribute('download'));
const list = nodes.filter(n => semantic.has(n) || clickable.has(n)).filter((n, i) => i < 300 || kept(n));
// The text next to a control without a label of its own (a checkbox or switch whose name is a generated id).
const near = n => { for (let p = n.parentElement, i = 0; p && i < 5; p = p.parentElement, i++) { const t = (p.innerText || '').trim(); if (t) return t; } return ''; };
// An element keeps its id for as long as its document lives, and a number is never used for a second element
// of this panel: another caller's snapshot cannot make an id point somewhere else.
const known = globalThis.rjIds || (globalThis.rjIds = new WeakMap());
let next = Math.max(first, globalThis.rjNext || 0);
const byId = new Map();
const ids = list.map(n => { let id = known.get(n); if (!id) known.set(n, id = 'e' + (++next)); byId.set(id, n); return id; });
globalThis.rjNext = next;
globalThis.rjById = byId;
const short = s => String(s || '').replace(/\s+/g, ' ').trim().slice(0, 120);
const elements = list.map((n, i) => {
  const item = { element: ids[i], tag: n.tagName.toLowerCase() };
  if (n.type) item.type = n.type;
  item.name = short(n.getAttribute('aria-label') || (n.labels && n.labels[0] && n.labels[0].innerText) || (/^(INPUT|SELECT|TEXTAREA)$/.test(n.tagName) ? n.placeholder || n.name || n.id : n.innerText || n.title || (n.querySelector('img[alt]:not([alt=""])') || {}).alt || (n.querySelector('svg title') || {}).textContent || n.id || n.getAttribute('data-testid')));
  if (!secret(n) && (n.tagName === 'TEXTAREA' || n.tagName === 'SELECT' || (n.tagName === 'INPUT' && /^(text|search|email|url|tel|number|date)$/.test(n.type)))) item.value = short(n.value);
  if (n.getAttribute('role')) item.role = n.getAttribute('role');
  const state = n.type === 'checkbox' || n.type === 'radio' ? n : n.hasAttribute('aria-checked') ? n : clickable.has(n) && n.querySelector('input[type=checkbox],input[type=radio],[aria-checked]');
  if (state) item.checked = state.tagName === 'INPUT' ? state.checked : state.getAttribute('aria-checked') === 'true';
  if (state && (!item.name || item.name === short(n.id))) item.name = short(near(n));
  if (n.disabled || n.getAttribute('aria-disabled') === 'true') item.disabled = true;
  if (n.tagName === 'A' && n.hasAttribute('download')) item.download = true;
  return item;
});
// What only a picture would show otherwise: progress bars and live notices, and what cannot be read at all.
const status = all(document, []).filter(n => n.matches('progress,meter,[role=progressbar],[role=status],[role=alert],[aria-busy=true]') && visible(n)).slice(0, 20).map(n => {
  const item = { role: n.getAttribute('role') || (n.getAttribute('aria-busy') === 'true' ? 'busy' : n.tagName.toLowerCase()), name: short(n.getAttribute('aria-label') || n.innerText) };
  if (n.tagName === 'PROGRESS' || n.tagName === 'METER') { if (n.hasAttribute('value')) item.value = n.value; item.max = n.max; }
  else if (n.hasAttribute('aria-valuenow')) { item.value = short(n.getAttribute('aria-valuetext') || n.getAttribute('aria-valuenow')); item.max = short(n.getAttribute('aria-valuemax') || '100'); }
  return item;
});
const unseen = {};
for (const [key, tag] of [['canvas', 'CANVAS'], ['iframe', 'IFRAME']]) { const count = all(document, []).filter(n => n.tagName === tag && visible(n)).length; if (count) unseen[key] = count; }
return { url: location.origin + location.pathname, title: short(document.title), text: pageText().slice(0, 20000), elements, next, ...(status.length && { status }), ...(Object.keys(unseen).length && { unseen }) };
"#;

const MEDIA: &str = r#"
const source = n => { try { return new URL(n.currentSrc || n.src, location.href).origin; } catch { return ''; } };
const found = all(document, []).filter(n => /^(VIDEO|AUDIO|IMG)$/.test(n.tagName));
return { total: found.length, media: found.slice(0, 100).map(n => n.tagName === 'IMG'
  ? { kind: 'img', origin: source(n), alt: String(n.alt || '').slice(0, 120), width: n.naturalWidth, height: n.naturalHeight }
  : { kind: n.tagName.toLowerCase(), origin: source(n), duration: Number.isFinite(n.duration) ? n.duration : null, paused: n.paused, ready: n.readyState >= 3, ended: n.ended, time: Math.round(n.currentTime), width: n.videoWidth || 0, height: n.videoHeight || 0 }) };
"#;

const CLICK_TARGET: &str = r#"
const fileInput = e => !!e && e.tagName === 'INPUT' && e.type === 'file';
const label = n.closest('label');
// A click on text inside a pointer area also reaches that area: no area that holds a file input.
let zone = false;
for (let p = n; p && !zone && (p === n || getComputedStyle(p).cursor === 'pointer'); p = p.parentElement) zone = !!p.querySelector('input[type=file]');
if (fileInput(n) || fileInput(label && label.control) || zone) return { refuse: 'Tombol pilih file tidak diklik agent. Pakai upload_file.' };
n.scrollIntoView({ block: 'center', inline: 'center', behavior: 'instant' });
const r = n.getBoundingClientRect();
if (r.width < 1 || r.height < 1) return { refuse: 'Elemen tidak terlihat.' };
const x = r.x + r.width / 2, y = r.y + r.height / 2;
let hit = document.elementFromPoint(x, y);
while (hit && hit.shadowRoot) { const inner = hit.shadowRoot.elementFromPoint(x, y); if (!inner || inner === hit) break; hit = inner; }
if (!hit || !(n === hit || n.contains(hit) || (n.labels && [...n.labels].some(l => l.contains(hit))))) return { refuse: 'Elemen tertutup elemen lain.' };
return { x, y };
"#;

const FOCUS_FOR_TYPING: &str = r#"
const textual = n.tagName === 'TEXTAREA' || n.isContentEditable || (n.tagName === 'INPUT' && /^(text|search|email|url|tel|number|password)$/.test(n.type));
if (!textual || n.disabled || n.readOnly) return { refuse: 'Elemen itu tidak bisa diketik.' };
n.focus();
if (n.select) n.select(); else getSelection().selectAllChildren(n);
if (focused() !== n) return { refuse: 'Fokus pindah ke elemen lain; tidak diketik.' };
return {};
"#;

fn script(body: &str) -> String {
    format!("(() => {{{HELPERS}{body}}})()")
}

/// JavaScript that leaves element `id` of the last snapshot in `n`, or returns `{stale: true}`.
fn with_element(id: &str, body: &str) -> String {
    let index = id.trim_start_matches('e').parse::<usize>().unwrap_or(0);
    script(&format!("const n = globalThis.rjById && globalThis.rjById.get('e{index}'); if (!n || !n.isConnected) return {{ stale: true }};{body}"))
}

/// The world of the last snapshot of this panel. It dies with its document, so an old id never
/// reaches an element of another page.
fn snapshot_world<'a>(app: &AppHandle, account: &str, view: &'a View) -> Result<World<'a>, Denial> {
    let context = lock(&app.state::<Shared>().live).panels.get(account).and_then(|p| p.snapshot_context);
    context.map(|context| World { view, context }).ok_or_else(|| Denial::failed(STALE))
}

/// Run a script on a snapshot element. The script returns `{refuse: "…"}` to stop.
fn on_element(world: &World, id: &str, body: &str) -> Result<Value, Denial> {
    let value = world.eval(&with_element(id, body)).map_err(|_| Denial::failed(STALE))?;
    if value["stale"] == json!(true) {
        return Err(Denial::failed(STALE));
    }
    match value["refuse"].as_str() {
        Some(why) => Err(Denial::failed(why)),
        None => Ok(value),
    }
}

/// A real click at the element's centre, refused when something else would receive it.
fn click(app: &AppHandle, account: &str, view: &View, id: &str) -> Result<(), Denial> {
    let at = on_element(&snapshot_world(app, account, view)?, id, CLICK_TARGET)?;
    for kind in ["mousePressed", "mouseReleased"] {
        devtools(view, "Input.dispatchMouseEvent", json!({ "type": kind, "x": at["x"], "y": at["y"], "button": "left", "clickCount": 1 }))?;
    }
    Ok(())
}

fn press(view: &View, key: &str) -> Result<(), Denial> {
    let (name, number, text): (&str, u32, &str) = match key {
        "Enter" => ("Enter", 13, "\r"),
        "Tab" => ("Tab", 9, ""),
        "Escape" => ("Escape", 27, ""),
        "Backspace" => ("Backspace", 8, ""),
        "Delete" => ("Delete", 46, ""),
        "ArrowLeft" => ("ArrowLeft", 37, ""),
        "ArrowUp" => ("ArrowUp", 38, ""),
        "ArrowRight" => ("ArrowRight", 39, ""),
        "ArrowDown" => ("ArrowDown", 40, ""),
        "PageUp" => ("PageUp", 33, ""),
        "PageDown" => ("PageDown", 34, ""),
        "End" => ("End", 35, ""),
        "Home" => ("Home", 36, ""),
        "Space" => (" ", 32, " "),
        _ => return Err(Denial::failed("Tombol tidak dikenal.")),
    };
    let mut down = json!({ "type": if text.is_empty() { "rawKeyDown" } else { "keyDown" }, "key": name, "code": key, "windowsVirtualKeyCode": number });
    if !text.is_empty() {
        down["text"] = json!(text);
    }
    devtools(view, "Input.dispatchKeyEvent", down)?;
    devtools(view, "Input.dispatchKeyEvent", json!({ "type": "keyUp", "key": name, "code": key, "windowsVirtualKeyCode": number }))?;
    Ok(())
}

/// Sleep in small steps so that Stop ends a wait quickly.
fn pause(cancelled: &dyn Fn() -> bool) -> Result<(), Denial> {
    std::thread::sleep(Duration::from_millis(200));
    if cancelled() {
        return Err(Reason::Stopped.into());
    }
    Ok(())
}

/// PNG of a panel. The engine cannot capture a hidden panel, so a hidden one is shown far outside the
/// window just for the capture (spike S3): the user sees nothing change.
fn screenshot(app: &AppHandle, account: &str, view: &View, max_edge: Option<u32>) -> Result<Value, Denial> {
    let shared = app.state::<Shared>();
    // The shell must not move this panel meanwhile. Shared: other panels may be captured at the same time.
    let _ops = shared.ops.read().unwrap_or_else(|poisoned| poisoned.into_inner());
    // A parked panel is shown (outside the window) already.
    let visible = lock(&shared.live).panels.get(account).is_some_and(|p| p.visible || p.parked);
    // The small JPEG when asked; the full PNG otherwise, and also if the small one cannot be made.
    let capture = || -> Result<Value, String> {
        if let Some(jpeg) = max_edge.and_then(|edge| small_jpeg(view, edge).ok()) {
            return Ok(json!({ "jpeg_base64": jpeg }));
        }
        engine::capture_png(view).map(|png| json!({ "png_base64": base64::engine::general_purpose::STANDARD.encode(png) }))
    };
    let picture = if visible {
        capture()
    } else {
        let shown = view.set_position(LogicalPosition::new(-20000.0, 0.0)).and_then(|_| view.show()).map_err(|e| e.to_string());
        let picture = shown.and_then(|_| capture());
        view.hide().map_err(|e| Denial::failed(e.to_string()))?;
        picture
    };
    picture.map_err(|e| Denial::failed(format!("Gambar panel gagal: {e}")))
}

/// The visible part of the page as base64 JPEG, scaled by the engine so its long side is at most `edge` pixels.
fn small_jpeg(view: &View, edge: u32) -> Result<String, String> {
    let metrics = engine::devtools(view, "Page.getLayoutMetrics", json!({}))?;
    let css = &metrics["cssVisualViewport"];
    let number = |v: &Value| v.as_f64().filter(|n| n.is_finite()).ok_or_else(|| "ukuran halaman tidak diketahui".to_string());
    let (width, height) = (number(&css["clientWidth"])?, number(&css["clientHeight"])?);
    let ratio = number(&metrics["visualViewport"]["clientWidth"])? / width; // device pixels per CSS pixel
    let scale = (f64::from(edge) / (width.max(height) * ratio)).min(1.0);
    let clip = json!({ "x": number(&css["pageX"])?, "y": number(&css["pageY"])?, "width": width, "height": height, "scale": scale });
    let out = engine::devtools(view, "Page.captureScreenshot", json!({ "format": "jpeg", "quality": 80, "clip": clip }))?;
    out["data"].as_str().map(str::to_string).ok_or_else(|| "gambar kosong".to_string())
}

/// Click, then wait for the one download it causes. It lands in the granted folder (see `AgentGuard`).
/// A call that ends without the finished file (Stop, withdrawn permission, timeout) cancels the transfer.
fn download(app: &AppHandle, account: &str, view: &View, element: &str, cancelled: &dyn Fn() -> bool) -> Result<Value, Denial> {
    let mut result = click(app, account, view, element).and_then(|_| await_download(app, account, cancelled));
    if let Err(denial) = &mut result {
        let (handle, id) = (app.clone(), account.to_string());
        let aborted = engine::cancel_download(view, move || {
            let shared = handle.state::<Shared>();
            let mut live = lock(&shared.live);
            let guard = live.panels.get_mut(&id)?.agent_guard.as_mut()?;
            guard.folder = None; // nothing new starts in the agent's folder
            guard.taken
        });
        if let Err(err) = aborted {
            panels::notice(app, format!("Unduhan agent mungkin masih berjalan, gagal dibatalkan: {err}"));
            denial.message.push_str(" Unduhan gagal dibatalkan dan mungkin masih berjalan.");
        }
    }
    result
}

fn await_download(app: &AppHandle, account: &str, cancelled: &dyn Fn() -> bool) -> Result<Value, Denial> {
    let shared = app.state::<Shared>();
    let start = Instant::now();
    loop {
        let taken = lock(&shared.live).panels.get(account).and_then(|p| p.agent_guard.as_ref()).and_then(|g| g.taken);
        match taken.and_then(|id| lock(&shared.store).state.downloads.iter().find(|d| d.id == id).cloned()) {
            Some(entry) if entry.status == "done" => {
                let bytes = std::fs::metadata(&entry.file).map(|m| m.len()).map_err(|e| Denial::failed(e.to_string()))?;
                return Ok(json!({ "file": entry.file, "bytes": bytes }));
            }
            Some(entry) if entry.status == "failed" => return Err(Denial::failed("Unduhan gagal.")),
            Some(_) if start.elapsed() > Duration::from_secs(60) => return Err(Denial::failed("Unduhan belum selesai sesudah 60 detik.")),
            None if start.elapsed() > Duration::from_secs(10) => return Err(Denial::failed("Klik itu tidak memulai unduhan.")),
            _ => pause(cancelled)?,
        }
    }
}

fn perform(app: &AppHandle, account: &str, view: &View, action: &Action, cancelled: &dyn Fn() -> bool) -> Result<Value, Denial> {
    let done = json!({ "done": true });
    Ok(match action {
        Action::Snapshot => {
            let world = World::open(view)?;
            let first = lock(&app.state::<Shared>().live).panels.get(account).map_or(0, |p| p.next_element);
            let mut value = world.eval(&script(&format!("const first = {first};{SNAPSHOT}")))?;
            let next = value.as_object_mut().and_then(|v| v.remove("next")).and_then(|n| n.as_u64());
            if let Some(panel) = lock(&app.state::<Shared>().live).panels.get_mut(account) {
                panel.snapshot_context = Some(world.context);
                panel.next_element = next.map_or(first, |n| n as u32);
            }
            value
        }
        Action::Screenshot { max_edge } => screenshot(app, account, view, *max_edge)?,
        Action::MediaInfo => World::open(view)?.eval(&script(MEDIA))?,
        Action::WaitFor { text, ms } => {
            let needle = serde_json::to_string(text).map_err(|e| Denial::failed(e.to_string()))?;
            let expression = script(&format!("return pageText().includes({needle});"));
            let start = Instant::now();
            loop {
                // A new world each time: the page may have navigated.
                if World::open(view).and_then(|w| w.eval(&expression)).is_ok_and(|v| v == json!(true)) {
                    break json!({ "found": true });
                }
                if start.elapsed() >= Duration::from_millis(*ms) {
                    break json!({ "found": false });
                }
                pause(cancelled)?;
            }
        }
        Action::Click { element } => {
            click(app, account, view, element)?;
            done
        }
        Action::Type { element, text } => {
            on_element(&snapshot_world(app, account, view)?, element, FOCUS_FOR_TYPING)?;
            // The text may be a password, code or card number: no engine message that might quote it.
            devtools(view, "Input.insertText", json!({ "text": text })).map_err(|_| Denial::failed("Teks tidak bisa diketik."))?;
            done
        }
        Action::Press { key } => {
            press(view, key)?;
            done
        }
        Action::Navigate { url } => {
            let out = devtools(view, "Page.navigate", json!({ "url": url.as_str() }))?;
            if let Some(error) = out["errorText"].as_str() {
                return Err(Denial::failed(format!("Halaman tidak bisa dimuat: {error}")));
            }
            let start = Instant::now();
            loop {
                pause(cancelled)?;
                if World::open(view).and_then(|w| w.eval("document.readyState")).is_ok_and(|v| v == json!("complete")) {
                    break done;
                }
                if start.elapsed() > Duration::from_secs(20) {
                    return Err(Denial::failed("Halaman belum selesai dimuat sesudah 20 detik."));
                }
            }
        }
        Action::Upload { element, file } => {
            let world = snapshot_world(app, account, view)?;
            let found = on_element(&world, element, "return { file: n.tagName === 'INPUT' && n.type === 'file' && !n.disabled };")?;
            if found["file"] != json!(true) {
                return Err(Denial::failed("Elemen itu bukan tombol pilih file."));
            }
            let object = world.raw(&with_element(element, "return n;"), false)?;
            devtools(view, "DOM.setFileInputFiles", json!({ "files": [file], "objectId": object["objectId"] }))?;
            done
        }
        Action::Download { element, .. } => download(app, account, view, element, cancelled)?,
    })
}
