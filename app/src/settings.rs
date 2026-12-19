//! Where the app keeps its data and its downloads. The file sits in a fixed place (`%LOCALAPPDATA%\RJTools`),
//! never inside the data folder it points to, so it can be read before that folder is known.

use serde::{Deserialize, Serialize};
use std::path::{Component, Path, PathBuf};
use std::sync::Mutex;

const FILE: &str = "settings.json";

#[derive(Serialize, Deserialize, Default, Clone)]
pub struct Settings {
    /// Folder for downloads and exports. `None`: the Downloads folder of Windows, in `RJ Tools`.
    pub download_dir: Option<PathBuf>,
    /// Folder of the state file, the logs and the browser profiles. `None`: the fixed folder itself.
    pub data_dir: Option<PathBuf>,
    /// Chosen in the shell. The copy runs at the next start, before any file there is opened.
    pub move_data_to: Option<PathBuf>,
    /// The built-in agent. Missing in files written before it existed.
    #[serde(default)]
    pub agent: AgentSettings,
    /// "Tidurkan tab tersembunyi" in minutes, 0: off. `None`: `policy::SLEEP_AFTER_DEFAULT`.
    #[serde(default)]
    pub sleep_after: Option<u32>,
}

impl Settings {
    pub fn sleep_after(&self) -> u32 {
        self.sleep_after.unwrap_or(rj_core::policy::SLEEP_AFTER_DEFAULT)
    }
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct AgentSettings {
    /// `anthropic` or `openai` (any OpenAI-compatible provider).
    pub provider: String,
    /// Empty: the provider's own address.
    pub base_url: String,
    pub model: String,
    pub max_steps: u32,
    /// The API key as `secret::protect` gives it, never in plain text.
    pub key: Option<String>,
}

impl Default for AgentSettings {
    fn default() -> Self {
        let (model, max_steps) = (rj_core::agent_llm::DEFAULT_MODEL.into(), rj_core::agent_llm::DEFAULT_STEPS);
        AgentSettings { provider: "anthropic".into(), base_url: String::new(), model, max_steps, key: None }
    }
}

/// The address of an OpenAI-compatible provider: https, or plain http to this PC only.
pub fn check_base_url(text: &str) -> Result<String, String> {
    let url = text.trim().trim_end_matches('/');
    let host_of = |rest: &str| rest.split(['/', '?', '#']).next().unwrap_or("").to_string();
    let ok = match (url.strip_prefix("https://"), url.strip_prefix("http://")) {
        _ if url.is_empty() => true,
        (Some(rest), _) => !host_of(rest).is_empty(),
        (_, Some(rest)) => {
            let host = host_of(rest);
            let name = host.rsplit_once(':').map_or(host.as_str(), |(name, port)| if port.chars().all(|c| c.is_ascii_digit()) { name } else { "" });
            name == "127.0.0.1" || name.eq_ignore_ascii_case("localhost")
        }
        _ => false,
    };
    if ok { Ok(url.to_string()) } else { Err("Alamat harus https:// (http hanya untuk 127.0.0.1 atau localhost).".into()) }
}

/// A stored key is only kept for the provider and address it was given for: never sent on to a new host.
pub fn key_may_stay(old: &AgentSettings, provider: &str, base_url: &str) -> bool {
    old.provider == provider && old.base_url == base_url
}

/// What a run of the built-in agent needs, the key opened.
pub fn agent_config(boot: &Path) -> Result<rj_core::agent_llm::Config, String> {
    use rj_core::agent_llm::{Config, Kind};
    let agent = load(boot).agent;
    let Some(sealed) = agent.key.as_deref() else { return Err("Atur penyedia dan API key di Pengaturan agent.".into()) };
    let kind = if agent.provider == "openai" { Kind::OpenAi } else { Kind::Anthropic };
    if kind == Kind::OpenAi && agent.base_url.is_empty() {
        return Err("Isi alamat penyedia (base URL) di Pengaturan agent.".into());
    }
    let key = crate::secret::unprotect(sealed).map_err(|_| "API key tidak bisa dibuka. Masukkan ulang di Pengaturan agent.".to_string())?;
    Ok(Config { kind, base_url: agent.base_url, model: agent.model, key, max_steps: agent.max_steps })
}

/// The file as it is. `Ok(None)`: there is none yet. `Err`: one is there but cannot be read as settings.
/// A broken file must not pass for "no settings": the app would start in the fixed folder, away from the user's
/// data, and the next save would write over the pointer to the data folder and the API key.
pub fn read(boot: &Path) -> Result<Option<Settings>, String> {
    let file = boot.join(FILE);
    let broken = |why: String| {
        format!(
            "Berkas pengaturan rusak atau tidak bisa dibaca: {} ({why}). Berkas itu tidak diubah. Perbaiki isinya, atau ganti namanya untuk memakai pengaturan bawaan (folder data kembali ke {}, API key agent harus diisi lagi).",
            file.display(),
            boot.display()
        )
    };
    match std::fs::read_to_string(&file) {
        Ok(text) => serde_json::from_str(&text).map(Some).map_err(|e| broken(e.to_string())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(broken(e.to_string())),
    }
}

/// The settings, or the defaults when there are none. The start refuses a broken file (see `read`), so the
/// defaults are not taken for one there; a file that breaks later is never written over by `update`.
pub fn load(boot: &Path) -> Settings {
    read(boot).ok().flatten().unwrap_or_default()
}

static WRITING: Mutex<()> = Mutex::new(());

/// Read, change and write back, one at a time: two commands must not lose each other's change.
pub fn update(boot: &Path, change: impl FnOnce(&mut Settings)) -> Result<Settings, String> {
    let _one = WRITING.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    // A broken file is left as it is: defaults written over it would drop the data folder pointer and the key.
    let mut settings = read(boot)?.unwrap_or_default();
    change(&mut settings);
    std::fs::create_dir_all(boot).map_err(|e| e.to_string())?;
    let (file, temp) = (boot.join(FILE), boot.join(format!("{FILE}.tmp")));
    let text = serde_json::to_string_pretty(&settings).map_err(|e| e.to_string())?;
    // Written whole, flushed to the disk and renamed: a crash or power cut leaves the old file, never half of a new one.
    let written = std::fs::File::create(&temp).and_then(|mut out| {
        use std::io::Write;
        out.write_all(text.as_bytes())?;
        out.sync_all()
    });
    written.and_then(|()| std::fs::rename(&temp, &file)).map_err(|e| format!("Pengaturan tidak bisa disimpan: {e}"))?;
    Ok(settings)
}

/// An absolute folder path typed by the user, without `..`.
pub fn folder(text: &str) -> Result<PathBuf, String> {
    let path = PathBuf::from(text.trim().trim_matches('"'));
    if text.trim().is_empty() || !path.is_absolute() {
        return Err("Isi path folder lengkap, misalnya D:\\Data\\RJTools.".into());
    }
    if path.components().any(|part| matches!(part, Component::ParentDir)) {
        return Err("Path tidak boleh memakai \"..\".".into());
    }
    Ok(path)
}

fn inside(path: &Path, folder: &Path) -> bool {
    // Windows takes "/" as a separator too.
    let text = |p: &Path| p.to_string_lossy().to_lowercase().replace('/', "\\");
    let (path, folder) = (text(path), text(folder));
    let folder = folder.trim_end_matches('\\');
    path == folder || path.starts_with(&format!("{folder}\\"))
}

/// A new data folder must be empty (or not exist yet) and apart from the current one.
pub fn check_new_data_dir(current: &Path, new: &Path) -> Result<(), String> {
    if inside(new, current) || inside(current, new) {
        return Err("Folder baru tidak boleh sama dengan, di dalam, atau membungkus folder data yang sekarang.".into());
    }
    match std::fs::read_dir(new).map(|mut entries| entries.next().is_some()) {
        Ok(true) => Err("Folder baru harus kosong.".into()),
        Ok(false) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(format!("Folder baru tidak bisa dibaca: {e}")),
    }
}

/// Copy the data folder to `to`. The old folder stays. A failed copy removes what it made.
pub fn migrate(from: &Path, to: &Path) -> Result<(), String> {
    check_new_data_dir(from, to)?;
    let result = std::fs::create_dir_all(to).map_err(|e| e.to_string()).and_then(|()| copy_tree(from, to, true));
    if let Err(e) = result {
        let _ = std::fs::remove_dir_all(to); // `to` was empty or new: nothing of the user's is lost
        return Err(format!("Data tidak bisa disalin ke {}: {e}", to.display()));
    }
    Ok(())
}

/// After a move: empty the old folder but keep the pointer file, which is how the next start finds the new folder.
pub fn remove_old_data(from: &Path) -> Result<(), String> {
    let mut failed = Vec::new();
    for entry in std::fs::read_dir(from).map_err(|e| e.to_string())?.flatten() {
        if entry.file_name() == FILE {
            continue;
        }
        let path = entry.path();
        let gone = if path.is_dir() { std::fs::remove_dir_all(&path) } else { std::fs::remove_file(&path) };
        if let Err(e) = gone {
            failed.push(format!("{}: {e}", path.display()));
        }
    }
    if failed.is_empty() { Ok(()) } else { Err(failed.join("; ")) }
}

/// A data folder to use as it is, without copying: it must hold a state file and be apart from the current one.
pub fn check_existing_data_dir(current: &Path, dir: &Path) -> Result<(), String> {
    if inside(dir, current) || inside(current, dir) {
        return Err("Folder itu sama dengan, di dalam, atau membungkus folder data yang sekarang.".into());
    }
    if !dir.join("state.json").is_file() {
        return Err("Folder itu bukan folder data RJ Tools: tidak ada state.json di dalamnya.".into());
    }
    Ok(())
}

fn copy_tree(from: &Path, to: &Path, top: bool) -> Result<(), String> {
    for entry in std::fs::read_dir(from).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let (name, target) = (entry.file_name(), to.join(entry.file_name()));
        if top && name == FILE {
            continue; // the pointer file stays where it is
        }
        let kind = entry.file_type().map_err(|e| e.to_string())?;
        if kind.is_dir() {
            std::fs::create_dir_all(&target).map_err(|e| e.to_string())?;
            copy_tree(&entry.path(), &target, false)?;
        } else if kind.is_file() {
            std::fs::copy(entry.path(), &target).map_err(|e| format!("{}: {e}", entry.path().display()))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("rjtools-settings-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn folder_must_be_absolute_without_parent() {
        assert!(folder("relatif\\x").is_err());
        assert!(folder("").is_err());
        assert!(folder("C:\\a\\..\\b").is_err());
        assert!(folder(" \"C:\\a\\b\" ").is_ok());
    }

    #[test]
    fn new_data_dir_must_be_apart_and_empty() {
        let root = temp("check");
        let (cur, other) = (root.join("cur"), root.join("other"));
        std::fs::create_dir_all(&cur).unwrap();
        std::fs::create_dir_all(&other).unwrap();
        assert!(check_new_data_dir(&cur, &cur.join("sub")).is_err());
        assert!(check_new_data_dir(&cur, &PathBuf::from(format!("{}/sub", cur.display()).replace('\\', "/"))).is_err());
        assert!(check_new_data_dir(&cur, &root).is_err());
        assert!(check_new_data_dir(&cur, &other).is_ok());
        std::fs::write(other.join("x"), "1").unwrap();
        assert!(check_new_data_dir(&cur, &other).is_err());
        assert!(check_new_data_dir(&cur, &root.join("fresh")).is_ok());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn migrate_copies_and_keeps_old_and_skips_pointer() {
        let root = temp("migrate");
        let (from, to) = (root.join("from"), root.join("to"));
        std::fs::create_dir_all(from.join("webview").join("deep")).unwrap();
        std::fs::write(from.join("state.json"), "{}").unwrap();
        std::fs::write(from.join(FILE), "{}").unwrap();
        std::fs::write(from.join("webview").join("deep").join("c"), "1").unwrap();
        migrate(&from, &to).unwrap();
        assert!(to.join("state.json").is_file() && to.join("webview").join("deep").join("c").is_file());
        assert!(!to.join(FILE).exists() && from.join("state.json").is_file());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn old_data_goes_but_pointer_stays() {
        let root = temp("remove");
        std::fs::create_dir_all(root.join("webview").join("deep")).unwrap();
        std::fs::write(root.join("state.json"), "{}").unwrap();
        std::fs::write(root.join(FILE), "{}").unwrap();
        std::fs::write(root.join("webview").join("deep").join("c"), "1").unwrap();
        remove_old_data(&root).unwrap();
        let left: Vec<_> = std::fs::read_dir(&root).unwrap().flatten().map(|e| e.file_name()).collect();
        assert_eq!(left, vec![std::ffi::OsString::from(FILE)]);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn existing_data_dir_needs_a_state_file_and_must_be_apart() {
        let root = temp("existing");
        let (cur, other) = (root.join("cur"), root.join("other"));
        std::fs::create_dir_all(&cur).unwrap();
        std::fs::create_dir_all(&other).unwrap();
        assert!(check_existing_data_dir(&cur, &other).unwrap_err().contains("state.json"));
        std::fs::write(other.join("state.json"), "{}").unwrap();
        assert!(check_existing_data_dir(&cur, &other).is_ok());
        std::fs::write(cur.join("state.json"), "{}").unwrap();
        assert!(check_existing_data_dir(&cur, &cur).is_err());
        assert!(check_existing_data_dir(&other, &root).is_err());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn update_keeps_other_fields() {
        let boot = temp("update");
        update(&boot, |s| s.download_dir = Some("D:\\a".into())).unwrap();
        let after = update(&boot, |s| s.move_data_to = Some("D:\\b".into())).unwrap();
        assert_eq!(after.download_dir, Some(PathBuf::from("D:\\a")));
        assert_eq!(load(&boot).move_data_to, Some(PathBuf::from("D:\\b")));
        let _ = std::fs::remove_dir_all(&boot);
    }

    #[test]
    fn a_broken_file_is_an_error_and_is_never_written_over() {
        let boot = temp("broken");
        assert!(read(&boot).ok().unwrap().is_none(), "no file yet is not an error");
        update(&boot, |s| s.data_dir = Some("D:\\data".into())).unwrap();
        assert_eq!(read(&boot).ok().flatten().unwrap().data_dir, Some(PathBuf::from("D:\\data")));
        // Half a file, as a crash of another program or a bad edit leaves it.
        let half = "{\"data_dir\": \"D:\\\\da";
        std::fs::write(boot.join(FILE), half).unwrap();
        assert!(read(&boot).err().unwrap().contains(FILE)); // Settings has no Debug: it holds the key
        assert!(update(&boot, |s| s.download_dir = Some("D:\\a".into())).is_err());
        assert_eq!(std::fs::read_to_string(boot.join(FILE)).unwrap(), half, "the broken file stays for the user to mend");
        let _ = std::fs::remove_dir_all(&boot);
    }

    #[test]
    fn base_url_rules() {
        assert_eq!(check_base_url("https://api.x.com/v1/").unwrap(), "https://api.x.com/v1");
        assert_eq!(check_base_url(" http://127.0.0.1:8787/v1 ").unwrap(), "http://127.0.0.1:8787/v1");
        assert_eq!(check_base_url("http://localhost/v1").unwrap(), "http://localhost/v1");
        assert_eq!(check_base_url("").unwrap(), "");
        for bad in ["http://api.x.com", "http://127.0.0.1.contoh.com/v1", "http://localhost.contoh.com", "ftp://x", "api.x.com"] {
            assert!(check_base_url(bad).unwrap_err().contains("https://"), "{bad}");
        }
    }

    #[test]
    fn a_kept_key_goes_only_to_the_same_provider() {
        let old = AgentSettings { key: Some("x".into()), ..AgentSettings::default() };
        assert!(key_may_stay(&old, "anthropic", ""));
        assert!(!key_may_stay(&old, "openai", "https://api.lain.com/v1"));
        assert!(!key_may_stay(&old, "anthropic", "https://proxy.lain.com"));
    }

    #[test]
    fn old_settings_file_gets_agent_defaults() {
        let old: Settings = serde_json::from_str(r#"{"download_dir":null}"#).unwrap();
        assert_eq!((old.agent.provider.as_str(), old.agent.model.as_str(), old.agent.max_steps), ("anthropic", "claude-sonnet-5-5", 40));
        assert!(old.agent.key.is_none());
    }

    #[test]
    fn key_is_stored_protected() {
        let boot = temp("key");
        assert!(agent_config(&boot).err().unwrap().contains("Pengaturan agent")); // Config has no Debug: it holds the key
        update(&boot, |s| s.agent.key = Some(crate::secret::protect("sk-rahasia").unwrap())).unwrap();
        let written = std::fs::read_to_string(boot.join(FILE)).unwrap();
        assert!(!written.contains("sk-rahasia"));
        let config = agent_config(&boot).unwrap();
        assert_eq!((config.key.as_str(), config.kind, config.max_steps), ("sk-rahasia", rj_core::agent_llm::Kind::Anthropic, 40));
        let _ = std::fs::remove_dir_all(&boot);
    }
}
