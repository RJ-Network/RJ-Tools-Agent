//! Commands for the shell UI only (see capabilities/shell.json). All are `async` so that creating a
//! webview cannot deadlock the UI thread.

use crate::panels::{self, lock, Shared};
use crate::cookie_import;
use crate::settings;
use crate::sync;
use crate::engine;
use base64::Engine;
use rj_core::agentlog::Entry;
use rj_core::policy;
use crate::{accounts_io, agent, secret};
use rj_core::store::{self, Account, Category, View, MAX_IN_GRID};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::HashMap;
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
    // One entry per panel, that is per tab: `id` is the tab's, `account` the session's it belongs to.
    let accounts: Vec<Value> = data
        .panels()
        .map(|(a, t)| {
            let panel = live.panels.get(&t.id);
            let module = data.modules.iter().find(|m| m.id == t.site);
            json!({
                "id": t.id, "account": a.id, "tabs": a.tabs.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(),
                "label": a.label, "username": a.username, "hasPassword": a.secret.is_some(), "category": a.category,
                "site": t.site, "siteName": module.map_or("Platform dihapus", |m| m.name.as_str()), "domains": module.map(|m| &m.domains),
                // Changes when logout gives the account a fresh profile: a cached picture of the old session must not be shown.
                "sessionId": session_id(&a.profile),
                "live": panel.is_some(), "asleep": panel.is_some_and(|p| p.asleep),
                "origin": panel.map_or_else(|| module.and_then(|m| tauri::Url::parse(&m.start_url).ok()).map(|u| policy::origin(&u)).unwrap_or_default(), |p| p.origin.clone()),
                "popup": panel.and_then(|p| p.popup.as_ref()).map(policy::origin),
                "agent": agent_info(&shared, &t.id, &a.id),
            })
        })
        .collect();
    let stored = settings::load(&shared.boot_dir);
    let a = &stored.agent;
    let agent_settings = json!({ "provider": a.provider, "baseUrl": a.base_url, "model": a.model, "maxSteps": a.max_steps, "keySet": a.key.is_some() });
    Ok(json!({
        "agentsStopped": shared.gate.all_stopped(), "agentCommand": adapter_path(), "agentAccess": shared.agent_access.load(Ordering::SeqCst),
        "sync": sync, "accounts": accounts, "categories": data.categories, "view": data.view, "slots": data.slots.iter().map(Option::is_some).collect::<Vec<_>>(),
        "downloads": data.downloads.iter().rev().collect::<Vec<_>>(), "notices": live.notices, "maxInGrid": MAX_IN_GRID,
        // Names and sizes only: the shell re-reads the state often, and a script can be half a million characters.
        "scripts": data.scripts.iter().map(|s| json!({ "id": s.id, "name": s.name, "length": s.code.chars().count() })).collect::<Vec<_>>(),
        "tasks": data.tasks,
        "schedules": data.schedules,
        // The content stays in the store: the shell asks for one text when the user copies it.
        "materials": data.materials.iter().map(|m| json!({ "id": m.id, "name": m.name, "kind": m.kind, "updated": m.updated, "usedBy": used_by(&data, &m.id),
            "detail": match m.kind.as_str() {
                "file" => m.value.clone(),
                "kumpulan" => format!("{} baris", m.value.lines().filter(|l| !l.trim().is_empty()).count()),
                _ => format!("{} karakter", m.value.chars().count()),
            } })).collect::<Vec<_>>(),
        "recordings": data.recordings.iter().map(|r| json!({ "id": r.id, "name": r.name, "steps": r.count, "materials": r.materials })).collect::<Vec<_>>(),
        "tables": data.tables,
        "workflows": data.workflows,
        "workflowCatalog": rj_core::workflow::catalog::catalog_json(),
        "workflowNameMax": rj_core::workflow::NAME_MAX,
        "workflowTemplates": rj_core::workflow::templates::templates_json(),
        "sites": data.modules.iter().map(|m| json!({ "id": m.id, "name": m.name, "startUrl": m.start_url, "domains": m.domains, "loginDomains": m.login_domains,
            "termsUrl": m.terms_url, "checkedOn": m.checked_on, "uploadFolders": m.upload_folders, "agentMax": if m.agent_max.is_empty() { "none" } else { &m.agent_max } })).collect::<Vec<_>>(),
        "downloadDir": shared.download_dir().to_string_lossy(), "pendingDeletion": data.trash.len(),
        "dataDir": shared.data_dir.to_string_lossy(), "pendingDataDir": stored.move_data_to.as_ref().map(|p| p.to_string_lossy().into_owned()),
        // Never the key itself: the shell only learns that one is set.
        "agentSettings": agent_settings,
        "sleepAfter": stored.sleep_after(),
        "builtin": { "running": shared.builtin.running.load(Ordering::SeqCst), "task": lock(&shared.builtin.task).clone(), "chat": lock(&shared.builtin.chat).clone() },
    }))
}

/// Where a Bahan is typed: the recordings bound to it and the schedules that play them.
fn used_by(data: &store::State, material: &str) -> Vec<String> {
    let scripts: Vec<&store::Recording> = data.recordings.iter().filter(|r| r.materials.iter().any(|m| m == material)).collect();
    let schedules = data.schedules.iter().filter(|j| j.kind == "rekaman" && scripts.iter().any(|r| r.id == j.target)).map(|j| format!("Jadwal: {}", j.time));
    let workflows = data.workflows.iter().filter(|w| w.nodes.iter().any(|n| n.config.get("bahan").and_then(Value::as_str) == Some(material))).map(|w| format!("Workflow: {}", w.name));
    scripts.iter().map(|r| format!("Skrip: {}", r.name)).chain(schedules).chain(workflows).collect()
}

/// The first 8 characters of the profile id. A damaged state file must not make `get_state` panic.
fn session_id(profile: &str) -> &str {
    profile.get(..8).unwrap_or("")
}

