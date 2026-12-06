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
    // R-MODE-01 (designer, 2026-12-05): adjacency is contact — strength and
    // experience are known, so the forecast no longer depends on the guess.
    let adjacent = &game.observation(A).enemies[&UnitId(2)];
    assert!(adjacent.strength.is_some() && adjacent.exp.is_some());
    let low = game
        .observed_estimate(A, 1, false)
        .forecast_attack(UnitId(1), UnitId(2))
        .unwrap();
    let high = game
        .observed_estimate(A, 10, false)
        .forecast_attack(UnitId(1), UnitId(2))
        .unwrap();
    assert_eq!(low.defender_losses, high.defender_losses);
    let forecast = game
        .forecast_observed_attack(A, UnitId(1), UnitId(2))
        .unwrap();
    assert_eq!(forecast.defender_losses, low.defender_losses);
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
    assert!(!view.hexes.contains(&Hex::new(5, 0)));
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
fn r_mode_01_air_recon_reveals_position_and_class_only() {
    // Designer, 2026-12-05: 4 hexes away, seen only thanks to air recon.
    let day = start(recon_scenario(Hex::new(4, 0), true));
    let view = day.observation(A);
    let contact = &view.enemies[&UnitId(2)];
    assert_eq!(
        (contact.class.as_str(), contact.hex),
        ("infantry", Hex::new(4, 0))
    );
    assert_eq!((contact.strength, contact.exp), (None, None));
    assert_eq!(contact.confirmed_turn, None);
    assert!(!view.visibility.contact.contains(&Hex::new(4, 0)));
    // 3 hexes: still air recon, still no numbers.
    let near = start(recon_scenario(Hex::new(3, 0), true));
    let contact = &near.observation(A).enemies[&UnitId(2)];
    assert_eq!((contact.strength, contact.exp), (None, None));
}

#[test]
fn r_mode_01_ground_observation_at_2_hexes_hides_strength() {
    for aircraft in [false, true] {
        let game = start(recon_scenario(Hex::new(2, 0), aircraft));
        let contact = &game.observation(A).enemies[&UnitId(2)];
        assert_eq!(contact.class, "infantry");
        assert_eq!((contact.strength, contact.exp), (None, None), "{aircraft}");
    }
}

#[test]
fn r_mode_01_adjacent_ground_unit_confirms_strength_day_and_night() {
    let mut scenario = recon_scenario(Hex::new(1, 0), false);
    let day = start(scenario.clone());
    let contact = &day.observation(A).enemies[&UnitId(2)];
    assert_eq!((contact.strength, contact.exp), (Some(10), Some(0)));
    assert_eq!(contact.confirmed_turn, Some(1));
    assert_eq!(contact.dated(day.turn(), true), None);
    scenario.start_turn = 2;
    let night = start(scenario);
    assert!(night.is_night());
    let contact = &night.observation(A).enemies[&UnitId(2)];
    assert_eq!(contact.strength, Some(10));
    assert_eq!(contact.confirmed_turn, Some(2));
}

#[test]
fn r_mode_01_adjacent_aircraft_or_ship_is_not_contact() {
    use ceasefire_core::map::HexCell;
    // Own aircraft at an airfield and an own ship, both next to the enemy;
    // the only own ground unit is 2 hexes away.
    let (mut map, mut control) = board();
    map.add_airfield(Hex::new(1, 0));
    map.insert(Hex::new(3, -1), HexCell::new("sea"));
    control.remove(&Hex::new(3, -1));
    let mut scenario = setup(
        map,
        control,
        vec![
            unit("tank", A, Hex::new(0, 0)),
            unit("infantry", B, Hex::new(2, 0)),
            unit("strike", A, Hex::new(1, 0)),
            unit("missile_boat", A, Hex::new(3, -1)),
        ],
    );
    scenario.variants.insert("fog".into(), true);
    let game = start(scenario);
    assert!(
        game.naval_unit(UnitId(4)).is_some(),
        "the ship is a naval unit"
    );
    let view = game.observation(A);
    let contact = &view.enemies[&UnitId(2)];
    assert_eq!((contact.strength, contact.exp), (None, None));
    assert!(!view.visibility.contact.contains(&Hex::new(2, 0)));
}

