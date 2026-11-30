//! Stage 4b («Шестидневная война»): nations inside a side — `nation_ceasefire`
//! and the nation predicates (R-EVT-01), closed borders (R-MOVE-06),
//! decisions (R-EVT-02), the end of the war when a side has no nation left
//! (R-NM-02).

mod common;

use std::collections::BTreeMap;

use ceasefire_core::error::{AttackError, MoveError, RuleError};
use ceasefire_core::game::{
    AirError, ClosedBorder, Command, Decision, DecisionCost, DecisionError, Effect, EndReason,
    Event, GameState, Objective, Predicate, ScenarioEvent, ScenarioSetup, UnitId, UnitSetup,
};
use ceasefire_core::hex::Hex;
use ceasefire_core::side::SideId;
use ceasefire_core::supply::SupplySource;

use common::scenario::{board, setup, start, unit, A, B};

const TANK: UnitId = UnitId(1);
const JOR_INF: UnitId = UnitId(2);
const SYR_INF: UnitId = UnitId(3);
const TANK2: UnitId = UnitId(4);

fn tagged(class: &str, side: SideId, hex: Hex, nation: &str) -> UnitSetup {
    UnitSetup {
        nation: Some(nation.into()),
        ..unit(class, side, hex)
    }
}

/// Side B holds q ≥ 3: «jor» north (r ≤ 0), «syr» south (r > 0). A's tank
/// faces the Jordanian infantry, a second tank the Syrian one.
fn war_setup(events: Vec<ScenarioEvent>) -> ScenarioSetup {
    let (map, control) = board();
    let units = vec![
        unit("tank", A, Hex::new(2, 0)),
        tagged("infantry", B, Hex::new(3, 0), "jor"),
        tagged("infantry", B, Hex::new(3, 2), "syr"),
        unit("tank", A, Hex::new(2, 2)),
    ];
    let mut sc = setup(map, control, units);
    sc.sources.push(SupplySource {
        hex: Hex::new(6, 0),
        value: 10,
    });
    sc.war.nation_hexes = sc
        .map
        .hexes()
        .filter(|h| h.q >= 3)
        .map(|h| (h, if h.r <= 0 { "jor" } else { "syr" }.to_string()))
        .collect();
    sc.events = events;
    sc
}

fn event(id: &str, trigger: Predicate, effects: Vec<Effect>) -> ScenarioEvent {
    ScenarioEvent {
        id: id.into(),
        important: false,
        window: None,
        window_group: None,
        repeatable: false,
        phase_of: None,
        trigger,
        conditions: vec![],
        effects,
    }
}

fn ceasefire_now(nation: &str) -> ScenarioEvent {
    event(
        &format!("{nation}_out"),
        Predicate::Turn { turn: 1 },
        vec![Effect::NationCeasefire {
            nation: nation.into(),
        }],
    )
}

fn attack_refusal(r: Result<Vec<Event>, RuleError>) -> AttackError {
    match r {
        Err(RuleError::IllegalAttack { reason, .. }) => reason,
        other => panic!("expected an attack refusal, got {other:?}"),
    }
}

fn move_refusal(r: Result<Vec<Event>, RuleError>) -> MoveError {
    match r {
        Err(RuleError::IllegalMove { reason, .. }) => reason,
        other => panic!("expected a move refusal, got {other:?}"),
    }
}

fn decision_refusal(r: Result<Vec<Event>, RuleError>) -> DecisionError {
    match r {
        Err(RuleError::IllegalDecision { reason, .. }) => reason,
        other => panic!("expected a decision refusal, got {other:?}"),
    }
}

