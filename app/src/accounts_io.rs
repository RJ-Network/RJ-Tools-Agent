//! Export and import of the account list. The file is plain JSON (one format, easy to read and to check):
//! `{ format, version, platforms: [{name, startUrl, domains}], accounts: [{label, platform, category, username, password?}] }`.
//! Sessions and cookies are never in it. Passwords are in it only when the user asks AND gives a passphrase;
//! the whole file is then sealed (see `secret`). Reading a file only ever produces data to look at: nothing in
//! it is run, opened or followed.

use rj_core::store::{Account, State};
use serde_json::{json, Value};

pub const FORMAT: &str = "rj-tools-accounts";
pub const MAX_FILE: usize = 2_000_000;
pub const MAX_ROWS: usize = 500;
const MAX_PLATFORMS: usize = 50;

#[derive(Debug, Clone, PartialEq)]
pub struct Platform {
    pub name: String,
    pub start_url: String,
    pub domains: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub label: String,
    pub platform: String,
    pub category: Option<String>,
    pub username: Option<String>,
    pub password: Option<String>,
    /// Why this row cannot be imported, found while reading.
    pub invalid: Option<String>,
}

#[derive(Debug, Default)]
pub struct Parsed {
    pub platforms: Vec<Platform>,
    pub rows: Vec<Row>,
}

/// The file's content. `password` turns a stored password into text; `None` leaves every password out.
/// Accounts whose platform was deleted cannot say where they belong: they are counted, not written.
/// How to read an account's password as text, when the export includes passwords.
pub type PasswordReader<'a> = &'a dyn Fn(&Account) -> Option<String>;

pub fn build(state: &State, ids: Option<&[String]>, password: Option<PasswordReader>) -> (Value, usize) {
    let mut platforms: Vec<Value> = vec![];
    let mut accounts = vec![];
    let mut skipped = 0;
    // shortcut: still version 1, one row per tab (an account with two tabs is two rows); version 2 comes with the tab UI.
    for (a, t) in state.panels().filter(|(a, t)| ids.is_none_or(|ids| ids.contains(&t.id) || ids.contains(&a.id))) {
        let Some(m) = state.modules.iter().find(|m| m.id == t.site) else {
            skipped += 1;
            continue;
        };
        if !platforms.iter().any(|p| p["name"] == m.name) {
            platforms.push(json!({ "name": m.name, "startUrl": m.start_url, "domains": m.domains }));
        }
        let category = a.category.as_ref().and_then(|id| state.categories.iter().find(|c| &c.id == id)).map(|c| c.name.clone());
        let mut row = json!({ "label": a.label, "platform": m.name, "category": category, "username": a.username });
        if let Some(text) = password.and_then(|read| read(a)) {
            row["password"] = json!(text);
        }
        accounts.push(row);
    }
    (json!({ "format": FORMAT, "version": 1, "platforms": platforms, "accounts": accounts }), skipped)
}

fn text(value: &Value, max: usize) -> Result<Option<String>, String> {
    match value {
        Value::Null => Ok(None),
        Value::String(s) if s.chars().count() <= max && !s.chars().any(|c| c.is_control() && c != '\t') => Ok(Some(s.trim().to_string()).filter(|s| !s.is_empty())),
        _ => Err("nilai tidak valid".into()),
    }
}

/// Strict reading of the file's JSON. A wrong file is refused as a whole; a bad row is marked `invalid`.
pub fn parse(file: &Value) -> Result<Parsed, String> {
    if file["format"] != FORMAT || file["version"] != 1 {
        return Err("Berkas ini bukan ekspor akun RJ Tools (format atau versi tidak dikenal).".into());
    }
    let (Some(platforms), Some(accounts)) = (file["platforms"].as_array(), file["accounts"].as_array()) else {
        return Err("Berkas tidak lengkap: daftar platform atau akun hilang.".into());
    };
    if accounts.len() > MAX_ROWS || platforms.len() > MAX_PLATFORMS {
        return Err(format!("Terlalu banyak data: paling banyak {MAX_ROWS} akun dan {MAX_PLATFORMS} platform per berkas."));
    }
    let mut parsed = Parsed::default();
    for p in platforms {
        let name = text(&p["name"], 60)?.ok_or("Ada platform tanpa nama.")?;
        let start_url = text(&p["startUrl"], 2000)?.ok_or("Ada platform tanpa alamat.")?;
        let domains = p["domains"].as_array().ok_or("Domain platform harus berupa daftar.")?.iter().map(|d| text(d, 253)?.ok_or_else(|| "Domain kosong.".to_string())).collect::<Result<Vec<_>, _>>()?;
        parsed.platforms.push(Platform { name, start_url, domains });
    }
    for a in accounts {
        let read = || -> Result<Row, String> {
            Ok(Row {
                label: text(&a["label"], 60)?.ok_or("Nama akun kosong.")?,
                platform: text(&a["platform"], 60)?.ok_or("Platform kosong.")?,
                category: text(&a["category"], 40)?,
                username: text(&a["username"], 120)?,
                password: text(&a["password"], 256)?,
                invalid: None,
            })
        };
        parsed.rows.push(read().unwrap_or_else(|reason| Row { label: a["label"].as_str().unwrap_or("?").chars().take(60).collect(), platform: String::new(), category: None, username: None, password: None, invalid: Some(reason) }));
    }
    Ok(parsed)
}

