//! R-AI-01, R-MOVE-02, R-ENG-01 — AI v2 «переправа v2» (designer decisions
//! 2026-12-05): the bridge edge by value (out of enemy ZOC and out of reach
//! of enemy artillery wins, other things equal; a backup crossing only when
//! the first one is threatened), the roller bridge deployed at the own
//! bridgehead, «сапёр»: an engineer with no crossing to make goes to an own
//! objective under threat and fortifies it.
//!
//! The board is mirror-symmetric: (q, r) ↔ (q, −q − r) maps the canal (the
//! sides between columns q = 3 and q = 4) onto itself, the engineer, the
//! tank and the objective onto themselves and the two far bank hexes held by
//! A onto each other — every difference in the choice comes from the threat.

mod common;

use common::data_str;
use std::collections::BTreeMap;
use std::sync::Arc;

use ceasefire_ai::{AiHints, AiParams, AiV1};
use ceasefire_core::data::{GameData, GameDataJson};
use ceasefire_core::game::{
    Command, Event, GameState, Objective, ScenarioSetup, SideState, UnitId, UnitSetup,
};
use ceasefire_core::hex::Hex;
use ceasefire_core::map::{HexCell, HexMap};
use ceasefire_core::side::SideId;
use ceasefire_core::supply::SupplySource;
use ceasefire_core::tech::TechLevels;

const A: SideId = SideId(0);
const B: SideId = SideId(1);
/// B's objective beyond the canal (a fixed point of the mirror).
const GOAL: Hex = Hex::new(8, -4);
/// The engineer (fixed point).
const ENGINEER: Hex = Hex::new(2, -1);
/// A's infantry on the far bank: a mirror pair.
const Y1: Hex = Hex::new(4, -1);
const Y2: Hex = Hex::new(4, -3);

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

fn unit(class: &str, side: SideId, hex: Hex) -> UnitSetup {
    UnitSetup {
        class: class.into(),
        side,
        hex,
        strength: 10,
        morale_pct: 90,
        exp: 0,
        entrenchment: 0,
        supply: Some(8),
        hq_rating: None,
        formation: None,
        nation: None,
        model: None,
        name: None,
        offmap_base: None,
    }
}

fn mirror(h: Hex) -> Hex {
    Hex::new(h.q, -h.q - h.r)
}

/// Plain q 0..=9, every hex with −q − 5 ≤ r ≤ 5 (mirror-closed); the canal
/// between q = 3 and q = 4; A holds q ≤ 3 and `a_hexes`, B the rest. A's
/// source (0, 0), B's (9, −4); B's objective GOAL, A's `a_objectives`.
struct Board {
    units: Vec<UnitSetup>,
    a_hexes: Vec<Hex>,
    a_objectives: Vec<Hex>,
    bridges: Vec<(Hex, Hex)>,
    roads: Vec<(Hex, Hex)>,
}

impl Board {
    fn new(mut units: Vec<UnitSetup>) -> Self {
        let mut all = vec![
            unit("engineer", A, ENGINEER),
            unit("tank", A, Hex::new(0, 0)),
            unit("infantry", A, Y1),
            unit("infantry", A, Y2),
        ];
        all.append(&mut units);
        Self {
            units: all,
            a_hexes: vec![Y1, Y2],
            a_objectives: Vec::new(),
            bridges: Vec::new(),
            roads: Vec::new(),
        }
    }

    fn build(self) -> GameState {
        let mut map = HexMap::default();
        let mut control = BTreeMap::new();
        for q in 0..=9 {
            for r in (-q - 5)..=5 {
                let h = Hex::new(q, r);
                map.insert(h, HexCell::new("plain"));
                control.insert(h, if q <= 3 { A } else { B });
            }
        }
        for r in -8..=5 {
            let x = Hex::new(3, r);
            for y in [Hex::new(4, r), Hex::new(4, r - 1)] {
                if map.cell(x).is_some() && map.cell(y).is_some() {
                    map.add_canal(x, y).unwrap();
                }
            }
        }
        for (a, b) in &self.bridges {
            map.add_bridge(*a, *b).unwrap();
        }
        for (a, b) in &self.roads {
            map.add_road(*a, *b).unwrap();
        }
        for h in &self.a_hexes {
            control.insert(*h, A);
        }
        let mut objectives = vec![Objective {
            hex: GOAL,
            nm_value: 5,
            vp: 20,
            income: 0,
        }];
        objectives.extend(self.a_objectives.iter().map(|h| Objective {
            hex: *h,
            nm_value: 5,
            vp: 20,
            income: 0,
        }));
        let sc = ScenarioSetup {
            hex_km: Some(10.0),
            supply_decay_ap: None,
            scale: Default::default(),
            difficulty_overrides: Default::default(),
            seed: 1,
            start_turn: 1,
            sides: vec![side(A), side(B)],
            map,
            control,
            sources: vec![
                SupplySource {
                    hex: Hex::new(0, 0),
                    value: 10,
                },
                SupplySource {
                    hex: Hex::new(9, -4),
                    value: 10,
                },
            ],
            units: self.units,
            cities: vec![],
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
            variants: BTreeMap::from([("fortify".into(), true)]),
            conditions: Default::default(),
            war: Default::default(),
        };
        GameState::new(data(), sc).unwrap().0
    }
}

