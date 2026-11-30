//! R-TUT-02, R-TUT-03, R-TUT-04: step conditions on the game state, the
//! core's events and the client's facts; skipping; failure texts. On the
//! inline test range (`common::range`).

mod common;

use ceasefire_core::game::{Command, GameState, UnitId};
use ceasefire_core::scenario::offset_to_axial;
use ceasefire_tutorial::{ClientFacts, Lesson, Tracker};
use common::range::{self, hqs, unit};
use serde_json::{json, Value};

fn lesson(steps: &str) -> Lesson {
    Lesson::from_json(&format!(
        r#"{{ "block": "academy", "order": 1, "name": "n", "about": "a", "summary": "s", "steps": {steps} }}"#
    ))
    .expect("lesson")
}

/// The range with `units` (ids 1… in order) and both HQs after them.
fn game(units: Vec<Value>) -> GameState {
    let mut all = units;
    all.extend(hqs());
    range::game(all, json!({}))
}

fn none() -> Value {
    json!({})
}

fn apply(s: &mut GameState, t: &mut Tracker, c: Command) -> Vec<String> {
    let events = s.apply(c).expect("command");
    t.observe(s, &events)
}

fn move_to(s: &mut GameState, t: &mut Tracker, unit: u32, to: [i32; 2]) -> Vec<String> {
    let path = s
        .path_to(UnitId(unit), offset_to_axial(to))
        .expect("path")
        .expect("reachable");
    apply(
        s,
        t,
        Command::Move {
            unit: UnitId(unit),
            path,
        },
    )
}

#[test]
fn r_tut_02_unit_in_hex_is_read_from_the_state() {
    let mut s = game(vec![unit("infantry", 0, [1, 5], none())]);
    let l = lesson(
        r#"[ { "id": "a", "text": "t", "done": { "type": "unit_in_hex", "unit": 1, "hex": [4, 5] } },
             { "id": "b", "text": "t", "done": { "type": "unit_in_hex", "hex": [4, 5] } } ]"#,
    );
    let mut t = Tracker::new(l, &s);
    assert_eq!(t.status(&s).index, 0);
    // Any route counts: the condition is the hex, not the clicks.
    let done = move_to(&mut s, &mut t, 1, [4, 5]);
    assert_eq!(done, ["a", "b"], "a state step already true passes at once");
    assert!(t.status(&s).finished);
}

#[test]
fn r_tut_02_events_count_from_the_start_of_the_step() {
    let mut s = game(vec![unit("infantry", 0, [1, 5], none())]);
    let l = lesson(
        r#"[ { "id": "move", "text": "t", "done": { "type": "action", "kind": "moved", "unit": 1 } },
             { "id": "end", "text": "t", "done": { "type": "phase_ended" } },
             { "id": "again", "text": "t", "done": { "type": "action", "kind": "moved" } } ]"#,
    );
    let mut t = Tracker::new(l, &s);
    assert_eq!(move_to(&mut s, &mut t, 1, [3, 5]), ["move"]);
    assert_eq!(apply(&mut s, &mut t, Command::EndPhase), ["end"]);
    // The opponent's phase ends: not the player's; the move of step 1 is
    // not counted again for step 3.
    assert!(apply(&mut s, &mut t, Command::EndPhase).is_empty());
    assert_eq!(t.status(&s).id.as_deref(), Some("again"));
    assert_eq!(move_to(&mut s, &mut t, 1, [5, 5]), ["again"]);
}

