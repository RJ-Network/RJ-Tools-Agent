//! The node catalog: every kind of node as data. The canvas draws nodes, ports and forms from this list,
//! so adding a feature means adding one definition here, not a component in the interface.

use super::PortKind;
use serde_json::{json, Value};

pub struct PortDef {
    pub name: &'static str,
    pub label: &'static str,
    pub kind: PortKind,
    pub required: bool,
}

/// One config field. `kind`: "teks", "teks_panjang", "angka", "pilihan", "bahan" or "rekaman".
/// `show_if`: the field only applies while another field of the same node has that value.
pub struct FieldDef {
    pub name: &'static str,
    pub label: &'static str,
    pub kind: &'static str,
    pub default: Value,
    pub required: bool,
    pub options: &'static [&'static str],
    pub min: Option<i64>,
    pub max: Option<i64>,
    pub show_if: Option<(&'static str, &'static str)>,
}

/// `group`: "Masukan", "Olah" or "Aksi". `action`: the node acts in a panel, so it passes `panel` along.
pub struct NodeDef {
    pub kind: &'static str,
    pub label: &'static str,
    pub group: &'static str,
    pub action: bool,
    pub inputs: Vec<PortDef>,
    pub outputs: Vec<PortDef>,
    pub fields: Vec<FieldDef>,
}

fn port(name: &'static str, label: &'static str, kind: PortKind, required: bool) -> PortDef {
    PortDef { name, label, kind, required }
}

fn field(name: &'static str, label: &'static str, kind: &'static str, default: Value, required: bool) -> FieldDef {
    FieldDef { name, label, kind, default, required, options: &[], min: None, max: None, show_if: None }
}

fn number(name: &'static str, label: &'static str, default: i64, min: i64, max: i64) -> FieldDef {
    FieldDef { min: Some(min), max: Some(max), ..field(name, label, "angka", json!(default), false) }
}

fn choice(name: &'static str, label: &'static str, options: &'static [&'static str], default: &str) -> FieldDef {
    FieldDef { options, ..field(name, label, "pilihan", json!(default), false) }
}

fn panel_in() -> PortDef {
    port("panel", "Panel", PortKind::Panel, true)
}

fn panel_out() -> PortDef {
    port("panel", "Panel", PortKind::Panel, false)
}

/// Retry fields shared by the action nodes that can fail on a page.
fn retry() -> [FieldDef; 2] {
    [number("coba_lagi", "Coba lagi", 0, 0, 3), number("jeda_coba", "Jeda sebelum coba lagi (detik)", 5, 0, 60)]
}

fn node(kind: &'static str, label: &'static str, group: &'static str, inputs: Vec<PortDef>, outputs: Vec<PortDef>, fields: Vec<FieldDef>) -> NodeDef {
    NodeDef { kind, label, group, action: group == "Aksi", inputs, outputs, fields }
}

pub fn catalog() -> Vec<NodeDef> {
    use PortKind::{Daftar, File, Panel, Teks};
    let text = |name, label| port(name, label, Teks, false);
    vec![
        node("bahan", "Bahan", "Masukan", vec![], vec![text("teks", "Teks"), port("file", "File", File, false)],
            vec![field("bahan", "Bahan", "bahan", json!(""), true)]),
        node("gabung", "Gabung teks", "Olah", vec![text("a", "A"), text("b", "B"), text("c", "C"), text("d", "D")],
            vec![text("teks", "Teks")], vec![field("templat", "Templat", "teks_panjang", json!(""), true)]),
        node("akun", "Akun", "Masukan", vec![], vec![port("panel", "Panel", Panel, false)], vec![]),
        node("unggah", "Unggah file", "Aksi", vec![panel_in(), port("file", "File", File, true)], vec![panel_out()],
            retry().into()),
        node("rekaman", "Skrip rekaman", "Aksi", vec![panel_in(), text("teks1", "Teks 1"), text("teks2", "Teks 2"), text("teks3", "Teks 3")],
            vec![panel_out()], [field("rekaman", "Skrip rekaman", "rekaman", json!(""), true)].into_iter().chain(retry()).collect()),
        node("agent", "Agent", "Aksi",
            vec![panel_in(), port("instruksi", "Instruksi", Teks, true), port("file", "File", File, false), text("teks", "Teks")],
            vec![panel_out(), text("jawaban", "Jawaban")], retry().into()),
        // Tunggu only sleeps, so it cannot fail and takes no retry fields.
        node("tunggu", "Tunggu", "Aksi", vec![panel_in()], vec![panel_out()], vec![number("detik", "Detik", 5, 1, 600)]),
        node("teks_ai", "Teks AI", "Olah", vec![port("instruksi", "Instruksi", Teks, true), text("teks", "Teks")],
            vec![text("teks", "Teks"), port("daftar", "Daftar", Daftar, false)], vec![choice("mode", "Mode", &["teks", "daftar"], "teks")]),
        node("tiap_butir", "Untuk tiap butir", "Olah", vec![port("daftar", "Daftar", Daftar, true)], vec![text("butir", "Butir")],
            vec![number("jeda", "Jeda antar butir (detik)", 5, 0, 600)]),
        node("tunggu_hasil", "Tunggu hasil", "Aksi", vec![panel_in()], vec![panel_out()],
            [
                choice("tunggu", "Tunggu", &["teks", "media"], "media"),
                FieldDef { show_if: Some(("tunggu", "teks")), ..field("teks", "Teks yang ditunggu", "teks", json!(""), true) },
                number("batas", "Batas waktu (detik)", 300, 10, 1800),
            ]
            .into_iter()
            .chain(retry())
            .collect()),
        node("unduh", "Unduh", "Aksi", vec![panel_in()], vec![panel_out(), port("file", "File", File, false)], retry().into()),
    ]
}

pub fn def(kind: &str) -> Option<NodeDef> {
    catalog().into_iter().find(|d| d.kind == kind)
}

fn port_json(p: &PortDef) -> Value {
    json!({"name": p.name, "label": p.label, "kind": p.kind, "required": p.required})
}

/// The catalog for the interface, camelCase like the rest of the app's JSON.
pub fn catalog_json() -> Value {
    catalog()
        .iter()
        .map(|d| {
            json!({
                "kind": d.kind, "label": d.label, "group": d.group, "action": d.action,
                "inputs": d.inputs.iter().map(port_json).collect::<Vec<_>>(),
                "outputs": d.outputs.iter().map(port_json).collect::<Vec<_>>(),
                "fields": d.fields.iter().map(|f| json!({
                    "name": f.name, "label": f.label, "kind": f.kind, "default": f.default, "required": f.required,
                    "options": f.options, "min": f.min, "max": f.max,
                    "showIf": f.show_if.map(|(field, value)| json!({"field": field, "value": value})),
                })).collect::<Vec<_>>(),
            })
        })
        .collect()
}
