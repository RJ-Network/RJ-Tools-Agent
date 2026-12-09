//! The built-in agent: the Obrolan agent in the shell and the Tugas queue. It goes through the same gate as an
//! outside agent (`Source::InApp`), so Stop semua, the site rules and the agent log hold for it too.

use crate::panels::{self, lock, Shared};
use crate::{agent, llm_http, settings};
use rj_core::agent_llm::{self, End, Note, AGENT};
use rj_core::protocol::Source;
use serde::Serialize;
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::Duration;
use tauri::{AppHandle, Manager};

const MAX_LINES: usize = 200;
const MAX_PROMPT: usize = 8000;
/// Characters of past chat sent again with each prompt: each one is paid for, and the model's context is finite.
const HISTORY_BUDGET: usize = 200_000;

#[derive(Default)]
pub struct Builtin {
    pub running: AtomicBool,
    stop: AtomicBool,
    pub chat: Mutex<Vec<ChatLine>>,
    history: Mutex<Vec<Value>>,
    /// The title of the task being worked on; `None` in a chat.
    pub task: Mutex<Option<String>>,
}

#[derive(Serialize, Clone)]
pub struct ChatLine {
    /// "user", "agent", "step" or "end".
    pub kind: &'static str,
    pub text: String,
}

fn push(chat: &mut Vec<ChatLine>, kind: &'static str, text: String) {
    chat.push(ChatLine { kind, text });
    if chat.len() > MAX_LINES {
        chat.drain(..chat.len() - MAX_LINES);
    }
}

/// Never the arguments: `type` may carry a password.
fn step_line(tool: &str, panel: Option<&str>) -> String {
    panel.map_or_else(|| tool.to_string(), |panel| format!("{tool} · {panel}"))
}

fn end_to_finish(end: &End) -> (bool, String) {
    match end {
        End::Done(text) => (true, text.clone()),
        End::Steps => (false, "Batas langkah tercapai.".into()),
        End::Stopped => (false, "Dihentikan.".into()),
        End::NeedsUser(message) => (false, format!("Perlu Anda: {message}")),
        End::Failed(message) => (false, message.clone()),
    }
}

/// One run of the model, its notes shown in the chat as they come. The caller holds `running`.
fn run(app: &AppHandle, config: &agent_llm::Config, history: &mut Vec<Value>, prompt: &str) -> End {
    let shared = app.state::<Shared>();
    let builtin = &shared.builtin;
    builtin.stop.store(false, Ordering::SeqCst);
    let ask = |request: &Value| Ok(agent::serve_line(app, &Source::InApp, &request.to_string()));
    let cancelled = || builtin.stop.load(Ordering::SeqCst) || shared.gate.all_stopped();
    let mut note = |note: Note| {
        let (kind, text) = match note {
            Note::Agent(text) => ("agent", text),
            Note::Step { tool, panel, .. } => ("step", step_line(&tool, panel.as_deref())),
        };
        push(&mut lock(&builtin.chat), kind, text);
        panels::changed(app);
    };
    let post = |url: &str, headers: &[(&str, String)], body: &Value| agent_llm::post_until(llm_http::post, &cancelled, url, headers, body);
    let end = agent_llm::run(config, &post, &ask, history, prompt, &cancelled, &mut note);
    let (ok, text) = end_to_finish(&end);
    let mut chat = lock(&builtin.chat);
    match ok {
        true if !text.is_empty() => push(&mut chat, "agent", text),
        true => {}
        false => push(&mut chat, "end", text),
    }
    end
}

/// Holds `running` for as long as it lives, so a panic in a run cannot leave the agent busy forever.
struct Busy<'a>(&'a AtomicBool);

impl Drop for Busy<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

fn claim(builtin: &Builtin) -> Option<Busy<'_>> {
    builtin.running.compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst).ok().map(|_| Busy(&builtin.running))
}

#[tauri::command]
pub async fn chat_send(app: AppHandle, text: String) -> Result<(), String> {
    let text = text.trim().to_string();
    if text.is_empty() || text.chars().count() > MAX_PROMPT {
        return Err(format!("Tulis perintah, paling banyak {MAX_PROMPT} karakter."));
    }
    let shared = app.state::<Shared>();
    if shared.gate.all_stopped() {
        return Err("Semua agent dihentikan. Tekan Lanjutkan semua.".into());
    }
    let config = settings::agent_config(&shared.boot_dir)?;
    let busy = claim(&shared.builtin).ok_or("Agent bawaan sedang bekerja.")?;
    std::mem::forget(busy); // handed to the thread below
    push(&mut lock(&shared.builtin.chat), "user", text.clone());
    panels::changed(&app);
    std::thread::spawn(move || {
        let shared = app.state::<Shared>();
        let _busy = Busy(&shared.builtin.running);
        let mut history = std::mem::take(&mut *lock(&shared.builtin.history));
        agent_llm::trim_history(&mut history, HISTORY_BUDGET);
        run(&app, &config, &mut history, &text);
        *lock(&shared.builtin.history) = history;
        drop(_busy);
        panels::changed(&app);
    });
    Ok(())
}

