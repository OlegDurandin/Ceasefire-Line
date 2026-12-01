//! R-AIR-03 (stage 5) in the game: SAM umbrellas fire at a sortie before the
//! strike, R-TECH-01 EW, R-AIR-02 «подавление ПВО», R-AIR-04 helicopter
//! transfer under an umbrella. Fixture: A's strike aircraft against B's
//! infantry at (4, 0) under 0, 1 or 2 of B's umbrellas.

mod common;

use ceasefire_core::error::RuleError;
use ceasefire_core::game::{
    CityValue, Command, Event, GameState, HeliError, ScenarioSetup, UnitId, UnitSetup,
};
use ceasefire_core::hex::Hex;
use ceasefire_core::tech::{TechBranch, TechLevels};

use common::assert_close;
use common::scenario::{board, setup, start, unit, A, B};

const A_CITY: Hex = Hex { q: 0, r: 0 };
const TARGET_HEX: Hex = Hex { q: 4, r: 0 };
const STRIKE: UnitId = UnitId(1);
const TARGET: UnitId = UnitId(2);
/// The first extra unit.
const SAM1: UnitId = UnitId(4);

/// A (aviation 2, EW `ew`) strikes B's infantry; `extra` are units 4, 5, …
fn fixture(ew: u8, extra: Vec<UnitSetup>) -> ScenarioSetup {
    let (map, control) = board();
    let mut units = vec![
        unit("strike", A, A_CITY),
        unit("infantry", B, TARGET_HEX),
        unit("infantry", A, Hex::new(1, 0)),
    ];
    units.extend(extra);
    let mut sc = setup(map, control, units);
    sc.cities = vec![CityValue {
        hex: A_CITY,
        value: 1,
    }];
    sc.sides[0].tech = TechLevels::default()
        .with(TechBranch::Aviation, 2)
        .with(TechBranch::Ew, ew);
    sc.sides[1].tech = TechLevels::default().with(TechBranch::AirDefense, 2);
    sc
}

fn sam(class: &str, hex: Hex) -> UnitSetup {
    unit(class, B, hex)
}

fn sam_events(events: &[Event]) -> Vec<(UnitId, UnitId, f64, u32, u8)> {
    events
        .iter()
        .filter_map(|e| match e {
            Event::SamFire {
                target,
                sam,
                params,
                losses,
            } => Some((*target, *sam, params.p, params.n, *losses)),
            _ => None,
        })
        .collect()
}

#[test]
fn r_air_03_no_umbrella_no_sam_fire() {
    let mut s = start(fixture(1, vec![]));
    let f = s.forecast_air_strike(STRIKE, TARGET).unwrap();
    assert!(f.umbrella.fire.is_empty());
    assert_eq!(f.umbrella.losses.expected, 0.0);
    let events = s
        .apply(Command::AirStrike {
            unit: STRIKE,
            target: TARGET,
        })
        .unwrap();
    assert!(sam_events(&events).is_empty());
}

#[test]
fn r_air_03_one_umbrella_fires_before_the_strike_as_forecast() {
    // Mobile SAM, radius 20 km = 2 hexes: (6, 0) covers (4, 0).
    let mut s = start(fixture(1, vec![sam("sam_mobile", Hex::new(6, 0))]));
    let f = s.forecast_air_strike(STRIKE, TARGET).unwrap();
    assert_eq!(f.umbrella.fire.len(), 1);
    let shot = f.umbrella.fire[0].params;
    assert_eq!(f.umbrella.fire[0].sam, SAM1);
    // R-AIR-03: n = round(Strength × Readiness × 0,3); p = 0,30 + 0,06 × (9 − 5).
    let rdy = s
        .unit(SAM1)
        .unwrap()
        .readiness_pct(&s.data().rules.readiness);
    let n = (10.0 * f64::from(rdy) / 100.0 * 0.3 + 0.5).floor() as u32;
    assert_eq!(shot.n, n);
    assert_close(shot.p, 0.54, 1e-9, "p SAM: air attack 9 vs air defense 5");
    assert!(f.umbrella.losses.expected > 0.0);
    let events = s
        .apply(Command::AirStrike {
            unit: STRIKE,
            target: TARGET,
        })
        .unwrap();
    let fired = sam_events(&events);
    assert_eq!(fired.len(), 1);
    assert_eq!((fired[0].0, fired[0].1), (STRIKE, SAM1));
    assert_eq!(
        (fired[0].2, fired[0].3),
        (shot.p, shot.n),
        "forecast = resolution"
    );
    // The barrage comes before the strike.
    let sam_at = events
        .iter()
        .position(|e| matches!(e, Event::SamFire { .. }))
        .unwrap();
    if let Some(strike_at) = events
        .iter()
        .position(|e| matches!(e, Event::AirStrike { .. }))
    {
        assert!(sam_at < strike_at);
    }
}

