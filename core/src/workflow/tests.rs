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
