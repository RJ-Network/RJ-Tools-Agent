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

// --- Task 4: plan and next ---

use plan::{next, plan, Step};
use std::collections::BTreeSet;

fn position(nodes: &[String], id: &str) -> usize {
    nodes.iter().position(|n| n == id).unwrap_or_else(|| panic!("{id} missing"))
}

/// The short-drama template from the spec, with test ids.
fn drama() -> Workflow {
    graf(
        vec![
            n("premis", "bahan", json!({"bahan": "b-teks"})),
            n("naskah", "teks_ai", json!({"mode": "teks"})),
            n("shot", "teks_ai", json!({"mode": "daftar"})),
            n("tiap", "tiap_butir", json!({})),
            n("gaya", "bahan", json!({"bahan": "b-teks"})),
            n("gabung", "gabung", json!({"templat": "{a} {b}"})),
            n("akun", "akun", json!({})),
            n("tokoh", "bahan", json!({"bahan": "b-file"})),
            n("unggah", "unggah", json!({})),
            n("agent", "agent", json!({})),
            n("tunggu_hasil", "tunggu_hasil", json!({})),
            n("unduh", "unduh", json!({})),
        ],
        vec![
            e("premis", "teks", "naskah", "instruksi"),
            e("naskah", "teks", "shot", "instruksi"),
            e("shot", "daftar", "tiap", "daftar"),
            e("tiap", "butir", "gabung", "a"),
            e("gaya", "teks", "gabung", "b"),
            e("akun", "panel", "unggah", "panel"),
            e("tokoh", "file", "unggah", "file"),
            e("unggah", "panel", "agent", "panel"),
            e("gabung", "teks", "agent", "instruksi"),
            e("agent", "panel", "tunggu_hasil", "panel"),
            e("tunggu_hasil", "panel", "unduh", "panel"),
        ],
    )
}

#[test]
fn drama_valid() {
    assert_eq!(validate(&drama(), &state_contoh()).map_err(|i| format!("{i:?}")), Ok(()));
}

#[test]
fn urutan_topologis() {
    let w = contoh();
    let p = plan(&w);
    assert!(p.each.is_none());
    assert_eq!(p.before.len(), w.nodes.len());
    for edge in &w.edges {
        assert!(position(&p.before, &edge.from) < position(&p.before, &edge.to), "{} before {}", edge.from, edge.to);
    }
}

#[test]
fn seri_diputus_posisi() {
    let mut bawah = n("a", "bahan", json!({}));
    bawah.y = 10.0;
    let atas = n("b", "bahan", json!({}));
    assert_eq!(plan(&graf(vec![bawah, atas], vec![])).before, vec!["b", "a"]);
}

#[test]
fn badan_perulangan() {
    let p = plan(&drama());
    let each = p.each.unwrap();
    assert_eq!(each.node, "tiap");
    assert_eq!(each.body, vec!["gabung", "agent", "tunggu_hasil", "unduh"]);
    for id in ["akun", "unggah", "naskah", "shot", "tiap", "premis", "gaya", "tokoh"] {
        assert!(p.before.iter().any(|b| b == id), "{id}");
    }
    assert!(position(&p.before, "naskah") < position(&p.before, "shot"));
}

fn semua_sebelum(p: &plan::Plan) -> BTreeSet<Step> {
    p.before.iter().map(|id| (id.clone(), None)).collect()
}

#[test]
fn lanjut_dari_gagal() {
    let p = plan(&drama());
    let mut done = semua_sebelum(&p);
    done.insert(("gabung".into(), Some(0)));
    done.insert(("agent".into(), Some(0)));
    assert_eq!(next(&p, &done, Some(3)), Some(("tunggu_hasil".into(), Some(0))));
}

#[test]
fn butir_berikut() {
    let p = plan(&drama());
    let mut done = semua_sebelum(&p);
    for id in &p.each.as_ref().unwrap().body {
        done.insert((id.clone(), Some(0)));
    }
    assert_eq!(next(&p, &done, Some(3)), Some(("gabung".into(), Some(1))));
}