#[test]
fn r_air_03_mean_losses_match_the_forecast() {
    let mut total = 0.0;
    let runs = 400;
    let mut expected = 0.0;
    for seed in 0..runs {
        let mut sc = fixture(
            1,
            vec![
                sam("sam_mobile", Hex::new(6, 0)),
                sam("sam_mobile", Hex::new(5, 1)),
            ],
        );
        sc.seed = seed;
        let mut s = start(sc);
        expected = s
            .forecast_air_strike(STRIKE, TARGET)
            .unwrap()
            .umbrella
            .losses
            .expected;
        let events = s
            .apply(Command::AirStrike {
                unit: STRIKE,
                target: TARGET,
            })
            .unwrap();
        total += sam_events(&events)
            .iter()
            .map(|e| f64::from(e.4))
            .sum::<f64>();
    }
    assert_close(
        total / f64::from(runs as u32),
        expected,
        0.2,
        "mean SAM losses",
    );
}

#[test]
fn r_air_03_second_sam_fires_at_p_times_0_8() {
    let s = start(fixture(
        1,
        vec![
            sam("sam_mobile", Hex::new(6, 0)),
            sam("sam_mobile", Hex::new(5, 1)),
        ],
    ));
    let f = s.forecast_air_strike(STRIKE, TARGET).unwrap();
    assert_eq!(f.umbrella.fire.len(), 2);
    assert_eq!(f.umbrella.fire[0].sam, SAM1, "ties: input (id) order");
    assert_close(
        f.umbrella.fire[1].params.p,
        f.umbrella.fire[0].params.p * 0.8,
        1e-12,
        "k-th SAM × 0,8^(k−1)",
    );
    let one = start(fixture(1, vec![sam("sam_mobile", Hex::new(6, 0))]))
        .forecast_air_strike(STRIKE, TARGET)
        .unwrap();
    assert!(f.umbrella.losses.expected > one.umbrella.losses.expected);
}

#[test]
fn r_air_03_radius_by_class_and_air_defence_level() {
    // Mobile SAM 3 hexes away: out of its 2-hex umbrella at level 2 …
    let far = vec![sam("sam_mobile", Hex::new(4, 3))];
    let s = start(fixture(1, far.clone()));
    assert_eq!(s.sam_radius_hexes(s.unit(SAM1).unwrap()), Some(2));
    assert!(s
        .forecast_air_strike(STRIKE, TARGET)
        .unwrap()
        .umbrella
        .fire
        .is_empty());
    // … and inside it at air defence 3 (R-TECH-01: +1 hex for mobile SAMs).
    let mut sc = fixture(1, far);
    sc.sides[1].tech = TechLevels::default().with(TechBranch::AirDefense, 3);
    let s = start(sc);
    assert_eq!(s.sam_radius_hexes(s.unit(SAM1).unwrap()), Some(3));
    assert_eq!(
        s.forecast_air_strike(STRIKE, TARGET)
            .unwrap()
            .umbrella
            .fire
            .len(),
        1
    );
    // A static SAM covers 3 hexes at any level.
    let s = start(fixture(1, vec![sam("sam_static", Hex::new(4, 3))]));
    assert_eq!(s.sam_radius_hexes(s.unit(SAM1).unwrap()), Some(3));
    assert!(s.umbrella_hexes(B).contains(&TARGET_HEX));
    assert!(!s.umbrella_hexes(A).contains(&TARGET_HEX));
}

#[test]
fn r_air_03_static_sam_does_not_fire_after_moving() {
    let mut s = start(fixture(1, vec![sam("sam_static", Hex::new(5, 2))]));
    s.apply(Command::EndPhase).unwrap(); // B's phase
    s.apply(Command::Move {
        unit: SAM1,
        path: vec![Hex::new(5, 1)],
    })
    .unwrap();
    s.apply(Command::EndPhase).unwrap(); // A's phase, turn 2
    assert!(
        s.covering_sams((A, None), TARGET_HEX).is_empty(),
        "moved: silent until its next own phase"
    );
    s.apply(Command::EndPhase).unwrap();
    s.apply(Command::EndPhase).unwrap(); // B did not move it again: A, turn 3
    assert_eq!(s.covering_sams((A, None), TARGET_HEX), vec![SAM1]);
    if s.is_night() {
        return;
    }
    assert!(!s
        .forecast_air_strike(STRIKE, TARGET)
        .unwrap()
        .umbrella
        .fire
        .is_empty());
}

#[test]
fn r_tech_01_ew_lowers_the_sam_chance_before_clamping() {
    let sams = || vec![sam("sam_mobile", Hex::new(6, 0))];
    let p = |ew: u8| {
        let f = start(fixture(ew, sams()))
            .forecast_air_strike(STRIKE, TARGET)
            .unwrap();
        (f.umbrella.fire[0].params.p, f.umbrella.ew_penalty)
    };
    let (p1, e1) = p(1);
    let (p2, e2) = p(2);
    let (p3, e3) = p(3);
    assert_eq!(e1, 0.0);
    assert_close(e2, 0.08, 1e-12, "EW 2");
    assert_close(e3, 0.12, 1e-12, "EW 3");
    assert_close(p1 - p2, 0.08, 1e-9, "p − 0,08");
    assert_close(p1 - p3, 0.12, 1e-9, "p − 0,12");
}

