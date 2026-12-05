mod common;

use ceasefire_core::combat::Variance;
use ceasefire_core::game::{Command, Event, GameState, UnitId};
use ceasefire_core::hex::Hex;
use ceasefire_core::map::HexCell;
use ceasefire_core::tactical::TacticalOutcome;

use common::scenario::{board, setup, unit, A, B};

const START: Hex = Hex::new(0, 0);
const ROAD: Hex = Hex::new(1, 0);
const NEAR: Hex = Hex::new(2, 0);
const FAR: Hex = Hex::new(3, 0);
const MOVER: UnitId = UnitId(1);
const TARGET: UnitId = UnitId(2);

fn bridge_on_road(foothold: bool) -> GameState {
    let (mut map, mut control) = board();
    map.insert(START, HexCell::new("city"));
    map.add_port(START, 0).unwrap();
    let sea = Hex::new(0, -1);
    map.insert(sea, HexCell::new("sea"));
    control.remove(&sea);
    map.add_road(START, ROAD).unwrap();
    map.add_road(ROAD, NEAR).unwrap();
    map.add_track(START, Hex::new(0, 1)).unwrap();
    map.add_canal(NEAR, FAR).unwrap();
    if foothold {
        control.insert(FAR, A);
    }
    let scenario = setup(map, control, vec![unit("roller_bridge", A, START)]);
    GameState::new(common::data().into(), scenario).unwrap().0
}

#[test]
fn r_move_02_roller_bridge_uses_only_roads_and_deploys_immediately() {
    let mut game = bridge_on_road(true);
    let original = game.unit(MOVER).unwrap();
    assert_eq!(original.ap_halves, 2);
    assert_eq!(original.strikes_left, 0);
    assert!(game.zoc_against(B).is_empty());
    assert!(game.embark_targets(MOVER).unwrap().is_empty());
    assert!(game.transfer_route(MOVER, NEAR).is_err());
    assert!(game.path_to(MOVER, Hex::new(0, 1)).unwrap().is_none());
    assert!(game
        .apply(Command::Move {
            unit: MOVER,
            path: vec![Hex::new(0, 1)]
        })
        .is_err());
    assert_eq!(game.path_to(MOVER, NEAR).unwrap(), Some(vec![ROAD, NEAR]));
    game.apply(Command::Move {
        unit: MOVER,
        path: vec![ROAD, NEAR],
    })
    .unwrap();
    assert_eq!(game.unit(MOVER).unwrap().ap_halves, 0);
    let morale = game.sides()[0].national_morale_pct;
    let events = game
        .apply(Command::BuildBridge {
            unit: MOVER,
            toward: FAR,
        })
        .unwrap();
    assert!(events.contains(&Event::RollerBridgeDeployed {
        unit: MOVER,
        side: A,
        a: NEAR,
        b: FAR
    }));
    assert!(game.map().has_bridge(NEAR, FAR));
    assert!(game.unit(MOVER).is_none());
    assert_eq!(game.sides()[0].national_morale_pct, morale);
}

#[test]
fn r_move_02_roller_bridge_requires_control_of_far_bank() {
    let mut game = bridge_on_road(false);
    game.apply(Command::Move {
        unit: MOVER,
        path: vec![ROAD, NEAR],
    })
    .unwrap();
    let before = game.clone();
    assert!(game
        .apply(Command::BuildBridge {
            unit: MOVER,
            toward: FAR
        })
        .unwrap_err()
        .to_string()
        .contains("NoFriendlyFoothold"));
    assert_eq!(game, before);
}

#[test]
fn r_move_02_roller_bridge_destruction_matches_ground_bombardment_and_air_forecasts() {
    let mut target = unit("roller_bridge", B, FAR);
    target.strength = 8;
    for (class, command) in [
        (
            "infantry",
            Command::Attack {
                unit: MOVER,
                target: TARGET,
            },
        ),
        (
            "artillery",
            Command::Bombard {
                unit: MOVER,
                target: TARGET,
            },
        ),
        (
            "strike",
            Command::AirStrike {
                unit: MOVER,
                target: TARGET,
            },
        ),
    ] {
        let (mut map, control) = board();
        map.add_airfield(NEAR);
        let scenario = setup(map, control, vec![unit(class, A, NEAR), target.clone()]);
        let (game, _) = GameState::new(common::data().into(), scenario).unwrap();
        let losses = match command {
            Command::Attack { .. } => game.forecast_attack(MOVER, TARGET).unwrap().defender_losses,
            Command::Bombard { .. } => game.forecast_bombard(MOVER, TARGET).unwrap(),
            Command::AirStrike { .. } => {
                game.forecast_air_strike(MOVER, TARGET)
                    .unwrap()
                    .strike_losses
            }
            _ => unreachable!(),
        };
        assert_eq!((losses.low, losses.expected, losses.high), (8, 8.0, 8));
        for variance in [Variance::Binomial, Variance::Sc] {
            let mut clone = game.clone();
            clone.set_variance(variance);
            let events = clone.apply(command.clone()).unwrap();
            assert!(events.contains(&Event::UnitDestroyed { unit: TARGET }));
            assert!(clone.unit(TARGET).is_none());
        }
        if matches!(command, Command::Attack { .. }) {
            let mut clone = game.clone();
            let events = clone
                .apply(Command::DeclareAttack {
                    unit: MOVER,
                    target: TARGET,
                })
                .unwrap();
            let Event::CombatDeclared { combat, .. } = events[0] else {
                panic!("expected a declared combat");
            };
            let events = clone
                .apply(Command::ResolveCombat {
                    combat,
                    outcome: Some(TacticalOutcome::AttackerRout),
                })
                .unwrap();
            assert!(events.contains(&Event::UnitDestroyed { unit: TARGET }));
        }
    }
}
