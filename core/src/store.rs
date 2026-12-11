//! The app's own data: account names, layouts and the download list. No password, cookie, code,
//! page content or URL query is ever stored here; sessions live in the web engine's profile folders.

use crate::policy::{parse_domains, parse_start_url};
use crate::sites::Site;
use crate::workflow::{validate::validate, Edge, Node, Workflow, MAX_NODES, MAX_WORKFLOWS};
use serde::{Deserialize, Serialize};
use std::io::Write;
use std::path::{Path, PathBuf};

pub const PRESETS: [(&str, usize); 4] = [("1", 1), ("2", 2), ("2x2", 2), ("3", 3)];
/// Panels in the grid. The grid scrolls and only the panels in view are opened, so this is not a screen
/// limit; the number of saved or live accounts is not limited by it.
pub const MAX_IN_GRID: usize = 30;
/// Columns of a `custom:N` layout (same as `MAX_CUSTOM` in app/ui/grid.js).
pub const MAX_COLUMNS: usize = 9;
/// User-made site modules; far more than anyone needs, and it keeps state.json small.
pub const MAX_MODULES: usize = 50;
pub const MAX_SCRIPTS: usize = 30;
/// Tasks kept in the queue, finished ones included, until the user deletes them.
pub const MAX_TASKS: usize = 200;
/// Bahan kept, texts and files together.
pub const MAX_MATERIALS: usize = 100;
/// Jadwal entries.
pub const MAX_SCHEDULES: usize = 30;
/// Data tables kept.
pub const MAX_TABLES: usize = 30;
/// A schedule still runs this many minutes after its time, for a PC that woke up or an app opened a little late.
pub const SCHEDULE_GRACE: u32 = 15;
/// Accounts one bulk action may touch (create, import).
pub const MAX_BULK: usize = 200;
pub const SLOTS: usize = 3;
const MAX_DOWNLOADS: usize = 200;
/// A file with another version is set aside, so new fields get `serde(default)` and this stays 1.
/// 2: an account is one session with tabs (see `Store::open` for how version 1 files are moved over).
const VERSION: u32 = 2;

/// One login session: one web engine profile, opened in one or more tabs, each on one of the user's platforms.
/// The first tab made with the account (or kept from the account it was migrated from) has the account's id.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Account {
    pub id: String,
    /// Web engine profile. It changes on logout so a removed profile is never reused.
    pub profile: String,
    pub label: String,
    /// In the order of the tab strip. Its ids are the "panel" ids of the grid, agents, tasks and schedules.
    #[serde(default)]
    pub tabs: Vec<Tab>,
    /// A `Category` id, only for grouping the list.
    #[serde(default)]
    pub category: Option<String>,
    /// Optional login name or email. Not a secret.
    #[serde(default)]
    pub username: Option<String>,
    /// The password, protected by Windows for this user (base64 of the DPAPI blob). Optional. Never sent to
    /// the UI, an agent, a log or a sync; only `reveal_password` decrypts it, for the user's own click.
    #[serde(default)]
    pub secret: Option<String>,
}

/// One webview of an account, on one platform (a `Module` id). Address and domains are read from the platform,
/// so a change there reaches every tab.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Tab {
    pub id: String,
    pub site: String,
}

/// An account as files before version 2 kept it: one platform, its address and domains copied in.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct AccountV1 {
    id: String,
    profile: String,
    label: String,
    site: String,
    start_url: String,
    domains: Vec<String>,
    #[serde(default)]
    category: Option<String>,
    #[serde(default)]
    username: Option<String>,
    #[serde(default)]
    secret: Option<String>,
}

/// A site module the user made: a name, a fixed address and the domains that panel may visit. Accounts copy
/// the address and domains when they are added, so editing or deleting a module never changes an account.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Module {
    pub id: String,
    pub name: String,
    pub start_url: String,
    pub domains: Vec<String>,
    /// The rest are records, as in a site manifest (sites.rs): the gate does not read them.
    #[serde(default)]
    pub login_domains: Vec<String>,
    #[serde(default)]
    pub terms_url: Option<String>,
    /// "YYYY-MM-DD": the day the user read the terms.
    #[serde(default)]
    pub checked_on: Option<String>,
    #[serde(default)]
    pub upload_folders: Vec<String>,
    /// "none", "read" or "act". Empty in files written before it existed: "none".
    #[serde(default)]
    pub agent_max: String,
}

/// What `save_module` takes besides name, address and domains: the form's text, checked there.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ModuleRecords {
    pub login_domains: String,
    pub terms_url: String,
    pub checked_on: String,
    pub upload_folders: String,
    pub agent_max: String,
}

/// A script the user pastes (a bookmarklet): kept on this PC only, run by the user's click in one panel.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Script {
    pub id: String,
    pub name: String,
    pub code: String,
}

/// A recorded script (Skrip rekaman): what the user did in one panel, replayed in the panels they pick.
/// `steps` may hold typed text, so the app keeps it sealed for this Windows user (DPAPI); this file never reads it.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Recording {
    pub id: String,
    pub name: String,
    pub count: usize,
    pub steps: String,
    /// The Bahan its steps type (ids), outside the seal so Bahan can say where a text is used.
    #[serde(default)]
    pub materials: Vec<String>,
}

/// Bahan: a text or a file on this PC the user keeps ready for agents (and to copy by hand).
/// `kind` "teks": `value` is the text. "file": the file's full path. "kumpulan": one text per line, a
/// recording that types it gives each account the next line.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Material {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub value: String,
    /// When it was added or last changed (seconds). 0 in files written before it existed.
    #[serde(default)]
    pub updated: u64,
}

impl Material {
    /// The text typed for the account at `index` in a run: a kumpulan gives each account its own line.
    pub fn text_for(&self, index: usize) -> Option<String> {
        match self.kind.as_str() {
            "teks" => Some(self.value.clone()),
            "kumpulan" => {
                let lines: Vec<&str> = self.value.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
                (!lines.is_empty()).then(|| lines[index % lines.len()].to_string())
            }
            _ => None,
        }
    }
}

/// Jadwal: at `time` ("HH:MM", this PC's clock) add a task for agents (`kind` "tugas", `target` its text),
/// play a recording (`kind` "rekaman", `target` its id) or run a workflow (`kind` "workflow", `target` its id)
/// in `accounts`, or fetch a Data table again (`kind` "data", `target` its id). Each run is a task in Tugas.
/// Runs only while the app is open.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Schedule {
    pub id: String,
    pub kind: String,
    pub target: String,
    pub accounts: Vec<String>,
    pub time: String,
    /// The slot it last ran in (see `slot`), so a slot runs once.
    pub last_run: Option<String>,
    /// "harian", "mingguan" (on `day`, 0 Minggu to 6 Sabtu) or "jam" (every `every` hours from `time`).
    #[serde(default = "daily")]
    pub repeat: String,
    #[serde(default)]
    pub day: u8,
    #[serde(default)]
    pub every: u32,
    #[serde(default)]
    pub paused: bool,
}

fn daily() -> String {
    "harian".into()
}

impl Schedule {
    /// The run this minute belongs to ("2026-12-08", or "2026-12-08 2" for the third run of the day), or None
    /// when nothing is due: before `time`, on another weekday, or more than SCHEDULE_GRACE minutes late.
    fn slot(&self, today: &str, weekday: u8, minute: u32) -> Option<String> {
        let at = day_minute(&self.time)?;
        let since = minute.checked_sub(at)?;
        match self.repeat.as_str() {
            "mingguan" if weekday != self.day => None,
            "jam" => {
                let step = self.every.clamp(1, 23) * 60;
                (since % step < SCHEDULE_GRACE).then(|| format!("{today} {}", since / step))
            }
            _ => (since < SCHEDULE_GRACE).then(|| today.to_string()),
        }
    }
}

/// "8:05" or "08:05" as minutes since midnight.
pub fn day_minute(time: &str) -> Option<u32> {
    let (h, m) = time.trim().split_once(':')?;
    let (h, m): (u32, u32) = (h.parse().ok()?, m.parse().ok()?);
    (h < 24 && m < 60).then_some(h * 60 + m)
}

/// One task in Tugas. Without `run` it waits for an agent: one takes it, works on it and reports back.
/// With `run` the app does it at once: a recording or a Data table. `status`: "antre", "dikerjakan",
/// "selesai" or "gagal".
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Task {
    pub id: String,
    pub title: String,
    /// The account the task is about, if the user named one.
    pub account: Option<String>,
    pub status: String,
    pub agent: Option<String>,
    pub result: Option<String>,
    pub created: u64,
    pub updated: u64,
    #[serde(default)]
    pub run: Option<Run>,
    /// A workflow run's log per account, kept while the task can still resume.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub progress: Option<crate::workflow::run::Progress>,
}

/// What a task runs: `kind` "rekaman" (`target` a recording, in `accounts`), "data" (`target` a table) or
/// "workflow" (`target` a workflow, in `accounts`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Run {
    pub kind: String,
    pub target: String,
    #[serde(default)]
    pub accounts: Vec<String>,
}

/// Data: one table on an account's page, kept by name. Its rows are a file of their own (`tables/<id>.json`
/// in the data folder): they can be large and are not needed to draw the lists.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DataTable {
    pub id: String,
    pub name: String,
    pub account: String,
    /// Which table on the page, from 1.
    pub index: usize,
    pub rows: usize,
    /// When the rows were last fetched (seconds).
    pub fetched: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Category {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct View {
    pub preset: String,
    pub panels: Vec<String>,
    pub widths: Vec<f64>,
    pub maximized: Option<String>,
    /// Height of every row, as a multiple of the usual one (see `clean_view`). Old files have none: 1.
    #[serde(default = "usual_height")]
    pub height: f64,
}

fn usual_height() -> f64 {
    1.0
}

impl Default for View {
    fn default() -> Self {
        View { preset: "2".into(), panels: vec![], widths: vec![1.0, 1.0], maximized: None, height: 1.0 }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Download {
    pub id: u64,
    pub account: String,
    pub origin: String,
    pub file: String,
    /// "running", "done" or "failed".
    pub status: String,
    pub started: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct State {
    pub version: u32,
    pub accounts: Vec<Account>,
    pub categories: Vec<Category>,
    /// The platforms: every address the user can pick when adding an account. The built-in ones with a fixed
    /// address are copied in once (see `seed_platforms`), after which they are the user's to change or delete.
    pub modules: Vec<Module>,
    /// The built-in platforms were copied into `modules` already: a deleted one must not come back.
    pub platforms_seeded: bool,
    /// The user's scripts. Never offered to agents.
    pub scripts: Vec<Script>,
    /// Skrip rekaman. Never offered to agents.
    pub recordings: Vec<Recording>,
    /// Tugas: the user's queue for agents, oldest first.
    pub tasks: Vec<Task>,
    /// Bahan, in the order the user added them.
    pub materials: Vec<Material>,
    /// Jadwal, in the order the user added them.
    pub schedules: Vec<Schedule>,
    /// Data tables, in the order the user added them.
    pub tables: Vec<DataTable>,
    /// Workflow: graphs wired in the Workflow tool, in the order the user added them. Saved as drafts; the
    /// graph is only checked when a task or schedule runs it.
    pub workflows: Vec<Workflow>,
    pub view: View,
    pub slots: [Option<View>; SLOTS],
    pub downloads: Vec<Download>,
    /// Profiles that still have to be deleted from disk (deletion failed or the app closed first).
    pub trash: Vec<String>,
    /// A phone without WebView profiles: the profile whose cookies the one shared store holds, until it is deleted.
    pub shared_profile: String,
    /// Accounts (by account id, covering all their tabs) whose agent access the user stopped. Stays until the user resumes it.
    pub stopped: Vec<String>,
    /// "Stop all agents": also covers accounts added later. Stays until "resume all".
    pub all_stopped: bool,
}

pub fn new_id() -> Result<String, String> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).map_err(|e| e.to_string())?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

pub fn profile_bytes(hex: &str) -> Result<[u8; 16], String> {
    let bad = || "ID profil rusak.".to_string();
    if hex.len() != 32 || !hex.is_ascii() {
        return Err(bad());
    }
    let mut out = [0u8; 16];
    for (i, byte) in out.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).map_err(|_| bad())?;
    }
    Ok(out)
}

fn clean_label(label: &str) -> Result<String, String> {
    let label = label.trim();
    if label.is_empty() || label.chars().count() > 60 || label.chars().any(char::is_control) {
        return Err("Nama akun wajib diisi, paling panjang 60 karakter.".into());
    }
    Ok(label.to_string())
}

/// One row of a bulk create.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct NewAccount {
    pub label: String,
    pub username: Option<String>,
    /// Already protected (see `Account::secret`).
    pub secret: Option<String>,
}

fn clean_username(username: &str) -> Result<Option<String>, String> {
    let username = username.trim();
    if username.chars().count() > 120 || username.chars().any(char::is_control) {
        return Err("Username paling panjang 120 karakter, tanpa karakter kontrol.".into());
    }
    Ok((!username.is_empty()).then(|| username.to_string()))
}

/// What a pasted bookmarklet means as plain code: without `javascript:` and, like a browser reads such a
/// link, percent-decoded (only then). It runs inside its own block, so `const` can run again on the same page.
pub fn script_source(code: &str) -> String {
    let text = code.trim();
    let Some(rest) = text.get(..11).filter(|p| p.eq_ignore_ascii_case("javascript:")).map(|_| &text[11..]) else {
        return format!("{{\n{text}\n}}");
    };
    let (bytes, mut out, mut i) = (rest.as_bytes(), Vec::with_capacity(rest.len()), 0);
    while i < bytes.len() {
        let hex = |b: u8| (b as char).to_digit(16);
        match (bytes[i], bytes.get(i + 1).copied().and_then(hex), bytes.get(i + 2).copied().and_then(hex)) {
            (b'%', Some(high), Some(low)) => {
                out.push((high * 16 + low) as u8);
                i += 3;
            }
            (byte, ..) => {
                out.push(byte);
                i += 1;
            }
        }
    }
    format!("{{\n{}\n}}", String::from_utf8(out).unwrap_or_else(|_| rest.to_string()))
}

pub fn missing_task() -> String {
    "Tugas tidak ada.".to_string()
}

pub fn missing_recording() -> String {
    "Rekaman tidak ada.".to_string()
}

pub fn missing_script() -> String {
    "Skrip tidak ada.".to_string()
}

/// "YYYY-MM-DD" with a month and day that can exist.
fn is_date(text: &str) -> bool {
    let parts: Vec<&str> = text.split('-').collect();
    let number = |part: &str, len: usize| (part.len() == len && part.bytes().all(|b| b.is_ascii_digit())).then(|| part.parse::<u32>().ok()).flatten();
    match parts.as_slice() {
        [y, m, d] => matches!((number(y, 4), number(m, 2), number(d, 2)), (Some(_), Some(1..=12), Some(1..=31))),
        _ => false,
    }
}

