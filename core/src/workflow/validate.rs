//! Graph checks before a run. Every problem is collected and returned at once, keyed by node id, so the
//! canvas can mark all broken nodes together instead of one per attempt.

use super::catalog::{def, NodeDef};
use super::{Edge, PortKind, Workflow, MAX_NODES};
use crate::store::State;
use serde::Serialize;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet, HashMap};

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Issue {
    pub code: &'static str,
    pub message: String,
}

/// Node id -> its problems. Problems of the whole workflow use the key "".
pub type Issues = BTreeMap<String, Vec<Issue>>;

fn push(issues: &mut Issues, key: &str, code: &'static str, message: String) {
    issues.entry(key.to_string()).or_default().push(Issue { code, message });
}

fn kind_name(kind: PortKind) -> &'static str {
    match kind {
        PortKind::Teks => "teks",
        PortKind::File => "file",
        PortKind::Panel => "panel",
        PortKind::Daftar => "daftar",
    }
}

fn is_empty(value: &Value) -> bool {
    match value {
        Value::Null => true,
        Value::String(s) => s.trim().is_empty(),
        _ => false,
    }
}

/// Whether the workflow may run now, with the first problem as the message: what a run and the Jalankan
/// command check before anything is recorded.
pub fn ready(w: &Workflow, state: &State) -> Result<(), String> {
    validate(w, state).map_err(|issues| {
        let first = issues.values().flatten().next().map_or_else(|| "graf tidak valid.".to_string(), |i| i.message.clone());
        format!("Workflow belum siap: {first}")
    })
}

pub fn validate(w: &Workflow, state: &State) -> Result<(), Issues> {
    let mut issues = Issues::new();
    // Every later check looks nodes up by id, so two nodes sharing one would be checked against each other's
    // definition, and the run order would count their wires wrongly.
    let mut seen = BTreeSet::new();
    for n in &w.nodes {
        if !seen.insert(n.id.as_str()) {
            push(&mut issues, &n.id, "id_ganda", "Id node ini dipakai lebih dari satu node.".into());
        }
    }
    let defs: HashMap<&str, NodeDef> = w.nodes.iter().filter_map(|n| def(&n.kind).map(|d| (n.id.as_str(), d))).collect();

    if w.nodes.len() > MAX_NODES {
        push(&mut issues, "", "terlalu_banyak", format!("Workflow paling banyak berisi {MAX_NODES} node."));
    }
    if !defs.values().any(|d| d.action) {
        push(&mut issues, "", "kosong", "Workflow belum punya node aksi.".into());
    }
    if w.nodes.iter().filter(|n| n.kind == "akun").count() != 1 {
        push(&mut issues, "", "akun_satu", "Workflow butuh tepat satu node Akun.".into());
    }
    if w.nodes.iter().filter(|n| n.kind == "tiap_butir").count() > 1 {
        push(&mut issues, "", "perulangan_satu", "Workflow hanya boleh punya satu node Untuk tiap butir.".into());
    }
    for n in w.nodes.iter().filter(|n| !defs.contains_key(n.id.as_str())) {
        push(&mut issues, &n.id, "jenis_tidak_dikenal", format!("Jenis node \"{}\" tidak dikenal.", n.kind));
    }

    // Wires whose both ends exist; the others are reported once, on whichever end still exists.
    let mut wires: Vec<&Edge> = Vec::new();
    for edge in &w.edges {
        let from = defs.get(edge.from.as_str()).and_then(|d| d.outputs.iter().find(|p| p.name == edge.from_port));
        let to = defs.get(edge.to.as_str()).and_then(|d| d.inputs.iter().find(|p| p.name == edge.to_port));
        match (from, to) {
            (Some(from), Some(to)) => {
                if from.kind != to.kind {
                    let message = format!("Garis ke port {}: jenis {} tidak cocok dengan {}.", to.label, kind_name(from.kind), kind_name(to.kind));
                    push(&mut issues, &edge.to, "jenis_port_beda", message);
                } else {
                    wires.push(edge);
                }
            }
            _ => {
                let message = "Garis menunjuk node atau port yang tidak ada.".to_string();
                let ends: Vec<&str> = [edge.from.as_str(), edge.to.as_str()].into_iter().filter(|id| defs.contains_key(id)).collect();
                for id in if ends.is_empty() { vec![""] } else { ends } {
                    push(&mut issues, id, "garis_rusak", message.clone());
                }
            }
        }
    }

    let mut incoming: BTreeMap<(&str, &str), usize> = BTreeMap::new();
    for edge in &wires {
        *incoming.entry((edge.to.as_str(), edge.to_port.as_str())).or_default() += 1;
    }
    let used: BTreeSet<(&str, &str)> = wires.iter().map(|e| (e.from.as_str(), e.from_port.as_str())).collect();

    for n in &w.nodes {
        let Some(d) = defs.get(n.id.as_str()) else { continue };
        for p in &d.inputs {
            match incoming.get(&(n.id.as_str(), p.name)).copied().unwrap_or(0) {
                0 if p.required => push(&mut issues, &n.id, "port_wajib", format!("Port {} wajib disambungkan.", p.label)),
                c if c > 1 => push(&mut issues, &n.id, "satu_masukan", format!("Port {} hanya boleh menerima satu garis.", p.label)),
                _ => {}
            }
        }
        if n.kind == "gabung" && !d.inputs.iter().any(|p| incoming.contains_key(&(n.id.as_str(), p.name))) {
            push(&mut issues, &n.id, "gabung_kosong", "Sambungkan paling sedikit satu teks ke Gabung teks.".into());
        }

        let value = |name: &str| -> Value {
            let default = d.fields.iter().find(|f| f.name == name).map(|f| f.default.clone()).unwrap_or(Value::Null);
            n.config.get(name).cloned().unwrap_or(default)
        };
        for f in &d.fields {
            if let Some((field, wanted)) = f.show_if {
                if value(field).as_str() != Some(wanted) {
                    continue;
                }
            }
            let v = value(f.name);
            if is_empty(&v) {
                if f.required {
                    push(&mut issues, &n.id, "isian_wajib", format!("Isian {} wajib diisi.", f.label));
                }
                continue;
            }
            match f.kind {
                "angka" => {
                    let (min, max) = (f.min.unwrap_or(i64::MIN), f.max.unwrap_or(i64::MAX));
                    if !v.as_i64().is_some_and(|x| (min..=max).contains(&x)) {
                        push(&mut issues, &n.id, "isian_salah", format!("Isian {} harus angka {min} sampai {max}.", f.label));
                    }
                }
                "pilihan" if !v.as_str().is_some_and(|s| f.options.contains(&s)) => {
                    push(&mut issues, &n.id, "isian_salah", format!("Isian {}: pilihan tidak dikenal.", f.label));
                }
                "bahan" => match v.as_str().map(|id| state.material(id)) {
                    Some(Ok(m)) => {
                        let wrong = if m.kind == "file" { "teks" } else { "file" };
                        if used.contains(&(n.id.as_str(), wrong)) {
                            let message = format!("Bahan \"{}\" berjenis {}, tidak bisa keluar lewat port {}.", m.name, m.kind, wrong);
                            push(&mut issues, &n.id, "jenis_bahan_salah", message);
                        }
                    }
                    _ => push(&mut issues, &n.id, "rujukan_hilang", format!("Isian {}: bahan tidak ada lagi.", f.label)),
                },
                "rekaman" if !v.as_str().is_some_and(|id| state.recording(id).is_ok()) => {
                    push(&mut issues, &n.id, "rujukan_hilang", format!("Isian {}: skrip rekaman tidak ada lagi.", f.label));
                }
                _ => {}
            }
        }
        if n.kind == "teks_ai" {
            let mode = value("mode");
            let wrong = if mode.as_str() == Some("daftar") { "teks" } else { "daftar" };
            if used.contains(&(n.id.as_str(), wrong)) {
                push(&mut issues, &n.id, "mode_salah", format!("Port {wrong} hanya terpakai bila Mode bernilai {wrong}."));
            }
        }
    }

    for id in cycle_nodes(w, &wires) {
        push(&mut issues, id, "siklus", "Node ini berada di putaran; garis tidak boleh kembali ke node sebelumnya.".into());
    }

    if issues.is_empty() {
        Ok(())
    } else {
        Err(issues)
    }
}

