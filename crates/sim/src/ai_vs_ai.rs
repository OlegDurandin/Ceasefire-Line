//! `sim ai-vs-ai`: many games of the AI against itself on one scenario
//! (stage 4, GDD section 17 «Исход сценария» and the scenario metrics).
//! Games run in parallel threads here, in the CLI; the core and the AI stay
//! single-threaded and deterministic: game i always uses seed `seed + i`.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use ceasefire_ai::series::{GameEnd, HintSummary};
use ceasefire_ai::{
    greedy::{greedy_full_information, greedy_observed},
    play_phase, play_phase_with_refusals, AiHints, AiParams, AiV1, FogAssumption, ForcedEnd,
};
use ceasefire_core::combat::Variance;
use ceasefire_core::data::GameData;
use ceasefire_core::error::RuleError;
use ceasefire_core::game::{
    Command, Event, GameState, NewGameOptions, NmReason, UnitId, VictoryLevel,
};
use ceasefire_core::hex::Hex;
use ceasefire_core::map::BridgeState;
use ceasefire_core::scenario::load_scenario;
use ceasefire_core::side::SideId;

use crate::combat_matrix::load_patched;
use crate::strike_diagnostics;

mod canal_audit;
mod engineers;

use canal_audit::{canal_audit_summary, canal_bank, ground_sam_destroyed, CanalAudit};
use engineers::{engineer_order, engineers_summary, render_engineers, Banks, SideEngineers};

/// Section 17 (designer decision 2026-11-26): each side 45–55% with a draw
/// counted as half a win, draws at most 35%.
const WIN_SHARE: (f64, f64) = (0.45, 0.55);
const MAX_DRAWS: f64 = 0.35;
/// Guards: phases per game, commands per phase (R-AI-02: budgets in operations).
const MAX_PHASES: u32 = 200;
const MAX_COMMANDS: u32 = 400;

