//! The only door for AI agents: Stop, one command at a time per panel (others wait in turn), a limit on
//! how many panels work at once, the human check, and the log.
//! No MCP, no model provider, no Tauri and no web engine is known here; callers pass plain data and the
//! app supplies the panels through `Host`.
//!
//! The user's decision of 30 November 2026 ("tanpa pengaman"): an agent controls every account and manages
//! the app. There is no registration, permission, domain or folder limit. What is left: Stop, the log, and
//! a CAPTCHA stays the user's. A caller's name tells honest agents apart; it proves nothing.

use crate::agentlog::Entry;
use crate::policy::{self, PathRefusal};
use crate::sites::Site;
use crate::store::{Account, State, View};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use url::Url;

/// Page reads (snapshot, screenshot, media_info) that may run at once, over all agents together: they are the
/// heavy ones. Input and navigation are not held back, so many panels receive them at the same moment.
pub const MAX_PARALLEL: usize = 8;
/// How long a command waits for its turn on a panel before it is refused as busy.
pub const QUEUE_LIMIT: Duration = Duration::from_secs(45);
/// How long a panel stays with the agent that used it last, so another agent cannot step in between
/// its snapshot, click and type. Any command of that agent renews it; Stop ends it.
pub const KEEP: Duration = Duration::from_secs(30);

/// Every tool that exists. There is none for cookies, storage, raw engine commands or free script.
pub const TOOLS: [&str; 27] = [
    "list_panels", "snapshot", "screenshot", "wait_for", "media_info", "click", "type", "press", "navigate", "upload_file", "download",
    "add_account", "open_tab", "close_tab", "set_view", "sleep_panel", "wake_panel", "close_panel", "panel_action",
    "add_category", "rename_category", "delete_category", "set_category", "take_task", "finish_task", "list_materials", "get_material",
];

/// Keys without modifiers only: no clipboard, save, print or window shortcuts.
pub const KEYS: [&str; 14] =
    ["Enter", "Tab", "Escape", "Backspace", "Delete", "ArrowUp", "ArrowDown", "ArrowLeft", "ArrowRight", "Home", "End", "PageUp", "PageDown", "Space"];