#[test]
fn r_evt_01_nation_ceasefire_freezes_the_nation() {
    let (mut s, events) = GameState::new(
        std::sync::Arc::new(common::data()),
        war_setup(vec![ceasefire_now("jor")]),
    )
    .unwrap();
    let frozen = events
        .iter()
        .find_map(|e| match e {
            Event::NationCeasefire {
                nation,
                side,
                hexes,
            } if nation == "jor" => Some((*side, hexes.clone())),
            _ => None,
        })
        .expect("ceasefire event");
    assert_eq!(frozen.0, B);
    assert!(s.in_ceasefire("jor") && !s.in_ceasefire("syr"));
    // Every Jordanian hex B holds is frozen: closed, owner kept.
    let north = Hex::new(3, -1);
    assert!(frozen.1.contains(&north) && frozen.1.contains(&Hex::new(3, 0)));
    assert!(s.map().is_closed(north) && s.is_frozen_hex(north));
    assert!(!s.map().is_closed(Hex::new(3, 1)), "Syria still at war");
    assert_eq!(s.controller(north), Some(B));

    // No fighting with Jordan; Syria is still fair game.
    assert_eq!(
        attack_refusal(s.apply(Command::Attack {
            unit: TANK,
            target: JOR_INF,
        })),
        AttackError::Ceasefire
    );
    // Its hexes are closed to A's ground units.
    assert_eq!(
        move_refusal(s.apply(Command::Move {
            unit: TANK,
            path: vec![north],
        })),
        MoveError::Impassable
    );
    // Jordan's infantry puts nobody in ZOC: (2,1) touches only it.
    assert!(!s.zoc_against(A).contains(&Hex::new(2, 1)));
    assert!(s.zoc_against(A).contains(&Hex::new(2, 3)), "Syrian ZOC");
    s.apply(Command::Attack {
        unit: TANK2,
        target: SYR_INF,
    })
    .expect("Syria fights on");

    // B's phase: the Jordanian unit stays frozen — no AP, no refresh, no attrition.
    let b = s.apply(Command::EndPhase).unwrap();
    assert!(!b.iter().any(|e| matches!(
        e,
        Event::UnitRefreshed { unit, .. } | Event::Attrition { unit, .. } if *unit == JOR_INF
    )));
    let jor = s.unit(JOR_INF).unwrap();
    assert_eq!((jor.ap_halves, jor.strikes_left), (0, 0));
    assert!(s.unit_frozen(jor));
    assert_eq!(
        attack_refusal(s.apply(Command::Attack {
            unit: JOR_INF,
            target: TANK,
        })),
        AttackError::Ceasefire
    );
}

#[test]
fn r_evt_01_nation_ceasefire_stops_the_air_war() {
    let mut sc = war_setup(vec![ceasefire_now("jor")]);
    sc.units.push(unit("strike", A, Hex::new(0, 0)));
    sc.units.push(tagged("strike", B, Hex::new(6, -2), "jor"));
    sc.cities = vec![
        ceasefire_core::game::CityValue {
            hex: Hex::new(0, 0),
            value: 1,
        },
        ceasefire_core::game::CityValue {
            hex: Hex::new(6, -2),
            value: 1,
        },
    ];
    sc.sides[0].tech = ceasefire_core::tech::TechLevels::default()
        .with(ceasefire_core::tech::TechBranch::Aviation, 2);
    let mut s = start(sc);
    let (a_strike, b_strike) = (UnitId(5), UnitId(6));
    let air = |r: Result<Vec<Event>, RuleError>| match r {
        Err(RuleError::IllegalAir { reason, .. }) => Some(reason),
        _ => None,
    };
    assert_eq!(
        air(s.apply(Command::AirStrike {
            unit: a_strike,
            target: JOR_INF,
        })),
        Some(AirError::Ceasefire)
    );
    assert_eq!(
        air(s.apply(Command::AirStrikeAirfield {
            unit: a_strike,
            hex: Hex::new(6, -2),
        })),
        Some(AirError::NoParkedAircraft),
        "Jordanian aircraft on the ground are no target"
    );
    s.apply(Command::AirStrike {
        unit: a_strike,
        target: SYR_INF,
    })
    .expect("Syria is still at war");
    s.apply(Command::EndPhase).unwrap();
    assert_eq!(
        air(s.apply(Command::AirStrike {
            unit: b_strike,
            target: TANK,
        })),
        Some(AirError::Ceasefire)
    );
}

#[test]
fn r_nm_02_war_ends_when_no_nation_is_left() {
    let s = start(war_setup(vec![ceasefire_now("jor"), ceasefire_now("syr")]));
    let o = s.outcome().expect("every nation of B is out");
    assert_eq!(o.reason, EndReason::Ceasefire);
    let one = start(war_setup(vec![ceasefire_now("jor")]));
    assert!(one.outcome().is_none(), "Syria is still at war");
}