pub struct Options {
    data: PathBuf,
    scenario: String,
    runs: u32,
    seed: u64,
    report: Option<PathBuf>,
    /// Summary metrics as JSON (for A/B tables).
    json: Option<PathBuf>,
    /// Player of each side, by side id: `greedy` or `v1`.
    players: Vec<Player>,
    /// Print a phase-by-phase trace of the game with this seed (stderr).
    trace: Option<u64>,
    /// Side with full information in the mixed comparison.
    fog_full_info: Option<u8>,
    /// Rule variants switched on over the scenario (`--variant a,b`).
    variants: BTreeMap<String, bool>,
    /// Rules values replaced (`--set section.key=value`).
    sets: Vec<(String, String)>,
    /// П10: loss draws (`binomial` | `sc`), sim only.
    variance: Variance,
    /// Hexes (offset `c,r;c,r`) whose first control by side 0 is reported
    /// (e.g. the Sinai passes: «выход к перевалам», section 17).
    watch: Vec<ceasefire_core::hex::Hex>,
    watch_nation: Option<String>,
    canal_audit: Option<(Hex, String)>,
    /// T1: write every ground attack as a tactical battle input here.
    dump: Option<PathBuf>,
    /// Scripted orders for one side on some turns (`crate::script`).
    script: Option<PathBuf>,
    /// JSON lines: side 0's attacks and bombardments of the first turns.
    battle_log: Option<PathBuf>,
    /// `--unit-log`: scripted formations' units at the end of each scripted phase.
    unit_log: Option<PathBuf>,
    /// R-ECO-01, GDD section 16: `--ai-bonus SIDE:PCT` (repeatable, deprecated) — income bonus only.
    options: NewGameOptions,
    /// R-MODE-02: `--difficulty SIDE:LEVEL` (repeatable) — the level's AI
    /// bonuses for SIDE and its player bonus (level 1: stars) for the other
    /// sides, from rules.json `difficulty`, resolved once the data is loaded.
    difficulty: Vec<(u8, String)>,
    /// R-MODE-02: `--ai-set SIDE:section.key=JSON` (repeatable) — `data/ai.json`
    /// values replaced for one side's v1 only (e.g. a «bold player»:
    /// `--ai-set 0:attack.nm_weight=0`); the other sides play `ai.json` as is.
    ai_sets: Vec<(u8, String, String)>,
    /// R-MODE-02: `--difficulty-file FILE` — the levels of `--difficulty` from
    /// a variant file (`data/difficulty-variants/*.json`) instead of
    /// rules.json; a level's `ai_nm_weight` goes to the AI side (v1 or v2).
    difficulty_file: Option<PathBuf>,
    /// R-MODE-02: `--difficulty-scale-easy SIDE:X` (repeatable) — the side's
    /// `difficulty_scale_easy` instead of the scenario's (tuning).
    difficulty_scale_easy: Vec<(u8, u16)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Player {
    Greedy,
    V1,
    /// AI v2 (R-AI-01): `ai.json` with its section `players.v2` laid over.
    V2,
}

impl Player {
    fn parse(s: &str) -> Result<Self, String> {
        match s {
            "greedy" => Ok(Self::Greedy),
            "v1" => Ok(Self::V1),
            "v2" => Ok(Self::V2),
            _ => Err(format!("unknown player `{s}` (greedy | v1 | v2)")),
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Greedy => "«жадина»",
            Self::V1 => "ИИ v1",
            Self::V2 => "ИИ v2",
        }
    }
}

/// What every game shares: data, scenario texts, the AI's weights and hints.
struct Shared {
    data: Arc<GameData>,
    texts: (String, String, Option<String>),
    params: AiParams,
    hints: AiHints,
    players: Vec<Player>,
    trace: Option<u64>,
    /// Side with full information in the mixed comparison.
    fog_full_info: Option<u8>,
    variants: BTreeMap<String, bool>,
    variance: Variance,
    watch: Vec<ceasefire_core::hex::Hex>,
    watch_nation: Option<String>,
    canal_audit: Option<(Hex, String)>,
    dump: Option<PathBuf>,
    scenario: String,
    script: Option<crate::script::Script>,
    battle_log: bool,
    unit_log: bool,
    options: NewGameOptions,
    /// Per-side v1 weights from `--ai-set` (sides without one use `params`).
    side_params: Vec<(SideId, AiParams)>,
    /// `--difficulty-scale-easy`: side id → `difficulty_scale_easy_pct`.
    difficulty_scale_easy: Vec<(u8, u16)>,
}

/// R-MODE-02: `data/ai.json` with the `--ai-set` values of `side` replaced.
#[cfg(test)]
fn side_params(ai_json: &str, sets: &[(u8, String, String)], side: u8) -> Result<AiParams, String> {
    player_side_params(ai_json, "v1", sets, side)
}

/// The weights of `side` played by AI `player` (`v1`, `v2`): its `ai.json`
/// (R-AI-01) with the side's `--ai-set` values replaced on top.
fn player_side_params(
    ai_json: &str,
    player: &str,
    sets: &[(u8, String, String)],
    side: u8,
) -> Result<AiParams, String> {
    let mut v = ceasefire_ai::player_json(ai_json, player)?;
    for (_, path, value) in sets.iter().filter(|(s, _, _)| *s == side) {
        let slot = path
            .split('.')
            .try_fold(&mut v, |node, key| node.get_mut(key))
            .ok_or_else(|| format!("--ai-set: no ai.json value `{path}`"))?;
        *slot = serde_json::from_str(value).map_err(|e| format!("--ai-set {path}: {e}"))?;
    }
    AiParams::from_json(&v.to_string())
}

/// R-MODE-02: the game options of `--difficulty` (scenario bonuses over
/// `--difficulty-file` or rules.json) and the per-side `ai.json` values:
/// a level's `ai_nm_weight` for its AI side first, then `--ai-set` (which
/// wins for the same key).
#[allow(clippy::type_complexity)]
fn resolve_difficulty(
    o: &Options,
    rules: &ceasefire_core::data::DifficultyRules,
    side_ids: &[u8],
    overrides: &ceasefire_core::data::DifficultyOverrides,
) -> Result<(NewGameOptions, Vec<(u8, String, String)>), String> {
    let levels = match &o.difficulty_file {
        Some(path) => ceasefire_core::data::DifficultyRules::from_variant_json(
            &fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?,
        )
        .map_err(|e| format!("{}: {e}", path.display()))?,
        None => rules.clone(),
    };
    let mut options = o.options.clone();
    let mut ai_sets: Vec<(u8, String, String)> = Vec::new();
    for (side, level) in &o.difficulty {
        let level = overrides
            .resolve(&levels, *side, level)
            .map_err(|e| format!("--difficulty: {e}"))?;
        options.set_difficulty(*side, side_ids, &level);
        if let Some(w) = level.ai_nm_weight {
            ai_sets.push((*side, "attack.nm_weight".to_owned(), w.to_string()));
        }
    }
    ai_sets.extend(o.ai_sets.iter().cloned());
    Ok((options, ai_sets))
}

pub fn parse_options(args: &[String]) -> Result<Options, String> {
    let mut o = Options {
        data: PathBuf::from("data"),
        scenario: "golan67".into(),
        runs: 500,
        seed: 1,
        report: None,
        json: None,
        players: vec![Player::Greedy, Player::Greedy],
        trace: None,
        fog_full_info: None,
        variants: BTreeMap::new(),
        sets: Vec::new(),
        variance: Variance::Binomial,
        watch: Vec::new(),
        watch_nation: None,
        canal_audit: None,
        dump: None,
        script: None,
        battle_log: None,
        unit_log: None,
        options: NewGameOptions::default(),
        difficulty: Vec::new(),
        ai_sets: Vec::new(),
        difficulty_file: None,
        difficulty_scale_easy: Vec::new(),
    };
    let mut it = args.iter();
    while let Some(flag) = it.next() {
        if flag == "--fog" {
            o.variants.insert("fog".into(), true);
            continue;
        }
        let value = it
            .next()
            .ok_or_else(|| format!("missing value for {flag}"))?;
        match flag.as_str() {
            "--data" => o.data = PathBuf::from(value),
            "--scenario" => o.scenario = value.clone(),
            "--runs" => o.runs = value.parse().map_err(|e| format!("--runs: {e}"))?,
            "--seed" => o.seed = value.parse().map_err(|e| format!("--seed: {e}"))?,
            "--report" => o.report = Some(PathBuf::from(value)),
            "--json" => o.json = Some(PathBuf::from(value)),
            "--fog-full-info" => {
                o.fog_full_info = Some(value.parse().map_err(|e| format!("--fog-full-info: {e}"))?);
                o.variants.insert("fog".into(), true);
            }
            "--trace" => o.trace = Some(value.parse().map_err(|e| format!("--trace: {e}"))?),
            "--variant" => {
                for v in value.split(',').filter(|v| !v.is_empty()) {
                    o.variants.insert(v.to_owned(), true);
                }
            }
            "--set" => {
                let (k, v) = value
                    .split_once('=')
                    .ok_or_else(|| format!("--set {value}: expected section.key=value"))?;
                o.sets.push((k.to_owned(), v.to_owned()));
            }
            "--dump-battles" => o.dump = Some(PathBuf::from(value)),
            "--script" => o.script = Some(PathBuf::from(value)),
            "--battle-log" => o.battle_log = Some(PathBuf::from(value)),
            "--unit-log" => o.unit_log = Some(PathBuf::from(value)),
            "--canal-audit" => {
                let (hex, formation) = value
                    .split_once(':')
                    .ok_or("expected --canal-audit COL,ROW:FORMATION")?;
                let (col, row) = hex
                    .split_once(',')
                    .ok_or("expected --canal-audit COL,ROW:FORMATION")?;
                let col = col.parse().map_err(|_| "invalid canal audit column")?;
                let row = row.parse().map_err(|_| "invalid canal audit row")?;
                if formation.is_empty() {
                    return Err("missing canal audit formation".into());
                }
                o.canal_audit = Some((
                    ceasefire_core::scenario::offset_to_axial([col, row]),
                    formation.to_owned(),
                ));
            }
            "--watch" => {
                for cr in value.split(';').filter(|x| !x.is_empty()) {
                    let (c, r) = cr
                        .split_once(',')
                        .ok_or_else(|| format!("--watch {cr}: expected c,r"))?;
                    let c: i32 = c.trim().parse().map_err(|e| format!("--watch: {e}"))?;
                    let r: i32 = r.trim().parse().map_err(|e| format!("--watch: {e}"))?;
                    o.watch
                        .push(ceasefire_core::scenario::offset_to_axial([c, r]));
                }
            }
            "--watch-nation" => o.watch_nation = Some(value.clone()),
            "--variance" => {
                o.variance = match value.as_str() {
                    "binomial" => Variance::Binomial,
                    "sc" => Variance::Sc,
                    _ => return Err(format!("--variance {value}: binomial | sc")),
                }
            }
            "--difficulty" => {
                let (side, level) = value
                    .split_once(':')
                    .ok_or_else(|| format!("--difficulty {value}: SIDE:LEVEL"))?;
                let side: u8 = side
                    .parse()
                    .map_err(|e| format!("--difficulty side: {e}"))?;
                o.difficulty.push((side, level.to_owned()));
            }
            "--difficulty-file" => o.difficulty_file = Some(PathBuf::from(value)),
            "--difficulty-scale-easy" => {
                let (side, x) = value
                    .split_once(':')
                    .ok_or_else(|| format!("--difficulty-scale-easy {value}: SIDE:X"))?;
                let side: u8 = side
                    .parse()
                    .map_err(|e| format!("--difficulty-scale-easy side: {e}"))?;
                let x: f64 = x
                    .parse()
                    .map_err(|e| format!("--difficulty-scale-easy: {e}"))?;
                if !(x > 0.0 && x <= ceasefire_core::scenario::MAX_DIFFICULTY_SCALE) {
                    return Err(format!("--difficulty-scale-easy {value}: outside (0, 4]"));
                }
                let pct = (x * 100.0).round() as u16;
                o.difficulty_scale_easy.push((side, pct));
            }
            "--ai-set" => {
                let (side, kv) = value
                    .split_once(':')
                    .ok_or_else(|| format!("--ai-set {value}: SIDE:section.key=value"))?;
                let side: u8 = side.parse().map_err(|e| format!("--ai-set side: {e}"))?;
                let (k, v) = kv
                    .split_once('=')
                    .ok_or_else(|| format!("--ai-set {value}: SIDE:section.key=value"))?;
                o.ai_sets.push((side, k.to_owned(), v.to_owned()));
            }
            // Deprecated alias (before 2026-11-29): the income bonus alone.
            "--ai-bonus" => {
                let (side, pct) = value
                    .split_once(':')
                    .ok_or_else(|| format!("--ai-bonus {value}: SIDE:PCT"))?;
                let side: u8 = side.parse().map_err(|e| format!("--ai-bonus side: {e}"))?;
                let pct: i16 = pct.parse().map_err(|e| format!("--ai-bonus pct: {e}"))?;
                o.options.income_bonus_pct.insert(side, pct);
            }
            "--players" => {
                o.players = value
                    .split(',')
                    .map(Player::parse)
                    .collect::<Result<_, _>>()?
            }
            _ => return Err(format!("unknown option {flag}")),
        }
    }
    Ok(o)
}

/// What one game left behind.
#[derive(Debug, Clone, Default)]
struct Game {
    winner: Option<SideId>,
    level: Option<VictoryLevel>,
    /// R-NM-02: ended by sudden death (NM), not by the date.
    sudden_death: bool,
    /// NM per side at the end.
    nm_end: Vec<(SideId, u8)>,
    /// Stage 4b step 8.1, per side: the first turn its NM was 0 at the end
    /// of a phase, and how many of its nations were out of the war then.
    nm_zero: BTreeMap<u8, (u32, u32)>,
    /// R-NM-02: steps taken out through exits, per side.
    exited: BTreeMap<u8, u32>,
    /// NM change per side by reason (R-NM-01).
    nm_by: BTreeMap<(u8, &'static str), i32>,
    turn: u32,
    vp: Vec<(SideId, i32)>,
    steps_lost: Vec<(SideId, u32)>,
    phases: u32,
    max_phase: (u128, u64, u32, u8),
    commands: u32,
    refused: u32,
    refusals_by_type: BTreeMap<String, u32>,
    phase_ends_early: u32,
    phase_ends_budget: u32,
    attacks: u32,
    bombardments: u32,
    retreats: u32,
    advances: u32,
    destroyed: u32,
    destroyed_encircled: u32,
    fired: Vec<String>,
    /// Steps lost by ground units out of supply (side's hex supply 0 at the
    /// start of the phase) and by units in supply.
    steps_encircled: u32,
    steps_frontal: u32,
    watched_nation: WatchedNation,
    /// Attacks whose forecast favours the attacker (E[defender] > E[attacker]).
    favourable_attacks: u32,
    /// First turn from which the VP leader never changes (None: tie at the end).
    turning_point: Option<u32>,
    /// R-AI-01 operations: phases with carried operations, and of those kept.
    ops_carried: u32,
    ops_kept: u32,
    /// Step 7 item 5 per side: reserves to own chokepoints, withdrawals.
    defend: BTreeMap<u8, (u32, u32)>,
    /// R-AI-01 п. 3 per side: MPP on reinforcement, purchases, boosts, transfers.
    spent: BTreeMap<u8, [u32; 4]>,
    reinforced_steps: BTreeMap<u8, u32>,
    /// R-TECH-02: tech boosts bought — id → (side, turn).
    boosts: BTreeMap<String, (u8, u32)>,
    /// MPP left unspent at the end, per side.
    mpp_left: BTreeMap<u8, u32>,
    /// Breakthrough forecasts against outcomes.
    breaches: Vec<(f64, bool)>,
    /// First turn side 0 controls any watched hex.
    watch_turn: Option<u32>,
    /// R-MOVE-02: usable canal bridges at the start of side 0's phase.
    canal_bridges: BTreeMap<u32, usize>,
    canal_audit: Option<CanalAudit>,
    /// Battles written by `--dump-battles`.
    dumped: u32,
    /// `--battle-log`: side 0's attacks and bombardments up to turn
    /// `BATTLE_LOG_TURNS`, with their inputs and results.
    battles: Vec<serde_json::Value>,
    /// Ground attack commands, those on HQs, and those whose HQ target was in
    /// contact (an enemy unit next to it) at the start of the phase.
    ground_attacks: u32,
    hq_attacks: u32,
    hq_attacks_in_contact: u32,
    /// R-MOVE-07 per side: moves made in a breakthrough and hexes entered by them.
    breakthrough: BTreeMap<u8, (u32, u32)>,
    /// `--unit-log` entries.
    unit_log: Vec<serde_json::Value>,
    /// R-NM-02 per side at the end: VP of held objectives and of exits.
    vp_objectives: BTreeMap<u8, i32>,
    vp_exits: BTreeMap<u8, i32>,
    /// R-NM-02 «коридор снабжения», per `supply_vp` entry (file order).
    corridors: Vec<Corridor>,
    /// R-NM-01 objectives (file order): who took each and when, flips.
    holds: Vec<Hold>,
    /// Turn of the first ground attack (first contact of a meeting engagement).
    first_attack: Option<u32>,
    /// R-ECO-01 `objective_income_mod`: objective MPP not received, per side.
    income_lost: BTreeMap<u8, u32>,
    /// R-EVT-01: the turn each event first fired.
    fired_turns: BTreeMap<String, u32>,
    /// R-EVT-02: decisions taken, with their turn.
    decisions: Vec<(String, u32)>,
    /// R-MOVE-05, R-AI-01 per side: transfers, and those between two sectors
    /// of the scenario's hints (from one sector, or from outside them, to another).
    transfers: BTreeMap<u8, (u32, u32)>,
    /// The same by route: (side, from sector, to sector, turn); «-» — outside the sectors.
    transfer_routes: Vec<(u8, String, String, u32)>,
    /// R-AIR-03: sortie and SAM results, by attacking side and turn.
    air_by_turn: BTreeMap<(u8, u32), AirMetrics>,
    covered_strikes: Vec<strike_diagnostics::Strike>,
    /// R-AI-01 v2 «удары по гарнизонам целей»: ground strike orders per
    /// side — (all, on a unit standing on an objective hex).
    garrison_strikes: BTreeMap<u8, (u32, u32)>,
    /// R-ENG-01, R-AI-01 v2: «Укрепить» orders per side.
    fortify_orders: BTreeMap<u8, u32>,
    /// R-MOVE-02, R-ENG-01 «переправа v2»: the map has a canal; engineer
    /// orders per side.
    has_canal: bool,
    engineers: BTreeMap<u8, SideEngineers>,
    /// R-ENG-01: completed fortifications at the end, by the hex's controller.
    forts_end: BTreeMap<u8, u32>,
    /// R-AIR-05, R-AI-01 v2: source strike orders per side, and the strikes
    /// that reached the source (`SourceStruck`).
    source_orders: BTreeMap<u8, u32>,
    source_hits: BTreeMap<u8, u32>,
    /// R-AIR-05: sources (base below the maximum) at 0 at the end, by owner.
    zeroed_sources_end: BTreeMap<u8, u32>,
    /// Stage 4b: ground units of each nation at supply 0 at the start of their
    /// side's phase, by turn.
    unsupplied: BTreeMap<String, BTreeMap<u32, u32>>,
    /// R-EVT-01: steps lost by each nation's units.
    nation_steps: BTreeMap<String, u32>,
    /// Ground attacks per (attacker side, sector of the defender's hex; «-» —
    /// outside the sectors): attacks, defender steps lost, attacker steps lost.
    combat_by: BTreeMap<(u8, String), (u32, u32, u32)>,
}

#[derive(Debug, Clone, Copy, Default, serde::Serialize)]
struct AirMetrics {
    sorties: u32,
    sorties_under_sam: u32,
    sam_loss_steps: u32,
    sorties_destroyed_by_sam: u32,
    #[serde(skip)]
    strikes: [StrikeMetrics; 2],
}

#[derive(Debug, Clone, Copy, Default)]
struct StrikeMetrics {
    strikes: u32,
    ground_strikes: u32,
    ground_steps_lost: u32,
    airfield_strikes: u32,
    airfield_steps_lost: u32,
}

#[derive(Clone, Copy, Default)]
struct UmbrellaWindow {
    strikes: [StrikeMetrics; 2],
    sam_loss_steps: u32,
    sorties_destroyed_by_sam: u32,
}

const UMBRELLA_EARLY_LAST_TURN: u32 = 5;
const UMBRELLA_WINDOWS: [&str; 2] = ["1–5", "6+"];

fn umbrella_windows(games: &[Game]) -> BTreeMap<u8, [UmbrellaWindow; 2]> {
    let mut sides = BTreeMap::<u8, [UmbrellaWindow; 2]>::new();
    for ((side, turn), air) in games.iter().flat_map(|game| &game.air_by_turn) {
        let window =
            &mut sides.entry(*side).or_default()[usize::from(*turn > UMBRELLA_EARLY_LAST_TURN)];
        window.sam_loss_steps += air.sam_loss_steps;
        window.sorties_destroyed_by_sam += air.sorties_destroyed_by_sam;
        for (total, part) in window.strikes.iter_mut().zip(air.strikes) {
            total.strikes += part.strikes;
            total.ground_steps_lost += part.ground_steps_lost;
            total.airfield_strikes += part.airfield_strikes;
            total.airfield_steps_lost += part.airfield_steps_lost;
        }
    }
    sides
}

fn umbrella_summary(games: &[Game]) -> serde_json::Value {
    let n = games.len().max(1) as f64;
    let count = |total: u32| serde_json::json!({"total": total, "per_game": f64::from(total) / n});
    let strike = |m: StrikeMetrics| {
        serde_json::json!({
            "strikes": count(m.strikes),
            "ground_steps_lost": count(m.ground_steps_lost),
            "airfield_strikes": count(m.airfield_strikes),
            "airfield_steps_lost": count(m.airfield_steps_lost),
        })
    };
    serde_json::json!(umbrella_windows(games)
        .into_iter()
        .map(|(side, windows)| {
            (
                side,
                UMBRELLA_WINDOWS
                    .into_iter()
                    .zip(windows)
                    .map(|(label, w)| {
                        (
                            label,
                            serde_json::json!({
                                "outside": strike(w.strikes[0]),
                                "covered": strike(w.strikes[1]),
                                "sam_loss_steps": count(w.sam_loss_steps),
                                "sorties_destroyed_by_sam": count(w.sorties_destroyed_by_sam),
                            }),
                        )
                    })
                    .collect::<BTreeMap<_, _>>(),
            )
        })
        .collect::<BTreeMap<_, _>>())
}

fn render_umbrellas(out: &mut String, games: &[Game], keys: &BTreeMap<u8, String>) {
    let n = games.len().max(1) as f64;
    let count = |total: u32| format!("{total} ({:.3})", f64::from(total) / n);
    out.push_str("\n## Удары и зонтики ПВО (R-AIR-03)\n\n");
    out.push_str("Суммы (средние на партию). Удар — вылет, дошедший до цели.\n\n");
    out.push_str("| Атакующий | Ходы | Удары под / вне | Наземные шаги цели под / вне | Удары по аэродромам под / вне | Шаги авиации на аэродромах под / вне | Шаги атакующего от ЗРК | Группы атакующего уничтожены ЗРК |\n");
    out.push_str("| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |\n");
    for (side, windows) in umbrella_windows(games) {
        let name = keys.get(&side).cloned().unwrap_or_else(|| side.to_string());
        for (label, w) in UMBRELLA_WINDOWS.into_iter().zip(windows) {
            let [outside, covered] = w.strikes;
            let pair = |a, b| format!("{} / {}", count(a), count(b));
            let _ = writeln!(
                out,
                "| {name} | {label} | {} | {} | {} | {} | {} | {} |",
                pair(covered.strikes, outside.strikes),
                pair(covered.ground_steps_lost, outside.ground_steps_lost),
                pair(covered.airfield_strikes, outside.airfield_strikes),
                pair(covered.airfield_steps_lost, outside.airfield_steps_lost),
                count(w.sam_loss_steps),
                count(w.sorties_destroyed_by_sam),
            );
        }
    }
}

fn air_metrics(commands: &[Command], events: &[Event], aircraft: &BTreeSet<UnitId>) -> AirMetrics {
    let mut result = AirMetrics {
        sorties: commands
            .iter()
            .filter(|command| {
                matches!(
                    command,
                    Command::AirStrike { .. }
                        | Command::AirStrikeAirfield { .. }
                        | Command::AirStrikeBridge { .. }
                )
            })
            .count() as u32,
        ..AirMetrics::default()
    };
    let mut sam_target = None;
    for event in events {
        match event {
            Event::SamFire { target, losses, .. } if aircraft.contains(target) => {
                if sam_target != Some(*target) {
                    result.sorties_under_sam += 1;
                }
                sam_target = Some(*target);
                result.sam_loss_steps += u32::from(*losses);
            }
            Event::AircraftDestroyed { unit } if sam_target == Some(*unit) => {
                result.sorties_destroyed_by_sam += 1;
                sam_target = None;
            }
            Event::AirStrike { unit, losses, .. } => {
                let bucket = &mut result.strikes[usize::from(sam_target == Some(*unit))];
                bucket.strikes += 1;
                bucket.ground_strikes += 1;
                bucket.ground_steps_lost += u32::from(*losses);
                sam_target = None;
            }
            Event::AirfieldStrike { unit, .. } => {
                let bucket = &mut result.strikes[usize::from(sam_target == Some(*unit))];
                bucket.strikes += 1;
                bucket.airfield_strikes += 1;
                sam_target = None;
            }
            Event::BridgeStrike { unit, .. } if aircraft.contains(unit) => {
                result.strikes[usize::from(sam_target == Some(*unit))].strikes += 1;
                sam_target = None;
            }
            Event::NationalMorale { .. } => {}
            _ => sam_target = None,
        }
    }
    result
}

/// R-AIR-02: AirfieldStrike reports the impact but not its steps lost. Replay
/// this rare command on a snapshot to isolate parked losses from air duels.
/// R-AI-01 v2 «удары по гарнизонам целей»: counts a ground strike order of
/// the active side, and whether its target stands on an objective hex.
fn garrison_strike(state: &GameState, command: &Command, totals: &mut BTreeMap<u8, (u32, u32)>) {
    let Command::AirStrike { target, .. } = command else {
        return;
    };
    let Some(u) = state.unit(*target) else {
        return;
    };
    let on = state.objectives().iter().any(|o| o.hex == u.hex);
    let t = totals.entry(state.active_side().0).or_default();
    t.0 += 1;
    t.1 += u32::from(on);
}

/// R-ENG-01, R-AIR-05: counts the active side's «Укрепить» and source strike orders.
fn new_orders(
    state: &GameState,
    command: &Command,
    fortify: &mut BTreeMap<u8, u32>,
    source: &mut BTreeMap<u8, u32>,
) {
    let side = state.active_side().0;
    match command {
        Command::Fortify { .. } => *fortify.entry(side).or_default() += 1,
        Command::AirStrikeSource { .. } => *source.entry(side).or_default() += 1,
        _ => {}
    }
}

fn airfield_steps(state: &GameState, command: &Command, totals: &mut [u32; 2]) {
    let Command::AirStrikeAirfield { unit, .. } = command else {
        return;
    };
    let mut snapshot = state.clone();
    let Ok(events) = snapshot.apply(command.clone()) else {
        return;
    };
    if !events
        .iter()
        .any(|e| matches!(e, Event::AirfieldStrike { .. }))
    {
        return;
    }
    let mut enemy: BTreeMap<_, _> = state
        .air_units()
        .filter(|air| air.side != state.active_side())
        .map(|air| (air.id, air.strength))
        .collect();
    for event in &events {
        if let Event::AirBattle {
            a,
            b,
            a_losses,
            b_losses,
        } = event
        {
            for (id, loss) in [(a, a_losses), (b, b_losses)] {
                if let Some(strength) = enemy.get_mut(id) {
                    *strength = strength.saturating_sub(*loss);
                }
            }
        }
    }
    let covered = events
        .iter()
        .any(|e| matches!(e, Event::SamFire { target, .. } if target == unit));
    totals[usize::from(covered)] += enemy
        .into_iter()
        .map(|(id, strength)| {
            u32::from(strength.saturating_sub(snapshot.air_unit(id).map_or(0, |air| air.strength)))
        })
        .sum::<u32>();
}

/// One objective over a game: the first turn each side held it at the end
/// of a phase, how often it passed from one side to the other, its holder at
/// the end. `last` is the holder at the previous look.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Hold {
    /// Offset `[col, row]`, as in the scenario files.
    hex: [i32; 2],
    first: [Option<u32>; 2],
    flips: u32,
    last: Option<u8>,
    /// First turn its garrison was at supply ≤ `isolated_source_cap` / at 0
    /// (stage 4b step 8.0c: the siege ring).
    isolated: Option<u32>,
    cut: Option<u32>,
    /// Ground attacks on a unit standing on it.
    attacks: u32,
}

/// Updates the objective holds after a phase (`turn` — the turn of that phase).
fn look_holds(s: &GameState, turn: u32, hs: &mut Vec<Hold>) {
    let objectives = s.objectives();
    if hs.len() != objectives.len() {
        // The first look: start from the scenario's control.
        *hs = objectives
            .iter()
            .map(|o| Hold {
                hex: ceasefire_core::scenario::axial_to_offset(o.hex),
                last: s.controller(o.hex).map(|c| c.0),
                ..Hold::default()
            })
            .collect();
        for h in hs.iter_mut() {
            if let Some(c) = h.last.filter(|c| *c < 2) {
                h.first[usize::from(c)] = Some(0);
            }
        }
    }
    for (h, o) in hs.iter_mut().zip(objectives) {
        let now = s.controller(o.hex).map(|c| c.0);
        if let Some(c) = now.filter(|c| *c < 2) {
            h.first[usize::from(c)].get_or_insert(turn);
        }
        if h.last.is_some() && now.is_some() && h.last != now {
            h.flips += 1;
        }
        if let Some(u) = s.unit_at(o.hex) {
            if u.supply <= s.data().rules.supply.isolated_source_cap {
                h.isolated.get_or_insert(turn);
            }
            if u.supply == 0 {
                h.cut.get_or_insert(turn);
            }
        }
        h.last = now;
    }
}

/// Per objective over a series: share of games each side held it at least
/// once and the median first turn, mean flips, share with a flip, holder at
/// the end. Objectives held from the start report turn 0.
fn hold_summary(games: &[Game]) -> Vec<serde_json::Value> {
    let n = games.len().max(1) as f64;
    let hexes: Vec<[i32; 2]> = games
        .first()
        .map(|g| g.holds.iter().map(|h| h.hex).collect())
        .unwrap_or_default();
    hexes
        .iter()
        .enumerate()
        .map(|(i, hex)| {
            let at = |g: &Game| g.holds.get(i).copied().unwrap_or_default();
            let side = |k: usize| {
                let mut t: Vec<u32> = games.iter().filter_map(|g| at(g).first[k]).collect();
                t.sort_unstable();
                serde_json::json!({
                    "held_once": t.len() as f64 / n,
                    "first_median": t.get(t.len() / 2),
                    "end": games.iter().filter(|g| at(g).last == u8::try_from(k).ok()).count() as f64 / n,
                })
            };
            serde_json::json!({
                "hex": hex,
                "sides": [side(0), side(1)],
                "flips_mean": games.iter().map(|g| f64::from(at(g).flips)).sum::<f64>() / n,
                "flipped": games.iter().filter(|g| at(g).flips > 0).count() as f64 / n,
                "isolated": games.iter().filter(|g| at(g).isolated.is_some()).count() as f64 / n,
                "cut": games.iter().filter(|g| at(g).cut.is_some()).count() as f64 / n,
                "attacks_mean": games.iter().map(|g| f64::from(at(g).attacks)).sum::<f64>() / n,
            })
        })
        .collect()
}

/// One `supply_vp` entry over a game: open at the end of some phase after
/// turn 1, open at the end, first turn an enemy held the hex.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Corridor {
    open_once: bool,
    open_end: bool,
    lost_turn: Option<u32>,
}