#[test]
fn r_mode_01_intel_age_dates_strength_after_contact_is_lost() {
    // Adjacent at the start, then the tank pulls back to 2 hexes.
    let mut game = start(recon_scenario(Hex::new(2, 0), true));
    game.apply(Command::Move {
        unit: UnitId(1),
        path: vec![Hex::new(1, 0)],
    })
    .unwrap();
    let turn = |g: &ceasefire_core::game::GameState| g.observation(A).enemies[&UnitId(2)].clone();
    let seen = turn(&game);
    assert_eq!((seen.strength, seen.confirmed_turn), (Some(10), Some(1)));
    end_turn(&mut game);
    // Night, still adjacent: contact confirms again.
    assert!(game.is_night());
    assert_eq!(turn(&game).confirmed_turn, Some(2));
    game.apply(Command::Move {
        unit: UnitId(1),
        path: vec![Hex::new(0, 0)],
    })
    .unwrap();
    // In sight at 2 hexes, confirmed this turn: current.
    let away = turn(&game);
    assert_eq!(away.strength, Some(10));
    assert_eq!(away.dated(game.turn(), true), None);
    // Next day air recon sees it, but numbers stay «по данным хода 2».
    end_turn(&mut game);
    let day = turn(&game);
    assert_eq!((day.strength, day.confirmed_turn), (Some(10), Some(2)));
    assert_eq!(day.dated(game.turn(), true), Some(2));
    // A contact out of sight always shows its date.
    assert_eq!(day.dated(game.turn(), false), Some(2));
}

