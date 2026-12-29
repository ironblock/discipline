fn main() {
    // The app's own commands are named, so each is granted by a capability
    // (`capabilities/default.json`) rather than open to every window.
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(
        tauri_build::AppManifest::new().commands(&[
            "drive_authorization",
            "notify",
            "kept_setup",
            "choose_folder",
            "recommended_servers",
            "recommended_names",
            "decline_servers",
            "list_models",
            "try_servers",
            "stop_trying",
            "start_session",
            "open_settings",
            "try_again",
            "go_back",
            "open_sessions",
            "list_sessions",
            "read_session",
            "show_session",
            "go_on",
            "old_log",
            "old_file",
            "read_earlier",
        ]),
    ))
    .expect("the shell's build script");
}
