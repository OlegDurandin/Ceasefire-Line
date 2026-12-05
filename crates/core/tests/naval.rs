mod common;

use ceasefire_core::game::{CityValue, Command, Event, GameState, UnitId};
use ceasefire_core::hex::Hex;
use ceasefire_core::map::HexCell;
use ceasefire_core::supply::SupplySource;

use common::scenario::{board, setup, unit, A, B};

#[test]
fn r_nav_01_sea_layer_movement_and_bombardment_share_the_forecast() {
    let (mut map, mut control) = board();
    let port = Hex::new(0, 0);
    map.insert(port, HexCell::new("city"));
    map.add_port(port, 7).unwrap();
    let sea = Hex::new(1, 0);
    map.insert(sea, HexCell::new("sea"));
    control.remove(&sea);
    let shore = Hex::new(2, 0);
    control.insert(shore, B);
    let mut setup = setup(
        map,
        control,
        vec![
            unit("missile_boat", A, port),
            unit("infantry", A, port),
            unit("infantry", B, shore),
        ],
    );
    setup.sources.push(SupplySource {
        hex: shore,
        value: 10,
    });
    let (mut game, _) = GameState::new(common::data().into(), setup).unwrap();
    assert_eq!(game.unit_at(port).unwrap().id, UnitId(2));
    assert_eq!(game.naval_unit(UnitId(1)).unwrap().hex, port);
    assert!(game.path_to(UnitId(2), sea).unwrap().is_none());
    assert_eq!(game.naval_path_to(UnitId(1), sea).unwrap(), Some(vec![sea]));
    game.apply(Command::NavalMove {
        unit: UnitId(1),
        path: vec![sea],
    })
    .unwrap();
    assert_eq!(game.controller(sea), None);
    assert_eq!(game.naval_unit(UnitId(1)).unwrap().ap_halves, 14);
    let params = game.naval_fire_params(UnitId(1), UnitId(3)).unwrap();
    // At 90% readiness, 10 steps and half shots give n=5. Expected hits
    // are 5 × (0.30 + 0.06 × (2 − 4)) = 0.90 against unentrenched infantry.
    assert_eq!(params.n, 5);
    assert_eq!((params.a, params.d), (2.0, 4.0));
    common::assert_close(params.p, 0.18, 0.01, "coastal fire probability");
    let experience = game.unit(UnitId(3)).unwrap().exp;
    let events = game
        .apply(Command::NavalBombard {
            unit: UnitId(1),
            target: UnitId(3),
        })
        .unwrap();
    assert!(events
        .iter()
        .any(|e| matches!(e, Event::NavalBombarded { params: actual, .. } if *actual == params)));
    assert_eq!(game.unit(UnitId(3)).unwrap().exp, experience);
    assert_eq!(game.naval_unit(UnitId(1)).unwrap().ap_halves, 0);
}

fn loss_of_port(fallback: bool) -> (GameState, Hex, Hex) {
    let (mut map, mut control) = board();
    let port = Hex::new(1, 0);
    let refuge = Hex::new(3, 0);
    let sea = Hex::new(2, 0);
    let invader = Hex::new(0, 0);
    map.insert(port, HexCell::new("city"));
    map.add_port(port, 7).unwrap();
    map.insert(sea, HexCell::new("sea"));
    control.remove(&sea);
    control.insert(invader, B);
    if fallback {
        map.insert(refuge, HexCell::new("city"));
        map.add_port(refuge, 7).unwrap();
        control.insert(refuge, A);
    }
    let setup = setup(
        map,
        control,
        vec![unit("missile_boat", A, port), unit("infantry", B, invader)],
    );
    let (mut game, _) = GameState::new(common::data().into(), setup).unwrap();
    game.apply(Command::EndPhase).unwrap();
    (game, port, refuge)
}

#[test]
fn r_turn_03_naval_rebase_to_open_port_at_capture() {
    let (mut game, port, refuge) = loss_of_port(true);
    let u = game.naval_unit(UnitId(1)).unwrap();
    let before = u.readiness_pct(&game.data().rules.readiness);
    let events = game
        .apply(Command::Move {
            unit: UnitId(2),
            path: vec![port],
        })
        .unwrap();
    assert!(events.contains(&Event::NavalRebased {
        unit: UnitId(1),
        from: port,
        to: refuge
    }));
    let rebased = game.naval_unit(UnitId(1)).unwrap();
    assert_eq!(rebased.hex, refuge);
    assert_eq!(
        rebased.readiness_pct(&game.data().rules.readiness),
        before.saturating_sub(30)
    );
}

#[test]
fn r_turn_03_naval_rebase_destroys_ship_if_no_port() {
    let (mut game, port, _) = loss_of_port(false);
    let events = game
        .apply(Command::Move {
            unit: UnitId(2),
            path: vec![port],
        })
        .unwrap();
    assert!(events.contains(&Event::NavalDestroyed { unit: UnitId(1) }));
    assert!(game.naval_unit(UnitId(1)).is_none());
}

