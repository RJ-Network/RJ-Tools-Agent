//! The workflow runner: runs a saved graph in each chosen panel, one account after another. The order and
//! the values between nodes come from `rj_core::workflow`; this file does what touches a panel. Every page
//! action goes through the gate as agent `workflow`, which holds the panel for the whole chain (`Gate::lease`)
//! so no other agent steps in halfway, and the agent log shows each node. The gate knows the run by its lease
//! id, not by the name: an outside agent may call itself "workflow" too.

use crate::panels::{self, lock, Shared};
use crate::{agent, llm_http, secret, settings, sync};
use rj_core::agent_llm::{self, End};
use rj_core::store;
use rj_core::workflow::plan::{self, Plan, Step};
use rj_core::workflow::run::{self, Failure, Log};
use rj_core::workflow::{catalog, validate, Node, Workflow};
use serde_json::{json, Map, Value};
use std::collections::BTreeSet;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};
use tauri::AppHandle;

/// The gate's name for what a workflow does: the agent log and the panel badge show it.
pub const AGENT: &str = "workflow";

/// Bumped by Stop: every run started before it ends before its next node.
static STOP: AtomicU64 = AtomicU64::new(0);

/// Stop every workflow run before its next node, and the recording one may be playing now.
pub fn stop(app: &AppHandle) {
    STOP.fetch_add(1, Ordering::SeqCst);
    sync::play_stop(app);
}

/// What one account's run needs at hand.
struct Ctx<'a> {
    app: &'a AppHandle,
    shared: &'a Shared,
    task: &'a str,
    w: &'a Workflow,
    plan: &'a Plan,
    account: &'a str,
    /// The account's place in the run: a Bahan kumpulan gives it that line.
    index: usize,
    generation: u64,
    /// The id of the lease on the panel (0 until `run_account` takes it).
    lease: u64,
}

/// The task was deleted from Tugas: its run ends, with nothing more to save or report per node.
fn deleted(shared: &Shared, task: &str) -> bool {
    lock(&shared.store).state.tasks.iter().all(|t| t.id != task)
}

impl Ctx<'_> {
    fn cancelled(&self) -> bool {
        STOP.load(Ordering::SeqCst) != self.generation || lock(&self.shared.store).state.account(self.account).is_ok_and(|a| self.shared.gate.is_stopped(&a.id)) || deleted(self.shared, self.task)
    }

    /// Sleep in short slices, so Stop ends a long wait at once.
    fn pause(&self, total: Duration) -> Result<(), String> {
        let end = Instant::now() + total;
        while Instant::now() < end {
            if self.cancelled() {
                return Err("Dihentikan.".into());
            }
            std::thread::sleep(Duration::from_millis(200).min(end.saturating_duration_since(Instant::now())));
        }
        Ok(())
    }

    /// One page command through the gate. A refusal (Stop, CAPTCHA, closed panel) comes back as its message.
    fn gate(&self, tool: &str, args: Value) -> Result<Value, String> {
        let reply = agent::call_held(self.app, AGENT, self.lease, tool, Some(self.account), &args);
        match reply.get("ok") {
            Some(ok) => Ok(ok.clone()),
            None => Err(reply["message"].as_str().unwrap_or("Perintah ditolak.").to_string()),
        }
    }

    fn save(&self, log: &Log) {
        let saved = lock(&self.shared.store).change(|s| s.set_progress(self.task, self.account, log.clone()));
        if let Err(err) = saved {
            if !deleted(self.shared, self.task) {
                panels::notice(self.app, format!("Catatan jalan workflow tidak tersimpan: {err}"));
            }
        }
        panels::changed(self.app);
    }
}

/// A node's setting, or the catalog's default when the user left it.
fn setting(node: &Node, name: &str) -> Value {
    node.config.get(name).filter(|v| !v.is_null()).cloned().unwrap_or_else(|| {
        catalog::def(&node.kind).and_then(|d| d.fields.into_iter().find(|f| f.name == name)).map_or(Value::Null, |f| f.default)
    })
}

fn text(inputs: &Map<String, Value>, port: &str) -> Option<String> {
    inputs.get(port).and_then(Value::as_str).map(str::to_string).filter(|t| !t.trim().is_empty())
}

fn label(node: &Node) -> &'static str {
    catalog::def(&node.kind).map_or("Node", |d| d.label)
}

