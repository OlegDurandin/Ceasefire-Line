//! Ceasefire Line for macOS: the same web client as in the browser
//! (client/dist, the rules core as WASM) in the system WebView (WebKit), with
//! saves in files (storage.rs), user scenarios' packages (user_scenarios.rs) and a native menu (menu.rs).

mod menu;
mod storage;
mod user_scenarios;

use tauri::Manager;

fn main() {
    tauri::Builder::default()
        .setup(|app| {
            let store = storage::Store::open(app.handle())?;
            eprintln!("[desktop] storage: {}", store.dir().display());
            app.manage(store);
            // Stage 6: the user scenarios' packages (user_scenarios.rs).
            app.manage(user_scenarios::UserScenarios::open(app.handle())?);
            menu::install(app.handle())?;
            Ok(())
        })
        .on_menu_event(menu::on_event)
        // Synchronous commands run in order on the main thread.
        .invoke_handler(tauri::generate_handler![
            storage::storage_load,
            storage::storage_set,
            storage::storage_remove,
            user_scenarios::user_scenarios_list,
            user_scenarios::user_scenario_archive,
            user_scenarios::user_scenario_put_archive,
            user_scenarios::user_scenario_put_meta,
            user_scenarios::user_scenario_remove
        ])
        .run(tauri::generate_context!())
        .expect("error while running Ceasefire Line");
}