#[test]
fn r_evt_01_nation_losses_count_its_steps() {
    let out = event(
        "jor_breaks",
        Predicate::NationLosses {
            nation: "jor".into(),
            steps: 1,
        },
        vec![Effect::NationCeasefire {
            nation: "jor".into(),
        }],
    );
    let mut s = start(war_setup(vec![out]));
    let events = s
        .apply(Command::Attack {
            unit: TANK,
            target: JOR_INF,
        })
        .unwrap();
    let lost: u32 = events
        .iter()
        .filter_map(|e| match e {
            Event::CombatResolved {
                defender_losses, ..
            } => Some(u32::from(*defender_losses)),
            _ => None,
        })
        .sum();
    assert_eq!(s.nation_steps_lost("jor"), lost);
    assert_eq!(s.nation_steps_lost("syr"), 0);
    s.apply(Command::EndPhase).unwrap();
    assert_eq!(s.in_ceasefire("jor"), lost >= 1);
}

#[test]
fn r_evt_01_nation_objectives_lost_and_frozen_after() {
    let out = event(
        "jor_objectives",
        Predicate::NationObjectivesLost {
            nation: "jor".into(),
            count: None,
        },
        vec![Effect::NationCeasefire {
            nation: "jor".into(),
        }],
    );
    let objective = Hex::new(3, -2);
    let mut sc = war_setup(vec![out]);
    sc.objectives = vec![Objective {
        hex: objective,
        nm_value: 5,
        vp: 10,
        income: 0,
    }];
    let mut s = start(sc);
    assert_eq!(s.nation_objectives("jor"), (1, 0));
    // Out of the Jordanian ZOC first, then onto the objective.
    s.apply(Command::Move {
        unit: TANK,
        path: vec![Hex::new(2, -1), objective],
    })
    .unwrap();
    assert_eq!(s.nation_objectives("jor"), (1, 1));
    s.apply(Command::EndPhase).unwrap();
    assert!(s.in_ceasefire("jor"));
    // The objective is frozen with its holder (A), though it is not closed.
    assert_eq!(s.controller(objective), Some(A));
    assert!(!s.map().is_closed(objective));
}

#[test]
fn r_move_06_closed_border_until_opened() {
    let mut sc = war_setup(vec![event(
        "open_syria",
        Predicate::Turn { turn: 2 },
        vec![Effect::OpenBorder {
            side: A,
            nation: "syr".into(),
        }],
    )]);
    sc.war.closed_borders = vec![ClosedBorder {
        side: A,
        nation: "syr".into(),
        open: false,
    }];
    // The Syrian infantry steps back so (3,1) is a plain step for the tank.
    sc.units[2].hex = Hex::new(5, 3);
    let mut s = start(sc);
    let syrian = Hex::new(3, 1);
    assert!(s.border_closed(A, syrian) && !s.border_closed(B, syrian));
    assert!(!s.border_closed(A, Hex::new(3, -1)), "Jordan is open");
    assert_eq!(
        move_refusal(s.apply(Command::Move {
            unit: TANK2,
            path: vec![syrian],
        })),
        MoveError::ClosedBorder
    );
    s.apply(Command::EndPhase).unwrap();
    let a2 = s.apply(Command::EndPhase).unwrap();
    assert!(a2.contains(&Event::BorderOpened {
        side: A,
        nation: "syr".into()
    }));
    s.apply(Command::Move {
        unit: TANK2,
        path: vec![syrian],
    })
    .expect("open border");
}

