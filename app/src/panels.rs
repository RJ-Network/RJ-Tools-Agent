//! Panel lifecycle: one native webview per live tab, all in one web engine data folder. A panel is a tab: the
//! `account` these functions take is a tab id, and an account's tabs share its profile (one login session).
//!
//! Locking: engine callbacks run on the UI thread and take `store` or `live` briefly. So neither lock may
//! be held while calling into a webview. `ops` serialises lifecycle commands and is never taken by callbacks.
//! Screenshots share it (`read`), so several panels can be captured at once while no lifecycle command runs.

use crate::sync;
use crate::engine::{self, Accepted};
use rj_core::agentlog::Log;
use rj_core::gate::Gate;
use rj_core::policy;
use rj_core::sites::Site;
use rj_core::store::{profile_bytes, Store};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Mutex, MutexGuard, RwLock, RwLockWriteGuard};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tauri::webview::{NewWindowResponse, PageLoadEvent, WebviewBuilder};
use tauri::{AppHandle, LogicalPosition, LogicalSize, Manager, Url, WebviewUrl};
use crate::engine::View;

pub const SHELL: &str = "shell";

#[derive(Default)]
pub struct Panel {
    pub label: String,
    pub origin: String,
    /// The engine rules are in place. Until then the panel does not exist for agents.
    pub ready: bool,
    pub asleep: bool,
    pub visible: bool,
    /// Not on screen but shown far outside the window, because it is part of the grid: the engine holds back
    /// input and timers of a hidden panel, and then controlling it silently does nothing.
    pub parked: bool,
    /// Its own place off the screen while `parked` (see `policy::free_spot`).
    pub spot: usize,
    /// Visible part of the panel in physical pixels (left, top, right, bottom of its own window); `None`: all of it.
    pub clip: Option<[i32; 4]>,
    /// Where the grid last put it (logical x, y, w, h, and the window's scale then). Trusted only while `visible`:
    /// everything else that moves or hides a panel also clears `visible`.
    pub bounds: Option<[f64; 5]>,
    /// The panel's own window (Windows), read once when it is first shown: scrolling moves it directly.
    pub host: Option<isize>,
    /// Address of a blocked popup the user may open in this panel. Kept in memory only.
    pub popup: Option<Url>,
    /// Start times of this panel's recent downloads, for the rate limit.
    recent_downloads: Vec<Instant>,
    /// Script context of the last agent snapshot; element ids are valid only there.
    pub snapshot_context: Option<i64>,
    /// The highest element number any snapshot of this panel has handed out.
    pub next_element: u32,
    /// Set while an agent acts on this panel and shortly after.
    pub agent_guard: Option<AgentGuard>,
    /// When the panel was last shown (ms since 1970): on a phone the oldest live one sleeps first.
    pub last_shown: u64,
}

pub fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

/// Where a download started by an agent's action may go.
pub struct AgentGuard {
    /// Folder of a running `download` call. `None`: a download is blocked.
    pub folder: Option<PathBuf>,
    /// The download entry the `download` call got.
    pub taken: Option<u64>,
    /// `None` while the action runs.
    pub until: Option<Instant>,
}

/// A page must not be able to fill the disk: at most this many downloads per panel per minute.
const DOWNLOADS_PER_MINUTE: usize = 10;

#[derive(Default)]
pub struct Live {
    /// By account id.
    pub panels: HashMap<String, Panel>,
    pub notices: Vec<String>,
}

pub struct Shared {
    pub store: Mutex<Store>,
    pub live: Mutex<Live>,
    pub ops: RwLock<()>,
    pub sites: Vec<Site>,
    pub engine_dir: PathBuf,
    /// Changed at run time by the user (`set_download_dir`); read through `download_dir()`.
    pub download_dir: RwLock<PathBuf>,
    /// The folder in use now, and the fixed folder that holds `settings.json`.
    pub data_dir: PathBuf,
    pub boot_dir: PathBuf,
    pub gate: Gate,
    /// The agent pipe is being served.
    pub agent_access: AtomicBool,
    /// `None` when the log file cannot be opened: agent commands are then refused.
    pub agent_log: Mutex<Option<Log>>,
    /// The Obrolan agent and its runs.
    pub builtin: crate::builtin::Builtin,
}

impl Shared {
    pub fn download_dir(&self) -> PathBuf {
        self.download_dir.read().unwrap_or_else(|poisoned| poisoned.into_inner()).clone()
    }
}

