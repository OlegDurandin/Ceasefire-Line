//! R-EVT-01: scenario events and the ceasefire date.

mod common;

use ceasefire_core::game::{
    Command, Effect, Event, GameState, NmReason, Predicate, ScenarioEvent, ScenarioSetup, UnitId,
};
use ceasefire_core::hex::Hex;

use common::scenario::{board, setup, start, unit, A, B};

fn event(
    id: &str,
    phase_of: Option<ceasefire_core::side::SideId>,
    trigger: Predicate,
    effects: Vec<Effect>,
) -> ScenarioEvent {
    ScenarioEvent {
        id: id.into(),
        important: false,
        window: None,
        window_group: None,
        repeatable: false,
        phase_of,
        trigger,
        conditions: vec![],
        effects,
    }
}

fn with_events(events: Vec<ScenarioEvent>) -> ScenarioSetup {
    let (map, control) = board();
    let mut sc = setup(map, control, vec![unit("infantry", A, Hex::new(0, 0))]);
    sc.events = events;
    sc
}

fn end_phase(s: &mut GameState) -> Vec<Event> {
    s.apply(Command::EndPhase).unwrap()
}

fn fired(events: &[Event], id: &str) -> bool {
    events
        .iter()
        .any(|e| matches!(e, Event::ScenarioEventFired { id: x, .. } if x == id))
}

#[test]
fn r_evt_01_turn_trigger_reinforcements_in_own_phase() {
    let reserves = event(
        "reserves",
        Some(A),
        Predicate::Turn { turn: 2 },
        vec![Effect::Reinforcements {
            units: vec![
                unit("tank", A, Hex::new(0, 0)),
                unit("mech", A, Hex::new(2, 3)),
            ],
        }],
    );
    let mut s = start(with_events(vec![reserves]));
    let b_phase = end_phase(&mut s);
    assert!(!fired(&b_phase, "reserves"), "B's phase is skipped");
    let a_phase = end_phase(&mut s);
    assert!(fired(&a_phase, "reserves"));
    // (0,0) is taken by the infantry: nearest free own hex, lowest (q, r) on ties.
    let tank = s.units().find(|u| u.class == "tank").unwrap();
    assert_eq!(tank.hex.distance(Hex::new(0, 0)), 1);
    assert_eq!(tank.hex, Hex::new(0, -1));
    assert!(tank.ap_halves > 0, "refreshed in the arrival phase");
    assert!(s.unit_at(Hex::new(2, 3)).is_some_and(|u| u.class == "mech"));
    let later = end_phase(&mut s);
    assert!(
        !later
            .iter()
            .any(|e| matches!(e, Event::ScenarioEventFired { .. })),
        "fires once"
    );
}

#[test]
fn r_evt_01_mpp_nm_and_message() {
    let ev = event(
        "airlift",
        None,
        Predicate::Turn { turn: 1 },
        vec![
            Effect::Mpp {
                side: A,
                amount: 15,
            },
            Effect::Nm {
                side: B,
                change: -7,
            },
            Effect::Message {
                key: "event.test".into(),
            },
        ],
    );
    let (s, events) =
        GameState::new(std::sync::Arc::new(common::data()), with_events(vec![ev])).unwrap();
    assert!(events.contains(&Event::MppChanged {
        side: A,
        amount: 15,
        total: 15
    }));
    assert!(events.contains(&Event::NationalMorale {
        side: B,
        change: -7,
        value: 93,
        reason: NmReason::ScenarioEvent {
            id: "airlift".into()
        },
    }));
    assert!(events.contains(&Event::Message {
        key: "event.test".into()
    }));
    assert_eq!(s.side(A).unwrap().mpp, 15);
}

#[test]
fn r_evt_01_ceasefire_moves_earlier() {
    let ev = event(
        "pressure",
        None,
        Predicate::Turn { turn: 2 },
        vec![Effect::ShiftLastTurn { turns: -1 }],
    );
    let mut sc = with_events(vec![ev]);
    sc.last_turn = Some(4);
    let mut s = start(sc);
    end_phase(&mut s);
    let events = end_phase(&mut s);
    assert!(events.contains(&Event::CeasefireMoved { last_turn: 3 }));
    while s.outcome().is_none() {
        end_phase(&mut s);
    }
    assert_eq!(s.turn(), 3, "the game ends after turn 3");

    // Never earlier than the current turn.
    let ev = event(
        "panic",
        None,
        Predicate::Turn { turn: 2 },
        vec![Effect::ShiftLastTurn { turns: -5 }],
    );
    let mut sc = with_events(vec![ev]);
    sc.last_turn = Some(4);
    let mut s = start(sc);
    end_phase(&mut s);
    end_phase(&mut s);
    assert_eq!(s.last_turn(), Some(2));
}