/// The buttons a panel has in the app.
pub const PANEL_ACTIONS: [&str; 4] = ["reload", "home", "popup", "dismiss-popup"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reason {
    NoPermission,
    UnknownPanel,
    UnknownTool,
    BadArgs,
    OutsideDomain,
    Stopped,
    NeedsUser,
    Asleep,
    NotOpen,
    Busy,
    NoLog,
    Failed,
    UserOnly,
}

impl Reason {
    /// Fixed reason codes: the contract with every caller.
    pub fn code(self) -> &'static str {
        match self {
            Reason::NoPermission => "tanpa_izin",
            Reason::UnknownPanel => "panel_tak_dikenal",
            Reason::UnknownTool => "tool_tak_dikenal",
            Reason::BadArgs => "argumen_salah",
            Reason::OutsideDomain => "di_luar_domain",
            Reason::Stopped => "dihentikan",
            Reason::NeedsUser => "perlu_user",
            Reason::Asleep => "tidur",
            Reason::NotOpen => "panel_tertutup",
            Reason::Busy => "sibuk",
            Reason::NoLog => "log_gagal",
            Reason::Failed => "gagal",
            Reason::UserOnly => "hanya_user",
        }
    }

    fn message(self) -> &'static str {
        match self {
            Reason::NoPermission => "Sambungan ini tidak diizinkan.",
            Reason::UnknownPanel => "Panel tidak dikenal. Pakai id dari list_panels.",
            Reason::UnknownTool => "Alat tidak ada.",
            Reason::BadArgs => "Argumen tidak lengkap atau tidak valid.",
            Reason::OutsideDomain => "Alamat itu tidak bisa dibuka di panel: hanya halaman web, bukan file lokal atau alamat internal aplikasi.",
            Reason::Stopped => "Dihentikan oleh user. Aksi yang sedang berjalan mungkin sempat selesai. Jangan coba lagi sampai user melanjutkan.",
            Reason::NeedsUser => "Halaman menampilkan verifikasi (CAPTCHA). Hanya user yang boleh menyelesaikannya.",
            Reason::Asleep => "Panel sedang tidur. Pakai wake_panel.",
            Reason::NotOpen => "Panel belum dibuka. Masukkan ke grid dengan set_view, lalu tunggu statusnya siap.",
            Reason::Busy => "Panel masih dipakai perintah lain, atau dipegang agent lain (30 detik sejak perintah terakhirnya). Perintah ini TIDAK dijalankan; coba lagi nanti atau pakai panel lain (lihat `agent` di list_panels).",
            Reason::NoLog => "Log agent tidak bisa ditulis, jadi hasil tidak diberikan.",
            Reason::Failed => "Perintah gagal.",
            Reason::UserOnly => "Logout dan hapus akun hanya oleh user: minta user melakukannya dari UI. Tidak ada yang diubah.",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Denial {
    pub reason: Reason,
    pub message: String,
}

impl From<Reason> for Denial {
    fn from(reason: Reason) -> Self {
        Denial { reason, message: reason.message().into() }
    }
}

impl Denial {
    pub fn failed(message: impl Into<String>) -> Self {
        Denial { reason: Reason::Failed, message: message.into() }
    }
}

/// A command on a panel's page, with its arguments already validated. No `Debug`: `Type` may carry a
/// password, a one-time code or a card number, which must not end up in a message or a log.
#[derive(Clone, PartialEq)]
pub enum Action {
    Snapshot,
    /// `Some`: a JPEG at most that many pixels on its long side; `None`: the full PNG.
    Screenshot { max_edge: Option<u32> },
    WaitFor { text: String, ms: u64 },
    MediaInfo,
    Click { element: String },
    Type { element: String, text: String },
    Press { key: &'static str },
    Navigate { url: Url },
    Upload { element: String, file: PathBuf },
    /// `None`: the app's own download folder.
    Download { element: String, folder: Option<PathBuf> },
}

impl Action {
    pub fn reads(&self) -> bool {
        matches!(self, Action::Snapshot | Action::Screenshot { .. } | Action::WaitFor { .. } | Action::MediaInfo)
    }
}

/// A command on the app itself. Those with a panel get its id (a tab's) next to it.
#[derive(Debug, Clone, PartialEq)]
pub enum Manage {
    /// A new account (one login session) whose first tab opens the platform `site`.
    AddAccount { label: String, site: String },
    /// Another platform in an account's session: a new tab, logged in as the account is.
    OpenTab { account: String, site: String },
    /// Take the panel's tab out of its account; the session stays.
    CloseTab,
    SetView { view: View },
    Sleep,
    Wake,
    Close,
    PanelAction { action: &'static str },
    AddCategory { name: String },
    RenameCategory { category: String, name: String },
    DeleteCategory { category: String },
    /// `None`: take the account out of its category.
    SetCategory { category: Option<String> },
    /// Tugas: the oldest waiting task goes to `agent` (the caller's name, filled in by the gate).
    TakeTask { agent: String },
    /// Tugas: the caller reports on a task it took.
    FinishTask { task: String, ok: bool, result: String, agent: String },
    /// Bahan: names and kinds, not the content.
    ListMaterials,
    /// Bahan: one text, or one file's path (for upload_file).
    GetMaterial { material: String },
}

impl Manage {
    fn needs_panel(&self) -> bool {
        !matches!(
            self,
            Manage::AddAccount { .. }
                | Manage::OpenTab { .. }
                | Manage::SetView { .. }
                | Manage::AddCategory { .. }
                | Manage::RenameCategory { .. }
                | Manage::DeleteCategory { .. }
                | Manage::TakeTask { .. }
                | Manage::FinishTask { .. }
                | Manage::ListMaterials
                | Manage::GetMaterial { .. }
        )
    }

    /// Task commands act for the caller: its name comes from the gate, never from the arguments.
    fn for_agent(self, name: &str) -> Manage {
        match self {
            Manage::TakeTask { .. } => Manage::TakeTask { agent: name.into() },
            Manage::FinishTask { task, ok, result, .. } => Manage::FinishTask { task, ok, result, agent: name.into() },
            other => other,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Presence {
    Closed,
    Asleep,
    Open,
}

/// What the app knows about a panel's current document.
pub struct Page {
    pub url: String,
    /// A visible verification widget (CAPTCHA).
    pub needs_user: bool,
}

/// What the gate needs from the application.
pub trait Host {
    fn data(&self) -> State;
    fn sites(&self) -> &[Site];
    /// Where downloads go when the agent names no folder.
    fn download_dir(&self) -> String;
    /// The Windows Startup folders (this user's and all users'), wherever they are now. `None`: Windows
    /// would not tell, and then the agent downloads nothing.
    fn startup_folders(&self) -> Option<Vec<PathBuf>>;
    fn log(&self, entry: Entry) -> Result<(), String>;
    fn now(&self) -> u64;
    fn presence(&self, account: &str) -> Presence;
    /// Wake a sleeping panel for the command that holds it.
    fn wake(&self, account: &str) -> Result<(), Denial>;
    fn page(&self, account: &str) -> Result<Page, Denial>;
    /// Must give up soon after `cancelled` returns true.
    fn run(&self, account: &str, action: &Action, cancelled: &dyn Fn() -> bool) -> Result<Value, Denial>;
    /// `account` is `Some` exactly for the commands that act on one panel.
    fn manage(&self, account: Option<&str>, command: &Manage) -> Result<Value, Denial>;
    /// Panel state changed (busy, needs user): the UI should repaint.
    fn changed(&self);
}

// ---------- arguments ----------

fn string<'a>(args: &'a Value, key: &str, max: usize) -> Result<&'a str, Reason> {
    args[key].as_str().filter(|s| !s.is_empty() && s.chars().count() <= max).ok_or(Reason::BadArgs)
}

/// A missing argument reads as empty.
fn optional(args: &Value, key: &str, max: usize) -> Result<String, Reason> {
    match &args[key] {
        Value::Null => Ok(String::new()),
        v => v.as_str().filter(|s| s.chars().count() <= max).map(str::to_string).ok_or(Reason::BadArgs),
    }
}

/// An element id from the last snapshot, for example "e12".
fn element(args: &Value) -> Result<String, Reason> {
    let id = string(args, "element", 8)?;
    let digits = id.strip_prefix('e').ok_or(Reason::BadArgs)?;
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return Err(Reason::BadArgs);
    }
    Ok(id.to_string())
}

fn not_local() -> Denial {
    Denial {
        reason: Reason::BadArgs,
        message: "Hanya file dan folder di drive PC ini. Path jaringan (\\\\server, WebDAV, drive jaringan) atau tautan ke sana tidak diterima.".into(),
    }
}

/// A full path on this PC, links already followed. Which folder it is in is not limited.
fn local_path(text: &str) -> Result<PathBuf, Denial> {
    policy::local_path(text).map_err(|refusal| match refusal {
        PathRefusal::NotFull => Reason::BadArgs.into(),
        PathRefusal::NotLocal => not_local(),
        PathRefusal::Unreadable => Denial::failed("Path itu tidak bisa diperiksa, jadi tidak dipakai."),
    })
}

/// What the file system says the path really is (`None`: nothing there). Refused if that is not local.
fn resolved(path: &Path) -> Result<Option<PathBuf>, Denial> {
    match std::fs::canonicalize(path) {
        Ok(real) if policy::resolved_is_local(&real) => Ok(Some(real)),
        Ok(_) => Err(not_local()),
        Err(_) => Ok(None),
    }
}

/// A resolved path without Windows' `\\?\` prefix: the form the web engine accepts.
fn plain(path: PathBuf) -> PathBuf {
    let text = path.to_string_lossy().into_owned();
    PathBuf::from(text.strip_prefix(r"\\?\").unwrap_or(&text))
}

fn parse(tool: &str, args: &Value) -> Result<Action, Denial> {
    Ok(match tool {
        "snapshot" => Action::Snapshot,
        "screenshot" => Action::Screenshot {
            max_edge: match &args["max_edge"] {
                Value::Null => None,
                v => Some(v.as_u64().filter(|px| (200..=4096).contains(px)).ok_or(Reason::BadArgs)? as u32),
            },
        },
        "media_info" => Action::MediaInfo,
        "wait_for" => {
            let ms = match &args["timeout_ms"] {
                Value::Null => 10_000,
                v => v.as_u64().filter(|ms| (1..=30_000).contains(ms)).ok_or(Reason::BadArgs)?,
            };
            Action::WaitFor { text: string(args, "text", 500)?.to_string(), ms }
        }
        "click" => Action::Click { element: element(args)? },
        "type" => Action::Type { element: element(args)?, text: string(args, "text", 10_000)?.to_string() },
        "press" => {
            let key = string(args, "key", 20)?;
            Action::Press { key: KEYS.iter().find(|k| **k == key).copied().ok_or(Reason::BadArgs)? }
        }
        "navigate" => {
            let url = Url::parse(string(args, "url", 4000)?).map_err(|_| Reason::BadArgs)?;
            if !url.username().is_empty() || url.password().is_some() {
                return Err(Reason::BadArgs.into());
            }
            if !policy::panel_may_navigate(&url) {
                return Err(Reason::OutsideDomain.into());
            }
            Action::Navigate { url }
        }
        "upload_file" => {
            let element = element(args)?;
            let file = resolved(&local_path(string(args, "path", 1000)?)?)?.filter(|f| f.is_file());
            Action::Upload { element, file: plain(file.ok_or_else(|| Denial::failed("File yang akan diunggah tidak ditemukan."))?) }
        }
        "download" => {
            let element = element(args)?;
            let folder = optional(args, "folder", 1000)?;
            let folder = (!folder.is_empty()).then(|| local_path(&folder)).transpose()?;
            if let Some(folder) = &folder {
                resolved(folder)?; // a folder that does not exist yet is created later, below checked parts
            }
            Action::Download { element, folder }
        }
        _ => return Err(Reason::UnknownTool.into()),
    })
}

/// The one place the user closed to agent downloads, whatever the file type: Windows runs what lies in a
/// Startup folder at the next login. Checked on the folder that would really be used, so the app's own
/// download folder, redirected there, is no way around it.
fn allowed_download_folder(host: &dyn Host, chosen: Option<&Path>) -> Result<(), Denial> {
    let startup = host.startup_folders().ok_or_else(|| Denial::failed("Lokasi folder Startup tidak bisa diketahui, jadi agent tidak boleh mengunduh."))?;
    let folder = chosen.map_or_else(|| PathBuf::from(host.download_dir()), Path::to_path_buf);
    if policy::may_lie_in(&folder, &startup) {
        return Err(Denial {
            reason: Reason::BadArgs,
            message: "Folder Startup Windows tidak boleh menjadi tujuan unduhan agent (juga folder yang tidak bisa dipastikan berada di luarnya). Pilih folder lain.".into(),
        });
    }
    Ok(())
}

/// `Ok(None)`: not an app command.
fn parse_manage(tool: &str, args: &Value) -> Result<Option<Manage>, Reason> {
    Ok(Some(match tool {
        "add_account" => Manage::AddAccount { label: string(args, "label", 60)?.to_string(), site: string(args, "site", 64)?.to_string() },
        "open_tab" => Manage::OpenTab { account: string(args, "account", 64)?.to_string(), site: string(args, "site", 64)?.to_string() },
        "close_tab" => Manage::CloseTab,
        "add_category" => Manage::AddCategory { name: string(args, "name", 40)?.to_string() },
        "rename_category" => Manage::RenameCategory { category: string(args, "category", 64)?.to_string(), name: string(args, "name", 40)?.to_string() },
        "delete_category" => Manage::DeleteCategory { category: string(args, "category", 64)?.to_string() },
        "set_category" => Manage::SetCategory { category: Some(optional(args, "category", 64)?).filter(|id| !id.is_empty()) },
        "take_task" => Manage::TakeTask { agent: String::new() },
        "list_materials" => Manage::ListMaterials,
        "get_material" => Manage::GetMaterial { material: string(args, "material", 64)?.to_string() },
        "finish_task" => Manage::FinishTask {
            task: string(args, "task", 64)?.to_string(),
            ok: args["ok"].as_bool().ok_or(Reason::BadArgs)?,
            result: optional(args, "result", 4000)?,
            agent: String::new(),
        },
        "set_view" => {
            let given = json!({
                "preset": args["preset"], "panels": args["panels"],
                "widths": if args["widths"].is_null() { json!([]) } else { args["widths"].clone() },
                "maximized": args["maximized"],
            });
            Manage::SetView { view: serde_json::from_value(given).map_err(|_| Reason::BadArgs)? }
        }
        "sleep_panel" => Manage::Sleep,
        "wake_panel" => Manage::Wake,
        "close_panel" => Manage::Close,
        "panel_action" => {
            let action = string(args, "action", 20)?;
            Manage::PanelAction { action: PANEL_ACTIONS.iter().find(|a| **a == action).copied().ok_or(Reason::BadArgs)? }
        }
        _ => return Ok(None),
    }))
}

/// The name shown and logged for a caller. It is whatever the caller says, so only a short plain form
/// is ever kept.
pub fn caller_name(agent: &str) -> &str {
    let plain = !agent.is_empty() && agent.len() <= 32 && agent.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
    if plain {
        agent
    } else {
        "(nama tidak sah)"
    }
}

// ---------- the gate ----------

/// How often everything, and this key, was stopped.
fn stop_mark(inner: &Inner, key: &str) -> (u64, u64) {
    (inner.stop_alls, inner.stops.get(key).copied().unwrap_or(0))
}

/// Reservation key of the app commands that have no panel.
const APP: &str = "(aplikasi)";

#[derive(Default)]
struct Inner {
    /// Account id (or `APP`) to the agent whose command runs there ("" when the app itself holds it).
    busy: HashMap<String, String>,
    /// Panels a workflow holds for a whole chain of nodes, with the holder's name and lease id: only
    /// commands that carry that id get a turn there. A name is not enough, any caller may claim one.
    leased: HashMap<String, (String, u64)>,
    leases: u64,
    /// Panel to the agent that used it last, when, and the Stop that ends it (see `KEEP`).
    kept: HashMap<String, (String, Instant, String)>,
    /// When an agent command last got its turn on each panel: a hidden tab used lately stays awake.
    used: HashMap<String, Instant>,
    stopped: HashSet<String>,
    /// "Stop all": also covers accounts added later and the app commands without a panel.
    all_stopped: bool,
    needs_user: HashSet<String>,
    /// Commands waiting for their turn, oldest first, by the same key as `busy`.
    queue: HashMap<String, VecDeque<u64>>,
    tickets: u64,
    /// Held commands that count against the parallel limit.
    running: usize,
    /// How often each panel, and everything, was stopped: a waiting command sees a Stop that was lifted again.
    stops: HashMap<String, u64>,
    stop_alls: u64,
}

pub struct Gate {
    inner: Mutex<Inner>,
    freed: Condvar,
    limit: usize,
    patience: Duration,
    keep: Duration,
}

impl Default for Gate {
    fn default() -> Self {
        Gate { inner: Mutex::default(), freed: Condvar::new(), limit: MAX_PARALLEL, patience: QUEUE_LIMIT, keep: KEEP }
    }
}

/// Keeps a panel reserved until dropped.
pub struct Hold<'a> {
    gate: &'a Gate,
    account: String,
    /// The agent the panel is kept for afterwards ("" for none).
    agent: String,
    /// The Stop that ends it: the account of the panel's tab, or the app's.
    stop: String,
    counted: bool,
    /// The panel's Stop count when the command got its turn.
    mark: (u64, u64),
}

/// Keeps a panel for one agent until dropped (see `Gate::lease`).
pub struct Lease<'a> {
    gate: &'a Gate,
    account: String,
    id: u64,
}

impl Lease<'_> {
    /// What the holder passes to `Gate::call_held`. Never handed to a transport: only the app holds it.
    pub fn id(&self) -> u64 {
        self.id
    }
}

impl Drop for Lease<'_> {
    fn drop(&mut self) {
        self.gate.lock().leased.remove(&self.account);
        self.gate.freed.notify_all();
    }
}

impl Drop for Hold<'_> {
    fn drop(&mut self) {
        let mut inner = self.gate.lock();
        inner.busy.remove(&self.account);
        inner.running -= usize::from(self.counted);
        if !self.agent.is_empty() {
            inner.kept.insert(self.account.clone(), (self.agent.clone(), Instant::now(), self.stop.clone()));
        }
        drop(inner);
        self.gate.freed.notify_all();
    }
}

/// What the UI shows for a panel.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PanelStatus {
    pub agent: Option<String>,
    pub stopped: bool,
    pub needs_user: bool,
}

