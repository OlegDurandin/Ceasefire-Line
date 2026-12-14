fn main() {
    // Only the storage, user scenario and editor commands are exposed to the page; capabilities/default.json grants them to the main window.
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(
        tauri_build::AppManifest::new().commands(&[
            "storage_load",
            "storage_set",
            "storage_remove",
            "user_scenarios_list",
            "user_scenario_archive",
            "user_scenario_put_archive",
            "user_scenario_put_meta",
            "user_scenario_remove",
            "editor_list",
            "editor_read_folder",
            "editor_read_file",
            "editor_write_file",
            "editor_remove_file",
            "editor_put_folder",
            "editor_remove",
            "editor_pick_map_folder",
            "editor_save_package",
            "editor_hint_start",
            "editor_hint_poll",
            "editor_hint_cancel",
        ]),
    ))
    .expect("tauri build script failed");
}
