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

/// The data folder the app uses: `data_dir` in `settings.json` under `boot` (`%LOCALAPPDATA%\RJTools`), else `boot`.
/// Adapters must follow a moved data folder, or they look for the wrong pipe.
pub fn data_dir_of(boot: &std::path::Path) -> std::path::PathBuf {
    std::fs::read_to_string(boot.join("settings.json")).ok()
        .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
        .and_then(|s| s["data_dir"].as_str().map(std::path::PathBuf::from))
        .unwrap_or_else(|| boot.to_path_buf())
}

/// The named pipe of the app instance that owns `data_dir`. App and adapters must agree on it.
pub fn agent_pipe_name(data_dir: &std::path::Path) -> String {
    // FNV-1a of the lower-cased path: stable across builds, short enough for any folder.
    let hash = data_dir.to_string_lossy().to_lowercase().replace('/', "\\").trim_end_matches('\\').bytes()
        .fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3));
    format!(r"\\.\pipe\rj-tools-agent-{hash:016x}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn data_dir_follows_settings() {
        let boot = std::env::temp_dir().join(format!("rjtools-datadir-{}", std::process::id()));
        std::fs::create_dir_all(&boot).unwrap();
        assert_eq!(data_dir_of(&boot), boot); // no settings file
        std::fs::write(boot.join("settings.json"), r#"{"data_dir":null}"#).unwrap();
        assert_eq!(data_dir_of(&boot), boot);
        std::fs::write(boot.join("settings.json"), r#"{"download_dir":null,"data_dir":"E:\\RJTools"}"#).unwrap();
        assert_eq!(data_dir_of(&boot), std::path::PathBuf::from(r"E:\RJTools"));
        assert_eq!(agent_pipe_name(&data_dir_of(&boot)), r"\\.\pipe\rj-tools-agent-335862a6c6c9997d");
        let _ = std::fs::remove_dir_all(&boot);
    }
}