/// Turn of the first ground attack over a series: share of games with one,
/// the median, games by turn.
fn first_attack(games: &[Game]) -> serde_json::Value {
    let n = games.len().max(1) as f64;
    let mut t: Vec<u32> = games.iter().filter_map(|g| g.first_attack).collect();
    t.sort_unstable();
    serde_json::json!({
        "share": t.len() as f64 / n,
        "median": t.get(t.len() / 2),
        "by_turn": t.iter().fold(BTreeMap::<u32, u32>::new(), |mut m, x| {
            *m.entry(*x).or_default() += 1;
            m
        }),
    })
}

/// R-NM-02: the entry's side has hex supply ≥ `min_supply` at its hex now.
fn corridor_open(s: &GameState, e: &ceasefire_core::game::SupplyVp) -> bool {
    s.hex_supply(e.side)
        .is_ok_and(|m| m.get(e.hex) >= e.min_supply)
}

/// Updates the corridors after a phase (`turn` — the turn of that phase).
fn look_corridors(s: &GameState, turn: u32, cs: &mut Vec<Corridor>) {
    let entries = &s.conditions().supply_vp;
    cs.resize(entries.len(), Corridor::default());
    for (c, e) in cs.iter_mut().zip(entries) {
        if turn > 1 && corridor_open(s, e) {
            c.open_once = true;
        }
        if c.lost_turn.is_none() && s.controller(e.hex).is_some_and(|h| h != e.side) {
            c.lost_turn = Some(turn);
        }
    }
}

/// Shares over a series, per `supply_vp` entry: open at least once, open at
/// the end, hex lost to the enemy, the median turn of the loss.
fn corridor_summary(games: &[Game]) -> Vec<serde_json::Value> {
    let n = games.len().max(1) as f64;
    let k = games.iter().map(|g| g.corridors.len()).max().unwrap_or(0);
    (0..k)
        .map(|i| {
            let at = |g: &Game| g.corridors.get(i).copied().unwrap_or_default();
            let share =
                |f: &dyn Fn(Corridor) -> bool| games.iter().filter(|g| f(at(g))).count() as f64 / n;
            let mut lost: Vec<u32> = games.iter().filter_map(|g| at(g).lost_turn).collect();
            lost.sort_unstable();
            serde_json::json!({
                "open_once": share(&|c| c.open_once),
                "open_end": share(&|c| c.open_end),
                "lost": lost.len() as f64 / n,
                "lost_median_turn": lost.get(lost.len() / 2),
            })
        })
        .collect()
}

/// Strength and «encircled» of every ground unit at the last look.
type Snapshot = BTreeMap<UnitId, (u8, bool)>;

#[derive(Debug, Clone, Default)]
struct WatchedNation {
    encircled: u32,
    frontal: u32,
    exited: u32,
    exit_vp: i32,
}

impl WatchedNation {
    fn losses(&mut self, encircled: bool) -> &mut u32 {
        if encircled {
            &mut self.encircled
        } else {
            &mut self.frontal
        }
    }

    fn record_exit(&mut self, steps: u8, vp: i32, encircled: bool) {
        let steps = u32::from(steps);
        let losses = self.losses(encircled);
        *losses = losses.saturating_sub(steps);
        self.exited += steps;
        self.exit_vp += vp;
    }

    fn add_phase(&mut self, phase: Self) {
        self.encircled += phase.encircled;
        self.frontal += phase.frontal;
        self.exited += phase.exited;
        self.exit_vp += phase.exit_vp;
    }
}

impl Game {
    /// R-NM-02: what the threshold hint reads of the game (`ceasefire_ai::series`).
    fn end(&self) -> GameEnd {
        GameEnd {
            winner: self.winner,
            sudden_death: self.sudden_death,
            vp: self.vp.clone(),
        }
    }

    /// R-NM-02: leaving the map does not cost steps or morale.
    fn exclude_departure(&mut self, steps: u8, encircled: bool) {
        let losses = if encircled {
            &mut self.steps_encircled
        } else {
            &mut self.steps_frontal
        };
        *losses = losses.saturating_sub(u32::from(steps));
    }
}

/// Steps lost since `prev`, split into encircled and in-supply.
fn charge_steps(s: &GameState, prev: &Snapshot, watched: &BTreeSet<UnitId>, g: &mut Game) {
    for (id, (strength, encircled)) in prev {
        let now = s.unit(*id).map_or(0, |u| u.strength);
        let lost = u32::from(strength.saturating_sub(now));
        if lost > 0 && watched.contains(id) {
            *g.watched_nation.losses(*encircled) += lost;
        }
        if *encircled {
            g.steps_encircled += lost;
        } else {
            g.steps_frontal += lost;
        }
    }
}

/// Every ground unit with «encircled» = its side's hex supply is 0 (R-NM-01).
fn snapshot(s: &GameState) -> Snapshot {
    let mut supply = BTreeMap::new();
    s.units()
        .map(|u| {
            let map = supply
                .entry(u.side)
                .or_insert_with(|| s.hex_supply(u.side).ok());
            let encircled = map.as_ref().is_none_or(|m| m.get(u.hex) == 0);
            (u.id, (u.strength, encircled))
        })
        .collect()
}

/// Turns covered by `--battle-log`.
const BATTLE_LOG_TURNS: u32 = 3;

/// `--battle-log`: the inputs of a ground attack or bombardment before it is
/// applied (the same explain functions as the forecast, R-UI-04).
fn battle_entry(s: &GameState, cmd: &ceasefire_core::game::Command) -> Option<serde_json::Value> {
    use ceasefire_core::game::Command;
    let (kind, unit, target) = match cmd {
        Command::Attack { unit, target } => ("attack", *unit, *target),
        Command::Bombard { unit, target } => ("bombard", *unit, *target),
        _ => return None,
    };
    let a = s.unit(unit)?;
    let d = s.unit(target)?;
    let inputs = match kind {
        "attack" => serde_json::to_value(s.explain_attack(unit, target).ok()?).ok()?,
        _ => serde_json::to_value([s.explain_bombard(unit, target).ok()?]).ok()?,
    };
    let rules = &s.data().rules.combat;
    let params: Vec<_> =
        serde_json::from_value::<Vec<ceasefire_core::combat::FireInput>>(inputs.clone())
            .ok()?
            .iter()
            .map(|i| ceasefire_core::combat::fire_params(rules, i))
            .collect();
    Some(serde_json::json!({
        "turn": s.turn(),
        "night": s.is_night(),
        "kind": kind,
        "attacker": { "id": unit.0, "class": a.class, "name": a.name, "formation": a.formation,
            "hex": ceasefire_core::scenario::axial_to_offset(a.hex), "strength": a.strength,
            "supply": a.supply, "readiness": a.readiness_pct(&s.data().rules.readiness) },
        "defender": { "id": target.0, "class": d.class, "name": d.name,
            "hex": ceasefire_core::scenario::axial_to_offset(d.hex), "strength": d.strength,
            "supply": d.supply, "entrenchment": d.entrenchment,
            "terrain": s.map().cell(d.hex).map(|c| c.terrain.clone()) },
        "inputs": inputs,
        "params": params,
    }))
}

/// Results of the logged fights, in command order (one result event each).
fn fill_results(seed: u64, logged: &mut [serde_json::Value], events: &[Event]) {
    // Air strikes and the other side's fights give no such event; results
    // are matched in order by attacker and defender ids.
    let mut results = events.iter().filter_map(|e| match e {
        Event::CombatResolved {
            attacker,
            defender,
            attacker_losses,
            defender_losses,
            ..
        } => Some((
            Some(*attacker_losses),
            *defender_losses,
            *attacker,
            *defender,
        )),
        Event::Bombarded {
            unit,
            target,
            losses,
            ..
        } => Some((None, *losses, *unit, *target)),
        _ => None,
    });
    for entry in logged.iter_mut() {
        let a = entry["attacker"]["id"].as_u64();
        let d = entry["defender"]["id"].as_u64();
        if let Some((al, dl, _, _)) = results
            .by_ref()
            .find(|x| Some(u64::from(x.2 .0)) == a && Some(u64::from(x.3 .0)) == d)
        {
            entry["seed"] = serde_json::json!(seed);
            entry["attacker_losses"] = serde_json::json!(al);
            entry["defender_losses"] = serde_json::json!(dl);
        }
    }
}

fn refusal_type(error: &RuleError) -> String {
    match error {
        RuleError::IllegalMove { reason, .. } => format!("IllegalMove.{reason:?}"),
        RuleError::IllegalAttack { reason, .. } => format!("IllegalAttack.{reason:?}"),
        RuleError::IllegalTransfer { reason, .. } => format!("IllegalTransfer.{reason:?}"),
        RuleError::IllegalEconomy(reason) => format!("IllegalEconomy.{reason:?}"),
        RuleError::IllegalAir { reason, .. } => format!("IllegalAir.{reason:?}"),
        RuleError::IllegalHeli { reason, .. } => format!("IllegalHeli.{reason:?}"),
        RuleError::IllegalBridge { reason, .. } => format!("IllegalBridge.{reason:?}"),
        RuleError::IllegalFortify { reason, .. } => format!("IllegalFortify.{reason:?}"),
        RuleError::IllegalDecision { reason, .. } => format!("IllegalDecision.{reason:?}"),
        other => format!("{other:?}")
            .split([' ', '('])
            .next()
            .unwrap_or_default()
            .to_owned(),
    }
}