/// R-MOVE-06 (designer decision 2026-11-29): while A's border to «syr» is
/// closed, nothing crosses it in either direction — ground attack,
/// bombardment, air strikes (units, airfields) and interception; Jordan is
/// still fair game. The border opens on turn 3 and the fighting may begin.
#[test]
fn r_move_06_closed_border_blocks_fire_both_ways() {
    let mut sc = war_setup(vec![event(
        "open_syria",
        Predicate::Turn { turn: 3 },
        vec![Effect::OpenBorder {
            side: A,
            nation: "syr".into(),
        }],
    )]);
    sc.war.closed_borders = vec![ClosedBorder {
        side: A,
        nation: "syr".into(),
        open: false,
    }];
    sc.units.push(unit("artillery", A, Hex::new(1, 2))); // 5
    sc.units.push(unit("strike", A, Hex::new(0, 0))); // 6
    sc.units.push(tagged("artillery", B, Hex::new(4, 2), "syr")); // 7
    sc.units.push(tagged("strike", B, Hex::new(6, 2), "syr")); // 8
    sc.units.push(tagged("fighter", B, Hex::new(6, 1), "syr")); // 9
    sc.units.push(unit("infantry", B, Hex::new(4, 3))); // 10: no nation, Syrian hex
    sc.cities = [Hex::new(0, 0), Hex::new(6, 2), Hex::new(6, 1)]
        .into_iter()
        .map(|hex| ceasefire_core::game::CityValue { hex, value: 1 })
        .collect();
    sc.sides[0].tech = ceasefire_core::tech::TechLevels::default()
        .with(ceasefire_core::tech::TechBranch::Aviation, 2);
    let mut s = start(sc);
    let (a_art, a_strike, b_art, b_strike, b_fighter, b_plain) = (
        UnitId(5),
        UnitId(6),
        UnitId(7),
        UnitId(8),
        UnitId(9),
        UnitId(10),
    );
    let air = |r: Result<Vec<Event>, RuleError>| match r {
        Err(RuleError::IllegalAir { reason, .. }) => reason,
        other => panic!("expected an air refusal, got {other:?}"),
    };
    assert!(s.border_between((A, None), (B, Some("syr"))));
    assert!(s.border_between((B, Some("syr")), (A, None)));
    assert!(!s.border_between((A, None), (B, Some("jor"))));

    // A's phase: nothing reaches Syria.
    assert_eq!(
        attack_refusal(s.apply(Command::Attack {
            unit: TANK2,
            target: SYR_INF,
        })),
        AttackError::ClosedBorder
    );
    assert_eq!(
        attack_refusal(s.apply(Command::Bombard {
            unit: a_art,
            target: SYR_INF,
        })),
        AttackError::ClosedBorder
    );
    assert_eq!(
        air(s.apply(Command::AirStrike {
            unit: a_strike,
            target: SYR_INF,
        })),
        AirError::ClosedBorder
    );
    assert_eq!(
        air(s.apply(Command::AirStrike {
            unit: a_strike,
            target: b_plain,
        })),
        AirError::ClosedBorder,
        "a unit standing in a Syrian hex is behind the border too"
    );
    assert_eq!(
        air(s.apply(Command::AirStrikeAirfield {
            unit: a_strike,
            hex: Hex::new(6, 2),
        })),
        AirError::ClosedBorder
    );
    // The Syrian fighter does not intercept a strike on Jordan.
    let f = s.forecast_air_strike(a_strike, JOR_INF).unwrap();
    assert!(!f.interceptors.contains(&b_fighter));
    s.apply(Command::AirStrike {
        unit: a_strike,
        target: JOR_INF,
    })
    .expect("Jordan is at war");

    // B's phase: nothing reaches A from Syria.
    s.apply(Command::EndPhase).unwrap();
    assert_eq!(
        attack_refusal(s.apply(Command::Attack {
            unit: SYR_INF,
            target: TANK2,
        })),
        AttackError::ClosedBorder
    );
    assert_eq!(
        attack_refusal(s.apply(Command::Bombard {
            unit: b_art,
            target: TANK2,
        })),
        AttackError::ClosedBorder
    );
    assert_eq!(
        air(s.apply(Command::AirStrike {
            unit: b_strike,
            target: TANK2,
        })),
        AirError::ClosedBorder
    );
    assert_eq!(
        air(s.apply(Command::AirStrikeAirfield {
            unit: b_strike,
            hex: Hex::new(0, 0),
        })),
        AirError::ClosedBorder
    );
    assert_eq!(s.nation_steps_lost("syr"), 0);

    // Turn 3: the border opens, the Syrian front is a front.
    while s.turn() < 3 || s.active_side() != A {
        s.apply(Command::EndPhase).unwrap();
    }
    assert!(!s.border_between((A, None), (B, Some("syr"))));
    let f = s.forecast_air_strike(a_strike, JOR_INF).unwrap();
    assert!(f.interceptors.contains(&b_fighter), "now it intercepts");
    s.apply(Command::Attack {
        unit: TANK2,
        target: SYR_INF,
    })
    .expect("the border is open");
}

