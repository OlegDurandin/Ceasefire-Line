//! `sim tutorial`: plays each lesson's scripted solution (R-TUT-05) through
//! the same step tracker as the client and reports the steps passed; before
//! every scripted attack prints the chance that the defender vacates its hex
//! (R-TUT-04). Also used by `sim check-data`.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use ceasefire_core::data::GameData;
use ceasefire_core::game::{GameState, UnitId};
use ceasefire_core::scenario::load_scenario;
use ceasefire_tutorial::chance::vacate_chance;
use ceasefire_tutorial::{solution, Lesson, Move, Solution};

use crate::combat_matrix::load;

pub struct Options {
    data: PathBuf,
    lesson: Option<String>,
}

pub fn parse_options(args: &[String]) -> Result<Options, String> {
    let mut o = Options {
        data: PathBuf::from("data"),
        lesson: None,
    };
    let mut it = args.iter();
    while let Some(flag) = it.next() {
        let value = it
            .next()
            .ok_or_else(|| format!("missing value for {flag}"))?;
        match flag.as_str() {
            "--data" => o.data = PathBuf::from(value),
            "--lesson" => o.lesson = Some(value.clone()),
            _ => return Err(format!("unknown option {flag}")),
        }
    }
    Ok(o)
}

/// Lesson ids listed in `data/scenarios/index.json` → `tutorials`.
pub fn listed(data: &Path) -> Result<Vec<String>, String> {
    let index = data.join("scenarios/index.json");
    let text = fs::read_to_string(&index).map_err(|e| format!("{}: {e}", index.display()))?;
    let v: serde_json::Value =
        serde_json::from_str(&text).map_err(|e| format!("{}: {e}", index.display()))?;
    Ok(v["tutorials"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|x| x.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default())
}

/// A lesson's game, step list and solution from its folder.
pub fn load_lesson(
    data: &Arc<GameData>,
    dir: &Path,
) -> Result<(GameState, Lesson, Solution), String> {
    let read = |n: &str| {
        fs::read_to_string(dir.join(n)).map_err(|e| format!("{}: {e}", dir.join(n).display()))
    };
    let events = read("events.json").ok();
    let setup = load_scenario(
        &read("scenario.json")?,
        &read("map.json")?,
        events.as_deref(),
    )
    .map_err(|e| e.to_string())?;
    let (state, _) = GameState::new(Arc::clone(data), setup).map_err(|e| e.to_string())?;
    let lesson = Lesson::from_json(&read("tutorial.json")?)?;
    lesson.check(&state)?;
    let solution = Solution::from_json(&read("solution.json")?)?;
    Ok((state, lesson, solution))
}

/// Plays one lesson's solution; `Err` unless every step is passed.
pub fn play(data: &Arc<GameData>, dir: &Path, verbose: bool) -> Result<(), String> {
    let (mut state, lesson, sol) = load_lesson(data, dir)?;
    let report = solution::run(
        &mut state,
        &lesson,
        &sol,
        |s, k, m| {
            if let (true, Move::Attack { unit, target }) = (verbose, m) {
                match vacate_chance(s, UnitId(*unit), UnitId(*target)) {
                    Ok(p) => println!("  move {k}: attack {unit} → {target}, vacates {:.3}", p),
                    Err(e) => println!("  move {k}: attack {unit} → {target}: {e}"),
                }
            }
        },
        |k, id| {
            if verbose {
                println!("  step {id}: passed (move {k})");
            }
        },
    )?;
    if !report.finished {
        let passed: Vec<&str> = report.passed.iter().map(|(_, id)| id.as_str()).collect();
        return Err(format!(
            "{}: {} of {} steps passed ({passed:?})",
            dir.display(),
            report.passed.len(),
            report.total
        ));
    }
    Ok(())
}

pub fn run(o: &Options) -> Result<(), String> {
    let data = Arc::new(load(&o.data)?);
    let ids = match &o.lesson {
        Some(id) => vec![id.clone()],
        None => listed(&o.data)?,
    };
    for id in &ids {
        println!("{id}:");
        play(&data, &o.data.join("scenarios").join(id), true)?;
        println!("{id}: all steps passed");
    }
    Ok(())
}