fn params(player: &str) -> AiParams {
    let mut p = AiParams::for_player(data_str("ai.json"), player).unwrap();
    p.aggressiveness_jitter = 0.0;
    p.economy.jitter = 0.0;
    p
}

fn ai(player: &str) -> AiV1 {
    AiV1::new(params(player), AiHints::default(), 1)
}

/// The engineer's site: (near, far).
fn engineer_site(player: &str, s: &GameState) -> Option<(Hex, Hex)> {
    ai(player)
        .crossing_sites(s)
        .into_iter()
        .find(|(id, _, _)| *id == UnitId(1))
        .map(|(_, x, y)| (x, y))
}

/// The commands of A's phase and their events.
fn phase(ai: &mut AiV1, s: &mut GameState) -> Vec<(Command, Vec<Event>)> {
    let mut out = Vec::new();
    for _ in 0..80 {
        let c = ai.next(s);
        if c == Command::EndPhase {
            break;
        }
        let e = s.apply(c.clone()).expect("legal commands");
        out.push((c, e));
    }
    s.apply(Command::EndPhase).unwrap();
    out
}

#[test]
fn r_ai_01_r_move_02_board_is_mirror_symmetric() {
    let s = Board::new(vec![]).build();
    assert_eq!(mirror(ENGINEER), ENGINEER);
    assert_eq!(mirror(GOAL), GOAL);
    assert_eq!(mirror(Y1), Y2);
    for c in s.map().canals() {
        let (x, y) = c.hexes();
        assert!(s.map().has_canal(mirror(x), mirror(y)), "{x:?}–{y:?}");
    }
}

/// Other things equal, the edge out of reach of the enemy's artillery wins;
/// the mirrored board gives the mirrored choice. v1 ignores the artillery.
#[test]
fn r_ai_01_r_move_02_v2_bridges_away_from_enemy_artillery() {
    // Artillery (20 km = 2 hexes) with Y2's edges in range, not Y1's.
    let gun = Hex::new(6, -5);
    let near_y2 = Board::new(vec![unit("artillery", B, gun)]).build();
    let near_y1 = Board::new(vec![unit("artillery", B, mirror(gun))]).build();
    let (_, far) = engineer_site("v2", &near_y2).expect("a site");
    assert_eq!(far, Y1, "away from the guns on Y2");
    let (_, far) = engineer_site("v2", &near_y1).expect("a site");
    assert_eq!(far, Y2, "away from the guns on Y1");
    assert_eq!(
        engineer_site("v1", &near_y2),
        engineer_site("v1", &near_y1),
        "v1: the nearest edge to the objective, guns or not"
    );
}

/// Other things equal, the edge out of the enemy's ZOC wins.
#[test]
fn r_ai_01_r_move_02_v2_bridges_out_of_enemy_zoc() {
    // A brigade next to Y2 puts it in ZOC; Y1 is clear.
    let brigade = Hex::new(5, -4);
    assert!(brigade.is_adjacent(Y2) && brigade.distance(Y1) > 1);
    let zoc_y2 = Board::new(vec![unit("infantry", B, brigade)]).build();
    let zoc_y1 = Board::new(vec![unit("infantry", B, mirror(brigade))]).build();
    assert_eq!(engineer_site("v2", &zoc_y2).map(|x| x.1), Some(Y1));
    assert_eq!(engineer_site("v2", &zoc_y1).map(|x| x.1), Some(Y2));
}

/// A bridge stands at Y1. Safe — no second crossing (the engineer is free);
/// under three batteries (loss chance 1 − 0,7³ ≈ 0,66 ≥ `crossing_backup_share`)
/// — a backup crossing on an edge out of their reach.
#[test]
fn r_ai_01_r_move_02_v2_backup_crossing_only_when_the_first_is_threatened() {
    let bridge = (Hex::new(3, -1), Y1);
    let mut safe = Board::new(vec![]);
    safe.bridges.push(bridge);
    let safe = safe.build();
    assert_eq!(engineer_site("v2", &safe), None, "a safe bridge serves");
    let guns = [Hex::new(6, -1), Hex::new(6, -2), Hex::new(5, 0)];
    let mut shelled = Board::new(guns.iter().map(|h| unit("artillery", B, *h)).collect());
    shelled.bridges.push(bridge);
    let shelled = shelled.build();
    let (near, far) = engineer_site("v2", &shelled).expect("a backup crossing");
    assert_ne!((near, far), bridge);
    for g in guns {
        assert!(
            g.distance(near).min(g.distance(far)) > 2,
            "the backup out of the guns' reach: {near:?}–{far:?}"
        );
    }
}

