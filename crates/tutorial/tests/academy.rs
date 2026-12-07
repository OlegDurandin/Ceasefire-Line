//! R-ACAD-01…07: the «Академия командования» — the catalog
//! (`data/academy.json`), its playable lessons, step triggers and actions,
//! objectives, hint modes and locks, the lesson result, resuming.

mod common;

use ceasefire_core::game::{Command, GameState, UnitId};
use ceasefire_core::prob::hits_distribution;
use ceasefire_core::scenario::offset_to_axial;
use ceasefire_tutorial::academy::{source_id, Academy, LessonStatus, MODULES};
use ceasefire_tutorial::{solution, Block, Grade, HintMode, Lesson, Opponent, Solution, Tracker};
use common::{game, lesson, read, root};

const LESSON_01: &str = "academy_01_cyprus74";

/// R-TUT-05: lesson 02's real map and solution complete every objective.
#[test]
fn r_tut_05_korea50_solution_is_excellent() {
    let (mut s, l, sol) = lesson("academy_02_korea50");
    let r = solution::run(&mut s, &l, &sol, None, |_, _, _| {}, |_, _| {}).expect("solution");
    assert!(r.finished);
    assert_eq!(r.result.expect("result").grade, Grade::Excellent);
}

/// R-TUT-04: lesson 02 shows a live retreat, not just a destroyed defender.
#[test]
fn r_tut_04_korea50_opening_retreat_at_least_ninety_percent() {
    let mut s = game("academy_02_korea50");
    let f = s.forecast_attack(UnitId(1), UnitId(4)).expect("forecast");
    let p = f.exchange.vs_defender;
    let strength = s.unit(UnitId(4)).expect("defender").strength;
    let distribution = hits_distribution(&[(p.n, p.p)], u32::from(strength));
    let retreat: f64 = distribution
        .iter()
        .enumerate()
        .filter(|(lost, _)| {
            *lost < usize::from(strength)
                && usize::from(strength) - *lost <= usize::from(s.data().rules.retreat.max_strength)
        })
        .map(|(_, p)| p)
        .sum();
    assert!(
        retreat >= 0.90,
        "n={}, p={}, live retreat={retreat}",
        p.n,
        p.p
    );
    let events = s
        .apply(Command::Attack {
            unit: UnitId(1),
            target: UnitId(4),
        })
        .expect("attack");
    assert!(events.iter().any(
        |e| matches!(e, ceasefire_core::game::Event::Retreated { unit, .. } if *unit == UnitId(4))
    ));
}

/// R-ACAD-04: an event objective survives the step completed by that event.
#[test]
fn r_acad_04_event_objective_latches_before_step_records_reset() {
    let mut s = game(LESSON_01);
    let l = small(
        r#""objectives": [{"id":"moved","text":"goal","done":{"type":"action","kind":"moved","unit":1}}],"#,
        r#"[{"id":"move","text":"move","done":{"type":"unit_in_hex","unit":1,"hex":[2,1]}},
            {"id":"end","text":"end","done":{"type":"phase_ended"}}]"#,
    );
    let mut t = Tracker::new(l, &s);
    assert_eq!(move_to(&mut s, &mut t, 1, [2, 1]), ["move"]);
    assert!(t.status(&s).objectives[0].done);
}

fn catalog() -> Academy {
    Academy::from_json(&read(&root().join("academy.json"))).expect("academy.json")
}

fn has_folder(id: &str) -> bool {
    root()
        .join("scenarios")
        .join(id)
        .join("tutorial.json")
        .is_file()
}

/// The common texts `data/locale/<lang>.json`.
fn common_locale(lang: &str) -> serde_json::Value {
    serde_json::from_str(&read(&root().join(format!("locale/{lang}.json")))).expect("locale")
}