/// What the shell shows about agent activity on one account.
fn agent_info(shared: &Shared, panel: &str, account: &str) -> Value {
    let status = shared.gate.status(panel, account);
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
    // Stop is the account's, whichever of its tabs the shell names.
    let account = account.map(|id| lock(&shared.store).state.account(&id).map_or(id, |a| a.id.clone()));
    match &account {
        Some(id) => shared.gate.stop(id),
        None => {
            shared.gate.stop_all();
            sync::off(&app);
            // A recording a workflow plays does not ask the gate per step; Stop semua must end it too.
            crate::workflow::stop(&app);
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
    let account = account.map(|id| lock(&shared.store).state.account(&id).map_or(id, |a| a.id.clone()));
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
pub async fn add_account(shared: State<'_, Shared>, site: String, label: String, address: String, domains: String, username: Option<String>, password: Option<String>) -> R<String> {
    let id = create_account(&shared, &site, &label, &address, &domains)?;
    if username.as_deref().is_some_and(|u| !u.trim().is_empty()) || password.as_deref().is_some_and(|p| !p.is_empty()) {
        let saved = save_credentials_of(&shared, &id, username.as_deref().unwrap_or(""), password.as_deref());
        if let Err(error) = saved {
            // The account exists; say what is missing rather than fail the whole add.
            return Err(format!("Akun dibuat, tetapi username/password tidak tersimpan: {error}"));
        }
    }
    Ok(id)
}

/// `password`: None keeps what is stored, an empty text removes it, other text replaces it (protected by Windows first).
fn save_credentials_of(shared: &Shared, id: &str, username: &str, password: Option<&str>) -> R<()> {
    let secret = match password {
        None => None,
        Some("") => Some(None),
        Some(text) if text.chars().count() > 256 => return Err("Password paling panjang 256 karakter.".into()),
        Some(text) => Some(Some(secret::protect(text)?)),
    };
    lock(&shared.store).change(|s| s.set_credentials(id, Some(username), secret))
}

#[tauri::command]
pub async fn save_credentials(shared: State<'_, Shared>, id: String, username: String, password: Option<String>) -> R<()> {
    save_credentials_of(&shared, &id, &username, password.as_deref())
}

/// A folder the user typed for data or downloads. Windows' Startup folders are closed to both: what lies there runs
/// at the next login.
fn chosen_folder(path: &str) -> R<std::path::PathBuf> {
    let folder = settings::folder(path)?;
    let startup = panels::startup_folders().ok_or("Lokasi folder Startup tidak bisa diketahui.")?;
    if policy::may_lie_in(&folder, &startup) {
        return Err("Folder Startup Windows tidak boleh dipakai. Pilih folder lain.".into());
    }
    Ok(folder)
}

/// Downloads and exports go to `path` from now on. A download already running keeps its folder.
#[tauri::command]
pub async fn set_download_dir(shared: State<'_, Shared>, path: String) -> R<String> {
    if cfg!(target_os = "android") {
        return Err("Di Android unduhan selalu ke Download/RJ Tools.".into());
    }
    let folder = chosen_folder(&path)?;
    std::fs::create_dir_all(&folder).map_err(|e| format!("Folder tidak bisa dibuat: {e}"))?;
    // The folder must take a file now, not fail at the first download.
    let probe = folder.join(".rjtools-tulis-uji");
    std::fs::write(&probe, b"").and_then(|()| std::fs::remove_file(&probe)).map_err(|e| format!("Folder tidak bisa ditulisi: {e}"))?;
    settings::update(&shared.boot_dir, |s| s.download_dir = Some(folder.clone()))?;
    *shared.download_dir.write().unwrap_or_else(|poisoned| poisoned.into_inner()) = folder.clone();
    Ok(folder.to_string_lossy().into_owned())
}

/// The data folder moves at the next start: the files are copied then, before anything opens them, and the old data
/// is removed once the copy is whole. An empty `path` cancels a move that waits.
#[tauri::command]
pub async fn set_data_dir(shared: State<'_, Shared>, path: String) -> R<Option<String>> {
    if path.trim().is_empty() {
        settings::update(&shared.boot_dir, |s| s.move_data_to = None)?;
        return Ok(None);
    }
    let folder = chosen_folder(&path)?;
    settings::check_new_data_dir(&shared.data_dir, &folder)?;
    settings::update(&shared.boot_dir, |s| s.move_data_to = Some(folder.clone()))?;
    Ok(Some(folder.to_string_lossy().into_owned()))
}

/// Use a data folder that already exists (a move whose pointer file was lost), from the next start. Nothing is copied.
#[tauri::command]
pub async fn use_data_dir(shared: State<'_, Shared>, path: String) -> R<String> {
    let folder = chosen_folder(&path)?;
    settings::check_existing_data_dir(&shared.data_dir, &folder)?;
    settings::update(&shared.boot_dir, |s| {
        s.data_dir = Some(folder.clone());
        s.move_data_to = None;
    })?;
    Ok(folder.to_string_lossy().into_owned())
}

/// The built-in agent's provider. An empty `api_key` keeps the stored key; `clear_key` removes it.
#[tauri::command]
pub async fn set_agent_settings(shared: State<'_, Shared>, provider: String, base_url: String, model: String, max_steps: u32, api_key: Option<String>, clear_key: bool) -> R<()> {
    if !matches!(provider.as_str(), "anthropic" | "openai") {
        return Err("Penyedia harus Anthropic atau kompatibel OpenAI.".into());
    }
    let (base_url, model) = (settings::check_base_url(&base_url)?, model.trim().to_string());
    if model.is_empty() || model.chars().count() > 200 {
        return Err("Isi nama model.".into());
    }
    if !(1..=200).contains(&max_steps) {
        return Err("Batas langkah harus 1 sampai 200.".into());
    }
    let key = api_key.map(|k| k.trim().to_string()).filter(|k| !k.is_empty());
    if key.as_ref().is_some_and(|k| k.chars().count() > 500 || k.chars().any(char::is_control)) {
        return Err("API key tidak valid.".into());
    }
    let old = settings::load(&shared.boot_dir).agent;
    if old.key.is_some() && key.is_none() && !clear_key && !settings::key_may_stay(&old, &provider, &base_url) {
        return Err("Penyedia atau alamat berubah: isi API key untuk penyedia ini, atau centang Hapus API key.".into());
    }
    // Sealed before the file is touched: a failed seal changes nothing.
    let sealed = key.map(|k| secret::protect(&k)).transpose()?;
    settings::update(&shared.boot_dir, |s| {
        s.agent.provider = provider;
        s.agent.base_url = base_url;
        s.agent.model = model;
        s.agent.max_steps = max_steps;
        if clear_key {
            s.agent.key = None;
        }
        if sealed.is_some() {
            s.agent.key = sealed;
        }
    })?;
    Ok(())
}

/// Only for the user's own click on "Tampilkan" or "Salin" in the shell (ACL: the shell webview only).
/// The text goes back to the shell and nowhere else: it is not logged, not kept, not given to an agent.
#[tauri::command]
pub async fn reveal_password(shared: State<'_, Shared>, id: String) -> R<String> {
    let blob = lock(&shared.store).state.account(&id)?.secret.clone().ok_or("Akun ini tidak punya password tersimpan.")?;
    secret::unprotect(&blob)
}

#[derive(Deserialize)]
pub struct NewRow {
    label: String,
    username: Option<String>,
    password: Option<String>,
}

fn rows_report(labels: &[String], results: Vec<Result<String, String>>) -> Value {
    json!(labels.iter().zip(results).map(|(label, r)| match r {
        Ok(id) => json!({ "label": label, "ok": true, "id": id }),
        Err(reason) => json!({ "label": label, "ok": false, "error": reason }),
    }).collect::<Vec<_>>())
}

/// Many accounts of one platform (and category), one result per row. At most `MAX_BULK` rows; the UI shows a preview first.
#[tauri::command]
pub async fn create_accounts(shared: State<'_, Shared>, site: String, category: Option<String>, rows: Vec<NewRow>) -> R<Value> {
    let labels: Vec<String> = rows.iter().map(|r| r.label.clone()).collect();
    let mut protect_errors: Vec<Option<String>> = vec![];
    let new: Vec<store::NewAccount> = rows
        .into_iter()
        .map(|r| {
            let secret = match r.password.as_deref() {
                None | Some("") => Ok(None),
                Some(text) if text.chars().count() > 256 => Err("Password paling panjang 256 karakter.".to_string()),
                Some(text) => secret::protect(text).map(Some),
            };
            protect_errors.push(secret.as_ref().err().cloned());
            store::NewAccount { label: r.label, username: r.username, secret: secret.unwrap_or(None) }
        })
        .collect();
    if new.len() > store::MAX_BULK {
        return Err(format!("Paling banyak {} akun sekali buat.", store::MAX_BULK));
    }
    // A row whose password failed is not created at all (an account must not silently lose its password).
    let ok_rows: Vec<store::NewAccount> = new.iter().zip(&protect_errors).filter(|(_, e)| e.is_none()).map(|(r, _)| r.clone()).collect();
    let mut made = lock(&shared.store).change(|s| s.add_accounts(&site, category.as_deref(), &ok_rows)).map_err(|e| if e == "Platform tidak ditemukan." { "Platform tidak ada.".to_string() } else { e })?.into_iter();
    let results = protect_errors.into_iter().map(|e| match e { Some(error) => Err(error), None => made.next().unwrap_or_else(|| Err("Tidak dibuat.".into())) }).collect();
    Ok(rows_report(&labels, results))
}

fn bulk_report(ids: &[String], names: &[String], results: Vec<Result<(), String>>) -> Value {
    let failed: Vec<Value> = ids.iter().zip(names).zip(&results).filter_map(|((id, name), r)| r.as_ref().err().map(|e| json!({ "id": id, "label": name, "error": e }))).collect();
    json!({ "done": results.iter().filter(|r| r.is_ok()).count(), "failed": failed })
}

fn labels_of(shared: &Shared, ids: &[String]) -> Vec<String> {
    let data = lock(&shared.store);
    ids.iter().map(|id| data.state.account(id).map_or_else(|_| "?".to_string(), |a| a.label.clone())).collect()
}

#[tauri::command]
pub async fn rename_accounts(shared: State<'_, Shared>, ids: Vec<String>, pattern: String) -> R<Value> {
    let names = labels_of(&shared, &ids);
    let results = lock(&shared.store).change(|s| s.rename_accounts(&ids, &pattern))?;
    Ok(bulk_report(&ids, &names, results))
}

#[tauri::command]
pub async fn set_accounts_category(shared: State<'_, Shared>, ids: Vec<String>, category: Option<String>) -> R<Value> {
    let names = labels_of(&shared, &ids);
    let results = lock(&shared.store).change(|s| Ok(ids.iter().map(|id| s.set_account_category(id, category.as_deref())).collect::<Vec<_>>()))?;
    Ok(bulk_report(&ids, &names, results))
}

/// Remove accounts from the list. Their saved sessions (cookies, profile folders) are deleted from the PC only
/// when `drop_sessions` is true; the shell asks for that separately and it is off by default.
#[tauri::command]
pub async fn delete_accounts(app: AppHandle, shared: State<'_, Shared>, ids: Vec<String>, drop_sessions: bool) -> R<Value> {
    let _ops = panels::exclusive(&shared.ops);
    panels::delete_many(&app, &ids, drop_sessions)
}

/// Shortest passphrase that may seal an export. The file can be attacked offline, so it is not short.
const MIN_PASSPHRASE: usize = 12;

fn io_error(e: impl std::fmt::Display) -> String {
    e.to_string()
}

/// A passphrase-protected file when passwords are included. Passwords stay out unless `with_passwords` is true.
#[tauri::command]
pub async fn export_accounts(shared: State<'_, Shared>, ids: Option<Vec<String>>, with_passwords: bool, passphrase: Option<String>) -> R<Value> {
    let passphrase = passphrase.unwrap_or_default();
    if with_passwords && passphrase.chars().count() < MIN_PASSPHRASE {
        return Err(format!("Untuk menyertakan password, isi passphrase minimal {MIN_PASSPHRASE} karakter. Tanpa passphrase, password tidak ikut."));
    }
    let state = lock(&shared.store).state.clone();
    // A password that cannot be opened is counted and reported, never dropped without a word.
    let unreadable = std::cell::Cell::new(0usize);
    let reader = |a: &Account| {
        let blob = a.secret.as_deref()?;
        secret::unprotect(blob).map_err(|_| unreadable.set(unreadable.get() + 1)).ok()
    };
    let (file, skipped) = accounts_io::build(&state, ids.as_deref(), with_passwords.then_some(&reader as accounts_io::PasswordReader));
    let count = file["accounts"].as_array().map_or(0, Vec::len);
    let body = if with_passwords { secret::seal(&passphrase, file.to_string().as_bytes())? } else { file };
    let download_dir = shared.download_dir();
    std::fs::create_dir_all(&download_dir).map_err(io_error)?;
    // Never over an older export: a second one in the same second gets a number.
    let (stamp, tag) = (agent::now(), if with_passwords { "-terenkripsi" } else { "" });
    let (path, mut out) = (0..50)
        .find_map(|n| {
            let path = download_dir.join(if n == 0 { format!("akun-{stamp}{tag}.json") } else { format!("akun-{stamp}{tag}-{n}.json") });
            std::fs::OpenOptions::new().write(true).create_new(true).open(&path).ok().map(|file| (path, file))
        })
        .ok_or("Berkas ekspor tidak bisa dibuat di folder unduhan.")?;
    std::io::Write::write_all(&mut out, serde_json::to_string_pretty(&body).map_err(io_error)?.as_bytes()).map_err(io_error)?;
    Ok(json!({ "path": path.to_string_lossy(), "count": count, "skipped": skipped, "withPasswords": with_passwords, "passwordsFailed": unreadable.get() }))
}

fn read_import(text: &str, passphrase: Option<&str>) -> R<accounts_io::Parsed> {
    if text.len() > accounts_io::MAX_FILE {
        return Err("Berkas terlalu besar (paling banyak 2 MB).".into());
    }
    let mut file: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|_| "Berkas bukan JSON yang valid.".to_string())?;
    if secret::is_sealed(&file) {
        let phrase = passphrase.filter(|p| !p.is_empty()).ok_or("Berkas ini terenkripsi. Isi passphrase-nya.")?;
        file = serde_json::from_slice(&secret::open(phrase, &file)?).map_err(|_| "Isi berkas rusak.".to_string())?;
    }
    accounts_io::parse(&file)
}

/// What an import would do, without changing anything.
#[tauri::command]
pub async fn preview_import(shared: State<'_, Shared>, text: String, passphrase: Option<String>) -> R<Value> {
    let parsed = read_import(&text, passphrase.as_deref())?;
    let state = lock(&shared.store).state.clone();
    let (plans, missing) = accounts_io::plan(&state, &parsed);
    let rows: Vec<Value> = parsed.rows.iter().zip(&plans).map(|(r, p)| {
        let (status, reason) = match p {
            accounts_io::Plan::New => ("new", None),
            accounts_io::Plan::Duplicate(_) => ("duplicate", None),
            accounts_io::Plan::Invalid(why) => ("invalid", Some(why.clone())),
        };
        json!({ "label": r.label, "platform": r.platform, "category": r.category, "username": r.username, "hasPassword": r.password.is_some(), "status": status, "reason": reason })
    }).collect();
    let missing: Vec<Value> = missing.iter().map(|p| json!({ "name": p.name, "startUrl": p.start_url, "domains": p.domains })).collect();
    Ok(json!({ "rows": rows, "missingPlatforms": missing }))
}

/// `duplicate`: "skip" or "overwrite" (the existing account takes the file's category, username and, when the
/// file has one, password). `create_platforms`: make the file's missing platforms, with the same address and
/// domain checks as typing them in; a platform that fails them fails its rows.
#[tauri::command]
pub async fn apply_import(shared: State<'_, Shared>, text: String, passphrase: Option<String>, duplicate: String, create_platforms: bool) -> R<Value> {
    if duplicate != "skip" && duplicate != "overwrite" {
        return Err("Pilih lewati atau timpa untuk akun yang sudah ada.".into());
    }
    let parsed = read_import(&text, passphrase.as_deref())?;
    let built_in: Vec<String> = shared.sites.iter().filter(|s| s.start_url.is_none()).map(|s| s.name.clone()).collect();
    let results = lock(&shared.store).change(|s| {
        let (plans, missing) = accounts_io::plan(s, &parsed);
        let taken: Vec<&str> = built_in.iter().map(String::as_str).collect();
        let mut platform_errors: HashMap<String, String> = HashMap::new();
        for p in &missing {
            if !create_platforms {
                platform_errors.insert(p.name.to_lowercase(), "Platform belum ada (buat platformnya dulu atau izinkan dibuat).".into());
            } else if let Err(e) = s.save_module(None, &p.name, &p.start_url, &p.domains.join(", "), &store::ModuleRecords::default(), &taken, cookie_import::is_public_suffix) {
                platform_errors.insert(p.name.to_lowercase(), e);
            }
        }
        let mut out = vec![];
        for (row, plan) in parsed.rows.iter().zip(plans) {
            let report = |status: &str, reason: Option<String>| json!({ "label": row.label, "status": status, "reason": reason });
            // A row that fails halfway leaves nothing behind (no account without its login, no empty category).
            let before = s.clone();
            let outcome = (|| -> R<Value> {
                if let accounts_io::Plan::Invalid(why) = &plan {
                    return Ok(report("failed", Some(why.clone())));
                }
                if let Some(why) = platform_errors.get(&row.platform.to_lowercase()) {
                    return Ok(report("failed", Some(why.clone())));
                }
                let module = s.modules.iter().find(|m| m.name.to_lowercase() == row.platform.to_lowercase()).map(|m| m.id.clone()).ok_or("Platform tidak ada.")?;
                // The category is made when the file names one the list lacks.
                let category = match &row.category {
                    None => None,
                    Some(name) => Some(match s.categories.iter().find(|c| c.name.to_lowercase() == name.to_lowercase()) {
                        Some(c) => c.id.clone(),
                        None => s.add_category(name)?,
                    }),
                };
                let secret = match row.password.as_deref() {
                    None => None,
                    Some(text) => Some(secret::protect(text)?),
                };
                let id = match &plan {
                    accounts_io::Plan::Duplicate(id) if duplicate == "skip" => {
                        let _ = id;
                        return Ok(report("skipped", Some("Sudah ada.".into())));
                    }
                    accounts_io::Plan::Duplicate(id) => id.clone(),
                    _ => s.add_accounts(&module, None, &[store::NewAccount { label: row.label.clone(), ..Default::default() }])?.remove(0)?,
                };
                s.set_account_category(&id, category.as_deref())?;
                // A row without a username leaves the existing one alone; only a username in the file replaces it.
                s.set_credentials(&id, row.username.as_deref(), secret.map(Some))?;
                Ok(report(if matches!(plan, accounts_io::Plan::Duplicate(_)) { "updated" } else { "created" }, None))
            })();
            out.push(outcome.unwrap_or_else(|e| {
                *s = before;
                report("failed", Some(e))
            }));
        }
        Ok(out)
    })?;
    let count = |status: &str| results.iter().filter(|r| r["status"] == status).count();
    Ok(json!({ "created": count("created"), "updated": count("updated"), "skipped": count("skipped"), "failed": count("failed"), "rows": results }))
}


pub fn create_account(shared: &Shared, site: &str, label: &str, address: &str, domains: &str) -> R<String> {
    let own = lock(&shared.store).state.modules.iter().any(|m| m.id == site);
    // A platform's address and domains are used as saved; what is typed here is ignored. Only the built-in
    // "any site" entry (no address of its own, reached by agents) still takes an address.
    match shared.sites.iter().find(|s| s.id == site && s.start_url.is_none()).filter(|_| !own) {
        Some(any_site) => lock(&shared.store).change(|s| s.add_account(any_site, label, address, domains)),
        None => lock(&shared.store).change(|s| s.add_account_from_module(site, label)).map_err(|e| if e == "Platform tidak ditemukan." { "Platform tidak ada.".to_string() } else { e }),
    }
}

/// The platforms (name, address, domains), only from the shell. `id` None adds one. Tabs open the new address next time.
#[tauri::command]
pub async fn save_site(shared: State<'_, Shared>, id: Option<String>, name: String, address: String, domains: String, records: store::ModuleRecords) -> R<String> {
    let built_in: Vec<&str> = shared.sites.iter().filter(|s| s.start_url.is_none()).map(|s| s.name.as_str()).collect();
    lock(&shared.store).change(|s| s.save_module(id.as_deref(), &name, &address, &domains, &records, &built_in, cookie_import::is_public_suffix))
}

/// Refused while a tab opens it.
#[tauri::command]
pub async fn delete_site(shared: State<'_, Shared>, id: String) -> R<()> {
    lock(&shared.store).change(|s| s.delete_module(&id))
}

/// The user's own scripts (bookmarklets). Kept in the state file on this PC; no agent or MCP path reaches them.
#[tauri::command]
pub async fn save_script(shared: State<'_, Shared>, id: Option<String>, name: String, code: String) -> R<String> {
    lock(&shared.store).change(|s| s.save_script(id.as_deref(), &name, &code))
}

/// The text of one script, for the edit dialog.
#[tauri::command]
pub async fn get_script(shared: State<'_, Shared>, id: String) -> R<String> {
    lock(&shared.store).state.scripts.iter().find(|s| s.id == id).map(|s| s.code.clone()).ok_or_else(store::missing_script)
}

#[tauri::command]
pub async fn delete_script(shared: State<'_, Shared>, id: String) -> R<()> {
    lock(&shared.store).change(|s| s.delete_script(&id))
}

/// Skrip rekaman: start recording what the user does in one panel.
#[tauri::command]
pub async fn record_start(app: AppHandle, account: String) -> R<()> {
    crate::sync::record_start(&app, &account)
}

/// End the recording. With a name it is saved, sealed for this Windows user (it may hold typed text); without, dropped.
#[tauri::command]
pub async fn record_stop(app: AppHandle, shared: State<'_, Shared>, name: Option<String>) -> R<()> {
    let steps = crate::sync::record_stop(&app).ok_or("Tidak ada rekaman yang berjalan.")?;
    let Some(name) = name else { return Ok(()) };
    let sealed = secret::protect(&serde_json::to_string(&steps).map_err(|e| e.to_string())?)?;
    lock(&shared.store).change(|s| s.add_recording(&name, steps.len(), sealed)).map(|_| ())
}

/// The file that holds a Data table's rows. `id` comes from the store, never from the shell as a path.
fn rows_file(shared: &Shared, id: &str) -> std::path::PathBuf {
    shared.data_dir.join("tables").join(format!("{id}.json"))
}

/// Read the table from its account's page again and keep its rows. Returns how many.
fn fetch_rows(app: &AppHandle, shared: &Shared, id: &str) -> R<usize> {
    let table = lock(&shared.store).state.table(id)?.clone();
    let found = agent::read_tables(app, &table.account)?;
    let count = found.len();
    let rows = found.into_iter().nth(table.index - 1).ok_or_else(|| match count {
        0 => "Tidak ada tabel di halaman akun ini sekarang.".to_string(),
        n => format!("Halaman akun ini sekarang hanya punya {n} tabel."),
    })?;
    let file = rows_file(shared, id);
    std::fs::create_dir_all(file.parent().unwrap_or(&shared.data_dir)).map_err(|e| e.to_string())?;
    std::fs::write(&file, serde_json::to_vec(&rows).map_err(|e| e.to_string())?).map_err(|e| format!("Tabel tidak bisa disimpan: {e}"))?;
    lock(&shared.store).change(|s| s.table_fetched(id, rows.len(), agent::now()))?;
    Ok(rows.len())
}

/// Data: keep a table of an account's page by name, and fetch it at once.
#[tauri::command]
pub async fn add_table(app: AppHandle, shared: State<'_, Shared>, name: String, account: String, index: usize) -> R<usize> {
    let id = lock(&shared.store).change(|s| s.add_table(&name, &account, index))?;
    fetch_rows(&app, &shared, &id)
}

/// Ambil ulang.
#[tauri::command]
pub async fn fetch_table(app: AppHandle, shared: State<'_, Shared>, id: String) -> R<usize> {
    fetch_rows(&app, &shared, &id)
}

/// The kept rows: none before the first fetch.
#[tauri::command]
pub async fn get_table(shared: State<'_, Shared>, id: String) -> R<Vec<Vec<String>>> {
    lock(&shared.store).state.table(&id)?;
    match std::fs::read(rows_file(&shared, &id)) {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(|e| e.to_string()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(vec![]),
        Err(e) => Err(e.to_string()),
    }
}

/// Ekspor: the kept rows as a CSV in the download folder, listed in Unduhan. Returns the file's path.
#[tauri::command]
pub async fn export_table(shared: State<'_, Shared>, id: String) -> R<String> {
    let name = lock(&shared.store).state.table(&id)?.name.clone();
    let bytes = std::fs::read(rows_file(&shared, &id)).map_err(|_| "Tabel ini belum pernah diambil. Tekan Ambil ulang dulu.".to_string())?;
    let rows: Vec<Vec<String>> = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    let csv: String = std::iter::once("\u{feff}".to_string()).chain(rows.iter().map(|cells| rj_core::csv::line(cells))).collect(); // the mark makes Excel read UTF-8
    let dir = shared.download_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let file = dir.join(format!("data-{}.csv", agent::now()));
    std::fs::write(&file, csv).map_err(|e| format!("CSV tidak bisa disimpan: {e}"))?;
    let path = file.to_string_lossy().into_owned();
    lock(&shared.store).change(|s| {
        let id = s.start_download("Data", &name, &path, agent::now());
        s.finish_download(id, true);
        Ok::<_, String>(())
    })?;
    Ok(path)
}

#[tauri::command]
pub async fn delete_table(shared: State<'_, Shared>, id: String) -> R<()> {
    lock(&shared.store).change(|s| s.delete_table(&id))?;
    match std::fs::remove_file(rows_file(&shared, &id)) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(format!("File tabel tidak bisa dihapus: {e}")),
        _ => Ok(()),
    }
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn add_schedule(shared: State<'_, Shared>, kind: String, target: String, accounts: Vec<String>, time: String, repeat: String, day: u8, every: u32) -> R<()> {
    lock(&shared.store).change(|s| s.add_schedule(&kind, &target, &accounts, &time, &repeat, day, every)).map(|_| ())
}

/// Pause a schedule or let it run again.
#[tauri::command]
pub async fn toggle_schedule(shared: State<'_, Shared>, id: String) -> R<bool> {
    lock(&shared.store).change(|s| s.toggle_schedule(&id))
}

#[tauri::command]
pub async fn delete_schedule(shared: State<'_, Shared>, id: String) -> R<()> {
    lock(&shared.store).change(|s| s.delete_schedule(&id))
}

/// The device's wall clock, in its own time zone: what a schedule's time means to the user.
pub struct LocalNow {
    /// `YYYY-MM-DD`
    pub today: String,
    /// 0 = Minggu
    pub weekday: u8,
    /// hour * 60 + minute
    pub minute: u32,
}

#[cfg(windows)]
pub fn local_now() -> LocalNow {
    let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    LocalNow { today: format!("{:04}-{:02}-{:02}", t.wYear, t.wMonth, t.wDay), weekday: t.wDayOfWeek as u8, minute: u32::from(t.wHour) * 60 + u32::from(t.wMinute) }
}

#[cfg(not(windows))]
pub fn local_now() -> LocalNow {
    // SAFETY: `localtime_r` writes only into `t`, which lives through the call.
    let t = unsafe {
        let now = libc::time(std::ptr::null_mut());
        let mut t: libc::tm = std::mem::zeroed();
        libc::localtime_r(&now, &mut t);
        t
    };
    LocalNow { today: format!("{:04}-{:02}-{:02}", t.tm_year + 1900, t.tm_mon + 1, t.tm_mday), weekday: t.tm_wday as u8, minute: (t.tm_hour * 60 + t.tm_min) as u32 }
}

/// Jadwal: every 20 seconds, run what is due by this device's clock. Its own thread, for the life of the app.
pub fn run_schedules(app: AppHandle) {
    loop {
        std::thread::sleep(std::time::Duration::from_secs(20));
        let now = local_now();
        let shared = tauri::Manager::state::<Shared>(&app);
        let due = lock(&shared.store).change(|s| Ok::<_, String>(s.take_due(&now.today, now.weekday, now.minute)));
        for schedule in due.unwrap_or_default() {
            if let Err(err) = run_schedule(&app, &shared, &schedule) {
                panels::notice(&app, format!("Jadwal {} tidak berjalan: {err}", schedule.time));
            }
        }
    }
}

/// A schedule's run is a task: one for agents ("tugas"), or one the app runs at once.
fn run_schedule(app: &AppHandle, shared: &Shared, schedule: &store::Schedule) -> R<()> {
    if schedule.kind == "tugas" {
        lock(&shared.store).change(|s| s.add_task(&schedule.target, None, None, agent::now()))?;
        panels::notice(app, format!("Jadwal {}: tugas \"{}\" masuk antrean.", schedule.time, schedule.target));
        return Ok(());
    }
    let run = store::Run { kind: schedule.kind.clone(), target: schedule.target.clone(), accounts: schedule.accounts.clone() };
    let title = run_title(&lock(&shared.store).state, &run)?;
    let task = lock(&shared.store).change(|s| {
        let id = s.add_task(&title, None, Some(run), agent::now())?;
        s.tasks.iter().find(|t| t.id == id).cloned().ok_or_else(store::missing_task)
    })?;
    start_run(app, task);
    Ok(())
}

/// "Skrip: Posting promo" or "Data: Pesanan", as the Menjalankan column shows it.
fn run_title(state: &store::State, run: &store::Run) -> R<String> {
    Ok(match run.kind.as_str() {
        "rekaman" => format!("Skrip: {}", state.recording(&run.target)?.name),
        "workflow" => format!("Workflow: {}", state.workflow(&run.target)?.name),
        _ => format!("Data: {}", state.table(&run.target)?.name),
    })
}

/// Run a task the app does itself on its own thread. It ends "selesai" or "gagal", with what happened.
fn start_run(app: &AppHandle, task: store::Task) {
    let app = app.clone();
    std::thread::spawn(move || {
        let shared = tauri::Manager::state::<Shared>(&app);
        let outcome = run_task(&app, &shared, &task);
        let (ok, text) = match outcome {
            Ok(text) => (true, text),
            Err(err) => (false, err),
        };
        let mut store = lock(&shared.store);
        // A task deleted while it ran has nowhere to keep its result, and that is no news to the user.
        let ended = store.change(|s| s.end_run(&task.id, ok, &text, agent::now()));
        let exists = store.state.tasks.iter().any(|t| t.id == task.id);
        drop(store);
        if let (Err(err), true) = (ended, exists) {
            panels::notice(&app, format!("Tugas \"{}\" selesai, tetapi hasilnya tidak tersimpan: {err}", task.title));
        }
        panels::changed(&app);
    });
}

fn run_task(app: &AppHandle, shared: &Shared, task: &store::Task) -> R<String> {
    let run = task.run.as_ref().ok_or_else(store::missing_task)?;
    if run.kind == "data" {
        return fetch_rows(app, shared, &run.target).map(|rows| format!("{rows} baris diambil."));
    }
    if run.kind == "workflow" {
        return crate::workflow::run_task(app, shared, task);
    }
    let (name, runs) = recording_runs(shared, &run.target, &run.accounts)?;
    let total = runs.len();
    let done = sync::play(app, &name, runs).into_iter().map(|h| h.join().unwrap_or(false)).filter(|ok| *ok).count();
    if done == total {
        Ok(format!("Selesai di {total} akun."))
    } else {
        Err(format!("Selesai di {done} dari {total} akun. Lihat pesan di bilah bawah untuk langkah yang berhenti."))
    }
}

/// A recording's steps for each account, with every step bound to a Bahan filled in: a kumpulan gives the
/// account at place `i` its `i`-th line.
fn recording_runs(shared: &Shared, id: &str, accounts: &[String]) -> R<(String, Vec<(String, Vec<Value>)>)> {
    let (recording, materials) = {
        let store = lock(&shared.store);
        (store.state.recording(id)?.clone(), store.state.materials.clone())
    };
    let steps: Vec<Value> = serde_json::from_str(&secret::unprotect(&recording.steps)?).map_err(|e| e.to_string())?;
    let runs = accounts
        .iter()
        .enumerate()
        .map(|(i, account)| {
            let steps = steps
                .iter()
                .map(|step| match step["material"].as_str() {
                    None => Ok(step.clone()),
                    Some(m) => {
                        let text = materials.iter().find(|x| x.id == m).and_then(|x| x.text_for(i)).ok_or("Bahan untuk salah satu langkah sudah tidak ada atau kosong.")?;
                        let mut step = step.clone();
                        step["value"] = json!(text);
                        Ok(step)
                    }
                })
                .collect::<R<Vec<Value>>>()?;
            Ok((account.clone(), steps))
        })
        .collect::<R<Vec<_>>>()?;
    Ok((recording.name, runs))
}

/// A recording's steps as the Skrip room lists them. Typed text is the user's own (secret fields are never
/// recorded), so it is shown.
#[tauri::command]
pub async fn get_recording(shared: State<'_, Shared>, id: String) -> R<Vec<Value>> {
    let sealed = lock(&shared.store).state.recording(&id)?.steps.clone();
    let steps: Vec<Value> = serde_json::from_str(&secret::unprotect(&sealed)?).map_err(|e| e.to_string())?;
    Ok(steps
        .iter()
        .map(|step| {
            let t = &step["target"];
            let target = [&t["name"], &t["role"], &t["tag"]].into_iter().find_map(|v| v.as_str().filter(|v| !v.is_empty())).unwrap_or("");
            json!({ "kind": step["kind"], "target": target, "value": step["value"], "material": step["material"] })
        })
        .collect())
}

/// Let a typing step type a Bahan (teks or kumpulan) instead of what was recorded, or (`material` None) go back.
#[tauri::command]
pub async fn bind_step(shared: State<'_, Shared>, id: String, index: usize, material: Option<String>) -> R<()> {
    let sealed = lock(&shared.store).state.recording(&id)?.steps.clone();
    let mut steps: Vec<Value> = serde_json::from_str(&secret::unprotect(&sealed)?).map_err(|e| e.to_string())?;
    let step = steps.get_mut(index).ok_or("Langkah tidak ada.")?;
    if step["kind"] != "fill" {
        return Err("Hanya langkah ketik yang bisa memakai Bahan.".into());
    }
    match &material {
        Some(m) => {
            let kind = lock(&shared.store).state.material(m)?.kind.clone();
            if kind == "file" {
                return Err("Langkah ketik memakai Bahan teks atau kumpulan, bukan file.".into());
            }
            step["material"] = json!(m);
        }
        None => {
            step.as_object_mut().map(|o| o.remove("material"));
        }
    }
    let mut used: Vec<String> = steps.iter().filter_map(|s| s["material"].as_str().map(str::to_string)).collect();
    used.sort();
    used.dedup();
    let sealed = secret::protect(&serde_json::to_string(&steps).map_err(|e| e.to_string())?)?;
    lock(&shared.store).change(|s| s.rebind_recording(&id, sealed, used))
}

#[tauri::command]
pub async fn add_material(shared: State<'_, Shared>, name: String, kind: String, value: String) -> R<()> {
    // On the phone a file must be an Impor copy: other apps' files cannot be read by path there.
    #[cfg(target_os = "android")]
    if kind == "file" && policy::local_path_in(value.trim(), &shared.data_dir.join("bahan")).is_err() {
        return Err("File tidak ditemukan. Pakai Impor untuk memilih berkas dari HP.".into());
    }
    #[cfg(not(target_os = "android"))]
    {
        let path = std::path::Path::new(value.trim());
        if kind == "file" && !(path.is_absolute() && path.is_file()) {
            return Err("File tidak ditemukan. Tulis path lengkapnya, misalnya C:\\Users\\Anda\\Pictures\\logo.png.".into());
        }
    }
    lock(&shared.store).change(|s| s.add_material(&name, &kind, &value, agent::now())).map(|_| ())
}

/// Impor: files the user picks in the Windows file box become Bahan file, named after the file.
/// Returns how many were added (0: cancelled).
#[tauri::command]
pub async fn import_materials(app: AppHandle, shared: State<'_, Shared>) -> R<usize> {
    let Some(files) = pick_files(&app).await? else { return Ok(0) };
    lock(&shared.store).change(|s| {
        for file in &files {
            let name: String = file.file_name().map(|n| n.to_string_lossy().chars().take(60).collect()).unwrap_or_default();
            s.add_material(&name, "file", &file.to_string_lossy(), agent::now())?;
        }
        Ok(files.len())
    })
}

#[cfg(windows)]
async fn pick_files(app: &AppHandle) -> R<Option<Vec<std::path::PathBuf>>> {
    let owner = tauri::Manager::get_window(app, "main").and_then(|w| w.hwnd().ok()).unwrap_or_default();
    let owner = owner.0 as isize; // a window handle is not Send; its number is
    tauri::async_runtime::spawn_blocking(move || engine::open_files(windows::Win32::Foundation::HWND(owner as _), true)).await.map_err(|e| e.to_string())
}

#[cfg(not(windows))]
async fn pick_files(app: &AppHandle) -> R<Option<Vec<std::path::PathBuf>>> {
    let (app, dir) = (app.clone(), tauri::Manager::state::<Shared>(app).data_dir.join("bahan"));
    // The picker waits for the user: off the async workers.
    let files = tauri::async_runtime::spawn_blocking(move || engine::pick_files(&app, &dir)).await.map_err(|e| e.to_string())??;
    Ok((!files.is_empty()).then_some(files))
}

#[tauri::command]
pub async fn get_material(shared: State<'_, Shared>, id: String) -> R<String> {
    lock(&shared.store).state.material(&id).map(|m| m.value.clone())
}

#[tauri::command]
pub async fn delete_material(shared: State<'_, Shared>, id: String) -> R<()> {
    lock(&shared.store).change(|s| s.delete_material(&id))
}

/// A task for agents, or (`run`) one the app starts at once: a recording in the chosen accounts, or a Data table.
#[tauri::command]
pub async fn add_task(app: AppHandle, shared: State<'_, Shared>, title: String, account: Option<String>, run: Option<store::Run>) -> R<()> {
    let title = match (&run, title.trim()) {
        (Some(run), "") => run_title(&lock(&shared.store).state, run)?,
        _ => title,
    };
    let task = lock(&shared.store).change(|s| {
        let id = s.add_task(&title, account.as_deref(), run, agent::now())?;
        s.tasks.iter().find(|t| t.id == id).cloned().ok_or_else(store::missing_task)
    })?;
    if task.run.is_some() {
        start_run(&app, task);
    }
    Ok(())
}

#[tauri::command]
pub async fn add_workflow(shared: State<'_, Shared>, name: String) -> R<String> {
    lock(&shared.store).change(|s| s.add_workflow(&name, agent::now()))
}

/// Saves the canvas as it is (a half-wired draft too) and answers with what still keeps it from running,
/// per node, so the canvas can mark those nodes.
#[tauri::command]
pub async fn save_workflow(shared: State<'_, Shared>, id: String, name: String, nodes: Vec<rj_core::workflow::Node>, edges: Vec<rj_core::workflow::Edge>) -> R<Value> {
    let mut store = lock(&shared.store);
    store.change(|s| s.save_workflow(&id, &name, nodes, edges, agent::now()))?;
    let issues = rj_core::workflow::validate::validate(store.state.workflow(&id)?, &store.state).err().unwrap_or_default();
    Ok(json!(issues))
}

#[tauri::command]
pub async fn add_workflow_template(shared: State<'_, Shared>, template: String) -> R<String> {
    lock(&shared.store).change(|s| s.add_workflow_template(&template, agent::now()))
}

#[tauri::command]
pub async fn duplicate_workflow(shared: State<'_, Shared>, id: String) -> R<String> {
    lock(&shared.store).change(|s| s.duplicate_workflow(&id, agent::now()))
}

#[tauri::command]
pub async fn delete_workflow(shared: State<'_, Shared>, id: String) -> R<()> {
    lock(&shared.store).change(|s| s.delete_workflow(&id))
}

/// Runs a workflow in the chosen panels as one task in Tugas, so Riwayat and resuming work as for any task.
#[tauri::command]
pub async fn run_workflow(app: AppHandle, shared: State<'_, Shared>, id: String, accounts: Vec<String>) -> R<String> {
    // A graph that cannot run leaves no failed task behind: the canvas already shows why.
    {
        let store = lock(&shared.store);
        rj_core::workflow::validate::ready(store.state.workflow(&id)?, &store.state)?;
    }
    let run = store::Run { kind: "workflow".into(), target: id, accounts };
    let title = run_title(&lock(&shared.store).state, &run)?;
    let task = lock(&shared.store).change(|s| {
        let id = s.add_task(&title, None, Some(run), agent::now())?;
        s.tasks.iter().find(|t| t.id == id).cloned().ok_or_else(store::missing_task)
    })?;
    let id = task.id.clone();
    start_run(&app, task);
    Ok(id)
}

#[tauri::command]
pub async fn stop_workflow(app: AppHandle) -> R<()> {
    crate::workflow::stop(&app);
    Ok(())
}

#[tauri::command]
pub async fn retry_task(app: AppHandle, shared: State<'_, Shared>, id: String) -> R<()> {
    let task = lock(&shared.store).change(|s| s.retry_task(&id, agent::now()))?;
    if task.run.is_some() {
        start_run(&app, task);
    }
    Ok(())
}

#[tauri::command]
pub async fn delete_task(shared: State<'_, Shared>, id: String) -> R<()> {
    lock(&shared.store).change(|s| s.delete_task(&id))
}

#[tauri::command]
pub async fn delete_recording(shared: State<'_, Shared>, id: String) -> R<()> {
    lock(&shared.store).change(|s| s.delete_recording(&id))
}

/// Replay a recording in the panels the user picked. Each panel reports its own result in a notice.
#[tauri::command]
pub async fn play_recording(app: AppHandle, shared: State<'_, Shared>, id: String, accounts: Vec<String>) -> R<()> {
    if accounts.is_empty() {
        return Err("Pilih panel tempat rekaman diputar.".into());
    }
    let (name, runs) = recording_runs(&shared, &id, &accounts)?;
    sync::play(&app, &name, runs);
    Ok(())
}

#[tauri::command]
pub async fn stop_playback(app: AppHandle) -> R<()> {
    crate::sync::play_stop(&app);
    Ok(())
}

/// Runs one script, on the user's click, in the page of one open panel (the page's own world, so it can draw
/// on the page like a bookmarklet). Never fans out to other panels. A failure says why in a few words.
#[tauri::command]
pub async fn run_script(app: AppHandle, shared: State<'_, Shared>, id: String, account: String) -> R<()> {
    let _ops = panels::exclusive(&shared.ops);
    let _hold = shared.gate.reserve(&account).ok_or("Panel sedang dipakai agent; coba lagi.")?;
    let script = lock(&shared.store).state.scripts.iter().find(|s| s.id == id).cloned().ok_or_else(store::missing_script)?;
    {
        let live = lock(&shared.live);
        let panel = live.panels.get(&account).ok_or("Panel belum terbuka.")?;
        // Not `visible`: while the confirmation dialog is open the panels are hidden behind still pictures.
        if !panel.ready || panel.asleep {
            return Err("Panel harus terbuka dan tidak sedang tidur.".into());
        }
    }
    let view = panels::webview(&app, &account).ok_or("Panel belum terbuka.")?;
    let out = engine::devtools(&view, "Runtime.evaluate", json!({ "expression": store::script_source(&script.code), "returnByValue": false }))
        .map_err(|e| format!("Skrip \"{}\" ({} karakter) tidak bisa dijalankan di panel ini: {}", script.name, script.code.chars().count(), e.chars().take(160).collect::<String>()))?;
    let Some(failure) = out.get("exceptionDetails") else { return Ok(()) };
    let text = failure["exception"]["description"].as_str().or_else(|| failure["text"].as_str()).unwrap_or("galat tidak dikenal");
    let first: String = text.lines().next().unwrap_or("").chars().take(160).collect();
    Err(format!("Skrip \"{}\" galat: {first}", script.name))
}

/// Errors name an entry number only: never the engine's text, which could quote the parameters.
fn write_cookies(view: &crate::engine::View, import: &cookie_import::Import) -> R<()> {
    engine::devtools(view, "Network.enable", json!({})).map_err(|_| "Panel tidak bisa disiapkan untuk impor.")?;
    for (index, cookie) in import.cookies.iter().enumerate() {
        let params = cookie_import::set_cookie_params(cookie, import.page.scheme());
        let result = engine::devtools(view, "Network.setCookie", params).map_err(|_| format!("Cookie nomor {} gagal ditulis.", index + 1))?;
        if result["success"].as_bool() != Some(true) {
            return Err(format!("Cookie nomor {} ditolak.", index + 1));
        }
    }
    Ok(())
}

/// Pasted text into the session of an existing account. Everything is checked before the panel is touched.
/// There is nothing to roll back to: cookies written before a failing one stay, and the error says so.
#[tauri::command]
pub async fn import_cookie_text(app: AppHandle, shared: State<'_, Shared>, id: String, origin: String, text: String) -> R<Value> {
    let _ops = panels::exclusive(&shared.ops);
    let _hold = shared.gate.reserve(&id).ok_or("Panel sedang dipakai agent; coba lagi.")?;
    // The tab's platform gives the address and the domains a paste may set cookies for.
    let platform = lock(&shared.store).state.tab_module(&id)?.clone();
    let start = policy::parse_start_url(&platform.start_url)?;
    // The same source as the origin `get_state` shows: the live panel, else the start address.
    let current = lock(&shared.live).panels.get(&id).map_or_else(|| policy::origin(&start), |p| p.origin.clone());
    let import = cookie_import::parse_paste(&text, &origin, &current, &platform.domains)?;
    if lock(&shared.live).panels.get(&id).is_some_and(|p| p.asleep) {
        panels::wake(&app, &id)?;
    }
    let was_open = panels::webview(&app, &id).is_some();
    let view = panels::ensure_live_blank(&app, &id)?;
    let result = write_cookies(&view, &import)
        .map_err(|e| format!("{e} Cookie sebelum nomor itu sudah tertulis di akun ini."))
        .and_then(|_| {
            // A panel opened just now is still blank.
            let loaded = if was_open { view.reload() } else { view.navigate(start) };
            loaded.map_err(|_| "Cookie tertulis, tetapi halaman gagal dimuat.".to_string())
        });
    if result.is_err() && !was_open {
        let _ = panels::close(&app, &id); // no blank panel is left behind
    }
    panels::changed(&app);
    result.map(|_| json!({ "written": import.cookies.len(), "skipped": import.skipped }))
}

#[tauri::command]
pub async fn set_sync_control(app: AppHandle, accounts: Vec<String>, enabled: bool, paused: bool) -> R<()> {
    sync::set(&app, accounts, enabled, paused)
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
    let _ops = panels::exclusive(&shared.ops);
    panels::logout(&app, &id)
}

/// Open another platform in the session of the account `id` (an account or tab id) belongs to. Returns the tab's id.
#[tauri::command]
pub async fn open_tab(app: AppHandle, shared: State<'_, Shared>, id: String, site: String) -> R<String> {
    let _ops = panels::exclusive(&shared.ops);
    panels::open_tab(&app, &id, &site)
}

/// Close one tab; the account and its session stay.
#[tauri::command]
pub async fn close_tab(app: AppHandle, shared: State<'_, Shared>, id: String) -> R<()> {
    let _ops = panels::exclusive(&shared.ops);
    panels::close_tab(&app, &id)
}

#[tauri::command]
pub async fn delete_account(app: AppHandle, shared: State<'_, Shared>, id: String) -> R<bool> {
    let _ops = panels::exclusive(&shared.ops);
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
    /// The part of the rectangle that is on screen: left, top, right, bottom relative to (x, y).
    clip: Option<[f64; 4]>,
}

/// The shell sends the rectangle of every panel it shows. A listed account is opened on demand;
/// every other live panel is hidden (it stays alive). Sleeping panels are never shown by this.
#[tauri::command]
pub async fn place_panels(app: AppHandle, shared: State<'_, Shared>, places: HashMap<String, Rect>) -> R<()> {
    let _ops = panels::exclusive(&shared.ops);
    let mut errors = vec![];
    // The grid's tabs, and the other tabs of the accounts in it: switching tabs must leave those usable too.
    let grid = panels::grid_tabs(&lock(&shared.store).state);
    let off: Vec<(String, bool)> = lock(&shared.live)
        .panels
        .iter()
        // A grid panel that is hidden without being parked (just restored, opened below the fold, or a tab switched
        // away from) is parked too: the engine holds back the input of a hidden panel, so an agent or a mirrored
        // action would do nothing in it. Parking moves it, it never loads the page again.
        .filter(|(id, p)| p.ready && (p.visible || p.parked || grid.contains(*id)) && !places.contains_key(*id))
        .map(|(id, p)| (id.clone(), p.parked))
        .collect();
    for (id, parked) in off {
        // Grid tabs, and panels an agent holds or just used, stay running off screen (see `policy::off_screen`):
        // what Agent A puts on screen must not stop Agent B's work in another panel.
        if let policy::OffScreen::Park { .. } = policy::off_screen(grid.contains(&id), panels::agent_recent(&shared, &id)) {
            if !parked {
                panels::park(&app, &id)?;
            }
            continue;
        }
        if let Some(view) = panels::webview(&app, &id) {
            view.hide().map_err(engine)?;
        }
        if let Some(p) = lock(&shared.live).panels.get_mut(&id) {
            (p.visible, p.parked) = (false, false);
        }
    }
    // Read once per call, not per panel: it is an engine call too. A changed scale moves every panel again.
    #[cfg(windows)]
    let scale = tauri::Manager::get_window(&app, "main").map(|w| w.scale_factor()).transpose().map_err(engine)?.unwrap_or(1.0);
    #[cfg(not(windows))]
    let scale = 1.0; // unused: a phone panel is never cut
    // Shown panels that only move or change their cut: sent together after the loop, in one trip.
    #[cfg(windows)]
    let mut moves: Vec<(String, [f64; 5], engine::Move)> = vec![];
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
        // Scrolling sends every shown panel each frame, and every engine call waits for the UI thread: only what
        // changed is sent. While scrolling that is the position alone, and the cut of the panels at the edge.
        let bounds = [r.x, r.y, r.w.max(1.0), r.h.max(1.0), scale];
        let before = lock(&shared.live).panels.get(&id).filter(|p| p.visible).and_then(|p| p.bounds);
        let part = r.clip.filter(|c| c.iter().all(|v| v.is_finite()) && !(c[0] <= 0.5 && c[1] <= 0.5 && c[2] >= r.w - 0.5 && c[3] >= r.h - 0.5)).map(|c| {
            let px = |v: f64, max: f64| (v.clamp(0.0, max) * scale).round() as i32;
            [px(c[0], r.w), px(c[1], r.h), px(c[2], r.w), px(c[3], r.h)]
        });
        #[cfg(windows)]
        if let Some(b) = before.filter(|b| (b[2], b[3], b[4]) == (bounds[2], bounds[3], scale)) {
            let (host, clip) = lock(&shared.live).panels.get(&id).map_or((None, None), |p| (p.host, p.clip));
            if let Some(host) = host {
                if (b[0], b[1]) != (bounds[0], bounds[1]) || clip != part {
                    let at = |v: f64| (v * scale).round() as i32;
                    moves.push((id, bounds, engine::Move { host, x: at(bounds[0]), y: at(bounds[1]), part: (clip != part).then_some(part) }));
                }
                continue;
            }
        }
        // A panel scrolled partly above or left of the window has a negative origin; its window is cut below.
        if before.is_none_or(|b| (b[0], b[1], b[4]) != (bounds[0], bounds[1], scale)) {
            view.set_position(LogicalPosition::new(bounds[0], bounds[1])).map_err(engine)?;
        }
        if before.is_none_or(|b| (b[2], b[3], b[4]) != (bounds[2], bounds[3], scale)) {
            view.set_size(LogicalSize::new(bounds[2], bounds[3])).map_err(engine)?;
        }
        if lock(&shared.live).panels.get(&id).is_some_and(|p| p.clip != part) {
            engine::clip(&view, part)?;
            if let Some(p) = lock(&shared.live).panels.get_mut(&id) {
                p.clip = part;
            }
        }
        if before.is_none() {
            view.show().map_err(engine)?;
        }
        #[cfg(windows)]
        let host = match lock(&shared.live).panels.get(&id).and_then(|p| p.host) {
            Some(host) => Some(host),
            None => engine::host(&view).ok(), // without it this panel keeps moving the slow way
        };
        if let Some(p) = lock(&shared.live).panels.get_mut(&id) {
            (p.visible, p.parked, p.bounds, p.last_shown) = (true, false, Some(bounds), panels::now_ms());
            #[cfg(windows)]
            {
                p.host = host;
            }
        }
    }
    #[cfg(windows)]
    {
        let done: Vec<_> = moves.iter().map(|(id, bounds, m)| (id.clone(), *bounds, m.part)).collect();
        engine::move_all(&app, moves.into_iter().map(|(_, _, m)| m).collect())?;
        let mut live = lock(&shared.live);
        for (id, bounds, part) in done {
            if let Some(p) = live.panels.get_mut(&id) {
                p.bounds = Some(bounds);
                if let Some(part) = part {
                    p.clip = part;
                }
            }
        }
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors.join(" "))
    }
}

/// "Tidurkan tab tersembunyi": minutes, 0 for off. Read by the timer at its next round.
#[tauri::command]
pub async fn set_sleep_after(shared: State<'_, Shared>, minutes: u32) -> R<()> {
    if !policy::SLEEP_AFTER_CHOICES.contains(&minutes) {
        return Err("Pilihan waktu tidur tidak dikenal.".into());
    }
    settings::update(&shared.boot_dir, |s| s.sleep_after = Some(minutes)).map(|_| ())
}

/// Manual sleep. On failure the panel stays awake and the user is told.
#[tauri::command]
pub async fn sleep_panel(app: AppHandle, shared: State<'_, Shared>, id: String) -> R<()> {
    let _ops = panels::exclusive(&shared.ops);
    // Held until the panel is marked asleep, so no agent command can start in between.
    let _hold = shared.gate.reserve(&id).ok_or("Panel sedang dipakai agent. Tekan Stop dulu, tunggu sebentar, lalu tidurkan.")?;
    panels::sleep(&app, &id)
}

#[tauri::command]
pub async fn wake_panel(app: AppHandle, shared: State<'_, Shared>, id: String) -> R<()> {
    let _ops = panels::exclusive(&shared.ops);
    panels::wake(&app, &id)
}

/// Unload a panel to free memory. The shell warns first: session-only sign-ins are lost.
#[tauri::command]
pub async fn close_panel(app: AppHandle, shared: State<'_, Shared>, id: String) -> R<()> {
    let _ops = panels::exclusive(&shared.ops);
    // Off the saved grid before the webview goes, so the shell's next read cannot ask to place it again.
    lock(&shared.store).change(|s| {
        s.remove_from_view(&id);
        Ok(())
    })?;
    panels::close(&app, &id)
}

#[tauri::command]
pub async fn panel_action(app: AppHandle, shared: State<'_, Shared>, id: String, action: String) -> R<()> {
    let _ops = panels::exclusive(&shared.ops);
    panels::action(&app, &id, &action)?;
    sync::mirror_panel_action(&app, &id, &action);
    Ok(())
}

/// Still pictures of the visible panels, so a dialog can be drawn where the native panels were.
/// A panel that cannot be captured is left out; the shell then shows a placeholder.
#[tauri::command]
pub async fn snapshot_panels(app: AppHandle, shared: State<'_, Shared>) -> R<HashMap<String, String>> {
    let _ops = panels::exclusive(&shared.ops);
    let visible: Vec<String> = lock(&shared.live).panels.iter().filter(|(_, p)| p.visible && !p.asleep).map(|(id, _)| id.clone()).collect();
    Ok(visible
        .into_iter()
        .filter_map(|id| {
            let png = engine::capture_png(&panels::webview(&app, &id)?).ok()?;
            Some((id, format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(png))))
        })
        .collect())
}

