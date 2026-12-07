//! R-AI-01 with SAM umbrellas (stage 5, R-AIR-03): AI v1 weighs the
//! umbrella's fire in the sortie's exchange (the core's forecast), and the
//! scenario hint `umbrella_hold_until` keeps ground units under their own
//! umbrella until turn N.

mod common;

use common::data_str;
use std::collections::BTreeMap;
use std::sync::Arc;

use ceasefire_ai::params::SideHints;
use ceasefire_ai::{AiHints, AiParams, AiV1};
use ceasefire_core::data::{GameData, GameDataJson};
use ceasefire_core::game::{
    CityValue, Command, GameState, Objective, ScenarioSetup, SideState, UnitId, UnitSetup,
};
use ceasefire_core::hex::Hex;
use ceasefire_core::map::{HexCell, HexMap};
use ceasefire_core::side::SideId;
use ceasefire_core::supply::SupplySource;
use ceasefire_core::tech::{TechBranch, TechLevels};

const A: SideId = SideId(0);
const B: SideId = SideId(1);
const STRIKE: UnitId = UnitId(1);
const TARGET: UnitId = UnitId(2);

fn data() -> Arc<GameData> {
    Arc::new(
        GameData::from_json(GameDataJson {
            rules: data_str("rules.json"),
            terrain: data_str("terrain.json"),
            units: data_str("units.json"),
            tech: data_str("tech.json"),
        })
        .unwrap(),
    )
}

fn side(id: SideId, tech: TechLevels) -> SideState {
    SideState {
        id,
        tech,
        national_morale_pct: 100,
        mpp: 0,
        base_income: 0,
        purchase_limits: BTreeMap::new(),
        purchase_alt: Default::default(),
        purchased: BTreeMap::new(),
        loss_sensitivity: 1,
        steps_lost: 0,
        income_bonus_pct: 0,
        exp_bonus: 0,
        spotting_bonus: 0,
        readiness_bonus_pct: 0,
        difficulty_scale_easy_pct: 100,
        night_combat: Vec::new(),
    }
}

fn unit(class: &str, side: SideId, hex: Hex) -> UnitSetup {
    UnitSetup {
        class: class.into(),
        side,
        hex,
        strength: 10,
        morale_pct: 90,
        exp: 0,
        entrenchment: 0,
        supply: Some(10),
        hq_rating: None,
        formation: None,
        nation: None,
        model: None,
        name: None,
        offmap_base: None,
    }
}

/// Plain q 0..=9, r −3..=3; A holds q ≤ 2, B the rest; sources at (0, 0)
/// and (9, 0); A's city at (0, 0).
fn game(units: Vec<UnitSetup>, a_tech: TechLevels, objectives: Vec<Objective>) -> GameState {
    let mut map = HexMap::default();
    let mut control = BTreeMap::new();
    for q in 0..=9 {
        for r in -3..=3 {
            map.insert(Hex::new(q, r), HexCell::new("plain"));
            control.insert(Hex::new(q, r), if q <= 2 { A } else { B });
        }
    }
    let src = |q, r| SupplySource {
        hex: Hex::new(q, r),
        value: 10,
    };
    let sc = ScenarioSetup {
        hex_km: None,
        supply_decay_ap: None,
        scale: Default::default(),
        difficulty_overrides: Default::default(),
        seed: 1,
        start_turn: 1,
        sides: vec![
            side(A, a_tech),
            side(B, TechLevels::default().with(TechBranch::AirDefense, 2)),
        ],
        map,
        control,
        sources: vec![src(0, 0), src(9, 0)],
        units,
        cities: vec![CityValue {
            hex: Hex::new(0, 0),
            value: 1,
        }],
        scheduled_income: vec![],
        objectives,
        key_hexes: vec![],
        last_turn: Some(10),
        victory: vec![],
        events: vec![],
        tech_boosts: vec![],
        neutral: vec![],
        offmap_bases: vec![],
        stockpiles: Default::default(),
        variants: BTreeMap::new(),
        conditions: Default::default(),
        war: Default::default(),
    };
    GameState::new(data(), sc).unwrap().0
}

fn params() -> AiParams {
    AiParams::from_json(data_str("ai.json")).unwrap()
}

