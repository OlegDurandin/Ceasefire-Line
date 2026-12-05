//! R-TURN-02, R-SCALE-01 (decision 2026-12-01, `company_scale`): a
//! company-scale fixture — hex 0,5 km, turn 6 hours, ranges of the company
//! level from the scenario. Lesson 06 «Бендеры» will be built on it.

mod common;

use std::collections::BTreeMap;
use std::sync::Arc;

use ceasefire_core::game::{Command, Event, GameState, ScenarioSetup, UnitId};
use ceasefire_core::hex::Hex;
use ceasefire_core::map::{HexCell, HexMap};
use ceasefire_core::scale::{range_in_hexes, ClassRanges, RangeOverrides, ScaleSetup};
use ceasefire_core::scenario::load_scenario;
use ceasefire_core::time::TimeSetup;
use ceasefire_core::{AttackError, RuleError};

use common::scenario::{setup, unit, A, B};

/// A row of plain hexes q in 0..=12 (r = 0): side A holds q <= 1.
fn row() -> (HexMap, BTreeMap<Hex, ceasefire_core::side::SideId>) {
    let mut map = HexMap::default();
    let mut control = BTreeMap::new();
    for q in 0..=12 {
        map.insert(Hex::new(q, 0), HexCell::new("plain"));
        control.insert(Hex::new(q, 0), if q <= 1 { A } else { B });
    }
    (map, control)
}

/// The fixture's scale: 6-hour turns from 04:00, night 22:00–04:00 (one
/// turn in four); artillery 4 km, HQ bonus 1,5 km, attachment 2 km.
fn company() -> ScaleSetup {
    ScaleSetup {
        time: TimeSetup {
            turn_hours: Some(6),
            first_turn_hour: Some(4),
            night_start_hour: Some(22),
            night_end_hour: Some(4),
        },
        ranges: RangeOverrides {
            hq_bonus_radius_km: Some(1.5),
            attach_radius_km: Some(2.0),
            intercept_radius_km: None,
            recon_depth_km: None,
            units: BTreeMap::from([(
                "artillery".to_owned(),
                ClassRanges {
                    range_km: Some(4.0),
                    ..ClassRanges::default()
                },
            )]),
        },
    }
}

/// Artillery of A at (0,0), enemy infantry at (`q`,0), hex 0,5 km.
fn fixture(q: i32, scale: ScaleSetup) -> ScenarioSetup {
    let (map, control) = row();
    let mut s = setup(
        map,
        control,
        vec![
            unit("artillery", A, Hex::new(0, 0)),
            unit("infantry", B, Hex::new(q, 0)),
        ],
    );
    s.hex_km = Some(0.5);
    s.scale = scale;
    s
}

fn start(s: ScenarioSetup) -> Result<GameState, RuleError> {
    GameState::new(Arc::new(common::data()), s).map(|(g, _)| g)
}

#[test]
fn r_turn_02_company_scale_four_turns_a_day() {
    let mut s = start(fixture(6, company())).unwrap();
    assert_eq!(s.clock().turns_per_day(), 4);
    let mut nights = Vec::new();
    let mut started = Vec::new();
    for _ in 0..16 {
        if s.active_side() == A {
            nights.push((s.turn(), s.is_night()));
        }
        for e in s.apply(Command::EndPhase).unwrap() {
            if let Event::PhaseStarted { turn, night, .. } = e {
                started.push((turn, night));
            }
        }
    }
    let expected: Vec<(u32, bool)> = (1..=8).map(|t| (t, t % 4 == 0)).collect();
    assert_eq!(nights, expected, "night is the 4th turn of every day");
    for (turn, night) in started {
        assert_eq!(night, turn % 4 == 0, "PhaseStarted of turn {turn}");
    }
    let dates: Vec<(u32, u32)> = (1..=6)
        .map(|t| s.turn_time(t))
        .map(|t| (t.day, t.hour))
        .collect();
    assert_eq!(dates, [(0, 4), (0, 10), (0, 16), (0, 22), (1, 4), (1, 10)]);
}

#[test]
fn r_turn_02_default_clock_unchanged() {
    let s = start(fixture(6, ScaleSetup::default())).unwrap();
    assert_eq!(s.clock().turns_per_day(), 2);
    for t in 1..=10 {
        let time = s.turn_time(t);
        assert_eq!(time.night, t % 2 == 0);
        assert_eq!(time.day, (t - 1) / 2);
    }
}