/// Run a workflow task: each account in turn, each resuming from its own log. One account failing does not
/// stop the others; the task fails if any did, naming each.
pub fn run_task(app: &AppHandle, shared: &Shared, task: &store::Task) -> Result<String, String> {
    let run = task.run.as_ref().ok_or_else(store::missing_task)?;
    let w = {
        let store = lock(&shared.store);
        let w = store.state.workflow(&run.target)?.clone();
        // The graph may have been edited since the task was made.
        validate::ready(&w, &store.state)?;
        w
    };
    let plan = plan::plan(&w);
    let generation = STOP.load(Ordering::SeqCst);
    let progress = task.progress.clone().unwrap_or_default();
    let mut failures = vec![];
    for (index, account) in run.accounts.iter().enumerate() {
        let mut log = progress.accounts.get(account).cloned().unwrap_or_default();
        if log.finished {
            continue;
        }
        let name = lock(&shared.store).state.account(account).map(|a| a.label.clone()).unwrap_or_else(|_| "akun terhapus".into());
        let ctx = Ctx { app, shared, task: &task.id, w: &w, plan: &plan, account, index, generation, lease: 0 };
        match run_account(ctx, &mut log) {
            Ok(()) => panels::notice(app, format!("Workflow \"{}\" selesai di \"{name}\".", w.name)),
            // Once for the whole run, not per account or node.
            Err(_) if deleted(shared, &task.id) => {
                panels::notice(app, format!("Tugas workflow \"{}\" dihapus; jalannya dihentikan.", w.name));
                return Err("Tugas dihapus.".into());
            }
            Err(why) => {
                panels::notice(app, format!("Workflow \"{}\" berhenti di \"{name}\": {why}", w.name));
                failures.push(format!("{name}: {why}"));
            }
        }
    }
    let total = run.accounts.len();
    match failures.is_empty() {
        true => Ok(format!("Selesai di {total} akun.")),
        false => Err(format!("Selesai di {} dari {total} akun. {}", total - failures.len(), failures.join(" "))),
    }
}

fn run_account(ctx: Ctx, log: &mut Log) -> Result<(), String> {
    let lease = ctx.shared.gate.lease(ctx.account, AGENT).ok_or("Panel sedang dipakai agent lain; coba lagi.")?;
    let ctx = &Ctx { lease: lease.id(), ..ctx };
    let mut done: BTreeSet<Step> = log.done.iter().cloned().collect();
    log.failed = None;
    while let Some(step) = plan::next(ctx.plan, &done, log.items) {
        if ctx.cancelled() {
            log.current = None;
            ctx.save(log);
            return Err("Dihentikan.".into());
        }
        let node = ctx.w.nodes.iter().find(|n| n.id == step.0).ok_or("Node hilang dari workflow.")?;
        // Items after the first wait a moment, so a site is not flooded with one request per item.
        if let (Some(item), Some(each)) = (step.1, ctx.plan.each.as_ref()) {
            if item > 0 && each.body.first() == Some(&step.0) {
                let gap = ctx.w.nodes.iter().find(|n| n.id == each.node).map_or(Value::Null, |n| setting(n, "jeda"));
                ctx.pause(Duration::from_secs(gap.as_u64().unwrap_or(0)))?;
            }
        }
        log.current = Some(step.0.clone());
        ctx.save(log);
        let inputs = run::inputs(ctx.w, ctx.plan, &node.id, step.1, log);
        match with_retry(ctx, node, &inputs) {
            Ok(outputs) => {
                if node.kind == "tiap_butir" {
                    log.items = outputs.get("butir").and_then(Value::as_array).map(Vec::len);
                }
                log.outputs.insert(run::key(&step), outputs);
                log.done.push(step.clone());
                done.insert(step);
            }
            Err(message) => {
                let item = step.1.map(|i| format!(" (butir {})", i + 1)).unwrap_or_default();
                log.current = None;
                log.failed = Some(Failure { node: step.0.clone(), item: step.1, message: message.clone() });
                ctx.save(log);
                return Err(format!("node {}{item}: {message}", label(node)));
            }
        }
    }
    log.current = None;
    log.finished = true;
    ctx.save(log);
    Ok(())
}

