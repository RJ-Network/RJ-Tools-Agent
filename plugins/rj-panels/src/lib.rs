//! One Android WebView per account, each with its own WebView profile, drawn over the app's own view.
//! Only Rust calls it (never the page), so it has no JavaScript commands or permissions.
#![cfg(target_os = "android")]

use serde::de::DeserializeOwned;
use serde_json::{json, Value};
use std::path::PathBuf;
use tauri::plugin::{Builder, PluginHandle, TauriPlugin};
use tauri::{Manager, Runtime};

pub struct Panels<R: Runtime>(PluginHandle<R>);

pub fn init<R: Runtime>() -> TauriPlugin<R> {
    Builder::new("rj-panels")
        .setup(|app, api| {
            app.manage(Panels(api.register_android_plugin("local.rjtools.panels", "PanelsPlugin")?));
            Ok(())
        })
        .build()
}

#[derive(serde::Deserialize)]
struct Reply<T> {
    value: T,
}

impl<R: Runtime> Panels<R> {
    fn call<T: DeserializeOwned>(&self, command: &str, args: Value) -> Result<T, String> {
        self.0.run_mobile_plugin(command, args).map_err(|e| e.to_string())
    }
    fn act(&self, command: &str, args: Value) -> Result<(), String> {
        self.call::<Value>(command, args).map(drop)
    }
    /// A hidden panel for `label`, in the WebView profile `profile`, loading `url`.
    pub fn open(&self, label: &str, profile: &str, url: &str) -> Result<(), String> {
        self.act("open", json!({ "label": label, "profile": profile, "url": url }))
    }
    /// Moves the panel to a point in CSS pixels of the app's own page.
    pub fn move_to(&self, label: &str, x: f64, y: f64) -> Result<(), String> {
        self.act("move", json!({ "label": label, "x": x, "y": y }))
    }
    /// Sizes the panel in CSS pixels of the app's own page.
    pub fn resize(&self, label: &str, w: f64, h: f64) -> Result<(), String> {
        self.act("resize", json!({ "label": label, "w": w, "h": h }))
    }
    pub fn show(&self, label: &str) -> Result<(), String> {
        self.act("show", json!({ "label": label }))
    }
    pub fn hide(&self, label: &str) -> Result<(), String> {
        self.act("hide", json!({ "label": label }))
    }
    pub fn close(&self, label: &str) -> Result<(), String> {
        self.act("close", json!({ "label": label }))
    }
    pub fn navigate(&self, label: &str, url: &str) -> Result<(), String> {
        self.act("navigate", json!({ "label": label, "url": url }))
    }
    pub fn reload(&self, label: &str) -> Result<(), String> {
        self.act("reload", json!({ "label": label }))
    }
    pub fn pause(&self, label: &str) -> Result<(), String> {
        self.act("pause", json!({ "label": label }))
    }
    pub fn resume(&self, label: &str) -> Result<(), String> {
        self.act("resume", json!({ "label": label }))
    }
    /// The page's answer to `js`, as the JSON text `evaluateJavascript` gives.
    pub fn evaluate(&self, label: &str, js: &str) -> Result<String, String> {
        self.call::<Reply<String>>("evaluate", json!({ "label": label, "js": js })).map(|r| r.value)
    }
    /// Deletes the profile's data. `false`: its cookies and storage are wiped, but the WebView still holds it
    /// until the app restarts, so it must be asked again then. Its panel must be closed first.
    pub fn remove_profile(&self, profile: &str) -> Result<bool, String> {
        self.call::<Reply<bool>>("removeProfile", json!({ "profile": profile })).map(|r| r.value)
    }
    /// Can each panel have its own profile on this phone's WebView?
    pub fn open_downloads(&self) -> Result<(), String> {
        self.act("openDownloads", json!({}))
    }

    pub fn multi_profile(&self) -> bool {
        self.call::<Reply<bool>>("multiProfile", json!({})).is_ok_and(|r| r.value)
    }
    /// Files the user picks in the system picker, copied into `dir`. Empty: cancelled. Waits for the user.
    pub fn pick_files(&self, dir: &std::path::Path) -> Result<Vec<PathBuf>, String> {
        self.call::<Reply<Vec<PathBuf>>>("pickFiles", json!({ "dir": dir })).map(|r| r.value)
    }
}
