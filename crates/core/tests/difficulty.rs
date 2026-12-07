//! R-MODE-02 (proposed ID, GDD section 16; designer, 2026-11-29): difficulty levels as in Strategic
//! Command — the AI side's income bonus (R-ECO-01), experience stars for
//! every unit of the side and a spotting bonus (kept for R-MODE-01).

mod common;

use ceasefire_core::game::{
    with_exp_bonus, Command, Effect, GameState, NewGameOptions, Predicate, ScenarioEvent,
};
use ceasefire_core::hex::Hex;
use ceasefire_core::scenario::{load_scenario, validate, ScenarioIssue};

use common::scenario::{board, setup, start, unit, A};

fn level(id: &str) -> ceasefire_core::data::DifficultyLevel {
    common::data().rules.difficulty.get(id).unwrap().clone()
}

fn end_turn(s: &mut GameState) {
    s.apply(Command::EndPhase).unwrap();
    s.apply(Command::EndPhase).unwrap();
}

/// The five levels of rules.json, weakest first, with the designer's numbers
/// (GDD rev 264, 2026-11-30).
#[test]
#[allow(clippy::type_complexity)]
fn r_mode_02_difficulty_levels() {
    let d = common::data().rules.difficulty;
    assert_eq!(d.default, "intermediate");
    let got: Vec<(&str, i16, i16, u8, u8, u8, i8, Option<f64>)> = d
        .levels
        .iter()
        .map(|l| {
            (
                l.id.as_str(),
                l.sc_pct,
                l.income_bonus_pct,
                l.exp_bonus,
                l.player_exp_bonus,
                l.spotting_bonus,
                l.readiness_bonus_pct,
                l.ai_nm_weight,
            )
        })
        .collect();
    assert_eq!(
        got,
        vec![
            ("green", -100, -20, 0, 1, 0, -10, None),
            ("novice", -50, -10, 0, 0, 0, -10, None),
            ("intermediate", 0, 0, 0, 0, 0, 0, None),
            ("veteran", 50, 10, 1, 0, 1, 0, Some(0.35)),
            ("expert", 100, 20, 1, 0, 2, 10, Some(0.2)),
        ]
    );
    assert!(d.get("impossible").is_err());
}

