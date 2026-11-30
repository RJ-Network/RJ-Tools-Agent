// Every app command is listed here, so Tauri's permission system guards it (and denies it by default).
const COMMANDS: &[&str] = &[
    "get_state", "add_account", "rename_account", "logout_account", "delete_account", "set_view", "save_slot", "load_slot",
    "place_panels", "sleep_panel", "wake_panel", "close_panel", "panel_action", "snapshot_panels", "reveal_download", "dismiss_notice",
    "stop_agents", "resume_agents", "get_agent_log",
];

fn main() {
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(tauri_build::AppManifest::new().commands(COMMANDS))).expect("tauri build");
}