#[test]
fn r_evt_01_hex_control_trigger_and_conditions() {
    let (map, control) = board();
    let mut sc = setup(map, control, vec![unit("mech", A, Hex::new(2, 0))]);
    let mut ev = event(
        "breakthrough",
        None,
        Predicate::HexControl {
            hex: Hex::new(4, 0),
            side: A,
        },
        vec![Effect::Message { key: "x".into() }],
    );
    ev.conditions = vec![Predicate::Turn { turn: 2 }];
    sc.events = vec![ev];
    let mut s = start(sc);
    s.apply(Command::Move {
        unit: UnitId(1),
        path: vec![Hex::new(3, 0), Hex::new(4, 0)],
    })
    .unwrap();
    let b_phase = end_phase(&mut s);
    assert!(
        !fired(&b_phase, "breakthrough"),
        "condition: not before turn 2"
    );
    let a_phase = end_phase(&mut s);
    assert!(fired(&a_phase, "breakthrough"));
}

#[test]
fn r_evt_01_losses_trigger() {
    let (map, control) = board();
    let mut u = unit("infantry", B, Hex::new(5, 0));
    u.supply = Some(0);
    let mut sc = setup(map, control, vec![u]);
    sc.events = vec![event(
        "bleeding",
        None,
        Predicate::LossesAtLeast { side: B, steps: 1 },
        vec![Effect::Message { key: "x".into() }],
    )];
    let mut s = start(sc);
    let mut all = Vec::new();
    for _ in 0..6 {
        all.extend(end_phase(&mut s));
    }
    assert!(all.iter().any(|e| matches!(e, Event::Attrition { .. })));
    assert!(fired(&all, "bleeding"));
}

/// R-EVT-01: composite triggers and effects on a side's units («приказ об
/// отходе» in «Голанах-67»): morale −20 (not below 0) and entrenchment −2
/// (not below 0) for every ground unit of the side.
#[test]
fn r_evt_01_any_of_trigger_morale_and_entrenchment_effects() {
    let order = ScenarioEvent {
        id: "withdrawal".into(),
        important: false,
        window: None,
        window_group: None,
        repeatable: false,
        phase_of: Some(A),
        trigger: Predicate::AnyOf {
            of: vec![
                Predicate::NmAtMost { side: B, pct: 50 },
                Predicate::Turn { turn: 2 },
            ],
        },
        conditions: vec![],
        effects: vec![
            Effect::UnitsMorale {
                side: B,
                change: -20,
                nation: None,
            },
            Effect::UnitsEntrenchment {
                side: B,
                change: -2,
                nation: None,
            },
            Effect::UnitsReadinessPenalty {
                side: B,
                pct: 15,
                nation: None,
            },
        ],
    };
    let never = ScenarioEvent {
        id: "never".into(),
        important: false,
        window: None,
        window_group: None,
        repeatable: false,
        phase_of: None,
        trigger: Predicate::AllOf {
            of: vec![
                Predicate::Turn { turn: 2 },
                Predicate::NmAtMost { side: B, pct: 50 },
            ],
        },
        conditions: vec![],
        effects: vec![Effect::Message { key: "x".into() }],
    };
    let (map, control) = board();
    let mut dug_in = unit("infantry", B, Hex::new(4, 0));
    dug_in.entrenchment = 2;
    let mut shaken = unit("infantry", B, Hex::new(5, 0));
    shaken.morale_pct = 5; // +10 rest in B's phase, then −20: clamped at 0
    let mut sc = setup(
        map,
        control,
        vec![unit("infantry", A, Hex::new(0, 0)), dug_in, shaken],
    );
    sc.events = vec![order, never];
    let mut s = start(sc);
    end_phase(&mut s); // B's phase of turn 1
    let before = s.unit_at(Hex::new(4, 0)).unwrap().clone();
    let own_before = s.unit_at(Hex::new(0, 0)).unwrap().morale_pct;
    let events = end_phase(&mut s); // A's phase of turn 2: the order fires
    assert!(fired(&events, "withdrawal"));
    assert!(!fired(&events, "never"), "all_of needs every predicate");
    assert!(events.contains(&Event::UnitsMoraleChanged {
        side: B,
        change: -20,
        nation: None,
    }));
    assert!(events.contains(&Event::UnitsEntrenchmentChanged {
        side: B,
        change: -2,
        nation: None,
    }));
    let after = s.unit_at(Hex::new(4, 0)).unwrap();
    assert_eq!(
        i32::from(after.morale_pct),
        i32::from(before.morale_pct) - 20
    );
    assert_eq!(
        i32::from(after.entrenchment),
        (i32::from(before.entrenchment) - 2).max(0)
    );
    assert_eq!(
        s.unit_at(Hex::new(5, 0)).unwrap().morale_pct,
        0,
        "not below 0"
    );
    let own = s.unit_at(Hex::new(0, 0)).unwrap();
    assert!(own.morale_pct >= own_before, "the other side is untouched");
    // Readiness −15 points at once (like fatigue), gone at the start of B's next phase.
    let rules = common::data().rules.readiness.clone();
    let dug_in_now = s.unit_at(Hex::new(4, 0)).unwrap();
    assert_eq!(
        i32::from(dug_in_now.readiness_pct(&rules)),
        i32::from(before.readiness_pct(&rules)) - 15
    );
    assert!(events.contains(&Event::UnitsReadinessPenalty {
        side: B,
        pct: 15,
        nation: None,
    }));
    end_phase(&mut s); // B's phase of turn 2
    assert_eq!(s.unit_at(Hex::new(4, 0)).unwrap().event_penalty_pct, 0);
}