fn missing_account() -> String {
    "Akun tidak ditemukan.".to_string()
}

fn missing_module() -> String {
    "Platform tidak ditemukan.".to_string()
}

fn missing_category() -> String {
    "Kategori tidak ditemukan.".to_string()
}

impl State {
    /// The cleaned name, refused when another category (not `except`) already has it in any letter case.
    fn category_name(&self, name: &str, except: Option<&str>) -> Result<String, String> {
        let name = name.trim();
        if name.is_empty() || name.chars().count() > 40 || name.chars().any(char::is_control) {
            return Err("Nama kategori wajib diisi, paling panjang 40 karakter.".into());
        }
        if self.categories.iter().any(|c| Some(c.id.as_str()) != except && c.name.to_lowercase() == name.to_lowercase()) {
            return Err("Kategori dengan nama itu sudah ada.".into());
        }
        Ok(name.to_string())
    }

    pub fn add_category(&mut self, name: &str) -> Result<String, String> {
        let name = self.category_name(name, None)?;
        let id = new_id()?;
        self.categories.push(Category { id: id.clone(), name });
        Ok(id)
    }

    pub fn rename_category(&mut self, id: &str, name: &str) -> Result<(), String> {
        let name = self.category_name(name, Some(id))?;
        self.categories.iter_mut().find(|c| c.id == id).ok_or_else(missing_category)?.name = name;
        Ok(())
    }

    /// Its accounts stay and become uncategorised.
    pub fn delete_category(&mut self, id: &str) -> Result<(), String> {
        let at = self.categories.iter().position(|c| c.id == id).ok_or_else(missing_category)?;
        self.categories.remove(at);
        for account in self.accounts.iter_mut().filter(|a| a.category.as_deref() == Some(id)) {
            account.category = None;
        }
        Ok(())
    }

    /// Everything the manage dialog saves. Names are checked as they will be afterwards, so two can be
    /// swapped. Run it inside `Store::change`: an error then leaves nothing changed. A category that is
    /// already gone is skipped.
    pub fn save_categories(&mut self, remove: &[String], rename: &[Category], add: Option<&str>) -> Result<(), String> {
        for id in remove {
            if self.categories.iter().any(|c| &c.id == id) {
                self.delete_category(id)?;
            }
        }
        for wanted in rename {
            if let Some(category) = self.categories.iter_mut().find(|c| c.id == wanted.id) {
                category.name = wanted.name.clone();
            }
        }
        for wanted in rename {
            if let Some(name) = self.categories.iter().find(|c| c.id == wanted.id).map(|c| c.name.clone()) {
                self.rename_category(&wanted.id, &name)?;
            }
        }
        if let Some(name) = add {
            self.add_category(name)?;
        }
        Ok(())
    }

    pub fn set_account_category(&mut self, account: &str, category: Option<&str>) -> Result<(), String> {
        if category.is_some_and(|id| !self.categories.iter().any(|c| c.id == id)) {
            return Err(missing_category());
        }
        self.account_mut(account)?.category = category.map(str::to_string);
        Ok(())
    }

    /// The account with this id, or the account that has a tab with this id: commands on the whole account
    /// (rename, password, logout, delete) may be given either.
    pub fn account(&self, id: &str) -> Result<&Account, String> {
        self.accounts.iter().find(|a| a.id == id).or_else(|| self.accounts.iter().find(|a| a.tabs.iter().any(|t| t.id == id))).ok_or_else(missing_account)
    }

    fn account_mut(&mut self, id: &str) -> Result<&mut Account, String> {
        let at = self.accounts.iter().position(|a| a.id == id).or_else(|| self.accounts.iter().position(|a| a.tabs.iter().any(|t| t.id == id))).ok_or_else(missing_account)?;
        Ok(&mut self.accounts[at])
    }

    /// A panel: one tab and the account whose session it uses.
    pub fn tab(&self, id: &str) -> Result<(&Account, &Tab), String> {
        self.panels().find(|(_, t)| t.id == id).ok_or_else(missing_account)
    }

    /// Every tab of every account, in list order.
    pub fn panels(&self) -> impl Iterator<Item = (&Account, &Tab)> {
        self.accounts.iter().flat_map(|a| a.tabs.iter().map(move |t| (a, t)))
    }

    /// The platform a tab opens.
    pub fn tab_module(&self, id: &str) -> Result<&Module, String> {
        let site = &self.tab(id)?.1.site;
        self.modules.iter().find(|m| &m.id == site).ok_or_else(|| "Platform tab ini sudah tidak ada.".to_string())
    }

    /// The tab ids of the account `id` belongs to (account or tab id), itself included.
    pub fn tabs_of(&self, id: &str) -> Result<Vec<String>, String> {
        Ok(self.account(id)?.tabs.iter().map(|t| t.id.clone()).collect())
    }

    /// A built-in site: one with a fixed address, or the one that takes `address` and `domains`. The account opens
    /// it as a platform of the user's list, found by address and domains or made for them.
    pub fn add_account(&mut self, site: &Site, label: &str, address: &str, domains: &str) -> Result<String, String> {
        let label = clean_label(label)?;
        let (start, domains) = match &site.start_url {
            Some(fixed) => (parse_start_url(fixed)?, site.allowed_domains.clone()),
            None => {
                let start = parse_start_url(address)?;
                let domains = parse_domains(domains, &start)?;
                (start, domains)
            }
        };
        let module = match self.modules.iter().find(|m| m.start_url == start.as_str() && m.domains == domains) {
            Some(m) => m.id.clone(),
            None if self.modules.len() >= MAX_MODULES => return Err(format!("Paling banyak {MAX_MODULES} platform.")),
            None => self.platform_for(start.as_str(), &domains)?,
        };
        self.push_account(&module, label)
    }

    /// A new platform for an address that is in no platform yet, named after its host.
    fn platform_for(&mut self, start_url: &str, domains: &[String]) -> Result<String, String> {
        let host = url::Url::parse(start_url).ok().and_then(|u| u.host_str().map(str::to_string)).unwrap_or_else(|| "Situs".into());
        let free = |name: &str| !self.modules.iter().any(|m| m.name.to_lowercase() == name.to_lowercase());
        let name = (1..).map(|n| if n == 1 { host.clone() } else { format!("{host} ({n})") }).find(|n| free(n)).unwrap_or(host);
        let id = format!("u-{}", &new_id()?[..8]);
        self.modules.push(Module { id: id.clone(), name, start_url: start_url.into(), domains: domains.to_vec(), agent_max: "none".into(), ..Module::default() });
        Ok(id)
    }

    /// A new account with one tab on `site`; the tab has the account's id.
    fn push_account(&mut self, site: &str, label: String) -> Result<String, String> {
        let id = new_id()?;
        let tabs = vec![Tab { id: id.clone(), site: site.into() }];
        self.accounts.push(Account { id: id.clone(), profile: new_id()?, label, tabs, category: None, username: None, secret: None });
        Ok(id)
    }

    /// Open another platform in the account `id` belongs to. Returns the new tab's id.
    pub fn add_tab(&mut self, id: &str, site: &str) -> Result<String, String> {
        if !self.modules.iter().any(|m| m.id == site) {
            return Err(missing_module());
        }
        let tab = new_id()?;
        self.account_mut(id)?.tabs.push(Tab { id: tab.clone(), site: site.into() });
        Ok(tab)
    }

    /// Take a tab out of its account and off every layout. The session stays; the last tab cannot go.
    pub fn close_tab(&mut self, id: &str) -> Result<(), String> {
        self.tab(id)?;
        let account = self.account_mut(id)?;
        if account.tabs.len() < 2 {
            return Err("Ini tab terakhir akun. Hapus akunnya bila tidak dipakai lagi.".into());
        }
        account.tabs.retain(|t| t.id != id);
        self.forget_panels(&[id.to_string()]);
        Ok(())
    }

    /// Panels that no longer exist leave every layout.
    fn forget_panels(&mut self, ids: &[String]) {
        for view in std::iter::once(&mut self.view).chain(self.slots.iter_mut().flatten()) {
            view.panels.retain(|p| !ids.contains(p));
            if view.maximized.as_ref().is_some_and(|m| ids.contains(m)) {
                view.maximized = None;
            }
        }
    }

    /// `username`: None keeps it, Some("") removes it. `secret`: None keeps the password, Some(None) removes it,
    /// Some(Some(blob)) sets it.
    pub fn set_credentials(&mut self, id: &str, username: Option<&str>, secret: Option<Option<String>>) -> Result<(), String> {
        let username = username.map(clean_username).transpose()?;
        let account = self.account_mut(id)?;
        if let Some(username) = username {
            account.username = username;
        }
        if let Some(secret) = secret {
            account.secret = secret;
        }
        Ok(())
    }

    /// Many accounts from one platform, one result per row; a bad row never stops the others.
    pub fn add_accounts(&mut self, module: &str, category: Option<&str>, rows: &[NewAccount]) -> Result<Vec<Result<String, String>>, String> {
        if rows.len() > MAX_BULK {
            return Err(format!("Paling banyak {MAX_BULK} akun sekali buat."));
        }
        let m = self.modules.iter().find(|m| m.id == module).ok_or_else(missing_module)?.clone();
        if category.is_some_and(|id| !self.categories.iter().any(|c| c.id == id)) {
            return Err(missing_category());
        }
        Ok(rows
            .iter()
            .map(|row| {
                let label = clean_label(&row.label)?;
                let username = clean_username(row.username.as_deref().unwrap_or(""))?;
                let id = self.push_account(&m.id, label)?;
                let account = self.account_mut(&id)?;
                (account.username, account.secret, account.category) = (username, row.secret.clone(), category.map(str::to_string));
                Ok(id)
            })
            .collect())
    }

    /// `pattern` has `{n}` (1, 2, 3 ... in the order given). One result per account.
    pub fn rename_accounts(&mut self, ids: &[String], pattern: &str) -> Result<Vec<Result<(), String>>, String> {
        if !pattern.contains("{n}") {
            return Err("Pola nama harus memuat {n}, misalnya akun-{n}.".into());
        }
        Ok(ids.iter().enumerate().map(|(i, id)| self.rename_account(id, &pattern.replace("{n}", &(i + 1).to_string()))).collect())
    }

    /// Remove accounts. The sessions' profile folders are queued for deletion only when `drop_profiles`.
    pub fn remove_accounts(&mut self, ids: &[String], drop_profiles: bool) -> Result<usize, String> {
        let mut gone = 0;
        for id in ids {
            let profile = self.account(id)?.profile.clone();
            self.delete_account(id)?;
            if !drop_profiles {
                self.trash.retain(|p| *p != profile);
            }
            gone += 1;
        }
        Ok(gone)
    }

    /// Copy the built-in platforms that have a fixed address into the user's list, once.
    pub fn seed_platforms(&mut self, built_in: &[Site]) {
        if self.platforms_seeded {
            return;
        }
        for site in built_in {
            let Some(url) = &site.start_url else { continue };
            let taken = self.modules.iter().any(|m| m.id == site.id || m.name.to_lowercase() == site.name.to_lowercase());
            if !taken && self.modules.len() < MAX_MODULES {
                self.modules.push(Module {
                    id: site.id.clone(), name: site.name.clone(), start_url: url.clone(), domains: site.allowed_domains.clone(), login_domains: site.login_domains.clone(),
                    terms_url: site.terms.url.clone(), checked_on: site.terms.checked_on.clone(), upload_folders: site.upload_folders.clone(), agent_max: site.agent_max.clone(),
                });
            }
        }
        self.platforms_seeded = true;
    }

    /// A new account from one of the user's platforms: nothing to type but a name.
    pub fn add_account_from_module(&mut self, module: &str, label: &str) -> Result<String, String> {
        let label = clean_label(label)?;
        let m = self.modules.iter().find(|m| m.id == module).ok_or_else(missing_module)?.id.clone();
        self.push_account(&m, label)
    }

    /// Add (`id` None) or change a module. Address and domains get the same checks as an address typed for
    /// an account, plus: no public suffix such as `com`, and the start address must be inside the list.
    /// `taken` are the names of the built-in sites that have no fixed address (they cannot be platforms). Tabs read
    /// the platform when they open, so a change reaches them at their next start.
    pub fn save_module(&mut self, id: Option<&str>, name: &str, address: &str, domains: &str, records: &ModuleRecords, taken: &[&str], is_suffix: impl Fn(&str) -> bool) -> Result<String, String> {
        let name = name.trim();
        if name.is_empty() || name.chars().count() > 60 || name.chars().any(char::is_control) {
            return Err("Nama platform wajib diisi, paling panjang 60 karakter.".into());
        }
        let same = |other: &str| other.to_lowercase() == name.to_lowercase();
        if taken.iter().any(|t| same(t)) || self.modules.iter().any(|m| Some(m.id.as_str()) != id && same(&m.name)) {
            return Err("Platform dengan nama itu sudah ada.".into());
        }
        let start = parse_start_url(address)?;
        let domains = parse_domains(domains, &start)?;
        if let Some(bad) = domains.iter().find(|d| is_suffix(d)) {
            return Err(format!("Domain terlalu luas: {bad}"));
        }
        let host = start.host_str().unwrap_or_default();
        if !domains.iter().any(|d| host == d || host.strip_suffix(d.as_str()).is_some_and(|p| p.ends_with('.'))) {
            return Err("Alamat awal harus berada di dalam daftar domain.".into());
        }
        let login_domains = if records.login_domains.trim().is_empty() { vec![] } else { parse_domains(&records.login_domains, &start)? };
        if let Some(bad) = login_domains.iter().find(|d| is_suffix(d)) {
            return Err(format!("Domain login terlalu luas: {bad}"));
        }
        let terms_url = match records.terms_url.trim() {
            "" => None,
            url => Some(String::from(parse_start_url(url).map_err(|_| "Alamat Terms tidak valid.".to_string())?)),
        };
        let checked_on = Some(records.checked_on.trim().to_string()).filter(|d| !d.is_empty());
        if checked_on.as_deref().is_some_and(|d| !is_date(d)) {
            return Err("Terms dicek pada ditulis TTTT-BB-HH, misalnya 2026-12-08.".into());
        }
        let agent_max = match records.agent_max.trim() {
            "" | "none" => "none",
            "read" => "read",
            "act" => "act",
            _ => return Err("Batas agent tidak dikenal.".into()),
        };
        // As for a site manifest: a claim that agents may use the site needs a dated reading of its terms.
        if agent_max != "none" && (terms_url.is_none() || checked_on.is_none()) {
            return Err("Batas agent selain none perlu alamat Terms dan tanggal Terms dicek.".into());
        }
        let upload_folders: Vec<String> = records.upload_folders.split([',', '\n']).map(str::trim).filter(|f| !f.is_empty()).map(str::to_string).collect();
        if upload_folders.len() > 20 || upload_folders.iter().any(|f| f.chars().count() > 260 || f.chars().any(char::is_control) || !Path::new(f).is_absolute()) {
            return Err("Folder unggah ditulis dengan path lengkap (misalnya C:\\Unggah), paling banyak 20.".into());
        }
        let module = Module { id: String::new(), name: name.into(), start_url: start.into(), domains, login_domains, terms_url, checked_on, upload_folders, agent_max: agent_max.into() };
        match id {
            Some(id) => {
                let m = self.modules.iter_mut().find(|m| m.id == id).ok_or_else(missing_module)?;
                *m = Module { id: id.into(), ..module };
                Ok(id.into())
            }
            None => {
                if self.modules.len() >= MAX_MODULES {
                    return Err(format!("Paling banyak {MAX_MODULES} platform."));
                }
                let id = format!("u-{}", &new_id()?[..8]);
                self.modules.push(Module { id: id.clone(), ..module });
                Ok(id)
            }
        }
    }

