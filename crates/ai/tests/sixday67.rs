//! Stage 4b, «Шестидневная война»: AI v1 for both sides up to the opening of
//! the Syrian border (turn 9 event). R-MOVE-06 (designer decision
//! 2026-11-29): before it Syria loses no steps to Israel and Israel none to
//! Syria — no ground attack, bombardment, air strike or air battle between them.

mod common;

use std::collections::BTreeMap;
use std::sync::Arc;

use ceasefire_ai::{play_phase, AiHints, AiParams, AiV1};
use ceasefire_core::data::{GameData, GameDataJson};
use ceasefire_core::game::{Command, Event, GameState, UnitId};
use ceasefire_core::scenario::load_scenario;

use common::data_str;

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

/// Nations of every unit and aircraft seen so far (destroyed ones stay).
fn note_nations(s: &GameState, nations: &mut BTreeMap<UnitId, String>) {
    let ground = s.units().map(|u| (u.id, u.nation.clone()));
    let air = s.air_units().map(|a| (a.id, a.nation.clone()));
    for (id, n) in ground.chain(air) {
        if let Some(n) = n {
            nations.entry(id).or_insert(n);
        }
    }
}

/// Unit pairs of every exchange of fire in `events`.
fn fights(events: &[Event]) -> Vec<(UnitId, UnitId)> {
    events
        .iter()
        .filter_map(|e| match e {
            Event::CombatResolved {
                attacker, defender, ..
            } => Some((*attacker, *defender)),
            Event::Bombarded { unit, target, .. } | Event::AirStrike { unit, target, .. } => {
                Some((*unit, *target))
            }
            Event::AirBattle { a, b, .. } => Some((*a, *b)),
            _ => None,
        })
        .collect()
}

#[test]
fn r_move_06_sixday67_no_fire_across_the_closed_syrian_border() {
    let scenario = data_str("scenarios/sixday67/scenario.json");
    let setup = load_scenario(
        scenario,
        data_str("scenarios/sixday67/map.json"),
        Some(data_str("scenarios/sixday67/events.json")),
    )
    .expect("scenario parses");
    let (mut s, _) = GameState::new(data(), setup).expect("game starts");
    let mut ai = AiV1::new(
        AiParams::from_json(data_str("ai.json")).unwrap(),
        AiHints::from_scenario_json(scenario).unwrap(),
        1967,
    );
    let mut nations = BTreeMap::new();
    let mut exchanges = 0;
    let mut opened = false;
    let mut attrition = 0u32;
    while s.outcome().is_none() && !opened {
        note_nations(&s, &mut nations);
        let max = ai.max_commands();
        let report = play_phase(
            &mut s,
            |st| {
                note_nations(st, &mut nations);
                ai.next(st)
            },
            max,
        )
        .expect("phase plays");
        note_nations(&s, &mut nations);
        // The border opens by the decision (R-EVT-02, the first command of an
        // Israeli phase) or by the turn 9 event (at the start of a phase):
        // only what happened before the opening is checked.
        let opening = report
            .events
            .iter()
            .position(|e| matches!(e, Event::BorderOpened { nation, .. } if nation == "syria"));
        opened = opening.is_some();
        let before = &report.events[..opening.unwrap_or(report.events.len())];
        for (a, b) in fights(before) {
            exchanges += 1;
            let pair = [nations.get(&a), nations.get(&b)].map(|n| n.map(String::as_str));
            assert!(
                !(pair.contains(&Some("israel")) && pair.contains(&Some("syria"))),
                "turn {}: {a:?} and {b:?} ({pair:?}) fought across the closed border",
                s.turn()
            );
        }
        // Steps lost without a fight (R-SUP-03 attrition of units cut off from
        // supply) are not Israel's doing.
        for e in before {
            if let Event::Attrition { unit, steps } | Event::Deserted { unit, steps } = e {
                if nations.get(unit).map(String::as_str) == Some("syria") {
                    attrition += u32::from(*steps);
                }
            }
        }
        if !opened {
            assert_eq!(
                s.nation_steps_lost("syria"),
                attrition,
                "turn {}: Syria lost steps to Israel",
                s.turn()
            );
            // R-AI-01 «Оборона» (step 7): the Syrian front holds inside its supply.
            let unsupplied: Vec<_> = s
                .units()
                .filter(|u| u.nation.as_deref() == Some("syria") && u.supply == 0)
                .map(|u| (u.id, u.hex))
                .collect();
            assert!(
                unsupplied.is_empty(),
                "turn {}: Syrian units without supply {unsupplied:?}",
                s.turn()
            );
        }
    }
    assert_eq!(
        attrition, 0,
        "Syria lost steps to attrition before the border opened"
    );
    assert!(opened, "the Syrian border opens (decision or turn 9)");
    assert!(exchanges > 0, "the other fronts fought");
}