#[test]
fn r_tut_02_client_facts_layers_selection_forecast() {
    let s = game(vec![
        unit("tank", 0, [4, 5], none()),
        unit("infantry", 1, [5, 5], json!({ "strength": 4 })),
        unit("infantry", 1, [6, 5], json!({ "strength": 4 })),
    ]);
    let l = lesson(
        r#"[ { "id": "sel", "text": "t", "done": { "type": "unit_selected", "unit": 1 } },
             { "id": "fc", "text": "t", "done": { "type": "forecast_shown", "target": 2 } },
             { "id": "layer", "text": "t", "done": { "type": "layer_on", "layer": "supply" } } ]"#,
    );
    let mut t = Tracker::new(l, &s);
    let facts = |selected, forecast, layers: &[&str]| ClientFacts {
        layers: layers.iter().map(|x| x.to_string()).collect(),
        selected,
        forecast,
        tab: None,
    };
    assert!(
        t.set_facts(&s, facts(Some(2), None, &[])).is_empty(),
        "another unit"
    );
    assert_eq!(t.set_facts(&s, facts(Some(1), None, &[])), ["sel"]);
    // The forecast was on screen once: it counts after the pointer moves on.
    assert!(t.set_facts(&s, facts(Some(1), Some(3), &[])).is_empty());
    t.set_facts(&s, facts(Some(1), Some(2), &[]));
    assert_eq!(t.status(&s).id.as_deref(), Some("layer"));
    t.set_facts(&s, facts(None, None, &["objectives"]));
    assert!(!t.finished());
    assert_eq!(t.set_facts(&s, facts(None, None, &["supply"])), ["layer"]);
}

#[test]
fn r_tut_02_all_any_not_and_state_predicates() {
    let s = game(vec![unit("tank", 0, [1, 5], none())]);
    let l = lesson(
        r#"[ { "id": "x", "text": "t", "done": { "type": "all", "of": [
                { "type": "hex_control", "hex": [1, 5] },
                { "type": "hex_control", "hex": [11, 2], "side": 1 },
                { "type": "not", "of": { "type": "hex_control", "hex": [11, 2] } },
                { "type": "supply", "hex": [1, 5], "at_least": 8 },
                { "type": "supply", "hex": [11, 2], "at_most": 0 },
                { "type": "unit_on_terrain", "unit": 1, "terrain": "city" },
                { "type": "not", "of": { "type": "in_enemy_zoc" } },
                { "type": "turn_at_least", "turn": 1 },
                { "type": "not", "of": { "type": "turn_at_least", "turn": 2 } },
                { "type": "any", "of": [ { "type": "phase_ended" }, { "type": "unit_in_hex", "unit": 1, "hex": [1, 5] } ] }
             ] } } ]"#,
    );
    let t = Tracker::new(l, &s);
    assert!(t.finished(), "all predicates hold at the start");
}

/// R-MOVE-03: `in_enemy_zoc` reads the state — a unit next to an enemy.
#[test]
fn r_tut_02_in_enemy_zoc() {
    let mut s = game(vec![
        unit("tank", 0, [3, 5], none()),
        unit("infantry", 1, [7, 5], none()),
    ]);
    let l = lesson(
        r#"[ { "id": "zoc", "text": "t", "done": { "type": "in_enemy_zoc", "unit": 1 } } ]"#,
    );
    let mut t = Tracker::new(l, &s);
    assert!(!t.finished());
    assert_eq!(move_to(&mut s, &mut t, 1, [6, 5]), ["zoc"]);
}

#[test]
fn r_tut_02_combat_outcomes_and_on_fail() {
    // A tank against entrenched infantry of strength 10 in a fortified hex: it holds.
    let mut s = game(vec![
        unit("tank", 0, [1, 5], none()),
        unit(
            "infantry",
            1,
            [7, 5],
            json!({ "strength": 10, "entrenchment": 3 }),
        ),
    ]);
    let l = lesson(
        r#"[ { "id": "hit", "text": "t", "highlight": { "unit": 2, "ui": "strike" },
               "done": { "type": "combat", "outcome": "retreated", "defender": 2 },
               "on_fail": { "when": { "type": "combat", "outcome": "held", "defender": 2 }, "text": "fail" } } ]"#,
    );
    let mut t = Tracker::new(l, &s);
    move_to(&mut s, &mut t, 1, [6, 5]);
    let st = t.status(&s);
    assert_eq!(
        st.hex,
        Some([7, 5]),
        "a unit highlight pulses the unit's hex"
    );
    assert_eq!(st.ui.as_deref(), Some("strike"));
    assert_eq!(st.failed, None);
    apply(
        &mut s,
        &mut t,
        Command::Attack {
            unit: UnitId(1),
            target: UnitId(2),
        },
    );
    assert_eq!(
        s.unit(UnitId(2)).map(|u| u.hex),
        Some(offset_to_axial([7, 5]))
    );
    let st = t.status(&s);
    assert!(!st.finished);
    assert_eq!(
        st.failed.as_deref(),
        Some("fail"),
        "R-TUT-04: the step explains"
    );
}