    /// Add (`id` None) or change a script. The text is kept as pasted.
    pub fn save_script(&mut self, id: Option<&str>, name: &str, code: &str) -> Result<String, String> {
        let name = name.trim();
        if name.is_empty() || name.chars().count() > 40 || name.chars().any(char::is_control) {
            return Err("Nama skrip wajib diisi, paling panjang 40 karakter.".into());
        }
        if code.trim().is_empty() {
            return Err("Isi skrip masih kosong.".into());
        }
        match id {
            Some(id) => {
                let s = self.scripts.iter_mut().find(|s| s.id == id).ok_or_else(missing_script)?;
                (s.name, s.code) = (name.into(), code.into());
                Ok(id.into())
            }
            None => {
                if self.scripts.len() >= MAX_SCRIPTS {
                    return Err(format!("Paling banyak {MAX_SCRIPTS} skrip."));
                }
                let id = format!("s-{}", &new_id()?[..8]);
                self.scripts.push(Script { id: id.clone(), name: name.into(), code: code.into() });
                Ok(id)
            }
        }
    }

    pub fn add_recording(&mut self, name: &str, count: usize, steps: String) -> Result<String, String> {
        let name = name.trim();
        if name.is_empty() || name.chars().count() > 40 || name.chars().any(char::is_control) {
            return Err("Nama rekaman wajib diisi, paling panjang 40 karakter.".into());
        }
        if count == 0 {
            return Err("Rekaman masih kosong: belum ada langkah yang terekam.".into());
        }
        if self.recordings.len() >= MAX_SCRIPTS {
            return Err(format!("Paling banyak {MAX_SCRIPTS} rekaman."));
        }
        let id = format!("r-{}", &new_id()?[..8]);
        self.recordings.push(Recording { id: id.clone(), name: name.into(), count, steps, materials: vec![] });
        Ok(id)
    }

    pub fn recording(&self, id: &str) -> Result<&Recording, String> {
        self.recordings.iter().find(|r| r.id == id).ok_or_else(missing_recording)
    }

    /// New sealed steps after the user bound a step to a Bahan (or let it go). `materials`: the ids they use now.
    pub fn rebind_recording(&mut self, id: &str, steps: String, materials: Vec<String>) -> Result<(), String> {
        for m in &materials {
            self.material(m)?;
        }
        let r = self.recordings.iter_mut().find(|r| r.id == id).ok_or_else(missing_recording)?;
        (r.steps, r.materials) = (steps, materials);
        Ok(())
    }

    pub fn delete_recording(&mut self, id: &str) -> Result<(), String> {
        let at = self.recordings.iter().position(|r| r.id == id).ok_or_else(missing_recording)?;
        if let Some(w) = self.workflow_using("rekaman", id) {
            return Err(format!("Rekaman ini dipakai oleh workflow \"{}\".", w.name));
        }
        self.recordings.remove(at);
        self.schedules.retain(|s| !(s.kind == "rekaman" && s.target == id));
        Ok(())
    }

    /// `repeat` "harian", "mingguan" (on `day`) or "jam" (every `every` hours from `time`).
    #[allow(clippy::too_many_arguments)]
    pub fn add_schedule(&mut self, kind: &str, target: &str, accounts: &[String], time: &str, repeat: &str, day: u8, every: u32) -> Result<String, String> {
        let minute = day_minute(time).ok_or("Jam ditulis JJ:MM, misalnya 08:30.")?;
        match kind {
            "tugas" if target.trim().is_empty() || target.trim().chars().count() > 1000 => return Err("Isi tugas wajib diisi, paling panjang 1000 karakter.".into()),
            "tugas" => {}
            "rekaman" | "workflow" => {
                if kind == "rekaman" {
                    self.recording(target)?;
                } else {
                    self.workflow(target)?;
                }
                if accounts.is_empty() {
                    return Err(if kind == "rekaman" { "Pilih akun tempat rekaman diputar." } else { "Pilih akun tempat workflow dijalankan." }.into());
                }
                for id in accounts {
                    self.tab(id)?;
                }
            }
            "data" => {
                self.table(target)?;
            }
            _ => return Err("Jenis jadwal tidak dikenal.".into()),
        }
        match repeat {
            "harian" => {}
            "mingguan" if day > 6 => return Err("Hari tidak dikenal.".into()),
            "mingguan" => {}
            "jam" if !(1..=23).contains(&every) => return Err("Ulang tiap 1 sampai 23 jam.".into()),
            "jam" => {}
            _ => return Err("Ulang tidak dikenal.".into()),
        }
        if self.schedules.len() >= MAX_SCHEDULES {
            return Err(format!("Paling banyak {MAX_SCHEDULES} jadwal."));
        }
        let id = format!("j-{}", &new_id()?[..8]);
        let target = if kind == "tugas" { target.trim() } else { target };
        let accounts = if matches!(kind, "rekaman" | "workflow") { accounts.to_vec() } else { Vec::new() };
        let (day, every) = (if repeat == "mingguan" { day } else { 0 }, if repeat == "jam" { every } else { 0 });
        let time = format!("{:02}:{:02}", minute / 60, minute % 60);
        self.schedules.push(Schedule { id: id.clone(), kind: kind.into(), target: target.into(), accounts, time, last_run: None, repeat: repeat.into(), day, every, paused: false });
        Ok(id)
    }

    pub fn delete_schedule(&mut self, id: &str) -> Result<(), String> {
        let at = self.schedules.iter().position(|s| s.id == id).ok_or("Jadwal tidak ada.")?;
        self.schedules.remove(at);
        Ok(())
    }

    /// Pause a schedule, or let it run again. Returns whether it is paused now.
    pub fn toggle_schedule(&mut self, id: &str) -> Result<bool, String> {
        let s = self.schedules.iter_mut().find(|s| s.id == id).ok_or("Jadwal tidak ada.")?;
        s.paused = !s.paused;
        Ok(s.paused)
    }

    /// The schedules to run now, each marked as run in this slot. One that is more than SCHEDULE_GRACE minutes
    /// late waits for its next slot: a PC that was off in the morning does not replay it in the evening.
    /// `weekday`: 0 Minggu to 6 Sabtu.
    pub fn take_due(&mut self, today: &str, weekday: u8, minute: u32) -> Vec<Schedule> {
        let mut due = Vec::new();
        for s in self.schedules.iter_mut().filter(|s| !s.paused) {
            let Some(slot) = s.slot(today, weekday, minute) else { continue };
            if s.last_run.as_deref() != Some(&slot) {
                s.last_run = Some(slot);
                due.push(s.clone());
            }
        }
        due
    }

    /// A file's path is checked by the caller, which can see the disk.
    pub fn add_material(&mut self, name: &str, kind: &str, value: &str, now: u64) -> Result<String, String> {
        let name = name.trim();
        if name.is_empty() || name.chars().count() > 60 || name.chars().any(char::is_control) {
            return Err("Nama bahan wajib diisi, paling panjang 60 karakter.".into());
        }
        let limit = match kind {
            "teks" | "kumpulan" => 20_000,
            "file" => 1000,
            _ => return Err("Jenis bahan tidak dikenal.".into()),
        };
        if value.trim().is_empty() || value.chars().count() > limit {
            return Err(format!("Isi bahan wajib diisi, paling panjang {limit} karakter."));
        }
        if self.materials.len() >= MAX_MATERIALS {
            return Err(format!("Paling banyak {MAX_MATERIALS} bahan."));
        }
        let id = format!("b-{}", &new_id()?[..8]);
        let value = if kind == "file" { value.trim() } else { value };
        self.materials.push(Material { id: id.clone(), name: name.into(), kind: kind.into(), value: value.into(), updated: now });
        Ok(id)
    }

    pub fn material(&self, id: &str) -> Result<&Material, String> {
        self.materials.iter().find(|m| m.id == id).ok_or_else(|| "Bahan tidak ada.".to_string())
    }

    /// A Bahan that a recording types cannot go: the recording would stop at that step.
    pub fn delete_material(&mut self, id: &str) -> Result<(), String> {
        self.material(id)?;
        if let Some(r) = self.recordings.iter().find(|r| r.materials.iter().any(|m| m == id)) {
            return Err(format!("Bahan ini dipakai oleh skrip \"{}\". Lepas dulu dari langkahnya di Skrip.", r.name));
        }
        if let Some(w) = self.workflow_using("bahan", id) {
            return Err(format!("Bahan ini dipakai oleh workflow \"{}\".", w.name));
        }
        self.materials.retain(|m| m.id != id);
        Ok(())
    }

    /// A task for an agent (`run` None), or one the app runs at once: then it starts as "dikerjakan".
    pub fn add_task(&mut self, title: &str, account: Option<&str>, run: Option<Run>, now: u64) -> Result<String, String> {
        let title = title.trim();
        if title.is_empty() || title.chars().count() > 1000 {
            return Err("Isi tugas wajib diisi, paling panjang 1000 karakter.".into());
        }
        if let Some(id) = account {
            self.tab(id)?;
        }
        if let Some(run) = &run {
            match run.kind.as_str() {
                "rekaman" => {
                    self.recording(&run.target)?;
                    if run.accounts.is_empty() {
                        return Err("Pilih akun tempat skrip dijalankan.".into());
                    }
                    for id in &run.accounts {
                        self.tab(id)?;
                    }
                }
                "data" => {
                    self.table(&run.target)?;
                }
                "workflow" => {
                    let w = self.workflow(&run.target)?;
                    if run.accounts.is_empty() {
                        return Err("Pilih akun tempat workflow dijalankan.".into());
                    }
                    for id in &run.accounts {
                        self.tab(id)?;
                    }
                    if let Err(issues) = validate(w, self) {
                        let first = issues.values().flatten().next().map(|i| i.message.as_str()).unwrap_or("graf tidak valid.");
                        return Err(format!("Workflow belum siap: {first}"));
                    }
                }
                _ => return Err("Tugas hanya bisa menjalankan skrip rekaman, tabel Data, atau workflow.".into()),
            }
        }
        if self.tasks.len() >= MAX_TASKS {
            return Err(format!("Paling banyak {MAX_TASKS} tugas. Hapus tugas yang sudah selesai dulu."));
        }
        let id = format!("t-{}", &new_id()?[..8]);
        let status = if run.is_some() { "dikerjakan" } else { "antre" };
        self.tasks.push(Task { id: id.clone(), title: title.into(), account: account.map(str::to_string), status: status.into(), agent: None, result: None, created: now, updated: now, run, progress: None });
        Ok(id)
    }

    pub fn workflow(&self, id: &str) -> Result<&Workflow, String> {
        self.workflows.iter().find(|w| w.id == id).ok_or_else(|| "Workflow tidak ada.".to_string())
    }

    /// The first workflow with a node whose `field` points at `id` (a Bahan or a recording).
    fn workflow_using(&self, field: &str, id: &str) -> Option<&Workflow> {
        self.workflows.iter().find(|w| w.nodes.iter().any(|n| n.config.get(field).and_then(|v| v.as_str()) == Some(id)))
    }

    fn workflow_name(name: &str) -> Result<&str, String> {
        let name = name.trim();
        if name.is_empty() || name.chars().count() > crate::workflow::NAME_MAX || name.chars().any(char::is_control) {
            return Err(format!("Nama workflow wajib diisi, paling panjang {} karakter.", crate::workflow::NAME_MAX));
        }
        Ok(name)
    }

    fn push_workflow(&mut self, name: &str, nodes: Vec<Node>, edges: Vec<Edge>, now: u64) -> Result<String, String> {
        if self.workflows.len() >= MAX_WORKFLOWS {
            return Err(format!("Paling banyak {MAX_WORKFLOWS} workflow."));
        }
        let id = format!("w-{}", &new_id()?[..8]);
        self.workflows.push(Workflow { id: id.clone(), name: name.into(), nodes, edges, updated: now });
        Ok(id)
    }

    /// A new, empty workflow.
    pub fn add_workflow(&mut self, name: &str, now: u64) -> Result<String, String> {
        let name = Self::workflow_name(name)?;
        self.push_workflow(name, vec![], vec![], now)
    }

    /// Saves a draft as the canvas holds it. The graph is not checked here: a half-wired workflow must be
    /// savable; it is checked when a task runs it.
    pub fn save_workflow(&mut self, id: &str, name: &str, nodes: Vec<Node>, edges: Vec<Edge>, now: u64) -> Result<(), String> {
        let name = Self::workflow_name(name)?.to_string();
        if nodes.len() > MAX_NODES {
            return Err(format!("Workflow paling banyak berisi {MAX_NODES} node."));
        }
        let w = self.workflows.iter_mut().find(|w| w.id == id).ok_or("Workflow tidak ada.")?;
        (w.name, w.nodes, w.edges, w.updated) = (name, nodes, edges, now);
        Ok(())
    }

    /// A copy of a built-in template, the user's to change.
    pub fn add_workflow_template(&mut self, template: &str, now: u64) -> Result<String, String> {
        let w = crate::workflow::templates::template(template).ok_or("Templat tidak ada.")?;
        self.push_workflow(&w.name, w.nodes, w.edges, now)
    }

    pub fn duplicate_workflow(&mut self, id: &str, now: u64) -> Result<String, String> {
        let w = self.workflow(id)?.clone();
        let name: String = format!("{} (salinan)", w.name).chars().take(crate::workflow::NAME_MAX).collect();
        self.push_workflow(name.trim_end(), w.nodes, w.edges, now)
    }