/// A panic elsewhere must not lock the user out of their accounts.
pub fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// `ops` for a lifecycle command: no other one, and no screenshot, meanwhile.
pub fn exclusive(ops: &RwLock<()>) -> RwLockWriteGuard<'_, ()> {
    ops.write().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Tell the shell to re-read the state.
pub fn changed(app: &AppHandle) {
    if let Some(shell) = app.get_webview(SHELL) {
        let _ = shell.eval("window.rjChanged && window.rjChanged()");
    }
}

pub fn notice(app: &AppHandle, message: impl Into<String>) {
    let shared = app.state::<Shared>();
    let message = message.into();
    {
        let mut live = lock(&shared.live);
        if live.notices.contains(&message) {
            return; // a page repeating itself changes nothing
        }
        live.notices.push(message);
        let excess = live.notices.len().saturating_sub(5);
        live.notices.drain(..excess);
    }
    changed(app);
}

pub fn webview(app: &AppHandle, account: &str) -> Option<View> {
    let shared = app.state::<Shared>();
    let label = lock(&shared.live).panels.get(account).map(|p| p.label.clone())?;
    #[cfg(windows)]
    return app.get_webview(&label);
    #[cfg(not(windows))]
    return Some(View::new(app, &label));
}

/// The account's name for notices; empty for an account deleted meanwhile.
pub fn account_name(app: &AppHandle, account: &str) -> String {
    lock(&app.state::<Shared>().store).state.account(account).map(|a| a.label.clone()).unwrap_or_default()
}

/// May the account's panel go to `url`? A blocked address is told to the user. Called by the engine on the
/// UI thread: it takes `store` and `live` briefly and never calls into a panel.
pub fn may_navigate(app: &AppHandle, account: &str, url: &Url) -> bool {
    let allowed = policy::panel_may_navigate(url);
    if !allowed {
        notice(app, format!("{}: alamat {} diblokir.", account_name(app, account), policy::origin(url)));
    }
    allowed
}

/// A page started or finished loading: the panel's origin follows it.
pub fn page_loaded(app: &AppHandle, account: &str, url: &Url) {
    if url.scheme() == "about" {
        return;
    }
    let origin = policy::origin(url);
    let updated = lock(&app.state::<Shared>().live).panels.get_mut(account).map(|p| std::mem::replace(&mut p.origin, origin.clone()) != origin);
    if updated == Some(true) {
        changed(app);
    }
}

/// The page asked for a popup window. None is opened: it would have no address and none of this panel's
/// rules. An http(s) one becomes an offer the user may open in the panel itself.
pub fn popup_asked(app: &AppHandle, account: &str, url: &Url) {
    let openable = policy::panel_may_navigate(url) && matches!(url.scheme(), "http" | "https");
    let mut offer_changed = false;
    if openable {
        if let Some(panel) = lock(&app.state::<Shared>().live).panels.get_mut(account) {
            // The first offer stays until the user opens or dismisses it, so a page cannot keep
            // swapping what the button opens (or rebuild the UI by alternating addresses).
            offer_changed = panel.popup.is_none();
            panel.popup.get_or_insert_with(|| url.clone());
        };
    }
    notice(app, format!("{}: jendela popup ke {} diblokir.", account_name(app, account), policy::origin(url)));
    if offer_changed {
        changed(app);
    }
}

#[cfg(windows)]
fn builder(app: &AppHandle, label: &str, account: &str, engine_dir: PathBuf, profile: [u8; 16]) -> WebviewBuilder<tauri::Wry> {
    let (nav_app, load_app, popup_app) = (app.clone(), app.clone(), app.clone());
    let (nav_id, load_id, popup_id) = (account.to_string(), account.to_string(), account.to_string());
    WebviewBuilder::new(label, WebviewUrl::External(Url::parse("about:blank").expect("static url")))
        .data_directory(engine_dir)
        .profile_identifier(profile)
        .general_autofill_enabled(false)
        .focused(false)
        .on_navigation(move |url| may_navigate(&nav_app, &nav_id, url))
        .on_page_load(move |_, payload| {
            if matches!(payload.event(), PageLoadEvent::Started | PageLoadEvent::Finished) {
                page_loaded(&load_app, &load_id, payload.url());
            }
        })
        .on_new_window(move |url, _| {
            popup_asked(&popup_app, &popup_id, &url);
            NewWindowResponse::Deny
        })
}