/// R-EVT-01 `supply_at_hex`: the side's hex supply (R-SUP-02) at the hex is
/// at least `min` when the events are checked — the start of a phase, with
/// the state as the previous phase left it.
#[test]
fn r_evt_01_supply_at_hex_trigger() {
    let corridor = event(
        "corridor",
        None,
        Predicate::SupplyAtHex {
            hex: Hex::new(3, 0),
            side: A,
            min: 4,
        },
        vec![Effect::Nm { side: A, change: 3 }],
    );
    let never = event(
        "never",
        None,
        Predicate::SupplyAtHex {
            hex: Hex::new(0, 0),
            side: A,
            min: 11,
        },
        vec![],
    );
    let mut sc = with_events(vec![corridor, never]);
    sc.units.push(unit("infantry", A, Hex::new(2, 0)));
    let mut s = start(sc);
    assert_eq!(s.hex_supply(A).unwrap().get(Hex::new(3, 0)), 0, "B's hex");
    // A takes (3,0); the event fires at the start of the next phase (B's).
    s.apply(Command::Move {
        unit: UnitId(2),
        path: vec![Hex::new(3, 0)],
    })
    .unwrap();
    assert!(s.hex_supply(A).unwrap().get(Hex::new(3, 0)) >= 4);
    let b_phase = end_phase(&mut s);
    assert!(fired(&b_phase, "corridor"));
    assert!(!fired(&b_phase, "never"));
    assert_eq!(s.side(A).unwrap().national_morale_pct, 100, "capped at 100");
}

/// R-EVT-01 `supply_at_hex` below `min`, nested in `all_of`, and loaded from
/// a file: «Котёл у Велена» — Merid's supply in Velen ≥ 8 is the breakthrough.
#[test]
fn r_evt_01_supply_at_hex_loaded_and_nested() {
    use ceasefire_core::scenario::{load_scenario, offset_to_axial};
    let sc = include_str!("../../../data/scenarios/velen/scenario.json");
    let map = include_str!("../../../data/scenarios/velen/map.json");
    let events = include_str!("../../../data/scenarios/velen/events.json");
    let setup = load_scenario(sc, map, Some(events)).expect("scenario parses");
    let relief = setup
        .events
        .iter()
        .find(|e| e.id == "velen_relief_breakthrough")
        .unwrap();
    assert_eq!(
        relief.trigger,
        Predicate::SupplyAtHex {
            hex: offset_to_axial([19, 11]),
            side: A,
            min: 8,
        }
    );
    // B's hex gives A no supply: below `min`, the `all_of` does not hold.
    let low = event(
        "low",
        None,
        Predicate::AllOf {
            of: vec![
                Predicate::Turn { turn: 1 },
                Predicate::SupplyAtHex {
                    hex: Hex::new(3, 0),
                    side: A,
                    min: 1,
                },
            ],
        },
        vec![],
    );
    let mut s = start(with_events(vec![low]));
    assert!(!fired(&end_phase(&mut s), "low"));
}

