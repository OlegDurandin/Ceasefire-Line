//! The native menu: the app (About, Hide, Quit), Edit (cut/copy/paste), View
//! (reload, full screen), Window. Labels come from data/locale (`desktop.menu.*`)
//! in the game's language (`cl.settings`), Russian by default.

use serde_json::{Map, Value};
use tauri::menu::{AboutMetadata, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu};
use tauri::{AppHandle, Manager};

use crate::storage::Store;

/// The client settings key (client/src/main.ts): its `lang` picks the menu language.
pub const SETTINGS_KEY: &str = "cl.settings";

const RU: &str = include_str!("../../../data/locale/ru.json");
const EN: &str = include_str!("../../../data/locale/en.json");

const RELOAD: &str = "reload";

/// The game's language from the stored settings ("ru" unless "en" is chosen).
fn lang(app: &AppHandle) -> &'static str {
    let stored = app.try_state::<Store>().and_then(|s| s.get(SETTINGS_KEY));
    let lang = stored
        .and_then(|text| serde_json::from_str::<Value>(&text).ok())
        .and_then(|v| v.get("lang").and_then(Value::as_str).map(str::to_owned));
    if lang.as_deref() == Some("en") {
        "en"
    } else {
        "ru"
    }
}

/// Menu labels: the language's strings over Russian.
fn labels(lang: &str) -> Map<String, Value> {
    let parse = |text: &str| serde_json::from_str::<Map<String, Value>>(text).unwrap_or_default();
    let mut all = parse(RU);
    if lang == "en" {
        all.extend(parse(EN));
    }
    all
}

/// Build the menu in the current language and set it on the app.
pub fn install(app: &AppHandle) -> tauri::Result<()> {
    let strings = labels(lang(app));
    let t = |key: &str| {
        let full = format!("desktop.menu.{key}");
        strings
            .get(&full)
            .and_then(Value::as_str)
            .map(str::to_owned)
            .unwrap_or(full)
    };
    let name = app.package_info().name.clone();
    let about = AboutMetadata {
        name: Some(name.clone()),
        version: Some(app.package_info().version.to_string()),
        ..Default::default()
    };
    let app_menu = Submenu::with_items(
        app,
        &name,
        true,
        &[
            &PredefinedMenuItem::about(app, Some(&t("about")), Some(about))?,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::hide(app, Some(&t("hide")))?,
            &PredefinedMenuItem::hide_others(app, Some(&t("hide_others")))?,
            &PredefinedMenuItem::show_all(app, Some(&t("show_all")))?,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::quit(app, Some(&t("quit")))?,
        ],
    )?;
    // No Undo/Redo items: ⌘Z is the game's own «undo the move» (client/src/play.ts).
    let edit = Submenu::with_items(
        app,
        t("edit"),
        true,
        &[
            &PredefinedMenuItem::cut(app, Some(&t("cut")))?,
            &PredefinedMenuItem::copy(app, Some(&t("copy")))?,
            &PredefinedMenuItem::paste(app, Some(&t("paste")))?,
            &PredefinedMenuItem::select_all(app, Some(&t("select_all")))?,
        ],
    )?;
    let view = Submenu::with_items(
        app,
        t("view"),
        true,
        &[
            &MenuItem::with_id(app, RELOAD, t("reload"), true, Some("CmdOrCtrl+R"))?,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::fullscreen(app, Some(&t("fullscreen")))?,
        ],
    )?;
    let window = Submenu::with_items(
        app,
        t("window"),
        true,
        &[
            &PredefinedMenuItem::minimize(app, Some(&t("minimize")))?,
            &PredefinedMenuItem::close_window(app, Some(&t("close")))?,
        ],
    )?;
    app.set_menu(Menu::with_items(app, &[&app_menu, &edit, &view, &window])?)?;
    Ok(())
}

/// Menu items of our own (the predefined ones act by themselves).
pub fn on_event(app: &AppHandle, event: MenuEvent) {
    if event.id() == RELOAD {
        if let Some(w) = app.get_webview_window("main") {
            let _ = w.eval("location.reload()");
        }
    }
}