/// The folders no agent download may reach. The test build can add a stand-in; it never replaces Windows' own.
pub fn startup_folders() -> Option<Vec<PathBuf>> {
    #[allow(unused_mut)]
    let mut folders = engine::startup_folders()?;
    #[cfg(feature = "e2e")]
    folders.extend(std::env::var_os("RJTOOLS_STARTUP_DIR").map(PathBuf::from));
    Some(folders)
}

/// A page asks to download `url`. Returns what to write, or `None` to cancel.
/// Engine retries of a broken download do not come here (see `engine::watch_downloads`).
pub fn download_start(app: &AppHandle, account: &str, name: &str, url: &str, suggested: &Path) -> Option<Accepted> {
    let shared = app.state::<Shared>();
    let url = Url::parse(url).ok()?;
    let allowed = lock(&shared.live).panels.get_mut(account).is_some_and(|panel| {
        panel.recent_downloads.retain(|t| t.elapsed() < Duration::from_secs(60));
        let room = panel.recent_downloads.len() < DOWNLOADS_PER_MINUTE;
        if room {
            panel.recent_downloads.push(Instant::now());
        }
        room
    });
    if !allowed {
        notice(app, format!("{name}: unduhan diblokir, lebih dari {DOWNLOADS_PER_MINUTE} dalam semenit."));
        return None;
    }
    // `Some(folder)`: the one file of an agent's `download` call. Any other download while an agent acts is refused.
    let agent_folder = match lock(&shared.live).panels.get(account).and_then(|p| p.agent_guard.as_ref()) {
        Some(guard) if guard.until.is_none_or(|until| Instant::now() < until) => match (&guard.folder, guard.taken) {
            (Some(folder), None) => Ok(Some(folder.clone())),
            _ => Err(()),
        },
        _ => Ok(None),
    };
    let Ok(agent_folder) = agent_folder else {
        notice(app, format!("{name}: unduhan saat agent bekerja diblokir (agent mengunduh lewat tool download)."));
        return None;
    };
    let download_dir = shared.download_dir();
    let folder = agent_folder.as_ref().unwrap_or(&download_dir);
    // The gate refused this already. Asked again as the file is about to be written: the path may have
    // turned into a link since.
    if agent_folder.is_some() && startup_folders().is_none_or(|startup| policy::may_lie_in(folder, &startup)) {
        notice(app, format!("{name}: unduhan agent ke folder Startup ditolak."));
        return None;
    }
    let suggested = suggested.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    // Checked on the cleaned name: that is the one written to disk.
    let filename = policy::safe_filename(&suggested);
    // An agent's `download` call may save any type (see `engine::watch_downloads`). For the user's own
    // downloads: the engine holds most of these types for a confirmation its download UI would show, and the
    // app hides that UI, so the download never ends while the file already sits in the folder.
    if agent_folder.is_none() && policy::runs_when_opened(&filename) {
        notice(app, format!("{name}: unduhan \"{filename}\" ditolak: jenis file ini bisa dijalankan saat dibuka. Unduh lewat browser biasa bila memang perlu."));
        return None;
    }
    if let Err(err) = std::fs::create_dir_all(folder) {
        notice(app, format!("Folder unduhan tidak bisa dibuat: {err}"));
        return None;
    }
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let started = lock(&shared.store).change(|state| {
        let reserved: Vec<PathBuf> = state.downloads.iter().filter(|d| d.status == "running").map(|d| PathBuf::from(&d.file)).collect();
        let target = policy::free_path(folder, &filename, &|p| reserved.iter().any(|r| policy::same_file(r, p)));
        let id = state.start_download(name, &policy::origin(&url), &target.to_string_lossy(), now);
        Ok((id, target))
    });
    match started {
        Ok(started) => {
            if agent_folder.is_some() {
                if let Some(guard) = lock(&shared.live).panels.get_mut(account).and_then(|p| p.agent_guard.as_mut()) {
                    guard.taken = Some(started.0);
                }
            }
            changed(app);
            Some(Accepted { id: started.0, file: started.1, any_type: agent_folder.is_some() })
        }
        Err(err) => {
            notice(app, format!("Unduhan dibatalkan. {err}"));
            None
        }
    }
}

pub fn download_end(app: &AppHandle, name: &str, id: u64, ok: bool, why: Option<&str>) {
    let shared = app.state::<Shared>();
    if let Err(err) = lock(&shared.store).change(|s| {
        s.finish_download(id, ok);
        Ok(())
    }) {
        notice(app, err);
    }
    if let Some(why) = why {
        notice(app, format!("{name}: {why}"));
    }
    changed(app);
}

