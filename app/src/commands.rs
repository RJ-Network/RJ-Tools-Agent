//! Commands for the shell UI only (see capabilities/shell.json). All are `async` so that creating a
//! webview cannot deadlock the UI thread.

use crate::panels::{self, lock, Shared};
use crate::cookie_import;
use crate::sync;
use crate::webview2;
use base64::Engine;
use rj_core::agentlog::Entry;
use rj_core::policy;
use rj_core::store::{new_id, Account, Category, View, MAX_IN_GRID};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::os::windows::process::CommandExt;
use std::sync::atomic::Ordering;
use tauri::{AppHandle, LogicalPosition, LogicalSize, State};

type R<T> = Result<T, String>;

fn engine<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

#[tauri::command]
pub async fn get_state(app: AppHandle, shared: State<'_, Shared>) -> R<Value> {
    let sync = sync::view(&app); // before the other locks
    let data = lock(&shared.store).state.clone();
    let live = lock(&shared.live);
    let accounts: Vec<Value> = data
        .accounts
        .iter()
        .map(|a| {
            let panel = live.panels.get(&a.id);
            let site = shared.sites.iter().find(|s| s.id == a.site).map_or("Modul tidak ada", |s| s.name.as_str());
            json!({
                "id": a.id, "label": a.label, "category": a.category, "siteName": site, "domains": a.domains,
                "live": panel.is_some(), "asleep": panel.is_some_and(|p| p.asleep),
                "origin": panel.map_or_else(|| tauri::Url::parse(&a.start_url).map(|u| policy::origin(&u)).unwrap_or_default(), |p| p.origin.clone()),
                "popup": panel.and_then(|p| p.popup.as_ref()).map(policy::origin),
                "agent": agent_info(&shared, a),
            })
        })
        .collect();
    Ok(json!({
        "agentsStopped": shared.gate.all_stopped(), "agentCommand": adapter_path(), "agentAccess": shared.agent_access.load(Ordering::SeqCst),
        "sync": sync, "accounts": accounts, "categories": data.categories, "view": data.view, "slots": data.slots.iter().map(Option::is_some).collect::<Vec<_>>(),
        "downloads": data.downloads.iter().rev().collect::<Vec<_>>(), "notices": live.notices, "maxInGrid": MAX_IN_GRID,
        "sites": shared.sites.iter().map(|s| json!({ "id": s.id, "name": s.name, "needsAddress": s.start_url.is_none() })).collect::<Vec<_>>(),
        "downloadDir": shared.download_dir.to_string_lossy(), "pendingDeletion": data.trash.len(),
    }))
}

/// What the shell shows about agent activity on one account.
fn agent_info(shared: &Shared, account: &Account) -> Value {
    let status = shared.gate.status(&account.id);
    json!({ "busy": status.agent, "stopped": status.stopped, "needsUser": status.needs_user })
}

/// The MCP adapter that is built next to this program.
fn adapter_path() -> String {
    std::env::current_exe().ok().and_then(|exe| exe.parent().map(|dir| dir.join("rj-mcp.exe").to_string_lossy().into_owned())).unwrap_or_else(|| "rj-mcp.exe".into())
}

/// Stop one account, or with no account everything an agent can do. It takes effect in memory first, so a
/// full disk cannot keep an agent running. Never waits for another lifecycle command.
#[tauri::command]
pub async fn stop_agents(app: AppHandle, shared: State<'_, Shared>, account: Option<String>) -> R<()> {
    match &account {
        Some(id) => shared.gate.stop(id),
        None => {
            shared.gate.stop_all();
            sync::off(&app);
        }
    }
    let saved = lock(&shared.store).change(|s| {
        match &account {
            Some(id) if s.account(id).is_ok() && !s.stopped.contains(id) => s.stopped.push(id.clone()),
            Some(_) => {}
            None => s.all_stopped = true,
        }
        Ok(())
    });
    panels::changed(&app);
    saved.map_err(|e| format!("Agent sudah dihentikan, tetapi Stop tidak tersimpan untuk sesudah tutup-buka. {e}"))
}

/// With no account: lifts "stop all" and every per-account Stop.
#[tauri::command]
pub async fn resume_agents(app: AppHandle, shared: State<'_, Shared>, account: Option<String>) -> R<()> {
    if account.is_some() && shared.gate.all_stopped() {
        return Err("Semua agent sedang dihentikan. Tekan Lanjutkan semua di tab Agent.".into());
    }
    // Saved first: if that fails the agent stays stopped.
    lock(&shared.store).change(|s| {
        match &account {
            Some(id) => s.stopped.retain(|a| a != id),
            None => {
                s.stopped.clear();
                s.all_stopped = false;
            }
        }
        Ok(())
    })?;
    match &account {
        Some(id) => shared.gate.resume(id),
        None => shared.gate.resume_all(),
    }
    panels::changed(&app);
    Ok(())
}

