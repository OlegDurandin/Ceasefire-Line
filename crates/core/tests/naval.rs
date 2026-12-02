mod common;

use ceasefire_core::game::{Command, Event, GameState, UnitId};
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
