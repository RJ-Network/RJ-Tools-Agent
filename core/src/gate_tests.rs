//! Gate rules against a fake application: no engine, no MCP.

use super::*;
use crate::protocol::{self, Source};
use crate::sites;
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::time::Duration;

type During = Box<dyn Fn(&Fake)>;

struct Fake {
    data: RefCell<State>,
    sites: Vec<Site>,
    log: RefCell<Vec<Entry>>,
    log_broken: Cell<bool>,
    presence: Cell<Presence>,
    woken: Cell<u32>,
    url: RefCell<String>,
    needs_user: Cell<bool>,
    ran: RefCell<Vec<Action>>,
    managed: RefCell<Vec<(Option<String>, Manage)>>,
    /// Set by a test that looks at what the UI would read at each repaint.
    watch: RefCell<Option<(std::sync::Arc<Gate>, String)>>,
    repaints: RefCell<Vec<Option<String>>>,
    /// What happens while a command runs.
    during: RefCell<Option<During>>,
    root: PathBuf,
    /// The app's own download folder.
    default_dir: RefCell<String>,
    /// Stand-ins for the two Windows Startup folders. The real ones are never named or touched by a test.
    startup: RefCell<Option<Vec<PathBuf>>>,
}

const LOCAL: &str = r#"{"id":"lokal","name":"L","startUrl":"http://127.0.0.1:8791/app.html","allowedDomains":["127.0.0.1"],"loginDomains":["login.test"],"terms":{"url":null,"checkedOn":"2026-11-30","manual":"allowed","agent":"allowed"},"agentMax":"act","uploadFolders":[]}"#;
const GENERIC: &str = r#"{"id":"generic","name":"G","startUrl":null,"allowedDomains":[],"loginDomains":[],"terms":{"url":null,"checkedOn":null,"manual":"unchecked","agent":"unchecked"},"agentMax":"none","uploadFolders":[]}"#;

impl Host for Fake {
    fn data(&self) -> State {
        self.data.borrow().clone()
    }
    fn sites(&self) -> &[Site] {
        &self.sites
    }
    fn download_dir(&self) -> String {
        self.default_dir.borrow().clone()
    }
    fn startup_folders(&self) -> Option<Vec<PathBuf>> {
        self.startup.borrow().clone()
    }
    fn log(&self, entry: Entry) -> Result<(), String> {
        if self.log_broken.get() {
            return Err("disk penuh".into());
        }
        self.log.borrow_mut().push(entry);
        Ok(())
    }
    fn now(&self) -> u64 {
        7
    }
    fn presence(&self, _: &str) -> Presence {
        self.presence.get()
    }
    fn wake(&self, _: &str) -> Result<(), Denial> {
        self.woken.set(self.woken.get() + 1);
        self.presence.set(Presence::Open);
        Ok(())
    }
    fn page(&self, _: &str) -> Result<Page, Denial> {
        Ok(Page { url: self.url.borrow().clone(), needs_user: self.needs_user.get() })
    }
    fn run(&self, _: &str, action: &Action, _: &dyn Fn() -> bool) -> Result<Value, Denial> {
        self.ran.borrow_mut().push(action.clone());
        if let Some(during) = self.during.borrow().as_ref() {
            during(self);
        }
        Ok(json!({ "text": "ISI-HALAMAN" }))
    }
    fn manage(&self, account: Option<&str>, command: &Manage) -> Result<Value, Denial> {
        self.managed.borrow_mut().push((account.map(str::to_string), command.clone()));
        if let Some(during) = self.during.borrow().as_ref() {
            during(self);
        }
        Ok(json!({ "done": true }))
    }
    fn changed(&self) {
        if let Some((gate, account)) = self.watch.borrow().as_ref() {
            self.repaints.borrow_mut().push(gate.status(account, account).agent);
        }
    }
}

