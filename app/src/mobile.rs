//! The start on Android: the same state and commands as on Windows, in the app's own storage. No agent pipe,
//! no panels and Kendali bersama only as its (off) state: those need the Android engine (later stages).

use crate::panels::SHELL;
use crate::{agent, build_shared, commands, registry};
use rj_core::agentlog::Log;
use rj_core::store::Store;
use tauri::{Manager, WebviewUrl, WebviewWindowBuilder};

pub fn run() {
    tauri::Builder::default()
        .plugin(rj_panels::init())
        .invoke_handler(handlers!())
        .setup(|app| {
            let data = app.path().app_data_dir()?;
            std::fs::create_dir_all(&data)?;
            let sites = rj_core::sites::load(registry::SITES)?;
            let (mut store, warning) = Store::open(&data.join("state.json"))?;
            if !store.state.platforms_seeded {
                store.change(|s| {
                    s.seed_platforms(&sites);
                    Ok(())
                })?;
            }
            let mut notices: Vec<String> = warning.into_iter().collect();
            notices.push("Akses agent lewat MCP tidak ada di Android. Agent bawaan datang di tahap berikutnya.".into());
            let agent_log = match Log::open(&data.join("agent-log.jsonl"), agent::now()) {
                Ok(log) => Some(log),
                Err(err) => {
                    notices.push(format!("Log agent tidak bisa dibuka, jadi semua perintah agent ditolak: {err}"));
                    None
                }
            };
            // The phone's shared Download folder (`/sdcard` is the current user's storage), where the user looks.
            let download_dir = std::path::PathBuf::from(std::env::var("EXTERNAL_STORAGE").unwrap_or_else(|_| "/sdcard".into())).join("Download/RJ Tools");
            app.manage(build_shared(data.clone(), data, store, sites, notices, download_dir, agent_log));
            crate::sync::idle(app.handle());
            crate::android_jni::set_app(app.handle());
            let clock = app.handle().clone();
            std::thread::spawn(move || commands::run_schedules(clock));
            // Finish deletions that did not complete last time; off the UI thread, which the panel plugin needs.
            let trash = app.handle().clone();
            std::thread::spawn(move || {
                let shared = trash.state::<crate::panels::Shared>();
                let _ops = crate::panels::exclusive(&shared.ops);
                let _ = crate::panels::empty_trash(&trash); // the shell shows the lasting warning from the queue
            });
            WebviewWindowBuilder::new(app, SHELL, WebviewUrl::App("index.html".into())).build()?;
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("RJ Tools tidak bisa dibuka");
}
