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