/// Account A on the local module, B on the generic one (any site).
fn fake(name: &str) -> (Fake, Gate, [String; 2]) {
    let root = std::env::temp_dir().join(format!("rj-core-gate-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("mana/saja")).unwrap();
    std::fs::write(root.join("mana/saja/a.txt"), "x").unwrap();
    let sites = sites::load(&[LOCAL, GENERIC]).unwrap();
    let mut data = State::default();
    let ids = [("lokal", "A", ""), ("generic", "B", "https://d.com")]
        .map(|(site, label, address)| data.add_account(sites.iter().find(|s| s.id == site).unwrap(), label, address, "").unwrap());
    let fake = Fake {
        data: RefCell::new(data),
        sites,
        log: RefCell::default(),
        log_broken: Cell::new(false),
        presence: Cell::new(Presence::Open),
        woken: Cell::new(0),
        url: RefCell::new("http://127.0.0.1:8791/app.html?token=RAHASIA".into()),
        needs_user: Cell::new(false),
        ran: RefCell::default(),
        managed: RefCell::default(),
        watch: RefCell::default(),
        repaints: RefCell::default(),
        during: RefCell::default(),
        default_dir: RefCell::new(root.join("unduhan").to_string_lossy().into_owned()),
        startup: RefCell::new(Some(vec![root.join("user/Start Menu/Programs/Startup"), root.join("semua/Programs/Startup")])),
        root,
    };
    (fake, Gate::default(), ids)
}

impl Fake {
    fn dir(&self, name: &str) -> String {
        self.root.join(name).to_string_lossy().into_owned()
    }
}

/// The reason code, or "ok".
fn code(result: Result<Value, Denial>) -> &'static str {
    result.map_or_else(|d| d.reason.code(), |_| "ok")
}

const PAGE_TOOLS: [&str; 10] = ["snapshot", "screenshot", "wait_for", "media_info", "click", "type", "press", "navigate", "upload_file", "download"];
const APP_TOOLS: [&str; 16] = [
    "add_account", "open_tab", "close_tab", "set_view", "sleep_panel", "wake_panel", "close_panel", "panel_action",
    "add_category", "rename_category", "delete_category", "set_category", "take_task", "finish_task", "list_materials", "get_material",
];

#[test]
fn task_commands_act_for_the_caller_and_stop_holds_them() {
    let (fake, gate, _) = fake("tasks");
    let call = |agent: &str, tool: &str, args: Value| code(gate.call(&fake, agent, tool, None, &args));
    assert_eq!(call("satu", "take_task", json!({ "agent": "orang-lain" })), "ok");
    assert_eq!(call("satu", "finish_task", json!({ "task": "t1", "ok": true, "result": "beres", "agent": "orang-lain" })), "ok");
    for args in [json!({ "task": "t1" }), json!({ "ok": true }), json!({ "task": "t1", "ok": "ya" }), json!({ "task": "t1", "ok": true, "result": "x".repeat(4001) })] {
        assert_eq!(call("satu", "finish_task", args.clone()), "argumen_salah", "{args}");
    }
    let commands: Vec<Manage> = fake.managed.borrow().iter().map(|(_, c)| c.clone()).collect();
    assert_eq!(commands, [
        Manage::TakeTask { agent: "satu".into() },
        Manage::FinishTask { task: "t1".into(), ok: true, result: "beres".into(), agent: "satu".into() },
    ]);
    gate.stop_all();
    assert_eq!(call("satu", "take_task", json!({})), "dihentikan");
}

#[test]
fn category_commands_are_validated_and_listed() {
    let (fake, gate, [a, b]) = fake("categories");
    let id = fake.data.borrow_mut().add_category("Kerja").unwrap();
    fake.data.borrow_mut().set_account_category(&a, Some(&id)).unwrap();
    let call = |tool: &str, panel: Option<&str>, args: Value| code(gate.call(&fake, "satu", tool, panel, &args));
    assert_eq!(call("add_category", None, json!({ "name": "Baru" })), "ok");
    assert_eq!(call("rename_category", None, json!({ "category": id, "name": "Lain" })), "ok");
    assert_eq!(call("set_category", Some(&b), json!({ "category": id })), "ok");
    assert_eq!(call("set_category", Some(&b), json!({})), "ok", "no category: take it out");
    assert_eq!(call("delete_category", None, json!({ "category": id })), "ok");
    assert_eq!(call("set_category", None, json!({ "category": id })), "panel_tak_dikenal");
    for (tool, args) in [
        ("add_category", json!({})), ("add_category", json!({ "name": "x".repeat(41) })), ("rename_category", json!({ "name": "x" })),
        ("delete_category", json!({})), ("set_category", json!({ "category": 7 })),
    ] {
        assert_eq!(call(tool, Some(&a), args.clone()), "argumen_salah", "{tool} {args}");
    }
    let commands: Vec<Manage> = fake.managed.borrow().iter().map(|(_, c)| c.clone()).collect();
    assert_eq!(commands, [
        Manage::AddCategory { name: "Baru".into() },
        Manage::RenameCategory { category: id.clone(), name: "Lain".into() },
        Manage::SetCategory { category: Some(id.clone()) },
        Manage::SetCategory { category: None },
        Manage::DeleteCategory { category: id.clone() },
    ]);
    // A stopped account cannot be moved.
    gate.stop(&b);
    assert_eq!(call("set_category", Some(&b), json!({})), "dihentikan");
    let listed = gate.call(&fake, "satu", "list_panels", None, &json!({})).unwrap();
    assert_eq!(listed["categories"], json!([{ "id": id, "name": "Kerja" }]));
    assert_eq!((&listed["panels"][0]["category"], &listed["panels"][1]["category"]), (&json!(id), &Value::Null));
}

fn args_for(fake: &Fake, tool: &str) -> Value {
    match tool {
        "wait_for" => json!({ "text": "x" }),
        "click" | "download" => json!({ "element": "e1" }),
        "type" => json!({ "element": "e1", "text": "KETIKAN-RAHASIA" }),
        "press" => json!({ "key": "Enter" }),
        "navigate" => json!({ "url": "https://situs-lain.example/lain.html?kode=RAHASIA" }),
        "upload_file" => json!({ "element": "e1", "path": fake.dir("mana/saja/a.txt") }),
        "add_account" => json!({ "label": "Baru", "site": fake.data.borrow().modules[0].id }),
        "open_tab" => {
            let data = fake.data.borrow();
            json!({ "account": data.accounts[0].id, "site": data.modules[0].id })
        }
        "set_view" => json!({ "preset": "1", "panels": [] }),
        "add_category" => json!({ "name": "Baru" }),
        "rename_category" => json!({ "category": "c1", "name": "Lain" }),
        "delete_category" => json!({ "category": "c1" }),
        "panel_action" => json!({ "action": "reload" }),
        "finish_task" => json!({ "task": "t1", "ok": true }),
        "get_material" => json!({ "material": "b1" }),
        _ => json!({}),
    }
}

#[test]
fn every_tool_is_covered_by_these_lists() {
    let mut all = vec!["list_panels"];
    all.extend(PAGE_TOOLS);
    all.extend(APP_TOOLS);
    assert_eq!(all, TOOLS);
}

#[cfg(windows)] // Windows paths and drives: nothing to check on another system
#[test]
fn any_caller_controls_every_account_and_the_app_without_registration_or_grant() {
    let (fake, gate, [a, b]) = fake("open");
    let gate = gate.keep(Duration::ZERO); // the agents here take turns on purpose
    for agent in ["siapa-saja", "lain"] {
        for account in [&a, &b] {
            for tool in PAGE_TOOLS.iter().chain(&APP_TOOLS) {
                assert_eq!(code(gate.call(&fake, agent, tool, Some(account), &args_for(&fake, tool))), "ok", "{agent} {tool}");
            }
        }
    }
    let listed = gate.call(&fake, "siapa-saja", "list_panels", None, &json!({})).unwrap();
    let ids: Vec<&str> = listed["panels"].as_array().unwrap().iter().map(|p| p["panel"].as_str().unwrap()).collect();
    assert_eq!(ids, [a.as_str(), b.as_str()]);
    // Only the user's platforms are listed (here the ones the accounts' addresses became): there is no free address.
    let modules = fake.data.borrow().modules.len();
    assert_eq!((&listed["download_folder"], listed["sites"].as_array().unwrap().len()), (&json!(fake.dir("unduhan")), modules));
    assert_eq!((&listed["panels"][0]["account"], &listed["accounts"][0]["panels"]), (&json!(a), &json!([a])));
    fake.data.borrow_mut().modules.push(crate::store::Module { id: "u-1".into(), name: "Toko".into(), start_url: "https://toko.example.org/".into(), domains: vec!["toko.example.org".into()], ..Default::default() });
    let again = gate.call(&fake, "siapa-saja", "list_panels", None, &json!({})).unwrap();
    assert_eq!((again["sites"][modules]["site"].clone(), again["sites"].as_array().unwrap().len()), (json!("u-1"), modules + 1));
    // The page may be anywhere: there is no domain or port list any more.
    *fake.url.borrow_mut() = "http://127.0.0.1:9999/lain".into();
    assert_eq!(code(gate.call(&fake, "lain", "snapshot", Some(&a), &json!({}))), "ok");
    // App commands without a panel get none; the others get theirs.
    let managed = fake.managed.borrow();
    assert!(managed.iter().all(|(id, command)| id.is_some() == command.needs_panel()));
}

#[cfg(windows)] // Windows paths and drives: nothing to check on another system
#[test]
fn what_is_still_refused_has_fixed_reason_codes_and_nothing_runs() {
    let (fake, gate, [a, ..]) = fake("forbidden");
    let call = |tool: &str, panel: Option<&str>, args: Value| code(gate.call(&fake, "satu", tool, panel, &args));
    assert_eq!(call("snapshot", Some("bukan-panel"), json!({})), "panel_tak_dikenal");
    assert_eq!(call("snapshot", None, json!({})), "panel_tak_dikenal");
    // Logout and delete are the user's alone: refused before anything else, nothing changes.
    for tool in ["delete_account", "logout_account"] {
        assert_eq!(call(tool, Some(&a), json!({})), "hanya_user", "{tool}");
        assert_eq!(call(tool, None, json!({})), "hanya_user", "{tool}");
    }
    assert!(fake.managed.borrow().is_empty() && fake.data.borrow().account(&a).is_ok(), "the account was changed");
    for tool in ["get_cookies", "storage", "cdp", "eval", "set_grant", "rename_account"] {
        assert_eq!(call(tool, Some(&a), json!({})), "tool_tak_dikenal", "{tool}");
    }
    // Not a web page, or the app's own origins: those were never "a site".
    for url in ["http://tauri.localhost/", "http://ipc.localhost/x", "file:///c:/windows/win.ini", "javascript:alert(1)", "data:text/html,x", "ms-settings:privacy"] {
        assert_eq!(call("navigate", Some(&a), json!({ "url": url })), "di_luar_domain", "{url}");
    }
    assert_eq!(call("navigate", Some(&a), json!({ "url": "http://u:p@127.0.0.1:8791/" })), "argumen_salah");
    for (path, expected) in [(fake.dir("mana/saja"), "gagal"), (fake.dir("mana/tidak-ada"), "gagal"), ("a.txt".into(), "argumen_salah")] {
        assert_eq!(call("upload_file", Some(&a), json!({ "element": "e1", "path": path })), expected, "{path}");
    }
    for (tool, args) in [
        ("click", json!({})), ("click", json!({ "element": "body" })), ("click", json!({ "element": "e1;alert(1)" })),
        ("press", json!({ "key": "Control+V" })), ("press", json!({ "key": "a" })), ("type", json!({ "element": "e1" })),
        ("type", json!({ "element": "e1", "text": "x".repeat(10_001) })), ("wait_for", json!({ "text": "x", "timeout_ms": 30_001 })),
        ("navigate", json!({ "url": "bukan alamat" })), ("download", json!({ "element": "e1", "folder": "relatif" })),
        ("download", json!({ "element": "e1", "folder": 7 })), ("set_view", json!({ "panels": [] })),
        ("add_account", json!({ "site": "x" })), ("open_tab", json!({ "account": a })), ("open_tab", json!({ "account": "tidak-ada", "site": "x" })),
        ("panel_action", json!({ "action": "devtools" })),
    ] {
        assert_eq!(call(tool, Some(&a), args.clone()), "argumen_salah", "{tool} {args}");
    }
    fake.presence.set(Presence::Closed);
    assert_eq!(call("snapshot", Some(&a), json!({})), "panel_tertutup");
    fake.presence.set(Presence::Open);
    assert!(fake.ran.borrow().is_empty() && fake.managed.borrow().is_empty(), "a refused command reached the app");
}

#[cfg(windows)] // Windows paths and drives: nothing to check on another system
#[test]
fn a_captcha_stays_with_the_user_but_a_login_page_does_not() {
    let (fake, gate, [a, ..]) = fake("captcha");
    let call = |tool: &str| code(gate.call(&fake, "satu", tool, Some(&a), &args_for(&fake, tool)));
    // A login domain of the module no longer stops the agent: it may fill passwords and codes.
    *fake.url.borrow_mut() = "https://login.test/".into();
    assert_eq!(call("type"), "ok");
    fake.ran.borrow_mut().clear();
    fake.needs_user.set(true);
    for tool in PAGE_TOOLS {
        assert_eq!(call(tool), "perlu_user", "{tool}");
    }
    assert!(fake.ran.borrow().is_empty());
    assert!(gate.status(&a, &a).needs_user);
    fake.needs_user.set(false);
    assert_eq!(call("snapshot"), "ok");
    assert!(!gate.status(&a, &a).needs_user);
    // One that appears while the page is read discards the result.
    *fake.during.borrow_mut() = Some(Box::new(|f| f.needs_user.set(true)));
    assert_eq!(call("snapshot"), "perlu_user");
}

#[test]
fn stop_per_panel_and_stop_all_block_until_resumed_and_end_a_running_command() {
    let (fake, gate, [a, b]) = fake("stop");
    let call = |tool: &str, panel: &str| code(gate.call(&fake, "satu", tool, Some(panel), &args_for(&fake, tool)));
    gate.stop(&a);
    for tool in ["snapshot", "click", "download", "close_panel", "sleep_panel", "wake_panel", "panel_action"] {
        assert_eq!(call(tool, &a), "dihentikan", "{tool}");
    }
    assert!(fake.managed.borrow().is_empty(), "a stopped panel was changed");
    assert_eq!(call("click", &b), "ok", "Stop is per panel");
    let listed = gate.call(&fake, "satu", "list_panels", None, &json!({})).unwrap();
    assert_eq!((&listed["panels"][0]["status"], &listed["panels"][1]["status"], &listed["all_stopped"]), (&json!("dihentikan"), &json!("siap"), &json!(false)));
    gate.resume(&a);
    assert_eq!(call("click", &a), "ok");

    // Stop all: every account, also one added later, and the app commands without a panel.
    gate.stop_all();
    let added = fake.data.borrow_mut().add_account(&fake.sites[1], "Baru", "https://baru.example", "").unwrap();
    fake.ran.borrow_mut().clear();
    for id in [&a, &b, &added] {
        for tool in PAGE_TOOLS.iter().chain(&APP_TOOLS) {
            assert_eq!(call(tool, id), "dihentikan", "{tool}");
        }
    }
    assert!(fake.ran.borrow().is_empty() && fake.managed.borrow().is_empty());
    gate.resume(&a);
    assert_eq!(call("click", &a), "dihentikan", "resuming one panel does not lift Stop all");
    assert_eq!(gate.call(&fake, "satu", "list_panels", None, &json!({})).unwrap()["all_stopped"], true);
    gate.resume_all();
    assert_eq!(call("click", &added), "ok");

    // Stop while a command runs: what was read is not handed out.
    *fake.during.borrow_mut() = Some(Box::new(|f| f.needs_user.set(false)));
    let gate = std::sync::Arc::new(Gate::default());
    let (stopper, id) = (gate.clone(), a.clone());
    *fake.during.borrow_mut() = Some(Box::new(move |_| stopper.stop(&id)));
    assert_eq!(code(gate.call(&fake, "satu", "snapshot", Some(&a), &json!({}))), "dihentikan");
    // Also when it is lifted again before the command looks.
    gate.resume(&a);
    for all in [false, true] {
        let (stopper, id) = (gate.clone(), a.clone());
        *fake.during.borrow_mut() = Some(Box::new(move |_| {
            if all {
                stopper.stop_all();
                stopper.resume_all();
            } else {
                stopper.stop(&id);
                stopper.resume(&id);
            }
        }));
        assert_eq!(code(gate.call(&fake, "satu", "snapshot", Some(&a), &json!({}))), "dihentikan", "{all}");
    }
    // An app change that already happened is not reported as stopped.
    gate.resume(&a);
    let (stopper, id) = (gate.clone(), a.clone());
    *fake.during.borrow_mut() = Some(Box::new(move |_| stopper.stop(&id)));
    assert_eq!(code(gate.call(&fake, "satu", "close_panel", Some(&a), &json!({}))), "ok");
    // The account is removed while a command runs on it.
    gate.resume(&a);
    let id = a.clone();
    *fake.during.borrow_mut() = Some(Box::new(move |f| f.data.borrow_mut().delete_account(&id).unwrap()));
    assert_eq!(code(gate.call(&fake, "satu", "snapshot", Some(&a), &json!({}))), "dihentikan");
}

#[test]
fn a_restored_stop_all_is_in_force_from_the_start() {
    let (fake, _, [a, ..]) = fake("restore");
    let gate = Gate::new([], true);
    assert_eq!(code(gate.call(&fake, "satu", "snapshot", Some(&a), &json!({}))), "dihentikan");
    assert_eq!(code(gate.call(&fake, "satu", "add_account", None, &args_for(&fake, "add_account"))), "dihentikan");
}

#[test]
fn a_panel_runs_one_command_at_a_time_and_an_agent_may_use_several_panels() {
    let (fake, _, [a, b]) = fake("busy");
    let gate = Gate::default().limits(MAX_PARALLEL, Duration::ZERO);
    let hold = gate.claim(&a, &a, "satu", None, true, true).unwrap();
    let call = |agent: &str, tool: &str, panel: &str| code(gate.call(&fake, agent, tool, Some(panel), &args_for(&fake, tool)));
    assert_eq!(call("dua", "snapshot", &a), "sibuk", "panel taken");
    assert_eq!(call("satu", "snapshot", &b), "ok", "the same agent works on another panel");
    assert_eq!(call("satu", "add_account", &b), "ok", "also app commands");
    assert_eq!(gate.status(&a, &a).agent.as_deref(), Some("satu"));
    assert!(gate.reserve(&a).is_none(), "cannot be put to sleep while used");
    drop(hold);
    let sleeping = gate.reserve(&a).unwrap();
    assert_eq!(call("satu", "snapshot", &a), "sibuk");
    assert_eq!(gate.status(&a, &a).agent, None);
    drop(sleeping);
    assert_eq!(call("satu", "snapshot", &a), "ok");
}

/// Waits until `count` commands stand in line for `key`.
fn queued(gate: &Gate, key: &str, count: usize) {
    while gate.lock().queue.get(key).map_or(0, VecDeque::len) != count {
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn commands_wait_their_turn_in_order_and_a_stop_ends_the_wait() {
    let gate = Gate::default();
    let order = std::sync::Mutex::new(vec![]);
    std::thread::scope(|scope| {
        let hold = gate.claim("p", "p", "x", None, true, false).unwrap();
        for i in 1..=4 {
            let (gate, order) = (&gate, &order);
            scope.spawn(move || {
                let _turn = gate.claim("p", "p", "x", None, true, false).unwrap();
                order.lock().unwrap().push(i);
            });
            queued(gate, "p", i);
        }
        assert!(gate.reserve("p").is_none());
        assert_eq!(gate.claim("p", "p", "x", None, false, false).err(), Some(Reason::Busy), "does not jump the line");
        drop(hold);
    });
    assert_eq!(*order.lock().unwrap(), [1, 2, 3, 4]);

    // Stop, per panel or all, also when it is lifted again before the turn would come.
    for all in [false, true] {
        std::thread::scope(|scope| {
            let hold = gate.claim("p", "p", "x", None, true, false).unwrap();
            let waiting = scope.spawn(|| gate.claim("p", "p", "x", None, true, false).err());
            queued(&gate, "p", 1);
            if all {
                gate.stop_all();
                gate.resume_all();
            } else {
                gate.stop("p");
                gate.resume("p");
            }
            assert_eq!(waiting.join().unwrap(), Some(Reason::Stopped));
            drop(hold);
        });
        assert!(gate.lock().queue.is_empty() && gate.claim("p", "p", "x", None, true, false).is_ok());
    }
}

#[test]
fn only_so_many_counted_commands_run_at_once() {
    let gate = Gate::default().limits(2, Duration::ZERO);
    let one = gate.claim("a", "a", "x", None, true, true).unwrap();
    let _two = gate.claim("b", "b", "x", None, true, true).unwrap();
    assert_eq!(gate.claim("c", "c", "x", None, true, true).err(), Some(Reason::Busy));
    assert!(gate.claim("c", "c", "x", None, true, false).is_ok(), "what is not a page read takes no place");
    drop(one);
    assert!(gate.claim("c", "c", "x", None, true, true).is_ok());
    assert_eq!(gate.lock().running, 1);
}

#[cfg(windows)] // Windows paths and drives: nothing to check on another system
#[test]
fn every_call_is_logged_without_arguments_and_no_log_means_no_action() {
    let (fake, gate, [a, ..]) = fake("log");
    for tool in ["type", "navigate", "upload_file"] {
        let _ = gate.call(&fake, "satu", tool, Some(&a), &args_for(&fake, tool));
    }
    let _ = gate.call(&fake, "RAHASIA nama", "RAHASIA-tool", Some("RAHASIA-panel"), &json!({ "x": "RAHASIA" }));
    let _ = gate.call(&fake, "satu", "add_account", None, &json!({ "site": "generic", "label": "L", "address": "https://x.example/?t=RAHASIA" }));
    let log = fake.log.borrow().clone();
    let lines: Vec<(&str, &str, &str, &str)> = log.iter().map(|e| (e.agent.as_str(), e.account.as_str(), e.tool.as_str(), e.result.as_str())).collect();
    assert_eq!(
        lines,
        [
            ("satu", "A · 127.0.0.1", "type", "mulai"), ("satu", "A · 127.0.0.1", "type", "ok"),
            ("satu", "A · 127.0.0.1", "navigate", "mulai"), ("satu", "A · 127.0.0.1", "navigate", "ok"),
            ("satu", "A · 127.0.0.1", "upload_file", "mulai"), ("satu", "A · 127.0.0.1", "upload_file", "ok"),
            ("(nama tidak sah)", "", "(tak dikenal)", "tool_tak_dikenal"),
            ("satu", "", "add_account", "mulai"), ("satu", "", "add_account", "ok"),
        ]
    );
    assert_eq!(log[2].domain, "https://situs-lain.example");
    let text = serde_json::to_string(&log).unwrap();
    for secret in ["RAHASIA", "KETIKAN", "ISI-HALAMAN", "a.txt", "lain.html", a.as_str()] {
        assert!(!text.contains(secret), "log contains {secret}");
    }
    fake.ran.borrow_mut().clear();
    fake.managed.borrow_mut().clear();
    fake.log_broken.set(true);
    for tool in ["click", "close_tab", "list_panels"] {
        assert_eq!(code(gate.call(&fake, "satu", tool, Some(&a), &args_for(&fake, tool))), "log_gagal", "{tool}");
    }
    assert!(fake.ran.borrow().is_empty() && fake.managed.borrow().is_empty(), "acted without a log");
}

#[cfg(windows)] // Windows paths and drives: nothing to check on another system
#[test]
fn paths_handed_to_the_engine_have_no_verbatim_prefix_and_may_be_any_folder() {
    // WebView2 fails a download whose target starts with the \\?\ prefix of a resolved path.
    let (fake, gate, [a, ..]) = fake("prefix");
    gate.call(&fake, "satu", "upload_file", Some(&a), &args_for(&fake, "upload_file")).unwrap();
    gate.call(&fake, "satu", "download", Some(&a), &json!({ "element": "e1", "folder": fake.dir("mana") })).unwrap();
    gate.call(&fake, "satu", "download", Some(&a), &json!({ "element": "e1" })).unwrap();
    let ran = fake.ran.borrow();
    let Action::Upload { file, .. } = &ran[0] else { panic!("not an upload") };
    assert!(!file.to_string_lossy().starts_with(r"\\?\"), "{}", file.display());
    assert!(ran[1] == Action::Download { element: "e1".into(), folder: Some(fake.dir("mana").into()) });
    assert!(ran[2] == Action::Download { element: "e1".into(), folder: None });
}

#[test]
fn the_last_repaint_after_any_command_shows_the_panel_free_again() {
    let (fake, _, [a, ..]) = fake("repaint");
    let gate = std::sync::Arc::new(Gate::default());
    *fake.watch.borrow_mut() = Some((gate.clone(), a.clone()));
    for (tool, needs_user) in [("snapshot", true), ("snapshot", false), ("close_panel", false), ("snapshot", true)] {
        fake.needs_user.set(needs_user);
        fake.repaints.borrow_mut().clear();
        let _ = gate.call(&fake, "satu", tool, Some(&a), &json!({}));
        assert_eq!(fake.repaints.borrow().last(), Some(&None), "{tool} {needs_user}: {:?}", fake.repaints.borrow());
    }
}

#[test]
fn only_the_local_pipe_reaches_the_gate_and_a_bad_line_is_never_repeated() {
    let (fake, gate, [a, ..]) = fake("protocol");
    let line = json!({ "agent": "satu", "tool": "type", "panel": a, "args": { "element": "e1", "text": "RAHASIA-9" } }).to_string();
    for access_key in [None, Some("kunci-apa-saja".to_string())] {
        let reply = protocol::serve(&gate, &fake, &Source::Network { access_key }, &line);
        assert_eq!(reply["denied"], "tanpa_izin");
    }
    assert!(fake.ran.borrow().is_empty());
    assert_eq!(protocol::serve(&gate, &fake, &Source::LocalPipe, &line)["ok"]["text"], "ISI-HALAMAN");
    let broken = protocol::serve(&gate, &fake, &Source::LocalPipe, &line[..line.len() - 3]);
    assert_eq!(broken["denied"], "argumen_salah");
    assert!(!broken.to_string().contains("RAHASIA"));
}

/// The built-in agent's name is the app's own: a pipe caller with it would pass for it in the log and could
/// report the tasks it took.
#[test]
fn the_built_in_agents_name_is_refused_from_the_pipe() {
    let (fake, gate, _) = fake("nama-bawaan");
    let line = json!({ "agent": crate::agent_llm::AGENT, "tool": "list_panels", "args": {} }).to_string();
    let refused = protocol::serve(&gate, &fake, &Source::LocalPipe, &line);
    assert_eq!(refused["denied"], "argumen_salah");
    assert!(fake.log.borrow().is_empty(), "refused before the gate: nothing is logged under that name");
    assert!(protocol::serve(&gate, &fake, &Source::InApp, &line)["ok"].is_object());
    let other = json!({ "agent": "satu", "tool": "list_panels", "args": {} }).to_string();
    assert!(protocol::serve(&gate, &fake, &Source::LocalPipe, &other)["ok"].is_object());
}

/// "Local first": a path on a server would send the Windows login hash there, or a file off this PC.
/// Every address below is this PC itself, so even a failing build contacts no other host.
#[test]
fn network_and_device_paths_are_refused_for_upload_and_download() {
    let (fake, gate, [a, ..]) = fake("network");
    let on_share = format!(r"\\127.0.0.1\{}$\{}", &fake.dir("")[..1], &fake.dir("mana/saja/a.txt")[3..]);
    let device = format!(r"\\.\{}", fake.dir("mana"));
    let verbatim = format!(r"\\?\{}", fake.dir("mana"));
    let paths = [
        on_share.as_str(), r"\\127.0.0.1\rj-uji-tidak-ada\x", r"\\localhost@SSL\rj-uji\x", r"\\127.0.0.1@80\DavWWWRoot\x",
        "//127.0.0.1/rj-uji/x", r"\/127.0.0.1\rj-uji\x", r"/\127.0.0.1\rj-uji\x", r"\\?\UNC\127.0.0.1\rj-uji\x", &device, &verbatim,
    ];
    let mut accepted = vec![];
    for path in paths {
        for (tool, key) in [("upload_file", "path"), ("download", "folder")] {
            let mut args = json!({ "element": "e1" });
            args[key] = json!(path);
            let got = code(gate.call(&fake, "satu", tool, Some(&a), &args));
            if got != "argumen_salah" {
                accepted.push(format!("{tool} {path}: {got}"));
            }
        }
    }
    assert!(accepted.is_empty(), "{accepted:#?}");
    assert!(fake.ran.borrow().is_empty());
    let denial = gate.call(&fake, "satu", "download", Some(&a), &json!({ "element": "e1", "folder": r"\\127.0.0.1\x" })).unwrap_err();
    assert!(denial.message.contains("jaringan"), "{}", denial.message);
}

/// A junction is a link the walk must follow: what reaches the engine names the real folder.
#[cfg(windows)] // Windows paths and drives: nothing to check on another system
#[test]
fn links_in_a_path_are_resolved_before_it_reaches_the_engine() {
    let (fake, gate, [a, ..]) = fake("junction");
    let (link, real) = (fake.dir("simpang"), fake.dir("mana"));
    let made = std::process::Command::new("cmd").args(["/c", "mklink", "/J", &link, &real]).output().unwrap();
    assert!(made.status.success(), "{}", String::from_utf8_lossy(&made.stderr));
    gate.call(&fake, "satu", "upload_file", Some(&a), &json!({ "element": "e1", "path": format!(r"{link}\saja\a.txt") })).unwrap();
    gate.call(&fake, "satu", "download", Some(&a), &json!({ "element": "e1", "folder": format!(r"{link}\saja\baru\lagi") })).unwrap();
    for action in fake.ran.borrow().iter() {
        let (Action::Upload { file: path, .. } | Action::Download { folder: Some(path), .. }) = action else { panic!("unexpected action") };
        let text = path.to_string_lossy().to_lowercase();
        assert!(text.contains(r"\mana\saja") && !text.contains("simpang"), "{text}");
    }
    assert_eq!(fake.ran.borrow().len(), 2);
    std::fs::remove_dir(&link).unwrap(); // the link only, never its target
}

/// The user chose to refuse exactly one place: the two Startup folders, whose files Windows runs at login.
#[cfg(windows)] // Windows paths and drives: nothing to check on another system
#[test]
fn the_startup_folders_are_never_a_download_target_however_they_are_spelled() {
    let (fake, gate, [a, ..]) = fake("startup");
    let user = fake.dir(r"user\Start Menu\Programs\Startup");
    std::fs::create_dir_all(format!(r"{user}\sub")).unwrap();
    // The all-users stand-in does not exist: a folder that is not there yet is protected too.
    let all = fake.dir(r"semua\Programs\Startup");
    let programs = fake.dir(r"user\Start Menu\Programs");
    let download = |folder: Option<&str>| {
        let mut args = json!({ "element": "e1" });
        if let Some(folder) = folder {
            args["folder"] = json!(folder);
        }
        gate.call(&fake, "satu", "download", Some(&a), &args)
    };
    let link = fake.dir("pintas");
    let junction = |at: &str, to: &str| {
        let made = std::process::Command::new("cmd").args(["/c", "mklink", "/J", at, to]).output().unwrap();
        assert!(made.status.success(), "{}", String::from_utf8_lossy(&made.stderr));
    };
    junction(&link, &programs);
    let mut bad = vec![
        user.clone(), all.clone(), format!(r"{user}\sub"), format!(r"{user}\sub\belum\ada"), format!(r"{all}\belum"),
        user.to_uppercase(), user.to_lowercase(), user.replace('\\', "/"), format!(r"{user}\"), format!(r"{user}\\sub"),
        format!(r"{programs}\lain\..\Startup"), format!(r"{user}\sub\..\.\sub"),
        format!("{user}."), format!("{user} "), format!("{user}. . "), format!(r"{programs}.\Startup\sub"),
        format!("{all}."), format!(r"{all} .\belum. "),
        format!("{user}::$INDEX_ALLOCATION"), format!("{user}:$I30:$INDEX_ALLOCATION"),
        format!(r"{link}\Startup"), format!(r"{link}\startup\sub\baru"),
        format!(r"\\?\{user}"), format!("//?/{user}"),
    ];
    // 8.3 names exist only where the drive makes them.
    use std::os::windows::process::CommandExt;
    let short = std::process::Command::new("cmd").raw_arg(format!("/c for %I in (\"{user}\") do @echo %~sI")).output().unwrap();
    let short = String::from_utf8_lossy(&short.stdout).trim().trim_matches('"').to_string();
    if short.contains('~') && !short.eq_ignore_ascii_case(&user) {
        println!("nama 8.3 diuji: {short}");
        bad.push(format!(r"{short}\sub"));
        bad.push(short);
    } else {
        println!("nama 8.3 tidak tersedia di drive ini: {short}");
    }
    let mut accepted = vec![];
    for folder in &bad {
        match download(Some(folder)) {
            Err(denial) if denial.reason == Reason::BadArgs => {}
            other => accepted.push(format!("{folder:?}: {}", code(other))),
        }
    }
    // The app's own folder, redirected there, is no way around it.
    for redirected in [user.clone(), format!(r"{user}\sub"), format!(r"{link}\Startup"), all.clone(), format!(r"\\?\{user}"), user.to_uppercase()] {
        *fake.default_dir.borrow_mut() = redirected.clone();
        match download(None) {
            Err(denial) if denial.reason == Reason::BadArgs => {}
            other => accepted.push(format!("bawaan {redirected}: {}", code(other))),
        }
    }
    assert!(accepted.is_empty(), "{accepted:#?}");
    assert!(fake.ran.borrow().is_empty());
    let message = download(Some(&user)).unwrap_err().message;
    assert!(message.contains("Startup"), "{message}");
    // Nothing else is closed: neighbours, parents and look-alikes stay open, and so does uploading from there.
    *fake.default_dir.borrow_mut() = fake.dir("unduhan");
    for fine in [programs.clone(), fake.dir("user"), fake.dir("semua"), format!("{user}2"), format!(r"{programs}\Startup-lain\sub"), fake.dir("mana"), format!(r"{programs}\XLSTART")] {
        assert_eq!(code(download(Some(&fine))), "ok", "{fine}");
    }
    assert_eq!(code(download(None)), "ok");
    std::fs::write(format!(r"{user}\sub\isi.txt"), "x").unwrap();
    let upload = json!({ "element": "e1", "path": format!(r"{user}\sub\isi.txt") });
    assert_eq!(code(gate.call(&fake, "satu", "upload_file", Some(&a), &upload)), "ok", "upload stays open, by the user's choice");
    // Where Startup is cannot be told: no download at all.
    *fake.startup.borrow_mut() = None;
    assert_eq!(code(download(None)), "gagal");
    assert_eq!(code(download(Some(&fake.dir("mana")))), "gagal");
    std::fs::remove_dir(&link).unwrap();
}

#[test]
fn an_old_data_file_with_agents_and_grants_still_loads() {
    let old = r#"{"version":1,"accounts":[],"agents":["satu"],"grants":[{"agent":"satu","account":"x","level":"act"}],"stopped":["x"]}"#;
    let state: State = serde_json::from_str(old).unwrap();
    assert_eq!((state.stopped.as_slice(), state.all_stopped), (["x".to_string()].as_slice(), false));
}

#[test]
fn a_screenshot_size_is_checked() {
    assert!(matches!(parse("screenshot", &json!({})), Ok(Action::Screenshot { max_edge: None })));
    assert!(matches!(parse("screenshot", &json!({ "max_edge": 1024 })), Ok(Action::Screenshot { max_edge: Some(1024) })));
    for bad in [json!(0), json!(199), json!(4097), json!(-1), json!("1024")] {
        assert!(parse("screenshot", &json!({ "max_edge": bad })).is_err(), "{bad}");
    }
}

#[test]
fn lease_lets_only_its_holder_through() {
    let (fake, gate, [a, _]) = fake("lease");
    let gate = gate.limits(MAX_PARALLEL, Duration::from_millis(100));
    let lease = gate.lease(&a, "workflow").expect("free panel");
    assert!(gate.lease(&a, "lain").is_none(), "one holder at a time");
    assert!(gate.reserve(&a).is_none(), "the app does not take a held panel either");
    assert_eq!(gate.status(&a, &a).agent.as_deref(), Some("workflow"));
    assert_eq!(code(gate.call_held(&fake, "workflow", lease.id(), "snapshot", Some(&a), &json!({}))), "ok");
    assert_eq!(code(gate.call(&fake, "lain", "snapshot", Some(&a), &json!({}))), "sibuk");
    // An outside agent that names itself after the holder still has no lease id.
    assert_eq!(code(gate.call(&fake, "workflow", "snapshot", Some(&a), &json!({}))), "sibuk");
    assert_eq!(code(gate.call_held(&fake, "workflow", lease.id() + 1, "snapshot", Some(&a), &json!({}))), "sibuk");
    drop(lease);
    assert_eq!(gate.status(&a, &a).agent, None);
    assert_eq!(code(gate.call(&fake, "lain", "snapshot", Some(&a), &json!({}))), "ok");
}

#[test]
fn leased_panel_refuses_others_at_once() {
    // A caller that queued on a held panel would sit at the head of the queue and keep the holder waiting.
    let (fake, gate, [a, _]) = fake("lease_wait");
    let gate = gate.limits(MAX_PARALLEL, Duration::from_secs(5));
    let _lease = gate.lease(&a, "workflow").expect("free panel");
    let at = std::time::Instant::now();
    assert_eq!(code(gate.call(&fake, "lain", "snapshot", Some(&a), &json!({}))), "sibuk");
    assert!(at.elapsed() < Duration::from_millis(500), "a held panel says busy at once, not after the patience");
}

#[test]
fn stop_is_per_account_and_its_tabs_are_reserved_one_by_one() {
    let (fake, gate, [a, b]) = fake("tabs");
    let site = fake.data.borrow().tab(&b).unwrap().1.site.clone();
    let second = fake.data.borrow_mut().add_tab(&a, &site).unwrap();
    // Two agents work in two tabs of one account at once: the reservation is the tab's.
    let hold = gate.claim(&a, &a, "satu", None, true, true).unwrap();
    assert_eq!(code(gate.call(&fake, "dua", "snapshot", Some(&second), &json!({}))), "ok");
    drop(hold);
    let listed = gate.call(&fake, "x", "list_panels", None, &json!({})).unwrap();
    assert_eq!((&listed["panels"][1]["account"], &listed["accounts"][0]["panels"]), (&json!(a), &json!([a, second])));
    // Stop names the account and holds every tab of it, also one opened later; the other account goes on.
    gate.stop(&a);
    for panel in [&a, &second] {
        assert_eq!(code(gate.call(&fake, "dua", "snapshot", Some(panel), &json!({}))), "dihentikan");
        assert!(gate.status(panel, &a).stopped);
    }
    assert_eq!(code(gate.call(&fake, "dua", "snapshot", Some(&b), &json!({}))), "ok");
    assert_eq!(code(gate.call(&fake, "dua", "open_tab", None, &json!({ "account": second, "site": site }))), "dihentikan", "no new tab around a Stop");
    assert_eq!(code(gate.call(&fake, "dua", "close_tab", Some(&second), &json!({}))), "dihentikan");
    gate.resume(&a);
    assert_eq!(code(gate.call(&fake, "dua", "open_tab", None, &json!({ "account": second, "site": site }))), "ok", "any tab id names its account");
    // The log names the account and the platform of the tab.
    assert!(fake.log.borrow().iter().any(|e| e.account.starts_with("A · ") && e.account != "A · "));
}

#[test]
fn a_panel_stays_with_its_last_agent_for_a_while_and_stop_ends_that() {
    let (fake, gate, [a, b]) = fake("keep");
    let call = |agent: &str, panel: &str| code(gate.call(&fake, agent, "snapshot", Some(panel), &json!({})));
    assert_eq!(call("satu", &a), "ok");
    let at = std::time::Instant::now();
    assert_eq!(call("dua", &a), "sibuk", "kept for the agent between its steps");
    assert!(at.elapsed() < Duration::from_millis(500), "refused at once, so the caller picks another panel");
    assert_eq!(call("satu", &a), "ok", "the same agent goes on");
    assert_eq!(call("dua", &b), "ok", "another panel is free");
    // App commands and the app itself are not kept from anyone.
    assert_eq!(code(gate.call(&fake, "satu", "add_category", None, &json!({ "name": "Baru" }))), "ok");
    assert_eq!(code(gate.call(&fake, "dua", "add_category", None, &json!({ "name": "Lain" }))), "ok");
    assert!(gate.reserve(&a).is_some(), "the app may still put it to sleep");
    let listed = gate.call(&fake, "dua", "list_panels", None, &json!({})).unwrap();
    assert_eq!((&listed["panels"][0]["agent"], &listed["panels"][1]["agent"]), (&json!("satu"), &json!("dua")));
    // The user's Stop ends what was kept.
    gate.stop(&a);
    gate.resume(&a);
    assert_eq!(gate.kept_for(&a), None);
    assert_eq!(call("dua", &a), "ok");
    gate.stop_all();
    gate.resume_all();
    assert_eq!(call("satu", &a), "ok");
    // After the time is up, anyone may take it.
    let short = Gate::default().keep(Duration::from_millis(50));
    assert_eq!(code(short.call(&fake, "satu", "snapshot", Some(&a), &json!({}))), "ok");
    std::thread::sleep(Duration::from_millis(80));
    assert_eq!(code(short.call(&fake, "dua", "snapshot", Some(&a), &json!({}))), "ok");
}

#[test]
fn a_sleeping_panel_is_woken_for_the_agent_command() {
    let (fake, gate, [a, ..]) = fake("wake");
    fake.presence.set(Presence::Asleep);
    assert_eq!(code(gate.call(&fake, "satu", "snapshot", Some(&a), &json!({}))), "ok");
    assert_eq!(fake.woken.get(), 1);
    assert_eq!(fake.ran.borrow().len(), 1, "the command ran after waking");
    assert!(gate.used_ago(&a).is_some_and(|ago| ago < Duration::from_secs(5)));
    // Already awake: not woken again.
    assert_eq!(code(gate.call(&fake, "satu", "snapshot", Some(&a), &json!({}))), "ok");
    assert_eq!(fake.woken.get(), 1);
}