#[test]
fn r_scale_01_company_ranges_in_hexes() {
    let s = start(fixture(6, company())).unwrap();
    let rules = &s.data().rules;
    assert_eq!(
        range_in_hexes(rules.supply.hq_bonus_radius_km, s.hex_km()),
        3
    );
    assert_eq!(range_in_hexes(rules.hq.attach_radius_km, s.hex_km()), 4);
    let art = s.data().units.get("artillery").unwrap().range_km.unwrap();
    assert_eq!(range_in_hexes(art, s.hex_km()), 8);
    // Not overridden: the data file's value, converted as before.
    assert_eq!(
        range_in_hexes(rules.air.intercept_radius_km, s.hex_km()),
        200
    );

    // 4 km at 0,5 km: 8 hexes in range, 9 out of it.
    let mut near = start(fixture(8, company())).unwrap();
    near.apply(Command::Bombard {
        unit: UnitId(1),
        target: UnitId(2),
    })
    .expect("8 hexes = 4 km");
    let mut far = start(fixture(9, company())).unwrap();
    let r = far.apply(Command::Bombard {
        unit: UnitId(1),
        target: UnitId(2),
    });
    assert!(
        matches!(
            r,
            Err(RuleError::IllegalAttack {
                reason: AttackError::OutOfRange,
                ..
            })
        ),
        "{r:?}"
    );
    // Without the override the brigade artillery (20 km = 40 hexes) reaches.
    let mut brigade = start(fixture(9, ScaleSetup::default())).unwrap();
    brigade
        .apply(Command::Bombard {
            unit: UnitId(1),
            target: UnitId(2),
        })
        .expect("20 km = 40 hexes");
}

#[test]
fn r_scale_01_bad_range_overrides_refused() {
    let with = |id: &str, r: ClassRanges| {
        let mut sc = company();
        sc.ranges.units = BTreeMap::from([(id.to_owned(), r)]);
        start(fixture(6, sc)).is_err()
    };
    assert!(with(
        "paratroops",
        ClassRanges {
            range_km: Some(3.0),
            ..ClassRanges::default()
        }
    ));
    // Infantry has no range to replace.
    assert!(with(
        "infantry",
        ClassRanges {
            range_km: Some(3.0),
            ..ClassRanges::default()
        }
    ));
    assert!(with(
        "artillery",
        ClassRanges {
            range_km: Some(0.0),
            ..ClassRanges::default()
        }
    ));
}

/// Decision 2026-12-01: «per phase» and «per turn» numbers (supply drop in
/// a pocket, attrition, siege, entrenchment, readiness, purchase delay) are
/// not scaled by `turn_hours`: a phase is the unit of activity, as AP are per
/// hex (R-SCALE-01). With the night switched off the same game on 12-hour
/// and 6-hour turns gives the same log.
#[test]
fn r_turn_02_tempo_per_phase_not_scaled() {
    let play = |turn_hours: u32| {
        let mut sc = fixture(6, ScaleSetup::default());
        sc.scale.time = TimeSetup {
            turn_hours: Some(turn_hours),
            first_turn_hour: Some(0),
            night_start_hour: Some(0),
            night_end_hour: Some(0),
        };
        // B has no source: its infantry loses supply and steps in a pocket.
        sc.units.push(unit("infantry", A, Hex::new(1, 0)));
        let (mut s, mut log) = GameState::new(Arc::new(common::data()), sc).unwrap();
        for _ in 0..12 {
            log.extend(s.apply(Command::EndPhase).unwrap());
        }
        (log, s)
    };
    let (log12, s12) = play(12);
    let (log6, s6) = play(6);
    assert_eq!(log12, log6);
    let b = s6.unit(UnitId(2)).unwrap();
    assert!(b.supply < 8, "the pocket is exercised");
    assert!(
        s6.unit(UnitId(3)).unwrap().entrenchment > 0,
        "entrenchment grows"
    );
    assert_eq!(s12.unit(UnitId(2)), s6.unit(UnitId(2)));
}

#[test]
fn r_scale_01_company_scale_from_scenario_json() {
    let scenario = r#"{
        "id": "company_fixture",
        "hex_km": 0.5,
        "supply_decay_ap": 40,
        "seed": 1,
        "time": {"turn_hours": 6, "first_turn_hour": 4, "night_start_hour": 22, "night_end_hour": 4},
        "ranges": {"hq_bonus_radius_km": 1.5, "attach_radius_km": 2, "units": {"artillery": {"range_km": 4}}},
        "sides": [
            {"id": 0, "key": "a", "national_morale_pct": 100},
            {"id": 1, "key": "b", "national_morale_pct": 100}
        ],
        "sources": [{"hex": [0, 0], "value": 8}],
        "units": [
            {"class": "artillery", "side": 0, "hex": [0, 0], "strength": 10, "morale_pct": 90},
            {"class": "infantry", "side": 1, "hex": [3, 0], "strength": 10, "morale_pct": 90}
        ]
    }"#;
    let map = r#"{
        "width": 4, "height": 1,
        "legend": {".": {"terrain": "plain"}},
        "terrain": ["...."],
        "control_legend": {"0": 0, "1": 1},
        "control": ["0011"]
    }"#;
    let setup = load_scenario(scenario, map, None).expect("scenario parses");
    assert_eq!(setup.scale, company());
    let s = start(setup).unwrap();
    assert!(s.turn_time(4).night);
    assert_eq!(s.turn_time(5).day, 1);
}
