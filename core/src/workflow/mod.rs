//! Workflow: a graph of nodes the user wires on a canvas and runs in account panels.
//! This module owns the stored shape and its rules; it knows nothing about the canvas library or the panels.

pub mod catalog;
pub mod plan;
pub mod run;
pub mod templates;
pub mod validate;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

pub const MAX_WORKFLOWS: usize = 30;
pub const MAX_NODES: usize = 100;
/// Longest workflow name, in characters. The canvas and the dialogs read it from the state.
pub const NAME_MAX: usize = 40;

/// Our own stored shape, not the canvas library's export, so `core` never depends on that library.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Workflow {
    pub id: String,
    pub name: String,
    pub nodes: Vec<Node>,
    pub edges: Vec<Edge>,
    pub updated: u64,
}

/// One node. `kind` names its definition in the catalog; `config` holds the values of its fields.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Node {
    pub id: String,
    pub kind: String,
    pub x: f64,
    pub y: f64,
    pub config: Map<String, Value>,
}

/// A wire from an output port of one node to an input port of another.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Edge {
    pub from: String,
    pub from_port: String,
    pub to: String,
    pub to_port: String,
}

/// What a port carries. A wire may only join ports of the same kind.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum PortKind {
    Teks,
    File,
    Panel,
    Daftar,
}

#[cfg(test)]
mod tests;
