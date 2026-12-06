//! `sim tactical-battle --battle DIR`: a historical tactical battle
//! (T-MODE-02, `data/tactical/<id>/`) played AI against AI for T2
//! acceptance: the distribution of outcomes (T-RES-02 names), the mean
//! percentile against 40 reference runs of the same battle (T-RES-05), the
//! time of an AI activation and of an AI turn (T-TECH-01 budget: < 0.3 s).
//! Also the loader of the battle files for `sim check-data`.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use ceasefire_ai::tactical::{play_out, TacticalAi};
use ceasefire_core::data::GameData;
use ceasefire_core::tactical::{Role, TacticalOutcome};
use ceasefire_tactical::battle::{percentile_from, reference_seeds, Battle, TurnMode};
use ceasefire_tactical::{build_historical, HistoricalBattle, TacCommand, TacMapFile, TacRules};

use crate::combat_matrix::load;

pub struct Options {
    data: PathBuf,
    battle: PathBuf,
    games: u64,
    report: Option<PathBuf>,
    json: Option<PathBuf>,
    /// T-TURN-01: IGOUGO with overwatch by default; `--mode alternating`
    /// for comparison.
    mode: TurnMode,
}

pub fn parse_options(args: &[String]) -> Result<Options, String> {
    let mut o = Options {
        data: PathBuf::from("data"),
        battle: PathBuf::from("data/tactical/tel_faher67"),
        games: 200,
        report: None,
        json: None,
        mode: TurnMode::default(),
    };
    let mut it = args.iter();
    while let Some(flag) = it.next() {
        let v = it
            .next()
            .ok_or_else(|| format!("missing value for {flag}"))?;
        match flag.as_str() {
            "--data" => o.data = PathBuf::from(v),
            "--battle" => o.battle = PathBuf::from(v),
            "--games" => o.games = v.parse().map_err(|e| format!("--games: {e}"))?,
            "--report" => o.report = Some(PathBuf::from(v)),
            "--json" => o.json = Some(PathBuf::from(v)),
            "--mode" => {
                o.mode = match v.as_str() {
                    "alternating" => TurnMode::Alternating,
                    "igougo" => TurnMode::IgougoOverwatch,
                    _ => return Err(format!("--mode {v}: alternating | igougo")),
                }
            }
            _ => return Err(format!("unknown option {flag}")),
        }
    }
    Ok(o)
}

pub fn tactical_rules(data: &Path) -> Result<Arc<TacRules>, String> {
    let text = fs::read_to_string(data.join("tactical.json"))
        .map_err(|e| format!("tactical.json: {e}"))?;
    Ok(Arc::new(
        TacRules::from_json(&text).map_err(|e| e.to_string())?,
    ))
}

/// `battle.json` and its map file (absent → the synthetic map).
pub fn load_battle(dir: &Path) -> Result<(HistoricalBattle, Option<TacMapFile>), String> {
    let p = dir.join("battle.json");
    let hb = HistoricalBattle::from_json(
        &fs::read_to_string(&p).map_err(|e| format!("{}: {e}", p.display()))?,
    )
    .map_err(|e| format!("{}: {e}", p.display()))?;
    let map = match &hb.map {
        Some(name) => {
            let mp = dir.join(name);
            Some(
                TacMapFile::from_json(
                    &fs::read_to_string(&mp).map_err(|e| format!("{}: {e}", mp.display()))?,
                )
                .map_err(|e| format!("{}: {e}", mp.display()))?,
            )
        }
        None => None,
    };
    Ok((hb, map))
}

struct Played {
    margin: i32,
    outcome: TacticalOutcome,
    percentile05: f64,
    turns: u32,
    key_points: usize,
    lost: [u32; 2],
    /// Longest single AI command and longest AI side-turn (sum of its
    /// activations in one turn), seconds.
    max_cmd: f64,
    max_turn: f64,
    mean_cmd: f64,
    stuck: bool,
}

fn build(
    rules: &Arc<TacRules>,
    data: &GameData,
    hb: &HistoricalBattle,
    map: Option<&TacMapFile>,
    seed: u64,
    mode: TurnMode,
) -> Result<Battle, String> {
    build_historical(Arc::clone(rules), data, hb, map, seed, mode).map_err(|e| e.to_string())
}

/// T-RES-05 for a historical battle: margins of the reference runs.
pub fn reference(
    rules: &Arc<TacRules>,
    data: &GameData,
    hb: &HistoricalBattle,
    map: Option<&TacMapFile>,
    seed: u64,
    mode: TurnMode,
) -> Result<Vec<i32>, String> {
    reference_seeds(seed, rules.result.t_res_05.runs)
        .into_iter()
        .map(|s| {
            let mut b = build(rules, data, hb, map, s, mode)?;
            play_out(&mut b, s).map_err(|e| e.to_string())?;
            Ok(b.result.map_or(0, |r| r.margin))
        })
        .collect()
}

