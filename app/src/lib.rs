// shortcut: off Windows the agent pipe, sync and panel code is compiled but not started, so its unused
// warnings are silenced; drop this once the Android engine and agent use them (stages 2-4).
#![cfg_attr(not(windows), allow(dead_code, unused_imports))]

// The app itself. `main.rs` (Windows) and the Android entry point both start it through `run`.

// Before the modules: macro_rules is visible only below its definition.
/// The shell's commands, one list for every platform's start.
macro_rules! handlers {
    () => {
        tauri::generate_handler![
            commands::get_state, commands::add_account, commands::import_cookie_text, commands::save_site, commands::delete_site, commands::save_script, commands::get_script, commands::delete_script, commands::run_script, commands::record_start, commands::record_stop, commands::delete_recording, commands::add_task, commands::retry_task, commands::delete_task, commands::add_material, commands::get_material, commands::delete_material, commands::add_schedule, commands::delete_schedule, commands::add_table, commands::fetch_table, commands::get_table, commands::export_table, commands::delete_table, commands::toggle_schedule, commands::import_materials, commands::get_recording, commands::bind_step, commands::play_recording, commands::stop_playback,
            commands::save_credentials, commands::reveal_password, commands::create_accounts, commands::rename_accounts,
            commands::set_accounts_category, commands::delete_accounts, commands::export_accounts, commands::preview_import, commands::apply_import,
            commands::set_sync_control,
            commands::rename_account, commands::logout_account, commands::open_tab, commands::close_tab, commands::delete_account,
            commands::add_category, commands::rename_category, commands::delete_category, commands::set_account_category, commands::save_categories,
            commands::set_view, commands::save_slot, commands::load_slot, commands::place_panels, commands::sleep_panel,
            commands::wake_panel, commands::close_panel, commands::panel_action, commands::snapshot_panels, commands::reveal_download,
            commands::dismiss_notice, commands::stop_agents, commands::set_download_dir, commands::set_data_dir, commands::use_data_dir,commands::set_agent_settings, commands::set_sleep_after, builtin::chat_send, builtin::chat_stop, builtin::chat_clear,
            commands::resume_agents, commands::get_agent_log,
            commands::add_workflow, commands::add_workflow_template, commands::save_workflow, commands::duplicate_workflow, commands::delete_workflow, commands::run_workflow, commands::stop_workflow
        ]
    };
}

mod agent;
mod builtin;
mod commands;
mod cookie_import;
mod llm_http;
#[cfg(feature = "e2e")]
mod e2e;
mod panels;
#[cfg(windows)]
mod pipe;
mod accounts_io;
#[cfg_attr(not(windows), path = "secret_android.rs")]
mod secret;
mod settings;
mod sync;
mod workflow;
// The web engine: WebView2 on Windows; elsewhere a stand-in that refuses until the Android engine exists.
#[cfg_attr(windows, path = "webview2.rs")]
#[cfg_attr(not(windows), path = "engine_android.rs")]
mod engine;

#[path = "../../modules/registry.rs"]
mod registry;
#[cfg(target_os = "android")]
mod mobile;
#[cfg(target_os = "android")]
mod android_jni;

/// Android's start: the Tauri activity calls this.
#[cfg(target_os = "android")]
#[tauri::mobile_entry_point]
pub fn run() {
    mobile::run()
}

use panels::{lock, Live, Shared, SHELL};
use rj_core::agentlog::Log;
use rj_core::gate::Gate;
use rj_core::sites::Site;
use rj_core::store::{State, Store};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, RwLock};
use tauri::webview::WebviewBuilder;
use tauri::{LogicalPosition, LogicalSize, Manager, WebviewUrl, WindowEvent};
#[cfg(windows)]
use windows::core::HSTRING;
#[cfg(windows)]
use windows::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
#[cfg(windows)]
use windows::Win32::System::Threading::CreateMutexW;
#[cfg(windows)]
use windows::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_OK};