/// R-TUT-02 combat records: the attack from place and the n-th attack
/// (`prepared`, `nth`), retreat or destruction, the advance into the
/// vacated hex (`occupied`, action `advanced`) and the tank's breakthrough
/// (R-MOVE-07). Two weak infantry brigades in a row on the highway; a seed
/// where both strikes make the defender leave (each has p ≥ 0.9, see
/// `solution.rs`) — the same game every run.
#[test]
fn r_tut_02_attack_advance_breakthrough() {
    let units = || {
        let mut u = vec![
            unit("tank", 0, [4, 5], none()),
            unit(
                "infantry",
                1,
                [5, 5],
                json!({ "strength": 4, "morale_pct": 70 }),
            ),
            unit(
                "infantry",
                1,
                [6, 5],
                json!({ "strength": 4, "morale_pct": 70 }),
            ),
        ];
        u.extend(hqs());
        u
    };
    let l = lesson(
        r#"[ { "id": "first", "text": "t", "done": { "type": "all", "of": [
                { "type": "action", "kind": "attacked", "unit": 1, "prepared": true },
                { "type": "any", "of": [ { "type": "combat", "outcome": "retreated", "defender": 2 },
                                          { "type": "combat", "outcome": "destroyed", "defender": 2 } ] } ] } },
             { "id": "occupy", "text": "t", "done": { "type": "all", "of": [
                { "type": "action", "kind": "advanced", "unit": 1 },
                { "type": "combat", "outcome": "occupied", "attacker": 1 } ] } },
             { "id": "second", "text": "t", "done": { "type": "all", "of": [
                { "type": "action", "kind": "attacked", "unit": 1, "nth": 2 },
                { "type": "any", "of": [ { "type": "combat", "outcome": "retreated", "defender": 3 },
                                          { "type": "combat", "outcome": "destroyed", "defender": 3 } ] } ] } },
             { "id": "breakthrough", "text": "t", "done": { "type": "combat", "outcome": "breakthrough", "attacker": 1 } } ]"#,
    );
    let vacated = |s: &GameState, id: u32, from: [i32; 2]| {
        s.unit(UnitId(id))
            .is_none_or(|u| u.hex != offset_to_axial(from))
    };
    let run = (1..=200u64).find_map(|seed| {
        let mut s = range::game(units(), json!({ "seed": seed }));
        let mut t = Tracker::new(l.clone(), &s);
        let mut done = Vec::new();
        let attack = |target| Command::Attack {
            unit: UnitId(1),
            target: UnitId(target),
        };
        done.extend(apply(&mut s, &mut t, attack(2)));
        if !vacated(&s, 2, [5, 5]) {
            return None;
        }
        done.extend(apply(&mut s, &mut t, Command::Advance { unit: UnitId(1) }));
        done.extend(apply(&mut s, &mut t, attack(3)));
        if !vacated(&s, 3, [6, 5]) {
            return None;
        }
        done.extend(apply(&mut s, &mut t, Command::Advance { unit: UnitId(1) }));
        Some((done, t.finished()))
    });
    let (done, finished) = run.expect("a seed where both strikes vacate");
    assert_eq!(done, ["first", "occupy", "second", "breakthrough"]);
    assert!(finished);
}

/// R-TUT-02 actions of the economy: reinforcement, purchase, strategic
/// transfer (R-ECO-02, R-MOVE-05).
#[test]
fn r_tut_02_reinforce_buy_transfer() {
    let mut s = game(vec![
        unit("tank", 0, [4, 4], json!({ "strength": 6 })),
        unit("infantry", 0, [0, 5], none()),
    ]);
    let l = lesson(
        r#"[ { "id": "reinforce", "text": "t", "done": { "type": "action", "kind": "reinforced", "unit": 1 } },
             { "id": "buy", "text": "t", "done": { "type": "action", "kind": "bought" } },
             { "id": "transfer", "text": "t", "done": { "type": "action", "kind": "transferred", "unit": 2 } } ]"#,
    );
    let mut t = Tracker::new(l, &s);
    let reinforce = Command::Reinforce {
        unit: UnitId(1),
        steps: 3,
        elite: false,
    };
    assert_eq!(apply(&mut s, &mut t, reinforce), ["reinforce"]);
    let buy = Command::Purchase {
        class: "infantry".into(),
        at: None,
    };
    assert_eq!(apply(&mut s, &mut t, buy), ["buy"]);
    let transfer = Command::Transfer {
        unit: UnitId(2),
        to: offset_to_axial([5, 5]),
    };
    assert_eq!(apply(&mut s, &mut t, transfer), ["transfer"]);
    assert!(t.finished());
}

