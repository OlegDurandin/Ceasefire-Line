//! Stage 4, step 2: ai_json() v1 on «Голаны-67» — legal, deterministic, and better
//! than the baseline in each seat (mirrored series: v1 scores ≥ 60%, a draw
//! counts half; GDD section 17 counting).

mod common;

use common::data_str;
use std::sync::Arc;

use ceasefire_ai::{greedy_next, play_phase, AiHints, AiParams, AiV1};
use ceasefire_core::data::{GameData, GameDataJson};
use ceasefire_core::game::{Command, GameState};
use ceasefire_core::scenario::load_scenario;
use ceasefire_core::side::SideId;

fn scenario_json() -> &'static str {
    data_str("scenarios/golan67/scenario.json")
}
fn map_json() -> &'static str {
    data_str("scenarios/golan67/map.json")
}
fn events_json() -> &'static str {
    data_str("scenarios/golan67/events.json")
}
fn ai_json() -> &'static str {
    data_str("ai.json")
}

fn data() -> Arc<GameData> {
    Arc::new(
        GameData::from_json(GameDataJson {
            rules: data_str("rules.json"),
            terrain: data_str("terrain.json"),
            units: data_str("units.json"),
            tech: data_str("tech.json"),
        })
        .expect("data/*.json must load"),
    )
}

/// One game; `v1_side` plays ai_json() v1, the other side the baseline (`None`: v1 both).
fn game(
    data: &Arc<GameData>,
    seed: u64,
    v1_side: Option<SideId>,
) -> (Option<SideId>, Vec<Command>, u32) {
    let mut setup = load_scenario(scenario_json(), map_json(), Some(events_json())).unwrap();
    setup.seed = seed;
    let (mut s, _) = GameState::new(Arc::clone(data), setup).unwrap();
    let mut ai = AiV1::new(
        AiParams::from_json(ai_json()).unwrap(),
        AiHints::from_scenario_json(scenario_json()).unwrap(),
        seed,
    );
    let (mut log, mut refused) = (Vec::new(), 0);
    for _ in 0..40 {
        if s.outcome().is_some() {
            break;
        }
        let v1 = v1_side.is_none_or(|side| side == s.active_side());
        let r = if v1 {
            let max = ai.max_commands();
            play_phase(&mut s, |st| ai.next(st), max)
        } else {
            play_phase(&mut s, greedy_next, 400)
        }
        .unwrap();
        refused += r.refused;
        log.extend(r.commands);
    }
    (
        s.outcome().expect("the date ends the game").winner,
        log,
        refused,
    )
}

/// Both sides v1 from one AI object (R-MODE-02 `--ai-set`): the commands.
fn both_v1(data: &Arc<GameData>, seed: u64, mut ai: AiV1) -> Vec<Command> {
    let mut setup = load_scenario(scenario_json(), map_json(), Some(events_json())).unwrap();
    setup.seed = seed;
    let (mut s, _) = GameState::new(Arc::clone(data), setup).unwrap();
    let mut log = Vec::new();
    for _ in 0..12 {
        if s.outcome().is_some() {
            break;
        }
        let max = ai.max_commands_for(s.active_side());
        let r = play_phase(&mut s, |st| ai.next(st), max).unwrap();
        assert_eq!(r.refused, 0);
        log.extend(r.commands);
    }
    log
}

/// R-MODE-02: a per-side override («bold player», `attack.nm_weight` = 0 for
/// side 0) changes only that side's weights; an override equal to the base
/// weights changes nothing; play with an override stays deterministic.
#[test]
fn r_mode_02_side_params_change_only_that_side() {
    let d = data();
    let base = AiParams::from_json(ai_json()).unwrap();
    let hints = || AiHints::from_scenario_json(scenario_json()).unwrap();
    let mut bold = base.clone();
    bold.attack.nm_weight = 0.0;
    let ai = AiV1::new(base.clone(), hints(), 5).with_side_params(SideId(0), bold.clone());
    assert_eq!(ai.params_for(SideId(0)).attack.nm_weight, 0.0);
    assert_eq!(
        ai.params_for(SideId(1)).attack.nm_weight,
        base.attack.nm_weight
    );
    assert_eq!(ai.max_commands_for(SideId(1)), base.max_commands_per_phase);
    let plain = both_v1(&d, 5, AiV1::new(base.clone(), hints(), 5));
    let same = both_v1(
        &d,
        5,
        AiV1::new(base.clone(), hints(), 5).with_side_params(SideId(1), base.clone()),
    );
    assert_eq!(plain, same, "an override equal to the base is transparent");
    let bold_game = |seed| {
        both_v1(
            &d,
            seed,
            AiV1::new(base.clone(), hints(), seed).with_side_params(SideId(0), bold.clone()),
        )
    };
    assert_eq!(bold_game(5), bold_game(5));
}