fn play_one(sh: &Shared, seed: u64) -> Result<Game, String> {
    let texts = &sh.texts;
    let mut setup =
        load_scenario(&texts.0, &texts.1, texts.2.as_deref()).map_err(|e| e.to_string())?;
    setup.seed = seed;
    for (k, v) in &sh.variants {
        setup.variants.insert(k.clone(), *v);
    }
    for (side, pct) in &sh.difficulty_scale_easy {
        let s = setup
            .sides
            .iter_mut()
            .find(|s| s.id == SideId(*side))
            .ok_or_else(|| format!("--difficulty-scale-easy: unknown side {side}"))?;
        s.difficulty_scale_easy_pct = *pct;
    }
    sh.options.apply(&mut setup).map_err(|e| e.to_string())?;
    let (mut s, _) = GameState::new(Arc::clone(&sh.data), setup).map_err(|e| e.to_string())?;
    if let Some(nation) = sh
        .watch_nation
        .as_deref()
        .filter(|nation| !s.nations().contains_key(*nation))
    {
        return Err(format!("--watch-nation: unknown nation `{nation}`"));
    }
    s.set_variance(sh.variance);
    let mut g = Game::default();
    let audit_bank = sh
        .canal_audit
        .as_ref()
        .map(|(hex, _)| canal_bank(&s, *hex))
        .transpose()?;
    g.canal_audit = audit_bank.as_ref().map(|_| CanalAudit::default());
    let mut leaders: Vec<(u32, Option<SideId>)> = Vec::new();
    let mut v1 = sh.side_params.iter().fold(
        AiV1::new(sh.params.clone(), sh.hints.clone(), seed).with_fog_trace(sh.trace == Some(seed)),
        |ai, (side, p)| ai.with_side_params(*side, p.clone()),
    );
    look_holds(&s, 0, &mut g.holds);
    if sh
        .watch
        .iter()
        .any(|&hex| s.controller(hex) == Some(SideId(0)))
    {
        g.watch_turn = Some(0);
    }
    let has_canal = s.map().canals().next().is_some();
    let banks = Banks::new(&s, sh.params.moves.defend_radius);
    g.has_canal = has_canal;
    let mut watched = BTreeSet::new();
    while s.outcome().is_none() && g.phases < MAX_PHASES {
        if has_canal && s.active_side() == SideId(0) {
            let built = s
                .map()
                .bridges()
                .filter(|(edge, state)| {
                    let (a, b) = edge.hexes();
                    *state == BridgeState::Built && s.map().has_canal(a, b)
                })
                .count();
            g.canal_bridges.insert(s.turn(), built);
        }
        let player = sh
            .players
            .get(usize::from(s.active_side().0))
            .copied()
            .unwrap_or(Player::Greedy);
        // Encirclement is taken at the start of the phase; strengths after every command.
        let start = snapshot(&s);
        let encircled: BTreeMap<UnitId, bool> = start.iter().map(|(k, v)| (*k, v.1)).collect();
        let mut prev = start;
        let mut look = |st: &GameState, g: &mut Game| {
            if let Some(nation) = sh.watch_nation.as_deref() {
                watched.extend(st.units().filter_map(|u| {
                    (u.nation.as_deref() == Some(nation)
                        && st
                            .data()
                            .units
                            .get(&u.class)
                            .is_ok_and(|c| c.target_class.is_ground()))
                    .then_some(u.id)
                }));
            }
            charge_steps(st, &prev, &watched, g);
            prev = st
                .units()
                .map(|u| {
                    (
                        u.id,
                        (u.strength, encircled.get(&u.id).copied().unwrap_or(false)),
                    )
                })
                .collect();
        };
        let mut steps = Game::default();
        // HQs of the side not moving, in contact at the start of the phase.
        let active = s.active_side();
        let rollers = if active == SideId(0) && audit_bank.is_some() {
            CanalAudit::roller_units(&s)
        } else {
            Vec::new()
        };
        let hq_contact: BTreeMap<UnitId, bool> = s
            .units()
            .filter(|u| u.side != active && u.hq_rating.is_some())
            .map(|h| {
                (
                    h.id,
                    s.units()
                        .any(|e| e.side == active && e.hex.is_adjacent(h.hex)),
                )
            })
            .collect();
        let mut hq_seen = (0u32, 0u32, 0u32);
        let mut logged: Vec<serde_json::Value> = Vec::new();
        // Attacks of the phase: (attacker, defender) → the defender's sector.
        let mut attacked: BTreeMap<(UnitId, UnitId), (String, [i32; 2])> = BTreeMap::new();
        let mut dump = |st: &GameState, cmd: &ceasefire_core::game::Command| {
            if let Some(audit) = &mut g.canal_audit {
                audit.sam_ground_losses += u32::from(ground_sam_destroyed(st, cmd));
                if let Some(bank) = &audit_bank {
                    audit.observe_roller(st, bank, &rollers);
                }
            }
            if let ceasefire_core::game::Command::Attack { unit, target } = cmd {
                if let Some(d) = st.unit(*target) {
                    let name = sh
                        .hints
                        .sectors
                        .iter()
                        .find(|(_, hs)| hs.contains(&d.hex))
                        .map_or_else(|| "-".to_owned(), |(id, _)| id.clone());
                    attacked.insert(
                        (*unit, *target),
                        (name, ceasefire_core::scenario::axial_to_offset(d.hex)),
                    );
                }
            }
            if sh.battle_log && st.active_side() == SideId(0) && st.turn() <= BATTLE_LOG_TURNS {
                if let Some(entry) = battle_entry(st, cmd) {
                    logged.push(entry);
                }
            }
            if let ceasefire_core::game::Command::Move { unit, path } = cmd {
                if let Some(u) = st.unit(*unit).filter(|u| u.breakthrough) {
                    let e = g.breakthrough.entry(u.side.0).or_default();
                    e.0 += 1;
                    e.1 += u32::try_from(path.len()).unwrap_or(u32::MAX);
                }
            }
            if let ceasefire_core::game::Command::Attack { target, .. } = cmd {
                hq_seen.0 += 1;
                if let Some(c) = hq_contact.get(target) {
                    hq_seen.1 += 1;
                    hq_seen.2 += u32::from(*c);
                }
            }
            if let Some(dir) = &sh.dump {
                if let Some(input) = crate::battles::battle_of(st, cmd) {
                    let name = format!("{}-{seed}-{}", sh.scenario, g.dumped);
                    if crate::battles::write(dir, &name, &input).is_ok() {
                        g.dumped += 1;
                    }
                }
            }
        };
        let mover = s.active_side().0;
        let phase_turn = s.turn();
        let full_info = sh.fog_full_info == Some(mover);
        let trace_fog = sh.trace == Some(seed) && s.variants().fog && !full_info;
        let log_assumptions = |entries: &[FogAssumption]| {
            for a in entries {
                eprintln!(
                    "turn {phase_turn} side {mover} | fog estimate of {:?} (side {}, {}): {} steps, remembered={}",
                    a.contact, a.side.0, a.class, a.strength, a.remembered
                );
            }
        };
        let aircraft = s.air_units().map(|u| u.id).collect();
        // Stage 4b: own ground units at supply 0 at the start of the phase, by nation.
        for u in s.units().filter(|u| {
            u.side.0 == mover
                && u.hq_rating.is_none()
                && u.supply == 0
                && s.data()
                    .units
                    .get(&u.class)
                    .is_ok_and(|c| c.target_class.is_ground())
        }) {
            if let Some(n) = &u.nation {
                *g.unsupplied
                    .entry(n.clone())
                    .or_default()
                    .entry(phase_turn)
                    .or_default() += 1;
            }
        }
        let orders: Option<Vec<crate::script::Order>> = sh
            .script
            .as_ref()
            .and_then(|x| x.orders(&s))
            .map(<[_]>::to_vec);
        let scripted = |st: &GameState| orders.as_deref().and_then(|o| crate::script::next(st, o));
        // `--unit-log`: where the scripted units start the phase.
        let starts: BTreeMap<UnitId, (ceasefire_core::hex::Hex, u32)> = match (&orders, sh.unit_log)
        {
            (Some(o), true) => s
                .units()
                .filter(|u| {
                    o.iter()
                        .any(|x| u.formation.as_deref() == Some(x.formation.as_str()))
                })
                .map(|u| (u.id, (u.hex, u.ap_halves)))
                .collect(),
            _ => BTreeMap::new(),
        };
        let mut parked_losses = [0; 2];
        let covered_before_phase = g.covered_strikes.len();
        let phase_started = Instant::now();
        let mut greedy_trace = Vec::new();
        let r = match player {
            Player::Greedy => play_phase(
                &mut s,
                |st| {
                    look(st, &mut steps);
                    let c = scripted(st).unwrap_or_else(|| {
                        if full_info {
                            greedy_full_information(st)
                        } else {
                            greedy_observed(
                                st,
                                &v1.params_for(SideId(mover)).fog,
                                trace_fog.then_some(&mut greedy_trace),
                            )
                        }
                    });
                    if trace_fog {
                        log_assumptions(&greedy_trace);
                        greedy_trace.clear();
                    }
                    g.covered_strikes
                        .extend(strike_diagnostics::observe(st, &c, seed));
                    garrison_strike(st, &c, &mut g.garrison_strikes);
                    new_orders(st, &c, &mut g.fortify_orders, &mut g.source_orders);
                    engineer_order(st, &c, banks.as_ref(), &mut g.engineers);
                    airfield_steps(st, &c, &mut parked_losses);
                    dump(st, &c);
                    c
                },
                MAX_COMMANDS,
            ),
            Player::V1 | Player::V2 => {
                let max = v1.max_commands_for(s.active_side());
                let retry = s.variants().fog && !full_info;
                play_phase_with_refusals(
                    &mut s,
                    |st, rejected| {
                        if let Some(command) = rejected {
                            v1.on_refused(st, command);
                        }
                        look(st, &mut steps);
                        let c = scripted(st).unwrap_or_else(|| {
                            if full_info {
                                v1.next_full_information(st)
                            } else {
                                let command = v1.next(st);
                                if trace_fog {
                                    log_assumptions(v1.fog_assumptions());
                                }
                                command
                            }
                        });
                        if trace_fog && st.clone().apply(c.clone()).is_err() {
                            let projected = v1.projected_order_error(st, &c);
                            eprintln!(
                                "projection turn {phase_turn} side {mover} | {c:?} | {projected:?}"
                            );
                        }
                        g.covered_strikes
                            .extend(strike_diagnostics::observe(st, &c, seed));
                        garrison_strike(st, &c, &mut g.garrison_strikes);
                        new_orders(st, &c, &mut g.fortify_orders, &mut g.source_orders);
                        engineer_order(st, &c, banks.as_ref(), &mut g.engineers);
                        airfield_steps(st, &c, &mut parked_losses);
                        dump(st, &c);
                        c
                    },
                    max,
                    retry,
                )
            }
        }
        .map_err(|e| e.to_string())?;
        g.max_phase =
            g.max_phase
                .max((phase_started.elapsed().as_micros(), seed, phase_turn, mover));
        let mut air = air_metrics(&r.commands, &r.events, &aircraft);
        let hits = r
            .events
            .iter()
            .filter(|e| matches!(e, Event::SourceStruck { .. }))
            .count() as u32;
        if hits > 0 {
            *g.source_hits.entry(mover).or_default() += hits;
        }
        if let (Some(audit), Some(bank)) = (&mut g.canal_audit, &audit_bank) {
            if mover == 0 {
                audit.observe_roller(&s, bank, &rollers);
                audit.record_air_phase(
                    bank,
                    phase_turn,
                    &r.events,
                    &aircraft,
                    air,
                    covered_before_phase,
                );
            }
            if r.events.iter().any(|event| {
                matches!(
                    event,
                    Event::RollerBridgeDeployed {
                        side: SideId(0),
                        ..
                    }
                )
            }) {
                audit.roller_deployed.get_or_insert(phase_turn);
                audit.first_bridge.get_or_insert(phase_turn);
            }
            if audit.first_bridge.is_none()
                && r.events.iter().any(|event| {
                    matches!(
                        event,
                        Event::BridgeBuilt { unit, completed: true, .. }
                            if s.unit(*unit).is_some_and(|builder| builder.side == SideId(0))
                    )
                })
            {
                audit.first_bridge = Some(s.turn());
            }
        }
        for (strike, losses) in air.strikes.iter_mut().zip(parked_losses) {
            strike.airfield_steps_lost = losses;
        }
        g.air_by_turn.insert((mover, phase_turn), air);
        if !logged.is_empty() {
            fill_results(seed, &mut logged, &r.events);
            g.battles.append(&mut logged);
        }
        g.ground_attacks += hq_seen.0;
        g.hq_attacks += hq_seen.1;
        g.hq_attacks_in_contact += hq_seen.2;
        if let Some(o) = &orders {
            if sh.unit_log {
                g.unit_log.extend(unit_entries(&s, seed, o, &starts));
            }
        }
        // The closing EndPhase: losses up to the next side's phase start (attrition).
        look(&s, &mut steps);
        for event in &r.events {
            match event {
                Event::UnitExited {
                    unit,
                    steps: count,
                    vp,
                    ..
                } => {
                    let in_pocket = encircled.get(unit).copied().unwrap_or(false);
                    steps.exclude_departure(*count, in_pocket);
                    if watched.contains(unit) {
                        steps.watched_nation.record_exit(*count, *vp, in_pocket);
                    }
                }
                Event::UnitWithdrawn { unit, steps: count } => {
                    let Some(&in_pocket) = encircled.get(unit) else {
                        continue;
                    };
                    steps.exclude_departure(*count, in_pocket);
                    if watched.contains(unit) {
                        let national_losses = steps.watched_nation.losses(in_pocket);
                        *national_losses = national_losses.saturating_sub(u32::from(*count));
                    }
                }
                _ => {}
            }
        }
        if sh.watch_nation.is_some() {
            g.watched_nation.add_phase(steps.watched_nation);
        }
        // The phase just played: the next side's phase has begun on this turn,
        // or side 0's on the next one.
        let played = if s.active_side() == SideId(0) && s.outcome().is_none() {
            s.turn().saturating_sub(1)
        } else {
            s.turn()
        };
        look_corridors(&s, played, &mut g.corridors);
        look_holds(&s, played, &mut g.holds);
        for side in s.sides() {
            if side.national_morale_pct == 0 && !g.nm_zero.contains_key(&side.id.0) {
                let out = s
                    .nations()
                    .iter()
                    .filter(|(n, sd)| **sd == side.id && s.in_ceasefire(n))
                    .count();
                g.nm_zero
                    .insert(side.id.0, (played, u32::try_from(out).unwrap_or(u32::MAX)));
            }
        }
        if hq_seen.0 > 0 && g.first_attack.is_none() {
            g.first_attack = Some(played);
        }
        if g.watch_turn.is_none()
            && !sh.watch.is_empty()
            && r.events.iter().any(|event| {
                matches!(event, Event::HexCaptured { hex, side: SideId(0), .. }
                    if sh.watch.contains(hex))
            })
        {
            g.watch_turn = Some(phase_turn);
        }
        g.steps_encircled += steps.steps_encircled;
        g.steps_frontal += steps.steps_frontal;
        g.phases += 1;
        if s.active_side() == SideId(0) || s.outcome().is_some() {
            let vp = s.victory_points();
            let best = vp.iter().map(|v| v.1).max().unwrap_or(0);
            let top: Vec<SideId> = vp.iter().filter(|v| v.1 == best).map(|v| v.0).collect();
            // The turn just finished (the next one has begun unless the game is over).
            let done = if s.outcome().is_some() {
                s.turn()
            } else {
                s.turn() - 1
            };
            leaders.push((done, (top.len() == 1).then(|| top[0])));
        }
        if sh.trace == Some(seed) {
            for (command, error) in &r.refusals {
                eprintln!("refused turn {phase_turn} side {mover} | {command:?} | {error}");
            }
            let roles = v1
                .phase_plan(phase_turn, SideId(mover))
                .map(|plan| (&plan.guard, &plan.withdraw, &plan.exploitation));
            eprintln!(
                "orders turn {phase_turn} side {mover} | guard/withdraw/exploitation {roles:?} | refused {} | {:?}",
                r.refused, r.commands
            );
        }
        if sh.trace == Some(seed) && !trace_fog {
            let holders: Vec<String> = s
                .objectives()
                .iter()
                .map(|o| {
                    format!(
                        "{:?}:{:?}",
                        ceasefire_core::scenario::axial_to_offset(o.hex),
                        s.controller(o.hex).map(|c| c.0)
                    )
                })
                .collect();
            let near: Vec<String> = s
                .objectives()
                .iter()
                .map(|o| {
                    let mut d: Vec<(u32, String, u8, u8)> = s
                        .units()
                        .map(|u| (u.hex.distance(o.hex), u.class.clone(), u.side.0, u.strength))
                        .filter(|x| x.0 <= 3)
                        .collect();
                    d.sort();
                    format!(
                        "{:?}: {}",
                        ceasefire_core::scenario::axial_to_offset(o.hex),
                        d.iter()
                            .map(|x| format!(
                                "{}{}@{}({})",
                                if x.2 == 0 { "I" } else { "S" },
                                x.1.get(..3).unwrap_or(&x.1),
                                x.0,
                                x.3
                            ))
                            .collect::<Vec<_>>()
                            .join(" ")
                    )
                })
                .collect();
            let cmds: Vec<String> = r
                .commands
                .iter()
                .map(|c| {
                    format!("{c:?}")
                        .split_whitespace()
                        .next()
                        .unwrap_or("")
                        .to_owned()
                })
                .collect();
            eprintln!(
                "turn {} side {} | {} | cmds {:?}\n    {}",
                s.turn(),
                s.active_side().0,
                holders.join(" "),
                cmds,
                near.join("\n    ")
            );
            // Every ground unit: side, class, offset hex, strength / supply.
            for side in [0u8, 1] {
                let mut units: Vec<String> = s
                    .units()
                    .filter(|u| {
                        u.side.0 == side
                            && s.data()
                                .units
                                .get(&u.class)
                                .is_ok_and(|c| c.target_class.is_ground())
                    })
                    .map(|u| {
                        let [c, r] = ceasefire_core::scenario::axial_to_offset(u.hex);
                        format!(
                            "{}({},{}){}/{}",
                            u.class.get(..3).unwrap_or(&u.class),
                            c,
                            r,
                            u.strength,
                            u.supply
                        )
                    })
                    .collect();
                units.sort();
                eprintln!("    units {side}: {}", units.join(" "));
            }
        }
        g.commands += r.commands.len() as u32;
        g.refused += r.refused;
        for (_, error) in &r.refusals {
            *g.refusals_by_type.entry(refusal_type(error)).or_default() += 1;
        }
        match r.forced_end {
            Some(ForcedEnd::Refusal) => g.phase_ends_early += 1,
            Some(ForcedEnd::CommandBudget) => g.phase_ends_budget += 1,
            None => (),
        }
        let mut ev_turn = phase_turn;
        for e in &r.events {
            match e {
                Event::PhaseStarted { turn, .. } => ev_turn = *turn,
                Event::DecisionTaken { id, .. } => g.decisions.push((id.clone(), ev_turn)),
                Event::Transferred { path, .. } => {
                    let sector = |h: &ceasefire_core::hex::Hex| {
                        sh.hints.sectors.iter().position(|(_, hs)| hs.contains(h))
                    };
                    let e = g.transfers.entry(mover).or_default();
                    e.0 += 1;
                    if let (Some(a), Some(b)) = (path.first(), path.last()) {
                        if sector(b).is_some() && sector(a) != sector(b) {
                            e.1 += 1;
                        }
                        let name = |h| {
                            sector(h)
                                .map_or_else(|| "-".to_owned(), |i| sh.hints.sectors[i].0.clone())
                        };
                        g.transfer_routes.push((mover, name(a), name(b), ev_turn));
                    }
                }
                _ => {}
            }
            match e {
                Event::CombatResolved {
                    exchange,
                    attacker,
                    defender,
                    attacker_losses,
                    defender_losses,
                    ..
                } => {
                    if let Some((sector, hex)) = attacked.get(&(*attacker, *defender)) {
                        if let Some(h) = g.holds.iter_mut().find(|h| h.hex == *hex) {
                            h.attacks += 1;
                        }
                        let c = g.combat_by.entry((mover, sector.clone())).or_default();
                        c.0 += 1;
                        c.1 += u32::from(*defender_losses);
                        c.2 += u32::from(*attacker_losses);
                    }
                    g.attacks += 1;
                    let e = |f: &ceasefire_core::combat::FireParams| f64::from(f.n) * f.p;
                    if e(&exchange.vs_defender) > e(&exchange.vs_attacker) {
                        g.favourable_attacks += 1;
                    }
                }
                Event::Bombarded { .. } => g.bombardments += 1,
                Event::Retreated { .. } => g.retreats += 1,
                Event::Advanced { .. } => g.advances += 1,
                Event::UnitDestroyed { .. } => g.destroyed += 1,
                Event::NationalMorale {
                    side,
                    change,
                    reason,
                    ..
                } => {
                    let why = match reason {
                        NmReason::ObjectiveLost { .. } => "objective_lost",
                        NmReason::ObjectiveTaken { .. } => "objective_taken",
                        NmReason::UnitDestroyed {
                            encircled: true, ..
                        } => "destroyed_encircled",
                        NmReason::UnitDestroyed { .. } => "destroyed",
                        NmReason::StepsLost { .. } => "steps_lost",
                        NmReason::KeyHexHeld { .. } => "key_hex",
                        NmReason::HqDestroyed { .. } => "hq_destroyed",
                        NmReason::ScenarioEvent { .. } => "event",
                        NmReason::Decision { .. } => "decision",
                    };
                    *g.nm_by.entry((side.0, why)).or_default() += change;
                    if let NmReason::UnitDestroyed {
                        encircled: true, ..
                    } = reason
                    {
                        g.destroyed_encircled += 1;
                    }
                }
                Event::UnitExited { steps, .. } => {
                    *g.exited.entry(mover).or_default() += u32::from(*steps)
                }
                Event::ScenarioEventFired { id, .. } => {
                    g.fired.push(id.clone());
                    g.fired_turns.entry(id.clone()).or_insert(ev_turn);
                }
                Event::ObjectiveIncomeModified {
                    side, base, income, ..
                } => *g.income_lost.entry(side.0).or_default() += base.saturating_sub(*income),
                // R-AI-01 п. 3: MPP by use, per side.
                Event::Reinforced { cost, steps, .. } => {
                    g.spent.entry(mover).or_default()[0] += cost;
                    *g.reinforced_steps.entry(mover).or_default() += u32::from(*steps);
                }
                Event::Purchased { cost, side, .. } => {
                    g.spent.entry(side.0).or_default()[1] += cost
                }
                Event::TechBoostBought { cost, side, id, .. } => {
                    g.spent.entry(side.0).or_default()[2] += cost;
                    g.boosts.entry(id.clone()).or_insert((side.0, ev_turn));
                }
                Event::Transferred { cost, .. } => g.spent.entry(mover).or_default()[3] += cost,
                _ => {}
            }
        }
    }
    let o = s.outcome().ok_or("the game did not end")?;
    if let (Some(audit), Some(bank), Some((_, formation))) =
        (&mut g.canal_audit, &audit_bank, &sh.canal_audit)
    {
        let supply = s.hex_supply(SideId(1)).map_err(|e| e.to_string())?;
        for unit in s.units().filter(|unit| {
            unit.side == SideId(1)
                && unit.formation.as_deref() == Some(formation)
                && !bank.contains(&unit.hex)
        }) {
            audit.eastern_units += 1;
            audit.unsupplied_eastern_units += usize::from(supply.get(unit.hex) == 0);
        }
    }
    g.ops_carried = v1.stats.carried_phases;
    g.ops_kept = v1.stats.kept_phases;
    g.breaches = v1.stats.breaches.clone();
    g.defend = v1.stats.defend.clone();
    g.mpp_left = s.sides().iter().map(|x| (x.id.0, x.mpp)).collect();
    // Turning point: the first turn-end look after the last change of leader.
    let final_leader = leaders.last().and_then(|l| l.1);
    g.turning_point = final_leader.and_then(|w| {
        let k = leaders
            .iter()
            .rposition(|l| l.1 != Some(w))
            .map_or(0, |k| k + 1);
        leaders.get(k).map(|l| l.0)
    });
    g.winner = o.winner;
    g.level = Some(o.level);
    g.sudden_death = o.reason == ceasefire_core::game::EndReason::SuddenDeath;
    g.nm_end = s
        .sides()
        .iter()
        .map(|x| (x.id, x.national_morale_pct))
        .collect();
    g.vp = o.vp.clone();
    for ob in s.objectives() {
        if let Some(h) = s.controller(ob.hex) {
            *g.vp_objectives.entry(h.0).or_default() += ob.vp;
        }
    }
    for (side, _) in &o.vp {
        g.vp_exits.insert(side.0, s.exited_vp(*side));
    }
    for (hex, done) in s.fortifications() {
        if let (true, Some(side)) = (done, s.controller(hex)) {
            *g.forts_end.entry(side.0).or_default() += 1;
        }
    }
    let main = s.data().rules.supply.max;
    for hex in s.source_hexes() {
        let zeroed = s
            .source(hex)
            .is_some_and(|x| x.base < main && x.current == 0);
        if let (true, Some(side)) = (zeroed, s.controller(hex)) {
            *g.zeroed_sources_end.entry(side.0).or_default() += 1;
        }
    }
    for (c, e) in g.corridors.iter_mut().zip(&s.conditions().supply_vp) {
        c.open_end = corridor_open(&s, e);
    }
    g.turn = s.turn();
    g.nation_steps = s
        .nations()
        .keys()
        .map(|n| (n.clone(), s.nation_steps_lost(n)))
        .collect();
    let mut sides: Vec<SideId> = o.vp.iter().map(|(s, _)| *s).collect();
    sides.sort();
    g.steps_lost = sides
        .iter()
        .map(|id| (*id, s.side(*id).map_or(0, |x| x.steps_lost)))
        .collect();
    Ok(g)
}