/// A level writes all three bonuses into the side; JSON without the new
/// fields (saves before 2026-11-29) reads them as 0.
#[test]
fn r_mode_02_difficulty_new_game_options() {
    let mut o = NewGameOptions::default();
    o.set_difficulty(1, &[0, 1], &level("veteran"));
    let (map, control) = board();
    let mut sc = setup(map, control, vec![]);
    o.apply(&mut sc).unwrap();
    let b = &sc.sides[1];
    assert_eq!(
        (b.income_bonus_pct, b.exp_bonus, b.spotting_bonus),
        (10, 1, 1)
    );
    let a = &sc.sides[0];
    assert_eq!(
        (a.income_bonus_pct, a.exp_bonus, a.spotting_bonus),
        (0, 0, 0)
    );

    let old: NewGameOptions = serde_json::from_str(r#"{"income_bonus_pct":{"1":25}}"#).unwrap();
    assert!(old.exp_bonus.is_empty() && old.spotting_bonus.is_empty());
    let json = serde_json::to_string(&o).unwrap();
    assert_eq!(
        json,
        r#"{"income_bonus_pct":{"1":10},"exp_bonus":{"1":1},"spotting_bonus":{"1":1}}"#
    );
    let mut bad = NewGameOptions::default();
    bad.exp_bonus.insert(7, 1);
    assert!(bad.apply(&mut sc).is_err(), "unknown side");
}

#[test]
fn r_mode_02_scenario_difficulty_overrides() {
    let data = common::data();
    let base = &data.rules.difficulty;
    let mut setup = difficulty_scenario(serde_json::json!({
        "0": {"expert": {"readiness_bonus_pct": 24, "exp_bonus": 2}},
        "1": {"green": {"income_bonus_pct": 0, "player_exp_bonus": 2}}
    }));
    assert!(validate(&data, &setup).is_empty());
    assert_eq!(setup.sides[0].readiness_bonus_pct, 0, "no selected level");
    let expert = setup
        .difficulty_overrides
        .resolve(base, 0, "expert")
        .unwrap();
    assert_eq!(expert.readiness_bonus_pct, 24);
    assert_eq!(expert.exp_bonus, 2);
    assert_eq!(expert.income_bonus_pct, 20);
    assert_eq!(expert.ai_nm_weight, Some(0.2));
    assert_eq!(expert.spotting_bonus, 2);
    assert_eq!(
        setup
            .difficulty_overrides
            .resolve(base, 1, "expert")
            .unwrap(),
        level("expert")
    );
    let green = setup
        .difficulty_overrides
        .resolve(base, 1, "green")
        .unwrap();
    assert_eq!(green.income_bonus_pct, 0, "explicit zero replaces the base");
    assert_eq!(green.readiness_bonus_pct, -10);
    let mut options = NewGameOptions::default();
    options.set_difficulty(1, &[0], &green);
    let saved: NewGameOptions =
        serde_json::from_str(&serde_json::to_string(&options).unwrap()).unwrap();
    saved.apply(&mut setup).unwrap();
    assert_eq!(setup.sides[0].exp_bonus, 2);
    assert_eq!(setup.sides[1].income_bonus_pct, 0);
    assert_eq!(setup.sides[1].readiness_bonus_pct, -10);
}

#[test]
fn r_mode_02_validate_scenario_difficulty_overrides() {
    let data = common::data();
    for (side, level, fields) in [
        ("5", "expert", serde_json::json!({ "exp_bonus": 2 })),
        ("0", "unknown", serde_json::json!({ "exp_bonus": 2 })),
        ("0", "expert", serde_json::json!({ "exp_bonus": 4 })),
        ("0", "expert", serde_json::json!({ "player_exp_bonus": 4 })),
        (
            "0",
            "expert",
            serde_json::json!({ "readiness_bonus_pct": 101 }),
        ),
        (
            "0",
            "expert",
            serde_json::json!({ "income_bonus_pct": -101 }),
        ),
    ] {
        let setup = difficulty_scenario(serde_json::json!({ (side): { (level): fields } }));
        assert!(
            validate(&data, &setup)
                .iter()
                .any(|issue| matches!(issue, ScenarioIssue::InvalidDifficultyOverride { .. })),
            "{side}/{level}: {fields}"
        );
    }
}

fn difficulty_scenario(overrides: serde_json::Value) -> ceasefire_core::game::ScenarioSetup {
    let mut scenario: serde_json::Value =
        serde_json::from_str(common::data_str("scenarios/golan67/scenario.json")).unwrap();
    scenario["difficulty_overrides"] = overrides;
    load_scenario(
        &scenario.to_string(),
        common::data_str("scenarios/golan67/map.json"),
        Some(common::data_str("scenarios/golan67/events.json")),
    )
    .unwrap()
}

/// Stars are added in hundredths and capped at 3 stars (`experience.max`).
#[test]
fn r_mode_02_exp_bonus_capped_at_three_stars() {
    assert_eq!(with_exp_bonus(0, 0, 300), 0);
    assert_eq!(with_exp_bonus(50, 1, 300), 150);
    assert_eq!(with_exp_bonus(0, 2, 300), 200);
    assert_eq!(with_exp_bonus(250, 2, 300), 300);
    assert_eq!(with_exp_bonus(0, 9, 300), 300);
}

/// Start units of the side (ground and others) get the stars; the other side's do not.
#[test]
fn r_mode_02_exp_bonus_start_units() {
    let (map, control) = board();
    let mut a_unit = unit("infantry", A, Hex::new(0, 0));
    a_unit.exp = 150;
    let sc = {
        let mut sc = setup(
            map,
            control,
            vec![
                a_unit,
                unit("tank", A, Hex::new(1, 0)),
                unit("tank", common::scenario::B, Hex::new(4, 0)),
            ],
        );
        let mut o = NewGameOptions::default();
        let mut two_stars = level("expert");
        two_stars.exp_bonus = 2;
        o.set_difficulty(A.0, &[], &two_stars);
        o.apply(&mut sc).unwrap();
        sc
    };
    let s = start(sc);
    let exp: Vec<(u8, u16)> = s.units().map(|u| (u.side.0, u.exp)).collect();
    assert_eq!(exp, vec![(0, 300), (0, 200), (1, 0)]);
    assert_eq!(s.units().next().unwrap().exp_stars(), 3);
}

/// Event reinforcements of the side arrive with the stars.
#[test]
fn r_mode_02_exp_bonus_event_reinforcements() {
    let (map, control) = board();
    let mut sc = setup(map, control, vec![unit("infantry", A, Hex::new(0, 0))]);
    sc.sides[0].exp_bonus = 1;
    sc.events = vec![ScenarioEvent {
        id: "reserves".into(),
        important: false,
        window: None,
        window_group: None,
        repeatable: false,
        phase_of: Some(A),
        trigger: Predicate::Turn { turn: 2 },
        conditions: vec![],
        effects: vec![Effect::Reinforcements {
            units: vec![unit("tank", A, Hex::new(2, 3))],
        }],
    }];
    let mut s = start(sc);
    assert_eq!(s.units().next().unwrap().exp, 100, "start unit");
    end_turn(&mut s);
    let tank = s.units().find(|u| u.class == "tank").expect("arrived");
    assert_eq!(tank.exp, 100);
}

/// Bought units of the side arrive with the stars.
#[test]
fn r_mode_02_exp_bonus_purchases() {
    let (map, control) = board();
    let mut sc = setup(map, control, vec![]);
    sc.sides[0].mpp = 250;
    sc.sides[0].purchase_limits.insert("tank".into(), 1);
    sc.sides[0].exp_bonus = 2;
    let mut s = start(sc);
    s.apply(Command::Purchase {
        class: "tank".into(),
        at: None,
    })
    .unwrap();
    end_turn(&mut s);
    end_turn(&mut s);
    let tank = s.units().next().expect("arrived on turn 3");
    assert_eq!(tank.exp, 200);
}

/// The state keeps the spotting bonus (fog of war, R-MODE-01, uses it later).
#[test]
fn r_mode_02_spotting_bonus_is_kept() {
    let (map, control) = board();
    let mut sc = setup(map, control, vec![]);
    let mut o = NewGameOptions::default();
    o.set_difficulty(1, &[0], &level("expert"));
    o.apply(&mut sc).unwrap();
    let s = start(sc);
    assert_eq!(s.side(common::scenario::B).unwrap().spotting_bonus, 2);
}

/// Level 1 (designer, 2026-11-29): the AI's income −20%, and the stars go to
/// the PLAYER's units, not the AI's.
#[test]
fn r_mode_02_green_gives_player_exp_bonus() {
    let (map, control) = board();
    let mut sc = setup(
        map,
        control,
        vec![
            unit("infantry", A, Hex::new(0, 0)),
            unit("tank", common::scenario::B, Hex::new(4, 0)),
        ],
    );
    let mut o = NewGameOptions::default();
    o.set_difficulty(1, &[0, 1], &level("green"));
    assert_eq!(
        serde_json::to_string(&o).unwrap(),
        r#"{"income_bonus_pct":{"1":-20},"exp_bonus":{"0":1,"1":0},"spotting_bonus":{"1":0},"readiness_bonus_pct":{"1":-10}}"#
    );
    o.apply(&mut sc).unwrap();
    assert_eq!(
        (sc.sides[0].exp_bonus, sc.sides[1].exp_bonus),
        (1, 0),
        "player +1, AI none"
    );
    assert_eq!(sc.sides[1].income_bonus_pct, -20);
    assert_eq!(sc.sides[0].income_bonus_pct, 0);
    let s = start(sc);
    let exp: Vec<(u8, u16)> = s.units().map(|u| (u.side.0, u.exp)).collect();
    assert_eq!(exp, vec![(0, 100), (1, 0)]);
}

/// Above level 1 the player's side gets no stars; a later level replaces
/// the player's stars of an earlier `set_difficulty`.
#[test]
fn r_mode_02_player_bonus_only_at_level_1() {
    for id in ["novice", "intermediate", "veteran", "expert"] {
        let mut o = NewGameOptions::default();
        o.set_difficulty(1, &[0, 1], &level(id));
        assert!(!o.exp_bonus.contains_key(&0), "{id}");
    }
    let mut o = NewGameOptions::default();
    o.set_difficulty(1, &[0], &level("green"));
    o.set_difficulty(1, &[0], &level("veteran"));
    assert_eq!(o.exp_bonus.get(&0), None);
    assert_eq!(o.exp_bonus.get(&1), Some(&1));
}

/// R-MODE-02 (variant of 2026-11-30): the variant levels' file loads and
/// holds the designer's table; the live rules.json levels keep the new
/// fields at their defaults (no readiness bonus, `ai.json` weights).
#[test]
#[allow(clippy::type_complexity)]
fn r_mode_02_variant_levels_file() {
    use ceasefire_core::data::DifficultyRules;
    let d =
        DifficultyRules::from_variant_json(common::data_str("difficulty-variants/2026-11-30.json"))
            .expect("variant file");
    let got: Vec<(&str, i16, u8, u8, u8, i8, Option<f64>)> = d
        .levels
        .iter()
        .map(|l| {
            (
                l.id.as_str(),
                l.income_bonus_pct,
                l.exp_bonus,
                l.player_exp_bonus,
                l.spotting_bonus,
                l.readiness_bonus_pct,
                l.ai_nm_weight,
            )
        })
        .collect();
    assert_eq!(
        got,
        vec![
            ("green", -20, 0, 1, 0, 0, None),
            ("novice", -10, 0, 0, 0, -10, None),
            ("intermediate", 0, 0, 0, 0, 0, None),
            ("veteran", 10, 1, 0, 1, 0, Some(0.35)),
            ("expert", 20, 1, 0, 2, 10, Some(0.2)),
        ]
    );
    // Adopted into rules.json (GDD rev 264) with «Новобранец» readiness −10 added.
    let live = common::data().rules.difficulty;
    for (v, l) in d.levels.iter().zip(&live.levels) {
        let mut v = v.clone();
        if v.id == "green" {
            v.readiness_bonus_pct = -10;
        }
        assert_eq!(&v, l, "{}", l.id);
    }
    let bad = r#"{"difficulty": {"default": "a", "levels": [
        {"id": "a", "sc_pct": 0, "income_bonus_pct": 0, "exp_bonus": 0,
         "player_exp_bonus": 0, "spotting_bonus": 0, "ai_nm_weight": 1.5}]}}"#;
    assert!(DifficultyRules::from_variant_json(bad).is_err());
}