#[test]
fn v1_is_legal_and_deterministic() {
    let d = data();
    let (w1, log1, refused) = game(&d, 11, None);
    let (w2, log2, _) = game(&d, 11, None);
    assert_eq!(refused, 0);
    assert_eq!(log1, log2);
    assert_eq!(w1, w2);
}

#[test]
fn v1_beats_the_baseline_in_a_mirrored_series() {
    let d = data();
    let games = 60u64;
    let mut score = 0.0;
    for seed in 0..games {
        for side in [SideId(0), SideId(1)] {
            let (winner, _, _) = game(&d, 1000 + seed, Some(side));
            score += match winner {
                Some(w) if w == side => 1.0,
                None => 0.5,
                Some(_) => 0.0,
            };
        }
    }
    let share = score / (2 * games) as f64;
    assert!(share >= 0.60, "v1 scored {share:.2} against the baseline");
}

/// Stage 4, step 4d: with aircraft added to «Голаны-67», ai_json() v1 flies strikes
/// (before ground attacks) and every command stays legal.
#[test]
fn v1_flies_air_strikes() {
    use ceasefire_core::game::{MapEdge, OffMapBase, UnitSetup};
    use ceasefire_core::scenario::offset_to_axial;
    let d = data();
    let mut setup = load_scenario(scenario_json(), map_json(), Some(events_json())).unwrap();
    let base = offset_to_axial([1, 10]);
    setup.map.add_airfield(base);
    setup.offmap_bases = vec![OffMapBase {
        id: "syr".into(),
        side: SideId(1),
        edge: MapEdge::East,
        distance_km: 30.0,
    }];
    let plane = |class: &str, side: u8, offmap: Option<&str>| UnitSetup {
        class: class.into(),
        side: SideId(side),
        hex: base,
        strength: 10,
        morale_pct: 85,
        exp: 0,
        entrenchment: 0,
        supply: None,
        hq_rating: None,
        formation: None,
        nation: None,
        model: None,
        name: None,
        offmap_base: offmap.map(Into::into),
    };
    setup.units.push(plane("strike", 0, None));
    setup.units.push(plane("fighter", 1, Some("syr")));
    let (mut s, _) = GameState::new(Arc::clone(&d), setup).unwrap();
    let mut ai = AiV1::new(
        AiParams::from_json(ai_json()).unwrap(),
        AiHints::from_scenario_json(scenario_json()).unwrap(),
        1,
    );
    let (mut strikes, mut refused) = (0, 0);
    for _ in 0..40 {
        if s.outcome().is_some() {
            break;
        }
        let max = ai.max_commands();
        let r = play_phase(&mut s, |st| ai.next(st), max).unwrap();
        refused += r.refused;
        strikes += r
            .commands
            .iter()
            .filter(|c| {
                matches!(
                    c,
                    Command::AirStrike { .. } | Command::AirStrikeAirfield { .. }
                )
            })
            .count();
    }
    assert_eq!(refused, 0);
    assert!(strikes > 0, "the ai_json() used its aircraft");
}

/// Stage 4, step 6: ai_json() v1 plays «Синай-67» (48 brigades and HQs, aircraft)
/// for both sides to the end; every command legal.
#[test]
fn v1_plays_sinai67_to_the_end() {
    let scenario = data_str("scenarios/sinai67/scenario.json");
    let setup = load_scenario(
        scenario,
        data_str("scenarios/sinai67/map.json"),
        Some(data_str("scenarios/sinai67/events.json")),
    )
    .unwrap();
    let (mut s, _) = GameState::new(data(), setup).unwrap();
    let mut ai = AiV1::new(
        AiParams::from_json(ai_json()).unwrap(),
        AiHints::from_scenario_json(scenario).unwrap(),
        3,
    );
    let mut refused = 0;
    for _ in 0..40 {
        if s.outcome().is_some() {
            break;
        }
        let max = ai.max_commands();
        refused += play_phase(&mut s, |st| ai.next(st), max).unwrap().refused;
    }
    assert!(s.outcome().is_some());
    assert_eq!(refused, 0);
}
