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
}

pub fn load(boot: &Path) -> Settings {
    std::fs::read_to_string(boot.join(FILE)).ok().and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default()
}

static WRITING: Mutex<()> = Mutex::new(());

/// Read, change and write back, one at a time: two commands must not lose each other's change.
pub fn update(boot: &Path, change: impl FnOnce(&mut Settings)) -> Result<Settings, String> {
    let _one = WRITING.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let mut settings = load(boot);
    change(&mut settings);
    std::fs::create_dir_all(boot).map_err(|e| e.to_string())?;
    let (file, temp) = (boot.join(FILE), boot.join(format!("{FILE}.tmp")));
    let text = serde_json::to_string_pretty(&settings).map_err(|e| e.to_string())?;
    // Written whole and renamed: a crash leaves the old file, never half of a new one.
    std::fs::write(&temp, text).and_then(|()| std::fs::rename(&temp, &file)).map_err(|e| format!("Pengaturan tidak bisa disimpan: {e}"))?;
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
    fn update_keeps_other_fields() {
        let boot = temp("update");
        update(&boot, |s| s.download_dir = Some("D:\\a".into())).unwrap();
        let after = update(&boot, |s| s.move_data_to = Some("D:\\b".into())).unwrap();
        assert_eq!(after.download_dir, Some(PathBuf::from("D:\\a")));
        assert_eq!(load(&boot).move_data_to, Some(PathBuf::from("D:\\b")));
        let _ = std::fs::remove_dir_all(&boot);
    }
}
