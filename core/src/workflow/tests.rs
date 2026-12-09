use super::*;
use serde_json::{json, Value};

#[test]
fn bentuk_json_tetap() {
    let text = r#"{"id":"w-1","name":"Video produk","updated":0,
  "nodes":[{"id":"n1","kind":"akun","x":0.0,"y":0.0,"config":{}}],
  "edges":[{"from":"n1","fromPort":"panel","to":"n2","toPort":"panel"}]}"#;
    let w: Workflow = serde_json::from_str(text).unwrap();
    assert_eq!(w.edges[0].from_port, "panel");
    assert_eq!(serde_json::to_value(&w).unwrap(), serde_json::from_str::<Value>(text).unwrap());
    assert_eq!(serde_json::to_value(PortKind::Daftar).unwrap(), json!("daftar"));
}

#[test]
fn katalog_lengkap_dan_unik() {
    let all = catalog::catalog();
    assert_eq!(all.len(), 11);
    let kinds: std::collections::BTreeSet<_> = all.iter().map(|d| d.kind).collect();
    assert_eq!(kinds.len(), 11);
    for d in &all {
        if d.action {
            assert!(d.inputs.iter().any(|p| p.name == "panel" && p.kind == PortKind::Panel && p.required), "{}", d.kind);
            assert!(d.outputs.iter().any(|p| p.name == "panel" && p.kind == PortKind::Panel), "{}", d.kind);
        }
        for f in &d.fields {
            if let Some((field, _)) = f.show_if {
                assert!(d.fields.iter().any(|g| g.name == field), "{}.{}", d.kind, f.name);
            }
        }
    }
    assert!(catalog::def("tidak_ada").is_none());
    assert_eq!(catalog::def("agent").unwrap().label, "Agent");
}

#[test]
fn katalog_json_untuk_antarmuka() {
    let all = catalog::catalog_json();
    let entry = all.as_array().unwrap().iter().find(|e| e["kind"] == "tunggu_hasil").unwrap();
    assert_eq!(entry["fields"][1]["showIf"], json!({"field": "tunggu", "value": "teks"}));
    assert_eq!(entry["fields"][0]["showIf"], Value::Null);
    assert_eq!(entry["inputs"][0], json!({"name": "panel", "label": "Panel", "kind": "panel", "required": true}));
}

// --- Task 3: validate ---

use crate::store::{Material, Recording, State};
use validate::{validate, Issues};

pub(crate) fn n(id: &str, kind: &str, config: Value) -> Node {
    Node { id: id.into(), kind: kind.into(), x: 0.0, y: 0.0, config: config.as_object().cloned().unwrap_or_default() }
}

pub(crate) fn e(from: &str, from_port: &str, to: &str, to_port: &str) -> Edge {
    Edge { from: from.into(), from_port: from_port.into(), to: to.into(), to_port: to_port.into() }
}

pub(crate) fn graf(nodes: Vec<Node>, edges: Vec<Edge>) -> Workflow {
    Workflow { id: "w-1".into(), name: "Uji".into(), nodes, edges, updated: 0 }
}

/// `bahan`: (id, kind) pairs; `rekaman`: recording ids.
pub(crate) fn state_dengan(bahan: &[(&str, &str)], rekaman: &[&str]) -> State {
    let mut s = State::default();
    for (id, kind) in bahan {
        s.materials.push(Material { id: (*id).into(), name: (*id).into(), kind: (*kind).into(), value: "isi".into(), updated: 0 });
    }
    for id in rekaman {
        s.recordings.push(Recording { id: (*id).into(), name: (*id).into(), count: 1, steps: String::new(), materials: vec![] });
    }
    s
}

fn codes<'a>(issues: &'a Issues, key: &str) -> Vec<&'a str> {
    issues.get(key).map(|v| v.iter().map(|i| i.code).collect()).unwrap_or_default()
}

/// Akun -> Unggah (file from a file Bahan) -> Agent (instruction from Gabung, `a` from a text Bahan).
pub(crate) fn contoh() -> Workflow {
    graf(
        vec![
            n("a", "akun", json!({})),
            n("bf", "bahan", json!({"bahan": "b-file"})),
            n("u", "unggah", json!({})),
            n("bt", "bahan", json!({"bahan": "b-teks"})),
            n("g", "gabung", json!({"templat": "Prompt {a}"})),
            n("ag", "agent", json!({})),
        ],
        vec![
            e("a", "panel", "u", "panel"),
            e("bf", "file", "u", "file"),
            e("u", "panel", "ag", "panel"),
            e("bt", "teks", "g", "a"),
            e("g", "teks", "ag", "instruksi"),
        ],
    )
}

pub(crate) fn state_contoh() -> State {
    state_dengan(&[("b-file", "file"), ("b-teks", "teks")], &[])
}

#[test]
fn kosong_ditolak() {
    let issues = validate(&graf(vec![], vec![]), &State::default()).unwrap_err();
    assert!(codes(&issues, "").contains(&"kosong"));
}

#[test]
fn graf_contoh_lulus() {
    assert_eq!(validate(&contoh(), &state_contoh()).map_err(|i| format!("{i:?}")), Ok(()));
}