#[test]
fn r_tut_03_skip_moves_on_and_is_reported() {
    let s = game(vec![unit("infantry", 0, [1, 5], none())]);
    let l = lesson(
        r#"[ { "id": "a", "text": "t", "done": { "type": "phase_ended" } },
             { "id": "b", "text": "t", "done": { "type": "phase_ended" } } ]"#,
    );
    let mut t = Tracker::new(l, &s);
    t.skip(&s);
    let st = t.status(&s);
    assert_eq!((st.index, st.total), (1, 2));
    assert_eq!(st.skipped, ["a"]);
    t.skip(&s);
    assert!(t.status(&s).finished);
    // Past the end: nothing to skip.
    t.skip(&s);
    assert_eq!(t.status(&s).skipped, ["a", "b"]);
}

#[test]
fn r_tut_02_bad_references_are_errors() {
    let s = game(vec![unit("infantry", 0, [1, 5], none())]);
    for (steps, what) in [
        (
            r#"[ { "id": "a", "text": "t", "done": { "type": "unit_selected", "unit": 99 } } ]"#,
            "no unit 99",
        ),
        (
            r#"[ { "id": "a", "text": "t", "done": { "type": "unit_in_hex", "hex": [40, 1] } } ]"#,
            "off the map",
        ),
        (
            r#"[ { "id": "a", "text": "t", "done": { "type": "layer_on", "layer": "fog" } } ]"#,
            "unknown layer",
        ),
        (
            r#"[ { "id": "a", "text": "t", "done": { "type": "tab_open", "tab": "chat" } } ]"#,
            "unknown tab",
        ),
        (
            r#"[ { "id": "a", "text": "t", "done": { "type": "attached", "hq": 42 } } ]"#,
            "no unit 42",
        ),
        (
            r#"[ { "id": "a", "text": "t", "done": { "type": "phase_ended" } }, { "id": "a", "text": "t", "done": { "type": "phase_ended" } } ]"#,
            "duplicate",
        ),
    ] {
        let e = lesson(steps).check(&s).expect_err(what);
        assert!(e.contains(what), "{e}");
    }
    assert!(Lesson::from_json(r#"{ "block": "academy", "order": 1, "name": "n", "about": "a", "summary": "s", "steps": [ { "id": "a", "text": "t", "done": { "type": "phase_ended", "extra": 1 } } ] }"#).is_err());
    // The old «Обучение» blocks are gone (designer decision 2026-11-30).
    assert!(Lesson::from_json(r#"{ "block": "basics", "order": 1, "name": "n", "about": "a", "summary": "s", "steps": [ { "id": "a", "text": "t", "done": { "type": "phase_ended" } } ] }"#).is_err());
}

/// R-SUP-05: the unit's own supply, not the player's supply in its hex — an
/// enemy brigade in its own territory is supplied, the hex is not the
/// player's.
#[test]
fn r_tut_02_unit_supply_is_the_units() {
    let s = game(vec![
        unit("tank", 0, [3, 5], none()),
        unit("infantry", 1, [8, 5], none()),
    ]);
    let v = s.unit(UnitId(2)).expect("infantry").supply;
    assert!(v > 0, "the enemy brigade is supplied ({v})");
    let l = lesson(&format!(
        r#"[ {{ "id": "a", "text": "t", "done": {{ "type": "all", "of": [
                {{ "type": "unit_supply", "unit": 2, "at_least": {v}, "at_most": {v} }},
                {{ "type": "supply", "hex": [8, 5], "at_most": 0 }} ] }} }},
             {{ "id": "b", "text": "t", "done": {{ "type": "unit_supply", "unit": 2, "at_least": {} }} }} ]"#,
        v + 1
    ));
    let t = Tracker::new(l, &s);
    assert_eq!(t.status(&s).id.as_deref(), Some("b"));
}