/// Board with an objective at (3,0), B's hex, worth `income` MPP; A's mech
/// next to it at (2,0) (unit 2).
fn objective_board(events: Vec<ScenarioEvent>, income: u32) -> ScenarioSetup {
    let mut sc = with_events(events);
    sc.units.push(unit("mech", A, Hex::new(2, 0)));
    sc.objectives = vec![ceasefire_core::game::Objective {
        hex: Hex::new(3, 0),
        nm_value: 3,
        vp: 10,
        income,
    }];
    sc
}

fn take_objective(s: &mut GameState) {
    s.apply(Command::Move {
        unit: UnitId(2),
        path: vec![Hex::new(3, 0)],
    })
    .unwrap();
}

fn income_of(events: &[Event], side: ceasefire_core::side::SideId) -> u32 {
    events
        .iter()
        .find_map(|e| match e {
            Event::IncomeReceived {
                side: s, amount, ..
            } if *s == side => Some(*amount),
            _ => None,
        })
        .unwrap()
}

fn changed(id: &str, to_side: Option<ceasefire_core::side::SideId>) -> ScenarioEvent {
    event(
        id,
        None,
        Predicate::ControlChanged {
            hex: Hex::new(3, 0),
            to_side,
        },
        vec![],
    )
}

/// R-EVT-01 `control_changed`: holds at the start of the phase after the one
/// in which the objective passed from side to side; `to_side` filters.
#[test]
fn r_evt_01_control_changed_trigger_and_to_side() {
    let mut s = start(objective_board(
        vec![changed("any", None), changed("to_b", Some(B))],
        0,
    ));
    take_objective(&mut s);
    let b_phase = end_phase(&mut s);
    assert!(fired(&b_phase, "any"), "B → A in A's phase");
    assert!(!fired(&b_phase, "to_b"), "not to B");
}

/// R-EVT-01 `control_changed`: a first capture of a hex nobody held is not a
/// change of owner.
#[test]
fn r_evt_01_control_changed_not_from_nobody() {
    let mut sc = objective_board(vec![changed("any", None)], 0);
    sc.control.remove(&Hex::new(3, 0));
    let mut s = start(sc);
    take_objective(&mut s);
    assert_eq!(s.controller(Hex::new(3, 0)), Some(A));
    assert!(!fired(&end_phase(&mut s), "any"));
}

/// R-EVT-01 `objective_income_mod` (R-ECO-01): the captured objective gives
/// income × mult in the next `phases` phases of its owner, then full income.
#[test]
fn r_evt_01_objective_income_mod_owner_phases() {
    let mut burning = changed("burning", None);
    burning.effects = vec![Effect::ObjectiveIncomeMod {
        hex: Hex::new(3, 0),
        mult: 0.0,
        phases: 2,
    }];
    let mut s = start(objective_board(vec![burning], 5));
    take_objective(&mut s);
    let b1 = end_phase(&mut s);
    assert!(fired(&b1, "burning"));
    assert_eq!(income_of(&b1, B), 0);
    assert_eq!(
        s.income_mod(Hex::new(3, 0)).unwrap().phases_left,
        2,
        "B does not hold it: no phase spent"
    );
    let a2 = end_phase(&mut s);
    assert_eq!(income_of(&a2, A), 0, "first owner phase: × 0");
    assert!(a2.contains(&Event::ObjectiveIncomeModified {
        hex: Hex::new(3, 0),
        side: A,
        base: 5,
        income: 0,
        phases_left: 1,
    }));
    end_phase(&mut s);
    let a3 = end_phase(&mut s);
    assert_eq!(income_of(&a3, A), 0, "second owner phase: × 0");
    assert!(s.income_mod(Hex::new(3, 0)).is_none(), "spent");
    end_phase(&mut s);
    let a4 = end_phase(&mut s);
    assert_eq!(income_of(&a4, A), 5, "full income again");
}

