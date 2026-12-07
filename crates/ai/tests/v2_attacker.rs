//! AI v2, the attacking side (R-AI-01, R-COMBAT-03; designer decision
//! 2026-12-02 «наступающая сторона: выбор атак, котлы, удержание взятого»):
//! `v2.min_exchange`, `v2.pocket_first` / `v2.attacker_pocket_discount`,
//! `v2.hold_radius`.

mod common;

use std::collections::BTreeMap;
use std::sync::Arc;

use ceasefire_ai::params::SideHints;
use ceasefire_ai::{AiHints, AiParams, AiV1};
use ceasefire_core::data::{GameData, GameDataJson};
use ceasefire_core::game::{
    Command, GameState, Objective, ScenarioSetup, SideState, UnitId, UnitSetup,
};
use ceasefire_core::hex::Hex;
use ceasefire_core::map::{HexCell, HexMap};
use ceasefire_core::side::SideId;
use ceasefire_core::supply::SupplySource;
use ceasefire_core::tech::TechLevels;

use common::data_str;

const A: SideId = SideId(0);
const B: SideId = SideId(1);

fn data() -> Arc<GameData> {
    Arc::new(
        GameData::from_json(GameDataJson {
            rules: data_str("rules.json"),
            terrain: data_str("terrain.json"),
            units: data_str("units.json"),
            tech: data_str("tech.json"),
        })
        .expect("data/*.json must load"),
    )
}

