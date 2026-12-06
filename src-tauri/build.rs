fn main() {
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(
        tauri_build::AppManifest::new().commands(&[
            "read_files",
            "app_info",
            "sync_title",
            "get_settings",
            "save_settings",
            "open_settings_window",
            "recheck_address",
        ]),
    ))
    .expect("failed to run tauri-build");
}
