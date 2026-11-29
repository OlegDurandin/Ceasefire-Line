//! R-MODE-02 (proposed ID, GDD section 16; designer, 2026-11-29): difficulty levels as in Strategic
//! Command — the AI side's income bonus (R-ECO-01), experience stars for
//! every unit of the side and a spotting bonus (kept for R-MODE-01).

mod common;

use ceasefire_core::game::{
    with_exp_bonus, Command, Effect, GameState, NewGameOptions, Predicate, ScenarioEvent,
};
use ceasefire_core::hex::Hex;

use common::scenario::{board, setup, start, unit, A};

fn level(id: &str) -> ceasefire_core::data::DifficultyLevel {
    common::data().rules.difficulty.get(id).unwrap().clone()
}

fn end_turn(s: &mut GameState) {
    s.apply(Command::EndPhase).unwrap();
    s.apply(Command::EndPhase).unwrap();
}

/// The five levels of rules.json, weakest first, with the designer's numbers.
#[test]
fn r_mode_02_difficulty_levels() {
    let d = common::data().rules.difficulty;
    assert_eq!(d.default, "intermediate");
    let got: Vec<(&str, i16, i16, u8, u8, u8)> = d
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
            )
        })
        .collect();
    assert_eq!(
        got,
        vec![
            ("green", -100, -20, 0, 1, 0),
            ("novice", -50, -10, 0, 0, 0),
            ("intermediate", 0, 0, 0, 0, 0),
            ("veteran", 50, 10, 1, 0, 1),
            ("expert", 100, 20, 2, 0, 2),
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
        o.set_difficulty(A.0, &[], &level("expert"));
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
        r#"{"income_bonus_pct":{"1":-20},"exp_bonus":{"0":1,"1":0},"spotting_bonus":{"1":0}}"#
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
