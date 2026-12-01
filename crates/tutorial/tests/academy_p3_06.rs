//! R-ACAD-03/R-TURN-02/R-MOVE-02: the company-scale bridge and boat lesson.
mod common;
use ceasefire_core::game::{Command, UnitId};
use ceasefire_core::scale::range_in_hexes;
use ceasefire_core::scenario::offset_to_axial;
use ceasefire_tutorial::{solution, Grade};
#[test]
fn r_tut_02_dniester92_solution_and_ceasefire() {
    let (mut s, l, sol) = common::lesson("academy_06_dniester92");
    assert_eq!(s.last_turn(), None);
    let raw = common::read(&common::root().join("scenarios/academy_06_dniester92/scenario.json"));
    let mut ai = common::ai(&raw, 1992);
    let r = solution::run(
        &mut s,
        &l,
        &sol,
        Some(&mut |s| ai.next(s)),
        |_, _, _| {},
        |_, _| {},
    )
    .unwrap();
    assert!(r.finished);
    assert_eq!(r.result.unwrap().grade, Grade::Excellent);
    assert_eq!(s.last_turn(), Some(5));
    assert_eq!(s.turn(), 5);
}
#[test]
fn r_turn_02_dniester92_company_clock_and_ranges() {
    let (s, _, _) = common::lesson("academy_06_dniester92");
    assert_eq!(s.hex_km(), 0.5);
    for (turn, hour, night) in [
        (1, 4, false),
        (2, 10, false),
        (3, 16, false),
        (4, 22, true),
        (5, 4, false),
    ] {
        let t = s.turn_time(turn);
        assert_eq!((t.hour, t.night), (hour, night));
    }
    assert_eq!(
        range_in_hexes(s.data().rules.supply.hq_bonus_radius_km, s.hex_km()),
        3
    );
    assert_eq!(
        range_in_hexes(s.data().rules.hq.attach_radius_km, s.hex_km()),
        4
    );
    assert_eq!(
        range_in_hexes(
            s.data().units.get("artillery").unwrap().range_km.unwrap(),
            s.hex_km()
        ),
        8
    );
}
#[test]
fn r_move_02_dniester92_boats_are_the_last_step() {
    let (mut s, _, _) = common::lesson("academy_06_dniester92");
    let to = offset_to_axial([8, 5]);
    let from = offset_to_axial([9, 5]);
    assert!(s.map().has_canal(from, to));
    assert!(!s.map().has_bridge(from, to));
    s.apply(Command::Move {
        unit: UnitId(2),
        path: vec![to],
    })
    .unwrap();
    assert_eq!(s.unit(UnitId(2)).unwrap().ap_halves, 0);
    let (mut s, _, _) = common::lesson("academy_06_dniester92");
    let err = s
        .apply(Command::Move {
            unit: UnitId(2),
            path: vec![to, offset_to_axial([7, 5])],
        })
        .unwrap_err();
    assert!(matches!(
        err,
        ceasefire_core::error::RuleError::IllegalMove {
            reason: ceasefire_core::error::MoveError::BoatCrossingNotLast,
            ..
        }
    ));
}
#[test]
fn r_move_02_dniester92_only_bridge_passes_vehicles() {
    let (mut s, _, _) = common::lesson("academy_06_dniester92");
    assert_eq!(s.map().bridges().count(), 1);
    let err = s
        .apply(Command::Move {
            unit: UnitId(1),
            path: vec![offset_to_axial([8, 4])],
        })
        .unwrap_err();
    assert!(matches!(
        err,
        ceasefire_core::error::RuleError::IllegalMove {
            reason: ceasefire_core::error::MoveError::Impassable,
            ..
        }
    ));
    s.apply(Command::Move {
        unit: UnitId(1),
        path: vec![offset_to_axial([8, 3])],
    })
    .unwrap();
}
#[test]
fn r_combat_03_dniester92_city_protects_the_garrison() {
    let dir = common::root().join("scenarios/academy_06_dniester92");
    let mut sc: serde_json::Value =
        serde_json::from_str(&common::read(&dir.join("scenario.json"))).unwrap();
    sc["units"][0]["hex"] = serde_json::json!([8, 3]);
    let mut map: serde_json::Value =
        serde_json::from_str(&common::read(&dir.join("map.json"))).unwrap();
    let mut control = map["control"][3].as_str().unwrap().as_bytes().to_vec();
    control[8] = b'0';
    map["control"][3] = String::from_utf8(control).unwrap().into();
    let forecast = |m: &serde_json::Value| {
        let setup = ceasefire_core::scenario::load_scenario(
            &sc.to_string(),
            &m.to_string(),
            Some(&common::read(&dir.join("events.json"))),
        )
        .unwrap();
        let s = ceasefire_core::game::GameState::new(common::data(), setup)
            .unwrap()
            .0;
        s.forecast_attack(UnitId(1), UnitId(6))
            .unwrap()
            .exchange
            .vs_defender
            .p
    };
    assert_eq!(map["terrain"][3].as_str().unwrap().as_bytes()[7], b'c');
    let city = forecast(&map);
    let mut row = map["terrain"][3].as_str().unwrap().as_bytes().to_vec();
    row[7] = b'p';
    map["terrain"][3] = String::from_utf8(row).unwrap().into();
    assert!(city < forecast(&map));
}
