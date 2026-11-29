//! Stage 4b, «Шестидневная война»: AI v1 for both sides up to the opening of
//! the Syrian border (turn 9 event). R-MOVE-06 (designer decision
//! 2026-11-29): before it Syria loses no steps to Israel and Israel none to
//! Syria — no ground attack, bombardment, air strike or air battle between them.

mod common;

use std::collections::BTreeMap;
use std::sync::Arc;

use ceasefire_ai::{play_phase, AiHints, AiParams, AiV1};
use ceasefire_core::data::{GameData, GameDataJson};
use ceasefire_core::game::{Event, GameState, UnitId};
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
        // Fights of this phase happened with the border still closed; the
        // opening event fires at the start of the next phase (turn 9).
        for (a, b) in fights(&report.events) {
            exchanges += 1;
            let pair = [nations.get(&a), nations.get(&b)].map(|n| n.map(String::as_str));
            assert!(
                !(pair.contains(&Some("israel")) && pair.contains(&Some("syria"))),
                "turn {}: {a:?} and {b:?} ({pair:?}) fought across the closed border",
                s.turn()
            );
        }
        opened = report
            .events
            .iter()
            .any(|e| matches!(e, Event::BorderOpened { nation, .. } if nation == "syria"));
        // Steps lost without a fight (R-SUP-03 attrition of units cut off from
        // supply) are not Israel's doing.
        for e in &report.events {
            if let Event::Attrition { unit, steps } | Event::Deserted { unit, steps } = e {
                if nations.get(unit).map(String::as_str) == Some("syria") {
                    attrition += u32::from(*steps);
                }
            }
        }
        assert_eq!(
            s.nation_steps_lost("syria"),
            attrition,
            "turn {}: Syria lost steps to Israel",
            s.turn()
        );
    }
    eprintln!("Syria: {attrition} steps lost to attrition before the border opened");
    assert!(opened, "the Syrian border opens on turn 9");
    assert!(exchanges > 0, "the other fronts fought");
}