    /// Its schedules go with it: they would fail at their next slot.
    pub fn delete_workflow(&mut self, id: &str) -> Result<(), String> {
        self.workflow(id)?;
        self.workflows.retain(|w| w.id != id);
        self.schedules.retain(|s| !(s.kind == "workflow" && s.target == id));
        Ok(())
    }

    /// The end of a task the app ran itself.
    pub fn end_run(&mut self, id: &str, ok: bool, result: &str, now: u64) -> Result<(), String> {
        let task = self.tasks.iter_mut().find(|t| t.id == id && t.run.is_some()).ok_or_else(missing_task)?;
        task.status = if ok { "selesai" } else { "gagal" }.into();
        task.result = Some(result.chars().take(4000).collect());
        task.updated = now;
        Ok(())
    }

    pub fn table(&self, id: &str) -> Result<&DataTable, String> {
        self.tables.iter().find(|t| t.id == id).ok_or_else(|| "Tabel tidak ada.".to_string())
    }

    pub fn add_table(&mut self, name: &str, account: &str, index: usize) -> Result<String, String> {
        let name = name.trim();
        if name.is_empty() || name.chars().count() > 60 || name.chars().any(char::is_control) {
            return Err("Nama tabel wajib diisi, paling panjang 60 karakter.".into());
        }
        self.tab(account)?;
        if !(1..=20).contains(&index) {
            return Err("Tabel ke- ditulis 1 sampai 20: urutannya di halaman.".into());
        }
        if self.tables.len() >= MAX_TABLES {
            return Err(format!("Paling banyak {MAX_TABLES} tabel."));
        }
        let id = format!("d-{}", &new_id()?[..8]);
        self.tables.push(DataTable { id: id.clone(), name: name.into(), account: account.into(), index, rows: 0, fetched: None });
        Ok(id)
    }

    pub fn table_fetched(&mut self, id: &str, rows: usize, now: u64) -> Result<(), String> {
        let t = self.tables.iter_mut().find(|t| t.id == id).ok_or("Tabel tidak ada.")?;
        (t.rows, t.fetched) = (rows, Some(now));
        Ok(())
    }

    /// Its schedules go with it.
    pub fn delete_table(&mut self, id: &str) -> Result<(), String> {
        self.table(id)?;
        self.tables.retain(|t| t.id != id);
        self.schedules.retain(|s| !(s.kind == "data" && s.target == id));
        Ok(())
    }

    /// The oldest waiting task goes to this agent. `None`: the queue is empty.
    pub fn take_task(&mut self, agent: &str, now: u64) -> Option<Task> {
        let task = self.tasks.iter_mut().find(|t| t.status == "antre")?;
        task.status = "dikerjakan".into();
        task.agent = Some(agent.into());
        task.updated = now;
        Some(task.clone())
    }

    /// Only the agent that took the task reports on it, once.
    pub fn finish_task(&mut self, id: &str, agent: &str, ok: bool, result: &str, now: u64) -> Result<(), String> {
        let task = self.tasks.iter_mut().find(|t| t.id == id).ok_or_else(missing_task)?;
        if task.status != "dikerjakan" || task.agent.as_deref() != Some(agent) {
            return Err("Tugas ini tidak sedang dikerjakan oleh agent ini.".into());
        }
        task.status = if ok { "selesai" } else { "gagal" }.into();
        task.result = Some(result.chars().take(4000).collect()).filter(|r: &String| !r.trim().is_empty());
        task.updated = now;
        Ok(())
    }

    /// The tasks an agent of the app itself left half done (the app was closed meanwhile) fail with `reason`.
    pub fn fail_unfinished(&mut self, agent: &str, reason: &str, now: u64) -> usize {
        let left = self.tasks.iter_mut().filter(|t| t.status == "dikerjakan" && t.run.is_none() && t.agent.as_deref() == Some(agent));
        left.map(|t| (t.status, t.result, t.updated) = ("gagal".into(), Some(reason.into()), now)).count()
    }

    /// Runs the app was doing when it closed: failed, with their log kept, so Lanjutkan resumes them.
    pub fn fail_interrupted_runs(&mut self, reason: &str, now: u64) -> usize {
        let left = self.tasks.iter_mut().filter(|t| t.status == "dikerjakan" && t.run.is_some());
        left.map(|t| (t.status, t.result, t.updated) = ("gagal".into(), Some(reason.into()), now)).count()
    }

    /// Back into the queue, as new. A task the app runs starts again at once: the caller runs it.
    pub fn retry_task(&mut self, id: &str, now: u64) -> Result<Task, String> {
        let task = self.tasks.iter_mut().find(|t| t.id == id).ok_or_else(missing_task)?;
        let status = if task.run.is_some() { "dikerjakan" } else { "antre" };
        // A failed run resumes at the node that failed; a finished one, asked for again, starts over.
        if task.status == "selesai" {
            task.progress = None;
        }
        (task.status, task.agent, task.result, task.updated) = (status.into(), None, None, now);
        Ok(task.clone())
    }

    /// The run log of one account of a workflow task, saved after every node.
    pub fn set_progress(&mut self, id: &str, account: &str, log: crate::workflow::run::Log) -> Result<(), String> {
        let task = self.tasks.iter_mut().find(|t| t.id == id).ok_or_else(missing_task)?;
        task.progress.get_or_insert_with(Default::default).accounts.insert(account.to_string(), log);
        Ok(())
    }

    pub fn delete_task(&mut self, id: &str) -> Result<(), String> {
        let at = self.tasks.iter().position(|t| t.id == id).ok_or_else(missing_task)?;
        self.tasks.remove(at);
        Ok(())
    }

    pub fn delete_script(&mut self, id: &str) -> Result<(), String> {
        let at = self.scripts.iter().position(|s| s.id == id).ok_or_else(missing_script)?;
        self.scripts.remove(at);
        Ok(())
    }

    /// Refused while a tab opens it: the tab would have no address left.
    pub fn delete_module(&mut self, id: &str) -> Result<(), String> {
        let at = self.modules.iter().position(|m| m.id == id).ok_or_else(missing_module)?;
        let used = self.panels().filter(|(_, t)| t.site == id).count();
        if used > 0 {
            return Err(format!("Platform dipakai {used} tab. Tutup tabnya dulu."));
        }
        self.modules.remove(at);
        Ok(())
    }

    pub fn rename_account(&mut self, id: &str, label: &str) -> Result<(), String> {
        self.account_mut(id)?.label = clean_label(label)?;
        Ok(())
    }

    /// Logout: the account gets a fresh profile, every tab of it logged out; the old one is queued for deletion.
    pub fn reset_profile(&mut self, id: &str) -> Result<(), String> {
        let fresh = new_id()?;
        let old = std::mem::replace(&mut self.account_mut(id)?.profile, fresh);
        self.trash.push(old);
        Ok(())
    }

    /// `id`: the account's id or one of its tabs'. Its profile is queued for deletion.
    pub fn delete_account(&mut self, id: &str) -> Result<(), String> {
        let account = self.account(id)?.clone();
        self.accounts.retain(|a| a.id != account.id);
        self.stopped.retain(|a| *a != account.id);
        self.trash.push(account.profile);
        let mut gone: Vec<String> = account.tabs.into_iter().map(|t| t.id).collect();
        gone.push(account.id);
        self.forget_panels(&gone);
        Ok(())
    }

    /// Make any layout (from the UI or an old file) consistent with the accounts that exist.
    pub fn clean_view(&self, view: &View) -> View {
        let (preset, columns) = Self::preset(&view.preset);
        let mut panels: Vec<String> = vec![];
        for id in &view.panels {
            if panels.len() < MAX_IN_GRID && !panels.contains(id) && self.tab(id).is_ok() {
                panels.push(id.clone());
            }
        }
        let widths = (0..columns)
            .map(|i| view.widths.get(i).copied().filter(|w| w.is_finite()).map_or(1.0, |w| w.clamp(0.25, 4.0)))
            .collect();
        let maximized = view.maximized.clone().filter(|m| panels.contains(m));
        let height = if view.height.is_finite() { view.height.clamp(0.4, 3.0) } else { 1.0 };
        View { preset, panels, widths, maximized, height }
    }

    /// A fixed layout, or `custom:N` with N columns (1 to MAX_COLUMNS). Anything else becomes "2".
    fn preset(name: &str) -> (String, usize) {
        let custom = name.strip_prefix("custom:").filter(|n| n.len() <= 2 && n.bytes().all(|b| b.is_ascii_digit()) && !n.starts_with('0')).and_then(|n| n.parse::<usize>().ok());
        match custom {
            Some(n) if (1..=MAX_COLUMNS).contains(&n) => (format!("custom:{n}"), n),
            _ => {
                let (id, columns) = PRESETS.iter().find(|p| p.0 == name).copied().unwrap_or(PRESETS[1]);
                (id.into(), columns)
            }
        }
    }

    pub fn set_view(&mut self, view: &View) {
        self.view = self.clean_view(view);
    }

    /// Show a tab just opened in `tab`'s account, as the shell's "+" does (`openBeside` in app/ui/grid.js): a cell of
    /// its own right beside the account's first tab in the grid, or that tab's cell when the grid is full. Returns
    /// where it went ("beside", "replaced" or "none" when the account is not in the grid) and the tab it sits by.
    pub fn open_beside(&mut self, tab: &str) -> Result<(&'static str, Option<String>), String> {
        let tabs = self.tabs_of(tab)?;
        let Some(at) = self.view.panels.iter().position(|p| p != tab && tabs.contains(p)) else { return Ok(("none", None)) };
        if self.view.panels.iter().any(|p| p == tab) {
            return Ok(("none", None)); // it has a cell already
        }
        let from = self.view.panels[at].clone();
        let mut view = self.view.clone();
        let placed = if view.panels.len() < MAX_IN_GRID {
            view.panels.insert(at + 1, tab.into());
            view.maximized = None;
            "beside"
        } else {
            view.panels[at] = tab.into();
            if view.maximized.as_deref() == Some(from.as_str()) {
                view.maximized = Some(tab.into());
            }
            "replaced"
        };
        self.set_view(&view);
        Ok((placed, Some(from)))
    }

    /// Take one panel off the grid (and out of "maximized"); the account stays.
    pub fn remove_from_view(&mut self, id: &str) {
        let mut view = self.view.clone();
        view.panels.retain(|p| p != id);
        self.set_view(&view); // also drops a "maximized" that is no longer listed
    }

    pub fn save_slot(&mut self, slot: usize) -> Result<(), String> {
        let view = self.view.clone();
        *self.slots.get_mut(slot).ok_or("Slot tidak ada.")? = Some(view);
        Ok(())
    }

    pub fn load_slot(&mut self, slot: usize) -> Result<(), String> {
        let saved = self.slots.get(slot).and_then(Clone::clone).ok_or("Slot ini masih kosong.")?;
        self.set_view(&saved);
        Ok(())
    }

    pub fn start_download(&mut self, account: &str, origin: &str, file: &str, now: u64) -> u64 {
        let id = self.downloads.iter().map(|d| d.id).max().unwrap_or(0) + 1;
        self.downloads.push(Download { id, account: account.into(), origin: origin.into(), file: file.into(), status: "running".into(), started: now });
        while self.downloads.len() > MAX_DOWNLOADS {
            self.downloads.remove(0);
        }
        id
    }

    pub fn finish_download(&mut self, id: u64, ok: bool) {
        if let Some(d) = self.downloads.iter_mut().find(|d| d.id == id) {
            d.status = if ok { "done" } else { "failed" }.into();
        }
    }
}

/// A file as read: its state, and for version 1 its accounts still in the old shape.
struct Loaded {
    state: State,
    old: Vec<AccountV1>,
}

impl State {
    /// The file's state and version. None: not JSON, or a version or shape this app does not know.
    fn read(text: &str) -> Option<(Loaded, u64)> {
        let mut value: serde_json::Value = serde_json::from_str(text).ok()?;
        let version = value.get("version")?.as_u64()?;
        let old = match version {
            1 => serde_json::from_value(value.as_object_mut()?.remove("accounts").unwrap_or_else(|| serde_json::json!([]))).ok()?,
            v if v == u64::from(VERSION) => vec![],
            _ => return None,
        };
        Some((Loaded { state: serde_json::from_value(value).ok()?, old }, version))
    }
}

impl Loaded {
    /// Version 1 accounts become accounts with tabs. Accounts that shared one profile (one login session) become
    /// one account with a tab each; a tab keeps the old account's id, so tasks, schedules, tables and layouts that
    /// name it stay valid. An address that is in no platform gets one. Returns notes for the user.
    fn into_v2(self) -> Result<(State, Vec<String>), String> {
        let Loaded { mut state, old } = self;
        let mut notes = vec![];
        let mut merged: Vec<(String, Vec<String>)> = vec![];
        for a in old {
            let known = state.modules.iter().find(|m| m.id == a.site).or_else(|| state.modules.iter().find(|m| m.start_url == a.start_url && m.domains == a.domains));
            let site = match known {
                Some(m) => m.id.clone(),
                None => state.platform_for(&a.start_url, &a.domains)?,
            };
            let tab = Tab { id: a.id.clone(), site };
            match state.accounts.iter_mut().find(|n| n.profile == a.profile) {
                Some(n) => {
                    if a.username.is_some() && n.username.is_some() && a.username != n.username {
                        notes.push(format!("Username {} dari {} tidak dipakai: akun {} memakai {}.", a.username.as_deref().unwrap_or_default(), a.label, n.label, n.username.as_deref().unwrap_or_default()));
                    }
                    n.tabs.push(tab);
                    n.username = n.username.take().or(a.username);
                    n.secret = n.secret.take().or(a.secret);
                    n.category = n.category.take().or(a.category);
                    if let Some((_, labels)) = merged.iter_mut().find(|(id, _)| *id == n.id) {
                        labels.push(a.label);
                    }
                }
                None => {
                    merged.push((a.id.clone(), vec![a.label.clone()]));
                    state.accounts.push(Account { id: a.id, profile: a.profile, label: a.label, tabs: vec![tab], category: a.category, username: a.username, secret: a.secret });
                }
            }
        }
        notes.extend(merged.iter().filter(|(_, labels)| labels.len() > 1).map(|(_, labels)| format!("Akun yang berbagi sesi kini satu akun bertab: {}.", labels.join(", "))));
        let key = |a: &Account| a.username.as_deref().map(|u| u.trim().to_lowercase()).filter(|u| !u.is_empty());
        let mut seen: Vec<String> = vec![];
        for name in state.accounts.iter().filter_map(key) {
            let same: Vec<&str> = state.accounts.iter().filter(|o| key(o).as_ref() == Some(&name)).map(|o| o.label.as_str()).collect();
            if same.len() > 1 && !seen.contains(&name) {
                notes.push(format!("{} memakai username yang sama tetapi sesinya terpisah, jadi tidak digabung. Untuk satu sesi: buka platformnya di satu akun, login, lalu hapus akun lainnya.", same.join(", ")));
            }
            seen.push(name);
        }
        // Stop is per account: an id that names a tab (a merged account's, before version 2 held accounts) names its account.
        let stopped: Vec<String> = state.stopped.iter().filter_map(|id| state.account(id).ok().map(|a| a.id.clone())).collect();
        state.stopped = stopped.iter().enumerate().filter(|(i, id)| !stopped[..*i].contains(id)).map(|(_, id)| id.clone()).collect();
        state.version = VERSION;
        Ok((state, notes))
    }
}