/// R-ECO-01: a fractional multiplier rounds half up.
#[test]
fn r_evt_01_objective_income_mod_rounds_half_up() {
    let half = event(
        "half",
        Some(B),
        Predicate::Turn { turn: 1 },
        vec![Effect::ObjectiveIncomeMod {
            hex: Hex::new(3, 0),
            mult: 0.5,
            phases: 1,
        }],
    );
    // B holds the objective (income 5): × 0.5 = 2.5 → 3 in B's first phase.
    let mut s = start(objective_board(vec![half], 5));
    let b1 = end_phase(&mut s);
    assert_eq!(income_of(&b1, B), 3);
    end_phase(&mut s);
    let b2 = end_phase(&mut s);
    assert_eq!(income_of(&b2, B), 5);
}

/// Firings `(important, first)` of a repeatable event «any» (its objective
/// changes hands twice) and of «other» (turn 2), both important and sharing a
/// window title, in an optional `window_group`: «any» in B's phase 1, «any»
/// and «other» in A's phase 2, «any» in B's phase 2.
fn first_firings(group: Option<&str>) -> [Option<(bool, bool)>; 4] {
    let mut any = changed("any", None);
    any.important = true;
    any.repeatable = true;
    any.window = Some("event.burning.title".into());
    any.window_group = group.map(Into::into);
    let mut other = event("other", Some(A), Predicate::Turn { turn: 2 }, vec![]);
    other.important = true;
    other.window = Some("event.burning.title".into());
    other.window_group = group.map(Into::into);
    let mut sc = objective_board(vec![any, other], 0);
    sc.units.push(unit("tank", B, Hex::new(5, 0)));
    let mut s = start(sc);
    let fired = |events: &[Event], id: &str| {
        events.iter().find_map(|e| match e {
            Event::ScenarioEventFired {
                id: x,
                important,
                first,
                ..
            } if x == id => Some((*important, *first)),
            _ => None,
        })
    };
    // A's mech takes (3,0) and moves on; B's tank retakes it.
    s.apply(Command::Move {
        unit: UnitId(2),
        path: vec![Hex::new(3, 0), Hex::new(3, -1)],
    })
    .unwrap();
    let b1 = end_phase(&mut s);
    s.apply(Command::Move {
        unit: UnitId(3),
        path: vec![Hex::new(4, 0), Hex::new(3, 0)],
    })
    .unwrap();
    assert_eq!(s.controller(Hex::new(3, 0)), Some(B));
    let a2 = end_phase(&mut s);
    let b2 = end_phase(&mut s);
    [
        fired(&b1, "any"),
        fired(&a2, "any"),
        fired(&a2, "other"),
        fired(&b2, "any"),
    ]
}

/// R-EVT-01 `repeatable` and R-UI-07 (designer, 2026-11-29): a repeatable
/// event fires at every change of owner; the core reports `important` as in
/// the data and, without `window_group`, `first` only on the first firing of
/// each event id — two events sharing a window title each get their own first
/// firing (the client shows the window once per id).
#[test]
fn r_evt_01_repeatable_first_firing_per_id() {
    let [b1, a2, a2_other, b2] = first_firings(None);
    assert_eq!(b1, Some((true, true)), "first firing");
    assert_eq!(
        a2,
        Some((true, false)),
        "fires again: important as in the data, not the first"
    );
    assert_eq!(
        a2_other,
        Some((true, true)),
        "same window title, another id: its own first firing"
    );
    assert_eq!(b2, None, "no change, no firing");
}

/// R-EVT-01 `window_group`, R-UI-07 (designer, 2026-11-29): events of one
/// group share the first firing — only the event of the group that fired
/// first in the game is `first`; later firings of any of them are not.
#[test]
fn r_evt_01_window_group_first_firing_per_group() {
    let [b1, a2, a2_other, b2] = first_firings(Some("burning"));
    assert_eq!(b1, Some((true, true)), "the group's first firing");
    assert_eq!(a2, Some((true, false)));
    assert_eq!(
        a2_other,
        Some((true, false)),
        "another event of the group: not the first"
    );
    assert_eq!(b2, None);
}

