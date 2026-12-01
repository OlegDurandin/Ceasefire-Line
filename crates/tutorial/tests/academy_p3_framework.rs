//! R-TUT-02/R-EVT-02/R-ECO-03: actual decisions and reinforcement arrivals.
mod common;
use ceasefire_core::game::{Command, GameState};
use ceasefire_core::scenario::load_scenario;
use ceasefire_tutorial::{Lesson, Tracker};
use common::{read, root};

fn fixture() -> GameState {
    let dir = root().join("scenarios/academy_08_iran82");
    let mut v: serde_json::Value = serde_json::from_str(&read(&dir.join("scenario.json"))).unwrap();
    v["sides"][0]["mpp"] = 100.into();
    v["sides"][0]["purchase_limits"] = serde_json::json!({"infantry":1});
    v["sources"][0]["hex"] = serde_json::json!([0, 11]);
    let events = r#"{"events":[],"decisions":[{"id":"contact","side":0,"title":"title","text":"text","effects":[{"kind":"message","key":"acknowledged"}]}]}"#;
    let setup = load_scenario(&v.to_string(), &read(&dir.join("map.json")), Some(events)).unwrap();
    GameState::new(common::data(), setup).unwrap().0
}
fn lesson(steps: &str) -> Lesson {
    Lesson::from_json(&format!(r#"{{"block":"academy","order":11,"name":"name","about":"about","summary":"summary","steps":{steps}}}"#)).unwrap()
}
#[test]
fn r_tut_02_actual_decision_is_stateful_and_validated() {
    let mut s = fixture();
    let l = lesson(
        r#"[{"id":"decision","text":"text","done":{"type":"decision_taken","id":"contact"}}]"#,
    );
    l.check(&s).unwrap();
    let bad = lesson(
        r#"[{"id":"decision","text":"text","done":{"type":"decision_taken","id":"missing"}}]"#,
    );
    assert!(bad.check(&s).is_err());
    let mut t = Tracker::new(l.clone(), &s);
    assert!(!t.finished());
    assert!(s
        .apply(Command::TakeDecision {
            id: "missing".into()
        })
        .is_err());
    assert!(t.evaluate(&s).is_empty());
    let e = s
        .apply(Command::TakeDecision {
            id: "contact".into(),
        })
        .unwrap();
    assert_eq!(t.observe(&s, &e), ["decision"]);
    assert!(
        Tracker::new(l, &s).finished(),
        "replayed state retains the taken decision"
    );
}
#[test]
fn r_tut_02_bought_is_not_arrived() {
    let mut s = fixture();
    let l = lesson(
        r#"[{"id":"buy","text":"text","done":{"type":"action","kind":"bought"}},{"id":"arrival","text":"text","done":{"type":"action","kind":"arrived"}}]"#,
    );
    let mut t = Tracker::new(l, &s);
    let e = s
        .apply(Command::Purchase {
            class: "infantry".into(),
            at: None,
        })
        .unwrap();
    assert_eq!(t.observe(&s, &e), ["buy"]);
    assert!(!t.finished(), "a paid order is not a unit on the map");
    for _ in 0..4 {
        let e = s.apply(Command::EndPhase).unwrap();
        t.observe(&s, &e);
    }
    assert!(t.finished(), "actual UnitArrived passes the arrival step");
}
#[test]
fn r_tut_02_out_of_order_actions_complete_step_aliases_once() {
    let mut s = fixture();
    let l=Lesson::from_json(r#"{"block":"academy","order":11,"name":"name","about":"about","summary":"summary","objectives":[{"id":"buy","text":"buy","done":{"type":"action","kind":"bought"}},{"id":"arrival","text":"arrival","done":{"type":"action","kind":"arrived"}}],"steps":[{"id":"inspect","text":"text","done":{"type":"unit_selected","unit":1}},{"id":"buy","text":"buy","done":{"type":"objective_done","id":"buy"}},{"id":"arrival","text":"arrival","done":{"type":"objective_done","id":"arrival"}}]}"#).unwrap();
    l.check(&s).unwrap();
    let mut t = Tracker::new(l.clone(), &s);
    let e = s
        .apply(Command::Purchase {
            class: "infantry".into(),
            at: None,
        })
        .unwrap();
    t.observe(&s, &e);
    for _ in 0..4 {
        let e = s.apply(Command::EndPhase).unwrap();
        t.observe(&s, &e);
    }
    assert!(!t.finished());
    let passed = t.set_facts(
        &s,
        ceasefire_tutorial::ClientFacts {
            selected: Some(1),
            ..Default::default()
        },
    );
    assert_eq!(passed, ["inspect", "buy", "arrival"]);
    assert!(t.finished());
    let mut bad = l.clone();
    bad.steps[1].done = ceasefire_tutorial::Condition::ObjectiveDone { id: "typo".into() };
    assert!(bad.check(&s).is_err());
    let mut bad = l;
    bad.objectives[0].done = ceasefire_tutorial::Condition::ObjectiveDone {
        id: "arrival".into(),
    };
    assert!(
        bad.check(&s).is_err(),
        "objectives must observe real actions, not alias one another"
    );
}