fn with_readiness(id: &str, pct: i8) -> ceasefire_core::data::DifficultyLevel {
    let mut l = level(id);
    l.readiness_bonus_pct = pct;
    l
}

/// The readiness bonus goes to the AI's side only, into the options and
/// the side; options without it serialize as before; a later level
/// replaces it.
#[test]
fn r_mode_02_readiness_bonus_options() {
    let mut o = NewGameOptions::default();
    o.set_difficulty(1, &[0, 1], &with_readiness("novice", -10));
    assert_eq!(o.readiness_bonus_pct.get(&1), Some(&-10));
    assert_eq!(o.readiness_bonus_pct.get(&0), None);
    let (map, control) = board();
    let mut sc = setup(map, control, vec![]);
    o.apply(&mut sc).unwrap();
    assert_eq!(
        (
            sc.sides[0].readiness_bonus_pct,
            sc.sides[1].readiness_bonus_pct
        ),
        (0, -10)
    );
    let json = serde_json::to_string(&o).unwrap();
    assert!(
        json.ends_with(r#""readiness_bonus_pct":{"1":-10}}"#),
        "{json}"
    );
    o.set_difficulty(1, &[0, 1], &level("veteran"));
    assert!(
        o.readiness_bonus_pct.is_empty(),
        "a later level replaces it"
    );
    assert!(!serde_json::to_string(&o).unwrap().contains("readiness"));
}

/// Start readiness and every phase-start recomputation of the AI's units
/// move by the bonus (the recovery ceiling moves with it: −10 caps a fully
/// supplied unit at 90); clamped at 100; the other side is unchanged; the
/// game stays deterministic.
#[test]
fn r_mode_02_readiness_bonus_start_and_ceiling() {
    let game = |pct: i8| {
        let (map, control) = board();
        let mut sc = setup(
            map,
            control,
            vec![
                unit("infantry", A, Hex::new(0, 0)),
                unit("tank", common::scenario::B, Hex::new(4, 0)),
            ],
        );
        let mut o = NewGameOptions::default();
        o.set_difficulty(A.0, &[], &with_readiness("intermediate", pct));
        o.apply(&mut sc).unwrap();
        start(sc)
    };
    let readiness =
        |s: &GameState| -> Vec<u8> { s.units().map(|u| u.base_readiness_pct).collect() };
    let mut plain = game(0);
    let mut minus = game(-10);
    let mut plus = game(10);
    let (p0, m0, x0) = (readiness(&plain), readiness(&minus), readiness(&plus));
    assert!(p0[0] >= 10, "{p0:?}");
    assert_eq!(m0[0], p0[0] - 10, "start readiness −10");
    assert_eq!(x0[0], (p0[0] + 10).min(100), "start readiness +10, capped");
    assert_eq!((m0[1], x0[1]), (p0[1], p0[1]), "the other side unchanged");
    assert_eq!(
        minus.units().next().unwrap().readiness_basis.difficulty_pct,
        -10
    );
    for _ in 0..3 {
        end_turn(&mut plain);
        end_turn(&mut minus);
        end_turn(&mut plus);
        let (p, m, x) = (readiness(&plain), readiness(&minus), readiness(&plus));
        assert_eq!(m[0], p[0].saturating_sub(10), "recovery ceiling −10");
        assert_eq!(x[0], (p[0] + 10).min(100));
        assert_eq!((m[1], x[1]), (p[1], p[1]));
    }
    let again = {
        let mut s = game(-10);
        for _ in 0..3 {
            end_turn(&mut s);
        }
        readiness(&s)
    };
    assert_eq!(again, readiness(&minus));
}

/// R-MODE-02, GDD section 16 (rev 265): `difficulty_scale_easy` multiplies
/// the MPP and readiness penalties (levels 1–2) of the AI's side, magnitude
/// half up; positive bonuses (levels 4–5) and experience stay; default 1.
#[test]
fn r_mode_02_difficulty_scale_easy() {
    use ceasefire_core::game::scaled_penalty;
    assert_eq!(scaled_penalty(-10, 100), -10);
    assert_eq!(scaled_penalty(-10, 50), -5);
    assert_eq!(scaled_penalty(-10, 125), -13, "12.5 rounds half up");
    assert_eq!(scaled_penalty(-10, 75), -8, "7.5 rounds half up");
    assert_eq!(scaled_penalty(-20, 130), -26);
    assert_eq!(scaled_penalty(20, 200), 20, "levels 4–5 not scaled");
    assert_eq!(scaled_penalty(0, 300), 0);
    assert_eq!(scaled_penalty(-40, 400), -160, "clamped by the caller");
    let apply = |scale_pct: u16, id: &str| {
        let (map, control) = board();
        let mut sc = setup(map, control, vec![]);
        sc.sides[1].difficulty_scale_easy_pct = scale_pct;
        let mut o = NewGameOptions::default();
        o.set_difficulty(1, &[0, 1], &level(id));
        o.apply(&mut sc).unwrap();
        let b = &sc.sides[1];
        (b.income_bonus_pct, b.readiness_bonus_pct, b.exp_bonus)
    };
    assert_eq!(apply(100, "novice"), (-10, -10, 0));
    assert_eq!(apply(50, "novice"), (-5, -5, 0));
    assert_eq!(apply(130, "novice"), (-13, -13, 0));
    assert_eq!(apply(50, "green"), (-10, -5, 0), "AI side: no experience");
    assert_eq!(apply(200, "expert"), (20, 10, 1), "levels 4–5 not scaled");
    assert_eq!(apply(400, "intermediate"), (0, 0, 0));
    // The player's side scale does nothing to the AI's penalties; the
    // player's level-1 stars are not scaled.
    let (map, control) = board();
    let mut sc = setup(map, control, vec![]);
    sc.sides[0].difficulty_scale_easy_pct = 300;
    let mut o = NewGameOptions::default();
    o.set_difficulty(1, &[0, 1], &level("green"));
    o.apply(&mut sc).unwrap();
    assert_eq!(
        (
            sc.sides[1].income_bonus_pct,
            sc.sides[1].readiness_bonus_pct,
            sc.sides[0].exp_bonus
        ),
        (-20, -10, 1)
    );
}

/// The loader reads `difficulty_scale_easy` per side (default 1) and refuses
/// a non-positive or too large one; the 1967 scenarios' measured values
/// (AI Israel, measured against AI v2 on 2026-12-01: «Голаны» 0.3, «Синай» 1.0,
/// «Шестидневная война» 0.4).
#[test]
fn r_mode_02_difficulty_scale_loader() {
    use ceasefire_core::scenario::load_scenario;
    let scenario = common::data_str("scenarios/golan67/scenario.json");
    let map = common::data_str("scenarios/golan67/map.json");
    for (id, isr) in [("golan67", 30), ("sinai67", 100), ("sixday67", 40)] {
        let s = load_scenario(
            common::data_str(&format!("scenarios/{id}/scenario.json")),
            common::data_str(&format!("scenarios/{id}/map.json")),
            None,
        )
        .expect(id);
        let got: Vec<u16> = s
            .sides
            .iter()
            .map(|s| s.difficulty_scale_easy_pct)
            .collect();
        assert_eq!(got, vec![isr, 100], "{id}");
    }
    let with = |scale: serde_json::Value| {
        let mut v: serde_json::Value = serde_json::from_str(scenario).unwrap();
        v["sides"][0]["difficulty_scale_easy"] = scale;
        load_scenario(&v.to_string(), map, None)
    };
    let mut no_field: serde_json::Value = serde_json::from_str(scenario).unwrap();
    no_field["sides"][0]
        .as_object_mut()
        .unwrap()
        .remove("difficulty_scale_easy");
    let base = load_scenario(&no_field.to_string(), map, None).expect("default");
    assert_eq!(base.sides[0].difficulty_scale_easy_pct, 100, "default 1");
    let s = with(serde_json::json!(1.25)).expect("1.25");
    assert_eq!(
        (
            s.sides[0].difficulty_scale_easy_pct,
            s.sides[1].difficulty_scale_easy_pct
        ),
        (125, 100)
    );
    assert!(with(serde_json::json!(0)).is_err());
    assert!(with(serde_json::json!(-1)).is_err());
    assert!(with(serde_json::json!(5)).is_err());
}