/// Nodes on any cycle, found by a three-colour DFS: a wire to a node still on the stack closes a cycle, and
/// every node from that node to the top of the stack is on it.
fn cycle_nodes<'a>(w: &'a Workflow, wires: &[&'a Edge]) -> BTreeSet<&'a str> {
    let mut next: HashMap<&str, Vec<&str>> = HashMap::new();
    for e in wires {
        next.entry(e.from.as_str()).or_default().push(e.to.as_str());
    }
    #[derive(Clone, Copy, PartialEq)]
    enum Colour {
        White,
        Grey,
        Black,
    }
    let mut colour: HashMap<&str, Colour> = w.nodes.iter().map(|n| (n.id.as_str(), Colour::White)).collect();
    let mut found = BTreeSet::new();

    fn visit<'a>(id: &'a str, next: &HashMap<&'a str, Vec<&'a str>>, colour: &mut HashMap<&'a str, Colour>, stack: &mut Vec<&'a str>, found: &mut BTreeSet<&'a str>) {
        colour.insert(id, Colour::Grey);
        stack.push(id);
        for &to in next.get(id).into_iter().flatten() {
            match colour.get(to).copied() {
                Some(Colour::White) => visit(to, next, colour, stack, found),
                Some(Colour::Grey) => {
                    let at = stack.iter().rposition(|s| *s == to).unwrap_or(0);
                    found.extend(stack[at..].iter().copied());
                }
                _ => {}
            }
        }
        stack.pop();
        colour.insert(id, Colour::Black);
    }

    for n in &w.nodes {
        if colour.get(n.id.as_str()) == Some(&Colour::White) {
            visit(&n.id, &next, &mut colour, &mut Vec::new(), &mut found);
        }
    }
    found
}