/// Create the account's panel if it is not live yet. The site loads only after the engine rules are in place.
pub fn ensure_live(app: &AppHandle, account: &str) -> Result<View, String> {
    ensure_live_inner(app, account, true)
}

/// Create and harden a panel that stays at about:blank for cookie setup.
pub fn ensure_live_blank(app: &AppHandle, account: &str) -> Result<View, String> {
    ensure_live_inner(app, account, false)
}

fn ensure_live_inner(app: &AppHandle, account: &str, navigate_start: bool) -> Result<View, String> {
    let shared = app.state::<Shared>();
    if let Some(existing) = webview(app, account) {
        // Never hand out a view without its rules, and never create a second one over it.
        return match lock(&shared.live).panels.get(account).is_some_and(|p| p.ready) {
            true => Ok(existing),
            false => Err("Panel belum siap (gagal dibuka atau sedang ditutup). Coba lagi.".into()),
        };
    }
    let (data, start) = {
        let store = lock(&shared.store);
        let (owner, _) = store.state.tab(account)?;
        // The tab's id names the panel; the account gives the profile and the name.
        (rj_core::store::Account { id: account.to_string(), ..owner.clone() }, store.state.tab_module(account)?.start_url.clone())
    };
    let start = policy::parse_start_url(&start)?;
    // The profile is part of the label: after logout the new panel never collides with the closing one.
    let label = format!("panel-{}-{}", data.id, &data.profile[..8]);
    let panel = Panel { label: label.clone(), origin: policy::origin(&start), last_shown: now_ms(), ..Panel::default() };
    lock(&shared.live).panels.insert(account.to_string(), panel);
    let created = create(app, &label, account, &data, start, navigate_start);
    if created.is_err() {
        lock(&shared.live).panels.remove(account);
    } else {
        if let Some(panel) = lock(&shared.live).panels.get_mut(account) {
            panel.ready = true;
        }
        changed(app); // the shell's "live" and "visible" states depend on it
    }
    created.map_err(|e| format!("Panel tidak bisa dibuka: {e}"))
}

/// A phone: without WebView profiles only the shared store's owner may open one; the oldest live ones sleep to make room.
#[cfg(not(windows))]
fn create(app: &AppHandle, label: &str, account: &str, data: &rj_core::store::Account, start: Url, navigate_start: bool) -> Result<View, String> {
    let shared = app.state::<Shared>();
    let awake: Vec<(String, u64)> = lock(&shared.live)
        .panels
        .iter()
        .filter(|(id, p)| id.as_str() != account && p.ready && !p.asleep)
        .map(|(id, p)| (id.clone(), p.last_shown))
        .collect();
    let multi = engine::multi_profile(app);
    let owner = lock(&shared.store).state.shared_profile.clone();
    if let Some(why) = policy::shared_store_refusal(multi, &owner, &data.profile) {
        return Err(why.into());
    }
    if !multi && owner.is_empty() {
        lock(&shared.store).change(|s| {
            s.shared_profile = data.profile.clone();
            Ok(())
        })?;
    }
    for id in policy::oldest_to_sleep(&awake, policy::PHONE_LIVE_MAX - 1) {
        let _ = sleep(app, &id); // one that will not sleep stays live; the limit is a budget, not a promise
    }
    engine::open(app, label, &data.profile, if navigate_start { start.as_str() } else { "about:blank" })
}