pub fn run(o: &Options) -> Result<(), String> {
    let data = Arc::new(load_patched(&o.data, &o.sets)?);
    let dir = o.data.join("scenarios").join(&o.scenario);
    let read = |n: &str| {
        fs::read_to_string(dir.join(n)).map_err(|e| format!("{}: {e}", dir.join(n).display()))
    };
    let texts = Arc::new((
        read("scenario.json")?,
        read("map.json")?,
        read("events.json").ok(),
    ));
    // R-MODE-02: `--difficulty SIDE:LEVEL` — SIDE is the "AI"; the other
    // sides of the scenario are the "player" (level 1 gives them stars).
    let setup = load_scenario(&texts.0, &texts.1, texts.2.as_deref())
        .map_err(|e| format!("{}: {e}", o.scenario))?;
    let side_ids: Vec<u8> = setup.sides.iter().map(|side| side.id.0).collect();
    if let Some(side) = o.fog_full_info {
        if !side_ids.contains(&side) {
            return Err(format!("--fog-full-info: unknown side {side}"));
        }
    }
    let (options, ai_sets) = resolve_difficulty(
        o,
        &data.rules.difficulty,
        &side_ids,
        &setup.difficulty_overrides,
    )?;
    let ai_json =
        fs::read_to_string(o.data.join("ai.json")).map_err(|e| format!("ai.json: {e}"))?;
    let params = AiParams::from_json(&ai_json)?;
    // Sides with their own weights: `--ai-set`, and every side of AI v2.
    let player = |s: u8| match o.players.get(usize::from(s)) {
        Some(Player::V2) => "v2",
        _ => "v1",
    };
    let set_sides: BTreeSet<u8> = ai_sets
        .iter()
        .map(|(s, _, _)| *s)
        .chain(
            (0u8..)
                .zip(&o.players)
                .filter(|(_, p)| **p == Player::V2)
                .map(|(s, _)| s),
        )
        .collect();
    let side_params = set_sides
        .into_iter()
        .map(|s| {
            Ok((
                SideId(s),
                player_side_params(&ai_json, player(s), &ai_sets, s)?,
            ))
        })
        .collect::<Result<Vec<_>, String>>()?;
    let shared = Arc::new(Shared {
        data: Arc::clone(&data),
        texts: (*texts).clone(),
        params,
        hints: AiHints::from_scenario_json(&texts.0)?,
        players: o.players.clone(),
        trace: o.trace,
        fog_full_info: o.fog_full_info,
        variants: o.variants.clone(),
        variance: o.variance,
        watch: o.watch.clone(),
        watch_nation: o.watch_nation.clone(),
        canal_audit: o.canal_audit.clone(),
        dump: o.dump.clone(),
        scenario: o.scenario.clone(),
        battle_log: o.battle_log.is_some(),
        unit_log: o.unit_log.is_some(),
        options,
        side_params,
        difficulty_scale_easy: o.difficulty_scale_easy.clone(),
        script: o
            .script
            .as_deref()
            .map(crate::script::Script::load)
            .transpose()?,
    });
    if let Some(d) = &o.dump {
        fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
    }
    let started = Instant::now();
    let threads = std::thread::available_parallelism()
        .map_or(4, |n| n.get())
        .min(o.runs.max(1) as usize);
    let mut games: Vec<Option<Result<Game, String>>> = vec![None; o.runs as usize];
    std::thread::scope(|scope| {
        let chunks: Vec<_> = games
            .chunks_mut(o.runs.div_ceil(threads as u32).max(1) as usize)
            .collect();
        let mut start = 0u64;
        for chunk in chunks {
            let shared = Arc::clone(&shared);
            let first = start;
            start += chunk.len() as u64;
            let base = o.seed;
            scope.spawn(move || {
                for (k, slot) in chunk.iter_mut().enumerate() {
                    *slot = Some(play_one(&shared, base + first + k as u64));
                }
            });
        }
    });
    let elapsed = started.elapsed().as_secs_f64();
    let games: Vec<Game> = games
        .into_iter()
        .map(|g| g.unwrap_or_else(|| Err("not played".into())))
        .collect::<Result<_, _>>()?;
    if let Some(path) = &o.unit_log {
        let text: String = games
            .iter()
            .flat_map(|g| &g.unit_log)
            .map(|v| format!("{v}\n"))
            .collect();
        fs::write(path, text).map_err(|e| format!("{}: {e}", path.display()))?;
    }
    if let Some(path) = &o.battle_log {
        let mut text = String::new();
        for b in games.iter().flat_map(|g| &g.battles) {
            text.push_str(&b.to_string());
            text.push('\n');
        }
        fs::write(path, text).map_err(|e| format!("{}: {e}", path.display()))?;
    }
    let keys: BTreeMap<u8, String> = serde_json::from_str::<serde_json::Value>(&texts.0)
        .ok()
        .and_then(|v| v.get("sides").and_then(|s| s.as_array()).cloned())
        .unwrap_or_default()
        .iter()
        .filter_map(|s| {
            Some((
                u8::try_from(s.get("id")?.as_u64()?).ok()?,
                s.get("key")?.as_str()?.to_owned(),
            ))
        })
        .collect();
    let report = render(o, &games, elapsed, &keys);
    if let Some(path) = &o.json {
        let summary = summary(o, &games);
        fs::write(path, summary.to_string()).map_err(|e| format!("{}: {e}", path.display()))?;
    }
    match &o.report {
        Some(path) => {
            fs::write(path, &report).map_err(|e| format!("{}: {e}", path.display()))?;
            eprintln!("report: {}", path.display());
        }
        None => print!("{report}"),
    }
    Ok(())
}

fn render(o: &Options, games: &[Game], elapsed: f64, keys: &BTreeMap<u8, String>) -> String {
    let name = |s: &SideId| keys.get(&s.0).cloned().unwrap_or_else(|| s.0.to_string());
    let n = games.len().max(1) as f64;
    let sides: Vec<SideId> = games
        .first()
        .map(|g| g.vp.iter().map(|(s, _)| *s).collect())
        .unwrap_or_default();
    let draws = games.iter().filter(|g| g.winner.is_none()).count() as f64;
    let mut out = String::new();
    let _ = writeln!(out, "# ИИ против ИИ: «{}»\n", o.scenario);
    let _ = writeln!(
        out,
        "Сгенерирован `sim ai-vs-ai`: {} партий, сиды {}–{}; игроки по сторонам: {}. Время {:.1} с ({:.2} мс на фазу в среднем).\n",
        games.len(),
        o.seed,
        o.seed + games.len() as u64 - 1,
        o.players
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let sets: Vec<String> = o
                    .ai_sets
                    .iter()
                    .filter(|(s, _, _)| usize::from(*s) == i)
                    .map(|(_, k, v)| format!("{k} = {v}"))
                    .collect();
                if sets.is_empty() {
                    format!("{} — {}", name(&SideId(i as u8)), p.label())
                } else {
                    format!("{} — {} ({})", name(&SideId(i as u8)), p.label(), sets.join(", "))
                }
            })
            .collect::<Vec<_>>()
            .join(", "),
        elapsed,
        elapsed * 1000.0 / games.iter().map(|g| g.phases).sum::<u32>().max(1) as f64
    );
    let _ = writeln!(out, "## Исход (раздел 17)\n\nНичья — половина победы каждой стороне (решение дизайнера 2026-11-26).\n\n| сторона | побед | из них решительных | доля с ничьими пополам | цель 45–55% |\n| --- | --- | --- | --- | --- |");
    for side in &sides {
        let wins = games.iter().filter(|g| g.winner == Some(*side)).count() as f64;
        let decisive = games
            .iter()
            .filter(|g| g.winner == Some(*side) && g.level == Some(VictoryLevel::Decisive))
            .count();
        let share = (wins + draws / 2.0) / n;
        let ok = (WIN_SHARE.0..=WIN_SHARE.1).contains(&share);
        let _ = writeln!(
            out,
            "| {} | {wins:.0} | {decisive} | {:.1}% | {} |",
            name(side),
            share * 100.0,
            if ok { "да" } else { "**нет**" }
        );
    }
    let _ = writeln!(
        out,
        "\nНичьих: {draws:.0} ({:.1}%), цель ≤ {:.0}%: {}.\n",
        draws / n * 100.0,
        MAX_DRAWS * 100.0,
        if draws / n <= MAX_DRAWS {
            "да"
        } else {
            "**нет**"
        }
    );
    let avg = |f: &dyn Fn(&Game) -> f64| games.iter().map(f).sum::<f64>() / n;
    let _ = writeln!(
        out,
        "## Метрики (в среднем за партию)\n\n| метрика | значение |\n| --- | --- |"
    );
    for side in &sides {
        let vp = avg(&|g| {
            g.vp.iter()
                .find(|(s, _)| s == side)
                .map_or(0.0, |v| f64::from(v.1))
        });
        let lost = avg(&|g| {
            g.steps_lost
                .iter()
                .find(|(s, _)| s == side)
                .map_or(0.0, |v| f64::from(v.1))
        });
        let _ = writeln!(
            out,
            "| {}: победные очки | {vp:.1} |\n| {}: потеряно шагов | {lost:.1} |",
            name(side),
            name(side)
        );
    }
    let rows: [(&str, f64); 9] = [
        ("последний ход", avg(&|g| f64::from(g.turn))),
        ("команд", avg(&|g| f64::from(g.commands))),
        ("атак", avg(&|g| f64::from(g.attacks))),
        ("обстрелов", avg(&|g| f64::from(g.bombardments))),
        ("отступлений", avg(&|g| f64::from(g.retreats))),
        ("занятий гекса", avg(&|g| f64::from(g.advances))),
        ("уничтожено юнитов", avg(&|g| f64::from(g.destroyed))),
        (
            "из них в окружении",
            avg(&|g| f64::from(g.destroyed_encircled)),
        ),
        ("отказов ядра", avg(&|g| f64::from(g.refused))),
    ];
    for (k, v) in rows {
        let _ = writeln!(out, "| {k} | {v:.2} |");
    }
    let m = metrics(games);
    let _ = writeln!(
        out,
        "\n## Метрики SC-выравнивания\n\n| метрика | значение |\n| --- | --- |\n\
         | шагов потеряно в окружении / вне окружения | {:.1} / {:.1} (доля в окружении {:.1}%) |\n\
         | атак при перевесе (E[потери защитника] > E[потери атакующего]) | {:.1}% |\n\
         | потерь шагов за ход (обе стороны) | {:.2} |\n\
         | ход перелома (лидер по победным очкам дальше не меняется) | {} |",
        m.steps_encircled,
        m.steps_frontal,
        m.encircled_share * 100.0,
        m.favourable_share * 100.0,
        m.losses_per_turn,
        m.turning_point.map_or("—".to_owned(), |t| format!(
            "{t:.2} (в {:.0}% партий)",
            m.turning_share * 100.0
        ))
    );
    // Victory point margin of the first side over the second (for the thresholds).
    if sides.len() == 2 {
        let (s0, s1) = (sides[0], sides[1]);
        let mut margins: Vec<i32> = games
            .iter()
            .map(|g| {
                let v = |s: SideId| g.vp.iter().find(|(x, _)| *x == s).map_or(0, |v| v.1);
                v(s0) - v(s1)
            })
            .collect();
        margins.sort();
        let q = |p: f64| margins[((margins.len() - 1) as f64 * p).round() as usize];
        let _ = writeln!(
            out,
            "\n## Перевес победных очков ({} − {})\n\n10% {} · 25% {} · медиана {} · 75% {} · 90% {}\n",
            name(&s0),
            name(&s1),
            q(0.1),
            q(0.25),
            q(0.5),
            q(0.75),
            q(0.9)
        );
        let mut counts: BTreeMap<i32, u32> = BTreeMap::new();
        for m in &margins {
            *counts.entry(*m).or_insert(0) += 1;
        }
        let _ = writeln!(out, "| перевес | партий | накоплено |\n| --- | --- | --- |");
        let mut acc = 0;
        for (m, k) in counts {
            acc += k;
            let _ = writeln!(out, "| {m} | {k} | {:.1}% |", f64::from(acc) / n * 100.0);
        }
    }
    let corridors = corridor_summary(games);
    if !corridors.is_empty() {
        let _ = writeln!(out, "\n## Коридор снабжения (R-NM-02, `supply_vp`)\n\nОткрыт — снабжение стороны в гексе не ниже порога в конце фазы после хода 1.\n\n| запись | открыт хотя бы раз | открыт в конце | гекс взят противником | медианный ход потери |\n| --- | --- | --- | --- | --- |");
        let pct = |v: &serde_json::Value| v.as_f64().unwrap_or(0.0) * 100.0;
        for (i, c) in corridors.iter().enumerate() {
            let _ = writeln!(
                out,
                "| {i} | {:.1}% | {:.1}% | {:.1}% | {} |",
                pct(&c["open_once"]),
                pct(&c["open_end"]),
                pct(&c["lost"]),
                c["lost_median_turn"]
                    .as_u64()
                    .map_or("—".to_owned(), |t| t.to_string())
            );
        }
    }
    let mut fired: BTreeMap<&str, u32> = BTreeMap::new();
    for g in games {
        for id in &g.fired {
            *fired.entry(id.as_str()).or_insert(0) += 1;
        }
    }
    let _ = writeln!(out, "\n## События сценария (в скольких партиях сработали)\n\n| событие | партий |\n| --- | --- |");
    for (id, k) in fired {
        let _ = writeln!(out, "| {id} | {k} ({:.0}%) |", f64::from(k) / n * 100.0);
    }
    render_umbrellas(&mut out, games, keys);
    render_fortify_source(&mut out, games, keys);
    render_engineers(&mut out, games, keys);
    out
}