/// Action nodes may be tried again (`coba_lagi` times, `jeda_coba` seconds apart); others run once.
fn with_retry(ctx: &Ctx, node: &Node, inputs: &Map<String, Value>) -> Result<Map<String, Value>, String> {
    let tries = setting(node, "coba_lagi").as_u64().unwrap_or(0);
    let mut attempt = 0;
    loop {
        match run_node(ctx, node, inputs) {
            Err(why) if attempt < tries && !ctx.cancelled() => {
                attempt += 1;
                panels::notice(ctx.app, format!("{} gagal ({why}); coba lagi {attempt} dari {tries}.", label(node)));
                ctx.pause(Duration::from_secs(setting(node, "jeda_coba").as_u64().unwrap_or(5)))?;
            }
            outcome => return outcome,
        }
    }
}

fn out(pairs: &[(&str, Value)]) -> Map<String, Value> {
    pairs.iter().map(|(k, v)| (k.to_string(), v.clone())).collect()
}

fn run_node(ctx: &Ctx, node: &Node, inputs: &Map<String, Value>) -> Result<Map<String, Value>, String> {
    let panel = || ("panel", json!(ctx.account));
    match node.kind.as_str() {
        "akun" => Ok(out(&[panel()])),
        "bahan" => {
            let id = setting(node, "bahan");
            let store = lock(&ctx.shared.store);
            let m = store.state.material(id.as_str().unwrap_or(""))?;
            if m.kind == "file" {
                return Ok(out(&[("file", json!(m.value))]));
            }
            let text = m.text_for(ctx.index).ok_or("Bahan ini kosong.")?;
            Ok(out(&[("teks", json!(text))]))
        }
        "gabung" => Ok(out(&[("teks", json!(run::fill(setting(node, "templat").as_str().unwrap_or(""), inputs)))])),
        "tiap_butir" => Ok(out(&[("butir", inputs.get("daftar").cloned().unwrap_or_else(|| json!([])))])),
        "teks_ai" => {
            let config = settings::agent_config(&ctx.shared.boot_dir)?;
            let prompt = [text(inputs, "instruksi"), text(inputs, "teks")].into_iter().flatten().collect::<Vec<_>>().join("\n\n");
            let list = setting(node, "mode") == "daftar";
            let system = if list {
                "Tulis hanya daftar yang diminta: satu butir per baris, tanpa judul, nomor, atau penjelasan."
            } else {
                "Tulis hanya teks yang diminta, tanpa pembuka atau penjelasan."
            };
            let post = |url: &str, headers: &[(&str, String)], body: &Value| agent_llm::post_until(llm_http::post, &|| ctx.cancelled(), url, headers, body);
            let answer = agent_llm::complete(&config, &post, system, &prompt)?;
            if !list {
                return Ok(out(&[("teks", json!(answer))]));
            }
            let items = run::split_list(&answer);
            if items.is_empty() {
                return Err("Model tidak memberi satu butir pun.".into());
            }
            Ok(out(&[("teks", json!(answer)), ("daftar", json!(items))]))
        }
        "tunggu" => {
            ctx.pause(Duration::from_secs(setting(node, "detik").as_u64().unwrap_or(5)))?;
            Ok(out(&[panel()]))
        }
        "unggah" => {
            let file = text(inputs, "file").ok_or("Tidak ada file yang masuk ke node ini.")?;
            let element = run::pick_file_input(&ctx.gate("snapshot", json!({}))?)?;
            ctx.gate("upload_file", json!({ "element": element, "path": file }))?;
            Ok(out(&[panel()]))
        }
        "unduh" => {
            let element = run::pick_download(&ctx.gate("snapshot", json!({}))?)?;
            let got = ctx.gate("download", json!({ "element": element }))?;
            Ok(out(&[panel(), ("file", got["file"].clone())]))
        }
        "tunggu_hasil" => {
            wait_for_result(ctx, node)?;
            Ok(out(&[panel()]))
        }
        "rekaman" => {
            play(ctx, node, inputs)?;
            Ok(out(&[panel()]))
        }
        "agent" => Ok(out(&[panel(), ("jawaban", json!(ask_agent(ctx, inputs)?))])),
        other => Err(format!("Jenis node \"{other}\" belum bisa dijalankan.")),
    }
}