/// R-EVT-01: `window_group` loads from `events.json`; an empty one is refused.
#[test]
fn r_evt_01_window_group_loaded_and_validated() {
    use ceasefire_core::scenario::load_scenario;
    let sc = include_str!("../../../data/scenarios/velen/scenario.json");
    let map = include_str!("../../../data/scenarios/velen/map.json");
    let ev = |group: &str| {
        format!(
            r#"{{"events": [{{"id": "e", "important": true, "window_group": "{group}",
                "trigger": {{"kind": "turn", "turn": 2}}, "effects": []}}]}}"#
        )
    };
    let setup = load_scenario(sc, map, Some(&ev("fields"))).expect("parses");
    assert_eq!(setup.events[0].window_group.as_deref(), Some("fields"));
    assert!(load_scenario(sc, map, Some(&ev(" "))).is_err());
    // Real data: the four burning fields of «Нефтяная развязка» share one window.
    let oil = load_scenario(
        include_str!("../../../data/scenarios/oil_junction/scenario.json"),
        include_str!("../../../data/scenarios/oil_junction/map.json"),
        Some(include_str!(
            "../../../data/scenarios/oil_junction/events.json"
        )),
    )
    .expect("parses");
    let burning: Vec<_> = oil
        .events
        .iter()
        .filter(|e| e.id.starts_with("oil_junction_fields_burning_"))
        .collect();
    assert_eq!(burning.len(), 4);
    assert!(burning
        .iter()
        .all(|e| e.window_group.as_deref() == Some("oil_fields_burning")));
}

/// R-EVT-01: `control_changed`, `objective_income_mod`, `repeatable` and the
/// window title load from `events.json`; their hexes must be objectives.
#[test]
fn r_evt_01_control_changed_loaded_and_validated() {
    use ceasefire_core::scenario::{load_scenario, offset_to_axial, validate, ScenarioIssue};
    let sc = include_str!("../../../data/scenarios/velen/scenario.json");
    let map = include_str!("../../../data/scenarios/velen/map.json");
    let events = r#"{"events": [
        {"id": "burn", "important": true, "repeatable": true,
         "window": {"title": "event.t", "text": "event.x"},
         "trigger": {"kind": "control_changed", "hex": [19, 11], "to_side": 1},
         "effects": [{"kind": "objective_income_mod", "hex": [19, 11], "mult": 0, "phases": 4}]},
        {"id": "bad", "trigger": {"kind": "control_changed", "hex": [0, 0]},
         "effects": [{"kind": "objective_income_mod", "hex": [0, 0], "mult": 0.5, "phases": 1}]}
    ]}"#;
    let setup = load_scenario(sc, map, Some(events)).expect("parses");
    let burn = &setup.events[0];
    assert!(burn.repeatable);
    assert_eq!(burn.window.as_deref(), Some("event.t"));
    assert_eq!(
        burn.trigger,
        Predicate::ControlChanged {
            hex: offset_to_axial([19, 11]),
            to_side: Some(B),
        }
    );
    assert_eq!(
        burn.effects,
        vec![Effect::ObjectiveIncomeMod {
            hex: offset_to_axial([19, 11]),
            mult: 0.0,
            phases: 4,
        }]
    );
    let issues = validate(&common::data(), &setup);
    let not_objective = issues
        .iter()
        .filter(|i| matches!(i, ScenarioIssue::EventHexNotObjective { event, hex } if event == "bad" && *hex == [0, 0]))
        .count();
    assert_eq!(not_objective, 2, "trigger and effect: {issues:?}");
    let negative = events.replace("\"mult\": 0.5", "\"mult\": -1");
    assert!(load_scenario(sc, map, Some(&negative)).is_err());
}

