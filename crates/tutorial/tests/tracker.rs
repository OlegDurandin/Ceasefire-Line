//! R-TUT-02, R-TUT-03, R-TUT-04: step conditions on the game state, the
//! core's events and the client's facts; skipping; failure texts.

mod common;

use ceasefire_core::game::{Command, GameState, UnitId};
use ceasefire_core::scenario::offset_to_axial;
use ceasefire_tutorial::{ClientFacts, Lesson, Tracker};
use common::game;

fn lesson(steps: &str) -> Lesson {
    Lesson::from_json(&format!(
        r#"{{ "block": "basics", "order": 9, "name": "n", "about": "a", "summary": "s", "steps": {steps} }}"#
    ))
    .expect("lesson")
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
    let mut s = game("tut_1");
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
    let mut s = game("tut_1");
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
    let s = game("tut_3");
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
    let s = game("tut_2");
    let l = lesson(
        r#"[ { "id": "x", "text": "t", "done": { "type": "all", "of": [
                { "type": "hex_control", "hex": [1, 5] },
                { "type": "hex_control", "hex": [11, 2], "side": 1 },
                { "type": "supply", "hex": [1, 5], "at_least": 8 },
                { "type": "supply", "hex": [11, 2], "at_most": 0 },
                { "type": "unit_on_terrain", "unit": 1, "terrain": "city" },
                { "type": "not", "of": { "type": "in_enemy_zoc" } },
                { "type": "turn_at_least", "turn": 1 },
                { "type": "any", "of": [ { "type": "phase_ended" }, { "type": "unit_in_hex", "unit": 1, "hex": [1, 5] } ] }
             ] } } ]"#,
    );
    let t = Tracker::new(l, &s);
    assert!(t.finished(), "all predicates hold at the start of lesson 2");
}

#[test]
fn r_tut_02_combat_outcomes_and_on_fail() {
    // Lesson 2's tank against entrenched infantry of strength 8: it holds.
    let mut s = game("tut_2");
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

#[test]
fn r_tut_03_skip_moves_on_and_is_reported() {
    let s = game("tut_1");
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
    let s = game("tut_1");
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
    assert!(Lesson::from_json(r#"{ "block": "basics", "order": 1, "name": "n", "about": "a", "summary": "s", "steps": [ { "id": "a", "text": "t", "done": { "type": "phase_ended", "extra": 1 } } ] }"#).is_err());
}

/// R-SUP-05: the unit's own supply (not the hex's) — lesson 5's target starts at 6.
#[test]
fn r_tut_02_unit_supply_is_the_units() {
    let s = game("tut_5");
    let l = lesson(
        r#"[ { "id": "a", "text": "t", "done": { "type": "unit_supply", "unit": 4, "at_least": 6, "at_most": 6 } },
             { "id": "b", "text": "t", "done": { "type": "unit_supply", "unit": 4, "at_most": 0 } } ]"#,
    );
    let t = Tracker::new(l, &s);
    assert_eq!(t.status(&s).id.as_deref(), Some("b"));
}

/// R-HQ-01: attachment is read from the state; it is recalculated only at
/// the start of the side's own phase.
#[test]
fn r_tut_02_attached_waits_for_the_own_phase() {
    let mut s = game("tut_6");
    let l = lesson(
        r#"[ { "id": "a", "text": "t", "done": { "type": "attached", "unit": 1, "hq": 3 } },
             { "id": "b", "text": "t", "done": { "type": "attached" } } ]"#,
    );
    let mut t = Tracker::new(l, &s);
    assert!(move_to(&mut s, &mut t, 3, [3, 5]).is_empty());
    assert!(
        apply(&mut s, &mut t, Command::EndPhase).is_empty(),
        "not in the opponent's phase"
    );
    assert_eq!(apply(&mut s, &mut t, Command::EndPhase), ["a", "b"]);
}

/// R-AIR-02: an air battle in the player's sortie is an interception.
#[test]
fn r_tut_02_intercepted_by_an_enemy_fighter() {
    let mut s = game("tut_7");
    let l = lesson(
        r#"[ { "id": "a", "text": "t", "done": { "type": "all", "of": [
                { "type": "action", "kind": "air_strike", "unit": 3 },
                { "type": "intercepted", "unit": 3 } ] } } ]"#,
    );
    let mut t = Tracker::new(l, &s);
    let done = apply(
        &mut s,
        &mut t,
        Command::AirStrike {
            unit: UnitId(3),
            target: UnitId(4),
        },
    );
    assert_eq!(done, ["a"]);
}

/// R-UI-04: the open tab is a client fact, latched for the step.
#[test]
fn r_tut_02_tab_open_is_a_client_fact() {
    let s = game("tut_6");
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
    let mut s = game("tut_1");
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
    let o = s.outcome().expect("the date ends the lesson game");
    let salvera = o.winner == Some(ceasefire_core::side::SideId(1));
    assert!(done.contains(&"over".to_string()));
    assert_eq!(done.contains(&"won".to_string()), salvera, "{o:?}");
}