#[test]
fn r_nav_02_port_blockade_halves_income_once_and_lifts_without_eroding_source() {
    let (mut map, mut control) = board();
    let port = Hex::new(4, 0);
    map.insert(port, HexCell::new("city"));
    map.add_port(port, 7).unwrap();
    let station = Hex::new(3, 0);
    let far = Hex::new(2, 0);
    let spare = Hex::new(1, 0);
    for sea in [station, far, spare] {
        map.insert(sea, HexCell::new("sea"));
        control.remove(&sea);
    }
    let mut setup = setup(
        map,
        control,
        vec![
            unit("missile_boat", A, station),
            unit("missile_boat", A, Hex::new(3, 1)),
        ],
    );
    // Two boats adjacent to one port still give −2 supply and a single income reduction.
    setup.map.insert(Hex::new(3, 1), HexCell::new("sea"));
    setup.control.remove(&Hex::new(3, 1));
    setup.sides[1].mpp = 40;
    setup.cities.push(CityValue {
        hex: port,
        value: 9,
    });
    setup.sources.push(SupplySource {
        hex: port,
        value: 10,
    });
    let (mut game, _) = GameState::new(common::data().into(), setup).unwrap();
    assert_eq!(game.source(port).unwrap().current, 10);
    let events = game.apply(Command::EndPhase).unwrap();
    assert_eq!(game.hex_supply(B).unwrap().get(port), 8);
    assert_eq!(game.source(port).unwrap().current, 8);
    assert_eq!(game.source(port).unwrap().base, 10);
    // 9 × 8/10 × 0.5 = 3.6 MPP before R-ECO-01 rounding.
    assert!(events.iter().any(|e| matches!(
        e,
        Event::IncomeReceived {
            side: B,
            amount: 4,
            total: 44,
        }
    )));
    assert_eq!(game.sides()[0].mpp, 0);
    assert_eq!(game.sides()[1].mpp, 44);
    game.apply(Command::EndPhase).unwrap();
    game.apply(Command::NavalMove {
        unit: UnitId(1),
        path: vec![far],
    })
    .unwrap();
    game.apply(Command::NavalMove {
        unit: UnitId(2),
        path: vec![station],
    })
    .unwrap();
    // Only the second boat is still adjacent. Turn 3 moves it out as well.
    game.apply(Command::EndPhase).unwrap();
    game.apply(Command::EndPhase).unwrap();
    game.apply(Command::NavalMove {
        unit: UnitId(1),
        path: vec![spare],
    })
    .unwrap();
    game.apply(Command::NavalMove {
        unit: UnitId(2),
        path: vec![far],
    })
    .unwrap();
    assert_eq!(game.source(port).unwrap().current, 8);
    let events = game.apply(Command::EndPhase).unwrap();
    assert_eq!(game.hex_supply(B).unwrap().get(port), 10);
    assert!(events.iter().any(|e| matches!(
        e,
        Event::IncomeReceived {
            side: B,
            amount: 9,
            total: 57,
        }
    )));
}

#[test]
fn r_nav_03_distant_blockade_is_charged_for_the_configured_owner_phases() {
    use ceasefire_core::game::{Effect, Predicate, ScenarioEvent};

    let (map, control) = board();
    let mut setup = setup(map, control, vec![]);
    setup.sides[1].mpp = 40;
    setup.events.push(ScenarioEvent {
        id: "strait".into(),
        important: false,
        window: None,
        window_group: None,
        repeatable: false,
        phase_of: Some(A),
        trigger: Predicate::Turn { turn: 1 },
        conditions: vec![],
        effects: vec![Effect::DistantBlockade {
            side: B,
            mpp: 4,
            phases: 2,
        }],
    });
    let (mut game, _) = GameState::new(common::data().into(), setup).unwrap();
    for remaining in [1, 0] {
        let events = game.apply(Command::EndPhase).unwrap();
        assert!(events
            .iter()
            .any(|e| matches!(e, Event::DistantBlockadeCharged {
            side: B, id, mpp_lost: 4, phases_left,
        } if id == "strait" && *phases_left == remaining)));
        game.apply(Command::EndPhase).unwrap();
    }
    let events = game.apply(Command::EndPhase).unwrap();
    assert!(!events
        .iter()
        .any(|e| matches!(e, Event::DistantBlockadeCharged { .. })));
}

