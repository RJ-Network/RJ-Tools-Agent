//! The web engine off Windows: the `rj-panels` plugin, one Android WebView per account with its own profile.
//! What it cannot do yet (DevTools, pictures, input for agents) refuses with a message the user can read.

use std::path::{Path, PathBuf};
use tauri::{AppHandle, LogicalPosition, LogicalSize, Manager, Url, Wry};

type R<T> = Result<T, String>;

const NOT_YET: &str = "Belum tersedia di Android.";

fn not_yet<T>() -> R<T> {
    Err(NOT_YET.into())
}

fn plugin(app: &AppHandle) -> tauri::State<'_, rj_panels::Panels<Wry>> {
    app.state::<rj_panels::Panels<Wry>>()
}

/// An account's panel: its label in the plugin. Every call goes to the Android UI thread and waits for it,
/// so none may come from that thread (the plugin's callbacks into Rust must not call back here).
#[derive(Clone)]
pub struct View {
    app: AppHandle,
    label: String,
}

impl View {
    pub fn new(app: &AppHandle, label: &str) -> View {
        View { app: app.clone(), label: label.to_string() }
    }
    pub fn label(&self) -> &str {
        &self.label
    }
    pub fn hide(&self) -> R<()> {
        plugin(&self.app).hide(&self.label)
    }
    pub fn show(&self) -> R<()> {
        plugin(&self.app).show(&self.label)
    }
    pub fn close(&self) -> R<()> {
        plugin(&self.app).close(&self.label)
    }
    pub fn set_position(&self, at: LogicalPosition<f64>) -> R<()> {
        plugin(&self.app).move_to(&self.label, at.x, at.y)
    }
    pub fn set_size(&self, size: LogicalSize<f64>) -> R<()> {
        plugin(&self.app).resize(&self.label, size.width, size.height)
    }
    pub fn navigate(&self, url: Url) -> R<()> {
        plugin(&self.app).navigate(&self.label, url.as_str())
    }
    pub fn reload(&self) -> R<()> {
        plugin(&self.app).reload(&self.label)
    }
    /// The page's answer to `js` as JSON text.
    pub fn evaluate(&self, js: &str) -> R<String> {
        plugin(&self.app).evaluate(&self.label, js)
    }
}

/// A new panel, hidden, in the WebView profile named after the account's profile id.
pub fn open(app: &AppHandle, label: &str, profile: &str, url: &str) -> R<View> {
    plugin(app).open(label, profile, url).map(|_| View::new(app, label))
}

pub fn multi_profile(app: &AppHandle) -> bool {
    plugin(app).multi_profile()
}

/// Deletes a profile. A profile used in this run is only wiped (cookies, web storage) and stays queued:
/// the WebView frees it at the next start.
pub fn remove_profile(app: &AppHandle, profile: &str) -> R<()> {
    match plugin(app).remove_profile(profile)? {
        true => Ok(()),
        false => Err("cookie dan penyimpanan sudah dihapus; foldernya dihapus saat aplikasi dibuka lagi".into()),
    }
}

/// What the app decided about a new download (same shape as on Windows).
pub struct Accepted {
    pub id: u64,
    pub file: PathBuf,
    pub any_type: bool,
}

/// There are no Startup folders to keep downloads out of.
pub fn startup_folders() -> Option<Vec<PathBuf>> {
    Some(vec![])
}

/// The plugin sets the panel's rules (no file access, no mixed content) when it makes the view.
pub fn harden(_w: &View, _site_panel: bool) -> R<()> {
    Ok(())
}

pub fn watch_downloads(
    _w: &View,
    _start: impl Fn(&str, &Path) -> Option<Accepted> + Send + 'static,
    _end: impl Fn(u64, bool, Option<&'static str>) + Send + 'static,
) -> R<()> {
    Ok(()) // downloads reach Rust through the plugin's own listener
}

pub fn stop_downloads(_w: &View) -> R<()> {
    Ok(()) // the system download manager finishes what it started; nothing runs inside the view
}

pub fn cancel_download(_w: &View, _pick: impl FnOnce() -> Option<u64> + Send + 'static) -> R<()> {
    not_yet()
}

pub fn devtools(_w: &View, _method: &'static str, _params: serde_json::Value) -> R<serde_json::Value> {
    not_yet()
}

pub fn on_devtools_event(_w: &View, _event: &'static str, _f: impl Fn(serde_json::Value) + Send + 'static) -> R<()> {
    not_yet()
}

/// Pauses the hidden view until `resume`: the page stops drawing and its timers slow down, but it is not frozen.
pub fn try_suspend(w: &View) -> R<bool> {
    plugin(&w.app).pause(&w.label).map(|_| true)
}

/// A phone shows one panel whole; there is nothing to cut.
pub fn clip(_w: &View, _part: Option<[i32; 4]>) -> R<()> {
    Ok(())
}

/// shortcut: the plugin cannot tell yet, so a phone tab playing sound may sleep; ask the plugin when it can.
pub fn playing_audio(_w: &View) -> R<bool> {
    Ok(false)
}

pub fn resume(w: &View) -> R<()> {
    plugin(&w.app).resume(&w.label)
}

pub fn capture_png(_w: &View) -> R<Vec<u8>> {
    not_yet()
}

/// Android lets no app point at one file in the shared folders; the system's Downloads view lists it.
pub fn reveal_file(app: &AppHandle, _file: &str) -> R<()> {
    plugin(app).open_downloads()
}

/// Impor: the files the user picks, copied into `dir` (the app's own storage). Empty: cancelled.
pub fn pick_files(app: &AppHandle, dir: &Path) -> R<Vec<PathBuf>> {
    std::fs::create_dir_all(dir).map_err(|e| format!("Folder Bahan tidak bisa dibuat: {e}"))?;
    plugin(app).pick_files(dir)
}