/// R-HQ-01: attachment is read from the state; it is recalculated only at
/// the start of the side's own phase.
#[test]
fn r_tut_02_attached_waits_for_the_own_phase() {
    // Unit 2 is the player's HQ at (0,9), six hexes from the tank: too far.
    let mut s = game(vec![unit("tank", 0, [5, 5], none())]);
    assert_eq!(s.unit(UnitId(1)).and_then(|u| u.attached_hq), None);
    let l = lesson(
        r#"[ { "id": "a", "text": "t", "done": { "type": "attached", "unit": 1, "hq": 2 } },
             { "id": "b", "text": "t", "done": { "type": "attached" } } ]"#,
    );
    let mut t = Tracker::new(l, &s);
    assert!(move_to(&mut s, &mut t, 2, [1, 6]).is_empty());
    assert!(
        apply(&mut s, &mut t, Command::EndPhase).is_empty(),
        "not in the opponent's phase"
    );
    assert_eq!(apply(&mut s, &mut t, Command::EndPhase), ["a", "b"]);
}

/// R-AIR-02: an air battle in the player's sortie is an interception.
#[test]
fn r_tut_02_intercepted_by_an_enemy_fighter() {
    let mut s = game(vec![
        unit("strike", 0, [1, 5], none()),
        unit("infantry", 1, [7, 5], json!({ "entrenchment": 1 })),
        unit("fighter", 1, [10, 5], json!({ "strength": 6 })),
    ]);
    let l = lesson(
        r#"[ { "id": "a", "text": "t", "done": { "type": "all", "of": [
                { "type": "action", "kind": "air_strike", "unit": 1 },
                { "type": "intercepted", "unit": 1 } ] } } ]"#,
    );
    let mut t = Tracker::new(l, &s);
    let done = apply(
        &mut s,
        &mut t,
        Command::AirStrike {
            unit: UnitId(1),
            target: UnitId(2),
        },
    );
    assert_eq!(done, ["a"]);
}

/// R-UI-04: the open tab is a client fact, latched for the step.
#[test]
fn r_tut_02_tab_open_is_a_client_fact() {
    let s = game(vec![unit("tank", 0, [1, 5], none())]);
    let l = lesson(
        r#"[ { "id": "a", "text": "t", "done": { "type": "all", "of": [
                { "type": "tab_open", "tab": "reports" },
                { "type": "layer_on", "layer": "objectives" } ] } } ]"#,
    );
    let mut t = Tracker::new(l, &s);
    let tab = |tab: &str, layers: &[&str]| ClientFacts {
        layers: layers.iter().map(|x| x.to_string()).collect(),
        tab: Some(tab.to_string()),
        ..ClientFacts::default()
    };
    assert!(t.set_facts(&s, tab("purchases", &[])).is_empty());
    assert!(t.set_facts(&s, tab("reports", &[])).is_empty());
    // The reports were on screen: back on the map, the layer completes it.
    assert_eq!(t.set_facts(&s, tab("map", &["objectives"])), ["a"]);
}

/// R-NM-02: «партия окончена» and «победа стороны» read the outcome.
#[test]
fn r_tut_02_game_over_and_won() {
    let mut s = game(vec![unit("tank", 0, [1, 5], none())]);
    let l = lesson(
        r#"[ { "id": "over", "text": "t", "done": { "type": "game_over" } },
             { "id": "won", "text": "t", "done": { "type": "won", "side": 1 } } ]"#,
    );
    let mut t = Tracker::new(l, &s);
    let mut done = Vec::new();
    for _ in 0..40 {
        if s.outcome().is_some() {
            break;
        }
        done.extend(apply(&mut s, &mut t, Command::EndPhase));
    }
    let o = s.outcome().expect("the date ends the game");
    let salvera = o.winner == Some(ceasefire_core::side::SideId(1));
    assert!(done.contains(&"over".to_string()));
    assert_eq!(done.contains(&"won".to_string()), salvera, "{o:?}");
}