/// What is known about a call while it is checked, for the log.
#[derive(Default)]
struct Trace {
    domain: String,
    /// Something was reserved, so what the UI shows may be out of date.
    claimed: bool,
}

impl Gate {
    pub fn new(stopped: impl IntoIterator<Item = String>, all_stopped: bool) -> Gate {
        Gate { inner: Mutex::new(Inner { stopped: stopped.into_iter().collect(), all_stopped, ..Inner::default() }), ..Gate::default() }
    }

    /// Another time a panel stays with its last agent, for tests.
    pub fn keep(mut self, keep: Duration) -> Gate {
        self.keep = keep;
        self
    }

    /// The agent a panel is still kept for (see `KEEP`), other than the app.
    pub fn kept_for(&self, panel: &str) -> Option<String> {
        let inner = self.lock();
        inner.kept.get(panel).filter(|(_, at, _)| at.elapsed() < self.keep).map(|(agent, ..)| agent.clone())
    }

    /// How long ago an agent command last got its turn on the panel.
    pub fn used_ago(&self, panel: &str) -> Option<Duration> {
        self.lock().used.get(panel).map(Instant::elapsed)
    }

    /// Other limits than the normal ones, for tests and measurements.
    pub fn limits(mut self, parallel: usize, patience: Duration) -> Gate {
        (self.limit, self.patience) = (parallel.max(1), patience);
        self
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Blocks every following command on the panel until `resume`. Takes effect at once.
    pub fn stop(&self, account: &str) {
        let mut inner = self.lock();
        inner.stopped.insert(account.to_string());
        *inner.stops.entry(account.to_string()).or_default() += 1;
        inner.kept.retain(|_, (.., stop)| stop != account);
        drop(inner);
        self.freed.notify_all();
    }

    /// Does not lift "stop all".
    pub fn resume(&self, account: &str) {
        self.lock().stopped.remove(account);
    }

    /// Blocks every command except `list_panels` until `resume_all`.
    pub fn stop_all(&self) {
        let mut inner = self.lock();
        inner.all_stopped = true;
        inner.stop_alls += 1;
        inner.kept.clear();
        drop(inner);
        self.freed.notify_all();
    }

    pub fn resume_all(&self) {
        let mut inner = self.lock();
        inner.all_stopped = false;
        inner.stopped.clear();
    }

    pub fn all_stopped(&self) -> bool {
        self.lock().all_stopped
    }

    pub fn is_stopped(&self, account: &str) -> bool {
        let inner = self.lock();
        inner.all_stopped || inner.stopped.contains(account)
    }

    /// `panel` is a tab; Stop is its `account`'s.
    pub fn status(&self, panel: &str, account: &str) -> PanelStatus {
        let inner = self.lock();
        PanelStatus {
            agent: inner.busy.get(panel).filter(|a| !a.is_empty()).or_else(|| inner.leased.get(panel).map(|(name, _)| name)).cloned(),
            stopped: inner.all_stopped || inner.stopped.contains(account),
            needs_user: inner.needs_user.contains(panel),
        }
    }

    /// Forget what was seen on a panel's page, e.g. when the panel closes.
    pub fn forget_page(&self, account: &str) {
        self.lock().needs_user.remove(account);
    }

    /// Reserve a panel for the app (to put it to sleep). `None` while a command runs or waits on it.
    pub fn reserve(&self, account: &str) -> Option<Hold<'_>> {
        let mut inner = self.lock();
        if inner.busy.contains_key(account) || inner.queue.contains_key(account) || inner.leased.contains_key(account) {
            return None;
        }
        inner.busy.insert(account.to_string(), String::new());
        let mark = stop_mark(&inner, account);
        Some(Hold { gate: self, account: account.to_string(), agent: String::new(), stop: account.to_string(), counted: false, mark })
    }