#[tauri::command]
pub async fn chat_stop(app: AppHandle) -> Result<(), String> {
    app.state::<Shared>().builtin.stop.store(true, Ordering::SeqCst);
    Ok(())
}

#[tauri::command]
pub async fn chat_clear(app: AppHandle) -> Result<(), String> {
    let shared = app.state::<Shared>();
    let _busy = claim(&shared.builtin).ok_or("Agent bawaan sedang bekerja.")?;
    lock(&shared.builtin.chat).clear();
    lock(&shared.builtin.history).clear();
    panels::changed(&app);
    Ok(())
}

fn call(app: &AppHandle, tool: &str, args: Value) -> Value {
    agent::serve_line(app, &Source::InApp, &json!({ "agent": AGENT, "tool": tool, "args": args }).to_string())
}

/// Every 5 seconds: when the agent is set up, free and allowed to work, take the next queued task and do it.
pub fn watch_tasks(app: AppHandle) {
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_secs(5));
        let shared = app.state::<Shared>();
        let queued = lock(&shared.store).state.tasks.iter().any(|t| t.status == "antre");
        if !queued || shared.gate.all_stopped() || shared.builtin.running.load(Ordering::SeqCst) {
            continue;
        }
        let Ok(config) = settings::agent_config(&shared.boot_dir) else { continue };
        let Some(_busy) = claim(&shared.builtin) else { continue };
        let task = call(&app, "take_task", json!({}))["ok"]["task"].clone();
        let (Some(id), Some(title)) = (task["id"].as_str(), task["title"].as_str()) else { continue };
        let prompt = match task["account"].as_str() {
            Some(account) => format!("Tugas dari antrean Tugas: {title} Akun: {account}"),
            None => format!("Tugas dari antrean Tugas: {title}"),
        };
        *lock(&shared.builtin.task) = Some(title.to_string());
        push(&mut lock(&shared.builtin.chat), "step", format!("take_task · {title}"));
        panels::changed(&app);
        let end = run(&app, &config, &mut Vec::new(), &prompt);
        let (ok, result) = end_to_finish(&end);
        let result: String = result.chars().take(4000).collect();
        // Straight into the store: the gate refuses every command after Stop semua, and the task must not stay
        // "dikerjakan" for ever. The app owns this agent, so no other agent's task can be touched here.
        let finished = lock(&shared.store).change(|s| s.finish_task(id, AGENT, ok, &result, agent::now()));
        if let Err(error) = finished {
            push(&mut lock(&shared.builtin.chat), "end", error);
        }
        *lock(&shared.builtin.task) = None;
        drop(_busy);
        panels::changed(&app);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn end_to_finish_follows_the_table() {
        assert_eq!(end_to_finish(&End::Done("ok".into())), (true, "ok".into()));
        assert_eq!(end_to_finish(&End::Steps), (false, "Batas langkah tercapai.".into()));
        assert_eq!(end_to_finish(&End::Stopped), (false, "Dihentikan.".into()));
        assert_eq!(end_to_finish(&End::NeedsUser("isi captcha".into())), (false, "Perlu Anda: isi captcha".into()));
        assert_eq!(end_to_finish(&End::Failed("galat".into())), (false, "galat".into()));
    }

    #[test]
    fn step_line_has_no_args() {
        assert_eq!(step_line("type", Some("a1")), "type · a1");
        assert_eq!(step_line("list_panels", None), "list_panels");
    }

    #[test]
    fn chat_keeps_last_200() {
        let mut chat = Vec::new();
        for i in 0..250 {
            push(&mut chat, "user", i.to_string());
        }
        assert_eq!((chat.len(), chat[0].text.as_str(), chat[199].text.as_str()), (200, "50", "249"));
    }

    #[test]
    fn only_one_run_at_a_time_and_busy_frees_itself() {
        let builtin = Builtin::default();
        let first = claim(&builtin).unwrap();
        assert!(claim(&builtin).is_none());
        drop(first);
        assert!(claim(&builtin).is_some());
    }
}