/// The roller bridge on the road two hexes from the canal at its own
/// bridgehead (Y1 held by A): v2 drives it there and deploys it the same
/// phase; v1 does not deploy it.
#[test]
fn r_move_02_r_ai_01_v2_deploys_the_roller_bridge_at_the_own_bridgehead() {
    let start = Hex::new(1, -1);
    let near = Hex::new(3, -1);
    let board = || {
        let mut b = Board::new(vec![unit("roller_bridge", A, start)]);
        // No engineer: the roller bridge is the only bridge.
        b.units.retain(|u| u.class != "engineer");
        b.roads = vec![(start, ENGINEER), (ENGINEER, near)];
        b.build()
    };
    let mut s = board();
    let mut deployed = None;
    let mut v2 = ai("v2");
    for _ in 0..3 {
        for (_, events) in phase(&mut v2, &mut s) {
            for e in events {
                if let Event::RollerBridgeDeployed { a, b, .. } = e {
                    deployed.get_or_insert((a, b));
                }
            }
        }
        s.apply(Command::EndPhase).unwrap();
    }
    let (a, b) = deployed.expect("the roller bridge is deployed");
    assert!(
        [a, b].contains(&Y1) && s.map().has_bridge(a, b),
        "at the own bridgehead Y1: {a:?}–{b:?}"
    );
    // v1: the roller bridge is an ordinary unit, never deployed.
    let mut s = board();
    let mut v1 = ai("v1");
    for _ in 0..3 {
        let deployed = phase(&mut v1, &mut s).into_iter().any(|(_, e)| {
            e.iter()
                .any(|x| matches!(x, Event::RollerBridgeDeployed { .. }))
        });
        assert!(!deployed, "v1 does not deploy the roller bridge");
        s.apply(Command::EndPhase).unwrap();
    }
}

/// «Сапёр»: a safe bridge serves, so the engineer has no crossing to make;
/// A's objective four hexes away is under threat (B's brigade three hexes
/// from it): v2 walks the engineer there and fortifies it; v1 keeps the
/// engineer in place.
#[test]
fn r_eng_01_r_ai_01_v2_sapper_fortifies_an_objective_under_threat() {
    let objective = Hex::new(2, 3);
    let brigade = Hex::new(4, 4);
    assert_eq!(ENGINEER.distance(objective), 4);
    assert_eq!(brigade.distance(objective), 3);
    let board = || {
        let mut b = Board::new(vec![unit("infantry", B, brigade)]);
        b.bridges.push((Hex::new(3, -1), Y1));
        b.a_objectives.push(objective);
        b.build()
    };
    let mut s = board();
    assert_eq!(engineer_site("v2", &s), None, "no crossing to make");
    let mut v2 = ai("v2");
    let mut fortified = None;
    for _ in 0..3 {
        for (c, _) in phase(&mut v2, &mut s) {
            if c == (Command::Fortify { unit: UnitId(1) }) {
                fortified.get_or_insert(s.unit(UnitId(1)).map(|u| u.hex));
            }
        }
        s.apply(Command::EndPhase).unwrap();
    }
    assert_eq!(
        fortified,
        Some(Some(objective)),
        "the engineer fortifies the objective"
    );
    let mut s = board();
    let mut v1 = ai("v1");
    for _ in 0..3 {
        phase(&mut v1, &mut s);
        s.apply(Command::EndPhase).unwrap();
    }
    assert_eq!(s.unit(UnitId(1)).map(|u| u.hex), Some(ENGINEER));
}

#[test]
fn r_ai_01_v2_crossing_weights_in_ai_json() {
    let v2 = params("v2").v2;
    assert!(v2.crossing_flow_radius > 0 && v2.sapper_radius > 0);
    assert!(v2.crossing_backup_share > 0.0 && v2.crossing_backup_share <= 1.0);
    assert!(v2.sapper_bridgehead_vp > 0.0);
    let v1 = params("v1").v2;
    assert_eq!(v1.crossing_flow_radius, 0);
    assert_eq!(v1.sapper_radius, 0);
    assert_eq!(v1.sapper_bridgehead_vp, 0.0);
}
