//! The app's own data: account names, layouts and the download list. No password, cookie, code,
//! page content or URL query is ever stored here; sessions live in the web engine's profile folders.

use crate::policy::{parse_domains, parse_start_url};
use crate::sites::Site;
use serde::{Deserialize, Serialize};
use std::io::Write;
use std::path::{Path, PathBuf};

pub const PRESETS: [(&str, usize); 4] = [("1", 1), ("2", 2), ("2x2", 2), ("3", 3)];
/// Technical limit so native panels stay usable; the number of saved or live accounts is not limited by it.
pub const MAX_IN_GRID: usize = 9;
pub const SLOTS: usize = 3;
const MAX_DOWNLOADS: usize = 200;
/// A file with another version is set aside, so new fields get `serde(default)` and this stays 1.
const VERSION: u32 = 1;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Account {
    pub id: String,
    /// Web engine profile. It changes on logout so a removed profile is never reused.
    pub profile: String,
    pub label: String,
    pub site: String,
    pub start_url: String,
    pub domains: Vec<String>,
    /// A `Category` id, only for grouping the list.
    #[serde(default)]
    pub category: Option<String>,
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
}

impl Default for View {
    fn default() -> Self {
        View { preset: "2".into(), panels: vec![], widths: vec![1.0, 1.0], maximized: None }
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
    pub view: View,
    pub slots: [Option<View>; SLOTS],
    pub downloads: Vec<Download>,
    /// Profiles that still have to be deleted from disk (deletion failed or the app closed first).
    pub trash: Vec<String>,
    /// Accounts whose agent access the user stopped. Stays until the user resumes it.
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

    pub fn account(&self, id: &str) -> Result<&Account, String> {
        self.accounts.iter().find(|a| a.id == id).ok_or_else(|| "Akun tidak ditemukan.".to_string())
    }

    fn account_mut(&mut self, id: &str) -> Result<&mut Account, String> {
        self.accounts.iter_mut().find(|a| a.id == id).ok_or_else(|| "Akun tidak ditemukan.".to_string())
    }

    /// `address` and `domains` are used only by modules without a fixed start address.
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
        let id = new_id()?;
        self.accounts.push(Account { id: id.clone(), profile: new_id()?, label, site: site.id.clone(), start_url: start.into(), domains, category: None });
        Ok(id)
    }

    /// Add an account with an id already held by the agent gate, so no command can race its setup.
    pub fn add_account_with_id(&mut self, id: &str, site: &Site, label: &str, address: &str, domains: &str) -> Result<(), String> {
        if id.len() != 32 || !id.bytes().all(|b| b.is_ascii_hexdigit()) || self.accounts.iter().any(|a| a.id == id) {
            return Err("ID akun tidak valid.".into());
        }
        let label = clean_label(label)?;
        let (start, domains) = match &site.start_url {
            Some(fixed) => (parse_start_url(fixed)?, site.allowed_domains.clone()),
            None => {
                let start = parse_start_url(address)?;
                let domains = parse_domains(domains, &start)?;
                (start, domains)
            }
        };
        self.accounts.push(Account { id: id.into(), profile: new_id()?, label, site: site.id.clone(), start_url: start.into(), domains, category: None });
        Ok(())
    }

    /// Add domains an account's list does not cover yet (itself or a parent domain).
    pub fn add_domains(&mut self, id: &str, more: &[String]) -> Result<(), String> {
        let account = self.account_mut(id)?;
        for domain in more {
            if !account.domains.iter().any(|d| domain == d || domain.ends_with(&format!(".{d}"))) {
                account.domains.push(domain.clone());
            }
        }
        Ok(())
    }

    pub fn rename_account(&mut self, id: &str, label: &str) -> Result<(), String> {
        self.account_mut(id)?.label = clean_label(label)?;
        Ok(())
    }

    /// Logout: give the account a fresh profile and queue the old one for deletion.
    pub fn reset_profile(&mut self, id: &str) -> Result<(), String> {
        let fresh = new_id()?;
        let account = self.account_mut(id)?;
        let old = std::mem::replace(&mut account.profile, fresh);
        self.trash.push(old);
        Ok(())
    }

