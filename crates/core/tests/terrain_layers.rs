//! R-MOVE-01/02: additional terrain and independent water and rail layers.
mod common;

use ceasefire_core::game::{Command, Event, UnitId};
use ceasefire_core::hex::Hex;
use ceasefire_core::map::{HexCell, HexMap, RiverRank};
use ceasefire_core::movement::{entry_cost_halves, Mobility};
use ceasefire_core::scenario::load_map;

use common::scenario::{board, setup, start, unit, A, B};

#[test]
fn r_move_01_new_terrain_movement_defense_and_entrenchment() {
    let a = Hex::new(1, 0);
    let b = Hex::new(2, 0);
    for (terrain, ap, defense, cap) in [
        ("wadi", 3, 1.2, 2),
        ("plateau", 3, 1.1, 2),
        ("high_mountains", 8, 1.8, 4),
        ("jungle", 6, 1.45, 3),
        ("scrub", 3, 1.1, 2),
    ] {
        let (mut map, mut control) = board();
        control.insert(b, B);
        map.insert(b, HexCell::new(terrain));
        let data = common::data();
        let cost = |m: &HexMap| {
            entry_cost_halves(m, &data.terrain, a, b, Mobility::Tracked, false).unwrap()
        };
        if terrain == "high_mountains" {
            assert_eq!(cost(&map), None);
            map.insert(
                b,
                HexCell {
                    terrain: terrain.into(),
                    pass: true,
                },
            );
        }
        assert_eq!(cost(&map), Some(ap), "{terrain}");
        let mut fixture = setup(
            map,
            control,
            vec![unit("infantry", A, a), unit("infantry", B, b)],
        );
        fixture
            .sources
            .push(ceasefire_core::supply::SupplySource { hex: b, value: 10 });
        let mut game = start(fixture);
        let exchange = game.forecast_attack(UnitId(1), UnitId(2)).unwrap().exchange;
        common::assert_close(exchange.vs_defender.d, 4.0 * defense, 1e-9, terrain);
        for _ in 0..4 {
            game.apply(Command::EndPhase).unwrap();
        }
        assert_eq!(game.unit(UnitId(2)).unwrap().entrenchment, cap, "{terrain}");
    }
}

#[test]
fn r_move_02_river_ranks_cost_attack_and_bridges() {
    let a = Hex::new(1, 0);
    let b = Hex::new(2, 0);
    let data = common::data();
    let cost =
        |m: &HexMap| entry_cost_halves(m, &data.terrain, a, b, Mobility::Tracked, false).unwrap();
    let ground_attack = |m, c| {
        start(setup(
            m,
            c,
            vec![unit("infantry", A, a), unit("infantry", B, b)],
        ))
        .forecast_attack(UnitId(1), UnitId(2))
        .unwrap()
        .exchange
        .vs_defender
        .a
    };
    let (map, control) = board();
    let base = ground_attack(map, control);
    for (rank, extra, attack) in [
        (RiverRank::Stream, Some(3), 0.9),
        (RiverRank::River, Some(4), 0.8),
        (RiverRank::Major, None, 0.65),
    ] {
        let (mut map, control) = board();
        map.add_river(a, b, rank).unwrap();
        assert_eq!(cost(&map), extra);
        common::assert_close(
            ground_attack(map.clone(), control.clone()),
            base * attack,
            1e-9,
            "river attack",
        );
        if rank == RiverRank::Major {
            let mut infantry = start(setup(
                map.clone(),
                control.clone(),
                vec![unit("infantry", A, a)],
            ));
            let events = infantry
                .apply(Command::Move {
                    unit: UnitId(1),
                    path: vec![b],
                })
                .unwrap();
            assert!(matches!(
                events[0],
                Event::UnitMoved {
                    by_boat: true,
                    ap_spent_halves: 6,
                    ..
                }
            ));
        }
        let mut engineer = start(setup(
            map,
            control.clone(),
            vec![unit("engineer", A, a), unit("infantry", A, b)],
        ));
        engineer
            .apply(Command::BuildBridge {
                unit: UnitId(1),
                toward: b,
            })
            .unwrap();
        engineer.apply(Command::EndPhase).unwrap();
        engineer.apply(Command::EndPhase).unwrap();
        assert_eq!(cost(engineer.map()), Some(2));
        common::assert_close(
            ground_attack(engineer.map().clone(), control),
            base * attack,
            1e-9,
            "attack through a built bridge",
        );
    }
}

#[test]
fn r_move_01_rail_cost_requires_friendly_control_and_no_enemy_zoc() {
    let a = Hex::new(0, 0);
    let b = Hex::new(1, 0);
    for (owner, zoc, cost) in [(A, false, 1), (B, false, 3), (A, true, 3)] {
        let (mut map, mut control) = board();
        map.insert(b, HexCell::new("scrub"));
        map.add_rail(a, b).unwrap();
        control.insert(b, owner);
        let mut units = vec![unit("tank", A, a)];
        if zoc {
            units.push(unit("infantry", B, Hex::new(2, 0)));
        }
        let game = start(setup(map, control, units));
        assert_eq!(game.reachable(UnitId(1)).unwrap().get(&b), Some(&cost));
    }
}

#[test]
fn r_move_03_major_river_cuts_zoc_until_bridge_is_ready() {
    use ceasefire_core::movement::{enemy_zoc, Occupancy, Occupant};

    let a = Hex::new(1, 0);
    let b = Hex::new(2, 0);
    let (mut map, _) = board();
    let occupancy = Occupancy::from([(
        a,
        Occupant {
            side: A,
            exerts_zoc: true,
            zoc_cut: 0,
        },
    )]);
    map.add_river(a, b, RiverRank::Major).unwrap();
    assert!(!enemy_zoc(&map, &occupancy, B).contains(&b));
    map.add_ferry(a, b).unwrap();
    assert!(!enemy_zoc(&map, &occupancy, B).contains(&b));
    map.add_bridge(a, b).unwrap();
    assert!(enemy_zoc(&map, &occupancy, B).contains(&b));
}

#[test]
fn r_turn_02_friendly_rail_avoids_night_surcharge() {
    let a = Hex::new(0, 0);
    let b = Hex::new(1, 0);
    let (mut map, control) = board();
    map.add_rail(a, b).unwrap();
    let mut scenario = setup(map, control, vec![unit("tank", A, a)]);
    scenario.start_turn = 2;
    let game = start(scenario);
    assert!(game.is_night());
    assert_eq!(game.reachable(UnitId(1)).unwrap().get(&b), Some(&1));
}

#[test]
fn r_ui_01_legacy_and_versioned_maps_load_and_unknown_versions_fail() {
    let legacy = r#"{"width":2,"height":1,"legend":{"p":{"terrain":"plain"}},"terrain":["pp"],"control_legend":{},"control":[".."]}"#;
    let version = |version| legacy.replacen('{', &format!("{{\"schema_version\":{version},"), 1);
    assert_eq!(load_map(legacy).unwrap(), load_map(&version(1)).unwrap());
    assert!(load_map(&version(2)).is_err());

    let (map, _) = load_map(common::data_str("fixtures/terrain/map.json")).unwrap();
    assert_eq!(map.rivers().count(), 4);
    assert_eq!(map.rails().count(), 1);
}

#[test]
fn r_move_01_map_rejects_removed_depression_terrain() {
    let map = r#"{"width":1,"height":1,"legend":{"d":{"terrain":"depression"}},"terrain":["d"],"control_legend":{},"control":["."]}"#;
    let err = load_map(map).unwrap_err().to_string();
    assert!(err.contains("terrain `depression` was removed"), "{err}");
}
