#![allow(dead_code)]

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use ceasefire_core::data::{GameData, GameDataJson};
use ceasefire_core::game::GameState;
use ceasefire_core::scenario::load_scenario;
use ceasefire_tutorial::{Lesson, Solution};

pub fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data")
}

pub fn read(p: &Path) -> String {
    fs::read_to_string(p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

pub fn data() -> Arc<GameData> {
    let d = root();
    Arc::new(
        GameData::from_json(GameDataJson {
            rules: &read(&d.join("rules.json")),
            terrain: &read(&d.join("terrain.json")),
            units: &read(&d.join("units.json")),
            tech: &read(&d.join("tech.json")),
        })
        .expect("data/*.json"),
    )
}

/// The lesson's starting game.
pub fn game(id: &str) -> GameState {
    let dir = root().join("scenarios").join(id);
    let events = fs::read_to_string(dir.join("events.json")).ok();
    let setup = load_scenario(
        &read(&dir.join("scenario.json")),
        &read(&dir.join("map.json")),
        events.as_deref(),
    )
    .expect("scenario");
    GameState::new(data(), setup).expect("game").0
}

/// The lesson's game, step list and solution.
pub fn lesson(id: &str) -> (GameState, Lesson, Solution) {
    let dir = root().join("scenarios").join(id);
    let state = game(id);
    let l = Lesson::from_json(&read(&dir.join("tutorial.json"))).expect("tutorial.json");
    l.check(&state).expect("lesson matches its scenario");
    let s = Solution::from_json(&read(&dir.join("solution.json"))).expect("solution.json");
    (state, l, s)
}

/// R-TUT-01, lesson 8: the AI v1 of a lesson — `data/ai.json`, the lesson's
/// hints, its seed as the AI's seed (as `sim tutorial` and the client).
pub fn lesson_ai(id: &str) -> ceasefire_ai::AiV1 {
    let text = read(&root().join("scenarios").join(id).join("scenario.json"));
    let params =
        ceasefire_ai::AiParams::from_json(&read(&root().join("ai.json"))).expect("ai.json");
    let hints = ceasefire_ai::AiHints::from_scenario_json(&text).expect("hints");
    let v: serde_json::Value = serde_json::from_str(&text).expect("scenario.json");
    ceasefire_ai::AiV1::new(params, hints, v["seed"].as_u64().expect("seed"))
}