#[derive(Debug, PartialEq)]
pub enum Plan {
    New,
    /// The id of the account already there (same platform, same name).
    Duplicate(String),
    Invalid(String),
}

/// What importing each row would do, and which platforms of the file the user's list lacks.
pub fn plan(state: &State, parsed: &Parsed) -> (Vec<Plan>, Vec<Platform>) {
    let find = |name: &str| state.modules.iter().find(|m| m.name.to_lowercase() == name.to_lowercase());
    let mut missing: Vec<Platform> = vec![];
    let plans = parsed
        .rows
        .iter()
        .map(|row| {
            if let Some(reason) = &row.invalid {
                return Plan::Invalid(reason.clone());
            }
            let Some(module) = find(&row.platform) else {
                let Some(p) = parsed.platforms.iter().find(|p| p.name.to_lowercase() == row.platform.to_lowercase()) else {
                    return Plan::Invalid(format!("Platform \"{}\" tidak dikenal.", row.platform));
                };
                if !missing.iter().any(|m| m.name.to_lowercase() == p.name.to_lowercase()) {
                    missing.push(p.clone());
                }
                return Plan::New;
            };
            match state.panels().find(|(a, t)| t.site == module.id && a.label.to_lowercase() == row.label.to_lowercase()) {
                Some((_, t)) => Plan::Duplicate(t.id.clone()),
                None => Plan::New,
            }
        })
        .collect();
    (plans, missing)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rj_core::store::{Category, Module};

    fn state() -> State {
        let mut s = State::default();
        s.modules.push(Module { id: "m".into(), name: "Toko".into(), start_url: "https://toko.example.org/".into(), domains: vec!["toko.example.org".into()], ..Default::default() });
        s.categories.push(Category { id: "c".into(), name: "Kerja".into() });
        let made = s.add_accounts("m", Some("c"), &[rj_core::store::NewAccount { label: "Satu".into(), username: Some("u@x".into()), secret: Some("BLOB".into()) }]).unwrap();
        assert!(made[0].is_ok());
        s
    }

    #[test]
    fn export_has_no_password_unless_asked_and_never_the_session() {
        let s = state();
        let (plain, skipped) = build(&s, None, None);
        assert_eq!(skipped, 0);
        let text = plain.to_string();
        assert!(!text.contains("password") && !text.contains("BLOB") && !text.contains(&s.accounts[0].profile));
        let (with, _) = build(&s, None, Some(&|_| Some("rahasia".into())));
        assert_eq!(with["accounts"][0]["password"], "rahasia");
        assert_eq!((plain["accounts"][0]["platform"].as_str(), plain["accounts"][0]["category"].as_str(), plain["accounts"][0]["username"].as_str()), (Some("Toko"), Some("Kerja"), Some("u@x")));
        assert_eq!(build(&s, Some(&["lain".to_string()]), None).0["accounts"].as_array().unwrap().len(), 0);
    }

    #[test]
    fn a_wrong_or_oversized_file_is_refused_and_bad_rows_are_marked() {
        assert!(parse(&json!({ "format": "lain", "version": 1 })).is_err());
        assert!(parse(&json!({ "format": FORMAT, "version": 2, "platforms": [], "accounts": [] })).is_err());
        assert!(parse(&json!({ "format": FORMAT, "version": 1, "platforms": {}, "accounts": [] })).is_err());
        let many: Vec<Value> = (0..=MAX_ROWS).map(|i| json!({ "label": format!("a{i}"), "platform": "Toko" })).collect();
        assert!(parse(&json!({ "format": FORMAT, "version": 1, "platforms": [], "accounts": many })).is_err());
        let p = parse(&json!({ "format": FORMAT, "version": 1, "platforms": [{ "name": "Baru", "startUrl": "https://b.example.org/", "domains": ["b.example.org"] }],
            "accounts": [{ "label": "ok", "platform": "Toko" }, { "label": 5, "platform": "Toko" }, { "label": "tanpa" }, { "label": "x", "platform": "Baru", "username": "a\u{0}b" }] })).unwrap();
        assert_eq!(p.rows.iter().map(|r| r.invalid.is_some()).collect::<Vec<_>>(), vec![false, true, true, true]);
    }

    #[test]
    fn plan_finds_duplicates_and_missing_platforms_and_never_trusts_unknown_ones() {
        let s = state();
        let p = parse(&json!({ "format": FORMAT, "version": 1, "platforms": [{ "name": "Baru", "startUrl": "https://b.example.org/", "domains": ["b.example.org"] }],
            "accounts": [{ "label": "satu", "platform": "toko" }, { "label": "Dua", "platform": "Toko" }, { "label": "Tiga", "platform": "Baru" }, { "label": "Empat", "platform": "Hantu" }] })).unwrap();
        let (plans, missing) = plan(&s, &p);
        assert_eq!(plans[0], Plan::Duplicate(s.accounts[0].id.clone()));
        assert_eq!(plans[1], Plan::New);
        assert_eq!(plans[2], Plan::New);
        assert!(matches!(&plans[3], Plan::Invalid(r) if r.contains("Hantu")));
        assert_eq!(missing.iter().map(|m| m.name.as_str()).collect::<Vec<_>>(), vec!["Baru"]);
    }
}
