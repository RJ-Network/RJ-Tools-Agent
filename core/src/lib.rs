//! RJ Tools core: accounts, layouts, downloads, the agent gate and the safety rules for panels.
//! No Tauri, no web engine and no knowledge of any particular site lives here.

pub mod agent_llm;
pub mod agentlog;
pub mod csv;
pub mod downloads;
pub mod gate;
pub mod mcp;
pub mod policy;
pub mod protocol;
pub mod sites;
pub mod store;
pub mod workflow;

/// The named pipe of the app instance that owns `data_dir`. App and adapters must agree on it.
pub fn agent_pipe_name(data_dir: &std::path::Path) -> String {
    // FNV-1a of the lower-cased path: stable across builds, short enough for any folder.
    let hash = data_dir.to_string_lossy().to_lowercase().replace('/', "\\").trim_end_matches('\\').bytes()
        .fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3));
    format!(r"\\.\pipe\rj-tools-agent-{hash:016x}")
}