/// R-MOVE-06 (designer decision 2026-11-29): ZOC does not act across a
/// closed border either — A's units put no ZOC on Syrian hexes, Syrian units
/// none on A's hexes, so both slide along the border from ZOC to ZOC without
/// stopping; Jordan's ZOC still works.
#[test]
fn r_move_06_closed_border_no_zoc_both_ways() {
    let mut sc = war_setup(vec![]);
    sc.war.closed_borders = vec![ClosedBorder {
        side: A,
        nation: "syr".into(),
        open: false,
    }];
    let mut s = start(sc);
    // The map layer: no ZOC across the Syrian border, Jordan's as before.
    let against_a = s.zoc_against(A);
    assert!(!against_a.contains(&Hex::new(2, 2)) && !against_a.contains(&Hex::new(2, 3)));
    assert!(against_a.contains(&Hex::new(2, 0)) && against_a.contains(&Hex::new(2, 1)));
    let against_b = s.zoc_against(B);
    assert!(!against_b.contains(&Hex::new(3, 2)) && !against_b.contains(&Hex::new(3, 1)));
    assert!(against_b.contains(&Hex::new(3, 0)));

    // A's phase: the tank by Jordan is held, the one by Syria passes along.
    assert_eq!(
        move_refusal(s.apply(Command::Move {
            unit: TANK,
            path: vec![Hex::new(2, 1)],
        })),
        MoveError::ZocToZoc
    );
    s.apply(Command::Move {
        unit: TANK2,
        path: vec![Hex::new(2, 3), Hex::new(1, 3)],
    })
    .expect("no Syrian ZOC on A's hexes");
    s.apply(Command::Move {
        unit: TANK2,
        path: vec![Hex::new(2, 3)],
    })
    .expect("and back to the border");

    // B's phase: the Syrian infantry walks past the tank, into and out of
    // the hexes next to it.
    s.apply(Command::EndPhase).unwrap();
    s.apply(Command::Move {
        unit: SYR_INF,
        path: vec![Hex::new(3, 3), Hex::new(4, 3)],
    })
    .expect("no A's ZOC on Syrian hexes");
}

/// R-EVT-01 (stage 4b): `units_morale`, `units_entrenchment` and
/// `units_readiness_penalty` with `nation` touch only that nation's units;
/// without it — the whole side, as before.
#[test]
fn r_evt_01_unit_effects_by_nation() {
    let order = event(
        "syr_withdrawal",
        Predicate::Turn { turn: 1 },
        vec![
            Effect::UnitsMorale {
                side: B,
                change: -20,
                nation: Some("syr".into()),
            },
            Effect::UnitsEntrenchment {
                side: B,
                change: -1,
                nation: Some("syr".into()),
            },
            Effect::UnitsReadinessPenalty {
                side: B,
                pct: 15,
                nation: Some("syr".into()),
            },
        ],
    );
    let whole = event(
        "everyone",
        Predicate::Turn { turn: 1 },
        vec![Effect::UnitsMorale {
            side: B,
            change: -5,
            nation: None,
        }],
    );
    let mut sc = war_setup(vec![order, whole]);
    for u in &mut sc.units {
        u.entrenchment = 2;
    }
    let (s, events) = GameState::new(std::sync::Arc::new(common::data()), sc).unwrap();
    assert!(events.contains(&Event::UnitsMoraleChanged {
        side: B,
        change: -20,
        nation: Some("syr".into()),
    }));
    let jor = s.unit(JOR_INF).unwrap();
    let syr = s.unit(SYR_INF).unwrap();
    assert_eq!((jor.morale_pct, syr.morale_pct), (85, 65));
    assert_eq!((jor.entrenchment, syr.entrenchment), (2, 1));
    assert_eq!((jor.event_penalty_pct, syr.event_penalty_pct), (0, 15));
    let tank = s.unit(TANK).unwrap();
    assert!(
        tank.morale_pct >= 90 && tank.entrenchment == 2 && tank.event_penalty_pct == 0,
        "the other side is untouched"
    );
}