#[test]
fn r_air_02_sead_halves_the_barrage_with_ew_3() {
    // Strike on the SAM itself at (5, 0), covered by its own umbrella.
    let strike_sam = |ew: u8| {
        start(fixture(ew, vec![sam("sam_mobile", Hex::new(5, 0))]))
            .forecast_air_strike(STRIKE, SAM1)
            .unwrap()
            .umbrella
    };
    let ew2 = strike_sam(2);
    let ew3 = strike_sam(3);
    assert!(!ew2.sead, "SEAD opens at EW 3");
    assert!(ew3.sead);
    // EW 3 alone: −0,12 before clamp; SEAD × 0,5 after it.
    let plain = start(fixture(3, vec![sam("sam_mobile", Hex::new(5, 0))]))
        .forecast_air_strike(STRIKE, TARGET)
        .unwrap()
        .umbrella;
    assert!(!plain.sead, "a strike on a non-SAM is no SEAD");
    assert_close(
        ew3.fire[0].params.p,
        plain.fire[0].params.p * 0.5,
        1e-12,
        "SEAD × 0,5",
    );
}

fn heli_refused(r: Result<Vec<Event>, RuleError>) -> HeliError {
    match r {
        Err(RuleError::IllegalHeli { reason, .. }) => reason,
        other => panic!("expected a helicopter refusal, got {other:?}"),
    }
}

fn commando_fixture(extra: Vec<UnitSetup>) -> GameState {
    let mut units = vec![unit("commando", A, Hex::new(1, 1))];
    units.extend(extra);
    start(fixture(1, units))
}

const COMMANDO: UnitId = UnitId(4);

#[test]
fn r_air_04_heli_landing_ignores_zoc_and_tires_the_unit() {
    let mut s = commando_fixture(vec![]);
    // (5, -1) lies behind B's infantry at (4, 0): ZOC does not matter.
    let to = Hex::new(5, -1);
    let f = s.forecast_heli_transfer(COMMANDO, to).unwrap();
    assert!(f.umbrella.fire.is_empty());
    let events = s
        .apply(Command::HeliTransfer { unit: COMMANDO, to })
        .unwrap();
    assert!(events
        .iter()
        .any(|e| matches!(e, Event::HeliTransferred { to: t, .. } if *t == to)));
    let u = s.unit(COMMANDO).unwrap();
    assert_eq!(u.hex, to);
    assert_eq!(
        u.landing_penalty_pct,
        s.data().rules.heli.landing_readiness_loss_pct
    );
    assert_eq!(u.strikes_left, 0, "no attack after the landing");
    assert_eq!(s.controller(to), Some(A));
    // Not twice: the transfer replaces movement.
    assert_eq!(
        heli_refused(s.apply(Command::HeliTransfer {
            unit: COMMANDO,
            to: Hex::new(5, -2),
        })),
        HeliError::AlreadyActed
    );
}

#[test]
fn r_air_04_heli_landing_under_an_umbrella_draws_sam_fire() {
    let mut s = commando_fixture(vec![sam("sam_mobile", Hex::new(6, -1))]);
    let to = Hex::new(5, -1);
    let f = s.forecast_heli_transfer(COMMANDO, to).unwrap();
    assert_eq!(f.umbrella.fire.len(), 1);
    assert_eq!(f.umbrella.fire[0].sam, UnitId(5));
    // Fired at as at aircraft: the commando's air defence 2.
    assert_close(f.umbrella.fire[0].params.d, 2.0, 1e-9, "D = air defence");
    let events = s
        .apply(Command::HeliTransfer { unit: COMMANDO, to })
        .unwrap();
    let fired = sam_events(&events);
    assert_eq!(fired.len(), 1);
    assert_eq!(fired[0].0, COMMANDO);
}

#[test]
fn r_air_04_heli_refusals() {
    let mut s = commando_fixture(vec![]);
    assert_eq!(
        heli_refused(s.apply(Command::HeliTransfer {
            unit: COMMANDO,
            to: TARGET_HEX,
        })),
        HeliError::Occupied
    );
    assert_eq!(
        heli_refused(s.apply(Command::HeliTransfer {
            unit: UnitId(3),
            to: Hex::new(2, 0),
        })),
        HeliError::NotHeliborne
    );
    // Cut off in B's corner: no supply path.
    let mut sc = fixture(1, vec![unit("commando", A, Hex::new(6, -3))]);
    sc.units[3].supply = Some(0);
    let mut low = start(sc);
    assert_eq!(
        heli_refused(low.apply(Command::HeliTransfer {
            unit: COMMANDO,
            to: Hex::new(5, -2),
        })),
        HeliError::LowSupply
    );
}