/// State plus its file. Every change is written atomically; if the write fails, memory is rolled back.
pub struct Store {
    path: PathBuf,
    pub state: State,
}

impl Store {
    /// Returns the store and a warning for the user if an unreadable file was set aside.
    pub fn open(path: &Path) -> Result<(Store, Option<String>), String> {
        let mut warning = None;
        let mut state = match std::fs::read_to_string(path) {
            Ok(text) => match State::read(&text) {
                Some((state, 1)) => {
                    // Version 1 is about to be rewritten in a shape older versions cannot read: keep it first.
                    let aside = path.with_extension(format!("json.bak-v1-{}", today()));
                    if !aside.exists() {
                        std::fs::copy(path, &aside).map_err(|e| format!("Salinan data lama tidak bisa dibuat, data tidak diubah: {e}"))?;
                    }
                    let (state, notes) = state.into_v2()?;
                    warning = (!notes.is_empty()).then(|| notes.join(" "));
                    state
                }
                Some((state, _)) => {
                    // A file written before scripts existed is about to be rewritten by this version, and an older
                    // version would drop what this one adds. Keep a copy of it once; never over an earlier copy.
                    if !text.contains("\"scripts\"") {
                        let aside = path.with_extension(format!("json.bak-{}", today()));
                        if !aside.exists() {
                            let _ = std::fs::copy(path, &aside);
                        }
                    }
                    state.into_v2()?.0
                }
                None => {
                    // Keep the original: it is the only record of which profile belongs to which account.
                    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
                    let aside = path.with_extension(format!("corrupt-{stamp}.json"));
                    std::fs::rename(path, &aside).map_err(|e| format!("Data aplikasi rusak dan tidak bisa dipindahkan: {e}"))?;
                    warning = Some(format!("Data aplikasi tidak terbaca. File lama disimpan sebagai {}.", aside.display()));
                    State::default()
                }
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => State::default(),
            // Any other read error must not lead to overwriting the file.
            Err(e) => return Err(format!("Data aplikasi tidak bisa dibaca: {e}")),
        };
        state.version = VERSION;
        state.view = state.clean_view(&state.view);
        let categories = &state.categories;
        for account in &mut state.accounts {
            if account.category.as_ref().is_some_and(|id| !categories.iter().any(|c| &c.id == id)) {
                account.category = None;
            }
        }
        for d in state.downloads.iter_mut().filter(|d| d.status == "running") {
            d.status = "failed".into(); // the app closed while it was in progress
        }
        Ok((Store { path: path.to_path_buf(), state }, warning))
    }

    pub fn change<T>(&mut self, edit: impl FnOnce(&mut State) -> Result<T, String>) -> Result<T, String> {
        let mut next = self.state.clone();
        let out = edit(&mut next)?;
        write_atomic(&self.path, &next).map_err(|e| format!("Gagal menyimpan data: {e}"))?;
        self.state = next;
        Ok(out)
    }
}

/// Today as `YYYYMMDD` (UTC), without a date library.
fn today() -> String {
    let days = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() / 86_400) as i64;
    let z = days + 719_468;
    let (era, doe) = (z.div_euclid(146_097), z.rem_euclid(146_097));
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let (doy, y) = (doe - (365 * yoe + yoe / 4 - yoe / 100), yoe + era * 400);
    let mp = (5 * doy + 2) / 153;
    let (day, month) = (doy - (153 * mp + 2) / 5 + 1, if mp < 10 { mp + 3 } else { mp - 9 });
    format!("{:04}{month:02}{day:02}", y + i64::from(month <= 2))
}

