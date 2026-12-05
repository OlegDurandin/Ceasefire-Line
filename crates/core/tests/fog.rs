mod common;

use ceasefire_core::game::{Command, UnitId};
use ceasefire_core::hex::Hex;
use common::scenario::{board, setup, start, unit, A, B};

#[test]
fn r_mode_01_ground_contact_and_battle_reveal() {
    let (map, control) = board();
    let mut scenario = setup(
        map,
        control,
        vec![
            unit("tank", A, Hex::new(0, 0)),
            unit("infantry", B, Hex::new(3, 0)),
        ],
    );
    scenario.variants.insert("fog".into(), true);
    let mut game = start(scenario);
    assert!(!game.visible_to(A).units.contains(&UnitId(2)));
    game.apply(Command::Move {
        unit: UnitId(1),
        path: vec![Hex::new(1, 0)],
    })
    .unwrap();
    assert!(game.visible_to(A).units.contains(&UnitId(2)));
    assert!(game.observation(A).enemies[&UnitId(2)].strength.is_none());
    game.apply(Command::Move {
        unit: UnitId(1),
        path: vec![Hex::new(2, 0)],
    })
    .unwrap();
    let forecast = game
        .forecast_observed_attack(A, UnitId(1), UnitId(2))
        .unwrap();
    let hypothetical = game
        .observed_estimate(A, 1, false)
        .forecast_attack(UnitId(1), UnitId(2))
        .unwrap();
    let known_full = game.forecast_attack(UnitId(1), UnitId(2)).unwrap();
    assert!(forecast.defender_losses.low <= hypothetical.defender_losses.low);
    assert!(forecast.defender_losses.high >= known_full.defender_losses.high);
    assert!(forecast.defender_losses.high > hypothetical.defender_losses.high);
    game.apply(Command::Attack {
        unit: UnitId(1),
        target: UnitId(2),
    })
    .unwrap();
    let known = &game.observation(A).enemies[&UnitId(2)];
    assert!(known.strength.is_some());
    assert!(known.exp.is_some());
}

#[test]
fn r_mode_01_spotting_bonus_adds_a_hex_and_disabled_sees_everything() {
    let (map, control) = board();
    let mut scenario = setup(
        map,
        control,
        vec![
            unit("tank", A, Hex::new(0, 0)),
            unit("infantry", B, Hex::new(3, 0)),
        ],
    );
    assert!(start(scenario.clone())
        .visible_to(A)
        .units
        .contains(&UnitId(2)));
    scenario.variants.insert("fog".into(), true);
    scenario.sides[0].spotting_bonus = 1;
    assert!(start(scenario).visible_to(A).units.contains(&UnitId(2)));
}

#[test]
fn r_mode_01_air_recon_only_in_day() {
    let (mut map, control) = board();
    map.add_airfield(Hex::new(0, 0));
    let hex = Hex::new(4, 0);
    let mut scenario = setup(
        map,
        control,
        vec![unit("strike", A, Hex::new(0, 0)), unit("infantry", B, hex)],
    );
    scenario.variants.insert("fog".into(), true);
    let day = start(scenario.clone());
    assert!(day.visible_to(A).reconnaissance.contains(&hex));
    assert_eq!(day.observation(A).enemies[&UnitId(2)].strength, Some(10));
    scenario.start_turn = 2;
    let night = start(scenario);
    assert!(night.is_night());
    assert!(!night.visible_to(A).units.contains(&UnitId(2)));
}

#[test]
fn r_mode_01_remembered_contact_after_leaving_ground_vision() {
    let (map, control) = board();
    let mut scenario = setup(
        map,
        control,
        vec![
            unit("tank", A, Hex::new(1, 0)),
            unit("sam_mobile", B, Hex::new(3, 0)),
        ],
    );
    scenario.variants.insert("fog".into(), true);
    let mut game = start(scenario);
    assert!(game.observation(A).enemies.contains_key(&UnitId(2)));
    game.apply(Command::Move {
        unit: UnitId(1),
        path: vec![Hex::new(0, 0)],
    })
    .unwrap();
    let view = game.observation(A);
    assert!(!view.enemies.contains_key(&UnitId(2)));
    assert_eq!(view.last_known[&UnitId(2)].hex, Hex::new(3, 0));
    assert!(view.last_known[&UnitId(2)].sam_radius_hexes.is_some());
}

#[test]
fn r_mode_01_hidden_sam_fires_in_resolution_only() {
    use ceasefire_core::game::Event;
    use ceasefire_core::map::HexCell;
    use ceasefire_core::tech::TechBranch;

    let (mut map, mut control) = board();
    map.add_airfield(Hex::new(0, 0));
    for q in 7..=31 {
        let hex = Hex::new(q, 0);
        map.insert(hex, HexCell::new("plain"));
        control.insert(hex, B);
    }
    let mut scenario = setup(
        map,
        control,
        vec![
            unit("strike", A, Hex::new(0, 0)),
            unit("infantry", B, Hex::new(30, 0)),
            unit("sam_mobile", B, Hex::new(31, 0)),
        ],
    );
    scenario.hex_km = Some(10.0);
    scenario.sides[1].tech = scenario.sides[1]
        .tech
        .clone()
        .with(TechBranch::AirDefense, 2);
    scenario.variants.insert("fog".into(), true);
    let mut game = start(scenario);
    assert!(game.visible_to(A).units.contains(&UnitId(2)));
    assert!(!game.visible_to(A).units.contains(&UnitId(3)));
    let forecast = game
        .observed_estimate(A, 5, true)
        .forecast_air_strike(UnitId(1), UnitId(2))
        .unwrap();
    assert!(forecast.umbrella.fire.is_empty());
    let events = game
        .apply(Command::AirStrike {
            unit: UnitId(1),
            target: UnitId(2),
        })
        .unwrap();
    assert!(events
        .iter()
        .any(|e| matches!(e, Event::SamFire { sam: UnitId(3), .. })));
    assert!(!game.observation(A).last_known.contains_key(&UnitId(3)));
}
