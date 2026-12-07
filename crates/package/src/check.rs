//! The scenario of a package, checked before it is installed (designer
//! 2026-12-05: «загрузка карты до установки») — the per-scenario part of
//! `sim check-data`: it loads, the core's scenario issues are errors, a game
//! starts from it, the baked tiles paint this map.

use std::collections::BTreeMap;
use std::sync::Arc;

use ceasefire_core::data::GameData;
use ceasefire_core::game::GameState;
use ceasefire_core::map_art::{art_fingerprint, TILES_KEY};
use ceasefire_core::scenario::{
    load_map_objects, load_scenario, map_labels, validate, validate_map_objects,
};

use crate::texts::{check_texts, merge, Locales};
use crate::PackageError;

/// A scenario that passed: its unit count and the warnings to show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScenarioCheck {
    pub units: usize,
    pub warnings: Vec<String>,
}

fn text<'a>(
    files: &'a BTreeMap<String, Vec<u8>>,
    name: &str,
) -> Result<Option<&'a str>, PackageError> {
    files
        .get(name)
        .map(|b| {
            std::str::from_utf8(b)
                .map_err(|e| PackageError::Scenario(format!("{name}: not UTF-8 ({e})")))
        })
        .transpose()
}

fn scenario_err(e: impl std::fmt::Display) -> PackageError {
    PackageError::Scenario(e.to_string())
}

/// Checks the scenario of a package's files against the local tables.
/// `locales` — the common `data/locale/<lang>.json` by language: the
/// scenario's texts must complete them ([`check_texts`]; an error, designer
/// 2026-12-07).
pub fn check_scenario(
    data: &Arc<GameData>,
    files: &BTreeMap<String, Vec<u8>>,
    locales: &Locales,
) -> Result<ScenarioCheck, PackageError> {
    let scenario = text(files, "scenario.json")?
        .ok_or_else(|| PackageError::Scenario("no scenario.json in the package".to_owned()))?;
    let map = text(files, "map.json")?
        .ok_or_else(|| PackageError::Scenario("no map.json in the package".to_owned()))?;
    let events = text(files, "events.json")?;
    let setup = load_scenario(scenario, map, events).map_err(scenario_err)?;
    let units = setup.units.len();
    let warnings = Vec::new();
    // Designer 2026-12-07: the texts are complete (common + the scenario's
    // own `locale/`), no key in both — errors.
    let own = check_texts(locales, files)?;
    // R-UI-02: map labels name locale keys (check_texts finds them too; this
    // names the file).
    let all = merge(locales, &own);
    for l in map_labels(map).map_err(scenario_err)? {
        if !all.values().all(|t| t.contains_key(&l.key)) {
            return Err(PackageError::Texts(format!(
                "map.json: label key {} has no text",
                l.key
            )));
        }
    }
    let mut issues = validate(data, &setup);
    let objects = load_map_objects(scenario).map_err(scenario_err)?;
    issues.extend(validate_map_objects(&setup.map, &objects));
    if !issues.is_empty() {
        let list: Vec<String> = issues
            .iter()
            .map(|i| serde_json::to_string(i).unwrap_or_else(|_| format!("{i:?}")))
            .collect();
        return Err(PackageError::Scenario(format!(
            "scenario issues: {}",
            list.join(", ")
        )));
    }
    GameState::new(Arc::clone(data), setup).map_err(scenario_err)?;
    if let Some(tiles) = text(files, "tiles.json")? {
        let tiles: serde_json::Value = serde_json::from_str(tiles)
            .map_err(|e| PackageError::Scenario(format!("tiles.json: {e}")))?;
        let year = serde_json::from_str::<serde_json::Value>(scenario)
            .ok()
            .and_then(|s| s["start_date"].as_str()?.get(..4)?.parse().ok());
        let now = art_fingerprint(map, year).map_err(scenario_err)?;
        match tiles[TILES_KEY].as_str() {
            Some(h) if h == now => {}
            Some(h) => {
                return Err(PackageError::Scenario(format!(
                    "the baked tiles paint another map (tiles.json {TILES_KEY} {h}, map.json {now}); re-bake before packing"
                )))
            }
            None => {
                return Err(PackageError::Scenario(format!(
                    "tiles.json: no {TILES_KEY}"
                )))
            }
        }
    }
    Ok(ScenarioCheck { units, warnings })
}
