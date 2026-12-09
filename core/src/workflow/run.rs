//! What flows between nodes during a run, and the run log that lets a stopped run resume. Pure rules only:
//! the app does what touches a panel (`app/src/workflow.rs`).

use super::plan::{Plan, Step};
use super::Workflow;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeMap;

/// The run log of one workflow task, per account. Saved with the task after every node, so a run that
/// stopped (failure, Stop, app closed) resumes where it stopped.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Progress {
    pub accounts: BTreeMap<String, Log>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Log {
    pub done: Vec<Step>,
    /// Outputs by step key (`key`), then port name.
    pub outputs: BTreeMap<String, Map<String, Value>>,
    /// Items of the Untuk tiap butir list, once it has run.
    pub items: Option<usize>,
    /// The node running now, for the canvas highlight.
    pub current: Option<String>,
    pub failed: Option<Failure>,
    pub finished: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Failure {
    pub node: String,
    pub item: Option<usize>,
    pub message: String,
}

/// "n" for a node that runs once, "n#2" for item 2 of a loop body node.
pub fn key(step: &Step) -> String {
    match step.1 {
        Some(i) => format!("{}#{i}", step.0),
        None => step.0.clone(),
    }
}

/// The value on each connected input port of `node`, from what its sources gave. A source in the loop body
/// gave one value per item, so the same item's value is taken; the loop node's `butir` gives item `item`.
pub fn inputs(w: &Workflow, plan: &Plan, node: &str, item: Option<usize>, log: &Log) -> Map<String, Value> {
    let each = plan.each.as_ref();
    let in_body = |id: &str| each.is_some_and(|e| e.body.iter().any(|b| b == id));
    let mut out = Map::new();
    for edge in w.edges.iter().filter(|e| e.to == node) {
        let value = if each.is_some_and(|e| e.node == edge.from) && edge.from_port == "butir" {
            item.and_then(|i| log.outputs.get(&edge.from).and_then(|o| o.get("butir")).and_then(|l| l.get(i)).cloned())
        } else {
            let source = (edge.from.clone(), if in_body(&edge.from) { item } else { None });
            log.outputs.get(&key(&source)).and_then(|o| o.get(&edge.from_port)).cloned()
        };
        if let Some(value) = value {
            out.insert(edge.to_port.clone(), value);
        }
    }
    out
}

/// Gabung teks: `{a}`…`{d}` become the text on that input; an input with no wire becomes empty.
/// Other braces stay as typed, so a prompt may still contain them.
pub fn fill(template: &str, inputs: &Map<String, Value>) -> String {
    ["a", "b", "c", "d"].iter().fold(template.to_string(), |text, port| {
        text.replace(&format!("{{{port}}}"), inputs.get(*port).and_then(Value::as_str).unwrap_or(""))
    })
}

/// Teks AI in list mode: one item per non-empty line, without the bullet or number a model tends to add.
pub fn split_list(text: &str) -> Vec<String> {
    text.lines()
        .map(|line| {
            let line = line.trim();
            let line = line.strip_prefix("- ").or_else(|| line.strip_prefix("* ")).unwrap_or(line);
            let digits = line.chars().take_while(char::is_ascii_digit).count();
            let rest = &line[digits..];
            match (digits > 0, rest.strip_prefix(". ").or_else(|| rest.strip_prefix(") "))) {
                (true, Some(rest)) => rest.trim().to_string(),
                _ => line.to_string(),
            }
        })
        .filter(|line| !line.is_empty())
        .collect()
}

fn elements(snapshot: &Value) -> impl DoubleEndedIterator<Item = &Value> {
    snapshot["elements"].as_array().map(Vec::as_slice).unwrap_or_default().iter().filter(|e| e["disabled"] != Value::Bool(true))
}

fn id(element: &Value) -> String {
    element["element"].as_str().unwrap_or_default().to_string()
}

/// Unggah file: the one file field of the page, hidden ones included. Guessing between two could upload
/// a file into the wrong field, so two or none is an error.
pub fn pick_file_input(snapshot: &Value) -> Result<String, String> {
    let files: Vec<&Value> = elements(snapshot).filter(|e| e["tag"] == "input" && e["type"] == "file").collect();
    match files.as_slice() {
        [one] => Ok(id(one)),
        [] => Err("Kolom file tidak ada di halaman ini.".into()),
        _ => Err("Ada lebih dari satu kolom file di halaman ini; node tidak menebak.".into()),
    }
}

/// Unduh: the newest real download link; without one, the last link or button named for downloading.
/// What an Agent node may do: page commands in its own panel only, and upload only the file wired to it, so
/// text on a page cannot steer it into sending another local file to the site.
pub fn agent_may(tool: &str, panel: &str, args: &Value, account: &str, file: Option<&str>) -> Result<(), &'static str> {
    const PAGE: [&str; 10] = ["snapshot", "screenshot", "wait_for", "media_info", "click", "type", "press", "navigate", "upload_file", "download"];
    if !PAGE.contains(&tool) || panel != account {
        return Err("Node Agent hanya boleh memakai perintah halaman di panelnya sendiri.");
    }
    if tool == "upload_file" && (file.is_none() || args["path"].as_str() != file) {
        return Err("Node Agent hanya boleh mengunggah file yang disambungkan ke node ini.");
    }
    Ok(())
}

pub fn pick_download(snapshot: &Value) -> Result<String, String> {
    let named = |e: &&Value| {
        let name = e["name"].as_str().unwrap_or_default().to_lowercase();
        (e["tag"] == "a" || e["tag"] == "button") && (name.contains("unduh") || name.contains("download"))
    };
    elements(snapshot)
        .rev()
        .find(|e| e["download"] == Value::Bool(true))
        .or_else(|| elements(snapshot).rev().find(named))
        .map(id)
        .ok_or_else(|| "Tidak ada tautan atau tombol unduh di halaman ini.".into())
}

/// Skrip rekaman: the text wired to `teks1`…`teks3` replaces what the recording typed from its 1st…3rd
/// Bahan (in the recording's own order); an unwired one keeps the Bahan, through `fallback`.
pub fn substitute(steps: &mut [Value], materials: &[String], texts: &[Option<String>; 3], fallback: impl Fn(&str) -> Option<String>) {
    for step in steps.iter_mut() {
        let Some(material) = step["material"].as_str().map(str::to_string) else { continue };
        let wired = materials.iter().position(|m| *m == material).and_then(|i| texts.get(i)).cloned().flatten();
        if let Some(value) = wired.or_else(|| fallback(&material)) {
            step["value"] = Value::String(value);
        }
    }
}