fn amphibious(defender: bool) -> (GameState, Hex, Hex) {
    let (mut map, mut control) = board();
    let port = Hex::new(1, 0);
    let launch = Hex::new(2, 0);
    let beach = Hex::new(4, 0);
    map.insert(port, HexCell::new("city"));
    map.add_port(port, 7).unwrap();
    for sea in [launch, Hex::new(3, 0), Hex::new(3, -1)] {
        map.insert(sea, HexCell::new("sea"));
        control.remove(&sea);
    }
    let mut units = vec![unit("infantry", A, port)];
    if defender {
        units.push(unit("infantry", B, beach));
        units.push(unit("missile_boat", B, Hex::new(3, -1)));
    }
    let mut setup = setup(map, control, units);
    setup.sources.push(SupplySource {
        hex: port,
        value: 10,
    });
    let (game, _) = GameState::new(common::data().into(), setup).unwrap();
    (game, launch, beach)
}

#[test]
fn r_nav_04_transport_sails_and_lands_on_adjacent_coast() {
    let (mut game, launch, beach) = amphibious(false);
    let id = UnitId(1);
    game.apply(Command::NavalEmbark {
        unit: id,
        at: launch,
    })
    .unwrap();
    assert!(game.unit(id).is_none());
    assert!(game.naval_transported(id));
    assert_eq!(game.naval_unit(id).unwrap().ap_halves, 0);
    assert!(game.naval_reachable(id).unwrap().is_empty());
    let before = game.clone();
    assert!(game
        .apply(Command::NavalLand {
            unit: id,
            to: beach
        })
        .is_err());
    assert_eq!(before, game);
    game.apply(Command::EndPhase).unwrap();
    game.apply(Command::EndPhase).unwrap();
    assert_eq!(game.naval_unit(id).unwrap().ap_halves, 16);
    assert_eq!(game.naval_unit(id).unwrap().strikes_left, 0);
    assert!(!game.landing_targets(id).unwrap().contains(&beach));
    assert_eq!(game.naval_path_to(id, Hex::new(1, 0)).unwrap(), None);
    let adjacent_sea = Hex::new(3, 0);
    assert_eq!(
        game.naval_path_to(id, adjacent_sea).unwrap(),
        Some(vec![adjacent_sea])
    );
    game.apply(Command::NavalMove {
        unit: id,
        path: vec![adjacent_sea],
    })
    .unwrap();
    assert_eq!(game.naval_unit(id).unwrap().ap_halves, 14);
    assert!(game.landing_targets(id).unwrap().contains(&beach));
    game.apply(Command::NavalLand {
        unit: id,
        to: beach,
    })
    .unwrap();
    let landed = game.unit(id).unwrap();
    assert_eq!(landed.hex, beach);
    assert_eq!(landed.naval_landing_penalty_pct, 30);
    assert_eq!(landed.ap_halves, 0);
    assert!(!landed.can_move);
    assert_eq!(game.controller(beach), Some(A));
    assert!(game.naval_at(adjacent_sea).is_none());
}

#[test]
fn r_nav_04_contested_landing_and_transport_have_half_combat_values() {
    let (mut game, launch, beach) = amphibious(true);
    let infantry_class = game.data().units.get("infantry").unwrap();
    let base_defense = infantry_class.defense.ground.unwrap();
    let normal_soft_attack = infantry_class.attack.soft;
    game.apply(Command::NavalEmbark {
        unit: UnitId(1),
        at: launch,
    })
    .unwrap();
    game.apply(Command::EndPhase).unwrap();
    // Missile boats use naval attack 5 against amphibious transports.
    let shot = game.naval_fire_params(UnitId(3), UnitId(1)).unwrap();
    assert_eq!(shot.a, 5.0);
    assert_eq!(shot.d, base_defense * 0.5);
    assert!(game.naval_fire_params(UnitId(1), UnitId(3)).is_err());
    game.apply(Command::EndPhase).unwrap();
    let adjacent_sea = Hex::new(3, 0);
    game.apply(Command::NavalMove {
        unit: UnitId(1),
        path: vec![adjacent_sea],
    })
    .unwrap();
    let forecast = game
        .forecast_naval_landing(UnitId(1), beach)
        .unwrap()
        .unwrap();
    // On turn 2 it is night: normal attack × 0.8 × 0.5, with zero experience.
    common::assert_close(
        forecast.exchange.vs_defender.a,
        normal_soft_attack * 0.8 * 0.5,
        0.01,
        "landing attack",
    );
    let events = game
        .apply(Command::NavalLand {
            unit: UnitId(1),
            to: beach,
        })
        .unwrap();
    assert!(events.iter().any(
        |e| matches!(e, Event::CombatResolved { exchange, .. } if *exchange == forecast.exchange)
    ));
    assert!(events.contains(&Event::NavalLandingRepelled {
        unit: UnitId(1),
        to: beach
    }));
    let transport = game.naval_unit(UnitId(1)).unwrap();
    assert_eq!(transport.hex, adjacent_sea);
    assert_eq!(transport.naval_landing_penalty_pct, 0);
    assert_eq!(transport.ap_halves, 0);
}
