//! R-AI-01, R-AIR-02, R-AIR-03, R-TECH-02 — AI v2 «авиаудар по ожидаемой
//! ценности» and tech boosts in its economy (designer decision 2026-12-02
//! «Зонтики „Голан-73“: данные приняты; задачи ИИ v2 — авиаудары и
//! ускорения»): a sortie flies only with a positive expected value from the
//! core's forecast; the objective bonus does not lift a losing strike; the
//! economy values a boost by the change of the side's sorties.

mod common;

use common::data_str;
use std::collections::BTreeMap;
use std::sync::Arc;

use ceasefire_ai::{AiHints, AiParams, AiV1};
use ceasefire_core::data::{GameData, GameDataJson};
use ceasefire_core::game::{
    CityValue, Command, GameState, Objective, ScenarioSetup, SideState, TechBoost, UnitId,
    UnitSetup,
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
const STRIKE_STEP_MPP: f64 = 13.0;
const INFANTRY_STEP_MPP: f64 = 7.0;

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

fn side(id: SideId, tech: TechLevels, mpp: u32) -> SideState {
    SideState {
        id,
        tech,
        national_morale_pct: 100,
        mpp,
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

/// Plain q 0..=9, r −3..=3; A holds q ≤ 2, B the rest; A's strike aircraft
/// at its city (0, 0), B's infantry at (4, 0) — B's objective — under
/// `sams` mobile SAMs of B (air defence 2) of strength `sam_strength`.
/// A: aviation 2, EW 1, `mpp` MPP and a boost of EW for 10 MPP, ready in 1 turn.
fn game_with(sams: usize, sam_strength: u8, mpp: u32) -> GameState {
    let units = vec![
        unit("strike", A, Hex::new(0, 0)),
        unit("infantry", B, Hex::new(4, 0)),
    ];
    build(units, sams, sam_strength, mpp, 5)
}

/// The map and sides of `game_with` around `units`, plus `sams` SAMs of B
/// next to the objective (4, 0) worth `objective_vp` VP.
fn build(
    mut units: Vec<UnitSetup>,
    sams: usize,
    sam_strength: u8,
    mpp: u32,
    objective_vp: i32,
) -> GameState {
    for h in [Hex::new(6, 0), Hex::new(5, 1)].into_iter().take(sams) {
        units.push(UnitSetup {
            strength: sam_strength,
            ..unit("sam_mobile", B, h)
        });
    }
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
    let a_tech = TechLevels::default()
        .with(TechBranch::Aviation, 2)
        .with(TechBranch::Ew, 1);
    let sc = ScenarioSetup {
        hex_km: None,
        supply_decay_ap: None,
        scale: Default::default(),
        difficulty_overrides: Default::default(),
        seed: 1,
        start_turn: 1,
        sides: vec![
            side(A, a_tech, mpp),
            side(B, TechLevels::default().with(TechBranch::AirDefense, 2), 0),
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
        objectives: vec![Objective {
            hex: Hex::new(4, 0),
            nm_value: 5,
            vp: objective_vp,
            income: 0,
        }],
        key_hexes: vec![],
        last_turn: Some(10),
        victory: vec![],
        events: vec![],
        tech_boosts: vec![TechBoost {
            id: "a_ew".into(),
            side: A,
            branch: TechBranch::Ew,
            cost: 10,
            turns: 1,
        }],
        neutral: vec![],
        offmap_bases: vec![],
        stockpiles: Default::default(),
        variants: BTreeMap::new(),
        conditions: Default::default(),
        war: Default::default(),
    };
    GameState::new(data(), sc).unwrap().0
}

fn game(sams: usize, mpp: u32) -> GameState {
    game_with(sams, 10, mpp)
}

fn params(player: &str, edit: impl FnOnce(&mut AiParams)) -> AiParams {
    let mut p = AiParams::for_player(data_str("ai.json"), player).unwrap();
    p.aggressiveness_jitter = 0.0;
    p.economy.jitter = 0.0;
    edit(&mut p);
    p
}

/// The commands the AI gives in A's first phase.
fn phase(p: AiParams, s: &GameState) -> Vec<Command> {
    let mut ai = AiV1::new(p, AiHints::default(), 1);
    let mut s = s.clone();
    let mut out = Vec::new();
    for _ in 0..50 {
        let c = ai.next(&s);
        if c == Command::EndPhase {
            break;
        }
        out.push(c.clone());
        s.apply(c).expect("legal commands");
    }
    out
}

fn strikes(cmds: &[Command]) -> Vec<&Command> {
    cmds.iter()
        .filter(|c| matches!(c, Command::AirStrike { .. }))
        .collect()
}

/// The strike's exchange from the core's forecast, MPP: (own losses —
/// umbrella and return fire, the target's losses).
fn exchange(s: &GameState) -> (f64, f64) {
    let f = s.forecast_air_strike(STRIKE, TARGET).unwrap();
    let back = f.return_fire.map_or(0.0, |r| f64::from(r.n) * r.p);
    let lost = (f.umbrella.losses.expected + back) * STRIKE_STEP_MPP;
    let killed = f.strike_losses.expected * INFANTRY_STEP_MPP;
    (lost, killed)
}

#[test]
fn r_ai_01_v2_air_refuses_a_losing_strike_under_two_sams() {
    let covered = game(2, 0);
    let (lost, killed) = exchange(&covered);
    assert!(
        lost > killed,
        "under two umbrellas the strike loses: {lost} > {killed}"
    );
    // v1: the objective bonus lifts the losing strike on the objective's holder.
    assert_eq!(
        strikes(&phase(params("v1", |_| {}), &covered)),
        vec![&Command::AirStrike {
            unit: STRIKE,
            target: TARGET
        }],
        "v1 strikes the objective's holder for the bonus"
    );
    // v2: the bonus only ranks the sorties of positive value — the aircraft rest.
    assert!(
        strikes(&phase(params("v2", |_| {}), &covered)).is_empty(),
        "v2 keeps its aircraft out of a losing exchange"
    );
}

#[test]
fn r_ai_01_v2_air_strikes_when_it_pays_outside_the_umbrella() {
    let open = game(0, 0);
    let (lost, killed) = exchange(&open);
    assert!(
        killed > lost,
        "in the open the strike pays: {killed} > {lost}"
    );
    assert_eq!(
        strikes(&phase(params("v2", |_| {}), &open)),
        vec![&Command::AirStrike {
            unit: STRIKE,
            target: TARGET
        }]
    );
    // R-AIR-01: the readiness a sortie costs is priced at the next own day
    // phase — a fresh aircraft rests it off in the night between (12-hour
    // turns), so even a prohibitive weight leaves the strike as it is.
    assert_eq!(
        strikes(&phase(
            params("v2", |p| p.v2.air_fatigue_weight = 50.0),
            &open
        ))
        .len(),
        1
    );
}

#[test]
fn r_ai_01_v2_air_weights_in_ai_json() {
    let v2 = AiParams::for_player(data_str("ai.json"), "v2").unwrap();
    assert!(v2.v2.air_value);
    assert!(v2.v2.air_fatigue_weight > 0.0);
    let v1 = AiParams::for_player(data_str("ai.json"), "v1").unwrap();
    assert!(v2.v2.air_boosts);
    assert!(!v1.v2.air_value && !v1.v2.air_boosts);
}

#[test]
fn r_tech_02_v2_economy_buys_ew_that_pays_for_the_sorties() {
    // Under one worn umbrella the strike pays; EW 2 lowers the SAM's
    // chance: the boosted sortie is worth more (the forecast on the boosted
    // values), and A has nothing else to spend its MPP on.
    let s = game_with(1, 5, 20);
    let boosted = s.with_tech_level(A, TechBranch::Ew, 2).unwrap();
    let now = s.forecast_air_strike(STRIKE, TARGET).unwrap();
    let then = boosted.forecast_air_strike(STRIKE, TARGET).unwrap();
    assert!(then.umbrella.losses.expected < now.umbrella.losses.expected);
    let buy = Command::BuyTechBoost { id: "a_ew".into() };
    // v1 values a boost by ground attacks only — none here.
    assert!(!phase(params("v1", |_| {}), &s).contains(&buy));
    // v2 values it by the sorties too.
    assert!(phase(params("v2", |_| {}), &s).contains(&buy));
    // Without `air_boosts` — not.
    assert!(!phase(params("v2", |p| p.v2.air_boosts = false), &s).contains(&buy));
}

// R-AI-01 v2 «удары по гарнизонам целей» (designer decision 2026-12-05):
// a ground sortie gains the change of the expected VP of the objectives near
// its target, by the share of power around each objective.

const OFF: UnitId = UnitId(2);
const GARRISON: UnitId = UnitId(3);

/// A's strike aircraft at (0, 0); B's infantry at (8, −3), four hexes from
/// B's objective (4, 0) worth `objective_vp` VP, and the same infantry on the
/// objective (its garrison); with `own_near`, A's infantry at (3, 0), next
/// to the objective; `sams` SAMs of B next to the objective.
fn garrison_game(sams: usize, objective_vp: i32, own_near: bool) -> GameState {
    let mut units = vec![
        unit("strike", A, Hex::new(0, 0)),
        unit("infantry", B, Hex::new(8, -3)),
        unit("infantry", B, Hex::new(4, 0)),
    ];
    if own_near {
        units.push(unit("infantry", A, Hex::new(3, 0)));
    }
    build(units, sams, 10, 0, objective_vp)
}

/// v2 without the flat objective bonus of the ranking: only the value counts.
fn v2_by_value(edit: impl FnOnce(&mut AiParams)) -> AiParams {
    params("v2", |p| {
        p.attack.objective_bonus = 0.0;
        p.v2.attacker_objective_bonus = 0.0;
        edit(p);
    })
}

fn targets(cmds: &[Command]) -> Vec<UnitId> {
    cmds.iter()
        .filter_map(|c| match c {
            Command::AirStrike { target, .. } => Some(*target),
            _ => None,
        })
        .collect()
}

#[test]
fn r_ai_01_v2_air_prefers_the_objective_garrison_at_equal_damage() {
    let s = garrison_game(0, 20, true);
    // The same infantry on the same plain, no umbrella: the same forecast.
    let off = s.forecast_air_strike(STRIKE, OFF).unwrap();
    let on = s.forecast_air_strike(STRIKE, GARRISON).unwrap();
    assert_eq!(off.strike_losses.expected, on.strike_losses.expected);
    assert_eq!(off.umbrella.losses.expected, 0.0);
    assert_eq!(on.umbrella.losses.expected, 0.0);
    // Without the objective's VP the tie goes to the first unit found.
    let flat = phase(v2_by_value(|p| p.v2.air_objective_weight = 0.0), &s);
    assert_eq!(targets(&flat), vec![OFF]);
    // With it the garrison's losses shift the hold of the objective.
    assert_eq!(targets(&phase(v2_by_value(|_| {}), &s)), vec![GARRISON]);
}

#[test]
fn r_ai_01_v2_air_refuses_a_garrison_under_two_sams_the_objective_does_not_pay_for() {
    let cheap = garrison_game(2, 1, true);
    let f = cheap.forecast_air_strike(STRIKE, GARRISON).unwrap();
    let back = f.return_fire.map_or(0.0, |r| f64::from(r.n) * r.p);
    let lost = (f.umbrella.losses.expected + back) * STRIKE_STEP_MPP;
    let killed = f.strike_losses.expected * INFANTRY_STEP_MPP;
    assert!(lost > killed, "the strike itself loses: {lost} > {killed}");
    // An objective of 1 VP does not pay for the aircraft lost.
    assert!(!targets(&phase(params("v2", |_| {}), &cheap)).contains(&GARRISON));
    // The same garrison of an objective worth enough VP is struck.
    let dear = garrison_game(2, 60, true);
    assert!(targets(&phase(params("v2", |_| {}), &dear)).contains(&GARRISON));
    // No own forces near the objective: the strike does not change its hold.
    let alone = garrison_game(2, 60, false);
    assert!(!targets(&phase(params("v2", |_| {}), &alone)).contains(&GARRISON));
}

#[test]
fn r_ai_01_v2_air_garrison_weights_in_ai_json() {
    let v2 = AiParams::for_player(data_str("ai.json"), "v2").unwrap();
    assert!(v2.v2.air_objective_weight > 0.0);
    assert!(v2.v2.air_objective_radius > 0);
    let v1 = AiParams::for_player(data_str("ai.json"), "v1").unwrap();
    assert_eq!(v1.v2.air_objective_weight, 0.0);
}