/// Show a finished download in Explorer. Takes an id from the list, never a path, and never opens the file.
#[tauri::command]
pub async fn reveal_download(app: AppHandle, shared: State<'_, Shared>, id: u64) -> R<()> {
    let file = lock(&shared.store).state.downloads.iter().find(|d| d.id == id).map(|d| d.file.clone()).ok_or("Unduhan tidak ditemukan.")?;
    if !std::path::Path::new(&file).is_file() || file.contains('"') {
        return Err("File sudah tidak ada di lokasi itu.".into());
    }
    engine::reveal_file(&app, &file)
}

#[tauri::command]
pub async fn dismiss_notice(shared: State<'_, Shared>) -> R<()> {
    lock(&shared.live).notices.clear();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::session_id;

    #[test]
    fn a_short_or_non_ascii_profile_does_not_panic() {
        assert_eq!(session_id("0123456789abcdef"), "01234567");
        assert_eq!(session_id("abc"), "");
        assert_eq!(session_id(""), "");
        assert_eq!(session_id("aéééé"), "", "byte 8 is inside a character");
    }

    #[test]
    fn local_now_is_well_formed() {
        let now = super::local_now();
        assert_eq!(now.today.len(), 10);
        assert_eq!(&now.today[4..5], "-");
        assert!(now.weekday <= 6);
        assert!(now.minute < 24 * 60);
    }
}