/// Tunggu hasil: until the text shows on the page, or until the page has more media than when the node
/// started (a generated image or video arrived). Polls in short calls so Stop is never kept waiting.
fn wait_for_result(ctx: &Ctx, node: &Node) -> Result<(), String> {
    let deadline = Instant::now() + Duration::from_secs(setting(node, "batas").as_u64().unwrap_or(300));
    let left = || deadline.saturating_duration_since(Instant::now());
    if setting(node, "tunggu") == "teks" {
        let wanted = setting(node, "teks").as_str().unwrap_or("").to_string();
        while !left().is_zero() {
            let ms = left().min(Duration::from_secs(5)).as_millis().max(1) as u64;
            if ctx.gate("wait_for", json!({ "text": wanted, "timeout_ms": ms }))?["found"] == json!(true) {
                return Ok(());
            }
            if ctx.cancelled() {
                return Err("Dihentikan.".into());
            }
        }
        return Err(format!("Teks \"{wanted}\" tidak muncul sampai batas waktu."));
    }
    let count = || ctx.gate("media_info", json!({})).map(|v| v["total"].as_u64().map_or_else(|| v["media"].as_array().map_or(0, Vec::len), |n| n as usize));
    let before = count()?;
    while !left().is_zero() {
        ctx.pause(left().min(Duration::from_secs(2)))?;
        if count()? > before {
            return Ok(());
        }
    }
    Err("Media baru tidak muncul sampai batas waktu.".into())
}

/// Skrip rekaman: the recording's steps with wired texts in place of its Bahan, played in the held panel.
fn play(ctx: &Ctx, node: &Node, inputs: &Map<String, Value>) -> Result<(), String> {
    let (recording, materials) = {
        let store = lock(&ctx.shared.store);
        (store.state.recording(setting(node, "rekaman").as_str().unwrap_or(""))?.clone(), store.state.materials.clone())
    };
    let mut steps: Vec<Value> = serde_json::from_str(&secret::unprotect(&recording.steps)?).map_err(|e| e.to_string())?;
    let texts = [text(inputs, "teks1"), text(inputs, "teks2"), text(inputs, "teks3")];
    let missing = std::cell::Cell::new(false);
    run::substitute(&mut steps, &recording.materials, &texts, |m| {
        let found = materials.iter().find(|x| x.id == m).and_then(|x| x.text_for(ctx.index));
        missing.set(missing.get() || found.is_none());
        found
    });
    if missing.get() {
        return Err("Bahan untuk salah satu langkah sudah tidak ada atau kosong.".into());
    }
    sync::play_held(ctx.app, ctx.account, &steps, &|| ctx.cancelled()).map_err(|(at, why)| format!("rekaman berhenti di langkah {at} dari {}: {why}.", steps.len()))
}

/// Agent: the built-in agent's model works the instruction in this panel only, with page commands only.
/// It keeps its own conversation, so a node never sees the chat's history or the other way round.
fn ask_agent(ctx: &Ctx, inputs: &Map<String, Value>) -> Result<String, String> {
    let config = settings::agent_config(&ctx.shared.boot_dir)?;
    let mut prompt = format!(
        "Kerjakan hanya di panel \"{}\" dengan perintah halaman (snapshot, click, type, press, navigate, upload_file, wait_for, media_info, download).\n\n{}",
        ctx.account,
        text(inputs, "instruksi").ok_or("Instruksi untuk agent kosong.")?
    );
    if let Some(file) = text(inputs, "file") {
        prompt.push_str(&format!("\n\nFile untuk upload_file: {file}"));
    }
    if let Some(extra) = text(inputs, "teks") {
        prompt.push_str(&format!("\n\n{extra}"));
    }
    let ask = |request: &Value| {
        let tool = request["tool"].as_str().unwrap_or("");
        let panel = request["panel"].as_str().unwrap_or(ctx.account);
        if let Err(message) = rj_core::workflow::run::agent_may(tool, panel, &request["args"], ctx.account, text(inputs, "file").as_deref()) {
            return Ok(json!({ "denied": "tidak_diizinkan", "message": message }));
        }
        Ok(agent::call_held(ctx.app, AGENT, ctx.lease, tool, Some(ctx.account), &request["args"]))
    };
    let post = |url: &str, headers: &[(&str, String)], body: &Value| agent_llm::post_until(llm_http::post, &|| ctx.cancelled(), url, headers, body);
    let mut history = vec![];
    match agent_llm::run(&config, &post, &ask, &mut history, &prompt, &|| ctx.cancelled(), &mut |_| {}) {
        End::Done(answer) => Ok(answer),
        End::Steps => Err("Batas langkah agent tercapai.".into()),
        End::Stopped => Err("Dihentikan.".into()),
        End::NeedsUser(message) => Err(format!("Perlu Anda: {message}")),
        End::Failed(message) => Err(message),
    }
}