#[tauri::command]
pub async fn get_agent_log(shared: State<'_, Shared>) -> R<Vec<Entry>> {
    lock(&shared.agent_log).as_ref().ok_or("Log agent tidak bisa dibuka.")?.recent(100).map_err(engine)
}

#[tauri::command]
pub async fn add_account(shared: State<'_, Shared>, site: String, label: String, address: String, domains: String) -> R<String> {
    create_account(&shared, &site, &label, &address, &domains)
}

pub fn create_account(shared: &Shared, site: &str, label: &str, address: &str, domains: &str) -> R<String> {
    let site = shared.sites.iter().find(|s| s.id == site).ok_or("Modul situs tidak ada.")?;
    lock(&shared.store).change(|s| s.add_account(site, label, address, domains))
}

fn clipboard_text() -> R<String> {
    // Test build only: a fake clipboard, so a test never touches the real one.
    #[cfg(feature = "e2e")]
    if let Ok(text) = std::env::var("RJTOOLS_E2E_CLIPBOARD") {
        return Ok(text);
    }
    cookie_import::read_clipboard_text()
}

#[tauri::command]
pub async fn preview_cookies(format: String, address: String, origin: String, domains: String) -> R<cookie_import::PreviewView> {
    cookie_import::preview_with_source(&format, &address, &origin, &domains, clipboard_text)
}

#[tauri::command]
pub async fn discard_cookie_preview() -> R<()> {
    cookie_import::discard();
    Ok(())
}

#[tauri::command]
pub async fn import_cookies(app: AppHandle, shared: State<'_, Shared>, token: String, label: String, category: Option<String>) -> R<Value> {
    let pending = cookie_import::take(&token)?;
    let _ops = lock(&shared.ops);
    let id = new_id().map_err(|_| "ID akun tidak bisa dibuat.".to_string())?;
    let _hold = shared.gate.reserve(&id).ok_or("Panel sedang dipakai agent; coba lagi.")?;
    let site = shared.sites.iter().find(|s| s.id == "generic").ok_or("Modul situs umum tidak tersedia.")?;
    lock(&shared.store).change(|s| s.add_account_with_id(&id, site, &label, pending.start_url.as_str(), &pending.domains.join(",")))?;
    let written = pending.cookies.len();
    if let Err(error) = fill_account(&app, &shared, &id, pending, category.as_deref()) {
        // All or nothing: no half-filled account or cookie profile stays behind.
        let undone = panels::delete_fresh(&app, &id);
        panels::changed(&app);
        return Err(match undone {
            Ok(true) => format!("{error} Akun baru dibatalkan."),
            Ok(false) => format!("{error} Akun baru dihapus; sisa profilnya dibersihkan saat aplikasi dibuka lagi."),
            Err(_) => format!("{error} Akun baru gagal dibatalkan; hapus lewat daftar akun."),
        });
    }
    panels::changed(&app);
    Ok(json!({ "account": id, "written": written }))
}

fn fill_account(app: &AppHandle, shared: &Shared, id: &str, pending: cookie_import::PendingImport, category: Option<&str>) -> R<()> {
    let view = panels::ensure_live_blank(app, id).map_err(|_| "Panel akun baru tidak bisa disiapkan.")?;
    write_cookies(&view, &pending)?;
    view.navigate(pending.start_url).map_err(|_| "Alamat awal gagal dibuka.".to_string())?;
    lock(&shared.store).change(|s| {
        if let Some(category) = category { s.set_account_category(id, Some(category))?; }
        let mut next = s.view.clone();
        if next.panels.len() < MAX_IN_GRID && !next.panels.iter().any(|p| p == id) { next.panels.push(id.to_string()); }
        s.set_view(&next);
        Ok(())
    })
}

/// Errors name an entry number only: never the engine's text, which could quote the parameters.
fn write_cookies(view: &tauri::Webview, pending: &cookie_import::PendingImport) -> R<()> {
    webview2::devtools(view, "Network.enable", json!({})).map_err(|_| "Panel tidak bisa disiapkan untuk impor.")?;
    for (index, cookie) in pending.cookies.iter().enumerate() {
        let params = cookie_import::set_cookie_params(cookie, pending.start_url.scheme());
        let result = webview2::devtools(view, "Network.setCookie", params).map_err(|_| format!("Cookie nomor {} gagal ditulis.", index + 1))?;
        if result["success"].as_bool() != Some(true) {
            return Err(format!("Cookie nomor {} ditolak.", index + 1));
        }
    }
    Ok(())
}