    /// Hold a panel for `agent` across many commands (a workflow's chain of nodes): other agents and the app
    /// wait as if the panel were busy, while `agent`'s own commands still take turns one at a time.
    /// `None` while anything runs, waits or holds there.
    pub fn lease(&self, account: &str, agent: &str) -> Option<Lease<'_>> {
        let mut inner = self.lock();
        if inner.busy.contains_key(account) || inner.queue.contains_key(account) || inner.leased.contains_key(account) {
            return None;
        }
        inner.leases += 1;
        let id = inner.leases;
        inner.leased.insert(account.to_string(), (agent.to_string(), id));
        Some(Lease { gate: self, account: account.to_string(), id })
    }

    /// One command at a time per panel. With `queue`, wait for the turn (in order of arrival) instead of
    /// refusing at once. `counted` commands also wait for one of the parallel places. A Stop that arrives
    /// while waiting ends the wait, even if it is lifted again before the turn comes.
    fn claim(&self, key: &str, stop: &str, agent: &str, holder: Option<u64>, queue: bool, counted: bool) -> Result<Hold<'_>, Reason> {
        let mut inner = self.lock();
        if inner.all_stopped || inner.stopped.contains(stop) {
            return Err(Reason::Stopped);
        }
        // Queued on a held panel, a caller would block the holder's own commands until its patience ran out.
        let held_by_other = |inner: &Inner| inner.leased.get(key).is_some_and(|(_, id)| Some(*id) != holder);
        if held_by_other(&inner) {
            return Err(Reason::Busy);
        }
        // Kept for another agent: refused at once, so the caller picks another panel instead of waiting.
        let kept_by_other = inner.kept.get(key).is_some_and(|(owner, at, _)| owner != agent && at.elapsed() < self.keep);
        if key != APP && holder.is_none() && kept_by_other {
            return Err(Reason::Busy);
        }
        let before = stop_mark(&inner, stop);
        inner.tickets += 1;
        let ticket = inner.tickets;
        inner.queue.entry(key.to_string()).or_default().push_back(ticket);
        let deadline = Instant::now() + if queue { self.patience } else { Duration::ZERO };
        let outcome = loop {
            if stop_mark(&inner, stop) != before {
                break Err(Reason::Stopped);
            }
            let first = inner.queue.get(key).and_then(VecDeque::front) == Some(&ticket);
            if first && !held_by_other(&inner) && !inner.busy.contains_key(key) && (!counted || inner.running < self.limit) {
                break Ok(());
            }
            if Instant::now() >= deadline {
                break Err(Reason::Busy);
            }
            inner = self.freed.wait_timeout(inner, Duration::from_millis(50)).unwrap_or_else(|poisoned| poisoned.into_inner()).0;
        };
        if let Some(waiting) = inner.queue.get_mut(key) {
            waiting.retain(|t| *t != ticket);
            if waiting.is_empty() {
                inner.queue.remove(key);
            }
        }
        if outcome.is_ok() {
            if key != APP {
                inner.used.insert(key.to_string(), Instant::now());
            }
            inner.busy.insert(key.to_string(), agent.to_string());
            inner.running += usize::from(counted);
        }
        drop(inner);
        self.freed.notify_all();
        // A lease holder's chain is whole by itself: when it ends, the panel is free at once.
        let keeps = if key == APP || holder.is_some() { String::new() } else { agent.to_string() };
        outcome.map(|_| Hold { gate: self, account: key.to_string(), agent: keeps, stop: stop.to_string(), counted, mark: before })
    }

    /// Stopped now, or since this command got its turn: a Stop ends it even if it is lifted again at once.
    fn stopped_since(&self, hold: &Hold<'_>) -> bool {
        let inner = self.lock();
        inner.all_stopped || inner.stopped.contains(&hold.stop) || stop_mark(&inner, &hold.stop) != hold.mark
    }

    /// Run one agent command. Every call, allowed or refused, ends up in the log without its arguments.
    pub fn call(&self, host: &dyn Host, agent: &str, tool: &str, panel: Option<&str>, args: &Value) -> Result<Value, Denial> {
        self.call_as(host, agent, None, tool, panel, args)
    }

    /// A command of the holder of a lease (`Lease::id`): it gets a turn on the panel the lease holds.
    pub fn call_held(&self, host: &dyn Host, agent: &str, lease: u64, tool: &str, panel: Option<&str>, args: &Value) -> Result<Value, Denial> {
        self.call_as(host, agent, Some(lease), tool, panel, args)
    }

    fn call_as(&self, host: &dyn Host, agent: &str, holder: Option<u64>, tool: &str, panel: Option<&str>, args: &Value) -> Result<Value, Denial> {
        // Logout and delete end sessions for good (an incident lost 8 logins): never an agent's to do, whatever it asks.
        if matches!(tool, "logout_account" | "delete_account") {
            return Err(Reason::UserOnly.into());
        }
        let data = host.data();
        let agent = caller_name(agent);
        let known_tool = TOOLS.iter().find(|t| **t == tool).copied();
        // A panel is a tab; its account gives the name and the Stop. Below, `account.id` is the tab's id, the panel's key.
        let found = panel.and_then(|id| data.tab(id).ok());
        let owner = found.map(|(a, _)| a.id.clone());
        let tab = found.map(|(a, t)| {
            let platform = data.modules.iter().find(|m| m.id == t.site).map_or(t.site.as_str(), |m| m.name.as_str());
            Account { id: t.id.clone(), label: format!("{} · {platform}", a.label), ..a.clone() }
        });
        let account = tab.as_ref();
        // Besides the caller's short name, only fixed or user-visible names are logged, never an argument.
        let entry = |domain: &str, result: &str| Entry {
            time: host.now(),
            agent: agent.to_string(),
            account: account.map_or_else(String::new, |a| a.label.clone()),
            tool: known_tool.unwrap_or("(tak dikenal)").to_string(),
            domain: domain.to_string(),
            result: result.to_string(),
        };
        let mut trace = Trace::default();
        let result = self.decide(host, &data, agent, holder, known_tool, account, owner.as_deref(), args, &mut trace, &|domain| host.log(entry(domain, "mulai")));
        let logged = host.log(entry(&trace.domain, result.as_ref().map_or_else(|d| d.reason.code(), |_| "ok")));
        if trace.claimed {
            host.changed(); // after the reservation is released, whatever the outcome
        }
        // A result that cannot be recorded is not handed out.
        match (result, logged) {
            (Ok(_), Err(_)) => Err(Reason::NoLog.into()),
            (result, _) => result,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn decide(
        &self,
        host: &dyn Host,
        data: &State,
        agent: &str,
        holder: Option<u64>,
        tool: Option<&str>,
        account: Option<&Account>,
        owner: Option<&str>,
        args: &Value,
        trace: &mut Trace,
        log_start: &dyn Fn(&str) -> Result<(), String>,
    ) -> Result<Value, Denial> {
        let tool = tool.ok_or(Reason::UnknownTool)?;
        if tool == "list_panels" {
            return Ok(self.list(host, data));
        }
        if let Some(command) = parse_manage(tool, args)?.map(|c| c.for_agent(agent)) {
            let id = match command.needs_panel() {
                true => Some(account.ok_or(Reason::UnknownPanel)?.id.as_str()),
                false => None,
            };
            // A new tab in a stopped account would be a way around its Stop.
            if let Manage::OpenTab { account, .. } = &command {
                let target = data.account(account).map_err(|_| Reason::BadArgs)?;
                if self.is_stopped(&target.id) {
                    return Err(Reason::Stopped.into());
                }
            }
            // What cannot be taken back is not left waiting to happen later: refused at once, as before.
            let queue = !matches!(command, Manage::Close | Manage::CloseTab);
            let hold = self.claim(id.unwrap_or(APP), owner.filter(|_| id.is_some()).unwrap_or(APP), agent, holder, queue, false)?;
            trace.claimed = true;
            // Fail closed: nothing changes before the log accepted it.
            log_start("").map_err(|_| Reason::NoLog)?;
            host.changed();
            if self.stopped_since(&hold) {
                return Err(Reason::Stopped.into());
            }
            // A change that already happened is reported as it is, also when Stop came during it.
            return host.manage(id, &command);
        }
        let account = account.ok_or(Reason::UnknownPanel)?;
        let owner = owner.ok_or(Reason::UnknownPanel)?;
        if self.is_stopped(owner) {
            return Err(Reason::Stopped.into());
        }
        let mut action = parse(tool, args)?;
        if let Action::Download { folder, .. } = &action {
            allowed_download_folder(host, folder.as_deref())?;
        }
        if let Action::Navigate { url } = &action {
            trace.domain = policy::origin(url);
        }
        let counted = matches!(action, Action::Snapshot | Action::Screenshot { .. } | Action::MediaInfo);
        let hold = self.claim(&account.id, owner, agent, holder, true, counted)?;
        trace.claimed = true;
        // Looked at after the wait: the command before this one may have closed, slept or removed the panel,
        // and a file or folder named long ago is resolved again.
        if host.data().tab(&account.id).is_err() {
            return Err(Reason::UnknownPanel.into());
        }
        match host.presence(&account.id) {
            Presence::Closed => return Err(Reason::NotOpen.into()),
            // Woken while this command holds the panel: the timer cannot put it back to sleep meanwhile.
            Presence::Asleep => host.wake(&account.id)?,
            Presence::Open => {}
        }
        if matches!(action, Action::Upload { .. } | Action::Download { .. }) {
            action = parse(tool, args)?;
            if let Action::Download { folder, .. } = &action {
                allowed_download_folder(host, folder.as_deref())?;
            }
        }
        self.check_human(host, &account.id, trace)?;

        // Fail closed: nothing happens in a panel before the log accepted it.
        log_start(&trace.domain).map_err(|_| Reason::NoLog)?;
        host.changed();

        // Stop, and the account being removed, both end the command.
        let cancelled = || self.stopped_since(&hold) || host.data().tab(&account.id).is_err();
        if cancelled() {
            return Err(Reason::Stopped.into());
        }
        let result = host.run(&account.id, &action, &cancelled);
        if cancelled() {
            return Err(Reason::Stopped.into()); // whatever was read is thrown away
        }
        let result = result?;
        // A verification may have appeared while the page was read: then nothing of it leaves the app.
        if action.reads() {
            self.check_human(host, &account.id, trace)?;
        }
        Ok(result)
    }

    /// A CAPTCHA is the user's: while one is visible, no page tool works.
    fn check_human(&self, host: &dyn Host, account: &str, trace: &mut Trace) -> Result<(), Denial> {
        let page = host.page(account)?;
        if trace.domain.is_empty() {
            trace.domain = Url::parse(&page.url).map(|url| policy::origin(&url)).unwrap_or_default();
        }
        let changed = {
            let mut inner = self.lock();
            if page.needs_user {
                inner.needs_user.insert(account.to_string())
            } else {
                inner.needs_user.remove(account)
            }
        };
        if changed {
            host.changed();
        }
        if page.needs_user {
            return Err(Reason::NeedsUser.into());
        }
        Ok(())
    }

    fn list(&self, host: &dyn Host, data: &State) -> Value {
        let panels: Vec<Value> = data
            .panels()
            .map(|(account, tab)| {
                let owner = &account.id;
                let account = &Account { id: tab.id.clone(), ..account.clone() };
                let status = self.status(&account.id, owner);
                let presence = host.presence(&account.id);
                let state = if status.stopped {
                    "dihentikan"
                } else if presence == Presence::Asleep {
                    "tidur"
                } else if presence == Presence::Closed {
                    "tertutup"
                } else if status.agent.is_some() {
                    "dipakai agent"
                } else if status.needs_user {
                    "perlu user"
                } else {
                    "siap"
                };
                let platform = data.modules.iter().find(|m| m.id == tab.site).map(|m| m.name.as_str());
                // `agent`: who works there now or keeps it (see `KEEP`); another agent picks a different panel.
                let agent = status.agent.clone().or_else(|| self.kept_for(&account.id));
                json!({ "panel": account.id, "account": owner, "label": account.label, "site": tab.site, "platform": platform, "status": state, "agent": agent, "category": account.category })
            })
            .collect();
        // Which panels share one login session.
        let accounts: Vec<Value> = data.accounts.iter()
            .map(|a| json!({ "account": a.id, "label": a.label, "category": a.category, "panels": a.tabs.iter().map(|t| &t.id).collect::<Vec<_>>() }))
            .collect();
        // The user's platforms (editable in the app): the only places a panel opens.
        let sites: Vec<Value> = data.modules.iter().map(|m| json!({ "site": m.id, "name": m.name, "start_url": m.start_url })).collect();
        json!({ "panels": panels, "accounts": accounts, "categories": data.categories, "view": data.view, "sites": sites, "download_folder": host.download_dir(), "all_stopped": self.all_stopped() })
    }
}

#[cfg(test)]
#[path = "gate_tests.rs"]
mod tests;