/// R-ENG-01, R-AIR-05 per side: orders, mean per game, share of games with
/// one; completed forts and zeroed sources (by owner) at the end.
fn fortify_source_summary(games: &[Game]) -> serde_json::Value {
    let n = games.len().max(1) as f64;
    let sum = |f: &dyn Fn(&Game) -> u32| games.iter().map(f).sum::<u32>();
    let share = |f: &dyn Fn(&Game) -> bool| games.iter().filter(|g| f(g)).count() as f64 / n;
    let get = |m: &BTreeMap<u8, u32>, side: u8| m.get(&side).copied().unwrap_or(0);
    let sides: BTreeMap<String, serde_json::Value> = (0u8..2)
        .map(|side| {
            let fortify = sum(&|g| get(&g.fortify_orders, side));
            let orders = sum(&|g| get(&g.source_orders, side));
            (
                side.to_string(),
                serde_json::json!({
                    "fortify_orders": fortify,
                    "fortify_per_game": f64::from(fortify) / n,
                    "games_with_fortify": share(&|g| get(&g.fortify_orders, side) > 0),
                    "forts_end_per_game": f64::from(sum(&|g| get(&g.forts_end, side))) / n,
                    "source_orders": orders,
                    "source_per_game": f64::from(orders) / n,
                    "source_hits": sum(&|g| get(&g.source_hits, side)),
                    "games_with_source_strike": share(&|g| get(&g.source_orders, side) > 0),
                    "zeroed_sources_end": sum(&|g| get(&g.zeroed_sources_end, side)),
                    "games_with_zeroed_source": share(&|g| get(&g.zeroed_sources_end, side) > 0),
                }),
            )
        })
        .collect();
    serde_json::json!({
        "sides": sides,
        "games_with_zeroed_source": share(&|g| g.zeroed_sources_end.values().any(|x| *x > 0)),
    })
}

fn render_fortify_source(out: &mut String, games: &[Game], keys: &BTreeMap<u8, String>) {
    let v = fortify_source_summary(games);
    out.push_str("\n## Укрепления и удары по источникам (R-ENG-01, R-AIR-05)\n\n");
    out.push_str("«Обнулён» — источник стороны (база ниже 10) со значением 0 в конце партии.\n\n");
    out.push_str("| Сторона | Укрепить: приказов на партию | Партий с укреплением | Укреплений в конце на партию | Удары по источникам: приказов на партию | Дошли до цели | Партий с ударом | Партий с обнулённым своим источником |\n");
    out.push_str("| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |\n");
    for side in 0u8..2 {
        let x = &v["sides"][side.to_string()];
        let f = |k: &str| x[k].as_f64().unwrap_or(0.0);
        let name = keys.get(&side).cloned().unwrap_or_else(|| side.to_string());
        let _ = writeln!(
            out,
            "| {name} | {:.2} | {:.1}% | {:.2} | {:.2} | {} | {:.1}% | {:.1}% |",
            f("fortify_per_game"),
            f("games_with_fortify") * 100.0,
            f("forts_end_per_game"),
            f("source_per_game"),
            f("source_hits"),
            f("games_with_source_strike") * 100.0,
            f("games_with_zeroed_source") * 100.0,
        );
    }
}

/// The SC-alignment metrics over a series of games.
struct Metrics {
    steps_encircled: f64,
    steps_frontal: f64,
    encircled_share: f64,
    favourable_share: f64,
    losses_per_turn: f64,
    turning_point: Option<f64>,
    turning_share: f64,
}

fn metrics(games: &[Game]) -> Metrics {
    let n = games.len().max(1) as f64;
    let sum = |f: &dyn Fn(&Game) -> f64| games.iter().map(f).sum::<f64>();
    let enc = sum(&|g| f64::from(g.steps_encircled));
    let front = sum(&|g| f64::from(g.steps_frontal));
    let attacks = sum(&|g| f64::from(g.attacks));
    let turning: Vec<f64> = games
        .iter()
        .filter_map(|g| g.turning_point.map(f64::from))
        .collect();
    Metrics {
        steps_encircled: enc / n,
        steps_frontal: front / n,
        encircled_share: enc / (enc + front).max(1.0),
        favourable_share: sum(&|g| f64::from(g.favourable_attacks)) / attacks.max(1.0),
        losses_per_turn: sum(&|g| {
            f64::from(g.steps_lost.iter().map(|x| x.1).sum::<u32>()) / f64::from(g.turn.max(1))
        }) / n,
        turning_point: (!turning.is_empty())
            .then(|| turning.iter().sum::<f64>() / turning.len() as f64),
        turning_share: turning.len() as f64 / n,
    }
}

/// Summary for A/B tables: outcome shares and the metrics.
fn summary(o: &Options, games: &[Game]) -> serde_json::Value {
    let n = games.len().max(1) as f64;
    let m = metrics(games);
    let sides: Vec<SideId> = games
        .first()
        .map(|g| g.vp.iter().map(|(s, _)| *s).collect())
        .unwrap_or_default();
    // R-NM-02: the fields the editor's threshold hint reads — the same code as the desktop app's hint.
    let hint = HintSummary::of(&games.iter().map(Game::end).collect::<Vec<_>>());
    let decisive = |side: SideId| {
        games
            .iter()
            .filter(|g| g.winner == Some(side) && g.level == Some(VictoryLevel::Decisive))
            .count() as f64
            / n
    };
    let attacks_all: u32 = games.iter().map(|g| g.ground_attacks).sum();
    let hq_all: u32 = games.iter().map(|g| g.hq_attacks).sum();
    let hq_share = f64::from(hq_all) / f64::from(attacks_all.max(1));
    let hq_contact_share = f64::from(games.iter().map(|g| g.hq_attacks_in_contact).sum::<u32>())
        / f64::from(hq_all.max(1));
    let carried: u32 = games.iter().map(|g| g.ops_carried).sum();
    let kept: u32 = games.iter().map(|g| g.ops_kept).sum();
    let ops_kept_share = if carried == 0 {
        serde_json::Value::Null
    } else {
        serde_json::json!(f64::from(kept) / f64::from(carried))
    };
    let mut turns: Vec<u32> = games.iter().filter_map(|g| g.watch_turn).collect();
    turns.sort();
    let watch_turns = serde_json::json!({
        "share": turns.len() as f64 / n,
        "median": turns.get(turns.len() / 2),
        "p25": turns.get(turns.len() / 4),
        "p75": turns.get(turns.len() * 3 / 4),
        // Games by the turn of the first control (cumulative shares follow).
        "by_turn": turns.iter().fold(BTreeMap::<u32, u32>::new(), |mut m, t| {
            *m.entry(*t).or_default() += 1;
            m
        }),
    });
    // VP of side 0 minus side 1 per game, sorted (victory thresholds).
    let mut vp_margins: Vec<i32> = games
        .iter()
        .map(|g| {
            let v = |s: u8| g.vp.iter().find(|x| x.0 .0 == s).map_or(0, |x| x.1);
            v(0) - v(1)
        })
        .collect();
    vp_margins.sort_unstable();
    // Mean VP parts per side: NM, held objectives, exits, enemy steps (the rest).
    let vp_parts: Vec<serde_json::Value> = (0u8..2)
        .map(|side| {
            let mean = |f: &dyn Fn(&Game) -> f64| games.iter().map(f).sum::<f64>() / n;
            let total = mean(&|g| f64::from(g.vp.iter().find(|x| x.0 .0 == side).map_or(0, |x| x.1)));
            let nm = mean(&|g| f64::from(g.nm_end.iter().find(|x| x.0 .0 == side).map_or(0, |x| x.1)));
            let obj = mean(&|g| f64::from(g.vp_objectives.get(&side).copied().unwrap_or(0)));
            let exits = mean(&|g| f64::from(g.vp_exits.get(&side).copied().unwrap_or(0)));
            serde_json::json!({"nm": nm, "objectives": obj, "exits": exits, "steps": total - nm - obj - exits})
        })
        .collect();
    let watched_nation = o.watch_nation.as_ref().map(|nation| {
        let mut total = WatchedNation::default();
        for game in games {
            let stats = &game.watched_nation;
            total.encircled += stats.encircled;
            total.frontal += stats.frontal;
            total.exited += stats.exited;
            total.exit_vp += stats.exit_vp;
        }
        serde_json::json!({
            "nation": nation,
            "steps_encircled": f64::from(total.encircled) / n,
            "steps_frontal": f64::from(total.frontal) / n,
            "encircled_share": f64::from(total.encircled) / f64::from((total.encircled + total.frontal).max(1)),
            "exited_steps": f64::from(total.exited) / n,
            "exit_vp": f64::from(total.exit_vp) / n,
        })
    });
    let mpp_use: Vec<_> = (0u8..2)
        .map(|side| {
            let sum = |i: usize| {
                games.iter().map(|g| u64::from(g.spent.get(&side).map_or(0, |x| x[i]))).sum::<u64>()
            };
            let reinforce = sum(0);
            let all = reinforce + sum(1) + sum(2) + sum(3);
            let share = |i: usize| if all > 0 { sum(i) as f64 / all as f64 } else { 0.0 };
            let reinforced_steps: u64 = games
                .iter()
                .map(|g| u64::from(g.reinforced_steps.get(&side).copied().unwrap_or(0)))
                .sum();
            serde_json::json!({
                "spent_per_game": all as f64 / n,
                "reinforce_mpp_total": reinforce,
                "reinforced_steps_total": reinforced_steps,
                "reinforce": share(0), "purchase": share(1), "boost": share(2), "transfer": share(3),
                "left_per_game": games.iter().map(|g| f64::from(g.mpp_left.get(&side).copied().unwrap_or(0))).sum::<f64>() / n,
            })
        })
        .collect();
    let mut v = serde_json::json!({
        "scenario": o.scenario,
        "runs": games.len(),
        "seed": o.seed,
        "variants": o.variants,
        "sets": o.sets,
        "variance": format!("{:?}", o.variance),
        "wins": hint.wins,
        "vp_margins": vp_margins,
        "vp_margins_by_date": hint.vp_margins_by_date,
        "vp_parts": vp_parts,
        "vp_mean": sides.iter().map(|side| games.iter().map(|g| f64::from(g.vp.iter().find(|x| x.0 == *side).map_or(0, |x| x.1))).sum::<f64>() / n).collect::<Vec<_>>(),
        "nm_end": sides.iter().map(|side| games.iter().map(|g| f64::from(g.nm_end.iter().find(|x| x.0 == *side).map_or(0, |x| x.1))).sum::<f64>() / n).collect::<Vec<_>>(),
        "nm_by_reason": (0u8..2).map(|side| {
            let mut m: BTreeMap<&str, f64> = BTreeMap::new();
            for g in games {
                for ((sd, why), v) in &g.nm_by {
                    if *sd == side {
                        *m.entry(why).or_default() += f64::from(*v) / n;
                    }
                }
            }
            m
        }).collect::<Vec<_>>(),
        "breakthrough_moves": (0u8..2).map(|side| games.iter().map(|g| f64::from(g.breakthrough.get(&side).map_or(0, |b| b.0))).sum::<f64>() / n).collect::<Vec<_>>(),
        "breakthrough_hexes": (0u8..2).map(|side| games.iter().map(|g| f64::from(g.breakthrough.get(&side).map_or(0, |b| b.1))).sum::<f64>() / n).collect::<Vec<_>>(),
        "exited_steps": (0u8..2).map(|side| games.iter().map(|g| f64::from(g.exited.get(&side).copied().unwrap_or(0))).sum::<f64>() / n).collect::<Vec<_>>(),
        "sudden_death_share": hint.sudden_death_share,        "decisive": sides.iter().map(|s| decisive(*s)).collect::<Vec<_>>(),
        "draws": hint.draws,
        "last_turn": games.iter().map(|g| f64::from(g.turn)).sum::<f64>() / n,
        "attacks": games.iter().map(|g| f64::from(g.attacks)).sum::<f64>() / n,
        "destroyed": games.iter().map(|g| f64::from(g.destroyed)).sum::<f64>() / n,
        "destroyed_encircled": games.iter().map(|g| f64::from(g.destroyed_encircled)).sum::<f64>() / n,
        "steps_encircled": m.steps_encircled,
        "steps_frontal": m.steps_frontal,
        "encircled_share": m.encircled_share,
        "favourable_share": m.favourable_share,
        "losses_per_turn": m.losses_per_turn,
        "turning_point": m.turning_point,
        "turning_share": m.turning_share,
        "refused": games.iter().map(|g| f64::from(g.refused)).sum::<f64>() / n,
        "ops_kept_share": ops_kept_share,
        "mpp_use": mpp_use,
        "defend_guards": (0u8..2).map(|side| games.iter().map(|g| f64::from(g.defend.get(&side).map_or(0, |d| d.0))).sum::<f64>() / n).collect::<Vec<_>>(),
        "defend_withdrawals": (0u8..2).map(|side| games.iter().map(|g| f64::from(g.defend.get(&side).map_or(0, |d| d.1))).sum::<f64>() / n).collect::<Vec<_>>(),
        "breach_calibration": calibration(games),
        "watch_turns": watch_turns,
        "ground_attacks": games.iter().map(|g| f64::from(g.ground_attacks)).sum::<f64>() / n,
        "hq_attack_share": hq_share,
        "hq_attacks_in_contact_share": hq_contact_share,
        "supply_corridors": corridor_summary(games),
    });
    if let Some(stats) = watched_nation {
        v["watched_nation"] = stats;
    }
    // Past the json! macro's recursion limit.
    v["fog_full_info"] = serde_json::json!(o.fog_full_info);
    // R-NM-02 threshold hint (editor, stage 6 step 4): who won the games ended by NM.
    v["sudden_death_wins"] = serde_json::json!(hint.sudden_death_wins);
    let mut refusals_by_type = BTreeMap::<&str, u64>::new();
    for (kind, count) in games.iter().flat_map(|game| &game.refusals_by_type) {
        *refusals_by_type.entry(kind).or_default() += u64::from(*count);
    }
    v["refusals_by_type"] = serde_json::json!(refusals_by_type);
    v["phase_ends_early"] = serde_json::json!(games
        .iter()
        .map(|game| u64::from(game.phase_ends_early))
        .sum::<u64>());
    v["phase_ends_budget"] = serde_json::json!(games
        .iter()
        .map(|game| u64::from(game.phase_ends_budget))
        .sum::<u64>());
    v["max_phase"] =
        serde_json::json!(games.iter().map(|g| g.max_phase).max().map(|(us, seed, turn, side)| {
        serde_json::json!({"ms": us as f64 / 1000.0, "seed": seed, "turn": turn, "side": side})
    }));
    v["objective_holds"] = serde_json::json!(hold_summary(games));
    v["tech_boosts"] = boost_summary(games);
    let mut bridge_counts = BTreeMap::<u32, BTreeMap<usize, usize>>::new();
    for (turn, count) in games.iter().flat_map(|game| &game.canal_bridges) {
        *bridge_counts
            .entry(*turn)
            .or_default()
            .entry(*count)
            .or_default() += 1;
    }
    if !bridge_counts.is_empty() {
        v["canal_bridges_at_side_0_start"] = serde_json::json!(bridge_counts);
    }
    if games.iter().any(|game| game.canal_audit.is_some()) {
        v["canal_audit"] = canal_audit_summary(games);
    }
    v["first_attack"] = first_attack(games);
    v["difficulty"] = serde_json::json!(o.difficulty);
    v["difficulty_file"] = serde_json::json!(o.difficulty_file);
    v["difficulty_scale_easy"] = serde_json::json!(o.difficulty_scale_easy);
    v["events"] = event_summary(games);
    v["decisions"] = decision_summary(games);
    v["transfers"] = transfer_summary(games);
    v["games_with_named_sector_transfer"] = named_sector_transfer_share(games, None).into();
    let air_by_turn = (0u8..2)
        .map(|side| {
            let mut turns = BTreeMap::<u32, AirMetrics>::new();
            for ((_, turn), metrics) in games
                .iter()
                .flat_map(|g| &g.air_by_turn)
                .filter(|((mover, _), _)| *mover == side)
            {
                let total = turns.entry(*turn).or_default();
                total.sorties += metrics.sorties;
                total.sorties_under_sam += metrics.sorties_under_sam;
                total.sam_loss_steps += metrics.sam_loss_steps;
                total.sorties_destroyed_by_sam += metrics.sorties_destroyed_by_sam;
            }
            turns
        })
        .collect::<Vec<_>>();
    v["air_by_turn"] = serde_json::json!(air_by_turn);
    v["umbrella_strikes"] = umbrella_summary(games);
    let mut garrison: BTreeMap<u8, (u32, u32)> = BTreeMap::new();
    for g in games {
        for (side, (all, on)) in &g.garrison_strikes {
            let t = garrison.entry(*side).or_default();
            t.0 += all;
            t.1 += on;
        }
    }
    v["garrison_strikes"] = serde_json::json!(garrison
        .into_iter()
        .map(|(side, (all, on))| (
            side.to_string(),
            serde_json::json!({
                "strikes": all,
                "on_objective": on,
                "share": if all > 0 { f64::from(on) / f64::from(all) } else { 0.0 },
            })
        ))
        .collect::<BTreeMap<_, _>>());
    v["fortify_source_strike"] = fortify_source_summary(games);
    if games.iter().any(|g| g.has_canal) {
        v["crossing_engineers"] = engineers_summary(games);
    }
    let covered = || games.iter().flat_map(|g| &g.covered_strikes);
    v["covered_strike_exchange"] = serde_json::json!({
        "strikes": covered().collect::<Vec<_>>(),
        "by_sam_count_turns_1_5": strike_diagnostics::groups(covered(), UMBRELLA_EARLY_LAST_TURN),
    });
    v["nm_zero"] = serde_json::Value::Array(
        (0u8..2)
            .map(|side| {
                let mut turns: Vec<u32> = games
                    .iter()
                    .filter_map(|g| g.nm_zero.get(&side).map(|x| x.0))
                    .collect();
                turns.sort_unstable();
                let n = games.len().max(1) as f64;
                let early = games
                    .iter()
                    .filter(|g| g.nm_zero.get(&side).is_some_and(|x| x.1 < 2))
                    .count() as f64;
                serde_json::json!({
                    "share": turns.len() as f64 / n,
                    "turn_median": turns.get(turns.len() / 2),
                    "before_two_out": early / n,
                })
            })
            .collect(),
    );
    v["combat_by_sector"] = combat_summary(games);
    v["nations"] = nation_summary(games);
    v["objective_income_lost"] = serde_json::json!((0u8..2)
        .map(|side| games
            .iter()
            .map(|g| f64::from(g.income_lost.get(&side).copied().unwrap_or(0)))
            .sum::<f64>()
            / games.len().max(1) as f64)
        .collect::<Vec<_>>());
    v
}