#[test]
fn daftar_kosong_selesai() {
    let p = plan(&drama());
    assert_eq!(next(&p, &semua_sebelum(&p), Some(0)), None);
}

#[test]
fn awal_jalan_mulai_dari_before() {
    let p = plan(&drama());
    assert_eq!(next(&p, &BTreeSet::new(), None), Some((p.before[0].clone(), None)));
}

#[test]
fn id_ganda_ditolak() {
    let mut w = contoh();
    w.nodes.push(n("bt", "bahan", json!({"bahan": "b-teks"})));
    let issues = validate(&w, &state_contoh()).unwrap_err();
    assert!(codes(&issues, "bt").contains(&"id_ganda"), "{issues:?}");
}

fn log_with(outputs: Value) -> run::Log {
    run::Log { outputs: serde_json::from_value(outputs).unwrap(), ..Default::default() }
}

#[test]
fn masukan_dari_sumber() {
    let w = graf(
        vec![n("b", "bahan", json!({})), n("g", "gabung", json!({}))],
        vec![e("b", "teks", "g", "a"), e("b", "teks", "g", "c")],
    );
    let ins = run::inputs(&w, &plan::plan(&w), "g", None, &log_with(json!({"b": {"teks": "halo"}})));
    assert_eq!(Value::Object(ins), json!({"a": "halo", "c": "halo"}));
}

#[test]
fn masukan_butir_sama() {
    let w = graf(
        vec![n("t", "tiap_butir", json!({})), n("g", "gabung", json!({})), n("h", "gabung", json!({}))],
        vec![e("t", "butir", "g", "a"), e("g", "teks", "h", "b")],
    );
    let p = plan::plan(&w);
    let log = log_with(json!({"t": {"butir": ["x", "y"]}, "g#1": {"teks": "Y"}}));
    assert_eq!(Value::Object(run::inputs(&w, &p, "g", Some(1), &log)), json!({"a": "y"}));
    assert_eq!(Value::Object(run::inputs(&w, &p, "h", Some(1), &log)), json!({"b": "Y"}));
    assert_eq!(Value::Object(run::inputs(&w, &p, "h", Some(0), &log)), json!({}), "item 0 not run yet");
    assert_eq!(run::key(&("g".into(), Some(1))), "g#1");
    assert_eq!(run::key(&("g".into(), None)), "g");
}

#[test]
fn isi_templat() {
    let ins = serde_json::from_value(json!({"a": "Shot 1", "c": "anime"})).unwrap();
    assert_eq!(run::fill("{a}, gaya {c}.{b} {x}", &ins), "Shot 1, gaya anime. {x}");
}

#[test]
fn pecah_daftar() {
    assert_eq!(run::split_list("1. Satu\n\n- Dua\n  3) Tiga \n* Empat\n10. Lima"), vec!["Satu", "Dua", "Tiga", "Empat", "Lima"]);
}

#[test]
fn pilih_kolom_file() {
    let snap = |els: Value| json!({ "elements": els });
    let file = |id: &str| json!({"element": id, "tag": "input", "type": "file", "name": ""});
    assert_eq!(run::pick_file_input(&snap(json!([{"element": "e1", "tag": "button"}, file("e2")]))).unwrap(), "e2");
    let mut off = file("e3");
    off["disabled"] = json!(true);
    assert_eq!(run::pick_file_input(&snap(json!([file("e2"), off]))).unwrap(), "e2", "a disabled one does not count");
    assert!(run::pick_file_input(&snap(json!([file("e2"), file("e4")]))).unwrap_err().contains("lebih dari satu"));
    assert!(run::pick_file_input(&snap(json!([]))).unwrap_err().contains("tidak ada"));
}

#[test]
fn pilih_unduhan() {
    let snap = |els: Value| json!({ "elements": els });
    let els = json!([
        {"element": "e1", "tag": "a", "download": true, "name": "lama"},
        {"element": "e2", "tag": "button", "name": "Unduh"},
        {"element": "e3", "tag": "a", "download": true, "name": "baru"},
    ]);
    assert_eq!(run::pick_download(&snap(els)).unwrap(), "e3", "a real download link wins, the newest one");
    let named = json!([{"element": "e1", "tag": "button", "name": "Download video"}, {"element": "e2", "tag": "div", "name": "Unduh"}, {"element": "e5", "tag": "a", "name": "Unduh HD"}]);
    assert_eq!(run::pick_download(&snap(named)).unwrap(), "e5");
    assert!(run::pick_download(&snap(json!([{"element": "e1", "tag": "button", "name": "Kirim"}]))).unwrap_err().contains("Tidak ada"));
}

