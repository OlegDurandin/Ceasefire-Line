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

/// R-EVT-02, R-AI-01 (step 8.0b, designer decision 2026-11-29): the computer
/// takes «штурм Голан раньше срока» (window turns 1–8) as its next command
/// as soon as its hint holds — Jordan or Egypt out of the war and Israel's
/// ground weight near Syria ≥ K × the Syrian one (`force_ratio`; it may
/// come true within a phase, when a reserve arrives) — and never otherwise;
/// once taken, the border opens and the ceasefire moves a turn earlier.
#[test]
fn r_evt_02_ai_takes_the_golan_decision_by_its_hint() {
    let scenario = data_str("scenarios/sixday67/scenario.json");
    let setup = load_scenario(
        scenario,
        data_str("scenarios/sixday67/map.json"),
        Some(data_str("scenarios/sixday67/events.json")),
    )
    .expect("scenario parses");
    for seed in [1967, 5] {
        let (mut s, _) = GameState::new(data(), setup.clone()).expect("game starts");
        let last = s.last_turn().expect("a dated scenario");
        let mut ai = AiV1::new(
            AiParams::from_json(data_str("ai.json")).unwrap(),
            AiHints::from_scenario_json(scenario).unwrap(),
            seed,
        );
        let mut taken = None;
        while s.outcome().is_none() && taken.is_none() && s.turn() <= 8 {
            let turn = s.turn();
            let max = ai.max_commands();
            // Before every command: the hint holds ⇔ the decision is that command.
            let policy = |st: &GameState| {
                let due = st.active_side().0 == 0
                    && st.pending_advance().is_none()
                    && st
                        .ai_decisions()
                        .unwrap()
                        .contains(&"golan_early_assault".to_string());
                let c = ai.next(st);
                let took =
                    matches!(&c, Command::TakeDecision { id } if id == "golan_early_assault");
                assert_eq!(took, due, "seed {seed}, turn {turn}: {c:?}");
                if took {
                    assert!(
                        st.in_ceasefire("jordan") || st.in_ceasefire("egypt"),
                        "seed {seed}: a nation is out first"
                    );
                }
                c
            };
            let report = play_phase(&mut s, policy, max).expect("phase plays");
            if report
                .commands
                .iter()
                .any(|c| matches!(c, Command::TakeDecision { id } if id == "golan_early_assault"))
            {
                taken = Some(turn);
            }
        }
        if let Some(turn) = taken {
            assert!(s.closed_borders().iter().all(|b| b.open), "turn {turn}");
            assert_eq!(s.last_turn(), Some(last - 1));
        }
    }
}

/// R-SUP-01 `source_isolation`, R-AI-01 «осада» (stage 4b step 8.0c): on
/// 5 June Jerusalem (33,18) is linked to Jordan's main sources east of the
/// Jordan; held by Israel, (35,17), (33,17) and (34,16) cut that link.
#[test]
fn r_sup_01_main_source_path_of_jerusalem() {
    use ceasefire_core::scenario::offset_to_axial;
    use ceasefire_core::side::SideId;
    let setup = load_scenario(
        data_str("scenarios/sixday67/scenario.json"),
        data_str("scenarios/sixday67/map.json"),
        Some(data_str("scenarios/sixday67/events.json")),
    )
    .expect("scenario parses");
    let (s, _) = GameState::new(data(), setup).expect("game starts");
    let jer = offset_to_axial([33, 18]);
    let path = s
        .main_source_path_if(SideId(1), jer, &[])
        .unwrap()
        .expect("linked at the start");
    assert_eq!(path.last(), Some(&jer));
    let ring: Vec<_> = [[35, 17], [33, 17], [34, 16]]
        .into_iter()
        .map(|h| (offset_to_axial(h), SideId(0)))
        .collect();
    assert_eq!(s.main_source_path_if(SideId(1), jer, &ring).unwrap(), None);
}

/// R-AI-01 «осада» (stage 4b step 8.0c, designer decision 2026-11-30): in
/// Israel's first phase with the Jordanian border open (turn 2) Jerusalem
/// is a siege — a city objective with a Jordanian garrison — and units of
/// the Jerusalem group are sent next to it (two of strength ≥ 5).
#[test]
fn r_ai_01_siege_of_jerusalem() {
    use ceasefire_core::scenario::offset_to_axial;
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
        7,
    );
    while s.turn() < 2 {
        let max = ai.max_commands();
        play_phase(&mut s, |st| ai.next(st), max).expect("phase plays");
    }
    let jer = offset_to_axial([33, 18]);
    let plan = ai.plan_for(&s).clone();
    assert!(
        plan.sieges.iter().any(|x| x.fortress == jer),
        "{:?}",
        plan.sieges
    );
    let next_to = plan
        .siege
        .iter()
        .filter(|(_, h)| h.distance(jer) == 1)
        .filter(|(id, _)| s.unit(**id).is_some_and(|u| u.strength >= 5))
        .count();
    assert!(next_to >= 2, "{:?}", plan.siege);
}

/// R-AI-01 «мягкое удержание цели» (designer decision 2026-12-02,
/// `transfer.soft_hold`): the units of the siege of Jerusalem (turn 2, as in
/// `r_ai_01_siege_of_jerusalem`) are no transfer reserves of any sector.
#[test]
fn r_ai_01_soft_hold_siege_units_stay() {
    let scenario = data_str("scenarios/sixday67/scenario.json");
    let setup = load_scenario(
        scenario,
        data_str("scenarios/sixday67/map.json"),
        Some(data_str("scenarios/sixday67/events.json")),
    )
    .expect("scenario parses");
    let (mut s, _) = GameState::new(data(), setup).expect("game starts");
    let params = AiParams::from_json(data_str("ai.json")).unwrap();
    assert!(params.transfer.soft_hold);
    let hints = AiHints::from_scenario_json(scenario).unwrap();
    let sectors: Vec<String> = hints.sectors.iter().map(|(id, _)| id.clone()).collect();
    let mut ai = AiV1::new(params, hints, 7);
    while s.turn() < 2 {
        let max = ai.max_commands();
        play_phase(&mut s, |st| ai.next(st), max).expect("phase plays");
    }
    let siege = ai.plan_for(&s).siege.clone();
    assert!(!siege.is_empty());
    for id in &sectors {
        let reserves = ai.sector_reserves(&s, id).expect("sector");
        assert!(
            reserves.iter().all(|u| !siege.contains_key(u)),
            "{id}: {reserves:?} {siege:?}"
        );
    }
}