/// R-UI-02: `map_objects` load from `scenario.json`; off-map ones are issues.
#[test]
fn r_ui_02_map_objects_loaded_and_validated() {
    use ceasefire_core::scenario::{load_map, load_map_objects, validate_map_objects, MapObject};
    let map = include_str!("../../../data/scenarios/velen/map.json");
    let sc = r#"{"map_objects": [
        {"hex": [3, 4], "sprite": "obj_oil_field"},
        {"hex": [999, 0], "sprite": "obj_oil_field", "state": "burning"}
    ]}"#;
    let objects = load_map_objects(sc).unwrap();
    assert_eq!(
        objects[0],
        MapObject {
            hex: [3, 4],
            sprite: "obj_oil_field".into(),
            state: None
        }
    );
    assert_eq!(objects[1].state.as_deref(), Some("burning"));
    let (hex_map, _) = load_map(map).unwrap();
    let issues = validate_map_objects(&hex_map, &objects);
    assert_eq!(issues.len(), 1);
    assert!(
        load_map_objects(r#"{"map_objects": [{"hex": [0, 0], "sprite": "x", "size": 2}]}"#)
            .is_err()
    );
    assert!(load_map_objects("{}").unwrap().is_empty());
}

/// R-EVT-01, «Нефтяная развязка» (decision 2026-11-29): a field burns only
/// when it passes from one side to the other. Taking a neutral field first
/// does not set it on fire; the enemy retaking it does — 0 MPP for 4 owner
/// phases.
#[test]
fn r_evt_01_field_burns_only_side_to_side() {
    let mut burning = changed("burning", None);
    burning.repeatable = true;
    burning.effects = vec![Effect::ObjectiveIncomeMod {
        hex: Hex::new(3, 0),
        mult: 0.0,
        phases: 4,
    }];
    let mut sc = objective_board(vec![burning], 5);
    sc.control.remove(&Hex::new(3, 0));
    sc.units.push(unit("mech", B, Hex::new(5, 0)));
    let mut s = start(sc);
    // A takes the neutral field and steps back.
    take_objective(&mut s);
    s.apply(Command::Move {
        unit: UnitId(2),
        path: vec![Hex::new(2, 0)],
    })
    .unwrap();
    assert_eq!(s.controller(Hex::new(3, 0)), Some(A));
    let b_phase = end_phase(&mut s);
    assert!(!fired(&b_phase, "burning"), "nobody → A: no fire");
    assert!(s.income_mod(Hex::new(3, 0)).is_none());
    // B retakes it: A → B sets it on fire.
    s.apply(Command::Move {
        unit: UnitId(3),
        path: vec![Hex::new(4, 0), Hex::new(3, 0)],
    })
    .unwrap();
    assert_eq!(s.controller(Hex::new(3, 0)), Some(B));
    let a_phase = end_phase(&mut s);
    assert!(fired(&a_phase, "burning"), "A → B: the field burns");
    assert_eq!(s.income_mod(Hex::new(3, 0)).unwrap().phases_left, 4);
}

/// The four oil fields of data/scenarios/oil_junction burn by this rule:
/// each starts neutral, its event is a repeatable `control_changed` without
/// `to_side` and sets its income × 0 for 4 owner phases.
#[test]
fn r_evt_01_oil_junction_fields_burn_by_control_changed() {
    let dir =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/scenarios/oil_junction");
    let read = |f: &str| std::fs::read_to_string(dir.join(f)).unwrap();
    let events: serde_json::Value = serde_json::from_str(&read("events.json")).unwrap();
    let list = events
        .get("events")
        .unwrap_or(&events)
        .as_array()
        .unwrap()
        .clone();
    let burning: Vec<_> = list
        .iter()
        .filter(|e| {
            e["id"]
                .as_str()
                .unwrap()
                .starts_with("oil_junction_fields_burning")
        })
        .collect();
    assert_eq!(burning.len(), 4);
    let map: serde_json::Value = serde_json::from_str(&read("map.json")).unwrap();
    let control = map["control"].as_array().unwrap();
    for e in burning {
        assert_eq!(e["repeatable"], true);
        assert_eq!(e["trigger"]["kind"], "control_changed");
        assert!(e["trigger"].get("to_side").is_none());
        let hex = &e["trigger"]["hex"];
        let eff = &e["effects"][0];
        assert_eq!(eff["kind"], "objective_income_mod");
        assert_eq!(&eff["hex"], hex);
        assert_eq!(eff["mult"].as_f64(), Some(0.0));
        assert_eq!(eff["phases"], 4);
        let (col, row) = (
            hex[0].as_u64().unwrap() as usize,
            hex[1].as_u64().unwrap() as usize,
        );
        let owner = control[row].as_str().unwrap().as_bytes()[col];
        assert_eq!(owner, b'.', "field {hex} starts neutral");
    }
}
