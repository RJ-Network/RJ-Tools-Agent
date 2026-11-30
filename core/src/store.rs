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

impl State {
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
        self.accounts.push(Account { id: id.clone(), profile: new_id()?, label, site: site.id.clone(), start_url: start.into(), domains });
        Ok(id)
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
        assert_eq!(s.account(&a).unwrap().label, "A");
        assert!(!serde_json::to_string(&s).unwrap().contains("SECRET"));
        assert!(s.add_account(&site(), "  ", "example.com", "").is_err());
        assert!(s.rename_account(&a, &"x".repeat(61)).is_err());
        s.rename_account(&a, "Baru").unwrap();
        assert_eq!(s.account(&a).unwrap().label, "Baru");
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
