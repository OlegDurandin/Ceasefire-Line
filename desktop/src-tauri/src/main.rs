//! Ceasefire Line for macOS: the same web client as in the browser
//! (client/dist, the rules core as WASM) in the system WebView (WebKit), with
//! saves in files (storage.rs), user scenarios' packages (user_scenarios.rs),
//! the scenario editor's working scenarios and threshold hint (editor.rs,
//! hint.rs) and a native menu (menu.rs).

mod editor;
mod hint;
mod menu;
mod storage;
mod user_scenarios;

use tauri::Manager;

fn main() {
    tauri::Builder::default()
        // Stage 6, the editor: system dialogs, opened from Rust commands only.
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let store = storage::Store::open(app.handle())?;
            eprintln!("[desktop] storage: {}", store.dir().display());
            app.manage(store);
            // Stage 6: the user scenarios' packages (user_scenarios.rs).
            app.manage(user_scenarios::UserScenarios::open(app.handle())?);
            // Stage 6: the editor's working scenarios (editor.rs) and hint jobs (hint.rs).
            app.manage(editor::EditorStore::open(app.handle())?);
            app.manage(hint::Hints::default());
            menu::install(app.handle())?;
            Ok(())
        })
        .on_menu_event(menu::on_event)
        // Synchronous commands run in order on the main thread; the dialogs are
        // async (off the main thread), the hint runs in its own threads.
        .invoke_handler(tauri::generate_handler![
            storage::storage_load,
            storage::storage_set,
            storage::storage_remove,
            user_scenarios::user_scenarios_list,
            user_scenarios::user_scenario_archive,
            user_scenarios::user_scenario_put_archive,
            user_scenarios::user_scenario_put_meta,
            user_scenarios::user_scenario_remove,
            editor::editor_list,
            editor::editor_read_folder,
            editor::editor_read_file,
            editor::editor_write_file,
            editor::editor_remove_file,
            editor::editor_put_folder,
            editor::editor_remove,
            editor::editor_pick_map_folder,
            editor::editor_save_package,
            hint::editor_hint_start,
            hint::editor_hint_poll,
            hint::editor_hint_cancel
        ])
        .run(tauri::generate_context!())
        .expect("error while running Ceasefire Line");
}