/// R-EVT-01: per event, the share of games where it fired and its firings
/// per game (repeatable events fire more than once).
fn event_summary(games: &[Game]) -> serde_json::Value {
    let n = games.len().max(1) as f64;
    let mut ids: BTreeMap<&str, (u32, u32)> = BTreeMap::new();
    for g in games {
        let mut seen = BTreeSet::new();
        for id in &g.fired {
            let e = ids.entry(id.as_str()).or_default();
            e.1 += 1;
            if seen.insert(id.as_str()) {
                e.0 += 1;
            }
        }
    }
    ids.into_iter()
        .map(|(id, (games_with, firings))| {
            (
                id.to_owned(),
                {
                    let mut t: Vec<u32> = games
                        .iter()
                        .filter_map(|g| g.fired_turns.get(id).copied())
                        .collect();
                    t.sort_unstable();
                    serde_json::json!({
                        "games_share": f64::from(games_with) / n,
                        "per_game": f64::from(firings) / n,
                        "first_turn_median": t.get(t.len() / 2),
                        "first_turn_mean": (!t.is_empty()).then(|| t.iter().map(|x| f64::from(*x)).sum::<f64>() / t.len() as f64),
                        "by_turn": t.iter().fold(BTreeMap::<u32, u32>::new(), |mut m, x| {
                            *m.entry(*x).or_default() += 1;
                            m
                        }),
                    })
                },
            )
        })
        .collect::<serde_json::Map<_, _>>()
        .into()
}

/// R-EVT-02: per decision, the share of games where it was taken and its turns.
fn decision_summary(games: &[Game]) -> serde_json::Value {
    let n = games.len().max(1) as f64;
    let mut ids: BTreeMap<&str, Vec<u32>> = BTreeMap::new();
    for g in games {
        for (id, turn) in &g.decisions {
            ids.entry(id.as_str()).or_default().push(*turn);
        }
    }
    ids.into_iter()
        .map(|(id, mut t)| {
            t.sort_unstable();
            (
                id.to_owned(),
                serde_json::json!({
                    "games_share": t.len() as f64 / n,
                    "turn_median": t.get(t.len() / 2),
                    "by_turn": t.iter().fold(BTreeMap::<u32, u32>::new(), |mut m, x| {
                        *m.entry(*x).or_default() += 1;
                        m
                    }),
                }),
            )
        })
        .collect::<serde_json::Map<_, _>>()
        .into()
}

/// Per side: ground attacks by the sector of the defender's hex — attacks,
/// defender and attacker steps lost, per game.
fn combat_summary(games: &[Game]) -> serde_json::Value {
    let n = games.len().max(1) as f64;
    serde_json::Value::Array(
        (0u8..2)
            .map(|side| {
                let mut m: BTreeMap<&str, (u32, u32, u32)> = BTreeMap::new();
                for ((s, sector), c) in games.iter().flat_map(|g| g.combat_by.iter()) {
                    if *s == side {
                        let e = m.entry(sector.as_str()).or_default();
                        e.0 += c.0;
                        e.1 += c.1;
                        e.2 += c.2;
                    }
                }
                serde_json::Value::Object(
                    m.into_iter()
                        .map(|(k, c)| {
                            (
                                k.to_owned(),
                                serde_json::json!({
                                    "attacks": f64::from(c.0) / n,
                                    "defender_losses": f64::from(c.1) / n,
                                    "attacker_losses": f64::from(c.2) / n,
                                }),
                            )
                        })
                        .collect(),
                )
            })
            .collect(),
    )
}

/// R-AI-01, R-MOVE-05 per side: transfers per game, those between sectors,
/// and the share of games with at least one transfer between sectors.
fn transfer_summary(games: &[Game]) -> serde_json::Value {
    let n = games.len().max(1) as f64;
    serde_json::Value::Array(
        (0u8..2)
            .map(|side| {
                let at = |g: &Game| g.transfers.get(&side).copied().unwrap_or_default();
                serde_json::json!({
                    "per_game": games.iter().map(|g| f64::from(at(g).0)).sum::<f64>() / n,
                    "between_sectors_per_game": games.iter().map(|g| f64::from(at(g).1)).sum::<f64>() / n,
                    "games_with_transfer": games.iter().filter(|g| at(g).0 > 0).count() as f64 / n,
                    "games_with_sector_transfer": games.iter().filter(|g| at(g).1 > 0).count() as f64 / n,
                    "games_with_named_sector_transfer": named_sector_transfer_share(games, Some(side)),
                    // Per route «from → to»: transfers per game and by turn.
                    "routes": games.iter().flat_map(|g| g.transfer_routes.iter()).filter(|r| r.0 == side).fold(
                        BTreeMap::<String, BTreeMap<u32, u32>>::new(),
                        |mut m, r| {
                            *m.entry(format!("{} → {}", r.1, r.2)).or_default().entry(r.3).or_default() += 1;
                            m
                        },
                    ),
                })
            })
            .collect(),
    )
}

/// Share of games with a transfer between two distinct named sectors.
fn named_sector_transfer_share(games: &[Game], side: Option<u8>) -> f64 {
    games
        .iter()
        .filter(|g| {
            g.transfer_routes.iter().any(|(mover, from, to, _)| {
                side.is_none_or(|id| id == *mover) && from != to && from != "-" && to != "-"
            })
        })
        .count() as f64
        / games.len().max(1) as f64
}

/// Stage 4b per nation: steps lost, and its ground units at supply 0 at the
/// start of their side's phase — mean by turn, and the share of games with
/// any such unit by each turn (cumulative).
fn nation_summary(games: &[Game]) -> serde_json::Value {
    let n = games.len().max(1) as f64;
    let mut nations: BTreeSet<&str> = BTreeSet::new();
    for g in games {
        nations.extend(g.nation_steps.keys().map(String::as_str));
    }
    let last = games.iter().map(|g| g.turn).max().unwrap_or(0);
    nations
        .into_iter()
        .map(|nation| {
            let by = |g: &Game, t: u32| {
                g.unsupplied
                    .get(nation)
                    .and_then(|m| m.get(&t))
                    .copied()
                    .unwrap_or(0)
            };
            let mean: BTreeMap<u32, f64> = (1..=last)
                .map(|t| (t, games.iter().map(|g| f64::from(by(g, t))).sum::<f64>() / n))
                .collect();
            let any_by: BTreeMap<u32, f64> = (1..=last)
                .map(|t| {
                    let k = games.iter().filter(|g| (1..=t).any(|x| by(g, x) > 0)).count();
                    (t, k as f64 / n)
                })
                .collect();
            (
                nation.to_owned(),
                serde_json::json!({
                    "steps_lost": games.iter().map(|g| f64::from(g.nation_steps.get(nation).copied().unwrap_or(0))).sum::<f64>() / n,
                    "unsupplied_mean_by_turn": mean,
                    "games_with_unsupplied_by_turn": any_by,
                }),
            )
        })
        .collect::<serde_json::Map<_, _>>()
        .into()
}

/// P(breach) forecasts in bins against how often the defender left its hex.
fn calibration(games: &[Game]) -> serde_json::Value {
    let bins = [(0.0, 0.5), (0.5, 0.7), (0.7, 0.9), (0.9, 1.01)];
    serde_json::Value::Array(
        bins.iter()
            .map(|&(lo, hi)| {
                let xs: Vec<(f64, bool)> = games
                    .iter()
                    .flat_map(|g| g.breaches.iter().copied())
                    .filter(|(p, _)| *p >= lo && *p < hi)
                    .collect();
                let n = xs.len().max(1) as f64;
                serde_json::json!({
                    "bin": [lo, hi.min(1.0)],
                    "count": xs.len(),
                    "forecast": xs.iter().map(|x| x.0).sum::<f64>() / n,
                    "actual": xs.iter().filter(|x| x.1).count() as f64 / n,
                })
            })
            .collect(),
    )
}

/// `--unit-log`: each scripted unit after its phase — where it went, AP and
/// strikes left, enemy ZOC around it, the distance to its order's hex.
fn unit_entries(
    s: &GameState,
    seed: u64,
    orders: &[crate::script::Order],
    starts: &BTreeMap<UnitId, (ceasefire_core::hex::Hex, u32)>,
) -> Vec<serde_json::Value> {
    use ceasefire_core::scenario::axial_to_offset;
    let min = s.data().rules.movement.zoc_min_strength;
    let side = SideId(0);
    let zoc = |h: ceasefire_core::hex::Hex| {
        s.units()
            .filter(|e| {
                e.side != side
                    && e.strength >= min
                    && s.data().units.get(&e.class).is_ok_and(|c| c.exerts_zoc)
                    && e.hex.is_adjacent(h)
            })
            .count()
    };
    let mut out = Vec::new();
    for (id, (from, ap0)) in starts {
        let order = s.unit(*id).and_then(|u| {
            orders
                .iter()
                .find(|o| u.formation.as_deref() == Some(o.formation.as_str()))
        });
        let Some(u) = s.unit(*id) else {
            out.push(serde_json::json!({"seed": seed, "turn": s.turn() - u32::from(s.active_side() == side), "unit": id.0, "destroyed": true}));
            continue;
        };
        let Some(order) = order else { continue };
        out.push(serde_json::json!({
            "seed": seed,
            // The phase just played (the side-1 phase of the same turn has begun).
            "turn": s.turn(),
            "night": s.is_night(),
            "formation": order.formation,
            "unit": id.0,
            "name": u.name,
            "class": u.class,
            "from": axial_to_offset(*from),
            "at": axial_to_offset(u.hex),
            "target": axial_to_offset(order.target),
            "dist_from": from.distance(order.target),
            "dist": u.hex.distance(order.target),
            "ap_start": f64::from(*ap0) / 2.0,
            "ap_left": f64::from(u.ap_halves) / 2.0,
            "strikes_left": u.strikes_left,
            "can_move": u.can_move,
            "moved": u.moved,
            "fought": u.fought,
            "breakthrough": u.breakthrough,
            "zoc_here": zoc(u.hex),
            "strength": u.strength,
            "supply": u.supply,
        }));
    }
    out
}

