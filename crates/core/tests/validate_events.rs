//! Stage 6 step 5: `scenario::validate_events` — events and decisions checked
//! without starting a game, each problem typed and named by its record, so the
//! editor can show it at the event (R-EVT-01, R-EVT-02).

mod common;

use ceasefire_core::scenario::{load_scenario, validate, validate_events, ScenarioIssue};

/// Golan-67 (start turn 1, last turn 4) with the given `events.json`.
fn issues(events: &str) -> Vec<ScenarioIssue> {
    let scenario = common::data_str("scenarios/golan67/scenario.json");
    let map = common::data_str("scenarios/golan67/map.json");
    let setup = load_scenario(scenario, map, Some(events)).expect("loads");
    let only = validate_events(&common::data(), &setup);
    // The same issues are part of the full check.
    let all = validate(&common::data(), &setup);
    for i in &only {
        assert!(all.contains(i), "{i:?} missing from validate()");
    }
    only
}

fn event(id: &str, trigger: &str, effects: &str) -> String {
    format!(r#"{{"id": "{id}", "trigger": {trigger}, "effects": [{effects}]}}"#)
}

fn file(events: &[String], decisions: &str) -> String {
    format!(
        r#"{{"events": [{}], "decisions": [{decisions}]}}"#,
        events.join(",")
    )
}

#[test]
fn r_evt_01_golan67_and_a_clean_reinforcement_event_have_no_issues() {
    let golan = common::data_str("scenarios/golan67/events.json");
    assert_eq!(issues(golan), vec![]);
    let e = event(
        "reserves",
        r#"{"kind": "turn", "turn": 3}"#,
        r#"{"kind": "reinforcements", "units": [{"class": "tank", "side": 0, "hex": [1, 14], "morale_pct": 80}]}"#,
    );
    assert_eq!(issues(&file(&[e], "")), vec![]);
}

#[test]
fn r_evt_01_turn_after_the_end_never_fires() {
    let late = event("late", r#"{"kind": "turn", "turn": 6}"#, "");
    assert_eq!(
        issues(&file(std::slice::from_ref(&late), "")),
        vec![ScenarioIssue::EventTurnAfterEnd {
            event: "late".into(),
            turn: 6,
            last_turn: 4
        }]
    );
    // Nested in all_of, the same; under `not` a turn means «before», no issue.
    let nested = event(
        "nested",
        r#"{"kind": "all_of", "of": [{"kind": "turn", "turn": 5}, {"kind": "not", "of": {"kind": "turn", "turn": 9}}]}"#,
        "",
    );
    assert_eq!(
        issues(&file(&[nested], "")),
        vec![ScenarioIssue::EventTurnAfterEnd {
            event: "nested".into(),
            turn: 5,
            last_turn: 4
        }]
    );
    // A later date set or shifted by an event keeps it reachable.
    let shift = event(
        "longer",
        r#"{"kind": "turn", "turn": 2}"#,
        r#"{"kind": "shift_last_turn", "turns": 2}"#,
    );
    assert_eq!(issues(&file(&[late, shift], "")), vec![]);
}

#[test]
fn r_evt_02_decision_turns_in_order_and_before_the_end() {
    let d = |from: u32, until: &str| {
        format!(
            r#"{{"id": "d", "side": 0, "title": "t", "text": "x", "from_turn": {from}{until}, "effects": []}}"#
        )
    };
    assert_eq!(issues(&file(&[], &d(2, r#", "until_turn": 3"#))), vec![]);
    assert_eq!(
        issues(&file(&[], &d(3, r#", "until_turn": 2"#))),
        vec![ScenarioIssue::DecisionTurns {
            id: "d".into(),
            from_turn: 3,
            until_turn: 2
        }]
    );
    assert_eq!(
        issues(&file(&[], &d(7, ""))),
        vec![ScenarioIssue::EventTurnAfterEnd {
            event: "d".into(),
            turn: 7,
            last_turn: 4
        }]
    );
}

#[test]
fn r_evt_01_effects_name_what_the_scenario_has() {
    let effects = [
        // No exit zone of side 1 in Golan-67.
        r#"{"kind": "open_exits", "side": 1}"#,
        // No unit of side 1 by that name.
        r#"{"kind": "withdraw_unit", "side": 1, "name": "formation.nobody"}"#,
        // No bridge or ferry on that side.
        r#"{"kind": "destroy_bridge", "a": [0, 0], "b": [1, 0]}"#,
        // The date set before the start.
        r#"{"kind": "set_last_turn", "turn": 0}"#,
        // A ground reinforcement on mountains without a pass.
        r#"{"kind": "reinforcements", "units": [{"class": "infantry", "side": 0, "hex": [3, 0], "morale_pct": 80}]}"#,
    ];
    let e = event("fx", r#"{"kind": "turn", "turn": 2}"#, &effects.join(","));
    assert_eq!(
        issues(&file(&[e], "")),
        vec![
            ScenarioIssue::EventNoExits {
                event: "fx".into(),
                side: 1
            },
            ScenarioIssue::EventUnknownUnit {
                event: "fx".into(),
                name: "formation.nobody".into()
            },
            ScenarioIssue::EventNoCrossing {
                event: "fx".into(),
                a: [0, 0],
                b: [1, 0]
            },
            ScenarioIssue::EventSetTurnBeforeStart {
                event: "fx".into(),
                turn: 0,
                start_turn: 1
            },
            ScenarioIssue::EventHexImpassable {
                event: "fx".into(),
                hex: [3, 0]
            },
        ]
    );
    // A unit that arrives by an event can be withdrawn by another.
    let arrive = event(
        "arrive",
        r#"{"kind": "turn", "turn": 2}"#,
        r#"{"kind": "reinforcements", "units": [{"class": "tank", "side": 1, "hex": [12, 6], "morale_pct": 80, "name": "formation.late"}]}"#,
    );
    let leave = event(
        "leave",
        r#"{"kind": "turn", "turn": 3}"#,
        r#"{"kind": "withdraw_unit", "side": 1, "name": "formation.late"}"#,
    );
    assert_eq!(issues(&file(&[arrive, leave], "")), vec![]);
}

#[test]
fn r_evt_01_empty_any_of_or_all_of_is_an_error() {
    let e = event(
        "empty",
        r#"{"kind": "any_of", "of": [{"kind": "all_of", "of": []}]}"#,
        "",
    );
    assert_eq!(
        issues(&file(&[e], "")),
        vec![ScenarioIssue::EventEmptyGroup {
            event: "empty".into()
        }]
    );
}

#[test]
fn r_evt_01_every_scenario_passes() {
    let dir = common::repo_root().join("data/scenarios");
    let mut n = 0;
    for entry in std::fs::read_dir(&dir).expect("scenarios") {
        let path = entry.expect("entry").path();
        if !path.join("events.json").is_file() {
            continue;
        }
        let read = |f: &str| std::fs::read_to_string(path.join(f)).expect("read");
        let (scenario, map, events) =
            (read("scenario.json"), read("map.json"), read("events.json"));
        let setup = load_scenario(&scenario, &map, Some(&events)).expect("loads");
        assert_eq!(
            validate_events(&common::data(), &setup),
            vec![],
            "{}",
            path.display()
        );
        n += 1;
    }
    assert!(n >= 18, "{n}");
}
