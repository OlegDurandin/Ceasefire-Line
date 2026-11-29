//! `sim check-data`: loads `data/*.json` and builds a game from every
//! scenario in `data/scenarios/` (the pre-commit check of AGENTS.md); plays
//! the tutorial lessons' scripted solutions (R-TUT-05).

use std::fs;
use std::path::PathBuf;
use std::sync::Arc;

use ceasefire_core::game::GameState;
use ceasefire_core::scenario::{load_scenario, map_labels};

use crate::combat_matrix::load;

pub struct Options {
    data: PathBuf,
}

pub fn parse_options(args: &[String]) -> Result<Options, String> {
    let mut o = Options {
        data: PathBuf::from("data"),
    };
    let mut it = args.iter();
    while let Some(flag) = it.next() {
        let value = it
            .next()
            .ok_or_else(|| format!("missing value for {flag}"))?;
        match flag.as_str() {
            "--data" => o.data = PathBuf::from(value),
            _ => return Err(format!("unknown option {flag}")),
        }
    }
    Ok(o)
}

pub fn run(o: &Options) -> Result<(), String> {
    let data = Arc::new(load(&o.data)?);
    let dir = o.data.join("scenarios");
    let mut ids: Vec<String> = fs::read_dir(&dir)
        .map_err(|e| format!("{}: {e}", dir.display()))?
        .filter_map(|e| e.ok())
        .filter(|e| e.path().join("scenario.json").is_file())
        .filter_map(|e| e.file_name().into_string().ok())
        .collect();
    ids.sort();
    if ids.is_empty() {
        return Err(format!("no scenarios in {}", dir.display()));
    }
    // The start menu's list (client) names exactly the scenario folders.
    let index = dir.join("index.json");
    let text = fs::read_to_string(&index).map_err(|e| format!("{}: {e}", index.display()))?;
    let v: serde_json::Value =
        serde_json::from_str(&text).map_err(|e| format!("{}: {e}", index.display()))?;
    let mut listed: Vec<String> = v["scenarios"]
        .as_array()
        .ok_or_else(|| format!("{}: `scenarios` list missing", index.display()))?
        .iter()
        .filter_map(|x| x.as_str().map(str::to_owned))
        .collect();
    // R-TUT-01: lessons are scenarios listed apart (the «Обучение» tab).
    let tutorials = crate::tutorial::listed(&o.data)?;
    listed.extend(tutorials.iter().cloned());
    listed.sort();
    if listed != ids {
        return Err(format!(
            "{}: lists {listed:?}, folders are {ids:?}",
            index.display()
        ));
    }
    // R-UI-02: map labels name locale keys.
    let ru_path = o.data.join("locale").join("ru.json");
    let ru: serde_json::Value = serde_json::from_str(
        &fs::read_to_string(&ru_path).map_err(|e| format!("{}: {e}", ru_path.display()))?,
    )
    .map_err(|e| format!("{}: {e}", ru_path.display()))?;
    for id in &ids {
        let d = dir.join(id);
        let read = |n: &str| fs::read_to_string(d.join(n));
        let scenario = read("scenario.json").map_err(|e| format!("{id}/scenario.json: {e}"))?;
        let map = read("map.json").map_err(|e| format!("{id}/map.json: {e}"))?;
        let events = read("events.json").ok();
        let setup =
            load_scenario(&scenario, &map, events.as_deref()).map_err(|e| format!("{id}: {e}"))?;
        let units = setup.units.len();
        for l in map_labels(&map).map_err(|e| format!("{id}: {e}"))? {
            if ru.get(&l.key).and_then(|v| v.as_str()).is_none() {
                return Err(format!(
                    "{id}/map.json: label key {} is not in ru.json",
                    l.key
                ));
            }
        }
        // Scenario checks (units, sources, objectives on impassable or neutral
        // hexes, layer clashes, …) are errors here.
        let mut issues = ceasefire_core::scenario::validate(&data, &setup);
        // R-UI-02: map objects on the map (their sprites: `sim assets-check`).
        let objects = ceasefire_core::scenario::load_map_objects(&scenario)
            .map_err(|e| format!("{id}: {e}"))?;
        issues.extend(ceasefire_core::scenario::validate_map_objects(
            &setup.map, &objects,
        ));
        if !issues.is_empty() {
            let list: Vec<String> = issues
                .iter()
                .map(|i| serde_json::to_string(i).unwrap_or_else(|_| format!("{i:?}")))
                .collect();
            return Err(format!("{id}: scenario issues: {}", list.join(", ")));
        }
        GameState::new(Arc::clone(&data), setup).map_err(|e| format!("{id}: {e}"))?;
        // R-TUT-05: a lesson's scripted solution passes all its steps.
        if tutorials.contains(id) {
            crate::tutorial::play(&data, &d, false).map_err(|e| format!("{id}: {e}"))?;
            println!("{id}: ok ({units} units, lesson solution passes)");
            continue;
        }
        println!("{id}: ok ({units} units)");
    }
    println!("data: ok ({} scenarios)", ids.len());
    Ok(())
}