fn side(id: SideId) -> SideState {
    SideState {
        id,
        tech: TechLevels::default(),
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

fn unit(class: &str, side: SideId, hex: Hex, strength: u8, entrenchment: u8) -> UnitSetup {
    UnitSetup {
        class: class.into(),
        side,
        hex,
        strength,
        morale_pct: 90,
        exp: 0,
        entrenchment,
        supply: Some(10),
        hq_rating: None,
        formation: None,
        nation: None,
        model: None,
        name: None,
        offmap_base: None,
    }
}

/// q 0..=8, r −3..=3; A holds q ≤ `a_upto` (source (0,0)), B the rest
/// (source (8,0)); `terrain` — hexes other than plain, `control` — hexes
/// held otherwise; objectives (hex, VP). B to move.
fn board(
    a_upto: i32,
    terrain: &[(Hex, &str)],
    units: Vec<UnitSetup>,
    objectives: &[(Hex, i32)],
    control: &[(Hex, SideId)],
) -> GameState {
    let mut map = HexMap::default();
    let mut ctl = BTreeMap::new();
    for q in 0..=8 {
        for r in -3..=3 {
            let h = Hex::new(q, r);
            let t = terrain
                .iter()
                .find(|(x, _)| *x == h)
                .map_or("plain", |(_, t)| t);
            map.insert(h, HexCell::new(t));
            ctl.insert(h, if q <= a_upto { A } else { B });
        }
    }
    for (h, s) in control {
        ctl.insert(*h, *s);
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
        sides: vec![side(A), side(B)],
        map,
        control: ctl,
        sources: vec![src(0, 0), src(8, 0)],
        units,
        cities: vec![],
        scheduled_income: vec![],
        objectives: objectives
            .iter()
            .map(|(hex, vp)| Objective {
                hex: *hex,
                nm_value: 5,
                vp: *vp,
                income: 0,
            })
            .collect(),
        key_hexes: vec![],
        last_turn: Some(8),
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
    let mut s = GameState::new(data(), sc).unwrap().0;
    s.apply(Command::EndPhase).unwrap(); // B to move
    s
}

/// v2's weights, B's aggressiveness 1, `edit` on top.
fn params(edit: impl FnOnce(&mut AiParams)) -> AiParams {
    let mut p = AiParams::for_player(data_str("ai.json"), "v2").unwrap();
    p.default_aggressiveness = 1.0;
    p.aggressiveness_jitter = 0.0;
    edit(&mut p);
    p
}

/// B attacks: its hints give the objective sequence.
fn hints(sequence: Vec<Hex>) -> AiHints {
    let mut h = AiHints::default();
    h.sides.insert(
        B,
        SideHints {
            sequence,
            ..SideHints::default()
        },
    );
    h
}

/// B's phase: every command it gives, applied.
fn phase(s: &mut GameState, ai: &mut AiV1) -> Vec<Command> {
    let mut out = Vec::new();
    for _ in 0..200 {
        let c = ai.next(s);
        if c == Command::EndPhase {
            break;
        }
        s.apply(c.clone()).expect("legal");
        out.push(c);
    }
    out
}

fn attacks_on(cmds: &[Command], target: UnitId) -> usize {
    cmds.iter()
        .filter(|c| matches!(c, Command::Attack { target: t, .. } if *t == target))
        .count()
}

/// The data: the three behaviours are on for v2, off for v1.
#[test]
fn r_ai_01_v2_attacker_weights_in_ai_json() {
    let v2 = AiParams::for_player(data_str("ai.json"), "v2").unwrap();
    assert!(v2.v2.min_exchange > 0.0);
    assert!(v2.v2.pocket_first && v2.v2.close_contact);
    assert!(v2.v2.attacker_pocket_discount > 0.0 && v2.v2.hold_radius > 0);
    // «Голаны-73»: Syria (0.79) attacks, Israel (0.65) counterattacks; the
    // attackers of 1967 (0.7–0.75) keep v2 as accepted.
    assert!(v2.v2.attacker_from > 0.65 && v2.v2.attacker_from <= 0.7);
    assert!(v2.v2.offensive_from > 0.75 && v2.v2.offensive_from <= 0.79);
    let v1 = AiParams::for_player(data_str("ai.json"), "v1").unwrap();
    assert_eq!(v1.v2.min_exchange, 0.0);
    assert!(!v1.v2.pocket_first);
    assert_eq!(v1.v2.attacker_pocket_discount, 0.0);
    assert_eq!(v1.v2.hold_radius, 0);
    assert!(!v1.v2.hold_contact && !v1.v2.close_contact);
}

/// A's infantry dug in on its fortified objective (3,0); a weak A infantry
/// in the open at (3,1); B's tank at (4,0) next to both.
fn fortress() -> GameState {
    board(
        3,
        &[(Hex::new(3, 0), "fortified")],
        vec![
            unit("infantry", A, Hex::new(3, 0), 10, 3),
            unit("infantry", A, Hex::new(3, 1), 2, 0),
            unit("tank", B, Hex::new(4, 0), 10, 0),
        ],
        &[(Hex::new(3, 0), 30)],
        &[],
    )
}

/// R-AI-01, R-COMBAT-03 «выбор атак» (`v2.min_exchange`): with the
/// objective bonus alone v2 storms the dug-in garrison at a loss; with the
/// exchange bar it strikes only where the forecast pays — the weak unit in
/// the open — and leaves the fortress alone.
#[test]
fn r_ai_01_v2_attacker_attacks_only_with_a_favourable_exchange() {
    let s0 = fortress();
    let (fort, weak, tank) = (UnitId(1), UnitId(2), UnitId(3));
    let f = s0.forecast_attack(tank, fort).unwrap();
    assert!(
        f.defender_losses.expected < f.attacker_losses.expected,
        "the storm loses more than it takes: {f:?}"
    );
    let g = s0.forecast_attack(tank, weak).unwrap();
    assert!(
        g.defender_losses.expected > g.attacker_losses.expected,
        "the weak unit pays: {g:?}"
    );
    let run = |min: f64| {
        let mut s = s0.clone();
        let mut ai = AiV1::new(
            params(|p| p.v2.min_exchange = min),
            hints(vec![Hex::new(3, 0)]),
            1,
        );
        phase(&mut s, &mut ai)
    };
    let off = run(0.0);
    assert!(attacks_on(&off, fort) > 0, "without the bar: {off:?}");
    let on = run(1.0);
    assert_eq!(attacks_on(&on, fort), 0, "with the bar: {on:?}");
    assert!(attacks_on(&on, weak) > 0, "the good exchange stays: {on:?}");
    // `v2.offensive_from`: a counterattacking side (hint aggressiveness
    // below the threshold) plays without the bar.
    let mut s = s0.clone();
    let mut h = hints(vec![Hex::new(3, 0)]);
    if let Some(x) = h.sides.get_mut(&B) {
        x.aggressiveness = Some(0.65);
    }
    let mut ai = AiV1::new(
        params(|p| {
            p.v2.min_exchange = 1.0;
            p.v2.offensive_from = 0.7;
            p.v2.attacker_objective_bonus = 0.0;
        }),
        h,
        1,
    );
    let counter = phase(&mut s, &mut ai);
    assert!(attacks_on(&counter, fort) > 0, "no bar: {counter:?}");
}

/// R-AI-01 «наступающая сторона — явная подсказка сценария» (designer
/// decision 2026-12-02, variant (в)): `attacker` / `offensive` in the
/// scenario's `ai.sides` decide whether the exchange bar (an offensive
/// weight) applies; without them, hint aggressiveness against
/// `v2.attacker_from` / `v2.offensive_from` (the fallback).
#[test]
fn r_ai_01_v2_attacker_flag_in_scenario_hints() {
    let s0 = fortress();
    let fort = UnitId(1);
    // Whether B storms the fortress (true = no exchange bar).
    let storms = |aggr: f64, attacker: Option<bool>, offensive: Option<bool>| {
        let mut s = s0.clone();
        let mut h = hints(vec![Hex::new(3, 0)]);
        if let Some(x) = h.sides.get_mut(&B) {
            x.aggressiveness = Some(aggr);
            x.attacker = attacker;
            x.offensive = offensive;
        }
        let mut ai = AiV1::new(
            params(|p| {
                p.v2.min_exchange = 1.0;
                p.v2.attacker_from = 0.7;
                p.v2.offensive_from = 0.78;
            }),
            h,
            1,
        );
        attacks_on(&phase(&mut s, &mut ai), fort) > 0
    };
    // Fallback: aggressiveness against the thresholds.
    assert!(!storms(0.9, None, None), "0.9 ≥ 0.78: offensive");
    assert!(storms(0.65, None, None), "0.65 < 0.7: not an attacker");
    // The flag wins over aggressiveness, for both levels.
    assert!(!storms(0.65, Some(true), None), "attacker: true");
    assert!(storms(0.9, Some(false), None), "attacker: false");
    // An attacker without the offensive weights.
    assert!(storms(0.9, Some(true), Some(false)), "offensive: false");
}

/// The flags are read from `scenario.json` → `ai.sides`; the 1973
/// scenarios set them, 1967 keeps the fallback.
#[test]
fn r_ai_01_v2_attacker_flags_in_scenarios() {
    let h = AiHints::from_scenario_json(
        r#"{"ai": {"sides": [{"side": 0, "attacker": true, "offensive": false},
            {"side": 1, "aggressiveness": 0.5}]}}"#,
    )
    .unwrap();
    assert_eq!(h.sides[&A].attacker, Some(true));
    assert_eq!(h.sides[&A].offensive, Some(false));
    assert_eq!(h.sides[&B].attacker, None);
    let flags = |id: &str| {
        let h = AiHints::from_scenario_json(data_str(&format!("scenarios/{id}/scenario.json")))
            .unwrap();
        [A, B].map(|x| h.sides.get(&x).map(|s| (s.attacker, s.offensive)))
    };
    let attack = Some((Some(true), None));
    let hold = Some((Some(false), None));
    assert_eq!(flags("golan73"), [attack, hold]);
    assert_eq!(
        flags("canal73"),
        [Some((Some(true), Some(false))), hold],
        "Israel attacks with the v2 of 1967: the offensive weights cost it ≈ 130 VP"
    );
    assert_eq!(
        flags("crossing73")[0],
        Some((Some(true), Some(false))),
        "Egypt attacks, holding under its umbrellas"
    );
    assert_eq!(flags("crossing73")[1].and_then(|f| f.0), Some(true));
    for id in ["golan67", "sinai67", "sixday67"] {
        for f in flags(id).into_iter().flatten() {
            assert_eq!(f, (None, None), "{id}: aggressiveness decides");
        }
    }
}