/// R-EVT-02, R-AI-01 (step 7, designer decision 2026-11-29): the computer
/// takes «штурм Голан раньше срока» as the first command of the first Israeli
/// phase in which both Jordan and Egypt are in ceasefire (window turns 1–8),
/// never before; the border opens and the ceasefire moves a turn earlier.
#[test]
fn r_evt_02_ai_takes_the_golan_decision_when_jordan_and_egypt_are_out() {
    let scenario = data_str("scenarios/sixday67/scenario.json");
    let setup = load_scenario(
        scenario,
        data_str("scenarios/sixday67/map.json"),
        Some(data_str("scenarios/sixday67/events.json")),
    )
    .expect("scenario parses");
    let (mut s, _) = GameState::new(data(), setup).expect("game starts");
    let last = s.last_turn().expect("a dated scenario");
    let mut ai = AiV1::new(
        AiParams::from_json(data_str("ai.json")).unwrap(),
        AiHints::from_scenario_json(scenario).unwrap(),
        1967,
    );
    let mut taken = None;
    while s.outcome().is_none() && taken.is_none() {
        let israel = s.active_side().0 == 0;
        let due = israel && s.turn() <= 8 && s.in_ceasefire("jordan") && s.in_ceasefire("egypt");
        let turn = s.turn();
        let max = ai.max_commands();
        let report = play_phase(&mut s, |st| ai.next(st), max).expect("phase plays");
        let took = report
            .commands
            .iter()
            .position(|c| matches!(c, Command::TakeDecision { id } if id == "golan_early_assault"));
        assert_eq!(
            took.is_some(),
            due,
            "turn {turn}: taken {took:?}, due {due}"
        );
        if let Some(i) = took {
            assert_eq!(i, 0, "the decision comes first in the phase");
            taken = Some(turn);
        }
    }
    let turn = taken.expect("Jordan and Egypt are out by turn 8: the decision is taken");
    assert!(s.closed_borders().iter().all(|b| b.open), "turn {turn}");
    assert_eq!(s.last_turn(), Some(last - 1));
}

/// R-EVT-02, R-AI-01 (stage 4b step 8.0, diagnostics B; `ai.json`
/// `decisions.sector_gate` on): the computer takes «штурм Голан раньше
/// срока» as the first command of the first Israeli phase (turns 1–8) in
/// which Jordan is out of the war and the southern sector does not ask for
/// help — not before, whether or not Egypt is out.
#[test]
fn r_evt_02_sector_gate_waits_for_jordan_and_a_calm_south() {
    let scenario = data_str("scenarios/sixday67/scenario.json");
    let setup = load_scenario(
        scenario,
        data_str("scenarios/sixday67/map.json"),
        Some(data_str("scenarios/sixday67/events.json")),
    )
    .expect("scenario parses");
    let mut params: serde_json::Value = serde_json::from_str(data_str("ai.json")).unwrap();
    params["decisions"]["sector_gate"] = serde_json::Value::Bool(true);
    for seed in [1967, 5] {
        let (mut s, _) = GameState::new(data(), setup.clone()).expect("game starts");
        let mut ai = AiV1::new(
            AiParams::from_json(&params.to_string()).unwrap(),
            AiHints::from_scenario_json(scenario).unwrap(),
            seed,
        );
        let mut taken = false;
        while s.outcome().is_none() && !taken && s.turn() <= 8 {
            let israel = s.active_side().0 == 0;
            let due = israel
                && s.in_ceasefire("jordan")
                && ai.sector_asks_for_help(&s, "south") == Some(false);
            let turn = s.turn();
            let max = ai.max_commands();
            let report = play_phase(&mut s, |st| ai.next(st), max).expect("phase plays");
            let took = report.commands.iter().position(
                |c| matches!(c, Command::TakeDecision { id } if id == "golan_early_assault"),
            );
            assert_eq!(
                took.is_some(),
                due,
                "seed {seed}, turn {turn}: taken {took:?}, due {due}"
            );
            if let Some(i) = took {
                assert_eq!(i, 0, "the decision comes first in the phase");
                assert!(s.closed_borders().iter().all(|b| b.open));
                taken = true;
            }
        }
    }
}