fn write_atomic(path: &Path, state: &State) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("tmp");
    let mut file = std::fs::File::create(&tmp)?;
    file.write_all(&serde_json::to_vec_pretty(state)?)?;
    file.sync_all()?;
    drop(file);
    std::fs::rename(&tmp, path) // replaces the old file in one step on the same volume
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sites::Terms;

    fn site() -> Site {
        Site {
            id: "generic".into(), name: "Situs umum".into(), start_url: None, allowed_domains: vec![], login_domains: vec![],
            terms: Terms { url: None, checked_on: None, manual: "unchecked".into(), agent: "unchecked".into() },
            agent_max: "none".into(), upload_folders: vec![],
        }
    }

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("rj-core-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn accounts_get_separate_profiles_and_no_secrets_are_kept() {
        let mut s = State::default();
        let a = s.add_account(&site(), " A ", "https://example.com/x?token=SECRET", "").unwrap();
        let b = s.add_account(&site(), "B", "example.com", "").unwrap();
        assert_ne!(s.account(&a).unwrap().profile, s.account(&b).unwrap().profile);
        assert_eq!(s.account(&a).unwrap().label, "A");
        assert!(!serde_json::to_string(&s).unwrap().contains("SECRET"));
        assert!(s.add_account(&site(), "  ", "example.com", "").is_err());
        assert!(s.rename_account(&a, &"x".repeat(61)).is_err());
        s.rename_account(&a, "Baru").unwrap();
        assert_eq!(s.account(&a).unwrap().label, "Baru");
    }

    #[test]
    fn closing_takes_the_panel_off_the_grid_and_keeps_the_account() {
        let mut s = State::default();
        let a = s.add_account(&site(), "A", "a.com", "").unwrap();
        let b = s.add_account(&site(), "B", "b.com", "").unwrap();
        s.set_view(&View { preset: "2".into(), panels: vec![a.clone(), b.clone()], widths: vec![1.0, 1.0], maximized: Some(a.clone()), height: 1.0 });
        s.remove_from_view(&a);
        assert_eq!((s.view.panels.clone(), s.view.maximized.clone()), (vec![b.clone()], None));
        s.remove_from_view("tidak-ada");
        assert_eq!((s.view.panels.len(), s.accounts.len()), (1, 2));
    }

    #[test]
    fn a_state_file_from_before_categories_still_loads() {
        let dir = temp("old-file");
        let path = dir.join("state.json");
        let old = r#"{"version":1,"accounts":[{"id":"a","profile":"00000000000000000000000000000000","label":"Lama","site":"generic","startUrl":"https://a.com/","domains":["a.com"]}],
            "view":{"preset":"2","panels":["a"],"widths":[1,1],"maximized":null},"slots":[null,null,null],"downloads":[],"trash":[],"stopped":[],"allStopped":true}"#;
        std::fs::write(&path, old).unwrap();
        let (store, warning) = Store::open(&path).unwrap();
        assert_eq!(warning, None, "the old file must not be set aside");
        assert_eq!(store.state.accounts[0].label, "Lama");
        assert_eq!(store.state.accounts[0].category, None);
        assert!(store.state.categories.is_empty());
        assert!(store.state.all_stopped);
    }

    #[test]
    fn categories_group_accounts_and_never_delete_them() {
        let mut s = State::default();
        let a = s.add_account(&site(), "A", "a.com", "").unwrap();
        let b = s.add_account(&site(), "B", "b.com", "").unwrap();
        let work = s.add_category(" Kerja ").unwrap();
        let home = s.add_category("Pribadi").unwrap();
        assert_eq!(s.categories[0].name, "Kerja");
        assert!(s.add_category("  ").is_err());
        assert!(s.add_category(&"x".repeat(41)).is_err());
        assert!(s.add_category("a\nb").is_err());
        assert!(s.add_category("kerja").is_err(), "the same name twice cannot be told apart");
        assert!(s.rename_category(&home, "KERJA").is_err());
        s.rename_category(&home, "pribadi").unwrap(); // only its own letter case
        assert!(s.rename_category("tidak-ada", "Z").is_err());
        s.set_account_category(&a, Some(&work)).unwrap();
        s.set_account_category(&b, Some(&home)).unwrap();
        assert!(s.set_account_category(&a, Some("tidak-ada")).is_err());
        assert!(s.set_account_category("tidak-ada", Some(&work)).is_err());
        assert_eq!(s.account(&a).unwrap().category.as_deref(), Some(work.as_str()));
        s.set_account_category(&b, None).unwrap();
        assert_eq!(s.account(&b).unwrap().category, None);
        s.delete_category(&work).unwrap();
        assert!(s.delete_category(&work).is_err());
        assert_eq!(s.accounts.len(), 2, "deleting a category keeps its accounts");
        assert_eq!(s.account(&a).unwrap().category, None);
        assert_eq!(s.categories.len(), 1);
    }

    #[test]
    fn saving_categories_is_all_or_nothing() {
        let dir = temp("save-categories");
        let mut store = Store::open(&dir.join("state.json")).unwrap().0;
        let a = store.change(|s| s.add_account(&site(), "A", "a.com", "")).unwrap();
        let one = store.change(|s| s.add_category("Satu")).unwrap();
        let two = store.change(|s| s.add_category("Dua")).unwrap();
        store.change(|s| s.set_account_category(&a, Some(&one))).unwrap();
        let before = store.state.clone();
        let name = |id: &str, name: &str| Category { id: id.into(), name: name.into() };
        let gone = [one.clone()];
        for (rename, add) in [(vec![name(&two, "  ")], None), (vec![], Some("dua")), (vec![name(&two, "Tiga")], Some("tiga"))] {
            assert!(store.change(|s| s.save_categories(&gone, &rename, add)).is_err(), "{rename:?} {add:?}");
            assert_eq!(store.state, before, "nothing may change, also not the deletion");
        }
        let three = store.change(|s| s.add_category("Tiga")).unwrap();
        store.change(|s| s.save_categories(&[], &[name(&two, " Tiga "), name(&three, "Dua")], None)).unwrap();
        assert_eq!(store.state.categories.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["Satu", "Tiga", "Dua"]);
        store.change(|s| s.save_categories(&["sudah-hilang".into(), one.clone()], &[name("sudah-hilang", "X")], Some("Satu"))).unwrap();
        assert_eq!(store.state.account(&a).unwrap().category, None);
        assert_eq!(store.state.categories.len(), 3);
    }

    #[test]
    fn opening_drops_a_category_that_no_longer_exists() {
        let dir = temp("orphan-category");
        let path = dir.join("state.json");
        let mut state = State { version: VERSION, ..Default::default() };
        let a = state.add_account(&site(), "A", "a.com", "").unwrap();
        let kept = state.add_category("Ada").unwrap();
        let b = state.add_account(&site(), "B", "b.com", "").unwrap();
        state.set_account_category(&b, Some(&kept)).unwrap();
        state.accounts[0].category = Some("hilang".into());
        write_atomic(&path, &state).unwrap();
        let (store, warning) = Store::open(&path).unwrap();
        assert_eq!(warning, None);
        assert_eq!(store.state.account(&a).unwrap().category, None);
        assert_eq!(store.state.account(&b).unwrap().category, Some(kept));
    }

    #[test]
    fn fixed_module_address_ignores_user_input() {
        let mut s = State::default();
        let mut fixed = site();
        fixed.start_url = Some("http://127.0.0.1:8791/panel.html".into());
        let id = s.add_account(&fixed, "A", "https://evil.example", "evil.example").unwrap();
        assert_eq!(s.tab_module(&id).unwrap().start_url, "http://127.0.0.1:8791/panel.html");
    }

    #[test]
    fn an_account_is_one_session_with_tabs() {
        let mut s = State::default();
        let muse = s.add_account(&site(), "Saya", "a.com", "").unwrap();
        let gmail_site = s.add_account(&site(), "Lain", "b.com", "").map(|id| s.tab(&id).unwrap().1.site.clone()).unwrap();
        // The first tab has the account's id; another tab gets its own id and shares the profile.
        let gmail = s.add_tab(&muse, &gmail_site).unwrap();
        let (account, tab) = s.tab(&gmail).unwrap();
        assert_eq!((account.id.as_str(), tab.site.as_str(), account.tabs.len()), (muse.as_str(), gmail_site.as_str(), 2));
        assert_eq!(s.account(&gmail).unwrap().id, muse, "an account command may name any of its tabs");
        assert_eq!(s.tabs_of(&gmail).unwrap(), [muse.clone(), gmail.clone()]);
        assert!(s.add_tab(&muse, "nope").is_err());
        // The platform cannot go while a tab opens it.
        assert!(s.delete_module(&gmail_site).unwrap_err().contains("2 tab"));
        // Logout gives the whole account one fresh session.
        let old = s.account(&muse).unwrap().profile.clone();
        s.reset_profile(&gmail).unwrap();
        assert!(s.account(&muse).unwrap().profile != old && s.trash == [old]);
        // Closing a tab takes it off the layouts; the last tab stays.
        s.set_view(&View { panels: vec![muse.clone(), gmail.clone()], maximized: Some(gmail.clone()), ..View::default() });
        s.close_tab(&gmail).unwrap();
        assert_eq!((s.view.panels.clone(), s.view.maximized.clone()), (vec![muse.clone()], None));
        assert!(s.close_tab(&muse).unwrap_err().contains("tab terakhir"));
        assert!(s.close_tab(&gmail).is_err());
        // Delete through a tab id removes the account, every tab and its session.
        let other = s.add_tab(&muse, &gmail_site).unwrap();
        s.set_view(&View { panels: vec![other.clone()], ..View::default() });
        s.delete_account(&other).unwrap();
        assert!(s.account(&muse).is_err() && s.view.panels.is_empty() && s.trash.len() == 2);
    }

    #[test]
    fn a_new_tab_opens_beside_its_account_like_the_plus_button() {
        let mut s = State::default();
        let muse = s.add_account(&site(), "Saya", "a.com", "").unwrap();
        let other = s.add_account(&site(), "Lain", "b.com", "").unwrap();
        let gmail_site = s.tab(&other).unwrap().1.site.clone();
        // In the grid: a cell of its own right beside the account's tab, the others keep theirs.
        s.set_view(&View { panels: vec![muse.clone(), other.clone()], maximized: Some(muse.clone()), ..View::default() });
        let gmail = s.add_tab(&muse, &gmail_site).unwrap();
        assert_eq!(s.open_beside(&gmail).unwrap(), ("beside", Some(muse.clone())));
        assert_eq!((s.view.panels.clone(), s.view.maximized.clone()), (vec![muse.clone(), gmail.clone(), other.clone()], None));
        assert_eq!(s.open_beside(&gmail).unwrap(), ("none", None), "a tab with a cell keeps it");
        // A full grid: the new tab takes the account's cell (the tab it replaces stays alive, off the grid).
        let full: Vec<String> = (0..MAX_IN_GRID - 1).map(|i| s.add_account(&site(), &format!("F{i}"), "c.com", "").unwrap()).collect();
        s.set_view(&View { panels: [vec![muse.clone()], full].concat(), maximized: Some(muse.clone()), ..View::default() });
        let mail2 = s.add_tab(&muse, &gmail_site).unwrap();
        assert_eq!(s.open_beside(&mail2).unwrap(), ("replaced", Some(muse.clone())));
        assert_eq!((s.view.panels[0].as_str(), s.view.panels.len(), s.view.maximized.as_deref()), (mail2.as_str(), MAX_IN_GRID, Some(mail2.as_str())));
        // Not in the grid: the grid stays as it is.
        let before = s.view.clone();
        let tab = s.add_tab(&other, &gmail_site).unwrap();
        assert_eq!(s.open_beside(&tab).unwrap(), ("none", None));
        assert_eq!(s.view, before);
    }

    #[test]
    fn logout_rotates_profile_and_delete_cleans_every_layout() {
        let mut s = State::default();
        let a = s.add_account(&site(), "A", "a.com", "").unwrap();
        let old = s.account(&a).unwrap().profile.clone();
        s.reset_profile(&a).unwrap();
        assert_ne!(s.account(&a).unwrap().profile, old);
        assert_eq!(s.trash, [old]);
        s.set_view(&View { preset: "3".into(), panels: vec![a.clone()], widths: vec![], maximized: Some(a.clone()), height: 1.0 });
        s.save_slot(0).unwrap();
        s.delete_account(&a).unwrap();
        assert!(s.view.panels.is_empty() && s.view.maximized.is_none());
        assert!(s.slots[0].as_ref().unwrap().panels.is_empty());
        assert_eq!(s.trash.len(), 2);
        assert!(s.delete_account(&a).is_err());
    }

    #[test]
    fn layouts_are_sanitized() {
        let mut s = State::default();
        let ids: Vec<String> = (0..MAX_IN_GRID + 3).map(|i| s.add_account(&site(), &format!("A{i}"), "a.com", "").unwrap()).collect();
        let mut panels = ids.clone();
        panels.insert(1, ids[0].clone());
        panels.push("tidak-ada".into());
        s.set_view(&View { preset: "9x9".into(), panels, widths: vec![f64::NAN, 100.0, 5.0], maximized: Some("tidak-ada".into()), height: 9.0 });
        assert_eq!(s.view.preset, "2");
        assert_eq!(s.view.panels, ids[..MAX_IN_GRID]);
        assert_eq!(s.view.widths, [1.0, 4.0]);
        assert_eq!(s.view.height, 3.0, "a height out of range is clamped");
        assert_eq!(s.view.maximized, None);
        assert_eq!(s.accounts.len(), MAX_IN_GRID + 3, "the grid limit does not limit saved accounts");
        assert!(s.load_slot(2).is_err());
        assert!(s.save_slot(3).is_err());
    }

    #[test]
    fn store_round_trip_corrupt_file_and_interrupted_download() {
        let dir = temp("store");
        let path = dir.join("state.json");
        let (mut store, warning) = Store::open(&path).unwrap();
        assert!(warning.is_none());
        let id = store.change(|s| s.add_account(&site(), "A", "a.com", "")).unwrap();
        store.change(|s| { s.start_download("A", "https://a.com", "x", 1); Ok(()) }).unwrap();
        assert!(store.change(|s| s.rename_account("nope", "x")).is_err());
        let (again, _) = Store::open(&path).unwrap();
        assert_eq!(again.state.account(&id).unwrap().label, "A");
        assert_eq!(again.state.downloads[0].status, "failed");

        std::fs::write(&path, "{ rusak").unwrap();
        let (fresh, warning) = Store::open(&path).unwrap();
        assert!(warning.is_some() && fresh.state.accounts.is_empty());
        let kept = std::fs::read_dir(&dir).unwrap().flatten().any(|f| f.file_name().to_string_lossy().contains("corrupt-"));
        assert!(kept, "unreadable data must be kept, not overwritten");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn failed_write_rolls_back_memory() {
        let dir = temp("rollback");
        let blocker = dir.join("not-a-dir");
        std::fs::write(&blocker, "x").unwrap();
        let mut store = Store { path: blocker.join("state.json"), state: State { version: VERSION, ..Default::default() } };
        assert!(store.change(|s| s.add_account(&site(), "A", "a.com", "")).is_err());
        assert!(store.state.accounts.is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn profile_ids_round_trip() {
        let id = new_id().unwrap();
        let bytes = profile_bytes(&id).unwrap();
        assert_eq!(bytes.iter().map(|b| format!("{b:02x}")).collect::<String>(), id);
        assert!(profile_bytes("zz").is_err());
    }

    fn suffix(d: &str) -> bool {
        matches!(d, "com" | "co.uk")
    }

    #[test]
    fn tabs_open_their_platform_as_it_is_now() {
        let dir = temp("modules");
        let path = dir.join("state.json");
        let mut store = Store::open(&path).unwrap().0;
        let id = store.change(|s| s.save_module(None, " Toko ", "https://toko.example.com/masuk?token=RAHASIA", "toko.example.com, cdn.example.net", &ModuleRecords::default(), &["Situs umum"], suffix)).unwrap();
        assert!(id.starts_with("u-"));
        let a = store.change(|s| s.add_account_from_module(&id, "Akun satu")).unwrap();
        assert_eq!(store.state.tab_module(&a).unwrap().start_url, "https://toko.example.com/masuk");
        assert!(!serde_json::to_string(&store.state).unwrap().contains("RAHASIA"));
        // Editing the platform reaches its tabs.
        store.change(|s| s.save_module(Some(&id), "Toko baru", "https://toko.example.com/", "example.com", &ModuleRecords::default(), &[], suffix)).unwrap();
        assert_eq!(store.state.tab_module(&a).unwrap().domains, ["example.com"]);
        // A platform in use cannot be deleted; once its tabs are gone it can, and the session stays until then.
        let profile = store.state.account(&a).unwrap().profile.clone();
        assert!(store.change(|s| s.delete_module(&id)).is_err());
        assert_eq!((store.state.account(&a).unwrap().profile.clone(), store.state.trash.len()), (profile, 0));
        store.change(|s| s.delete_account(&a)).unwrap();
        store.change(|s| s.delete_module(&id)).unwrap();
        assert!(store.change(|s| s.add_account_from_module(&id, "Lagi")).is_err());
        assert!(store.change(|s| s.delete_module(&id)).is_err());
        // Saved and read back.
        let kept = store.change(|s| s.save_module(None, "Simpan", "a.example.org", "", &ModuleRecords::default(), &[], suffix)).unwrap();
        let again = Store::open(&path).unwrap().0;
        assert_eq!(again.state.modules.iter().map(|m| (m.id.clone(), m.domains.clone())).collect::<Vec<_>>(), [(kept, vec!["a.example.org".to_string()])]);
    }

    #[test]
    fn modules_are_checked_as_strictly_as_a_typed_address() {
        let mut s = State::default();
        let mut add = |name: &str, address: &str, domains: &str| s.save_module(None, name, address, domains, &ModuleRecords::default(), &["Situs umum"], suffix);
        assert!(add("Ok", "a.example.org", "").is_ok());
        for (name, address, domains) in [
            ("", "a.example.org", ""), (&"x".repeat(61), "a.example.org", ""), ("a
b", "a.example.org", ""),
            ("ok", "a.example.org", ""), ("situs UMUM", "b.example.org", ""),
            ("B", "http://b.example.org", ""), ("B", "https://user:pw@b.example.org", ""), ("B", "javascript:alert(1)", ""), ("B", "", ""),
            ("B", "https://b.example.org", "com"), ("B", "https://b.example.org", "b.example.org, co.uk"), ("B", "https://b.example.org", "tauri.localhost"),
            ("B", "https://b.example.org", "other.example.org"), ("B", "https://b.example.org", "not a domain!"),
        ] {
            assert!(add(name, address, domains).is_err(), "{name:?} {address:?} {domains:?}");
        }
        assert!(add("Lokal", "http://127.0.0.1:8791/", "127.0.0.1").is_ok(), "this PC may use plain http");
        assert_eq!(s.modules.len(), 2, "a refused module leaves nothing behind");
        assert!(s.save_module(Some("tidak-ada"), "C", "c.example.org", "", &ModuleRecords::default(), &[], suffix).is_err());
        let first = s.modules[0].id.clone();
        assert!(s.save_module(Some(&first), "Ok", "a.example.org", "", &ModuleRecords::default(), &[], suffix).is_ok(), "keeping its own name is fine");
        for i in 0..MAX_MODULES {
            let _ = s.save_module(None, &format!("M{i}"), "m.example.org", "", &ModuleRecords::default(), &[], suffix);
        }
        assert_eq!(s.modules.len(), MAX_MODULES);
    }

    #[test]
    fn a_state_file_from_before_modules_still_loads() {
        let dir = temp("old-modules");
        let path = dir.join("state.json");
        std::fs::write(&path, r#"{"version":1,"accounts":[{"id":"a","profile":"00000000000000000000000000000000","label":"Lama","site":"generic","startUrl":"https://a.com/","domains":["a.com"]}],"categories":[],"view":{"preset":"2","panels":["a"],"widths":[1,1],"maximized":null}}"#).unwrap();
        let (store, warning) = Store::open(&path).unwrap();
        // The typed address became a platform of its own, opened by the account's one tab.
        assert_eq!((warning, store.state.modules.len(), store.state.accounts.len()), (None, 1, 1));
        assert_eq!(store.state.tab_module("a").unwrap().start_url, "https://a.com/");
    }

    #[test]
    fn weekly_hourly_and_paused_schedules_tasks_that_run_tables_and_kumpulan() {
        let mut s = State::default();
        let week = s.add_schedule("tugas", "Laporan", &[], "09:00", "mingguan", 1, 0).unwrap();
        let hours = s.add_schedule("tugas", "Cek", &[], "06:00", "jam", 0, 6).unwrap();
        assert!(s.add_schedule("tugas", "x", &[], "06:00", "jam", 0, 0).is_err(), "every 0 hours");
        assert!(s.add_schedule("tugas", "x", &[], "06:00", "mingguan", 7, 0).is_err(), "no 8th day");
        assert!(s.take_due("2026-12-08", 2, 540).is_empty(), "Selasa, not Senin; 09:00 is no 6-hour slot");
        let due: Vec<String> = s.take_due("2026-12-07", 1, 540).into_iter().map(|j| j.id).collect();
        assert_eq!(due, [week.clone()]);
        assert_eq!(s.take_due("2026-12-07", 1, 720 + 3).len(), 1, "12:00, the second 6-hour slot");
        assert!(s.take_due("2026-12-07", 1, 720 + 5).is_empty(), "once per slot");
        assert!(s.toggle_schedule(&hours).unwrap());
        assert!(s.take_due("2026-12-07", 1, 1080).is_empty(), "paused");
        assert!(!s.toggle_schedule(&hours).unwrap());
        assert_eq!(s.take_due("2026-12-07", 1, 1080).len(), 1);

        let a = s.push_account("x", "A".into()).unwrap();
        s.add_recording("Posting", 2, "sealed".into()).unwrap();
        let rec = s.recordings[0].id.clone();
        let run = |kind: &str, target: &str, accounts: Vec<String>| Some(Run { kind: kind.into(), target: target.into(), accounts });
        assert!(s.add_task("x", None, run("rekaman", &rec, vec![]), 1).is_err(), "no account");
        assert!(s.add_task("x", None, run("skrip", &rec, vec![a.clone()]), 1).is_err(), "pasted scripts never run on their own");
        let t = s.add_task("Posting promo", None, run("rekaman", &rec, vec![a.clone()]), 1).unwrap();
        assert_eq!(s.tasks[0].status, "dikerjakan");
        assert!(s.take_task("claude", 2).is_none(), "agents never take what the app runs");
        s.end_run(&t, false, "berhenti di langkah 2", 3).unwrap();
        assert_eq!(s.tasks[0].status, "gagal");
        assert_eq!(s.retry_task(&t, 4).unwrap().status, "dikerjakan");

        assert!(s.add_table("Pesanan", &a, 0).is_err() && s.add_table("Pesanan", "tidak-ada", 1).is_err());
        let table = s.add_table(" Pesanan ", &a, 2).unwrap();
        s.table_fetched(&table, 128, 5).unwrap();
        assert_eq!((s.tables[0].name.as_str(), s.tables[0].rows, s.tables[0].fetched), ("Pesanan", 128, Some(5)));
        s.add_schedule("data", &table, &[], "08:00", "harian", 0, 0).unwrap();
        s.delete_table(&table).unwrap();
        assert!(s.schedules.iter().all(|j| j.kind != "data"), "its schedules go with it");

        let list = s.add_material("Judul", "kumpulan", "Satu\n\n Dua \n", 7).unwrap();
        let m = s.material(&list).unwrap();
        assert_eq!((m.text_for(0), m.text_for(1), m.text_for(2), m.updated), (Some("Satu".into()), Some("Dua".into()), Some("Satu".into()), 7));
        s.rebind_recording(&rec, "sealed2".into(), vec![list.clone()]).unwrap();
        assert!(s.delete_material(&list).is_err(), "a recording types it");
        s.rebind_recording(&rec, "sealed3".into(), vec![]).unwrap();
        s.delete_material(&list).unwrap();
    }

    #[cfg(windows)] // Windows paths and drives: nothing to check on another system
    #[test]
    fn module_records_need_a_dated_terms_check_for_agent_access() {
        let mut s = State::default();
        let records = |agent_max: &str, terms: &str, on: &str| ModuleRecords { agent_max: agent_max.into(), terms_url: terms.into(), checked_on: on.into(), login_domains: "login.example.org".into(), upload_folders: "C:\\Unggah".into() };
        let save = |s: &mut State, r: &ModuleRecords| s.save_module(None, "Toko", "https://toko.example.org/", "", r, &[], |_| false);
        assert!(save(&mut s, &records("act", "", "")).is_err(), "act without terms");
        assert!(save(&mut s, &records("read", "https://toko.example.org/terms", "2026-13-01")).is_err(), "no 13th month");
        assert!(save(&mut s, &records("semua", "", "")).is_err());
        let id = save(&mut s, &records("act", "https://toko.example.org/terms", "2026-12-08")).unwrap();
        let m = s.modules.iter().find(|m| m.id == id).unwrap();
        assert_eq!((m.agent_max.as_str(), m.checked_on.as_deref(), m.login_domains.clone(), m.upload_folders.clone()), ("act", Some("2026-12-08"), vec!["login.example.org".to_string()], vec!["C:\\Unggah".to_string()]));
    }

    #[test]
    fn schedules_run_once_a_day_and_only_near_their_time() {
        let mut s = State::default();
        assert_eq!((day_minute("08:30"), day_minute("8:05"), day_minute("24:00"), day_minute("08:7x"), day_minute("08:300")), (Some(510), Some(485), None, None, None));
        let task = s.add_schedule("tugas", " Cek pesan ", &[], "8:30", "harian", 0, 0).unwrap();
        assert_eq!((s.schedules[0].time.as_str(), s.schedules[0].target.as_str()), ("08:30", "Cek pesan"));
        assert!(s.add_schedule("tugas", "x", &[], "pagi", "harian", 0, 0).is_err());
        assert!(s.add_schedule("rekaman", "r-tidak", &[], "09:00", "harian", 0, 0).is_err(), "unknown recording");
        assert!(s.take_due("2026-12-08", 2, 509).is_empty(), "too early");
        assert_eq!(s.take_due("2026-12-08", 2, 512).len(), 1);
        assert!(s.take_due("2026-12-08", 2, 513).is_empty(), "once a day");
        assert!(s.take_due("2026-12-09", 2, 510 + SCHEDULE_GRACE).is_empty(), "too late today, waits for tomorrow");
        assert_eq!(s.take_due("2026-12-10", 2, 510).len(), 1);
        s.delete_schedule(&task).unwrap();
        assert!(s.schedules.is_empty());
    }

    #[test]
    fn materials_are_checked_found_and_deleted() {
        let mut s = State::default();
        let text = s.add_material(" Salam ", "teks", "Halo, terima kasih sudah menghubungi kami.", 1).unwrap();
        let file = s.add_material("Logo", "file", "  C:\\gambar\\logo.png ", 1).unwrap();
        assert!(s.add_material("x", "gambar", "y", 1).is_err(), "unknown kind");
        assert!(s.add_material("", "teks", "y", 1).is_err());
        assert!(s.add_material("x", "teks", " ", 1).is_err());
        assert!(s.add_material("x", "teks", &"a".repeat(20_001), 1).is_err());
        assert_eq!(s.material(&text).unwrap().name, "Salam");
        assert_eq!(s.material(&file).unwrap().value, "C:\\gambar\\logo.png");
        s.delete_material(&text).unwrap();
        assert!(s.material(&text).is_err());
        assert!(s.delete_material(&text).is_err());
    }

    #[test]
    fn tasks_are_taken_in_order_and_finished_only_by_their_agent() {
        let mut s = State::default();
        let first = s.add_task(" Cek pesan baru ", None, None, 1).unwrap();
        let second = s.add_task("Balas komentar", None, None, 2).unwrap();
        assert!(s.add_task("  ", None, None, 3).is_err());
        assert!(s.add_task("x", Some("tidak-ada"), None, 3).is_err());
        let taken = s.take_task("satu", 4).unwrap();
        assert_eq!((taken.id.as_str(), taken.title.as_str(), taken.status.as_str()), (first.as_str(), "Cek pesan baru", "dikerjakan"));
        assert_eq!(s.take_task("dua", 5).unwrap().id, second);
        assert!(s.take_task("tiga", 6).is_none(), "nothing left in the queue");
        assert!(s.finish_task(&first, "dua", true, "", 7).is_err(), "another agent's task");
        s.finish_task(&first, "satu", true, "3 pesan dibalas", 7).unwrap();
        assert!(s.finish_task(&first, "satu", false, "", 8).is_err(), "only once");
        s.finish_task(&second, "dua", false, "  ", 8).unwrap();
        assert_eq!((s.tasks[0].status.as_str(), s.tasks[0].result.as_deref()), ("selesai", Some("3 pesan dibalas")));
        assert_eq!((s.tasks[1].status.as_str(), s.tasks[1].result.as_deref()), ("gagal", None));
        s.retry_task(&second, 9).unwrap();
        assert_eq!((s.tasks[1].status.as_str(), &s.tasks[1].agent), ("antre", &None));
        // An app closed during the built-in agent's task: that one fails at the next start, others stay as they are.
        let mine = s.add_task("Punya bawaan", None, None, 10).unwrap();
        s.take_task("dua", 11);
        s.take_task("bawaan", 12);
        assert_eq!(s.fail_unfinished("bawaan", "Aplikasi ditutup saat tugas berjalan.", 13), 1);
        let t = s.tasks.iter().find(|t| t.id == mine).unwrap();
        assert_eq!((t.status.as_str(), t.result.as_deref()), ("gagal", Some("Aplikasi ditutup saat tugas berjalan.")));
        assert_eq!(s.tasks[1].status, "dikerjakan", "another agent's task stays");
        s.delete_task(&first).unwrap();
        assert!(s.delete_task(&first).is_err());
    }

    #[test]
    fn recordings_are_added_deleted_and_checked() {
        let mut s = State::default();
        let id = s.add_recording(" Isi form ", 3, "sealed".into()).unwrap();
        assert_eq!((s.recordings[0].name.as_str(), s.recordings[0].count), ("Isi form", 3));
        assert!(s.add_recording("", 1, String::new()).is_err());
        assert!(s.add_recording("Kosong", 0, String::new()).is_err());
        s.delete_recording(&id).unwrap();
        assert!(s.recordings.is_empty() && s.delete_recording(&id).is_err());
        for i in 0..MAX_SCRIPTS {
            s.add_recording(&format!("r{i}"), 1, String::new()).unwrap();
        }
        assert!(s.add_recording("lagi", 1, String::new()).is_err());
    }

    #[test]
    fn scripts_are_added_changed_deleted_and_checked() {
        let mut s = State::default();
        let id = s.save_script(None, " Overlay ", "javascript:alert(1)").unwrap();
        assert_eq!(s.scripts[0].name, "Overlay");
        s.save_script(Some(&id), "Baru", "x()").unwrap();
        assert_eq!((s.scripts[0].name.as_str(), s.scripts[0].code.as_str()), ("Baru", "x()"));
        assert!(s.save_script(None, " ", "x").is_err());
        assert!(s.save_script(None, "A", "  ").is_err());
        // the user's own text has no length limit
        let long = "x".repeat(3_000_000);
        s.save_script(Some(&id), "Baru", &long).unwrap();
        assert_eq!(s.scripts[0].code.len(), long.len());
        assert!(s.save_script(Some("nope"), "A", "x").is_err());
        s.delete_script(&id).unwrap();
        assert!(s.scripts.is_empty() && s.delete_script(&id).is_err());
        for i in 0..MAX_SCRIPTS {
            s.save_script(None, &format!("s{i}"), "x").unwrap();
        }
        assert!(s.save_script(None, "extra", "x").is_err());
    }

    #[test]
    fn bulk_account_operations_report_per_row_and_keep_sessions_only_when_asked() {
        let module = |id: &str| Module { id: id.into(), name: id.to_uppercase(), start_url: format!("https://{id}.example.org/"), domains: vec![format!("{id}.example.org")], ..Default::default() };
        let mut s = State::default();
        s.modules.extend([module("m"), module("n")]);
        let rows: Vec<NewAccount> = ["a", "", "c"].iter().map(|l| NewAccount { label: l.to_string(), username: Some(" u@x ".into()), secret: Some("BLOB".into()) }).collect();
        let made = s.add_accounts("m", None, &rows).unwrap();
        assert!(made[0].is_ok() && made[1].is_err() && made[2].is_ok());
        assert_eq!(s.accounts.len(), 2);
        assert_eq!((s.accounts[0].username.as_deref(), s.accounts[0].secret.as_deref()), (Some("u@x"), Some("BLOB")));
        assert!(s.add_accounts("zz", None, &rows).is_err() && s.add_accounts("m", Some("zz"), &rows).is_err());
        assert!(s.add_accounts("m", None, &vec![NewAccount { label: "x".into(), ..Default::default() }; MAX_BULK + 1]).is_err());
        let ids: Vec<String> = s.accounts.iter().map(|a| a.id.clone()).collect();
        assert!(s.rename_accounts(&ids, "tanpa").is_err());
        assert!(s.rename_accounts(&ids, "akun-{n}").unwrap().iter().all(Result::is_ok));
        assert_eq!((s.accounts[0].label.as_str(), s.accounts[1].label.as_str()), ("akun-1", "akun-2"));
        s.set_credentials(&ids[0], Some(""), Some(None)).unwrap();
        assert_eq!((s.accounts[0].username.clone(), s.accounts[0].secret.clone()), (None, None));
        s.set_credentials(&ids[1], Some("new"), None).unwrap();
        assert_eq!((s.accounts[1].username.as_deref(), s.accounts[1].secret.as_deref()), (Some("new"), Some("BLOB")), "no change to the password when not given");
        s.set_credentials(&ids[1], None, Some(Some("B2".into()))).unwrap();
        assert_eq!((s.accounts[1].username.as_deref(), s.accounts[1].secret.as_deref()), (Some("new"), Some("B2")), "no username given: the old one stays");
        assert_eq!(s.remove_accounts(&ids, false).unwrap(), 2);
        assert!(s.trash.is_empty(), "sessions kept: {:?}", s.trash);
        let mut t = State::default();
        t.modules.push(module("m"));
        let id = t.add_accounts("m", None, &rows[..1]).unwrap().remove(0).unwrap();
        let profile = t.account(&id).unwrap().profile.clone();
        t.remove_accounts(&[id], true).unwrap();
        assert_eq!(t.trash, vec![profile]);
    }

    #[test]
    fn version_1_accounts_become_sessions_with_tabs() {
        let dir = temp("v1");
        let path = dir.join("state.json");
        let p = |c: char| c.to_string().repeat(32);
        let old = format!(
            r#"{{"version":1,"modules":[{{"id":"muse","name":"muse.ai","startUrl":"https://muse.ai/","domains":["muse.ai"]}},{{"id":"flow","name":"Flow","startUrl":"https://labs.google/","domains":["labs.google"]}}],
            "accounts":[
              {{"id":"m1","profile":"{a}","label":"Muse saya","site":"muse","startUrl":"https://muse.ai/","domains":["muse.ai"],"username":"saya@contoh.com"}},
              {{"id":"f1","profile":"{a}","label":"Flow saya","site":"flow","startUrl":"https://labs.google/","domains":["labs.google"],"secret":"BLOB","category":"k"}},
              {{"id":"g1","profile":"{a}","label":"Umum saya","site":"generic","startUrl":"https://mail.google.com/","domains":["mail.google.com"],"username":"lain@contoh.com"}},
              {{"id":"m2","profile":"{b}","label":"Muse dua","site":"muse","startUrl":"https://muse.ai/","domains":["muse.ai"],"username":"SAYA@contoh.com"}},
              {{"id":"x1","profile":"{c}","label":"Hilang","site":"dihapus","startUrl":"https://mail.google.com/","domains":["mail.google.com"]}}],
            "categories":[{{"id":"k","name":"Kerja"}}],
            "tasks":[{{"id":"t","title":"x","account":"f1","status":"antre","agent":null,"result":null,"created":1,"updated":1}}],
            "view":{{"preset":"2","panels":["f1","m2"],"widths":[1,1],"maximized":"m2"}},"stopped":["m2","f1","m1"]}}"#,
            a = p('a'), b = p('b'), c = p('c')
        );
        std::fs::write(&path, &old).unwrap();
        let (store, warning) = Store::open(&path).unwrap();
        let s = &store.state;
        // The three that shared one profile are one account, a tab each, in list order, keeping the old ids.
        let first = s.account("m1").unwrap();
        assert_eq!((first.label.as_str(), first.profile.clone(), s.accounts.len()), ("Muse saya", p('a'), 3));
        assert_eq!(first.tabs.iter().map(|t| (t.id.as_str(), t.site.as_str())).collect::<Vec<_>>()[..2], [("m1", "muse"), ("f1", "flow")]);
        assert_eq!((first.username.as_deref(), first.secret.as_deref(), first.category.as_deref()), (Some("saya@contoh.com"), Some("BLOB"), Some("k")));
        // A typed address and a deleted platform's address became one platform, shared by both.
        let made = &first.tabs[2].site;
        assert_eq!((s.tab_module("g1").unwrap().start_url.as_str(), &s.tab("x1").unwrap().1.site), ("https://mail.google.com/", made));
        assert_eq!(s.modules.len(), 3);
        // Everything that named an old account names its tab now.
        assert_eq!((s.tab("f1").unwrap().0.id.as_str(), s.view.panels.clone(), s.view.maximized.as_deref()), ("m1", vec!["f1".to_string(), "m2".to_string()], Some("m2")));
        assert_eq!((s.tasks[0].account.as_deref(), s.stopped.clone()), (Some("f1"), vec!["m2".to_string(), "m1".to_string()]), "Stop names accounts, once each");
        // The user is told what was merged, what was dropped and what was left apart.
        let warning = warning.unwrap();
        assert!(warning.contains("Muse saya, Flow saya, Umum saya") && warning.contains("lain@contoh.com") && warning.contains("Muse saya, Muse dua"), "{warning}");
        // The old file is kept once, as it was; the next start reads version 2 and changes nothing.
        let copy = path.with_extension(format!("json.bak-v1-{}", today()));
        assert_eq!(std::fs::read_to_string(&copy).unwrap(), old);
        let mut store = store;
        store.change(|_| Ok(())).unwrap();
        let (again, warning) = Store::open(&path).unwrap();
        assert_eq!((again.state.accounts, warning), (store.state.accounts.clone(), None));
        assert_eq!(std::fs::read_to_string(&copy).unwrap(), old);
    }

    #[test]
    fn an_unknown_version_is_set_aside() {
        let dir = temp("v9");
        let path = dir.join("state.json");
        std::fs::write(&path, r#"{"version":9,"accounts":[]}"#).unwrap();
        let (store, warning) = Store::open(&path).unwrap();
        assert!(store.state.accounts.is_empty() && warning.unwrap().contains("tidak terbaca"));
    }

    #[test]
    fn a_state_file_from_before_scripts_is_copied_once_before_it_is_rewritten() {
        let dir = temp("backup");
        let path = dir.join("state.json");
        std::fs::write(&path, r#"{"version":2,"accounts":[],"modules":[]}"#).unwrap();
        let mut store = Store::open(&path).unwrap().0;
        let copies = || std::fs::read_dir(&dir).unwrap().filter_map(Result::ok).filter(|e| e.file_name().to_string_lossy().starts_with("state.json.bak-")).count();
        assert_eq!(copies(), 1);
        let copy = std::fs::read_dir(&dir).unwrap().filter_map(Result::ok).find(|e| e.file_name().to_string_lossy().starts_with("state.json.bak-")).unwrap().path();
        assert_eq!(std::fs::read_to_string(&copy).unwrap(), r#"{"version":2,"accounts":[],"modules":[]}"#, "the copy is the old file as it was");
        assert_eq!(copy.file_name().unwrap().to_string_lossy().len(), "state.json.bak-".len() + 8);
        store.change(|s| s.save_script(None, "A", "x").map(|_| ())).unwrap();
        drop(Store::open(&path).unwrap());
        assert_eq!(copies(), 1, "a file that already has scripts is not copied again");
        assert!(std::fs::read_to_string(&copy).unwrap().contains("accounts"), "the first copy is never overwritten");
    }

    #[test]
    fn a_pasted_bookmarklet_is_read_like_a_browser_reads_it() {
        assert_eq!(script_source("javascript:(function()%7Balert(1)%7D)()"), "{\n(function(){alert(1)})()\n}");
        assert_eq!(script_source("JavaScript: x %zz 50%"), "{\n x %zz 50%\n}");
        assert_eq!(script_source("  let a = 'x%20y';  "), "{\nlet a = 'x%20y';\n}", "no prefix: nothing is decoded");
        assert_eq!(script_source("javascript:%E2%9C%93"), "{\n\u{2713}\n}");
        assert_eq!(script_source("javascript:%FF"), "{\n%FF\n}", "bad utf-8 stays as typed");
    }

    #[test]
    fn built_in_platforms_are_copied_once_and_then_belong_to_the_user() {
        let mut muse = site();
        (muse.id, muse.name, muse.start_url, muse.allowed_domains) = ("muse-ai".into(), "muse.ai".into(), Some("https://muse.ai/".into()), vec!["muse.ai".into()]);
        let built_in = [site(), muse];
        let mut s = State::default();
        s.seed_platforms(&built_in);
        // The one without an address (generic) cannot be a platform.
        assert_eq!(s.modules, [Module { id: "muse-ai".into(), name: "muse.ai".into(), start_url: "https://muse.ai/".into(), domains: vec!["muse.ai".into()], agent_max: "none".into(), ..Default::default() }]);
        let a = s.add_account_from_module("muse-ai", "Satu").unwrap();
        assert_eq!(s.tab_module(&a).unwrap().domains, ["muse.ai"]);
        // Edited: its tabs open the new address.
        s.save_module(Some("muse-ai"), "Muse", "https://muse.example.org/", "muse.example.org", &ModuleRecords::default(), &["Situs umum"], |_| false).unwrap();
        assert_eq!(s.tab_module(&a).unwrap().start_url, "https://muse.example.org/");
        // Deleted once unused: it does not come back at the next start.
        s.delete_account(&a).unwrap();
        s.delete_module("muse-ai").unwrap();
        s.seed_platforms(&built_in);
        assert!(s.modules.is_empty());
    }

    #[test]
    fn a_custom_number_of_columns_is_limited_and_saved() {
        let mut s = State::default();
        let ids: Vec<String> = (0..9).map(|i| s.add_account(&site(), &format!("A{i}"), "a.com", "").unwrap()).collect();
        for (given, want, columns) in [("custom:5", "custom:5", 5), ("custom:1", "custom:1", 1), ("custom:9", "custom:9", 9), ("3", "3", 3), ("2x2", "2x2", 2),
            ("custom:0", "2", 2), ("custom:10", "2", 2), ("custom:05", "2", 2), ("custom:-1", "2", 2), ("custom:", "2", 2), ("custom:x", "2", 2), ("custom:99999999999999999999", "2", 2), ("custom 4", "2", 2)] {
            s.set_view(&View { preset: given.into(), panels: ids.clone(), widths: vec![2.0; 20], maximized: None, height: 1.0 });
            assert_eq!((s.view.preset.as_str(), s.view.widths.len()), (want, columns), "{given}");
        }
        s.set_view(&View { preset: "custom:6".into(), panels: ids.clone(), widths: vec![1.0, 9.0], maximized: None, height: f64::NAN });
        assert_eq!(s.view.widths, [1.0, 4.0, 1.0, 1.0, 1.0, 1.0]);
        assert_eq!(s.view.height, 1.0, "a height that is not a number becomes the usual one");
        s.save_slot(0).unwrap();
        s.set_view(&View::default());
        s.load_slot(0).unwrap();
        assert_eq!(s.view.preset, "custom:6");
    }

    fn wf_nodes(json: &str) -> Vec<crate::workflow::Node> {
        serde_json::from_str(json).unwrap()
    }

    fn wf_edges(json: &str) -> Vec<crate::workflow::Edge> {
        serde_json::from_str(json).unwrap()
    }

    /// Akun -> Tunggu: the smallest graph that passes validation and refers to nothing.
    fn valid_graph() -> (Vec<crate::workflow::Node>, Vec<crate::workflow::Edge>) {
        (
            wf_nodes(r#"[{"id":"a","kind":"akun","x":0,"y":0,"config":{}},{"id":"t","kind":"tunggu","x":0,"y":0,"config":{}}]"#),
            wf_edges(r#"[{"from":"a","fromPort":"panel","to":"t","toPort":"panel"}]"#),
        )
    }

    #[test]
    fn workflow_tambah_simpan_gandakan_hapus() {
        let mut s = State::default();
        assert!(s.add_workflow("  ", 1).is_err());
        let max = crate::workflow::NAME_MAX;
        assert!(s.add_workflow(&"x".repeat(max + 1), 1).is_err());
        let id = s.add_workflow(" Video produk ", 1).unwrap();
        assert!(id.starts_with("w-") && id.len() == 10);
        assert_eq!((s.workflow(&id).unwrap().name.as_str(), s.workflow(&id).unwrap().nodes.len()), ("Video produk", 0));
        let (nodes, edges) = valid_graph();
        s.save_workflow(&id, "Video kaos", nodes, edges, 5).unwrap();
        assert_eq!((s.workflow(&id).unwrap().name.as_str(), s.workflow(&id).unwrap().nodes.len(), s.workflow(&id).unwrap().updated), ("Video kaos", 2, 5));
        let copy = s.duplicate_workflow(&id, 6).unwrap();
        assert_ne!(copy, id);
        assert_eq!((s.workflow(&copy).unwrap().name.as_str(), s.workflow(&copy).unwrap().nodes.len()), ("Video kaos (salinan)", 2));
        let long = s.add_workflow(&"y".repeat(max), 7).unwrap();
        assert!(s.save_workflow(&long, &"y".repeat(max + 1), vec![], vec![], 7).is_err(), "the canvas name has the same limit");
        let long_copy = s.duplicate_workflow(&long, 8).unwrap();
        assert_eq!(s.workflow(&long_copy).unwrap().name.chars().count(), max);
        s.delete_workflow(&id).unwrap();
        assert_eq!(s.workflow(&id).unwrap_err(), "Workflow tidak ada.");
        assert!(s.delete_workflow(&id).is_err());
        while s.workflows.len() < crate::workflow::MAX_WORKFLOWS {
            s.add_workflow("Isi", 9).unwrap();
        }
        assert_eq!(s.add_workflow("Satu lagi", 9).unwrap_err(), "Paling banyak 30 workflow.");
    }

    #[test]
    fn workflow_draf_tidak_divalidasi() {
        let mut s = State::default();
        let id = s.add_workflow("Draf", 1).unwrap();
        let broken = wf_nodes(r#"[{"id":"x","kind":"tidak_dikenal","x":0,"y":0,"config":{}}]"#);
        s.save_workflow(&id, "Draf", broken, vec![], 2).unwrap();
        let too_many = (0..=crate::workflow::MAX_NODES)
            .map(|i| crate::workflow::Node { id: format!("n{i}"), kind: "akun".into(), x: 0.0, y: 0.0, config: Default::default() })
            .collect();
        assert!(s.save_workflow(&id, "Draf", too_many, vec![], 3).is_err());
        assert!(s.save_workflow("w-tidak", "Draf", vec![], vec![], 3).is_err());
    }

    #[test]
    fn tugas_workflow_butuh_graf_valid() {
        let mut s = State::default();
        let a = s.add_account(&site(), "A", "a.com", "").unwrap();
        let id = s.add_workflow("Video", 1).unwrap();
        let run = |accounts: Vec<String>| Some(Run { kind: "workflow".into(), target: id.clone(), accounts });
        let err = s.add_task("Video", None, run(vec![a.clone()]), 1).unwrap_err();
        assert!(err.starts_with("Workflow belum siap:"), "{err}");
        let (nodes, edges) = valid_graph();
        s.save_workflow(&id, "Video", nodes, edges, 2).unwrap();
        assert!(s.add_task("Video", None, run(vec![]), 3).is_err(), "no account");
        assert!(s.add_task("Video", None, run(vec!["tidak-ada".into()]), 3).is_err(), "unknown account");
        s.add_task("Video", None, run(vec![a.clone()]), 3).unwrap();
        assert_eq!(s.tasks[0].status, "dikerjakan");
        assert_eq!(
            s.add_task("x", None, Some(Run { kind: "skrip".into(), target: id.clone(), accounts: vec![a.clone()] }), 4).unwrap_err(),
            "Tugas hanya bisa menjalankan skrip rekaman, tabel Data, atau workflow."
        );
        let j = s.add_schedule("workflow", &id, std::slice::from_ref(&a), "08:00", "harian", 0, 0).unwrap();
        assert_eq!(s.schedules.iter().find(|x| x.id == j).unwrap().accounts, vec![a.clone()]);
        assert!(s.add_schedule("workflow", &id, &[], "08:00", "harian", 0, 0).is_err(), "no account");
        assert!(s.add_schedule("workflow", "w-tidak", &[a], "08:00", "harian", 0, 0).is_err());
    }

    fn workflow_using(s: &mut State, node: &str) -> String {
        let id = s.add_workflow("Pemakai", 1).unwrap();
        s.save_workflow(&id, "Pemakai", wf_nodes(&format!("[{node}]")), vec![], 2).unwrap();
        id
    }

    #[test]
    fn bahan_dipakai_workflow_tidak_bisa_dihapus() {
        let mut s = State::default();
        let b = s.add_material("Kaos", "file", "C:/kaos.png", 1).unwrap();
        let w = workflow_using(&mut s, &format!(r#"{{"id":"b","kind":"bahan","x":0,"y":0,"config":{{"bahan":"{b}"}}}}"#));
        assert_eq!(s.delete_material(&b).unwrap_err(), "Bahan ini dipakai oleh workflow \"Pemakai\".");
        s.delete_workflow(&w).unwrap();
        s.delete_material(&b).unwrap();
    }

    #[test]
    fn rekaman_dipakai_workflow_tidak_bisa_dihapus() {
        let mut s = State::default();
        let r = s.add_recording("Posting", 2, "sealed".into()).unwrap();
        let w = workflow_using(&mut s, &format!(r#"{{"id":"r","kind":"rekaman","x":0,"y":0,"config":{{"rekaman":"{r}"}}}}"#));
        assert_eq!(s.delete_recording(&r).unwrap_err(), "Rekaman ini dipakai oleh workflow \"Pemakai\".");
        s.delete_workflow(&w).unwrap();
        s.delete_recording(&r).unwrap();
    }

    #[test]
    fn hapus_workflow_membersihkan_jadwal() {
        let mut s = State::default();
        let a = s.add_account(&site(), "A", "a.com", "").unwrap();
        let id = s.add_workflow("Video", 1).unwrap();
        s.add_schedule("workflow", &id, &[a], "08:00", "harian", 0, 0).unwrap();
        s.add_schedule("tugas", "Cek", &[], "09:00", "harian", 0, 0).unwrap();
        s.delete_workflow(&id).unwrap();
        assert_eq!(s.schedules.iter().map(|j| j.kind.as_str()).collect::<Vec<_>>(), vec!["tugas"]);
    }

    #[test]
    fn state_lama_tanpa_workflow() {
        let s: State = serde_json::from_str("{}").unwrap();
        assert!(s.workflows.is_empty());
    }

    #[test]
    fn ulang_tugas_selesai_buang_catatan() {
        let mut s = State::default();
        let a = s.add_account(&site(), "A", "a.com", "").unwrap();
        let id = s.add_workflow("Video", 1).unwrap();
        let (nodes, edges) = valid_graph();
        s.save_workflow(&id, "Video", nodes, edges, 2).unwrap();
        let t = s.add_task("Video", None, Some(Run { kind: "workflow".into(), target: id, accounts: vec![a.clone()] }), 3).unwrap();
        let mut log = crate::workflow::run::Log::default();
        log.done.push(("a".into(), None));
        s.set_progress(&t, &a, log.clone()).unwrap();
        s.end_run(&t, false, "gagal", 4).unwrap();
        s.retry_task(&t, 5).unwrap();
        assert_eq!(s.tasks[0].progress.as_ref().unwrap().accounts[&a], log, "a failed run resumes");
        s.end_run(&t, true, "selesai", 6).unwrap();
        s.retry_task(&t, 7).unwrap();
        assert_eq!(s.tasks[0].progress, None, "a finished run starts over");
        assert!(s.set_progress("tidak-ada", &a, log).is_err());
        assert!(!serde_json::to_string(&s.tasks[0]).unwrap().contains("progress"), "no key while empty");
    }

    #[test]
    fn jalan_terputus_jadi_gagal_dan_bisa_dilanjutkan() {
        let mut s = State::default();
        let a = s.add_account(&site(), "A", "a.com", "").unwrap();
        let id = s.add_workflow("Video", 1).unwrap();
        let (nodes, edges) = valid_graph();
        s.save_workflow(&id, "Video", nodes, edges, 2).unwrap();
        let t = s.add_task("Video", None, Some(Run { kind: "workflow".into(), target: id, accounts: vec![a.clone()] }), 3).unwrap();
        let mut log = crate::workflow::run::Log::default();
        log.done.push(("a".into(), None));
        s.set_progress(&t, &a, log.clone()).unwrap();
        assert_eq!(s.tasks[0].status, "dikerjakan");
        assert_eq!(s.fail_interrupted_runs("Aplikasi ditutup.", 4), 1);
        assert_eq!((s.tasks[0].status.as_str(), s.tasks[0].result.as_deref()), ("gagal", Some("Aplikasi ditutup.")));
        assert_eq!(s.tasks[0].progress.as_ref().unwrap().accounts[&a], log, "the log stays, so Lanjutkan resumes");
        assert_eq!(s.fail_interrupted_runs("Aplikasi ditutup.", 5), 0);
    }
}