/// A's salient: column q = 5 (plain, A's units at r −1..1), fed from two
/// sources by two corridors far apart: north (4,−3)–(2,−3), south
/// (4,3)–(2,3); the rest of q ≤ 4 is mountains. B (q ≥ 6, source (8,0))
/// attacks with tanks at (6,0) — next to the salient — and (7,3); B's
/// objective (VP `vp`) at (5,1), held by A.
fn corridors(vp: i32) -> GameState {
    let mut map = HexMap::default();
    let mut control = BTreeMap::new();
    for q in 0..=8 {
        for r in -3..=3 {
            let open = q >= 5 || ((r == -3 || r == 3) && q >= 2);
            map.insert(
                Hex::new(q, r),
                HexCell::new(if open { "plain" } else { "mountains" }),
            );
            control.insert(Hex::new(q, r), if q <= 5 { A } else { B });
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
        sides: vec![side(A), side(B)],
        map,
        control,
        sources: vec![src(2, -3), src(2, 3), src(8, 0)],
        units: vec![
            unit("infantry", A, Hex::new(5, -1), 10, 0),
            unit("infantry", A, Hex::new(5, 0), 10, 0),
            unit("tank", A, Hex::new(5, 1), 10, 0),
            unit("tank", B, Hex::new(6, 0), 10, 0),
            unit("tank", B, Hex::new(7, 3), 10, 0),
        ],
        cities: vec![],
        scheduled_income: vec![],
        objectives: vec![Objective {
            hex: Hex::new(5, 1),
            nm_value: 5,
            vp,
            income: 0,
        }],
        key_hexes: vec![],
        last_turn: Some(8),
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
    let mut s = GameState::new(data(), sc).unwrap().0;
    s.apply(Command::EndPhase).unwrap(); // B to move
    s
}

/// R-AI-01 «котлы прежде лобовых атак» (`v2.attacker_pocket_discount`,
/// `v2.pocket_first`): with a dear objective in the salient the operation
/// pays its share and is dropped; with the discount the attacking side
/// takes the encirclement. Its tank next to the salient keeps its AP for
/// the chokepoint instead of a frontal attack.
#[test]
fn r_ai_01_v2_attacker_envelops_before_frontal_attacks() {
    let plan = |discount: f64| {
        let s = corridors(300);
        let mut ai = AiV1::new(
            params(|p| {
                p.pockets.enabled = true;
                p.v2.attacker_pocket_discount = discount;
            }),
            hints(vec![Hex::new(5, 1)]),
            1,
        );
        ai.plan_for(&s).clone()
    };
    let without = plan(0.0);
    assert!(without.ops.is_empty(), "{:?}", without.ops);
    let with = plan(1.0);
    assert!(!with.ops.is_empty(), "the encirclement is taken");
    let tank = UnitId(4);
    let choke = *with.envelop.get(&tank).expect("the tank at (6,0) envelops");
    // The phase: the enveloping tank does not attack the salient head-on.
    let frontal = |first: bool| {
        let mut s = corridors(300);
        let mut ai = AiV1::new(
            params(|p| {
                p.pockets.enabled = true;
                p.v2.attacker_pocket_discount = 1.0;
                p.v2.pocket_first = first;
                p.v2.min_exchange = 0.0;
            }),
            hints(vec![Hex::new(5, 1)]),
            1,
        );
        let cmds = phase(&mut s, &mut ai);
        let n = cmds
            .iter()
            .filter(|c| matches!(c, Command::Attack { unit, .. } if *unit == tank))
            .count();
        (n, s.unit(tank).map(|u| u.hex))
    };
    let (n_off, _) = frontal(false);
    assert!(n_off > 0, "without pocket_first the tank attacks head-on");
    let (n_on, at) = frontal(true);
    assert_eq!(n_on, 0, "the tank keeps its AP");
    let at = at.expect("tank alive");
    assert!(
        at.distance(choke) < Hex::new(6, 0).distance(choke),
        "it heads for the chokepoint {choke:?}: {at:?}"
    );
}

/// B holds its taken objective (4,0) with a tank; A's infantry four hexes
/// off at (0,0); B's next objective (1,0) is A's — v2 with
/// `move.defend_radius` 3 sees no threat and goes for it; with
/// `v2.hold_radius` 4 the garrison stays.
#[test]
fn r_ai_01_v2_attacker_garrison_holds_the_taken_objective() {
    let end = |hold: u32| {
        let mut s = board(
            3,
            &[],
            vec![
                unit("infantry", A, Hex::new(0, 0), 10, 0),
                unit("tank", B, Hex::new(4, 0), 10, 0),
            ],
            &[(Hex::new(4, 0), 20), (Hex::new(1, 0), 60)],
            &[],
        );
        let mut ai = AiV1::new(
            params(|p| p.v2.hold_radius = hold),
            hints(vec![Hex::new(4, 0), Hex::new(1, 0)]),
            1,
        );
        phase(&mut s, &mut ai);
        s.unit(UnitId(2)).map(|u| u.hex).expect("tank alive")
    };
    assert_ne!(end(0), Hex::new(4, 0), "within 3 hexes only: it leaves");
    assert_eq!(end(4), Hex::new(4, 0), "the garrison holds");
}

/// R-AI-01 «котлы» (`v2.close_contact`): B's tank at (7,0), its sequence's
/// objective far west at (1,0), an A infantry three hexes off at (7,3). The
/// tank of v2 as was heads for the objective; with `close_contact` it closes
/// on the nearest enemy and ends in contact.
#[test]
fn r_ai_01_v2_attacker_closes_contact() {
    let enemy = Hex::new(7, 3);
    let end = |close: bool| {
        let mut s = board(
            3,
            &[(enemy, "fortified")],
            vec![
                unit("infantry", A, enemy, 10, 3),
                unit("tank", B, Hex::new(7, 0), 10, 0),
            ],
            &[(Hex::new(1, 0), 60)],
            &[(enemy, A)],
        );
        let mut ai = AiV1::new(
            params(|p| {
                p.v2.close_contact = close;
                p.v2.min_exchange = 1.0;
            }),
            hints(vec![Hex::new(1, 0)]),
            1,
        );
        phase(&mut s, &mut ai);
        s.unit(UnitId(2)).map(|u| u.hex).expect("tank alive")
    };
    let off = end(false);
    assert!(
        off.distance(enemy) > 1,
        "it goes for the objective: {off:?}"
    );
    assert!(off.distance(Hex::new(1, 0)) < 6, "{off:?}");
    let on = end(true);
    assert_eq!(on.distance(enemy), 1, "in contact: {on:?}");
}

/// R-AI-01 «удержание взятого» (`v2.hold_contact`): B's tank at (5,0) in
/// contact with A's dug-in infantry at (5,1) (no attack pays); B's objective
/// far west at (1,0). Without the weight the tank leaves the line for the
/// objective; with it the tank holds its hex and digs in.
#[test]
fn r_ai_01_v2_attacker_holds_contact() {
    let enemy = Hex::new(5, 1);
    let end = |hold: bool| {
        let mut s = board(
            3,
            &[(enemy, "fortified")],
            vec![
                unit("infantry", A, enemy, 10, 3),
                unit("tank", B, Hex::new(5, 0), 10, 0),
            ],
            &[(Hex::new(1, 0), 60)],
            &[(enemy, A)],
        );
        let mut ai = AiV1::new(
            params(|p| {
                p.v2.hold_contact = hold;
                p.v2.close_contact = false;
                p.v2.min_exchange = 1.0;
            }),
            hints(vec![Hex::new(1, 0)]),
            1,
        );
        let cmds = phase(&mut s, &mut ai);
        assert_eq!(attacks_on(&cmds, UnitId(1)), 0, "no attack pays");
        s.unit(UnitId(2)).map(|u| u.hex).expect("tank alive")
    };
    assert_ne!(end(false), Hex::new(5, 0), "it leaves the line");
    assert_eq!(end(true), Hex::new(5, 0), "it holds the line");
}