fn fail(message: &str) -> ! {
    eprintln!("{message}");
    #[cfg(windows)]
    if !cfg!(feature = "e2e") {
        unsafe { MessageBoxW(None, &HSTRING::from(message), &HSTRING::from("RJ Tools"), MB_OK | MB_ICONERROR) };
    }
    std::process::exit(1)
}

#[cfg(windows)]
/// `%LOCALAPPDATA%\RJTools`, where `settings.json` lives. Only the test build may point elsewhere.
fn boot_dir() -> PathBuf {
    if cfg!(feature = "e2e") {
        return std::env::var_os("RJTOOLS_DATA_DIR").map(PathBuf::from).unwrap_or_else(|| fail("e2e: set RJTOOLS_DATA_DIR"));
    }
    let local = std::env::var_os("LOCALAPPDATA").unwrap_or_else(|| fail("LOCALAPPDATA tidak ada."));
    PathBuf::from(local).join("RJTools")
}

#[cfg(windows)]
/// The data folder in use, and a notice about a move that was asked for. A move chosen in the shell runs here, before
/// any file is opened; the old data is removed after a whole copy, the pointer file kept. A failed copy is dropped,
/// not retried at every start.
fn data_dir(boot: &std::path::Path) -> (PathBuf, Option<String>) {
    if cfg!(feature = "e2e") {
        require_single_instance(boot);
        return (boot.to_path_buf(), None);
    }
    let settings = settings::load(boot);
    let current = settings.data_dir.clone().unwrap_or_else(|| boot.to_path_buf());
    // Before the move: a copy taken while another instance still writes would be stale, or fail and drop the move.
    require_single_instance(&current);
    if let Some(to) = settings.move_data_to.clone() {
        let copied = settings::migrate(&current, &to);
        if copied.is_ok() {
            require_single_instance(&to);
        }
        let saved = settings::update(boot, |s| {
            s.move_data_to = None;
            if copied.is_ok() {
                s.data_dir = Some(to.clone());
            }
        });
        return match (copied, saved) {
            // The old data goes only once the pointer to the new folder is on disk.
            (Ok(()), Ok(_)) => {
                let note = match settings::remove_old_data(&current) {
                    Ok(()) => format!("Data dipindah ke {}. Data lama di {} sudah dihapus; jangan hapus folder {}, karena penunjuk ke data ada di sana.", to.display(), current.display(), boot.display()),
                    Err(why) => format!("Data dipindah ke {}. Sebagian data lama di {} tidak bisa dihapus ({why}); hapus sendiri, kecuali settings.json.", to.display(), current.display()),
                };
                (to.clone(), Some(note))
            }
            (Ok(()), Err(why)) => (current, Some(format!("Data sudah disalin ke {}, tapi pengaturan tidak bisa disimpan ({why}); data lama tetap dipakai.", to.display()))),
            (Err(why), _) => (current, Some(why)),
        };
    }
    // A folder that is gone (a drive that is not plugged in) must not start the app on empty data.
    if settings.data_dir.is_some() && !current.is_dir() {
        fail(&format!("Folder data {} tidak ditemukan. Sambungkan drive-nya, atau hapus data_dir dari settings.json di {}.", current.display(), boot.display()));
    }
    (current, None)
}

/// Two instances would overwrite each other's data file.
#[cfg(windows)]
fn require_single_instance(data: &std::path::Path) {
    let key: String = data.to_string_lossy().to_lowercase().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
    unsafe {
        // The handle is deliberately kept open until the process ends.
        let handle = CreateMutexW(None, false, &HSTRING::from(format!("Local\\RJTools{key}")));
        if handle.is_err() || GetLastError() == ERROR_ALREADY_EXISTS {
            fail("RJ Tools sudah berjalan.");
        }
    }
}