/// R-TECH-02: per boost bought in any game — the share of games, the turns
/// of purchase and its side's result (wins plus half the draws) with and
/// without it.
fn boost_summary(games: &[Game]) -> serde_json::Value {
    let mut out = serde_json::Map::new();
    let ids: BTreeSet<&String> = games.iter().flat_map(|g| g.boosts.keys()).collect();
    let n = games.len().max(1) as f64;
    for id in ids {
        let Some(side) = games.iter().find_map(|g| g.boosts.get(id).map(|b| b.0)) else {
            continue;
        };
        let score = |g: &&Game| match g.winner {
            Some(w) if w.0 == side => 1.0,
            Some(_) => 0.0,
            None => 0.5,
        };
        let (with, without): (Vec<&Game>, Vec<&Game>) =
            games.iter().partition(|g| g.boosts.contains_key(id));
        let share = |v: &[&Game]| {
            if v.is_empty() {
                serde_json::Value::Null
            } else {
                serde_json::json!(v.iter().map(score).sum::<f64>() / v.len() as f64)
            }
        };
        let mut by_turn = BTreeMap::<u32, usize>::new();
        for g in &with {
            *by_turn.entry(g.boosts[id].1).or_default() += 1;
        }
        out.insert(
            id.clone(),
            serde_json::json!({
                "side": side,
                "games_share": with.len() as f64 / n,
                "games_with": with.len(),
                "by_turn": by_turn,
                "side_result_with": share(&with),
                "side_result_without": share(&without),
            }),
        );
    }
    serde_json::Value::Object(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn r_eco_02_series_reports_reinforcement_totals_per_side() {
        let options = parse_options(&[]).expect("default options");
        let games = [
            Game {
                spent: BTreeMap::from([(0, [8, 20, 0, 0]), (1, [12, 0, 0, 0])]),
                reinforced_steps: BTreeMap::from([(0, 2), (1, 3)]),
                ..Game::default()
            },
            Game {
                spent: BTreeMap::from([(0, [16, 0, 0, 0])]),
                reinforced_steps: BTreeMap::from([(0, 4)]),
                ..Game::default()
            },
        ];
        let report = summary(&options, &games);
        assert_eq!(report["mpp_use"][0]["reinforce_mpp_total"], 24);
        assert_eq!(report["mpp_use"][0]["reinforced_steps_total"], 6);
        assert_eq!(report["mpp_use"][1]["reinforce_mpp_total"], 12);
        assert_eq!(report["mpp_use"][1]["reinforced_steps_total"], 3);
    }

    #[test]
    fn r_nm_02_map_departures_do_not_count_as_losses() {
        let mut game = Game {
            steps_encircled: 7,
            steps_frontal: 12,
            ..Game::default()
        };
        game.exclude_departure(5, true);
        game.exclude_departure(10, false);
        assert_eq!((game.steps_encircled, game.steps_frontal), (2, 2));
    }

    #[test]
    fn r_nm_02_nation_exits_are_excluded_from_combat_and_attrition_losses() {
        let mut stats = WatchedNation {
            encircled: 7,
            frontal: 12,
            ..Default::default()
        };
        stats.record_exit(5, 5, true);
        stats.record_exit(10, 20, false);
        assert_eq!((stats.encircled, stats.frontal), (2, 2));
        assert_eq!((stats.exited, stats.exit_vp), (15, 25));
    }

    /// R-MODE-02: `--ai-set` replaces the `ai.json` value for its side only.
    /// Data path taken at run time.
    #[test]
    fn r_mode_02_ai_set_changes_only_that_side() {
        let args: Vec<String> = ["--players", "v1,v1", "--ai-set", "0:attack.nm_weight=0"]
            .iter()
            .map(|s| (*s).to_owned())
            .collect();
        let o = parse_options(&args).expect("options");
        assert_eq!(o.players, vec![Player::V1, Player::V1]);
        let path = PathBuf::from(
            std::env::var("CARGO_MANIFEST_DIR").expect("cargo sets CARGO_MANIFEST_DIR"),
        )
        .join("../../data/ai.json");
        let json = fs::read_to_string(path).expect("ai.json");
        let base = AiParams::from_json(&json).expect("ai.json");
        let bold = side_params(&json, &o.ai_sets, 0).expect("side 0");
        let other = side_params(&json, &o.ai_sets, 1).expect("side 1");
        assert_eq!(bold.attack.nm_weight, 0.0);
        assert_eq!(other.attack.nm_weight, base.attack.nm_weight);
        assert_eq!(bold.attack.focus_bonus, base.attack.focus_bonus);
        let bad = [("--ai-set", "0:attack.nm_weight"), ("--ai-set", "x:a=1")];
        for (f, v) in bad {
            assert!(parse_options(&[f.to_owned(), v.to_owned()]).is_err(), "{v}");
        }
        let unknown = vec![(0, "attack.no_such".to_owned(), "1".to_owned())];
        assert!(side_params(&json, &unknown, 0).is_err());
    }

    /// R-AI-01: `--players v2,…` — AI v2 is `ai.json` with `players.v2`
    /// laid over, and `--ai-set` still wins for its side.
    #[test]
    fn r_ai_01_players_v2() {
        let args: Vec<String> = ["--players", "v2,greedy", "--ai-set", "0:move.goal_weight=7"]
            .iter()
            .map(|s| (*s).to_owned())
            .collect();
        let o = parse_options(&args).expect("options");
        assert_eq!(o.players, vec![Player::V2, Player::Greedy]);
        let path = PathBuf::from(
            std::env::var("CARGO_MANIFEST_DIR").expect("cargo sets CARGO_MANIFEST_DIR"),
        )
        .join("../../data/ai.json");
        let json = fs::read_to_string(path).expect("ai.json");
        let v2 = player_side_params(&json, "v2", &o.ai_sets, 0).expect("v2");
        assert!(v2.v2.keep_objectives);
        assert_eq!(v2.moves.goal_weight, 7.0);
        let v1 = player_side_params(&json, "v1", &[], 1).expect("v1");
        assert!(!v1.v2.keep_objectives);
        assert!(parse_options(&["--players".to_owned(), "v3".to_owned()]).is_err());
    }

    /// R-MODE-02, R-AI-01: a difficulty level's `ai_nm_weight` reaches AI v2
    /// too — `players.v2` does not override `attack.nm_weight`, so the
    /// level's value laid over the merged weights stays (designer check
    /// 2026-12-01, «Эксперт» of «Шестидневная война»).
    #[test]
    fn r_mode_02_difficulty_reaches_v2() {
        let root = PathBuf::from(
            std::env::var("CARGO_MANIFEST_DIR").expect("cargo sets CARGO_MANIFEST_DIR"),
        )
        .join("../../data");
        let args: Vec<String> = ["--players", "v2,v1", "--difficulty", "0:expert"]
            .iter()
            .map(|s| (*s).to_owned())
            .collect();
        let o = parse_options(&args).expect("options");
        let rules = crate::combat_matrix::load_patched(&root, &[]).expect("data");
        let overrides = serde_json::from_str(r#"{"0":{"expert":{"readiness_bonus_pct":24}}}"#)
            .expect("overrides");
        let (opts, sets) =
            resolve_difficulty(&o, &rules.rules.difficulty, &[0, 1], &overrides).expect("levels");
        assert_eq!(opts.exp_bonus.get(&0), Some(&1));
        assert_eq!(opts.readiness_bonus_pct.get(&0), Some(&24));
        let ai_json = fs::read_to_string(root.join("ai.json")).expect("ai.json");
        let v2 = player_side_params(&ai_json, "v2", &sets, 0).expect("v2");
        assert!(v2.v2.keep_objectives);
        assert_eq!(v2.attack.nm_weight, 0.2);
        let base = player_side_params(&ai_json, "v2", &[], 0).expect("v2");
        assert_eq!(base.attack.nm_weight, 0.5);
    }

    /// R-MODE-02: `--difficulty-file` takes the levels from the variant
    /// file: its bonuses go to the AI side (readiness included), its
    /// `ai_nm_weight` to the AI side's v1 only, and `--ai-set` of the
    /// player's side stays. Without the file — rules.json levels, no AI
    /// weights. Data path taken at run time.
    #[test]
    fn r_mode_02_difficulty_file_levels() {
        let root = PathBuf::from(
            std::env::var("CARGO_MANIFEST_DIR").expect("cargo sets CARGO_MANIFEST_DIR"),
        )
        .join("../../data");
        let file = root.join("difficulty-variants/2026-11-30.json");
        let args = |extra: &[&str]| -> Vec<String> {
            [
                "--ai-set",
                "0:attack.nm_weight=0",
                "--difficulty",
                "1:expert",
            ]
            .iter()
            .chain(extra)
            .map(|s| (*s).to_owned())
            .collect()
        };
        let rules = crate::combat_matrix::load_patched(&root, &[]).expect("data");
        let file_arg = file.to_str().expect("path");
        let o = parse_options(&args(&["--difficulty-file", file_arg])).expect("options");
        let (opts, sets) =
            resolve_difficulty(&o, &rules.rules.difficulty, &[0, 1], &Default::default())
                .expect("variant");
        assert_eq!(opts.exp_bonus.get(&1), Some(&1));
        assert_eq!(opts.readiness_bonus_pct.get(&1), Some(&10));
        assert_eq!(opts.income_bonus_pct.get(&1), Some(&20));
        assert_eq!(
            sets,
            vec![
                (1, "attack.nm_weight".to_owned(), "0.2".to_owned()),
                (0, "attack.nm_weight".to_owned(), "0".to_owned()),
            ]
        );
        let ai_json = fs::read_to_string(root.join("ai.json")).expect("ai.json");
        assert_eq!(
            side_params(&ai_json, &sets, 1).unwrap().attack.nm_weight,
            0.2
        );
        assert_eq!(
            side_params(&ai_json, &sets, 0).unwrap().attack.nm_weight,
            0.0
        );

        // rules.json (GDD rev 264): the same «Эксперт»; «Новобранец» differs
        // from the file by the AI's readiness −10.
        let o = parse_options(&args(&[])).expect("options");
        let (live, live_sets) =
            resolve_difficulty(&o, &rules.rules.difficulty, &[0, 1], &Default::default())
                .expect("live");
        assert_eq!((live, live_sets), (opts, sets));
        let green = |extra: &[&str]| {
            let a: Vec<String> = ["--difficulty", "1:green"]
                .iter()
                .chain(extra)
                .map(|s| (*s).to_owned())
                .collect();
            let o = parse_options(&a).expect("options");
            resolve_difficulty(&o, &rules.rules.difficulty, &[0, 1], &Default::default())
                .expect("green")
                .0
        };
        assert_eq!(green(&[]).readiness_bonus_pct.get(&1), Some(&-10));
        assert!(green(&["--difficulty-file", file_arg])
            .readiness_bonus_pct
            .is_empty());
    }

    fn game(c: Corridor) -> Game {
        Game {
            corridors: vec![c],
            ..Game::default()
        }
    }

    /// R-NM-02 «коридор снабжения»: shares per entry and the median turn of the loss.
    #[test]
    fn r_nm_02_supply_corridor_metric_shares() {
        let games = [
            game(Corridor {
                open_once: true,
                open_end: true,
                lost_turn: None,
            }),
            game(Corridor {
                open_once: true,
                open_end: false,
                lost_turn: Some(7),
            }),
            game(Corridor {
                open_once: false,
                open_end: false,
                lost_turn: Some(4),
            }),
            game(Corridor::default()),
        ];
        let s = corridor_summary(&games);
        assert_eq!(s.len(), 1);
        assert_eq!(s[0]["open_once"], 0.5);
        assert_eq!(s[0]["open_end"], 0.25);
        assert_eq!(s[0]["lost"], 0.5);
        assert_eq!(s[0]["lost_median_turn"], 7);
        assert!(corridor_summary(&[Game::default()]).is_empty());
    }

    /// R-NM-01 objectives: who held each one and when, flips, holder at the end;
    /// the first ground attack (meeting engagement metrics).
    #[test]
    fn r_nm_01_objective_hold_metric_shares() {
        let hold = |first: [Option<u32>; 2], flips: u32, last: Option<u8>| Game {
            holds: vec![Hold {
                hex: [16, 5],
                first,
                flips,
                last,
                ..Hold::default()
            }],
            first_attack: Some(3),
            ..Game::default()
        };
        let games = [
            hold([Some(3), None], 0, Some(0)),
            hold([Some(3), Some(4)], 2, Some(0)),
            hold([Some(5), Some(2)], 1, Some(0)),
            hold([None, Some(2)], 0, Some(1)),
        ];
        let s = hold_summary(&games);
        assert_eq!(s.len(), 1);
        assert_eq!(s[0]["hex"], serde_json::json!([16, 5]));
        assert_eq!(s[0]["sides"][0]["held_once"], 0.75);
        assert_eq!(s[0]["sides"][0]["first_median"], 3);
        assert_eq!(s[0]["sides"][0]["end"], 0.75);
        assert_eq!(s[0]["sides"][1]["held_once"], 0.75);
        assert_eq!(s[0]["sides"][1]["first_median"], 2);
        assert_eq!(s[0]["flips_mean"], 0.75);
        assert_eq!(s[0]["flipped"], 0.5);
        assert_eq!(first_attack(&games)["median"], 3);
        assert!(hold_summary(&[Game::default()]).is_empty());
    }

    #[test]
    fn r_ai_01_named_sector_transfer_counts_each_game_once_and_ignores_the_seam() {
        let route = |side, from: &str, to: &str| (side, from.to_owned(), to.to_owned(), 3);
        let games = [
            Game {
                transfer_routes: vec![
                    route(0, "north", "south"),
                    route(0, "south", "north"),
                    route(1, "south", "north"),
                ],
                ..Game::default()
            },
            Game {
                transfer_routes: vec![route(0, "-", "south"), route(1, "north", "north")],
                ..Game::default()
            },
            Game {
                transfer_routes: vec![route(1, "south", "north")],
                ..Game::default()
            },
        ];
        assert_eq!(named_sector_transfer_share(&games, None), 2.0 / 3.0);
        assert_eq!(named_sector_transfer_share(&games, Some(0)), 1.0 / 3.0);
        assert_eq!(named_sector_transfer_share(&games, Some(1)), 2.0 / 3.0);
    }

    #[test]
    fn r_air_03_sortie_metrics_group_sam_fire_and_split_completed_strikes_by_window() {
        let striker = UnitId(1);
        let helicopter = UnitId(2);
        let target = UnitId(3);
        let params = ceasefire_core::combat::FireParams {
            n: 1,
            a: 1.0,
            d: 1.0,
            p: 0.3,
        };
        let shot = |target, sam, losses| Event::SamFire {
            target,
            sam: UnitId(sam),
            params,
            losses,
        };
        let strike = Command::AirStrike {
            unit: striker,
            target,
        };
        let metrics = air_metrics(
            &[strike.clone(), strike],
            &[
                shot(helicopter, 4, 1),
                shot(striker, 4, 0),
                shot(striker, 5, 1),
                Event::AirStrike {
                    unit: striker,
                    target,
                    params,
                    losses: 3,
                    return_params: params,
                    return_losses: 0,
                },
                shot(striker, 4, 1),
                Event::AircraftDestroyed { unit: striker },
            ],
            &BTreeSet::from([striker]),
        );
        assert_eq!(metrics.sorties, 2);
        assert_eq!(metrics.sorties_under_sam, 2);
        assert_eq!(metrics.sam_loss_steps, 2);
        assert_eq!(metrics.sorties_destroyed_by_sam, 1);
        let late = air_metrics(
            &[],
            &[
                shot(striker, 4, 0),
                Event::AirfieldStrike {
                    unit: striker,
                    hex: ceasefire_core::hex::Hex::new(0, 0),
                    params,
                },
                Event::AirStrike {
                    unit: striker,
                    target,
                    params,
                    losses: 5,
                    return_params: params,
                    return_losses: 0,
                },
            ],
            &BTreeSet::from([striker]),
        );
        let summary = umbrella_summary(&[
            Game {
                air_by_turn: BTreeMap::from([((1, 5), metrics), ((1, 6), late)]),
                ..Game::default()
            },
            Game::default(),
        ]);
        let early = &summary["1"]["1–5"];
        assert_eq!(early["covered"]["strikes"]["total"], 1);
        assert_eq!(early["covered"]["ground_steps_lost"]["per_game"], 1.5);
        assert_eq!(early["outside"]["strikes"]["total"], 0);
        assert_eq!(early["sorties_destroyed_by_sam"]["total"], 1);
        let late = &summary["1"]["6+"];
        assert_eq!(late["outside"]["strikes"]["total"], 1);
        assert_eq!(late["outside"]["ground_steps_lost"]["total"], 5);
        assert_eq!(late["covered"]["airfield_strikes"]["total"], 1);
        assert_eq!(late["sam_loss_steps"]["total"], 0);
    }

    /// R-NM-02, stage 6 (the editor in the desktop app): the threshold hint's
    /// lean game (`ceasefire_ai::series`) ends as `sim ai-vs-ai --players
    /// v2,v2` with the same seed. Data path taken at run time.
    #[test]
    fn r_nm_02_hint_games_match_ai_vs_ai() {
        let root = PathBuf::from(
            std::env::var("CARGO_MANIFEST_DIR").expect("cargo sets CARGO_MANIFEST_DIR"),
        )
        .join("../../data");
        let args: Vec<String> = [
            "--data",
            root.to_str().expect("utf-8 path"),
            "--scenario",
            "golan67",
            "--players",
            "v2,v2",
        ]
        .iter()
        .map(|s| (*s).to_owned())
        .collect();
        let o = parse_options(&args).expect("options");
        let data = Arc::new(load_patched(&o.data, &[]).expect("data"));
        let dir = root.join("scenarios/golan67");
        let read = |n: &str| fs::read_to_string(dir.join(n)).expect("scenario file");
        let ai_json = fs::read_to_string(root.join("ai.json")).expect("ai.json");
        let texts = (
            read("scenario.json"),
            read("map.json"),
            fs::read_to_string(dir.join("events.json")).ok(),
        );
        let v2 = player_side_params(&ai_json, "v2", &[], 0).expect("v2");
        let shared = Shared {
            data: Arc::clone(&data),
            texts: texts.clone(),
            params: AiParams::from_json(&ai_json).expect("ai.json"),
            hints: AiHints::from_scenario_json(&texts.0).expect("hints"),
            players: o.players.clone(),
            trace: None,
            fog_full_info: None,
            variants: BTreeMap::new(),
            variance: Variance::Binomial,
            watch: Vec::new(),
            watch_nation: None,
            canal_audit: None,
            dump: None,
            scenario: "golan67".into(),
            script: None,
            battle_log: false,
            unit_log: false,
            options: NewGameOptions::default(),
            side_params: vec![(SideId(0), v2.clone()), (SideId(1), v2)],
            difficulty_scale_easy: Vec::new(),
        };
        let setup = ceasefire_ai::series::HintSetup::new(data, &ai_json, texts.0, texts.1, texts.2)
            .expect("hint setup");
        let mut sim_games = Vec::new();
        for seed in [1u64, 2] {
            let g = play_one(&shared, seed).expect("sim game");
            let lean = ceasefire_ai::series::play_hint_game(&setup, seed).expect("hint game");
            assert_eq!(g.end(), lean, "seed {seed}");
            sim_games.push(g);
        }
        let report = summary(&o, &sim_games);
        let hint = serde_json::to_value(HintSummary::of(
            &sim_games.iter().map(Game::end).collect::<Vec<_>>(),
        ))
        .expect("json");
        for k in [
            "runs",
            "wins",
            "draws",
            "vp_margins_by_date",
            "sudden_death_share",
            "sudden_death_wins",
        ] {
            assert_eq!(report[k], hint[k], "{k}");
        }
    }
}
