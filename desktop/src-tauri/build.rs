fn main() {
    // Only the storage and user scenario commands are exposed to the page; capabilities/default.json grants them to the main window.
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
        ]),
    ))
    .expect("tauri build script failed");
}