/// The agent gate. The test build can try another parallel limit, for measurements.
fn gate(state: &State) -> Gate {
    let gate = Gate::new(state.stopped.clone(), state.all_stopped);
    #[cfg(feature = "e2e")]
    let gate = match std::env::var("RJTOOLS_PARALLEL").ok().and_then(|v| v.parse().ok()) {
        Some(limit) => gate.limits(limit, rj_core::gate::QUEUE_LIMIT),
        None => gate,
    };
    gate
}

#[cfg(windows)]
pub fn run() {
    // These variables could silently add a debugging port or move the session folder.
    for name in ["WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS", "WEBVIEW2_USER_DATA_FOLDER", "WEBVIEW2_BROWSER_EXECUTABLE_FOLDER", "WEBVIEW2_PIPE_FOR_SCRIPT_DEBUGGER"] {
        std::env::remove_var(name);
    }
    let boot = boot_dir();
    // Before anything reads it: a broken settings file is not "no settings" (see `settings::read`).
    if let Err(broken) = settings::read(&boot) {
        fail(&broken);
    }
    let (data, moved) = data_dir(&boot);
    let settings = settings::load(&boot);
    let sites = rj_core::sites::load(registry::SITES).unwrap_or_else(|e| fail(&e));
    let (mut store, warning) = Store::open(&data.join("state.json")).unwrap_or_else(|e| fail(&e));
    if !store.state.platforms_seeded {
        store
            .change(|s| {
                s.seed_platforms(&sites);
                Ok(())
            }).unwrap_or_else(|e| fail(&e));
    }

    if store.state.tasks.iter().any(|t| t.status == "dikerjakan" && t.agent.as_deref() == Some(rj_core::agent_llm::AGENT)) {
        let now = agent::now();
        store.change(|s| Ok(s.fail_unfinished(rj_core::agent_llm::AGENT, "Aplikasi ditutup saat tugas berjalan.", now))).unwrap_or_else(|e| fail(&e));
    }
    if store.state.tasks.iter().any(|t| t.status == "dikerjakan" && t.run.is_some()) {
        let now = agent::now();
        store.change(|s| Ok(s.fail_interrupted_runs("Aplikasi ditutup saat tugas berjalan. Lanjutkan untuk meneruskan.", now))).unwrap_or_else(|e| fail(&e));
    }

    tauri::Builder::default()
        .invoke_handler(handlers!())
        .setup(move |app| {
            let test_override = if cfg!(feature = "e2e") { std::env::var_os("RJTOOLS_DOWNLOAD_DIR") } else { None };
            let download_dir = match (test_override, settings.download_dir.clone()) {
                (Some(dir), _) => PathBuf::from(dir),
                (None, Some(dir)) => dir,
                (None, None) => app.path().download_dir()?.join("RJ Tools"),
            };
            let engine_dir = data.join("webview");
            let mut notices: Vec<String> = warning.into_iter().chain(moved).collect();
            let agent_log = match Log::open(&data.join("agent-log.jsonl"), agent::now()) {
                Ok(log) => Some(log),
                Err(err) => {
                    notices.push(format!("Log agent tidak bisa dibuka, jadi semua perintah agent ditolak: {err}"));
                    None
                }
            };
            let pipe_name = rj_core::agent_pipe_name(&data);
            app.manage(build_shared(data.clone(), boot, store, sites, notices, download_dir, agent_log));
            sync::start(app.handle());
            let clock = app.handle().clone();
            std::thread::spawn(move || commands::run_schedules(clock));
            let sleeper = app.handle().clone();
            std::thread::spawn(move || panels::sleep_idle_loop(sleeper));
            builtin::watch_tasks(app.handle().clone());
            let handle = app.handle().clone();
            // Own thread: creating a child webview from an event handler deadlocks on Windows.
            std::thread::spawn(move || {
                if let Err(err) = open_window(&handle, engine_dir) {
                    fail(&format!("RJ Tools tidak bisa dibuka: {err}"));
                }
                // Only now: the shell and the rules for panels are in place.
                match pipe::serve(&handle, pipe_name) {
                    Ok(()) => handle.state::<Shared>().agent_access.store(true, Ordering::SeqCst),
                    Err(err) => panels::notice(&handle, format!("Akses agent dimatikan, pipa lokal tidak bisa dibuka: {err}")),
                }
                panels::changed(&handle);
                #[cfg(feature = "e2e")]
                e2e::serve(handle);
            });
            Ok(())
        })
        .build(tauri::generate_context!())
        .unwrap_or_else(|e| fail(&e.to_string()))
        .run(|_, event| {
            if let tauri::RunEvent::ExitRequested { code: None, api, .. } = event {
                api.prevent_exit(); // closing a panel must never end the app
            }
        });
}