/// Into the session of an existing account. Unlike a new account there is nothing to roll back to: cookies
/// written before a failing one stay, and the error says so.
#[tauri::command]
pub async fn import_cookies_to_account(app: AppHandle, shared: State<'_, Shared>, id: String, token: String) -> R<Value> {
    let pending = cookie_import::take(&token)?;
    let _ops = lock(&shared.ops);
    let _hold = shared.gate.reserve(&id).ok_or("Panel sedang dipakai agent; coba lagi.")?;
    lock(&shared.store).state.account(&id)?;
    if lock(&shared.live).panels.get(&id).is_some_and(|p| p.asleep) {
        panels::wake(&app, &id)?;
    }
    let was_open = panels::webview(&app, &id).is_some();
    let view = panels::ensure_live_blank(&app, &id)?;
    let result = write_cookies(&view, &pending)
        .map_err(|e| format!("{e} Cookie sebelum nomor itu sudah tertulis di akun ini."))
        .and_then(|_| lock(&shared.store).change(|s| s.add_domains(&id, &pending.domains)))
        .and_then(|_| view.navigate(pending.start_url.clone()).map_err(|_| "Cookie tertulis, tetapi alamat awal gagal dibuka.".to_string()));
    if result.is_err() && !was_open {
        let _ = panels::close(&app, &id); // no blank panel is left behind
    }
    panels::changed(&app);
    result.map(|_| json!({ "written": pending.cookies.len() }))
}

#[tauri::command]
pub async fn set_sync_control(app: AppHandle, accounts: Vec<String>, enabled: bool, paused: bool) -> R<()> {
    sync::set(&app, accounts, enabled, paused)
}

#[tauri::command]
pub async fn resync_account(app: AppHandle, id: String) -> R<()> {
    sync::resync(&app, &id)
}

#[tauri::command]
pub async fn rename_account(shared: State<'_, Shared>, id: String, label: String) -> R<()> {
    lock(&shared.store).change(|s| s.rename_account(&id, &label))
}

#[tauri::command]
pub async fn add_category(shared: State<'_, Shared>, name: String) -> R<String> {
    lock(&shared.store).change(|s| s.add_category(&name))
}

#[tauri::command]
pub async fn rename_category(shared: State<'_, Shared>, id: String, name: String) -> R<()> {
    lock(&shared.store).change(|s| s.rename_category(&id, &name))
}

#[tauri::command]
pub async fn delete_category(shared: State<'_, Shared>, id: String) -> R<()> {
    lock(&shared.store).change(|s| s.delete_category(&id))
}

/// The manage dialog: all of it is saved, or nothing.
#[tauri::command]
pub async fn save_categories(shared: State<'_, Shared>, remove: Vec<String>, rename: Vec<Category>, add: Option<String>) -> R<()> {
    lock(&shared.store).change(|s| s.save_categories(&remove, &rename, add.as_deref()))
}

/// With `fresh`, the new category is made and the account moved in one change: a failed move leaves no empty category.
#[tauri::command]
pub async fn set_account_category(shared: State<'_, Shared>, id: String, category: Option<String>, fresh: Option<String>) -> R<()> {
    lock(&shared.store).change(|s| {
        let category = match fresh {
            Some(name) => Some(s.add_category(&name)?),
            None => category,
        };
        s.set_account_category(&id, category.as_deref())
    })
}

#[tauri::command]
pub async fn logout_account(app: AppHandle, shared: State<'_, Shared>, id: String) -> R<bool> {
    let _ops = lock(&shared.ops);
    panels::logout(&app, &id)
}

#[tauri::command]
pub async fn delete_account(app: AppHandle, shared: State<'_, Shared>, id: String) -> R<bool> {
    let _ops = lock(&shared.ops);
    panels::delete(&app, &id)
}

#[tauri::command]
pub async fn set_view(shared: State<'_, Shared>, view: View) -> R<()> {
    lock(&shared.store).change(|s| {
        s.set_view(&view);
        Ok(())
    })
}

#[tauri::command]
pub async fn save_slot(shared: State<'_, Shared>, slot: usize) -> R<()> {
    lock(&shared.store).change(|s| s.save_slot(slot))
}

#[tauri::command]
pub async fn load_slot(app: AppHandle, shared: State<'_, Shared>, slot: usize) -> R<()> {
    sync::off(&app);
    lock(&shared.store).change(|s| s.load_slot(slot))
}

