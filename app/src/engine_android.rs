//! The web engine off Windows. Panels need the Android engine plugin, which comes later; until then every
//! call here refuses with a message the user can read, and nothing is half done.

use std::path::{Path, PathBuf};
use tauri::Webview;

type R<T> = Result<T, String>;

const NOT_YET: &str = "Belum tersedia di Android.";

fn not_yet<T>() -> R<T> {
    Err(NOT_YET.into())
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

pub fn harden(_w: &Webview, _site_panel: bool) -> R<()> {
    not_yet()
}

pub fn watch_downloads(
    _w: &Webview,
    _start: impl Fn(&str, &Path) -> Option<Accepted> + Send + 'static,
    _end: impl Fn(u64, bool, Option<&'static str>) + Send + 'static,
) -> R<()> {
    not_yet()
}

pub fn stop_downloads(_w: &Webview) -> R<()> {
    not_yet()
}

pub fn cancel_download(_w: &Webview, _pick: impl FnOnce() -> Option<u64> + Send + 'static) -> R<()> {
    not_yet()
}

pub fn devtools(_w: &Webview, _method: &'static str, _params: serde_json::Value) -> R<serde_json::Value> {
    not_yet()
}

pub fn on_devtools_event(_w: &Webview, _event: &'static str, _f: impl Fn(serde_json::Value) + Send + 'static) -> R<()> {
    not_yet()
}

pub fn try_suspend(_w: &Webview) -> R<bool> {
    not_yet()
}

pub fn clip(_w: &Webview, _part: Option<[i32; 4]>) -> R<()> {
    not_yet()
}

pub fn resume(_w: &Webview) -> R<()> {
    not_yet()
}

#[cfg(feature = "e2e")]
pub fn is_suspended(_w: &Webview) -> R<bool> {
    not_yet()
}

#[cfg(feature = "e2e")]
pub fn describe(_w: &Webview) -> R<serde_json::Value> {
    not_yet()
}

pub fn capture_png(_w: &Webview) -> R<Vec<u8>> {
    not_yet()
}

/// The panel placement calls Tauri has on desktop only. Here they refuse, so the panel code is the same on
/// every platform and a panel is never half made. shortcut: refuses everything, until the Android engine.
pub trait DesktopOnly {
    fn hide(&self) -> R<()> {
        not_yet()
    }
    fn show(&self) -> R<()> {
        not_yet()
    }
    fn close(&self) -> R<()> {
        not_yet()
    }
    fn set_position(&self, _at: tauri::LogicalPosition<f64>) -> R<()> {
        not_yet()
    }
    fn set_size(&self, _size: tauri::LogicalSize<f64>) -> R<()> {
        not_yet()
    }
}

impl<Rt: tauri::Runtime> DesktopOnly for tauri::Webview<Rt> {}

pub trait AddChild {
    fn add_child<Rt: tauri::Runtime>(
        &self,
        _builder: tauri::webview::WebviewBuilder<Rt>,
        _at: tauri::LogicalPosition<f64>,
        _size: tauri::LogicalSize<f64>,
    ) -> R<Webview> {
        not_yet()
    }
}

impl<Rt: tauri::Runtime> AddChild for tauri::Window<Rt> {}

pub trait RemoveProfile {
    async fn remove_profile(&self, _profile: [u8; 16]) -> R<()> {
        not_yet()
    }
}

impl<Rt: tauri::Runtime> RemoveProfile for tauri::AppHandle<Rt> {}
