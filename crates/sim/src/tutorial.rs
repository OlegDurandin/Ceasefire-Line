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
    balance: Option<String>,
    runs: u32,
    seed: u64,
    json: Option<PathBuf>,
    report: Option<PathBuf>,
}

pub fn parse_options(args: &[String]) -> Result<Options, String> {
    let mut o = Options {
        data: PathBuf::from("data"),
        lesson: None,
        balance: None,
        runs: 400,
        seed: 1,
        json: None,
        report: None,
    };
    let mut it = args.iter();
    while let Some(flag) = it.next() {
        let value = it
            .next()
            .ok_or_else(|| format!("missing value for {flag}"))?;
        match flag.as_str() {
            "--data" => o.data = PathBuf::from(value),
            "--lesson" => o.lesson = Some(value.clone()),
            "--balance" => o.balance = Some(value.clone()),
            "--runs" => o.runs = value.parse().map_err(|e| format!("--runs: {e}"))?,
            "--seed" => o.seed = value.parse().map_err(|e| format!("--seed: {e}"))?,
            "--json" => o.json = Some(PathBuf::from(value)),
            "--report" => o.report = Some(PathBuf::from(value)),
            _ => return Err(format!("unknown option {flag}")),
        }
    }
    if o.runs == 0 || (o.balance.is_some() && o.lesson.is_some()) {
        return Err("--runs must be positive; use either --lesson or --balance".into());
    }
    if o.balance.is_none()
        && (o.json.is_some() || o.report.is_some() || o.runs != 400 || o.seed != 1)
    {
        return Err("--runs, --seed, --json and --report require --balance".into());
    }
    Ok(o)
}

/// R-ACAD-01: `data/academy.json`, checked against the lesson folders.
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

/// R-ACAD-01: ids of the academy's playable lessons (their folders), in order.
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

/// R-ACAD-02, R-TUT-05: the AI v1 of a lesson against the live AI
/// (`opponent: ai`) or with `ai` moves — `data/ai.json`, the lesson's hints, and the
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
    // R-ACAD-04: an academy lesson's solution earns the best grade.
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

/// R-TUT-05: use the existing v1/v1 simulator without changing its policies.
/// Count strict wins (draws are not half a win) and enforce the module's range.
fn balance(o: &Options, id: &str) -> Result<(), String> {
    let a = academy(&o.data)?;
    let module = a
        .module_of(id)
        .ok_or_else(|| format!("unknown academy lesson {id}"))?;
    let [lo, hi] = module
        .win_rate
        .ok_or("a passive module has no balance series")?;
    let dir = o.data.join("scenarios").join(id);
    let data = Arc::new(load(&o.data)?);
    let (_, lesson, _) = load_lesson(&data, &dir)?;
    if lesson.opponent != Opponent::Ai {
        return Err("balance needs an AI opponent".into());
    }
    let tmp =
        std::env::temp_dir().join(format!("ceasefire-academy-balance-{}", std::process::id()));
    fs::create_dir(&tmp).map_err(|e| format!("{}: {e}", tmp.display()))?;
    let result = (|| {
        let json = tmp.join("series.json");
        let report = tmp.join("series.md");
        let args = vec![
            "--data".into(),
            o.data.display().to_string(),
            "--scenario".into(),
            id.into(),
            "--players".into(),
            "v1,v1".into(),
            "--runs".into(),
            o.runs.to_string(),
            "--seed".into(),
            o.seed.to_string(),
            "--json".into(),
            json.display().to_string(),
            "--report".into(),
            report.display().to_string(),
        ];
        crate::ai_vs_ai::run(&crate::ai_vs_ai::parse_options(&args)?)?;
        let raw = fs::read_to_string(&json).map_err(|e| e.to_string())?;
        let v: serde_json::Value = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
        let rate = v["wins"][usize::from(lesson.player)]
            .as_f64()
            .ok_or("series: missing player win rate")?;
        if let Some(path) = &o.json {
            fs::copy(&json, path).map_err(|e| e.to_string())?;
        }
        if let Some(path) = &o.report {
            fs::copy(&report, path).map_err(|e| e.to_string())?;
        }
        println!("{id}: v1/v1, {} seeds from {}, player {} strict wins {:.4}, target [{lo}, {hi}], draws {}", o.runs, o.seed, lesson.player, rate, v["draws"]);
        if !(lo..=hi).contains(&rate) {
            return Err(format!(
                "R-TUT-05: {id} win rate {rate:.4} outside [{lo}, {hi}]"
            ));
        }
        Ok(())
    })();
    fs::remove_dir_all(&tmp).map_err(|e| format!("cleaning {}: {e}", tmp.display()))?;
    result
}

pub fn run(o: &Options) -> Result<(), String> {
    if let Some(id) = &o.balance {
        return balance(o, id);
    }
    let data = Arc::new(load(&o.data)?);
    let ids = match &o.lesson {
        Some(id) => vec![id.clone()],
        None => academy_listed(&o.data)?,
    };
    for id in &ids {
        println!("{id}:");
        play(&data, &o.data.join("scenarios").join(id), true)?;
        println!("{id}: all steps passed");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn r_tut_05_balance_options_are_explicit() {
        let args = |s: &str| s.split_whitespace().map(str::to_owned).collect::<Vec<_>>();
        let o = parse_options(&args("--balance academy_04_ogaden78 --runs 400 --seed 91"))
            .expect("balance options");
        assert_eq!(o.balance.as_deref(), Some("academy_04_ogaden78"));
        assert_eq!((o.runs, o.seed), (400, 91));
        assert!(parse_options(&args("--balance a --lesson b")).is_err());
        assert!(parse_options(&args("--balance a --runs 0")).is_err());
        assert!(parse_options(&args("--runs 50")).is_err());
    }
}