#[test]
fn ganti_bahan_rekaman() {
    let mut steps = vec![json!({"material": "m1", "value": "lama"}), json!({"material": "m2", "value": "x"}), json!({"type": "click"}), json!({"material": "m1"})];
    run::substitute(&mut steps, &["m1".into(), "m2".into()], &[Some("baru".into()), None, None], |m| Some(format!("cadangan-{m}")));
    assert_eq!(steps[0]["value"], "baru");
    assert_eq!(steps[1]["value"], "cadangan-m2");
    assert_eq!(steps[2], json!({"type": "click"}));
    assert_eq!(steps[3]["value"], "baru");
}

#[test]
fn templat_hanya_kurang_rujukan() {
    let list = templates::templates_json();
    let ids: Vec<&str> = list.as_array().unwrap().iter().map(|t| t["id"].as_str().unwrap()).collect();
    assert_eq!(ids, ["video_produk", "drama_pendek"]);
    for id in ids {
        let mut s = crate::store::State::default();
        let w = s.add_workflow_template(id, 1).unwrap();
        let w = s.workflow(&w).unwrap();
        assert!(w.nodes.iter().all(|n| n.config.get("bahan").is_none_or(|v| v == "")), "{id}: references stay empty");
        let issues = validate(w, &s).unwrap_err();
        for (node, list) in &issues {
            let kind = &w.nodes.iter().find(|n| &n.id == node).unwrap().kind;
            assert!(kind == "bahan" && list.iter().all(|i| i.code == "isian_wajib"), "{id}: {node} {list:?}");
        }
    }
    assert!(crate::store::State::default().add_workflow_template("tidak_ada", 1).is_err());
}

#[test]
fn drama_mengulang_shot_dan_mengunggah_tokoh_sekali() {
    let w = templates::template("drama_pendek").unwrap();
    let p = plan::plan(&w);
    let each = p.each.as_ref().unwrap();
    let kind = |id: &String| w.nodes.iter().find(|n| &n.id == id).unwrap().kind.as_str();
    assert_eq!(each.body.iter().map(kind).collect::<Vec<_>>(), ["gabung", "agent", "tunggu_hasil", "unduh"]);
    assert!(p.before.iter().any(|id| kind(id) == "unggah"), "the character picture is uploaded once, before the shots");
}

#[test]
fn agent_hanya_unggah_file_yang_disambung() {
    let up = |path: &str| json!({ "panel": "p1", "path": path });
    assert!(run::agent_may("click", "p1", &json!({ "panel": "p1" }), "p1", None).is_ok());
    assert!(run::agent_may("click", "p2", &json!({ "panel": "p2" }), "p1", None).is_err(), "another panel");
    assert!(run::agent_may("list_panels", "p1", &json!({}), "p1", None).is_err(), "not a page command");
    assert!(run::agent_may("upload_file", "p1", &up("C:/x/kaos.png"), "p1", None).is_err(), "no file wired: no upload");
    assert!(run::agent_may("upload_file", "p1", &up("C:/x/kaos.png"), "p1", Some("C:/x/kaos.png")).is_ok());
    assert!(run::agent_may("upload_file", "p1", &up("C:/Users/a/.ssh/id_rsa"), "p1", Some("C:/x/kaos.png")).is_err(), "a page cannot pick the file");
}

#[test]
fn siap_jalan_atau_pesan_masalah_pertama() {
    assert_eq!(super::validate::ready(&contoh(), &state_contoh()), Ok(()));
    let why = super::validate::ready(&graf(vec![], vec![]), &State::default()).unwrap_err();
    assert!(why.starts_with("Workflow belum siap: "), "{why}");
}