    pub fn delete_account(&mut self, id: &str) -> Result<(), String> {
        let profile = self.account(id)?.profile.clone();
        self.accounts.retain(|a| a.id != id);
        self.trash.push(profile);
        self.stopped.retain(|a| a != id);
        for view in std::iter::once(&mut self.view).chain(self.slots.iter_mut().flatten()) {
            view.panels.retain(|p| p != id);
            if view.maximized.as_deref() == Some(id) {
                view.maximized = None;
            }
        }
        Ok(())
    }

    /// Make any layout (from the UI or an old file) consistent with the accounts that exist.
    pub fn clean_view(&self, view: &View) -> View {
        let (preset, columns) = PRESETS.iter().find(|p| p.0 == view.preset).copied().unwrap_or(PRESETS[1]);
        let mut panels: Vec<String> = vec![];
        for id in &view.panels {
            if panels.len() < MAX_IN_GRID && !panels.contains(id) && self.account(id).is_ok() {
                panels.push(id.clone());
            }
        }
        let widths = (0..columns)
            .map(|i| view.widths.get(i).copied().filter(|w| w.is_finite()).map_or(1.0, |w| w.clamp(0.25, 4.0)))
            .collect();
        let maximized = view.maximized.clone().filter(|m| panels.contains(m));
        View { preset: preset.into(), panels, widths, maximized }
    }

    pub fn set_view(&mut self, view: &View) {
        self.view = self.clean_view(view);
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
            Ok(text) => match serde_json::from_str::<State>(&text) {
                Ok(state) if state.version == VERSION => state,
                _ => {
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
        let imported = new_id().unwrap();
        s.add_account_with_id(&imported, &site(), "Impor", "example.com", "").unwrap();
        assert_ne!(s.account(&imported).unwrap().profile, s.account(&a).unwrap().profile);
        assert_eq!(s.account(&a).unwrap().label, "A");
        assert!(!serde_json::to_string(&s).unwrap().contains("SECRET"));
        assert!(s.add_account(&site(), "  ", "example.com", "").is_err());
        assert!(s.rename_account(&a, &"x".repeat(61)).is_err());
        s.rename_account(&a, "Baru").unwrap();
        assert_eq!(s.account(&a).unwrap().label, "Baru");
    }

    #[test]
    fn added_domains_skip_what_is_already_covered() {
        let mut s = State::default();
        let a = s.add_account(&site(), "A", "example.com", "").unwrap();
        let before = s.account(&a).unwrap().domains.len();
        s.add_domains(&a, &["example.com".into(), "sub.example.com".into(), "badexample.com".into()]).unwrap();
        assert_eq!(s.account(&a).unwrap().domains.len(), before + 1);
        assert!(s.account(&a).unwrap().domains.contains(&"badexample.com".to_string()));
        assert!(s.add_domains("tidak-ada", &[]).is_err());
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
        assert_eq!(s.account(&id).unwrap().start_url, "http://127.0.0.1:8791/panel.html");
    }

    #[test]
    fn logout_rotates_profile_and_delete_cleans_every_layout() {
        let mut s = State::default();
        let a = s.add_account(&site(), "A", "a.com", "").unwrap();
        let old = s.account(&a).unwrap().profile.clone();
        s.reset_profile(&a).unwrap();
        assert_ne!(s.account(&a).unwrap().profile, old);
        assert_eq!(s.trash, [old]);
        s.set_view(&View { preset: "3".into(), panels: vec![a.clone()], widths: vec![], maximized: Some(a.clone()) });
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
        let ids: Vec<String> = (0..12).map(|i| s.add_account(&site(), &format!("A{i}"), "a.com", "").unwrap()).collect();
        let mut panels = ids.clone();
        panels.insert(1, ids[0].clone());
        panels.push("tidak-ada".into());
        s.set_view(&View { preset: "9x9".into(), panels, widths: vec![f64::NAN, 100.0, 5.0], maximized: Some("tidak-ada".into()) });
        assert_eq!(s.view.preset, "2");
        assert_eq!(s.view.panels, ids[..MAX_IN_GRID]);
        assert_eq!(s.view.widths, [1.0, 4.0]);
        assert_eq!(s.view.maximized, None);
        assert_eq!(s.accounts.len(), 12, "the grid limit does not limit saved accounts");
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
}