/// Every text in `lang`: the common ones plus each scenario folder's own
/// `locale/<lang>.json` (designer 2026-12-07).
fn locale(lang: &str) -> serde_json::Value {
    let mut all = common_locale(lang);
    let dir = root().join("scenarios");
    let mut ids: Vec<_> = std::fs::read_dir(&dir)
        .expect("scenarios")
        .filter_map(|e| e.ok().map(|e| e.path()))
        .collect();
    ids.sort();
    for d in ids {
        let f = d.join("locale").join(format!("{lang}.json"));
        if f.is_file() {
            let own: serde_json::Map<String, serde_json::Value> =
                serde_json::from_str(&read(&f)).expect("scenario locale");
            let map = all.as_object_mut().expect("object");
            for (k, v) in own {
                assert!(map.insert(k.clone(), v).is_none(), "{k} twice");
            }
        }
    }
    all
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

/// A small lesson on lesson 01's map (units: 1 landing brigade at (1,1)).
fn small(extra: &str, steps: &str) -> Lesson {
    Lesson::from_json(&format!(
        r#"{{ "block": "academy", "order": 1, "name": "n", "about": "a", "summary": "s", {extra} "steps": {steps} }}"#
    ))
    .expect("lesson")
}

#[test]
fn r_acad_01_catalog_has_twelve_lessons_in_four_modules() {
    let a = catalog();
    a.check(has_folder).expect("catalog consistent");
    assert_eq!(a.lessons.len(), 12);
    let ids: Vec<&str> = a.modules.iter().map(|m| m.id.as_str()).collect();
    assert_eq!(ids, MODULES);
    assert!(a.modules.iter().all(|m| m.lessons.len() == 3));
    let first = &a.lessons[0];
    assert_eq!(first.id, LESSON_01);
    assert_eq!(first.status, LessonStatus::Available);
    assert_eq!(first.phase, "P0");
    // The others say what they wait for.
    for l in a
        .lessons
        .iter()
        .filter(|l| l.status == LessonStatus::Unavailable)
    {
        assert!(!l.blocked_by.is_empty(), "{}", l.id);
    }
}

#[test]
fn r_acad_01_catalog_texts_in_both_locales() {
    let a = catalog();
    for lang in ["ru", "en"] {
        // The catalog lists every lesson at once: its texts stay common.
        let common = common_locale(lang);
        for k in a.text_keys() {
            assert!(
                common.get(&k).and_then(|v| v.as_str()).is_some(),
                "{lang}: {k} (catalog keys live in data/locale)"
            );
        }
        let loc = locale(lang);
        for k in a.text_keys() {
            assert!(
                loc.get(&k).and_then(|v| v.as_str()).is_some(),
                "{lang}: {k}"
            );
        }
        for l in a.available() {
            let (_, lesson, _) = lesson(&l.id);
            for k in lesson.text_keys() {
                assert!(loc.get(k).and_then(|v| v.as_str()).is_some(), "{lang}: {k}");
            }
        }
    }
}

#[test]
fn r_acad_06_every_source_has_a_description_key() {
    assert_eq!(source_id("S3: a book", 0), "S3");
    assert_eq!(source_id("Somebody, a book", 1), "2");
    assert_eq!(source_id("S12 : x", 4), "S12");
    let a = catalog();
    let keys = a.text_keys();
    for l in &a.lessons {
        for (i, s) in l.sources.iter().enumerate() {
            let k = format!("academy.{}.source.{}", l.id, source_id(s, i));
            assert!(keys.contains(&k), "{k}");
        }
    }
}

#[test]
fn r_acad_01_catalog_errors() {
    let good = read(&root().join("academy.json"));
    let broken = |f: &dyn Fn(&mut serde_json::Value)| {
        let mut v: serde_json::Value = serde_json::from_str(&good).expect("json");
        f(&mut v);
        let a = Academy::from_json(&v.to_string()).expect("parses");
        a.check(has_folder).expect_err("must be refused")
    };
    let e = broken(&|v| v["lessons"][1]["number"] = 7.into());
    assert!(e.contains("number"), "{e}");
    let e = broken(&|v| v["lessons"][0]["mechanics"][0] = "teleport".into());
    assert!(e.contains("unknown mechanic"), "{e}");
    // The negative fixture must not depend on which P3 lessons are released.
    let e = catalog()
        .check(|_| false)
        .expect_err("available lesson without a folder");
    assert!(e.contains("no lesson folder"), "{e}");
    let e = broken(&|v| {
        v["lessons"][4]["status"] = "unavailable".into();
        v["lessons"][4]["blocked_by"] = serde_json::json!([]);
    });
    assert!(e.contains("say why"), "{e}");
    let e = broken(&|v| v["lessons"][4]["hints"] = "guided".into());
    assert!(e.contains("its module's"), "{e}");
    let e = broken(&|v| v["modules"][1]["hints"] = "independent".into());
    assert!(e.contains("only loosens"), "{e}");
    let e = broken(&|v| v["modules"][0]["defeat"] = true.into());
    assert!(e.contains("passive opponent"), "{e}");
    let e = broken(&|v| {
        v["modules"][1]
            .as_object_mut()
            .expect("module")
            .remove("win_rate");
    });
    assert!(e.contains("win_rate"), "{e}");
    let e = broken(&|v| v["modules"][3]["win_rate"] = serde_json::json!([0.7, 0.6]));
    assert!(e.contains("win_rate"), "{e}");
    let e = broken(&|v| v["lessons"][2]["sources"] = serde_json::json!([]));
    assert!(e.contains("R-ACAD-06"), "{e}");
    let e = broken(&|v| {
        v["mechanics"]
            .as_array_mut()
            .expect("list")
            .push("teleport".into());
    });
    assert!(e.contains("taught by no lesson"), "{e}");
    let e = broken(&|v| {
        v["mechanics"]
            .as_array_mut()
            .expect("list")
            .push("nukes".into());
        v["lessons"][11]["mechanics"][0] = "nukes".into();
    });
    assert!(e.contains("new mechanic"), "{e}");
    let e = broken(&|v| v["lessons"][11]["mechanics"][0] = "political_events".into());
    assert!(
        e.contains("new mechanic"),
        "the final must not borrow a mechanic from lesson 11: {e}"
    );
    let e = broken(&|v| v["modules"][0]["id"] = "intro".into());
    assert!(e.contains("modules"), "{e}");
}

/// R-ACAD-02: the opponent of a lesson is its module's — module I passive,
/// then the AI v1 (and only from module II can the player lose).
#[test]
fn r_acad_02_opponent_and_defeat_by_module() {
    let a = catalog();
    let basics = a.module_of(LESSON_01).expect("module");
    assert_eq!(basics.opponent, Opponent::Passive);
    assert!(!basics.defeat && basics.win_rate.is_none());
    for m in &a.modules[1..] {
        assert_eq!(m.opponent, Opponent::Ai, "{}", m.id);
        assert!(m.defeat, "{}", m.id);
    }
    // R-TUT-05: ≈ 70% in modules II–III, 55–60% in module IV.
    assert_eq!(a.modules[1].win_rate, Some([0.65, 0.75]));
    assert_eq!(a.modules[2].win_rate, Some([0.65, 0.75]));
    assert_eq!(a.modules[3].win_rate, Some([0.55, 0.60]));
    let card = a.lesson(LESSON_01).expect("card");
    let (_, mut l, _) = lesson(LESSON_01);
    l.opponent = Opponent::Ai;
    let e = a.check_lesson(card, &l).expect_err("module I is passive");
    assert!(e.contains("opponent"), "{e}");
}

#[test]
fn r_acad_01_lesson_01_matches_its_card_and_passes() {
    let a = catalog();
    let card = a.lesson(LESSON_01).expect("card");
    let (mut s, l, sol) = lesson(LESSON_01);
    assert_eq!(l.block, Block::Academy);
    a.check_lesson(card, &l)
        .expect("tutorial.json matches the card");
    let report = solution::run(&mut s, &l, &sol, None, |_, _, _| {}, |_, _| {}).expect("plays");
    assert!(report.finished);
    let r = report.result.expect("result");
    assert_eq!(r.grade, Grade::Excellent);
    assert_eq!(r.score, 100);
    assert_eq!(r.outcome.as_deref(), Some("won"));
    assert_eq!(r.objectives_done.len(), r.objectives_total);
    // R-ACAD-03: module I — 3 turns, 1–3 player units, an ≈ 8 × 8 map.
    assert_eq!(s.turn(), 3);
    assert!(s.units().filter(|u| u.side.0 == 0).count() <= 3);
}

/// R-TUT-04: any reasonable path passes the steps — a detour off the road too.
#[test]
fn r_acad_01_lesson_01_does_not_require_one_sequence() {
    let (mut s, l, _) = lesson(LESSON_01);
    let mut t = Tracker::new(l, &s);
    t.set_mode(HintMode::Assisted);
    t.set_facts(
        &s,
        ceasefire_tutorial::ClientFacts {
            selected: Some(1),
            ..Default::default()
        },
    );
    move_to(&mut s, &mut t, 1, [2, 1]);
    move_to(&mut s, &mut t, 1, [3, 1]);
    assert_eq!(t.status(&s).index, 2, "Kyrenia taken in two moves");
}

#[test]
fn r_tut_02_trigger_waits_and_objectives_latch() {
    let mut s = game(LESSON_01);
    let l = small(
        r#""objectives": [ { "id": "k", "text": "o", "done": { "type": "hex_control", "hex": [3, 1] } } ],"#,
        r#"[ { "id": "a", "text": "t", "when": { "type": "turn_at_least", "turn": 2 },
               "done": { "type": "action", "kind": "moved" } } ]"#,
    );
    let mut t = Tracker::new(l, &s);
    let st = t.status(&s);
    assert!(st.waiting);
    assert_eq!(st.hex, None, "a waiting step lights nothing");
    // A move before the trigger does not count for the step.
    move_to(&mut s, &mut t, 1, [3, 1]);
    assert!(t.status(&s).objectives[0].done, "objective latched");
    assert!(t.status(&s).waiting);
    apply(&mut s, &mut t, Command::EndPhase);
    apply(&mut s, &mut t, Command::EndPhase);
    assert!(!t.status(&s).waiting, "turn 2: the step starts");
    assert!(!t.finished(), "the move of turn 1 does not count");
    move_to(&mut s, &mut t, 1, [3, 2]);
    assert!(t.finished());
    assert!(t.status(&s).objectives[0].done);
}