/// R-EVT-01: a per-unit effect naming a nation of the other side is a data error.
#[test]
fn r_evt_01_unit_effect_nation_of_other_side_is_reported() {
    use ceasefire_core::scenario::{validate, ScenarioIssue};
    let mut sc = war_setup(vec![event(
        "wrong",
        Predicate::Turn { turn: 1 },
        vec![Effect::UnitsMorale {
            side: A,
            change: -5,
            nation: Some("syr".into()),
        }],
    )]);
    sc.war.nation_sides.insert("syr".into(), B);
    let issues = validate(&common::data(), &sc);
    assert!(
        issues.iter().any(|i| matches!(
            i,
            ScenarioIssue::EffectNationOtherSide { nation, side: 0, .. } if nation == "syr"
        )),
        "{issues:?}"
    );
}

fn storm(from_turn: u32, mpp: u32) -> Decision {
    Decision {
        id: "storm".into(),
        side: A,
        title: "decision.storm.title".into(),
        text: "decision.storm.text".into(),
        from_turn,
        until_turn: Some(2),
        cost: DecisionCost {
            nm: 5,
            mpp,
            last_turn_shift: -1,
        },
        effects: vec![Effect::OpenBorder {
            side: A,
            nation: "syr".into(),
        }],
        ai_when: Some(Predicate::Turn { turn: 1 }),
    }
}

fn decision_setup(d: Decision) -> ScenarioSetup {
    let mut sc = war_setup(vec![]);
    sc.last_turn = Some(5);
    sc.war.closed_borders = vec![ClosedBorder {
        side: A,
        nation: "syr".into(),
        open: false,
    }];
    sc.war.decisions = vec![d];
    sc
}

#[test]
fn r_evt_02_decision_pays_and_applies_once() {
    let mut s = start(decision_setup(storm(1, 0)));
    let status = s.decisions();
    assert_eq!(status.len(), 1);
    assert_eq!((status[0].taken, status[0].blocked), (false, None));
    assert_eq!(s.ai_decisions().unwrap(), vec!["storm".to_string()]);
    let events = s
        .apply(Command::TakeDecision { id: "storm".into() })
        .unwrap();
    assert!(
        matches!(&events[0], Event::DecisionTaken { id, side, .. } if id == "storm" && *side == A)
    );
    assert!(events.contains(&Event::BorderOpened {
        side: A,
        nation: "syr".into()
    }));
    assert_eq!(s.side(A).unwrap().national_morale_pct, 95);
    assert_eq!(s.last_turn(), Some(4), "the ceasefire a turn earlier");
    assert!(!s.border_closed(A, Hex::new(3, 1)));
    assert_eq!(
        decision_refusal(s.apply(Command::TakeDecision { id: "storm".into() })),
        DecisionError::Taken
    );
    assert!(s.decisions()[0].taken);
    assert!(s.ai_decisions().unwrap().is_empty());
}

#[test]
fn r_evt_02_decision_window_side_and_price() {
    let mut s = start(decision_setup(storm(2, 0)));
    assert_eq!(
        decision_refusal(s.apply(Command::TakeDecision { id: "storm".into() })),
        DecisionError::NotYet
    );
    assert_eq!(
        decision_refusal(s.apply(Command::TakeDecision { id: "nope".into() })),
        DecisionError::Unknown
    );
    s.apply(Command::EndPhase).unwrap();
    assert_eq!(
        decision_refusal(s.apply(Command::TakeDecision { id: "storm".into() })),
        DecisionError::NotYourPhase,
        "B's phase"
    );
    s.apply(Command::EndPhase).unwrap();
    s.apply(Command::EndPhase).unwrap();
    s.apply(Command::EndPhase).unwrap();
    assert_eq!(s.turn(), 3);
    assert_eq!(
        decision_refusal(s.apply(Command::TakeDecision { id: "storm".into() })),
        DecisionError::Expired
    );

    let mut poor = start(decision_setup(storm(1, 100)));
    assert_eq!(
        decision_refusal(poor.apply(Command::TakeDecision { id: "storm".into() })),
        DecisionError::NotEnoughMpp
    );
}