#[cfg(windows)]
fn create(app: &AppHandle, label: &str, account: &str, data: &rj_core::store::Account, start: Url, navigate_start: bool) -> Result<View, String> {
    let shared = app.state::<Shared>();
    let profile = profile_bytes(&data.profile)?;
    let window = app.get_window("main").ok_or("Jendela utama tidak ada.")?;
    window
        .add_child(
            builder(app, label, account, shared.engine_dir.clone(), profile),
            LogicalPosition::new(-20000.0, 0.0),
            LogicalSize::new(800.0, 600.0),
        )
        .map_err(|e| e.to_string())
        .and_then(|view| {
            let (start_app, end_app, dl_account, dl_name, end_name) = (app.clone(), app.clone(), account.to_string(), data.label.clone(), data.label.clone());
            let downloads = || {
                engine::watch_downloads(
                    &view,
                    move |url, suggested| download_start(&start_app, &dl_account, &dl_name, url, suggested),
                    move |id, ok, why| download_end(&end_app, &end_name, id, ok, why),
                )
            };
            // Test build only: widens the moment between "the panel exists" and "its rules are in place".
            #[cfg(feature = "e2e")]
            if let Some(ms) = std::env::var("RJTOOLS_HARDEN_DELAY_MS").ok().and_then(|v| v.parse().ok()) {
                std::thread::sleep(Duration::from_millis(ms));
            }
            let ready = view
                .hide()
                .map_err(|e| e.to_string())
                .and_then(|_| engine::harden(&view, true))
                .and_then(|_| downloads())
                .and_then(|_| if navigate_start { view.navigate(start).map_err(|e| e.to_string()) } else { Ok(()) });
            match ready {
                Ok(()) => Ok(view),
                Err(err) => {
                    let _ = view.close(); // fail closed: never browse without the rules
                    Err(err)
                }
            }
        })
}

/// The grid's tabs, each followed by the other tabs of its account: all of them stay usable (shown or parked).
pub fn grid_tabs(state: &rj_core::store::State) -> Vec<String> {
    let mut all: Vec<String> = vec![];
    for id in &state.view.panels {
        for tab in std::iter::once(id.clone()).chain(state.tabs_of(id).unwrap_or_default()) {
            if !all.contains(&tab) {
                all.push(tab);
            }
        }
    }
    all
}

/// Keep a panel that is not on screen running, outside the window: a grid tab, or any panel an agent works in.
/// Each one gets its own spot, so that none covers another, and its own size (`policy::PARKED_SIZE`), so the page
/// an agent reads does not follow the grid. Hold `ops`.
pub fn park(app: &AppHandle, account: &str) -> Result<(), String> {
    let shared = app.state::<Shared>();
    let view = webview(app, account).ok_or("Panel belum dibuka.")?;
    let spot = {
        let live = lock(&shared.live);
        if live.panels.get(account).is_none_or(|p| p.asleep) {
            return Ok(());
        }
        let taken: Vec<usize> = live.panels.iter().filter(|(id, p)| p.parked && id.as_str() != account).map(|(_, p)| p.spot).collect();
        live.panels.get(account).filter(|p| p.parked && !taken.contains(&p.spot)).map_or_else(|| policy::free_spot(&taken), |p| p.spot)
    };
    // Coming off the screen it must give up the keyboard: the user's typing may not go into a panel they cannot see.
    // A phone has no agents to work in a parked panel yet, so there it stays hidden: shown off the screen, its page
    // would keep drawing at full speed.
    if cfg!(target_os = "android") || lock(&shared.live).panels.get(account).is_some_and(|p| p.visible) {
        view.hide().map_err(|e| e.to_string())?;
    }
    if !cfg!(target_os = "android") {
        // 4000 apart: wider than PARKED_SIZE, so spots never overlap.
        view.set_position(LogicalPosition::new(-20000.0 - 4000.0 * (spot + 1) as f64, 0.0)).map_err(|e| e.to_string())?;
        view.set_size(LogicalSize::new(policy::PARKED_SIZE.0, policy::PARKED_SIZE.1)).map_err(|e| e.to_string())?;
        if lock(&shared.live).panels.get(account).is_some_and(|p| p.clip.is_some()) {
            engine::clip(&view, None)?;
        }
        view.show().map_err(|e| e.to_string())?;
    }
    if let Some(p) = lock(&shared.live).panels.get_mut(account) {
        (p.visible, p.parked, p.clip, p.spot) = (false, true, None, spot);
    }
    Ok(())
}

/// An agent or workflow holds the panel, or used it within the gate's keep time: it must keep running off screen.
pub fn agent_recent(shared: &Shared, account: &str) -> bool {
    shared.gate.status(account, account).agent.is_some() || shared.gate.kept_for(account).is_some()
}

/// Before a page tool: a live panel that is hidden without being parked is parked, so its page takes input.
pub fn park_for_agent(app: &AppHandle, account: &str) -> Result<(), String> {
    let shared = app.state::<Shared>();
    let hidden = || lock(&shared.live).panels.get(account).is_some_and(|p| p.ready && !p.asleep && !p.visible && !p.parked);
    // Checked first without `ops`: most commands find the panel shown or parked, and must not wait for another
    // agent's screenshot (which holds `ops` shared) just to learn that. Checked again under `ops` before moving it.
    if !hidden() {
        return Ok(());
    }
    let _ops = exclusive(&shared.ops);
    if hidden() { park(app, account) } else { Ok(()) }
}

