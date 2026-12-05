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

/// Tank of side A at (0, 0), its strike aircraft at an airfield there, the
/// enemy infantry at `enemy`. `aircraft: false` leaves the aircraft out.
fn recon_scenario(enemy: Hex, aircraft: bool) -> ceasefire_core::game::ScenarioSetup {
    let (mut map, mut control) = board();
    for q in 7..=8 {
        map.insert(Hex::new(q, 0), ceasefire_core::map::HexCell::new("plain"));
        control.insert(Hex::new(q, 0), B);
    }
    map.add_airfield(Hex::new(0, 0));
    let mut units = vec![unit("tank", A, Hex::new(0, 0)), unit("infantry", B, enemy)];
    if aircraft {
        units.push(unit("strike", A, Hex::new(0, 0)));
    }
    let mut scenario = setup(map, control, units);
    scenario.variants.insert("fog".into(), true);
    scenario
}

#[test]
fn r_mode_01_recon_depth_by_day_with_ready_aircraft() {
    // 20 km on 10 km hexes: 2 hexes beyond the ground radius of 2.
    let hex = Hex::new(4, 0);
    let day = start(recon_scenario(hex, true));
    assert!(day.air_recon_ready(A));
    assert_eq!(day.recon_depth_hexes(), 2);
    assert_eq!(day.spotting_radius(A), 4);
    let view = day.visible_to(A);
    assert!(view.units.contains(&UnitId(2)));
    assert!(view.reconnaissance.contains(&hex));
    assert!(!view.hexes.contains(&Hex::new(5, 0)));
    let contact = &day.observation(A).enemies[&UnitId(2)];
    assert_eq!(contact.strength, Some(10));
    assert_eq!(contact.confirmed_turn, Some(1));
    // Too far for the ground radius alone.
    let ground = start(recon_scenario(hex, false));
    assert_eq!(ground.spotting_radius(A), 2);
    assert!(!ground.visible_to(A).units.contains(&UnitId(2)));
}

#[test]
fn r_mode_01_recon_needs_aircraft_ready_to_fly() {
    let mut scenario = recon_scenario(Hex::new(4, 0), true);
    // No readiness left: the aircraft cannot fly a sortie.
    scenario.units[2].morale_pct = 0;
    let game = start(scenario);
    assert!(!game.air_recon_ready(A));
    assert_eq!(game.spotting_radius(A), 2);
    assert!(!game.visible_to(A).units.contains(&UnitId(2)));
}

#[test]
fn r_mode_01_no_recon_depth_at_night() {
    let mut scenario = recon_scenario(Hex::new(4, 0), true);
    scenario.start_turn = 2;
    let night = start(scenario);
    assert!(night.is_night());
    assert_eq!(night.spotting_radius(A), 2);
    assert!(night.visible_to(A).reconnaissance.is_empty());
    assert!(!night.visible_to(A).units.contains(&UnitId(2)));
}

#[test]
fn r_mode_01_difficulty_bonus_adds_hexes_on_top_of_recon() {
    let mut scenario = recon_scenario(Hex::new(6, 0), true);
    scenario.sides[0].spotting_bonus = 2;
    let day = start(scenario.clone());
    assert_eq!(day.spotting_radius(A), 6);
    assert!(day.visible_to(A).units.contains(&UnitId(2)));
    scenario.start_turn = 2;
    let night = start(scenario);
    assert_eq!(night.spotting_radius(A), 4);
    assert!(!night.visible_to(A).units.contains(&UnitId(2)));
}

#[test]
fn r_mode_01_scenario_overrides_recon_depth() {
    let mut scenario = recon_scenario(Hex::new(4, 0), true);
    scenario.scale.ranges.recon_depth_km = Some(10.0);
    let game = start(scenario);
    assert_eq!(game.recon_depth_hexes(), 1);
    assert_eq!(game.spotting_radius(A), 3);
    assert!(!game.visible_to(A).units.contains(&UnitId(2)));
}

#[test]
fn r_mode_01_recon_depth_km_to_hexes_on_5_and_10_km() {
    for (hex_km, depth, enemy, seen) in [(10.0, 2, 6, false), (5.0, 4, 6, true), (5.0, 4, 7, false)]
    {
        let mut scenario = recon_scenario(Hex::new(enemy, 0), true);
        scenario.hex_km = Some(hex_km);
        let game = start(scenario);
        assert_eq!(game.recon_depth_hexes(), depth, "{hex_km} km");
        assert_eq!(game.spotting_radius(A), 2 + depth, "{hex_km} km");
        assert_eq!(
            game.visible_to(A).units.contains(&UnitId(2)),
            seen,
            "{hex_km} km, enemy at {enemy}"
        );
    }
}

fn end_turn(game: &mut ceasefire_core::game::GameState) {
    for _ in 0..2 {
        game.apply(Command::EndPhase).unwrap();
    }
}

#[test]
fn r_mode_01_intel_age_dates_strength_until_observed_again() {
    // Ground sight 2 hexes: the contact stays in view all the time.
    let mut game = start(recon_scenario(Hex::new(2, 0), true));
    let turn = |g: &ceasefire_core::game::GameState| g.observation(A).enemies[&UnitId(2)].clone();
    let seen = turn(&game);
    assert_eq!(seen.confirmed_turn, Some(1));
    assert_eq!(seen.dated(game.turn(), true), None);
    // Night: no reconnaissance, strength «по данным хода 1».
    end_turn(&mut game);
    assert!(game.is_night());
    let night = turn(&game);
    assert_eq!(night.strength, Some(10));
    assert_eq!(night.confirmed_turn, Some(1));
    assert_eq!(night.dated(game.turn(), true), Some(1));
    // Day again: reconnaissance confirms it, the date goes away.
    end_turn(&mut game);
    let day = turn(&game);
    assert_eq!(day.confirmed_turn, Some(3));
    assert_eq!(day.dated(game.turn(), true), None);
    // A contact out of sight always shows its date.
    assert_eq!(day.dated(game.turn(), false), Some(3));
}

#[test]
fn r_mode_01_intel_age_battle_confirms() {
    let mut game = start(recon_scenario(Hex::new(3, 0), false));
    game.apply(Command::Move {
        unit: UnitId(1),
        path: vec![Hex::new(1, 0)],
    })
    .unwrap();
    let ground = &game.observation(A).enemies[&UnitId(2)];
    assert_eq!((ground.strength, ground.confirmed_turn), (None, None));
    assert_eq!(ground.dated(game.turn(), true), None);
    game.apply(Command::Move {
        unit: UnitId(1),
        path: vec![Hex::new(2, 0)],
    })
    .unwrap();
    game.apply(Command::Attack {
        unit: UnitId(1),
        target: UnitId(2),
    })
    .unwrap();
    let fought = game.observation(A).enemies[&UnitId(2)].clone();
    assert_eq!(fought.confirmed_turn, Some(1));
    assert_eq!(fought.dated(game.turn(), true), None);
    end_turn(&mut game);
    let later = &game.observation(A).enemies[&UnitId(2)];
    assert_eq!(later.strength, fought.strength);
    assert_eq!(later.dated(game.turn(), true), Some(1));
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
            // R-MODE-01 (2026-12-05): ground sight 2 + recon depth 2 reaches
            // the infantry (4 hexes), not the SAM (5).
            unit("tank", A, Hex::new(26, 0)),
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