fn play(
    rules: &Arc<TacRules>,
    data: &GameData,
    hb: &HistoricalBattle,
    map: Option<&TacMapFile>,
    seed: u64,
    mode: TurnMode,
) -> Result<Played, String> {
    let mut b = build(rules, data, hb, map, seed, mode)?;
    let ai = TacticalAi::new(seed);
    let (mut max_cmd, mut sum_cmd, mut n) = (0.0f64, 0.0, 0usize);
    let mut turn_time: BTreeMap<(u32, bool), f64> = BTreeMap::new();
    let mut stuck = false;
    while b.result.is_none() && n < 3000 {
        let key = (b.turn, b.active == Role::Attacker);
        let t0 = Instant::now();
        let cmd = ai.next(&b);
        let dt = t0.elapsed().as_secs_f64();
        max_cmd = max_cmd.max(dt);
        sum_cmd += dt;
        *turn_time.entry(key).or_insert(0.0) += dt;
        if b.apply(cmd).is_err() {
            stuck = true;
            b.apply(TacCommand::Resign).map_err(|e| e.to_string())?;
        }
        n += 1;
    }
    if b.result.is_none() {
        stuck = true;
        b.apply(TacCommand::Resign).map_err(|e| e.to_string())?;
    }
    let r = b.result.clone().ok_or("no result")?;
    let refs = reference(rules, data, hb, map, seed, mode)?;
    Ok(Played {
        margin: r.margin,
        outcome: r.outcome,
        percentile05: percentile_from(rules, &refs, r.margin),
        turns: r.turns,
        key_points: r.key_points_taken,
        lost: [b.steps_lost[0], b.steps_lost[1]],
        max_cmd,
        max_turn: turn_time.values().copied().fold(0.0, f64::max),
        mean_cmd: sum_cmd / n.max(1) as f64,
        stuck,
    })
}