/// The state every command reads, the same on every platform. The engine keeps its sessions in `data\webview`.
fn build_shared(data: PathBuf, boot: PathBuf, store: Store, sites: Vec<Site>, notices: Vec<String>, download_dir: PathBuf, agent_log: Option<Log>) -> Shared {
    Shared {
        gate: gate(&store.state),
        agent_access: AtomicBool::new(false),
        agent_log: Mutex::new(agent_log),
        store: Mutex::new(store),
        live: Mutex::new(Live { notices, ..Live::default() }),
        ops: RwLock::new(()),
        sites,
        engine_dir: data.join("webview"),
        download_dir: RwLock::new(download_dir),
        data_dir: data,
        boot_dir: boot,
        builtin: Default::default(),
    }
}

#[cfg(windows)]
fn open_window(app: &tauri::AppHandle, engine_dir: PathBuf) -> Result<(), String> {
    let (width, height) = (1280.0, 820.0);
    let window = tauri::window::WindowBuilder::new(app, "main")
        .title("RJ Tools")
        .inner_size(width, height)
        .min_inner_size(900.0, 560.0)
        .build()
        .map_err(|e| e.to_string())?;
    let closing = AtomicBool::new(false);
    let handle = app.clone();
    window.on_window_event(move |event| {
        if let WindowEvent::CloseRequested { api, .. } = event {
            api.prevent_close();
            if !closing.swap(true, Ordering::SeqCst) {
                // Off the screen at once: once the panels below are gone, each card would show "Memuat panel…"
                // for the whole wait.
                if let Some(window) = handle.get_window("main") {
                    let _ = window.hide();
                }
                let app = handle.clone();
                // Close the panels first so the engine can write sessions to disk, then exit.
                std::thread::spawn(move || {
                    let shared = app.state::<Shared>();
                    let _ops = panels::exclusive(&shared.ops);
                    let ids: Vec<String> = lock(&shared.live).panels.keys().cloned().collect();
                    for id in ids {
                        if let Some(view) = panels::webview(&app, &id) {
                            let _ = engine::resume(&view);
                            // Else a download can finish during the wait below, after its end no longer reaches us.
                            let _ = engine::stop_downloads(&view);
                            let _ = view.close();
                        }
                    }
                    std::thread::sleep(std::time::Duration::from_millis(1500));
                    app.exit(0);
                });
            }
        }
    });

    // Same data folder as the panels: one engine process tree.
    let shell = WebviewBuilder::new(SHELL, WebviewUrl::App("index.html".into()))
        .data_directory(engine_dir)
        .general_autofill_enabled(false)
        .on_navigation(|url| matches!(url.host_str(), Some("tauri.localhost")) || url.as_str() == "about:blank")
        .on_new_window(|_, _| tauri::webview::NewWindowResponse::Deny)
        .auto_resize();
    let shell = window.add_child(shell, LogicalPosition::new(0.0, 0.0), LogicalSize::new(width, height)).map_err(|e| e.to_string())?;
    engine::harden(&shell, false)?;

    // Finish deletions that did not complete last time.
    let shared = app.state::<Shared>();
    let _ops = panels::exclusive(&shared.ops);
    if let Err(err) = panels::empty_trash(app) {
        eprintln!("{err}"); // the shell shows the lasting warning from the queue
    }
    Ok(())
}
