//! `sim tutorial`: plays each lesson's scripted solution (R-TUT-05) through
//! the same step tracker as the client and reports the steps passed; before
//! every scripted attack prints the chance that the defender vacates its hex
//! (R-TUT-04). Also used by `sim check-data`.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use ceasefire_ai::{AiHints, AiParams, AiV1};
use ceasefire_core::data::GameData;
use ceasefire_core::game::{Command, GameState, UnitId};
use ceasefire_core::scenario::load_scenario;
use ceasefire_tutorial::chance::vacate_chance;
use ceasefire_tutorial::{solution, Academy, Grade, Lesson, Move, Opponent, Solution};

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

/// R-TUT-06: `data/academy.json`, checked against the lesson folders.
pub fn academy(data: &Path) -> Result<Academy, String> {
    let path = data.join("academy.json");
    let a = Academy::from_json(
        &fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?,
    )?;
    let dir = data.join("scenarios");
    a.check(|id| dir.join(id).join("tutorial.json").is_file())?;
    for l in &a.lessons {
        if let Some(p) = &l.preview {
            if p.contains("..") || !dir.join(&l.id).join(p).is_file() {
                return Err(format!("academy.json: lesson {}: no preview {p}", l.id));
            }
        }
    }
    Ok(a)
}

/// R-TUT-06: ids of the academy's playable lessons (their folders), in order.
pub fn academy_listed(data: &Path) -> Result<Vec<String>, String> {
    Ok(academy(data)?.available().map(|l| l.id.clone()).collect())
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

/// R-TUT-01, R-TUT-05: the AI v1 of a lesson against the live AI (lesson 8)
/// or with `ai` moves — `data/ai.json`, the lesson's hints, and the
/// lesson's seed as the AI's seed (the client plays a lesson on it too).
pub fn lesson_ai(dir: &Path) -> Result<AiV1, String> {
    let ai_json = dir.join("../../ai.json");
    let params = AiParams::from_json(
        &fs::read_to_string(&ai_json).map_err(|e| format!("{}: {e}", ai_json.display()))?,
    )?;
    let path = dir.join("scenario.json");
    let scenario = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let hints = AiHints::from_scenario_json(&scenario)?;
    let v: serde_json::Value =
        serde_json::from_str(&scenario).map_err(|e| format!("{}: {e}", path.display()))?;
    let seed = v["seed"].as_u64().ok_or("scenario.json: no seed")?;
    Ok(AiV1::new(params, hints, seed))
}

/// Plays one lesson's solution; `Err` unless every step is passed.
pub fn play(data: &Arc<GameData>, dir: &Path, verbose: bool) -> Result<(), String> {
    let (mut state, lesson, sol) = load_lesson(data, dir)?;
    let needs_ai = lesson.opponent == Opponent::Ai || sol.moves.contains(&Move::Ai);
    let mut ai = if needs_ai {
        Some(lesson_ai(dir)?)
    } else {
        None
    };
    let mut policy = ai.as_mut().map(|a| move |s: &GameState| a.next(s));
    let report = solution::run(
        &mut state,
        &lesson,
        &sol,
        policy
            .as_mut()
            .map(|p| p as &mut dyn FnMut(&GameState) -> Command),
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
    // R-TUT-09: an academy lesson's solution earns the best grade.
    if let Some(r) = report
        .result
        .as_ref()
        .filter(|_| !lesson.objectives.is_empty())
    {
        if verbose {
            println!(
                "  result: {:?}, score {}, objectives {}/{}",
                r.grade,
                r.score,
                r.objectives_done.len(),
                r.objectives_total
            );
        }
        if r.grade != Grade::Excellent {
            return Err(format!(
                "{}: solution result {:?} (objectives {:?} of {})",
                dir.display(),
                r.grade,
                r.objectives_done,
                r.objectives_total
            ));
        }
    }
    Ok(())
}

pub fn run(o: &Options) -> Result<(), String> {
    let data = Arc::new(load(&o.data)?);
    let ids = match &o.lesson {
        Some(id) => vec![id.clone()],
        None => {
            let mut ids = listed(&o.data)?;
            ids.extend(academy_listed(&o.data)?);
            ids
        }
    };
    for id in &ids {
        println!("{id}:");
        play(&data, &o.data.join("scenarios").join(id), true)?;
        println!("{id}: all steps passed");
    }
    Ok(())
}