pub fn run(o: &Options) -> Result<(), String> {
    let data = Arc::new(load(&o.data)?);
    let rules = tactical_rules(&o.data)?;
    let (hb, map) = load_battle(&o.battle)?;
    let started = Instant::now();
    let seeds: Vec<u64> = (1..=o.games).map(|s| hb.seed + s).collect();
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
    let chunk = seeds.len().div_ceil(threads).max(1);
    let results: Vec<Result<Played, String>> = std::thread::scope(|sc| {
        let handles: Vec<_> = seeds
            .chunks(chunk)
            .map(|part| {
                let (rules, data, hb, map) = (&rules, &data, &hb, map.as_ref());
                sc.spawn(move || {
                    part.iter()
                        .map(|s| play(rules, data, hb, map, *s, o.mode))
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        handles
            .into_iter()
            .flat_map(|h| h.join().unwrap_or_default())
            .collect()
    });
    let wall = started.elapsed().as_secs_f64();
    let games: Vec<Played> = results.into_iter().collect::<Result<_, _>>()?;
    let n = games.len().max(1) as f64;
    let mean = |f: &dyn Fn(&Played) -> f64| games.iter().map(f).sum::<f64>() / n;
    let mut dist: BTreeMap<TacticalOutcome, usize> = BTreeMap::new();
    let mut deciles = [0usize; 10];
    let mut points: BTreeMap<usize, usize> = BTreeMap::new();
    for g in &games {
        *dist.entry(g.outcome).or_insert(0) += 1;
        deciles[((g.percentile05 / 10.0) as usize).min(9)] += 1;
        *points.entry(g.key_points).or_insert(0) += 1;
    }
    let mean05 = mean(&|g| g.percentile05);
    let max_cmd = games.iter().map(|g| g.max_cmd).fold(0.0, f64::max);
    let max_turn = games.iter().map(|g| g.max_turn).fold(0.0, f64::max);
    let stuck = games.iter().filter(|g| g.stuck).count();
    let mut out = String::new();
    let _ = writeln!(
        out,
        "## ИИ против ИИ: `{}`\n\n`sim tactical-battle --battle {} --games {}`: {} боёв, сиды {}…{}, {}.\n",
        hb.id,
        o.battle.display(),
        o.games,
        games.len(),
        hb.seed + 1,
        hb.seed + o.games,
        match o.mode {
            TurnMode::Alternating => "поочерёдные активации",
            TurnMode::IgougoOverwatch => "IGOUGO с наблюдением",
        }
    );
    let _ = writeln!(
        out,
        "| итог (T-RES-02) | боёв | доля |\n| --- | --- | --- |"
    );
    for oc in TacticalOutcome::ALL {
        let k = dist.get(&oc).copied().unwrap_or(0);
        let _ = writeln!(out, "| {oc:?} | {k} | {:.1}% |", k as f64 / n * 100.0);
    }
    let _ = writeln!(out, "\n| метрика | значение |\n| --- | --- |");
    let _ = writeln!(
        out,
        "| средний перцентиль T-RES-05 (40 опорных прогонов на бой) | {mean05:.1} |"
    );
    let _ = writeln!(
        out,
        "| средний перевес M | {:.2} |",
        mean(&|g| f64::from(g.margin))
    );
    let _ = writeln!(
        out,
        "| взято точек (из {}): боёв | {} |",
        hb.key_points.len(),
        points
            .iter()
            .map(|(k, v)| format!("{k}: {v}"))
            .collect::<Vec<_>>()
            .join(", ")
    );
    let _ = writeln!(
        out,
        "| потери шагов: атакующий / защитник | {:.2} / {:.2} |",
        mean(&|g| f64::from(g.lost[0])),
        mean(&|g| f64::from(g.lost[1]))
    );
    let _ = writeln!(
        out,
        "| средняя длина, ходов | {:.2} |",
        mean(&|g| f64::from(g.turns))
    );
    let _ = writeln!(
        out,
        "| приказ ИИ: среднее / максимум, мс (native, release) | {:.3} / {:.2} |",
        mean(&|g| g.mean_cmd) * 1000.0,
        max_cmd * 1000.0
    );
    let _ = writeln!(
        out,
        "| ход ИИ (все активации стороны за ход): максимум, мс | {:.2} |",
        max_turn * 1000.0
    );
    let _ = writeln!(out, "| сдач из-за отказа команды | {stuck} |");
    let _ = writeln!(
        out,
        "| время серии, с ({threads} потоков, с опорными прогонами) | {wall:.1} |"
    );
    let _ = writeln!(
        out,
        "\n| дециль перцентиля T-RES-05 | боёв |\n| --- | --- |"
    );
    for (k, c) in deciles.iter().enumerate() {
        let _ = writeln!(out, "| {}–{} | {c} |", k * 10, k * 10 + 10);
    }
    if let Some(p) = &o.json {
        let j = serde_json::json!({
            "battles": games.len(),
            "outcomes": dist.iter().map(|(k, v)| (format!("{k:?}"), *v)).collect::<BTreeMap<_, _>>(),
            "mean_percentile_t_res_05": mean05,
            "mean_margin": mean(&|g| f64::from(g.margin)),
            "deciles": deciles,
            "max_ai_command_ms": max_cmd * 1000.0,
            "max_ai_turn_ms": max_turn * 1000.0,
            "stuck": stuck,
        });
        fs::write(p, j.to_string()).map_err(|e| e.to_string())?;
    }
    match &o.report {
        Some(p) => fs::write(p, &out).map_err(|e| format!("{}: {e}", p.display()))?,
        None => print!("{out}"),
    }
    Ok(())
}

/// `sim check-data`: every `data/tactical/*/battle.json` loads, builds, its
/// locale keys exist in `data/tactical/locale/ru.json`, and the tactical
/// locales match each other.
pub fn check(data_dir: &Path, data: &GameData) -> Result<(), String> {
    let root = data_dir.join("tactical");
    if !root.is_dir() {
        return Ok(());
    }
    let rules = tactical_rules(data_dir)?;
    let read = |p: &Path| -> Result<serde_json::Value, String> {
        serde_json::from_str(&fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()))?)
            .map_err(|e| format!("{}: {e}", p.display()))
    };
    let ru = read(&root.join("locale").join("ru.json"))?;
    let en = read(&root.join("locale").join("en.json"))?;
    let (Some(ru_o), Some(en_o)) = (ru.as_object(), en.as_object()) else {
        return Err("data/tactical/locale: not JSON objects".into());
    };
    let diff: Vec<&String> = ru_o
        .keys()
        .filter(|k| !en_o.contains_key(*k))
        .chain(en_o.keys().filter(|k| !ru_o.contains_key(*k)))
        .collect();
    if !diff.is_empty() {
        return Err(format!("data/tactical/locale: ru/en keys differ: {diff:?}"));
    }
    let mut dirs: Vec<PathBuf> = fs::read_dir(&root)
        .map_err(|e| format!("{}: {e}", root.display()))?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.join("battle.json").is_file())
        .collect();
    dirs.sort();
    for d in &dirs {
        let (hb, map) = load_battle(d)?;
        let missing: Vec<&str> = hb
            .text_keys()
            .into_iter()
            .filter(|k| ru.get(*k).and_then(|v| v.as_str()).is_none())
            .collect();
        if !missing.is_empty() {
            return Err(format!(
                "{}: keys not in data/tactical/locale/ru.json: {missing:?}",
                d.display()
            ));
        }
        let b = build(
            &rules,
            data,
            &hb,
            map.as_ref(),
            hb.seed,
            TurnMode::default(),
        )
        .map_err(|e| format!("{}: {e}", d.display()))?;
        // The synthetic fallback builds too (no map data).
        build(&rules, data, &hb, None, hb.seed, TurnMode::default())
            .map_err(|e| format!("{} (synthetic map): {e}", d.display()))?;
        println!(
            "tactical/{}: ok ({} units, {} key points)",
            hb.id,
            b.units.len(),
            b.map.key_points.len()
        );
    }
    Ok(())
}