#[derive(Deserialize)]
pub struct Rect {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

/// The shell sends the rectangle of every panel it shows. A listed account is opened on demand;
/// every other live panel is hidden (it stays alive). Sleeping panels are never shown by this.
#[tauri::command]
pub async fn place_panels(app: AppHandle, shared: State<'_, Shared>, places: HashMap<String, Rect>) -> R<()> {
    let _ops = lock(&shared.ops);
    let mut errors = vec![];
    let hide: Vec<String> = lock(&shared.live).panels.iter().filter(|(id, p)| p.visible && !places.contains_key(*id)).map(|(id, _)| id.clone()).collect();
    for id in hide {
        if let Some(view) = panels::webview(&app, &id) {
            view.hide().map_err(engine)?;
        }
        if let Some(p) = lock(&shared.live).panels.get_mut(&id) {
            p.visible = false;
        }
    }
    for (id, r) in places {
        if lock(&shared.live).panels.get(&id).is_some_and(|p| p.asleep) || ![r.x, r.y, r.w, r.h].iter().all(|v| v.is_finite()) {
            continue;
        }
        let view = match panels::ensure_live(&app, &id) {
            Ok(view) => view,
            Err(err) => {
                errors.push(err);
                continue;
            }
        };
        view.set_position(LogicalPosition::new(r.x.max(0.0), r.y.max(0.0))).map_err(engine)?;
        view.set_size(LogicalSize::new(r.w.max(1.0), r.h.max(1.0))).map_err(engine)?;
        view.show().map_err(engine)?;
        if let Some(p) = lock(&shared.live).panels.get_mut(&id) {
            p.visible = true;
        }
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors.join(" "))
    }
}

/// Manual sleep. On failure the panel stays awake and the user is told.
#[tauri::command]
pub async fn sleep_panel(app: AppHandle, shared: State<'_, Shared>, id: String) -> R<()> {
    let _ops = lock(&shared.ops);
    // Held until the panel is marked asleep, so no agent command can start in between.
    let _hold = shared.gate.reserve(&id).ok_or("Panel sedang dipakai agent. Tekan Stop dulu, tunggu sebentar, lalu tidurkan.")?;
    panels::sleep(&app, &id)
}

#[tauri::command]
pub async fn wake_panel(app: AppHandle, shared: State<'_, Shared>, id: String) -> R<()> {
    let _ops = lock(&shared.ops);
    panels::wake(&app, &id)
}

/// Unload a panel to free memory. The shell warns first: session-only sign-ins are lost.
#[tauri::command]
pub async fn close_panel(app: AppHandle, shared: State<'_, Shared>, id: String) -> R<()> {
    let _ops = lock(&shared.ops);
    panels::close(&app, &id)
}

#[tauri::command]
pub async fn panel_action(app: AppHandle, shared: State<'_, Shared>, id: String, action: String) -> R<()> {
    let _ops = lock(&shared.ops);
    panels::action(&app, &id, &action)?;
    sync::mirror_panel_action(&app, &id, &action);
    Ok(())
}

/// Still pictures of the visible panels, so a dialog can be drawn where the native panels were.
/// A panel that cannot be captured is left out; the shell then shows a placeholder.
#[tauri::command]
pub async fn snapshot_panels(app: AppHandle, shared: State<'_, Shared>) -> R<HashMap<String, String>> {
    let _ops = lock(&shared.ops);
    let visible: Vec<String> = lock(&shared.live).panels.iter().filter(|(_, p)| p.visible && !p.asleep).map(|(id, _)| id.clone()).collect();
    Ok(visible
        .into_iter()
        .filter_map(|id| {
            let png = webview2::capture_png(&panels::webview(&app, &id)?).ok()?;
            Some((id, format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(png))))
        })
        .collect())
}

/// Show a finished download in Explorer. Takes an id from the list, never a path, and never opens the file.
#[tauri::command]
pub async fn reveal_download(shared: State<'_, Shared>, id: u64) -> R<()> {
    let file = lock(&shared.store).state.downloads.iter().find(|d| d.id == id).map(|d| d.file.clone()).ok_or("Unduhan tidak ditemukan.")?;
    if !std::path::Path::new(&file).is_file() || file.contains('"') {
        return Err("File sudah tidak ada di lokasi itu.".into());
    }
    std::process::Command::new("explorer.exe").raw_arg(format!("/select,\"{file}\"")).spawn().map(drop).map_err(engine)
}

#[tauri::command]
pub async fn dismiss_notice(shared: State<'_, Shared>) -> R<()> {
    lock(&shared.live).notices.clear();
    Ok(())
}
