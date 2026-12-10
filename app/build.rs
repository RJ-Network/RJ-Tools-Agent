// Every app command is listed here, so Tauri's permission system guards it (and denies it by default).
const COMMANDS: &[&str] = &[
    "get_state", "add_account", "rename_account", "logout_account", "share_session", "unshare_session", "share_by_email", "delete_account", "set_view", "save_slot", "load_slot",
    "place_panels", "sleep_panel", "wake_panel", "close_panel", "panel_action", "snapshot_panels", "reveal_download", "dismiss_notice",
    "stop_agents", "resume_agents", "get_agent_log", "add_category", "rename_category", "delete_category", "set_account_category", "save_categories",
    "import_cookie_text", "save_site", "delete_site",
    "set_sync_control","save_script", "get_script", "delete_script", "run_script", "record_start", "record_stop", "delete_recording", "add_task", "retry_task", "delete_task", "add_material", "get_material", "delete_material", "add_schedule", "delete_schedule", "add_table", "fetch_table", "get_table", "export_table", "delete_table", "toggle_schedule", "import_materials", "get_recording", "bind_step", "play_recording", "stop_playback",
    "set_download_dir", "set_data_dir", "use_data_dir","set_agent_settings", "chat_send", "chat_stop", "chat_clear",
    "save_credentials", "reveal_password", "create_accounts", "rename_accounts", "move_accounts_platform", "set_accounts_category", "delete_accounts", "export_accounts", "preview_import", "apply_import",
    "add_workflow", "add_workflow_template", "save_workflow", "duplicate_workflow", "delete_workflow", "run_workflow", "stop_workflow",
];

fn main() {
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(tauri_build::AppManifest::new().commands(COMMANDS))).expect("tauri build");
}
