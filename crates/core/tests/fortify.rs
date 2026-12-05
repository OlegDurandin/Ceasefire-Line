mod common;

use ceasefire_core::game::{Command, Event, GameState, UnitId};
use ceasefire_core::hex::Hex;
use common::scenario::{board, setup, unit, A, B};

fn start(flag: bool, adjacent: bool) -> GameState {
    let (map, control) = board();
    let mut engineer = unit("engineer", A, Hex::new(1, 0));
    engineer.supply = Some(5);
    let enemy = if adjacent {
        Hex::new(2, 0)
    } else {
        Hex::new(3, 0)
    };
    let mut setup = setup(
        map,
        control,
        vec![engineer, common::scenario::hq(B, enemy, 5)],
    );
    setup.variants.insert("fortify".into(), flag);
    GameState::new(common::data().into(), setup).unwrap().0
}

#[test]
fn r_eng_01_uses_ordinary_entrenchment_and_loses_the_fort_on_capture() {
    let mut game = start(true, false);
    let hex = Hex::new(1, 0);
    let id = UnitId(1);
    // The scenario setup already ran phase start. Move the engineer off the
    // site by retreat in other tests; here verify just the construction.
    assert_eq!(game.entrenchment_cap(hex).unwrap(), 2);
    assert_eq!(
        game.apply(Command::Fortify { unit: id }).unwrap(),
        [Event::FortificationStarted { unit: id, hex }]
    );
    assert_eq!(game.unit(id).unwrap().ap_halves, 0);
    game.apply(Command::EndPhase).unwrap();
    assert_eq!(game.entrenchment_cap(hex).unwrap(), 2);
    let events = game.apply(Command::EndPhase).unwrap();
    assert!(events.contains(&Event::FortificationCompleted { unit: id, hex }));
    assert_eq!(game.entrenchment_cap(hex).unwrap(), 4);
    game.apply(Command::Move {
        unit: id,
        path: vec![Hex::new(0, 0)],
    })
    .unwrap();
    game.apply(Command::EndPhase).unwrap();
    let events = game
        .apply(Command::Move {
            unit: UnitId(2),
            path: vec![Hex::new(2, 0), hex],
        })
        .unwrap();
    assert!(events.contains(&Event::FortificationRemoved { hex }));
    assert_eq!(game.entrenchment_cap(hex).unwrap(), 2);
}

#[test]
fn r_eng_01_disabled_refuses_without_changes() {
    let mut game = start(false, false);
    let before = game.clone();
    assert!(game
        .apply(Command::Fortify { unit: UnitId(1) })
        .unwrap_err()
        .to_string()
        .contains("Disabled"));
    assert_eq!(game, before);
}

#[test]
fn r_eng_01_adjacent_hq_without_zoc_and_objective_allow_fortification() {
    use ceasefire_core::game::Objective;
    let (map, control) = board();
    let site = Hex::new(1, 0);
    let mut engineer = unit("engineer", A, site);
    engineer.supply = Some(0);
    let mut setup = setup(
        map,
        control,
        vec![engineer, common::scenario::hq(B, Hex::new(2, 0), 5)],
    );
    setup.variants.insert("fortify".into(), true);
    setup.objectives.push(Objective {
        hex: site,
        nm_value: 5,
        vp: 10,
        income: 0,
    });
    let (mut game, _) = GameState::new(common::data().into(), setup).unwrap();

    game.apply(Command::Fortify { unit: UnitId(1) }).unwrap();
    game.apply(Command::EndPhase).unwrap();
    game.apply(Command::EndPhase).unwrap();
    assert_eq!(game.entrenchment_cap(site).unwrap(), 4);
}

fn after_air_strike() -> (GameState, Hex) {
    let (mut map, control) = board();
    let site = Hex::new(1, 0);
    let enemy_base = Hex::new(4, 0);
    map.add_airfield(enemy_base);
    let mut engineer = unit("engineer", A, site);
    engineer.strength = 1;
    let mut setup = setup(
        map,
        control,
        vec![
            engineer,
            unit("strike", B, enemy_base),
            common::scenario::hq(B, Hex::new(2, 0), 5),
        ],
    );
    setup.variants.insert("fortify".into(), true);
    let mut data = common::data();
    data.rules.combat.p_min = 1.0;
    data.rules.combat.p_max = 1.0;
    let (mut game, _) = GameState::new(data.into(), setup).unwrap();

    game.apply(Command::Fortify { unit: UnitId(1) }).unwrap();
    game.apply(Command::EndPhase).unwrap();
    game.apply(Command::AirStrike {
        unit: UnitId(2),
        target: UnitId(1),
    })
    .unwrap();
    assert!(game.unit(UnitId(1)).is_none());
    (game, site)
}

#[test]
fn r_eng_01_work_finishes_after_engineer_dies() {
    let (mut game, site) = after_air_strike();
    let events = game.apply(Command::EndPhase).unwrap();
    assert!(events.contains(&Event::FortificationCompleted {
        unit: UnitId(1),
        hex: site
    }));
    assert_eq!(game.entrenchment_cap(site).unwrap(), 4);
}

#[test]
fn r_eng_01_capture_cancels_pending_work() {
    let (mut game, site) = after_air_strike();
    let events = game
        .apply(Command::Move {
            unit: UnitId(3),
            path: vec![site],
        })
        .unwrap();
    assert!(events.contains(&Event::FortificationCancelled {
        unit: UnitId(1),
        hex: site
    }));
    game.apply(Command::EndPhase).unwrap();
    assert_eq!(game.entrenchment_cap(site).unwrap(), 2);
    assert_eq!(game.fortifications().count(), 0);
}