#[test]
fn r_mode_01_intel_age_battle_confirms() {
    // An air strike on a unit seen only by air recon: the fight reveals its
    // numbers without contact; afterwards they are «по данным хода 1».
    let mut game = start(recon_scenario(Hex::new(4, 0), true));
    let seen = &game.observation(A).enemies[&UnitId(2)];
    assert_eq!((seen.strength, seen.confirmed_turn), (None, None));
    assert_eq!(seen.dated(game.turn(), true), None);
    game.apply(Command::AirStrike {
        unit: UnitId(3),
        target: UnitId(2),
    })
    .unwrap();
    let fought = game.observation(A).enemies[&UnitId(2)].clone();
    assert!(fought.strength.is_some() && fought.exp.is_some());
    assert_eq!(fought.confirmed_turn, Some(1));
    assert_eq!(fought.dated(game.turn(), true), None);
    // Night: out of sight, remembered with its date.
    end_turn(&mut game);
    let view = game.observation(A);
    assert!(!view.enemies.contains_key(&UnitId(2)));
    let remembered = &view.last_known[&UnitId(2)];
    assert_eq!(remembered.strength, fought.strength);
    assert_eq!(remembered.dated(game.turn(), false), Some(1));
    // Next day air recon sees it again: the numbers keep their date.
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

/// A's tank at (0,0) and B's `class` at (4,0), out of sight (4 hexes, no
/// aircraft); `fog` switches the fog of war.
fn hidden_enemy(class: &str, fog: bool) -> ceasefire_core::game::GameState {
    let (map, control) = board();
    let mut scenario = setup(
        map,
        control,
        vec![
            unit("tank", A, Hex::new(0, 0)),
            unit(class, B, Hex::new(4, 0)),
        ],
    );
    scenario.variants.insert("fog".into(), fog);
    start(scenario)
}

/// Hexes (1,0) … (to,0).
fn line(to: i32) -> Vec<Hex> {
    (1..=to).map(|q| Hex::new(q, 0)).collect()
}

/// R-MODE-01 (SC adaptation, designer 2026-12-06): under fog a move into a
/// hidden enemy's ZOC enters the first hex of that ZOC and stops there, as
/// an ordinary ZOC stop (R-MOVE-03); the stop hex changes hands (R-MOVE-06);
/// the enemy is now in contact. No ambush bonus.
#[test]
fn r_mode_01_move_stops_at_detected_enemy() {
    use ceasefire_core::game::Event;
    let mut game = hidden_enemy("infantry", true);
    assert!(!game.visible_to(A).units.contains(&UnitId(2)));
    let strikes = game.unit(UnitId(1)).unwrap().strikes_left;
    let mut order = line(3);
    order.push(Hex::new(3, 1));
    let events = game
        .apply(Command::Move {
            unit: UnitId(1),
            path: order,
        })
        .unwrap();
    assert!(matches!(
        &events[0],
        Event::UnitMoved { path, .. } if *path == line(3)
    ));
    assert_eq!(
        events.last(),
        Some(&Event::MoveStopped {
            unit: UnitId(1),
            at: Hex::new(3, 0),
            detected: vec![UnitId(2)],
        })
    );
    let after = game.unit(UnitId(1)).unwrap();
    assert_eq!(after.hex, Hex::new(3, 0), "in the ZOC hex");
    assert!(!after.can_move, "movement is over");
    assert_eq!(after.strikes_left, strikes, "strikes are kept");
    assert_eq!(game.controller(Hex::new(3, 0)), Some(A), "R-MOVE-06");
    let contact = &game.observation(A).enemies[&UnitId(2)];
    assert_eq!(contact.strength, Some(10), "adjacent: contact");
    assert!(game.reachable(UnitId(1)).unwrap().is_empty());
}

/// R-MODE-01 (SC adaptation, designer 2026-12-06): the stop is exactly an
/// ordinary ZOC stop — the unit stopped under fog ends with the same hex,
/// AP, strikes, movement and ownership as the same unit entering the
/// visible enemy's ZOC without fog (the rest of the order costs nothing and
/// gives no movement back), and the attack after it is the same too.
#[test]
fn r_mode_01_move_stop_matches_visible_zoc_stop() {
    let mut fog = hidden_enemy("infantry", true);
    let mut seen = hidden_enemy("infantry", false);
    let mut order = line(3);
    order.push(Hex::new(3, 1));
    fog.apply(Command::Move {
        unit: UnitId(1),
        path: order,
    })
    .unwrap();
    seen.apply(Command::Move {
        unit: UnitId(1),
        path: line(3),
    })
    .unwrap();
    let state = |g: &ceasefire_core::game::GameState| {
        let u = g.unit(UnitId(1)).unwrap();
        (u.hex, u.ap_halves, u.strikes_left, u.can_move, u.moved)
    };
    assert_eq!(state(&fog), state(&seen));
    assert!(state(&fog).1 > 0, "AP left for an attack (R-MOVE-04)");
    for q in 1..=3 {
        let hex = Hex::new(q, 0);
        assert_eq!(fog.controller(hex), seen.controller(hex), "{hex:?}");
    }
    let attack = Command::Attack {
        unit: UnitId(1),
        target: UnitId(2),
    };
    fog.apply(attack.clone()).unwrap();
    seen.apply(attack).unwrap();
    assert_eq!(state(&fog), state(&seen), "the same after the attack");
}

/// R-MODE-01: a hidden enemy in a hex of the path (here artillery, with no
/// ZOC) stops the move next to it; the unit can still attack it.
#[test]
fn r_mode_01_move_into_hidden_occupied_hex_stops_next_to_it() {
    use ceasefire_core::game::Event;
    let mut game = hidden_enemy("artillery", true);
    let events = game
        .apply(Command::Move {
            unit: UnitId(1),
            path: line(5),
        })
        .unwrap();
    assert!(events.contains(&Event::MoveStopped {
        unit: UnitId(1),
        at: Hex::new(3, 0),
        detected: vec![UnitId(2)],
    }));
    let contact = &game.observation(A).enemies[&UnitId(2)];
    assert_eq!(contact.strength, Some(10), "adjacent: contact");
    game.apply(Command::Attack {
        unit: UnitId(1),
        target: UnitId(2),
    })
    .unwrap();
}

/// R-MODE-01: without fog nothing is hidden — the same move ends in the
/// enemy's ZOC as before (R-MOVE-03); under fog a path through a ZOC already
/// in sight is refused as before.
#[test]
fn r_mode_01_move_without_fog_unchanged() {
    use ceasefire_core::game::Event;
    let mut game = hidden_enemy("infantry", false);
    let events = game
        .apply(Command::Move {
            unit: UnitId(1),
            path: line(3),
        })
        .unwrap();
    assert!(!events
        .iter()
        .any(|e| matches!(e, Event::MoveStopped { .. })));
    assert_eq!(game.unit(UnitId(1)).unwrap().hex, Hex::new(3, 0));

    let mut seen = hidden_enemy("infantry", true);
    seen.apply(Command::Move {
        unit: UnitId(1),
        path: line(2),
    })
    .unwrap();
    // (2,0) is outside the hidden ZOC: a plain move, the enemy now in sight.
    assert!(seen.visible_to(A).units.contains(&UnitId(2)));
    assert!(seen
        .apply(Command::Move {
            unit: UnitId(1),
            path: vec![Hex::new(3, 0), Hex::new(3, 1)],
        })
        .is_err());
}