#[test]
fn garis_ke_node_hilang() {
    let mut w = contoh();
    w.edges.push(e("a", "panel", "n9", "panel"));
    let issues = validate(&w, &state_contoh()).unwrap_err();
    assert!(codes(&issues, "a").contains(&"garis_rusak"));
}

#[test]
fn jenis_port_beda_ditandai() {
    let mut w = contoh();
    w.edges[1] = e("bt", "teks", "u", "file");
    let issues = validate(&w, &state_contoh()).unwrap_err();
    assert!(codes(&issues, "u").contains(&"jenis_port_beda"));
}

#[test]
fn dua_garis_satu_port() {
    let mut w = contoh();
    w.nodes.push(n("bf2", "bahan", json!({"bahan": "b-file"})));
    w.edges.push(e("bf2", "file", "u", "file"));
    let issues = validate(&w, &state_contoh()).unwrap_err();
    assert!(codes(&issues, "u").contains(&"satu_masukan"));
}

#[test]
fn siklus_ditandai() {
    let w = graf(
        vec![
            n("a", "akun", json!({})),
            n("bf", "bahan", json!({"bahan": "b-file"})),
            n("u1", "unggah", json!({})),
            n("u2", "unggah", json!({})),
        ],
        vec![
            e("a", "panel", "u1", "panel"),
            e("bf", "file", "u1", "file"),
            e("bf", "file", "u2", "file"),
            e("u1", "panel", "u2", "panel"),
            e("u2", "panel", "u1", "panel"),
        ],
    );
    let issues = validate(&w, &state_contoh()).unwrap_err();
    assert!(codes(&issues, "u1").contains(&"siklus"));
    assert!(codes(&issues, "u2").contains(&"siklus"));
    assert!(!codes(&issues, "a").contains(&"siklus"));
}

fn akun_lalu(id: &str, kind: &str, config: Value) -> Workflow {
    graf(vec![n("a", "akun", json!({})), n(id, kind, config)], vec![e("a", "panel", id, "panel")])
}

#[test]
fn show_if_dihormati() {
    let media = akun_lalu("th", "tunggu_hasil", json!({"tunggu": "media"}));
    assert!(validate(&media, &State::default()).is_ok());
    let teks = akun_lalu("th", "tunggu_hasil", json!({"tunggu": "teks"}));
    let issues = validate(&teks, &State::default()).unwrap_err();
    assert_eq!(codes(&issues, "th"), vec!["isian_wajib"]);
}

#[test]
fn angka_di_luar_batas() {
    let issues = validate(&akun_lalu("t", "tunggu", json!({"detik": 0})), &State::default()).unwrap_err();
    assert_eq!(codes(&issues, "t"), vec!["isian_salah"]);
}

#[test]
fn bahan_hilang() {
    let mut w = contoh();
    w.nodes[1].config.insert("bahan".into(), json!("b-hilang"));
    let issues = validate(&w, &state_contoh()).unwrap_err();
    assert_eq!(codes(&issues, "bf"), vec!["rujukan_hilang"]);
}

#[test]
fn bahan_file_ke_teks() {
    let mut w = contoh();
    w.nodes[3].config.insert("bahan".into(), json!("b-file"));
    let issues = validate(&w, &state_contoh()).unwrap_err();
    assert_eq!(codes(&issues, "bt"), vec!["jenis_bahan_salah"]);
}

#[test]
fn dua_akun_ditolak() {
    let mut w = contoh();
    w.nodes.push(n("a2", "akun", json!({})));
    let issues = validate(&w, &state_contoh()).unwrap_err();
    assert_eq!(codes(&issues, ""), vec!["akun_satu"]);
}

#[test]
fn dua_perulangan_ditolak() {
    let mut w = contoh();
    w.nodes.push(n("t1", "tiap_butir", json!({})));
    w.nodes.push(n("t2", "tiap_butir", json!({})));
    let issues = validate(&w, &state_contoh()).unwrap_err();
    assert!(codes(&issues, "").contains(&"perulangan_satu"));
}

#[test]
fn mode_teks_ai_dicek() {
    let mut w = contoh();
    w.nodes.push(n("ai", "teks_ai", json!({"mode": "teks"})));
    w.nodes.push(n("tb", "tiap_butir", json!({})));
    w.edges.push(e("bt", "teks", "ai", "instruksi"));
    w.edges.push(e("ai", "daftar", "tb", "daftar"));
    let issues = validate(&w, &state_contoh()).unwrap_err();
    assert_eq!(codes(&issues, "ai"), vec!["mode_salah"]);
}

#[test]
fn gabung_tanpa_masukan() {
    let mut w = contoh();
    w.edges.retain(|e| e.to != "g");
    let issues = validate(&w, &state_contoh()).unwrap_err();
    assert_eq!(codes(&issues, "g"), vec!["gabung_kosong"]);
}

#[test]
fn jenis_tidak_dikenal_tanpa_panik() {
    let mut w = contoh();
    w.nodes.push(n("x", "node_muse", json!({})));
    let issues = validate(&w, &state_contoh()).unwrap_err();
    assert_eq!(codes(&issues, "x"), vec!["jenis_tidak_dikenal"]);
}