#[test]
fn r_evt_02_scenario_files_load_nations_borders_and_decisions() {
    use ceasefire_core::scenario::{load_scenario, offset_to_axial, validate, ScenarioIssue};
    let sc = common::data_str("scenarios/golan67/scenario.json");
    let map = common::data_str("scenarios/golan67/map.json");
    let mut sc_v: serde_json::Value = serde_json::from_str(sc).unwrap();
    sc_v["nations"] = serde_json::json!([{"id": "jor", "side": 1}]);
    sc_v["closed_borders"] = serde_json::json!([{"side": 0, "nation": "jor"}]);
    let mut map_v: serde_json::Value = serde_json::from_str(map).unwrap();
    let width = map_v["width"].as_u64().unwrap() as usize;
    let height = map_v["height"].as_u64().unwrap() as usize;
    let mut rows = vec![".".repeat(width); height];
    rows[0] = format!("j{}", ".".repeat(width - 1));
    map_v["nation_legend"] = serde_json::json!({"j": "jor"});
    map_v["nations"] = serde_json::json!(rows);
    let events = |nation: &str| {
        format!(
            r#"{{"events": [], "decisions": [{{"id": "storm", "side": 0,
                "title": "t", "text": "x", "from_turn": 2, "until_turn": 4,
                "cost": {{"nm": 5, "last_turn_shift": -1}},
                "effects": [{{"kind": "open_border", "side": 0, "nation": "{nation}"}}],
                "ai": {{"when": {{"kind": "nation_ceasefire", "nation": "jor"}}}}}}]}}"#
        )
    };
    let (sc, map) = (sc_v.to_string(), map_v.to_string());
    let setup = load_scenario(&sc, &map, Some(&events("jor"))).expect("parses");
    assert_eq!(
        setup.war.nation_hexes,
        BTreeMap::from([(offset_to_axial([0, 0]), "jor".to_string())])
    );
    assert_eq!(setup.war.nation_sides.get("jor"), Some(&B));
    assert_eq!(
        setup.war.closed_borders,
        vec![ClosedBorder {
            side: A,
            nation: "jor".into(),
            open: false
        }]
    );
    let d = &setup.war.decisions[0];
    assert_eq!((d.from_turn, d.until_turn, d.cost.nm), (2, Some(4), 5));
    assert_eq!(
        d.ai_when,
        Some(Predicate::NationCeasefire {
            nation: "jor".into()
        })
    );
    let data = common::data();
    assert!(!validate(&data, &setup)
        .iter()
        .any(|i| matches!(i, ScenarioIssue::UnknownNation { .. })));
    let bad = load_scenario(&sc, &map, Some(&events("atlantis"))).unwrap();
    assert!(
        validate(&data, &bad).contains(&ScenarioIssue::UnknownNation {
            record: "storm".into(),
            nation: "atlantis".into()
        })
    );
}

/// Side A holds a road q 0..=13 (r = 0): «jor» q ≤ 4, «syr» 5..=10, the
/// rest untagged (the land of «isr», a nation with no tagged hexes).
fn transfer_road(variant: bool) -> GameState {
    use ceasefire_core::map::{HexCell, HexMap};
    let mut map = HexMap::default();
    let mut control = BTreeMap::new();
    for q in 0..=13 {
        map.insert(Hex::new(q, 0), HexCell::new("plain"));
        control.insert(Hex::new(q, 0), A);
    }
    for q in 0..13 {
        map.add_road(Hex::new(q, 0), Hex::new(q + 1, 0)).unwrap();
    }
    let units = vec![
        tagged("infantry", A, Hex::new(0, 0), "jor"),
        tagged("infantry", A, Hex::new(10, 0), "syr"),
        tagged("infantry", A, Hex::new(13, 0), "isr"),
        unit("infantry", A, Hex::new(6, 0)),
    ];
    let mut sc = setup(map, control, units);
    sc.sides[0].mpp = 1000;
    sc.war.nation_hexes = (0..=10)
        .map(|q| {
            (
                Hex::new(q, 0),
                if q <= 4 { "jor" } else { "syr" }.to_string(),
            )
        })
        .collect();
    if variant {
        sc.variants.insert("transfer_own_nation".into(), true);
    }
    start(sc)
}

fn transfer_ok(variant: bool, id: u32, q: i32) -> bool {
    let s = transfer_road(variant);
    s.transfer_route(UnitId(id), Hex::new(q, 0)).is_ok()
}