/// Destroy the account's webview. Its profile stays on disk.
pub fn close(app: &AppHandle, account: &str) -> Result<(), String> {
    app.state::<Shared>().gate.forget_page(account);
    // The sync hook is dropped only after the panel left the live list: a check in between would hook the dying webview again.
    let Some(view) = webview(app, account) else {
        lock(&app.state::<Shared>().live).panels.remove(account);
        sync::panel_closed(app, account);
        return Ok(());
    };
    let label = view.label().to_string();
    engine::stop_downloads(&view).map_err(|e| format!("Unduhan panel tidak bisa dihentikan: {e}"))?;
    view.close().map_err(|e| e.to_string())?;
    lock(&app.state::<Shared>().live).panels.remove(account);
    sync::panel_closed(app, account);
    #[cfg(not(windows))]
    let _ = label; // the plugin closes the view before it answers
    #[cfg(windows)]
    for _ in 0..40 {
        if app.get_webview(&label).is_none() {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    #[cfg(windows)]
    return Err("Panel belum tertutup.".into());
    #[cfg(not(windows))]
    Ok(())
}

// The lifecycle commands below serve both the shell's buttons and the agent's tools. Hold `ops`.

/// Suspend a panel. On failure it stays awake. The caller keeps the panel reserved in the gate meanwhile.
pub fn sleep(app: &AppHandle, account: &str) -> Result<(), String> {
    let shared = app.state::<Shared>();
    let view = webview(app, account).ok_or("Panel belum dibuka.")?;
    view.hide().map_err(|e| e.to_string())?; // the engine only suspends hidden panels
    if let Some(p) = lock(&shared.live).panels.get_mut(account) {
        (p.visible, p.parked) = (false, false);
    }
    let reason = match engine::try_suspend(&view) {
        Ok(true) => {
            if let Some(p) = lock(&shared.live).panels.get_mut(account) {
                p.asleep = true;
            }
            return Ok(());
        }
        Ok(false) => "mesin web menolak (halaman mungkin sedang sibuk)".to_string(),
        Err(err) => err,
    };
    let _ = park(app, account);
    Err(format!("Panel gagal ditidurkan: {reason}. Panel tetap aktif."))
}

pub fn wake(app: &AppHandle, account: &str) -> Result<(), String> {
    let view = webview(app, account).ok_or("Panel belum dibuka.")?;
    engine::resume(&view).map_err(|e| format!("Panel gagal dibangunkan: {e}"))?;
    if let Some(p) = lock(&app.state::<Shared>().live).panels.get_mut(account) {
        p.asleep = false;
    }
    // One that is on screen is placed by the shell right after this.
    park(app, account)
}

/// How often the timer looks for hidden tabs to put to sleep.
const SLEEP_ROUND: Duration = Duration::from_secs(30);

/// The background timer of "Tidurkan tab tersembunyi". Runs for the life of the app.
pub fn sleep_idle_loop(app: AppHandle) {
    loop {
        std::thread::sleep(SLEEP_ROUND);
        let minutes = crate::settings::load(&app.state::<Shared>().boot_dir).sleep_after();
        sleep_idle(&app, minutes);
    }
}

/// Put to sleep the hidden tabs that nobody saw or used for `minutes` (see `policy::may_sleep`).
fn sleep_idle(app: &AppHandle, minutes: u32) {
    let shared = app.state::<Shared>();
    let now = now_ms();
    // A download is listed by its account's name; every tab of that account counts as transferring.
    let (names, running): (HashMap<String, String>, Vec<String>) = {
        let store = lock(&shared.store);
        let names = store.state.panels().map(|(a, t)| (t.id.clone(), a.label.clone())).collect();
        (names, store.state.downloads.iter().filter(|d| d.status == "running").map(|d| d.account.clone()).collect())
    };
    // Asked before `live` is taken: the two locks are never held together.
    let used: HashMap<&String, u64> = names.keys().filter_map(|id| Some((id, shared.gate.used_ago(id)?.as_millis() as u64))).collect();
    let candidates: Vec<String> = {
        let mut live = lock(&shared.live);
        live.panels
            .iter_mut()
            .filter_map(|(id, p)| {
                if p.visible {
                    p.last_shown = now; // the grid does not report each frame: on screen at this round is "seen now"
                }
                let idle = policy::Idle {
                    ready: p.ready,
                    asleep: p.asleep,
                    visible: p.visible,
                    shown_ago: now.saturating_sub(p.last_shown),
                    used_ago: used.get(id).copied(),
                    transferring: names.get(id).is_some_and(|name| running.contains(name)),
                };
                policy::may_sleep(&idle, minutes).then(|| id.clone())
            })
            .collect()
    };
    let mut slept = false;
    for id in candidates {
        let Some(view) = webview(app, &id) else { continue };
        if engine::playing_audio(&view).unwrap_or(true) {
            continue; // unknown counts as playing
        }
        let _ops = exclusive(&shared.ops);
        // Held until the panel is marked asleep, so no agent command can start in between.
        let Some(_hold) = shared.gate.reserve(&id) else { continue };
        // Looked at again under `ops`: the shell may have shown it meanwhile.
        if lock(&shared.live).panels.get(&id).is_none_or(|p| p.visible || p.asleep || !p.ready) {
            continue;
        }
        slept |= sleep(app, &id).is_ok();
    }
    if slept {
        changed(app);
    }
}

/// A panel's own buttons.
pub fn action(app: &AppHandle, account: &str, action: &str) -> Result<(), String> {
    let shared = app.state::<Shared>();
    let view = webview(app, account).ok_or("Panel belum dibuka.")?;
    match action {
        "reload" => view.reload().map_err(|e| e.to_string()),
        "home" => {
            let start = lock(&shared.store).state.tab_module(account)?.start_url.clone();
            view.navigate(policy::parse_start_url(&start)?).map_err(|e| e.to_string())
        }
        "popup" => {
            let url = lock(&shared.live).panels.get_mut(account).and_then(|p| p.popup.take()).ok_or("Tidak ada popup.")?;
            view.navigate(url).map_err(|e| e.to_string())
        }
        "dismiss-popup" => {
            if let Some(p) = lock(&shared.live).panels.get_mut(account) {
                p.popup = None;
            }
            Ok(())
        }
        _ => Err("Aksi tidak dikenal.".into()),
    }
}

/// Logout removes the local session data. It cannot revoke the session on the site's server.
/// Returns false when old session data is still on disk: it stays queued, the shell shows a lasting
/// warning, and nobody may claim the data is gone.
pub fn logout(app: &AppHandle, account: &str) -> Result<bool, String> {
    // Every tab of the account logs out with it: their panels hold the profile open.
    for id in &tabs_of(app, account)? {
        sync::account_removed(app, id);
        close(app, id)?;
    }
    lock(&app.state::<Shared>().store).change(|s| s.reset_profile(account))?;
    Ok(empty_trash(app).is_ok())
}

/// The tabs of the account `account` (an account or tab id) belongs to.
pub fn tabs_of(app: &AppHandle, account: &str) -> Result<Vec<String>, String> {
    lock(&app.state::<Shared>().store).state.tabs_of(account)
}

/// Open another platform in an account's session. Returns the new tab's id; its panel opens when shown.
pub fn open_tab(app: &AppHandle, account: &str, site: &str) -> Result<String, String> {
    lock(&app.state::<Shared>().store).change(|s| s.add_tab(account, site))
}

/// Close a tab's panel and take it out of its account. The session stays.
pub fn close_tab(app: &AppHandle, tab: &str) -> Result<(), String> {
    lock(&app.state::<Shared>().store).state.tab(tab)?;
    sync::account_removed(app, tab);
    close(app, tab)?;
    lock(&app.state::<Shared>().store).change(|s| s.close_tab(tab))
}

/// Same return value as `logout`.
pub fn delete(app: &AppHandle, account: &str) -> Result<bool, String> {
    for id in &tabs_of(app, account)? {
        sync::account_removed(app, id);
        close(app, id)?;
    }
    lock(&app.state::<Shared>().store).change(|s| s.delete_account(account))?;
    Ok(empty_trash(app).is_ok())
}

/// Remove several accounts (named by account or tab ids): close their panels, take them out of the list in one
/// write, and delete their saved sessions from disk only when `drop_sessions`. Returns `{ removed, sessionsRemain }`.
pub fn delete_many(app: &AppHandle, ids: &[String], drop_sessions: bool) -> Result<serde_json::Value, String> {
    let shared = app.state::<Shared>();
    let mut known: Vec<String> = vec![];
    for id in ids {
        if let Ok(account) = lock(&shared.store).state.account(id).map(|a| a.id.clone()) {
            if !known.contains(&account) {
                known.push(account); // two tabs of one account remove it once
            }
        }
    }
    for id in &known {
        for tab in &tabs_of(app, id)? {
            sync::account_removed(app, tab);
            close(app, tab)?;
        }
    }
    let removed = lock(&shared.store).change(|s| s.remove_accounts(&known, drop_sessions))?;
    let sessions_remain = drop_sessions && empty_trash(app).is_err();
    Ok(serde_json::json!({ "removed": removed, "sessionsRemain": sessions_remain, "sessionsKept": !drop_sessions }))
}

/// True while the profile folder, or the copy Tauri renamed for deletion, still exists.
/// An unreadable engine folder counts as "still there": never claim a deletion that cannot be checked.
#[cfg(windows)]
fn profile_remains(engine_dir: &std::path::Path, profile: &str) -> bool {
    let Ok(entries) = std::fs::read_dir(engine_dir.join("EBWebView")) else { return true };
    let (current, renamed) = (format!("WV2Profile_{profile}"), format!("TauriRemovedProfile_{profile}_"));
    entries.into_iter().any(|entry| match entry {
        Ok(entry) => {
            let name = entry.file_name().to_string_lossy().into_owned();
            name.eq_ignore_ascii_case(&current) || name.starts_with(&renamed)
        }
        Err(_) => true,
    })
}

/// Delete profiles queued by logout and delete. What cannot be removed now stays queued for the next start.
pub fn empty_trash(app: &AppHandle) -> Result<(), String> {
    let shared = app.state::<Shared>();
    let queued = lock(&shared.store).state.trash.clone();
    let mut failure = None;
    for profile in queued {
        let mut result = Ok(());
        // A phone's WebView frees a profile only at restart: asking again within the run changes nothing.
        let attempts = if cfg!(windows) { 10 } else { 1 };
        for attempt in 0..attempts {
            // The engine needs a moment to release a profile after its webview closes.
            std::thread::sleep(Duration::from_millis(200 * u64::from(attempt > 0)));
            result = remove_once(app, &profile);
            if result.is_ok() {
                break;
            }
        }
        match result {
            Ok(()) => lock(&shared.store).change(|s| {
                s.trash.retain(|p| p != &profile);
                if s.shared_profile == profile {
                    s.shared_profile.clear(); // its cookies are gone: the shared store is free for another account
                }
                Ok(())
            })?,
            Err(err) => failure = Some(err),
        }
    }
    changed(app); // the pending-deletion warning is derived from the queue
    match failure {
        None => Ok(()),
        Some(err) => Err(format!("Data sesi lama belum terhapus dari disk; akan dicoba lagi saat aplikasi dibuka. ({err})")),
    }
}

/// A phone: the WebView deletes the profile's cookies, storage and cache itself.
#[cfg(not(windows))]
fn remove_once(app: &AppHandle, profile: &str) -> Result<(), String> {
    engine::remove_profile(app, profile)
}

#[cfg(windows)]
fn remove_once(app: &AppHandle, profile: &str) -> Result<(), String> {
    let shared = app.state::<Shared>();
    let bytes = profile_bytes(profile)?;
    // On its own thread: this may be called from an async command, where blocking the runtime panics.
    let handle = app.clone();
    let mut result = std::thread::spawn(move || tauri::async_runtime::block_on(handle.remove_profile(bytes)).map_err(|e| e.to_string()))
        .join()
        .unwrap_or_else(|_| Err("penghapusan profil berhenti tiba-tiba".into()));
    // Tauri renames the folder first and reports success even when removing it then fails, so
    // the disk is the only proof. Keeping the id queued makes the next call retry the renamed folder.
    if result.is_ok() && profile_remains(&shared.engine_dir, profile) {
        result = Err("sebagian file masih ada di disk".into());
    }
    // A profile closed just before still shuts down in the engine's browser process, which writes
    // new files (DIPS, LevelDB folders) under the old path about 80 ms after the deletion.
    // shortcut: a fixed settle window, not a signal from the engine; raise it if leftovers appear later.
    if result.is_ok() {
        std::thread::sleep(Duration::from_millis(500));
        if profile_remains(&shared.engine_dir, profile) {
            result = Err("mesin menulis ulang file profil setelah dihapus".into());
        }
    }
    result
}