#[test]
fn r_tut_02_step_actions_in_the_status() {
    let s = game(LESSON_01);
    let l = small(
        "",
        r#"[ { "id": "a", "text": "t", "explain": "e", "focus": [3, 4], "layers": ["supply"],
               "done": { "type": "phase_ended" } } ]"#,
    );
    let st = Tracker::new(l, &s).status(&s);
    assert_eq!(st.explain.as_deref(), Some("e"));
    assert_eq!(st.focus, Some([3, 4]));
    assert_eq!(st.layers, ["supply"]);
    for (extra, what) in [
        (r#""focus": [40, 1],"#, "off the map"),
        (r#""layers": ["fog"],"#, "unknown layer"),
        (r#""lock": ["self-destruct"],"#, "unknown lock"),
    ] {
        let l = small(
            "",
            &format!(
                r#"[ {{ "id": "a", "text": "t", {extra} "done": {{ "type": "phase_ended" }} }} ]"#
            ),
        );
        let e = l.check(&s).expect_err(what);
        assert!(e.contains(what), "{e}");
    }
}

#[test]
fn r_acad_02_locks_only_in_the_guided_mode() {
    let s = game(LESSON_01);
    let l = small(
        "",
        r#"[ { "id": "a", "text": "t", "lock": ["end-phase", "strike"], "done": { "type": "phase_ended" } } ]"#,
    );
    let mut t = Tracker::new(l, &s);
    assert_eq!(t.mode(), HintMode::Guided, "the lesson's default");
    assert_eq!(t.refuses(&s, &Command::EndPhase), Some("end-phase"));
    assert_eq!(
        t.refuses(
            &s,
            &Command::Attack {
                unit: UnitId(1),
                target: UnitId(4)
            }
        ),
        Some("strike")
    );
    assert_eq!(t.status(&s).lock, ["end-phase", "strike"]);
    // Movement is never locked.
    assert_eq!(
        t.refuses(
            &s,
            &Command::Move {
                unit: UnitId(1),
                path: vec![]
            }
        ),
        None
    );
    for mode in [HintMode::Assisted, HintMode::Independent] {
        t.set_mode(mode);
        assert_eq!(t.refuses(&s, &Command::EndPhase), None, "{mode:?}");
        assert!(t.status(&s).lock.is_empty());
    }
}

/// R-ACAD-02: a lesson without locks (guided, but no step `lock`) and a
/// normal game never refuse; the solution runner refuses a locked move.
#[test]
fn r_acad_02_no_locks_outside_the_step() {
    let s = game(LESSON_01);
    let free = small(
        "",
        r#"[ { "id": "a", "text": "t", "done": { "type": "phase_ended" } } ]"#,
    );
    let t = Tracker::new(free, &s);
    assert_eq!(t.mode(), HintMode::Guided);
    assert_eq!(t.refuses(&s, &Command::EndPhase), None);
    // A normal game: the core accepts the end of the phase.
    let mut plain = game(LESSON_01);
    assert!(plain.apply(Command::EndPhase).is_ok());
    // The scripted solution plays in the guided mode: ending the phase on
    // «выберите бригаду» is refused.
    let (mut s, l, _) = lesson(LESSON_01);
    let bad = Solution::from_json(r#"{ "moves": [ "end_phase" ] }"#).expect("solution");
    let e = solution::run(&mut s, &l, &bad, None, |_, _, _| {}, |_, _| {}).expect_err("locked");
    assert!(e.contains("locked"), "{e}");
}

#[test]
fn r_acad_04_result_grades_and_score() {
    let mut s = game(LESSON_01);
    let l = small(
        r#""objectives": [ { "id": "k", "text": "o", "done": { "type": "hex_control", "hex": [3, 1] } } ],"#,
        r#"[ { "id": "a", "text": "t", "done": { "type": "phase_ended" } },
             { "id": "b", "text": "t", "done": { "type": "phase_ended" } } ]"#,
    );
    let mut t = Tracker::new(l.clone(), &s);
    let r = t.result(&s);
    assert_eq!(
        (r.grade, r.finished, r.outcome.clone()),
        (Grade::Unfinished, false, None)
    );
    // Finished without the objective: partial.
    t.skip(&s);
    t.skip(&s);
    let r = t.result(&s);
    assert_eq!((r.grade, r.score, r.steps_skipped), (Grade::Partial, 0, 2));
    // The objective and one skipped step: passed, −10.
    let mut t = Tracker::new(l, &s);
    move_to(&mut s, &mut t, 1, [3, 1]);
    t.skip(&s);
    apply(&mut s, &mut t, Command::EndPhase);
    let r = t.result(&s);
    assert_eq!((r.grade, r.score), (Grade::Passed, 90));
}

#[test]
fn r_acad_04_game_over_before_the_end_fails() {
    let (mut s, l, _) = lesson(LESSON_01);
    let mut t = Tracker::new(l, &s);
    t.set_mode(HintMode::Assisted);
    // Three turns of doing nothing: the game ends by date, the lesson is not finished.
    while s.outcome().is_none() {
        apply(&mut s, &mut t, Command::EndPhase);
    }
    let r = t.result(&s);
    assert!(!r.finished);
    assert_eq!(r.grade, Grade::Failed);
    assert_ne!(r.outcome.as_deref(), Some("won"));
}

/// R-ACAD-05: a resumed lesson (its game replayed) goes on from the saved step.
#[test]
fn r_acad_05_resume_goes_on_from_the_saved_step() {
    let (mut s, l, _) = lesson(LESSON_01);
    let mut first = Tracker::new(l.clone(), &s);
    first.set_facts(
        &s,
        ceasefire_tutorial::ClientFacts {
            selected: Some(1),
            ..Default::default()
        },
    );
    move_to(&mut s, &mut first, 1, [3, 1]);
    let saved = first.status(&s).index;
    assert_eq!(saved, 2);
    // The page reloads: the replayed game, a new tracker, then the step.
    let mut t = Tracker::new(l, &s);
    assert_eq!(
        t.status(&s).index,
        0,
        "a selection is a client fact: not replayed"
    );
    t.resume(&s, saved);
    let st = t.status(&s);
    assert_eq!(st.index, 2);
    assert_eq!(st.passed, ["select", "kyrenia"]);
    assert!(st.objectives.iter().any(|o| o.id == "kyrenia" && o.done));
    // Past the end: finished, nothing skipped.
    t.resume(&s, 99);
    assert!(t.finished());
    assert!(t.status(&s).skipped.is_empty());
}

#[test]
fn r_tut_05_himalayas62_solution_is_excellent() {
    let (mut s, l, sol) = lesson("academy_03_himalayas62");
    let r = solution::run(&mut s, &l, &sol, None, |_, _, _| {}, |_, _| {}).expect("solution");
    assert!(r.finished);
    assert_eq!(r.result.expect("result").grade, Grade::Excellent);
}

/// R-MOVE-01/03: real mountains refuse entry, ZOC stops a move, the track bypass stays legal.
#[test]
fn r_acad_03_himalayas62_pass_and_zoc_routes() {
    let mut s = game("academy_03_himalayas62");
    assert!(s
        .path_to(UnitId(2), offset_to_axial([5, 2]))
        .expect("route")
        .is_none());
    let path = s
        .path_to(UnitId(1), offset_to_axial([2, 2]))
        .expect("route")
        .expect("approach");
    s.apply(Command::Move {
        unit: UnitId(1),
        path,
    })
    .expect("move");
    assert_eq!(s.unit(UnitId(1)).expect("infantry").ap_halves, 0);
    s.apply(Command::EndPhase).expect("end");
    s.apply(Command::EndPhase).expect("passive end");
    assert!(s
        .path_to(UnitId(1), offset_to_axial([2, 3]))
        .expect("direct route")
        .is_none());
    assert!(s
        .path_to(UnitId(1), offset_to_axial([4, 3]))
        .expect("bypass route")
        .is_some());
}

/// R-TUT-05: assisted lessons use the same AI parameters, hints and seed as the client.
fn ai_lesson_solution(id: &str) -> solution::Report {
    use ceasefire_ai::{AiHints, AiParams, AiV1};
    let (mut s, l, sol) = lesson(id);
    let raw = read(&root().join("scenarios").join(id).join("scenario.json"));
    let scenario: serde_json::Value = serde_json::from_str(&raw).expect("scenario");
    let params = AiParams::from_json(&read(&root().join("ai.json"))).expect("AI parameters");
    let mut ai = AiV1::new(
        params,
        AiHints::from_scenario_json(&raw).expect("hints"),
        scenario["seed"].as_u64().expect("seed"),
    );
    solution::run(
        &mut s,
        &l,
        &sol,
        Some(&mut |s| ai.next(s)),
        |s, _, m| {
            if let ceasefire_tutorial::Move::Facts(f) = m {
                if let (Some(a), Some(d)) = (f.selected, f.forecast) {
                    s.forecast_attack(UnitId(a), UnitId(d))
                        .expect("the scripted UI forecast must be legal");
                }
            }
        },
        |_, _| {},
    )
    .expect("solution")
}

#[test]
fn r_tut_05_ogaden78_solution_is_excellent_against_v1() {
    let r = ai_lesson_solution("academy_04_ogaden78");
    assert!(r.finished);
    assert_eq!(r.result.expect("result").grade, Grade::Excellent);
}

/// R-TUT-04/R-COMBAT-04: bombardment strips entrenchment; a stronghold holds the opening assaults.
#[test]
fn r_tut_04_ogaden78_bombardment_and_expected_hold() {
    use ceasefire_tutorial::chance::vacate_chance;
    let mut s = game("academy_04_ogaden78");
    let initial = s
        .forecast_attack(UnitId(1), UnitId(5))
        .expect("forecast")
        .exchange
        .vs_defender
        .p;
    let entrenched = s.unit(UnitId(5)).expect("garrison").entrenchment;
    s.apply(Command::Bombard {
        unit: UnitId(3),
        target: UnitId(5),
    })
    .expect("bombard");
    assert_eq!(
        s.unit(UnitId(5)).expect("garrison").entrenchment,
        entrenched - 1
    );
    assert!(
        s.forecast_attack(UnitId(1), UnitId(5))
            .expect("forecast")
            .exchange
            .vs_defender
            .p
            > initial
    );
    for unit in [1, 2] {
        let holds = 1.0 - vacate_chance(&s, UnitId(unit), UnitId(5)).expect("forecast");
        assert!(holds >= 0.9, "unit {unit}: holds {holds}");
        s.apply(Command::Attack {
            unit: UnitId(unit),
            target: UnitId(5),
        })
        .expect("attack");
    }
    let tired = s
        .unit(UnitId(2))
        .expect("infantry")
        .readiness_pct(&s.data().rules.readiness);
    s.apply(Command::EndPhase).expect("end phase");
    s.apply(Command::EndPhase).expect("next phase");
    let path = s
        .path_to(UnitId(2), offset_to_axial([2, 7]))
        .expect("route")
        .expect("rear area");
    s.apply(Command::Move {
        unit: UnitId(2),
        path,
    })
    .expect("withdraw");
    s.apply(Command::EndPhase).expect("rest phase");
    s.apply(Command::EndPhase).expect("recovery phase");
    let recovered = s
        .unit(UnitId(2))
        .expect("infantry")
        .readiness_pct(&s.data().rules.readiness);
    assert!(recovered > tired, "readiness {tired} -> {recovered}");
}

#[test]
fn r_tut_05_vietnam75_solution_is_excellent_against_v1() {
    let r = ai_lesson_solution("academy_07_vietnam75");
    assert!(r.finished);
    assert_eq!(r.result.expect("result").grade, Grade::Excellent);
}

/// R-SUP-01/02/05: both real connections must be cut; the garrison's inertia is explicit.
#[test]
fn r_acad_03_vietnam75_isolation_improves_the_assault_forecast() {
    use ceasefire_core::side::SideId;
    use ceasefire_tutorial::chance::vacate_chance;
    let mut s = game("academy_07_vietnam75");
    let city = offset_to_axial([6, 6]);
    let linked = |s: &GameState| {
        s.main_source_path_if(SideId(1), city, &[])
            .expect("supply path")
            .is_some()
    };
    assert!(linked(&s), "the city starts connected");
    assert!(s.hex_supply(SideId(1)).expect("supply").get(city) > 3);
    let before = s
        .forecast_attack(UnitId(3), UnitId(5))
        .expect("initial forecast");
    assert!(1.0 - vacate_chance(&s, UnitId(3), UnitId(5)).expect("forecast") >= 0.9);
    for (unit, to) in [(1, [6, 4]), (2, [8, 6])] {
        let path = s
            .path_to(UnitId(unit), offset_to_axial(to))
            .expect("route")
            .expect("intercept");
        s.apply(Command::Move {
            unit: UnitId(unit),
            path,
        })
        .expect("cut road");
        assert_eq!(
            linked(&s),
            unit == 1,
            "one route is still open after the northern cut"
        );
    }
    assert_eq!(s.hex_supply(SideId(1)).expect("supply").get(city), 3);
    assert_eq!(
        s.unit(UnitId(5)).expect("garrison").supply,
        6,
        "unit stores do not instantly disappear"
    );
    // Isolate the mechanics from counterattacks; the full solution separately uses live v1.
    for _ in 0..4 {
        s.apply(Command::EndPhase).expect("phase");
    }
    let g = s.unit(UnitId(5)).expect("garrison");
    assert_eq!(g.hex, city);
    assert_eq!(g.supply, 3);
    assert_eq!(s.controller(city), Some(SideId(1)));
    let after = s
        .forecast_attack(UnitId(3), UnitId(5))
        .expect("isolated forecast");
    assert!(
        after.defender_losses.expected >= before.defender_losses.expected,
        "losses {} -> {}",
        before.defender_losses.expected,
        after.defender_losses.expected
    );
    assert!(
        after.attacker_losses.expected < before.attacker_losses.expected,
        "reply {} -> {}",
        before.attacker_losses.expected,
        after.attacker_losses.expected
    );
    assert!(1.0 - vacate_chance(&s, UnitId(3), UnitId(5)).expect("forecast") >= 0.9);
}

/// R-TUT-03: players follow names and highlights, not invisible grid coordinates.
#[test]
fn r_tut_03_academy_texts_have_no_grid_coordinates() {
    fn coordinates(s: &str) -> bool {
        s.split('(').skip(1).any(|p| {
            p.split_once(')')
                .and_then(|(p, _)| p.split_once(','))
                .is_some_and(|(a, b)| {
                    a.trim().parse::<i32>().is_ok() && b.trim().parse::<i32>().is_ok()
                })
        })
    }
    assert!(coordinates("Move to ( 3, 1 )"));
    assert!(!coordinates("Turn (three)"));
    for lang in ["ru", "en"] {
        for (k, v) in locale(lang).as_object().expect("locale") {
            if k.starts_with("academy.") {
                assert!(!coordinates(v.as_str().expect("text")), "{lang}: {k}");
            }
        }
    }
}

/// R-TUT-03: every explicit destination has a matching pulsing hex.
#[test]
fn r_tut_03_academy_destination_highlights() {
    fn destinations(v: &serde_json::Value, out: &mut Vec<serde_json::Value>) {
        if matches!(
            v["type"].as_str(),
            Some("hex_control" | "unit_in_hex" | "supply")
        ) {
            out.push(v["hex"].clone());
        }
        if let Some(a) = v["of"].as_array() {
            for v in a {
                destinations(v, out);
            }
        }
    }
    for c in catalog().available() {
        let v: serde_json::Value = serde_json::from_str(&read(
            &root().join("scenarios").join(&c.id).join("tutorial.json"),
        ))
        .expect("lesson");
        for step in v["steps"].as_array().expect("steps") {
            let mut cells = Vec::new();
            destinations(&step["done"], &mut cells);
            if !cells.is_empty() {
                assert!(
                    cells.contains(&step["highlight"]["hex"]),
                    "{}: {}",
                    c.id,
                    step["id"]
                );
            }
        }
    }
}

/// R-NM-01/R-TUT-02: NM goals read the real side value and honour both bounds.
#[test]
fn r_tut_02_national_morale_condition() {
    let s = game(LESSON_01);
    let nm = s.sides()[0].national_morale_pct;
    let l = small(
        "",
        &format!(
            r#"[{{"id":"nm","text":"nm","done":{{"type":"national_morale","side":0,"at_least":{nm},"at_most":{nm}}}}}]"#
        ),
    );
    assert_eq!(Tracker::new(l, &s).status(&s).passed, ["nm"]);
    let l = small(
        "",
        &format!(
            r#"[{{"id":"nm","text":"nm","done":{{"type":"national_morale","at_least":{}}}}}]"#,
            nm + 1
        ),
    );
    assert!(Tracker::new(l, &s).evaluate(&s).is_empty());
}

#[test]
fn r_tut_05_iran82_solution_is_excellent_against_v1() {
    let r = ai_lesson_solution("academy_08_iran82");
    assert!(r.finished);
    assert_eq!(r.result.expect("result").grade, Grade::Excellent);
}

/// R-HQ-01/02: a real out-of-radius penalty disappears only after the next phase attachment.
#[test]
fn r_acad_08_command_radius_and_readiness_penalty() {
    let mut s = game("academy_08_iran82");
    let u = s.unit(UnitId(2)).expect("distant infantry");
    assert!(u.attached_hq.is_none());
    assert_eq!(u.readiness_basis.hq_pct, -10);
    let radius =
        ceasefire_core::scale::range_in_hexes(s.data().rules.hq.attach_radius_km, s.hex_km());
    assert!([5, 6]
        .iter()
        .all(|id| u.hex.distance(s.unit(UnitId(*id)).expect("HQ").hex) > radius));
    {
        let to = [11, 0];
        let path = s
            .path_to(UnitId(2), offset_to_axial(to))
            .expect("path")
            .expect("reachable");
        s.apply(Command::Move {
            unit: UnitId(2),
            path,
        })
        .expect("move closer");
        assert!(s.unit(UnitId(2)).expect("infantry").attached_hq.is_none());
        s.apply(Command::EndPhase).expect("end phase");
        s.apply(Command::EndPhase).expect("opponent end");
    }
    let u = s.unit(UnitId(2)).expect("infantry");
    assert!(u.attached_hq.is_some());
    assert_eq!(u.readiness_basis.hq_pct, 0);
}

/// R-TUT-05: withdrawing Iranian HQ functions preserves ids; it cannot pass the command lesson.
#[test]
fn r_acad_08_without_headquarters_solution_does_not_pass() {
    use ceasefire_ai::{AiHints, AiParams, AiV1};
    use ceasefire_core::scenario::load_scenario;
    let dir = root().join("scenarios/academy_08_iran82");
    let raw = read(&dir.join("scenario.json"));
    let mut v: serde_json::Value = serde_json::from_str(&raw).expect("scenario");
    for u in v["units"].as_array_mut().expect("units") {
        if u["side"] == 0 && u["class"] == "hq" {
            // Non-combat placeholders keep every original command/target id stable.
            u["class"] = "infantry".into();
            u["strength"] = 1.into();
            u["morale_pct"] = 0.into();
            u["supply"] = 0.into();
            u.as_object_mut().expect("unit").remove("hq_rating");
        }
    }
    let setup = load_scenario(
        &v.to_string(),
        &read(&dir.join("map.json")),
        Some(&read(&dir.join("events.json"))),
    )
    .expect("withdraw HQs");
    let (mut s, _) = GameState::new(common::data(), setup).expect("game without HQs");
    let (_, l, sol) = lesson("academy_08_iran82");
    let mut ai = AiV1::new(
        AiParams::from_json(&read(&root().join("ai.json"))).expect("AI"),
        AiHints::from_scenario_json(&raw).expect("hints"),
        v["seed"].as_u64().expect("seed"),
    );
    let r = solution::run(
        &mut s,
        &l,
        &sol,
        Some(&mut |s| ai.next(s)),
        |s, _, _| assert!(s.unit(UnitId(2)).expect("infantry").attached_hq.is_none()),
        |_, _| {},
    );
    assert!(r.is_err() || !r.expect("report").finished);
    assert!(s.unit(UnitId(2)).expect("infantry").attached_hq.is_none());
}

/// R-TUT-04: the demonstrated bridge assault has at least 90% vacate probability.
#[test]
fn r_tut_04_iran82_bridge_assault_is_reliable() {
    let (mut s, l, sol) = lesson("academy_08_iran82");
    let raw = read(&root().join("scenarios/academy_08_iran82/scenario.json"));
    let mut ai = common::ai(&raw, 1982);
    let mut checked = false;
    solution::run(
        &mut s,
        &l,
        &sol,
        Some(&mut |s| ai.next(s)),
        |s, _, m| {
            if matches!(m, ceasefire_tutorial::Move::Attack { unit: 3, target: 7 }) {
                let p = ceasefire_tutorial::chance::vacate_chance(s, UnitId(3), UnitId(7))
                    .expect("forecast");
                assert!(p >= 0.9, "bridge assault {p}");
                checked = true;
            }
        },
        |_, _| {},
    )
    .expect("solution");
    assert!(checked);
}

/// R-TUT-02/R-AIR-01: refusal steps consume typed core errors, not UI facts.
#[test]
fn r_tut_02_air_refusals_are_real_and_leave_state_unchanged() {
    use ceasefire_core::scenario::load_scenario;
    use ceasefire_tutorial::lesson::RefusalReason;
    let dir = root().join("scenarios/academy_08_iran82");
    let mut v: serde_json::Value = serde_json::from_str(&read(&dir.join("scenario.json"))).unwrap();
    v["start_turn"] = 2.into();
    v["offmap_bases"] =
        serde_json::json!([{"id":"test_airbase","side":0,"edge":"east","distance_km":50}]);
    v["units"].as_array_mut().unwrap().push(serde_json::json!({"class":"strike","side":0,"hex":[0,0],"offmap_base":"test_airbase","strength":10,"morale_pct":85}));
    let setup = load_scenario(&v.to_string(), &read(&dir.join("map.json")), None).unwrap();
    let mut s = GameState::new(common::data(), setup).unwrap().0;
    let l = small(
        "",
        r#"[{"id":"night","text":"night","done":{"type":"refusal","reason":"night","unit":11}}, {"id":"sortie","text":"sortie","done":{"type":"refusal","reason":"already_flew","unit":11}}]"#,
    );
    let mut t = Tracker::new(l.clone(), &s);
    assert!(t.set_facts(&s, Default::default()).is_empty());
    let cmd = Command::AirStrike {
        unit: UnitId(11),
        target: UnitId(9),
    };
    let before = format!("{s:?}");
    let error = s.apply(cmd.clone()).expect_err("night");
    assert_eq!(format!("{s:?}"), before);
    assert_eq!(
        RefusalReason::from_error(&error),
        Some((RefusalReason::Night, 11))
    );
    assert_eq!(t.observe_refusal(&s, &error), ["night"]);
    assert!(!t.finished());
    s.apply(Command::EndPhase).unwrap();
    s.apply(Command::EndPhase).unwrap();
    let wrong = Solution::from_json(r#"{"moves":[{"expect_refusal":{"command":{"type":"air_strike","unit":11,"target":9},"reason":"night"}}]}"#).unwrap();
    let mut daytime = s.clone();
    assert!(solution::run(&mut daytime, &l, &wrong, None, |_, _, _| {}, |_, _| {}).is_err());
    s.apply(cmd.clone()).expect("daylight strike");
    let before = format!("{s:?}");
    let error = s.apply(cmd).expect_err("second sortie");
    assert_eq!(format!("{s:?}"), before);
    assert_eq!(
        RefusalReason::from_error(&error),
        Some((RefusalReason::AlreadyFlew, 11))
    );
    assert_eq!(t.observe_refusal(&s, &error), ["sortie"]);
    assert!(t.finished());
}

#[test]
fn r_tut_05_longewala71_solution_is_excellent_against_v1() {
    let r = ai_lesson_solution("academy_09_longewala71");
    assert!(r.finished);
    assert_eq!(r.result.expect("result").grade, Grade::Excellent);
}

/// R-TURN-02/R-AIR-01: four turns begin at night; refused attempts cost no fatigue.
#[test]
fn r_tut_04_longewala71_actual_night_day_cycle_and_sortie_fatigue() {
    let (mut s, l, sol) = lesson("academy_09_longewala71");
    let raw = read(&root().join("scenarios/academy_09_longewala71/scenario.json"));
    let mut ai = common::ai(&raw, 1971);
    let mut phases = Vec::new();
    solution::run(
        &mut s,
        &l,
        &sol,
        Some(&mut |s| ai.next(s)),
        |s, k, _| {
            phases.push(s.turn());
            let air = s.air_unit(UnitId(2)).expect("Hunter");
            if [0, 1, 2].contains(&k) {
                assert_eq!(air.fatigue_pct, 0);
            }
            if [3, 4].contains(&k) {
                assert_eq!(air.fatigue_pct, 10);
                assert_eq!(air.sorties, 1);
            }
        },
        |_, _| {},
    )
    .expect("solution");
    phases.dedup();
    assert_eq!(phases, [2, 3, 4, 5]);
    assert!(s.outcome().is_some());
}

/// R-ACAD-04: independent draws are partial, losses failed; both expose on_fail advice.
#[test]
fn r_acad_04_independent_result_keeps_date_outcome_and_advice() {
    use ceasefire_core::scenario::load_scenario;
    let dir = root().join("scenarios/academy_08_iran82");
    let raw: serde_json::Value = serde_json::from_str(&read(&dir.join("scenario.json"))).unwrap();
    for (victory, grade, outcome) in [(1000, Grade::Partial, "draw"), (1, Grade::Failed, "lost")] {
        let mut v = raw.clone();
        v["last_turn"] = 1.into();
        v["victory"] = serde_json::json!([{"side":0,"victory":1000,"decisive":1001},{"side":1,"victory":victory,"decisive":1001}]);
        let setup = load_scenario(&v.to_string(), &read(&dir.join("map.json")), None).unwrap();
        let mut s = GameState::new(common::data(), setup).unwrap().0;
        let l = small(
            r#""hints":"independent","#,
            r#"[{"id":"win","text":"win","done":{"type":"won"},"on_fail":{"when":{"type":"game_over"},"text":"retry"}}]"#,
        );
        let mut t = Tracker::new(l, &s);
        for _ in 0..2 {
            let events = s.apply(Command::EndPhase).unwrap();
            t.observe(&s, &events);
        }
        let r = t.result(&s);
        assert_eq!(r.grade, grade);
        assert_eq!(r.outcome.as_deref(), Some(outcome));
        assert_eq!(r.advice.as_deref(), Some("retry"));
        assert!(!r.finished, "a draw/loss must not mark the win step passed");
    }
}

#[test]
fn r_tut_05_chawinda65_solution_is_excellent_against_v1() {
    let r = ai_lesson_solution("academy_12_chawinda65");
    assert!(r.finished);
    assert_eq!(r.result.expect("result").grade, Grade::Excellent);
}