/// R-MOVE-05 variant `transfer_own_nation` (stage 4b step 8.0, diagnostics
/// A): a unit of a nation is transferred only through and into its own
/// nation's hexes; a nation without tagged hexes owns the untagged ones; a
/// unit without a nation and the variant off are as before.
#[test]
fn r_move_05_transfer_own_nation_variant() {
    // Off: across nations, as before.
    assert!(transfer_ok(false, 1, 9), "jor → syr hex");
    assert!(transfer_ok(false, 2, 1), "syr → jor hex");
    assert!(transfer_ok(false, 3, 8), "isr → syr hex");
    // On: within the nation only.
    assert!(transfer_ok(true, 1, 4), "jor within jor");
    assert!(!transfer_ok(true, 1, 5), "jor into a syr hex");
    assert!(!transfer_ok(true, 1, 12), "jor through syr hexes");
    assert!(transfer_ok(true, 2, 5), "syr within syr");
    assert!(!transfer_ok(true, 2, 4), "syr into a jor hex");
    assert!(!transfer_ok(true, 2, 11), "syr into untagged land");
    assert!(transfer_ok(true, 3, 11), "isr on untagged land");
    assert!(!transfer_ok(true, 3, 10), "isr into a syr hex");
    // A unit without a nation goes anywhere.
    assert!(transfer_ok(true, 4, 1) && transfer_ok(true, 4, 12));
    let s = transfer_road(true);
    assert!(s.transfer_nation_ok(Some("jor"), Hex::new(3, 0)));
    assert!(!s.transfer_nation_ok(Some("jor"), Hex::new(12, 0)));
    assert!(s.transfer_nation_ok(None, Hex::new(12, 0)));
    let off = transfer_road(false);
    assert!(off.transfer_nation_ok(Some("jor"), Hex::new(12, 0)));
}

/// `storm` whose `ai.when` is `force_ratio` of side A against «syr».
fn storm_when(km: u32, ratio_pct: u32, events: Vec<ScenarioEvent>) -> GameState {
    let mut d = storm(1, 0);
    d.ai_when = Some(Predicate::ForceRatio {
        side: A,
        nation: "syr".into(),
        km,
        ratio_pct,
    });
    let mut sc = decision_setup(d);
    sc.events = events;
    start(sc)
}

/// R-EVT-02 hint `force_ratio` (stage 4b step 8.0b): A's ground weight
/// (strength × best ground attack) within `km` of the Syrian units against
/// the Syrian weight. The Syrian infantry (10 × 4 = 40) has A's second tank
/// next to it (10 × 5 = 50: 125%); the first tank is 3 hexes away (hex 10 km).
#[test]
fn r_evt_02_force_ratio_hint() {
    let storm = || vec!["storm".to_string()];
    assert_eq!(storm_when(10, 125, vec![]).ai_decisions().unwrap(), storm());
    assert!(storm_when(10, 126, vec![])
        .ai_decisions()
        .unwrap()
        .is_empty());
    // Within 3 hexes both tanks count: 100 / 40 = 250%.
    assert_eq!(storm_when(30, 250, vec![]).ai_decisions().unwrap(), storm());
    assert!(storm_when(30, 251, vec![])
        .ai_decisions()
        .unwrap()
        .is_empty());
    // Syria in ceasefire: no Syrian weight left — the hint holds.
    let s = storm_when(10, 1000, vec![ceasefire_now("syr")]);
    assert!(s.in_ceasefire("syr"));
    assert_eq!(s.ai_decisions().unwrap(), storm());
}

/// R-EVT-01 `not` (stage 4b step 8.3): two exits of one nation exclude each
/// other — the second waits for «not in ceasefire» and never fires after
/// the first (one ceasefire, one NM change).
#[test]
fn r_evt_01_not_keeps_two_exits_apart() {
    let exit = |id: &str, turn: u32| {
        let mut e = event(
            id,
            Predicate::AllOf {
                of: vec![
                    Predicate::Turn { turn },
                    Predicate::Not {
                        of: Box::new(Predicate::NationCeasefire {
                            nation: "jor".into(),
                        }),
                    },
                ],
            },
            vec![
                Effect::NationCeasefire {
                    nation: "jor".into(),
                },
                Effect::Nm {
                    side: B,
                    change: -10,
                },
            ],
        );
        e.important = false;
        e
    };
    let mut s = start(war_setup(vec![exit("first", 1), exit("second", 1)]));
    assert!(s.in_ceasefire("jor"));
    s.apply(Command::EndPhase).unwrap();
    s.apply(Command::EndPhase).unwrap();
    assert_eq!(s.side(B).unwrap().national_morale_pct, 90, "one exit only");
}