/// A's strike aircraft against B's infantry at (4, 0) under `sams` mobile
/// SAMs of B (air defence 2).
fn strike_game(sams: usize) -> GameState {
    let mut units = vec![
        unit("strike", A, Hex::new(0, 0)),
        unit("infantry", B, Hex::new(4, 0)),
    ];
    for h in [Hex::new(6, 0), Hex::new(5, 1)].into_iter().take(sams) {
        units.push(unit("sam_mobile", B, h));
    }
    game(
        units,
        TechLevels::default().with(TechBranch::Aviation, 2),
        vec![],
    )
}

/// The sorties v1 flies in A's first phase.
fn sorties(s: &GameState) -> Vec<Command> {
    let mut ai = AiV1::new(params(), AiHints::default(), 1);
    let mut s = s.clone();
    let mut out = Vec::new();
    for _ in 0..50 {
        let c = ai.next(&s);
        if c == Command::EndPhase {
            break;
        }
        if matches!(c, Command::AirStrike { .. }) {
            out.push(c.clone());
        }
        s.apply(c).expect("legal commands");
    }
    out
}

/// Expected MPP lost by the strike group (umbrella + return fire) and
/// destroyed in the target, from the core's forecast.
fn exchange(s: &GameState) -> (f64, f64) {
    let f = s.forecast_air_strike(STRIKE, TARGET).unwrap();
    let back = f.return_fire.map_or(0.0, |r| f64::from(r.n) * r.p);
    let lost = (f.umbrella.losses.expected + back) * 13.0;
    let killed = f.strike_losses.expected * 7.0;
    (lost, killed)
}

#[test]
fn r_ai_01_v1_strikes_in_the_open_but_not_under_two_umbrellas() {
    let open = strike_game(0);
    let (lost, killed) = exchange(&open);
    assert!(
        killed > lost,
        "in the open the strike pays: {killed} > {lost}"
    );
    assert_eq!(
        sorties(&open),
        vec![Command::AirStrike {
            unit: STRIKE,
            target: TARGET
        }]
    );
    let covered = strike_game(2);
    let (lost, killed) = exchange(&covered);
    assert!(
        lost > killed,
        "under two umbrellas the exchange is negative: {lost} > {killed}"
    );
    assert!(
        sorties(&covered).is_empty(),
        "v1 keeps its aircraft out of a losing exchange"
    );
}

/// A's tank at (1, 1) under A's own mobile SAM at (1, 0) (radius 2 hexes),
/// B's objective far east at (8, 0).
fn hold_game() -> GameState {
    game(
        vec![
            unit("sam_mobile", A, Hex::new(1, 0)),
            unit("tank", A, Hex::new(1, 1)),
        ],
        TechLevels::default().with(TechBranch::AirDefense, 2),
        vec![Objective {
            hex: Hex::new(8, 0),
            nm_value: 10,
            vp: 10,
            income: 0,
        }],
    )
}

/// Where the tank ends A's first phase under v1 with `until` as the hint.
fn tank_after(until: Option<u32>) -> Hex {
    let mut hints = AiHints::default();
    hints.sides.insert(
        A,
        SideHints {
            aggressiveness: Some(1.0),
            umbrella_hold_until: until,
            ..Default::default()
        },
    );
    let mut ai = AiV1::new(params(), hints, 1);
    let mut s = hold_game();
    for _ in 0..50 {
        let c = ai.next(&s);
        if c == Command::EndPhase {
            break;
        }
        s.apply(c).expect("legal commands");
    }
    s.unit(UnitId(2)).unwrap().hex
}

#[test]
fn r_ai_01_umbrella_hold_keeps_ground_units_under_the_umbrella() {
    let sam = Hex::new(1, 0);
    let free = tank_after(None);
    assert!(
        free.distance(sam) > 2,
        "without the hint the tank leaves the umbrella: {free:?}"
    );
    let held = tank_after(Some(5));
    assert!(
        held.distance(sam) <= 2,
        "before turn 5 it stays under it: {held:?}"
    );
    // The hold is over from turn N on.
    assert_eq!(tank_after(Some(1)), free);
}
