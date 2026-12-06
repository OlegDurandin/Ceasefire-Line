fn main() {
    // Only the storage commands are exposed to the page; capabilities/default.json grants them to the main window.
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(
        tauri_build::AppManifest::new().commands(&[
            "storage_load",
            "storage_set",
            "storage_remove",
        ]),
    ))
    .expect("tauri build script failed");
}
