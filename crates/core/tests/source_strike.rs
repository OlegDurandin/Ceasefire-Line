mod common;

use ceasefire_core::game::{Command, Event, GameState, UnitId};
use ceasefire_core::hex::Hex;
use ceasefire_core::supply::SupplySource;
use ceasefire_core::tech::TechBranch;
use common::scenario::{board, setup, unit, A, B};

const SOURCE: Hex = Hex::new(4, 0);
const BOMBER: UnitId = UnitId(1);

fn game(flag: bool, occupied: bool, value: u8, with_sam: bool) -> GameState {
    let (mut map, control) = board();
    let base = Hex::new(1, 0);
    map.add_airfield(base);
    let mut striker = unit("strike", A, base);
    if with_sam {
        striker.strength = 1;
    }
    let mut units = vec![striker];
    if occupied {
        units.push(unit("infantry", B, SOURCE));
    }
    if with_sam {
        units.push(unit("sam_mobile", B, Hex::new(4, 1)));
    }
    let mut setup = setup(map, control, units);
    setup.sources.push(SupplySource { hex: SOURCE, value });
    setup.sides[0].tech = setup.sides[0].tech.clone().with(TechBranch::Aviation, 2);
    setup.variants.insert("source_strike".to_owned(), flag);
    let mut data = common::data();
    if with_sam {
        // Make at least one SAM hit certain to exercise sortie cancellation.
        data.rules.combat.p_min = 1.0;
        data.rules.combat.p_max = 1.0;
    }
    GameState::new(data.into(), setup).unwrap().0
}

fn attack() -> Command {
    Command::AirStrikeSource {
        unit: BOMBER,
        hex: SOURCE,
    }
}

#[test]
fn r_air_05_source_8_to_5_repairs_to_6_and_cannot_drop_below_zero() {
    for (before, after) in [(8, 5), (1, 0), (0, 0)] {
        let mut game = game(true, false, before, false);
        let forecast = game
            .forecast_source_strike(BOMBER, SOURCE)
            .unwrap()
            .source_impact
            .unwrap();
        assert_eq!((forecast.before, forecast.after), (before, after));
        let events = game.apply(attack()).unwrap();
        assert!(events.contains(&Event::SourceStruck {
            unit: BOMBER,
            hex: SOURCE,
            impact: forecast
        }));
        assert_eq!(game.source(SOURCE).unwrap().current, after);
        game.apply(Command::EndPhase).unwrap();
        assert_eq!(
            game.source(SOURCE).unwrap().current,
            (after + 1).min(before)
        );
    }
}

#[test]
fn r_air_05_disabled_occupied_and_main_sources_refuse() {
    for (flag, occupied, value, reason) in [
        (false, false, 8, "SourceStrikeDisabled"),
        (true, true, 8, "SourceOccupied"),
        (true, false, 10, "SourceProtected"),
    ] {
        let mut game = game(flag, occupied, value, false);
        let before = game.clone();
        let err = game.apply(attack()).unwrap_err();
        assert!(err.to_string().contains(reason));
        assert_eq!(game, before);
    }
}

#[test]
fn r_air_05_sam_uses_the_same_sortie_and_can_prevent_damage() {
    let mut game = game(true, false, 8, true);
    let forecast = game.forecast_source_strike(BOMBER, SOURCE).unwrap();
    assert_eq!(forecast.umbrella.fire.len(), 1);
    let events = game.apply(attack()).unwrap();
    assert!(events
        .iter()
        .any(|e| matches!(e, Event::SamFire { target: BOMBER, .. })));
    assert!(game.air_unit(BOMBER).is_none());
    assert_eq!(game.source(SOURCE).unwrap().current, 8);
}

#[test]
fn r_air_05_source_cannot_be_struck_at_night() {
    let mut game = game(true, false, 8, false);
    game.apply(Command::EndPhase).unwrap();
    game.apply(Command::EndPhase).unwrap();
    assert!(game.is_night());
    assert!(game
        .forecast_source_strike(BOMBER, SOURCE)
        .unwrap_err()
        .to_string()
        .contains("Night"));
    assert!(game.apply(attack()).is_err());
    assert_eq!(game.source(SOURCE).unwrap().current, 8);
}

/// R-AIR-05, R-AI-01: the read-only what-if helpers match the core's own
/// supply and income recount after a real strike on the same state.
#[test]
fn r_air_05_what_if_source_value_matches_the_real_strike_recount() {
    let before = game(true, false, 8, false);
    let what_if = before.with_source_current(SOURCE, 5).unwrap();
    assert_eq!(before.source(SOURCE).unwrap().current, 8);
    let empty = Hex::new(2, 1);
    assert!(before.source(empty).is_none());
    assert!(before.with_source_current(empty, 5).is_none());
    let mut after = before.clone();
    after.apply(attack()).unwrap();
    assert_eq!(after.source(SOURCE).unwrap().current, 5);
    for side in [A, B] {
        assert_eq!(
            what_if.hex_supply(side).unwrap(),
            after.hex_supply(side).unwrap()
        );
        assert_eq!(
            what_if.income_now(side).unwrap(),
            after.income_now(side).unwrap()
        );
    }
}
