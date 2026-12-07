//! R-ai_json()-01 «сектора», R-MOVE-05 (stage 4 step 7): the ai_json() moves reserves
//! between sectors — acceptance tests A/B/C on a synthetic map with two fronts.

mod common;

use common::data_str;
use std::collections::BTreeMap;
use std::sync::Arc;

use ceasefire_ai::{AiHints, AiParams, AiV1};
use ceasefire_core::data::{GameData, GameDataJson};
use ceasefire_core::game::{Command, GameState, ScenarioSetup, SideState, UnitId, UnitSetup};
use ceasefire_core::hex::Hex;
use ceasefire_core::map::{HexCell, HexMap};
use ceasefire_core::side::SideId;
use ceasefire_core::supply::SupplySource;
use ceasefire_core::tech::TechLevels;

const A: SideId = SideId(0);
const B: SideId = SideId(1);
fn ai_json() -> &'static str {
    data_str("ai.json")
}
const RESERVE: UnitId = UnitId(3);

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

fn side(id: SideId, mpp: u32) -> SideState {
    SideState {
        id,
        tech: TechLevels::default(),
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

fn unit(class: &str, side: SideId, hex: Hex, strength: u8) -> UnitSetup {
    UnitSetup {
        class: class.into(),
        side,
        hex,
        strength,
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

/// Plain q 0..=9, r −6..=6. A holds q ≤ 3 with a rear road along q = 1
/// (r −5..5) and its source at (0,0); B holds q ≥ 4, source (9,0).
/// Sectors of A: north r ≤ −3, south r ≥ 3. A: weak infantry in the north
/// (3,−4), infantry (3,4) and the reserve tank (1,4) in the south.
/// `north_threat`: B's two tanks at the northern front, else far away.
fn two_fronts(north_threat: bool, mpp: u32) -> (ScenarioSetup, AiHints) {
    let mut map = HexMap::default();
    let mut control = BTreeMap::new();
    for q in 0..=9 {
        for r in -6..=6 {
            map.insert(Hex::new(q, r), HexCell::new("plain"));
            control.insert(Hex::new(q, r), if q <= 3 { A } else { B });
        }
    }
    for r in -5..5 {
        map.add_road(Hex::new(1, r), Hex::new(1, r + 1)).unwrap();
    }
    let b_units = if north_threat {
        vec![
            unit("tank", B, Hex::new(4, -4), 10),
            unit("tank", B, Hex::new(5, -5), 10),
        ]
    } else {
        vec![
            unit("tank", B, Hex::new(9, -1), 10),
            unit("tank", B, Hex::new(9, 1), 10),
        ]
    };
    let mut units = vec![
        unit("infantry", A, Hex::new(3, -4), 4),
        unit("infantry", A, Hex::new(3, 4), 10),
        unit("tank", A, Hex::new(1, 4), 10),
    ];
    units.extend(b_units);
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
        sides: vec![side(A, mpp), side(B, 0)],
        map,
        control,
        sources: vec![src(0, 0), src(9, 0)],
        units,
        cities: vec![],
        scheduled_income: vec![],
        objectives: vec![],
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
    let sector = |rows: std::ops::RangeInclusive<i32>| -> Vec<Hex> {
        (0..=3)
            .flat_map(|q| rows.clone().map(move |r| Hex::new(q, r)))
            .collect()
    };
    let hints = AiHints {
        sectors: vec![
            ("north".into(), sector(-6..=-3)),
            ("south".into(), sector(3..=6)),
        ],
        ..AiHints::default()
    };
    (sc, hints)
}

/// A plays `phases` of its phases with ai_json() v1 (B only ends its own); every
/// command A's ai_json() gives must be legal.
fn play(sc: ScenarioSetup, hints: AiHints, phases: u32) -> (GameState, Vec<Command>) {
    let mut s = GameState::new(data(), sc).unwrap().0;
    let mut ai = AiV1::new(AiParams::from_json(ai_json()).unwrap(), hints, 1);
    let mut cmds = Vec::new();
    for _ in 0..phases {
        for _ in 0..200 {
            let c = ai.next(&s);
            if c == Command::EndPhase {
                break;
            }
            s.apply(c.clone())
                .expect("the ai_json() gives legal commands");
            cmds.push(c);
        }
        s.apply(Command::EndPhase).unwrap();
        s.apply(Command::EndPhase).unwrap(); // B's phase
    }
    (s, cmds)
}

fn transfers(cmds: &[Command]) -> Vec<(UnitId, Hex)> {
    cmds.iter()
        .filter_map(|c| match c {
            Command::Transfer { unit, to } => Some((*unit, *to)),
            _ => None,
        })
        .collect()
}

/// A: the northern threat exceeds the forces there, the southern reserve is
/// free and the MPP cover a transfer — the reserve goes north within 2 phases.
#[test]
fn r_ai_01_transfer_a_reserve_to_the_threatened_sector() {
    let (sc, hints) = two_fronts(true, 100);
    let (_, cmds) = play(sc, hints, 2);
    let t = transfers(&cmds);
    assert_eq!(t.len(), 1, "{cmds:?}");
    assert_eq!(t[0].0, RESERVE);
    assert!(t[0].1.r <= -3, "to the northern sector: {:?}", t[0].1);
}

/// B: no threat anywhere — nothing is transferred.
#[test]
fn r_ai_01_transfer_b_nothing_without_a_threat() {
    let (sc, hints) = two_fronts(false, 100);
    let (_, cmds) = play(sc, hints, 2);
    assert!(transfers(&cmds).is_empty(), "{cmds:?}");
}

/// C: the MPP do not cover the transfer — none is made, and the rest of the
/// phase's economy goes on: the worn infantry in the north is reinforced.
#[test]
fn r_ai_01_transfer_c_not_without_the_mpp() {
    let (sc, hints) = two_fronts(true, 9);
    let s0 = GameState::new(data(), sc.clone()).unwrap().0;
    assert!(s0.transfer_cost(RESERVE).unwrap() > 9);
    let (_, cmds) = play(sc, hints, 1);
    assert!(transfers(&cmds).is_empty(), "{cmds:?}");
    assert!(
        cmds.iter()
            .any(|c| matches!(c, Command::Reinforce { unit, .. } if *unit == UnitId(1))),
        "{cmds:?}"
    );
}

/// Stage 4b: B's northern tanks belong to nation «syr», which holds B's
/// hexes with r ≤ −3; `border`: A's border to «syr» is closed; `open_on`:
/// an event opens it at the start of A's phase of that turn; `ceasefire`:
/// «syr» leaves the war on turn 1.
fn nations_fronts(border: bool, open_on: Option<u32>, ceasefire: bool) -> (ScenarioSetup, AiHints) {
    use ceasefire_core::game::{ClosedBorder, Effect, Predicate, ScenarioEvent};
    let (mut sc, hints) = two_fronts(true, 100);
    for u in sc.units.iter_mut().filter(|u| u.side == B) {
        u.nation = Some("syr".into());
    }
    sc.war.nation_hexes = sc
        .control
        .iter()
        .filter(|(h, s)| **s == B && h.r <= -3)
        .map(|(h, _)| (*h, "syr".to_string()))
        .collect();
    sc.war.nation_sides.insert("syr".into(), B);
    if border {
        sc.war.closed_borders = vec![ClosedBorder {
            side: A,
            nation: "syr".into(),
            open: false,
        }];
    }
    let event = |id: &str, turn: u32, effect: Effect| ScenarioEvent {
        id: id.into(),
        important: false,
        window: None,
        window_group: None,
        repeatable: false,
        phase_of: Some(A),
        trigger: Predicate::Turn { turn },
        conditions: vec![],
        effects: vec![effect],
    };
    if let Some(turn) = open_on {
        sc.events.push(event(
            "open",
            turn,
            Effect::OpenBorder {
                side: A,
                nation: "syr".into(),
            },
        ));
    }
    if ceasefire {
        // B keeps a nation at war far from both fronts (R-NM-02: else the war ends).
        sc.units.push(UnitSetup {
            nation: Some("egy".into()),
            ..unit("infantry", B, Hex::new(9, 5), 10)
        });
        sc.events.push(event(
            "out",
            1,
            Effect::NationCeasefire {
                nation: "syr".into(),
            },
        ));
    }
    (sc, hints)
}

/// D (stage 4b step 7): the northern threat is behind a closed border — no
/// one can fight across it, so the north is not needy and nothing is
/// transferred; the northern infantry holds its hex («Оборона»). When the
/// border opens (turn 2), the threat is active and the reserve goes north.
#[test]
fn r_ai_01_transfer_d_closed_border_is_latent_until_it_opens() {
    let (sc, hints) = nations_fronts(true, None, false);
    let (s, cmds) = play(sc, hints, 2);
    assert!(transfers(&cmds).is_empty(), "{cmds:?}");
    assert_eq!(s.unit(UnitId(1)).unwrap().hex, Hex::new(3, -4), "holds");
    let (sc, hints) = nations_fronts(true, Some(2), false);
    let (_, cmds) = play(sc, hints, 2);
    let t = transfers(&cmds);
    assert_eq!(t.len(), 1, "{cmds:?}");
    assert_eq!(t[0].0, RESERVE);
    assert!(t[0].1.r <= -3, "to the northern sector: {:?}", t[0].1);
}

/// E (stage 4b step 7): the enemy's northern nation is in ceasefire — its
/// units are no threat, nothing is transferred.
#[test]
fn r_ai_01_transfer_e_no_threat_from_a_nation_in_ceasefire() {
    let (sc, hints) = nations_fronts(false, None, true);
    let (_, cmds) = play(sc, hints, 2);
    assert!(transfers(&cmds).is_empty(), "{cmds:?}");
}

/// F (stage 4b step 8.0, diagnostics A): A's northern hexes (r ≤ −3) and
/// its infantry there are of nation «nor», the southern ones and the reserve
/// of «sou». As before, the reserve goes north; with the rule variant
/// `transfer_own_nation` it may not leave its nation's hexes, and the AI does
/// not send it.
#[test]
fn r_ai_01_transfer_f_own_nation_variant_keeps_the_reserve_home() {
    let tagged = |own_nation: bool| {
        let (mut sc, hints) = two_fronts(true, 100);
        for u in sc.units.iter_mut().filter(|u| u.side == A) {
            u.nation = Some(if u.hex.r <= -3 { "nor" } else { "sou" }.into());
        }
        sc.war.nation_hexes = sc
            .control
            .iter()
            .filter(|(h, s)| **s == A && h.r.abs() >= 3)
            .map(|(h, _)| (*h, if h.r <= -3 { "nor" } else { "sou" }.to_string()))
            .collect();
        if own_nation {
            sc.variants.insert("transfer_own_nation".into(), true);
        }
        (sc, hints)
    };
    let (sc, hints) = tagged(false);
    let (_, cmds) = play(sc, hints, 2);
    let t = transfers(&cmds);
    assert_eq!(t.len(), 1, "{cmds:?}");
    assert!(t[0].0 == RESERVE && t[0].1.r <= -3, "{t:?}");
    let (sc, hints) = tagged(true);
    let (_, cmds) = play(sc, hints, 2);
    assert!(transfers(&cmds).is_empty(), "{cmds:?}");
}

/// G (stage 4b step 8.0b, `transfer.hold_objectives` without `soft_hold`):
/// the northern threat of A, but the southern sector holds an objective of
/// B's `sequence` that B can take now (A's hex (3,5)) — the south keeps its
/// reserve. With the rule off the reserve goes north, as in A.
#[test]
fn r_ai_01_transfer_g_sector_holding_an_objective_keeps_its_reserve() {
    let held = |rule: bool| {
        let (sc, mut hints) = two_fronts(true, 100);
        hints.sides.insert(
            B,
            ceasefire_ai::params::SideHints {
                sequence: vec![Hex::new(3, 5)],
                ..Default::default()
            },
        );
        let mut params: serde_json::Value = serde_json::from_str(ai_json()).unwrap();
        params["transfer"]["hold_objectives"] = serde_json::Value::Bool(rule);
        params["transfer"]["soft_hold"] = serde_json::Value::Bool(false);
        let mut s = GameState::new(data(), sc).unwrap().0;
        let mut ai = AiV1::new(AiParams::from_json(&params.to_string()).unwrap(), hints, 1);
        let mut cmds = Vec::new();
        for _ in 0..2 {
            for _ in 0..200 {
                let c = ai.next(&s);
                if c == Command::EndPhase {
                    break;
                }
                s.apply(c.clone()).expect("legal commands");
                cmds.push(c);
            }
            s.apply(Command::EndPhase).unwrap();
            s.apply(Command::EndPhase).unwrap();
        }
        transfers(&cmds)
    };
    assert!(held(true).is_empty());
    let t = held(false);
    assert!(t.len() == 1 && t[0].0 == RESERVE && t[0].1.r <= -3, "{t:?}");
}

/// `two_fronts` with extra units (each holding its hex) and objective
/// sequences; A's AI with
/// `transfer.hold_objectives` = `hold` and `transfer.soft_hold` = `soft`;
/// the reserves the southern sector gives A at the start of its phase.
fn south_reserves(
    extra: Vec<UnitSetup>,
    sequences: &[(SideId, Hex)],
    hold: bool,
    soft: bool,
) -> Vec<UnitId> {
    let (mut sc, mut hints) = two_fronts(true, 100);
    for u in &extra {
        sc.control.insert(u.hex, u.side);
    }
    sc.units.extend(extra);
    for (side, hex) in sequences {
        hints.sides.entry(*side).or_default().sequence.push(*hex);
    }
    let mut params: serde_json::Value = serde_json::from_str(ai_json()).unwrap();
    params["transfer"]["hold_objectives"] = serde_json::Value::Bool(hold);
    params["transfer"]["soft_hold"] = serde_json::Value::Bool(soft);
    let s = GameState::new(data(), sc).unwrap().0;
    let mut ai = AiV1::new(AiParams::from_json(&params.to_string()).unwrap(), hints, 1);
    ai.sector_reserves(&s, "south").expect("sector south")
}

/// H (designer decision 2026-12-02, `transfer.soft_hold` «мягкое удержание
/// цели»): the south holds an objective of B's `sequence` (A's (3,5)), a
/// weak B infantry (strength 3, weight 12) threatens it. The garrison the
/// defence needs (12) is far below what stays without the tank (infantry,
/// 40): the surplus is a free reserve — the tank. The hard hold gives none.
#[test]
fn r_ai_01_soft_hold_sector_with_surplus_gives_its_reserve() {
    let extra = || vec![unit("infantry", B, Hex::new(5, 5), 3)];
    let seq = [(B, Hex::new(3, 5))];
    // The strongest reserve first.
    assert_eq!(
        south_reserves(extra(), &seq, true, true).first(),
        Some(&RESERVE)
    );
    assert!(south_reserves(extra(), &seq, true, false).is_empty());
    // A whole transfer: the northern threat calls the surplus north.
    let (mut sc, mut hints) = two_fronts(true, 100);
    sc.units.extend(extra());
    hints.sides.insert(
        B,
        ceasefire_ai::params::SideHints {
            sequence: vec![Hex::new(3, 5)],
            ..Default::default()
        },
    );
    let (_, cmds) = play(sc, hints, 2);
    let t = transfers(&cmds);
    assert!(t.len() == 1 && t[0].0 == RESERVE && t[0].1.r <= -3, "{t:?}");
}

/// I (`soft_hold`, attack): A's `sequence` has (3,6) in the south, held by
/// B infantry of strength 8 (weight 32). Without the tank the south keeps
/// 40 — more than the enemy there (32: a donor without the hold gives the
/// tank), less than the assault garrison `attack_ratio` × 32 = 48: no
/// surplus, no reserve.
#[test]
fn r_ai_01_soft_hold_sector_without_surplus_keeps_its_reserve() {
    let extra = || vec![unit("infantry", B, Hex::new(3, 6), 8)];
    let seq = [(A, Hex::new(3, 6))];
    assert!(south_reserves(extra(), &seq, true, true).is_empty());
    assert_eq!(south_reserves(extra(), &seq, false, false), vec![RESERVE]);
}

/// J (`soft_hold`): the tank stands on the objective hex (1,4) of B's
/// `sequence` — no threat in the south, so the sector has a surplus, but the
/// unit on the objective never leaves; the infantry is the reserve.
#[test]
fn r_ai_01_soft_hold_unit_on_the_objective_stays() {
    let r = south_reserves(Vec::new(), &[(B, Hex::new(1, 4))], true, true);
    assert_eq!(r, vec![UnitId(2)]);
}
