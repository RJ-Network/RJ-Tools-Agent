//! Built-in workflows. A template is the same graph a user saves; using one copies it, and the copy is the
//! user's to change. References to Bahan stay empty: they are the user's own and filled in on the canvas.

use super::{Edge, Node, Workflow};
use serde_json::{json, Map, Value};

const LIST: [(&str, &str, &str); 2] = [
    ("video_produk", "Video produk", "Unggah foto produk dan model, minta agent membuat video, tunggu, lalu unduh."),
    ("drama_pendek", "Drama pendek, satu episode", "Premis jadi naskah, naskah jadi daftar shot, lalu tiap shot dibuat dan diunduh."),
];

/// Id, name and one line for each template, for the canvas's Templat menu.
pub fn templates_json() -> Value {
    json!(LIST.iter().map(|(id, name, about)| json!({ "id": id, "name": name, "about": about })).collect::<Vec<_>>())
}

fn node(id: &str, kind: &str, column: u32, row: u32, config: Value) -> Node {
    let config: Map<String, Value> = config.as_object().cloned().unwrap_or_default();
    Node { id: id.into(), kind: kind.into(), x: f64::from(column) * 280.0, y: f64::from(row) * 170.0, config }
}

fn wire(from: &str, from_port: &str, to: &str, to_port: &str) -> Edge {
    Edge { from: from.into(), from_port: from_port.into(), to: to.into(), to_port: to_port.into() }
}

pub fn template(id: &str) -> Option<Workflow> {
    let (_, name, _) = LIST.iter().find(|t| t.0 == id)?;
    let empty = || json!({ "bahan": "" });
    let (nodes, edges) = match id {
        "video_produk" => (
            vec![
                node("akun", "akun", 0, 0, json!({})),
                node("produk", "bahan", 0, 1, empty()),
                node("model", "bahan", 1, 1, empty()),
                node("prompt", "bahan", 2, 1, empty()),
                node("unggah_produk", "unggah", 1, 0, json!({})),
                node("unggah_model", "unggah", 2, 0, json!({})),
                node("agent", "agent", 3, 0, json!({})),
                node("tunggu", "tunggu_hasil", 4, 0, json!({ "tunggu": "media", "batas": 600 })),
                node("unduh", "unduh", 5, 0, json!({})),
            ],
            vec![
                wire("akun", "panel", "unggah_produk", "panel"),
                wire("produk", "file", "unggah_produk", "file"),
                wire("unggah_produk", "panel", "unggah_model", "panel"),
                wire("model", "file", "unggah_model", "file"),
                wire("unggah_model", "panel", "agent", "panel"),
                wire("prompt", "teks", "agent", "instruksi"),
                wire("agent", "panel", "tunggu", "panel"),
                wire("tunggu", "panel", "unduh", "panel"),
            ],
        ),
        _ => (
            vec![
                node("premis", "bahan", 0, 0, empty()),
                node("minta_naskah", "gabung", 1, 0, json!({ "templat": "Tulis naskah drama vertikal satu episode (1–3 menit, 9:16) dari premis ini: pembuka, eskalasi, lalu akhir menggantung.\n\nPremis: {a}" })),
                node("naskah", "teks_ai", 2, 0, json!({ "mode": "teks" })),
                node("minta_shot", "gabung", 3, 0, json!({ "templat": "Pecah naskah ini menjadi daftar shot. Satu baris per shot, berisi gambaran visual singkat untuk video 9:16.\n\n{a}" })),
                node("shot", "teks_ai", 4, 0, json!({ "mode": "daftar" })),
                node("tiap", "tiap_butir", 5, 0, json!({ "jeda": 5 })),
                node("gaya", "bahan", 5, 1, empty()),
                node("prompt_shot", "gabung", 6, 1, json!({ "templat": "{a}\n\nGaya: {b}. Jaga tokoh tetap sama dengan gambar acuan." })),
                node("akun", "akun", 0, 2, json!({})),
                node("tokoh", "bahan", 0, 3, empty()),
                node("unggah_tokoh", "unggah", 1, 2, json!({})),
                node("agent", "agent", 7, 2, json!({})),
                node("tunggu", "tunggu_hasil", 8, 2, json!({ "tunggu": "media", "batas": 600 })),
                node("unduh", "unduh", 9, 2, json!({})),
            ],
            vec![
                wire("premis", "teks", "minta_naskah", "a"),
                wire("minta_naskah", "teks", "naskah", "instruksi"),
                wire("naskah", "teks", "minta_shot", "a"),
                wire("minta_shot", "teks", "shot", "instruksi"),
                wire("shot", "daftar", "tiap", "daftar"),
                wire("tiap", "butir", "prompt_shot", "a"),
                wire("gaya", "teks", "prompt_shot", "b"),
                wire("akun", "panel", "unggah_tokoh", "panel"),
                wire("tokoh", "file", "unggah_tokoh", "file"),
                wire("unggah_tokoh", "panel", "agent", "panel"),
                wire("prompt_shot", "teks", "agent", "instruksi"),
                wire("agent", "panel", "tunggu", "panel"),
                wire("tunggu", "panel", "unduh", "panel"),
            ],
        ),
    };
    Some(Workflow { id: String::new(), name: (*name).into(), nodes, edges, updated: 0 })
}
