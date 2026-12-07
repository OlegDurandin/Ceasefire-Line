//! R-AI-01, R-MOVE-02 (stage 5, `crossing_ai`): AI v1 forces a canal — boats,
//! bridge, armour — and the defender strikes the bridge, the engineer and
//! the bridgehead. A small inline fixture, not a scenario.

mod common;

use common::data_str;
use std::collections::BTreeMap;
use std::sync::Arc;

use ceasefire_ai::params::SideHints;
use ceasefire_ai::{play_phase, AiHints, AiParams, AiV1};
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
const GOAL: Hex = Hex::new(8, 0);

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

fn unit(class: &str, side: SideId, hex: Hex, strength: u8) -> UnitSetup {
    serde_json::from_value(serde_json::json!({
        "class": class,
        "side": side,
        "hex": hex,
        "strength": strength,
        "morale_pct": 90,
        "exp": 0,
        "entrenchment": 0,
        "supply": 8,
        "hq_rating": null,
        "formation": null,
        "nation": null,
        "name": null,
        "offmap_base": null
    }))
    .unwrap()
}

/// Plain q 0..=9, r −3..=3; a canal between q = 3 and q = 4 (every side of
/// the two columns). A holds the west bank (q ≤ 3), B the east; B's
/// objective GOAL (8, 0), 50 VP. `a_hexes`: hexes A holds beyond the canal.
fn board(units: Vec<UnitSetup>, a_hexes: &[Hex], bridges: &[(Hex, Hex)]) -> ScenarioSetup {
    let mut map = HexMap::default();
    let mut control = BTreeMap::new();
    for q in 0..=9 {
        for r in -3..=3 {
            map.insert(Hex::new(q, r), HexCell::new("plain"));
            control.insert(Hex::new(q, r), if q <= 3 { A } else { B });
        }
    }
    for r in -3..=3 {
        map.add_canal(Hex::new(3, r), Hex::new(4, r)).unwrap();
        if r > -3 {
            map.add_canal(Hex::new(3, r), Hex::new(4, r - 1)).unwrap();
        }
    }
    for (a, b) in bridges {
        map.add_bridge(*a, *b).unwrap();
    }
    for h in a_hexes {
        control.insert(*h, A);
    }
    ScenarioSetup {
        hex_km: None,
        supply_decay_ap: None,
        scale: Default::default(),
        difficulty_overrides: Default::default(),
        seed: 7,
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
                hex: Hex::new(9, 0),
                value: 10,
            },
        ],
        units,
        cities: vec![],
        scheduled_income: vec![],
        objectives: vec![Objective {
            hex: GOAL,
            nm_value: 5,
            vp: 50,
            income: 0,
        }],
        key_hexes: vec![],
        last_turn: None,
        victory: vec![],
        events: vec![],
        tech_boosts: vec![],
        neutral: vec![],
        offmap_bases: vec![],
        stockpiles: Default::default(),
        variants: BTreeMap::new(),
        conditions: Default::default(),
        war: Default::default(),
    }
}

fn ai() -> AiV1 {
    let mut hints = AiHints::default();
    hints.sides.insert(
        A,
        SideHints {
            aggressiveness: Some(1.0),
            priorities: BTreeMap::new(),
            sequence: vec![GOAL],
            idle_to_objectives: false,
            umbrella_hold_until: None,
            attacker: None,
            offensive: None,
        },
    );
    AiV1::new(AiParams::from_json(data_str("ai.json")).unwrap(), hints, 7)
}

/// The attacker: engineer a hex from the canal, two infantry, two tanks;
/// B holds GOAL with one infantry brigade. A plays v1, B passes.
fn attacker_board() -> GameState {
    let units = vec![
        unit("engineer", A, Hex::new(2, 0), 10),
        unit("infantry", A, Hex::new(2, 1), 10),
        unit("infantry", A, Hex::new(1, -1), 10),
        unit("tank", A, Hex::new(1, 0), 10),
        unit("tank", A, Hex::new(0, 1), 10),
        unit("infantry", B, GOAL, 10),
    ];
    GameState::new(data(), board(units, &[], &[])).unwrap().0
}

fn east(h: Hex) -> bool {
    h.q >= 4
}

#[test]
fn r_ai_01_v1_forces_the_canal_boats_bridge_armour() {
    let mut s = attacker_board();
    let mut ai = ai();
    let mut log: Vec<(u32, Command, Vec<Event>)> = Vec::new();
    let mut armour_across = None;
    for phase in 1..=4u32 {
        let r = play_phase(&mut s, |st| ai.next(st), 200).unwrap();
        assert_eq!(r.refused, 0, "every v1 command is legal");
        for (c, e) in r.commands.iter().zip(std::iter::repeat(&r.events)) {
            log.push((phase, c.clone(), e.clone()));
        }
        let tank_east = s
            .units()
            .any(|u| u.side == A && u.class == "tank" && east(u.hex));
        if tank_east && armour_across.is_none() {
            armour_across = Some(phase);
        }
        // B passes.
        s.apply(Command::EndPhase).unwrap();
    }
    let first = |pred: &dyn Fn(&Command, &GameState) -> bool| {
        log.iter().find(|(_, c, _)| pred(c, &s)).map(|(p, _, _)| *p)
    };
    let boat = log
        .iter()
        .find(|(_, c, _)| {
            matches!(c, Command::Move { unit, path } if path.last().is_some_and(|h| east(*h))
                && (*unit == UnitId(2) || *unit == UnitId(3)))
        })
        .map(|(p, _, _)| *p);
    let bridge = first(&|c, _| matches!(c, Command::BuildBridge { .. }));
    assert!(boat.is_some(), "infantry crosses by boat: {log:?}");
    assert!(bridge.is_some(), "the engineer bridges the canal");
    assert!(boat <= bridge, "boats before the bridge");
    assert!(
        bridge <= Some(2),
        "the bridge is started by the second phase"
    );
    assert!(
        s.map()
            .bridges()
            .any(|(e, st)| st == ceasefire_core::map::BridgeState::Built && {
                let (x, y) = e.hexes();
                east(x) != east(y)
            }),
        "a bridge stands"
    );
    let across = armour_across.expect("armour crosses by the bridge");
    assert!(
        across <= 3,
        "armour across by the third phase, got {across}"
    );
    assert!(across > bridge.unwrap(), "armour after the bridge");
}

#[test]
fn r_ai_01_crossing_is_deterministic() {
    let run = || {
        let mut s = attacker_board();
        let mut ai = ai();
        let mut cmds = Vec::new();
        for _ in 0..3 {
            cmds.extend(play_phase(&mut s, |st| ai.next(st), 200).unwrap().commands);
            s.apply(Command::EndPhase).unwrap();
        }
        cmds
    };
    assert_eq!(run(), run());
}

/// The defender (B, v1) against a built bridge: both banks A's, A's
/// infantry on the east bank, A's engineer on the west bank. B's artillery
/// is in range of the bridge and B's infantry next to the bridgehead.
#[test]
fn r_ai_01_defender_fires_at_the_bridge_and_the_bridgehead() {
    let mut head = unit("infantry", A, Hex::new(4, 0), 4);
    head.morale_pct = 50;
    let units = vec![
        unit("engineer", A, Hex::new(3, 0), 10),
        head,
        unit("artillery", B, Hex::new(6, 0), 10),
        unit("infantry", B, Hex::new(5, 0), 10),
        unit("tank", B, Hex::new(5, -1), 10),
    ];
    let setup = board(
        units,
        &[Hex::new(4, 0)],
        &[(Hex::new(3, 0), Hex::new(4, 0))],
    );
    let mut s = GameState::new(data(), setup).unwrap().0;
    s.apply(Command::EndPhase).unwrap();
    let mut ai = ai();
    let first = ai.next(&s);
    assert_eq!(
        first,
        Command::BombardBridge {
            unit: UnitId(3),
            a: Hex::new(3, 0),
            b: Hex::new(4, 0),
        },
        "artillery on the bridge first"
    );
    let r = play_phase(&mut s, |st| ai.next(st), 200).unwrap();
    assert!(
        r.commands
            .iter()
            .any(|c| matches!(c, Command::Attack { target, .. } if *target == UnitId(2))),
        "the bridgehead is attacked: {:?}",
        r.commands
    );
}

/// The defender against a bridge being built: the engineer is the target
/// (no engineer on the bank, no bridge).
#[test]
fn r_ai_01_defender_fires_at_the_engineer_of_a_bridge_being_built() {
    let units = vec![
        unit("engineer", A, Hex::new(3, 0), 10),
        unit("infantry", A, Hex::new(4, 0), 10),
        unit("artillery", B, Hex::new(5, -1), 10),
    ];
    let setup = board(units, &[Hex::new(4, 0)], &[]);
    let mut s = GameState::new(data(), setup).unwrap().0;
    s.apply(Command::BuildBridge {
        unit: UnitId(1),
        toward: Hex::new(4, 0),
    })
    .unwrap();
    s.apply(Command::EndPhase).unwrap();
    let mut ai = ai();
    assert_eq!(
        ai.next(&s),
        Command::Bombard {
            unit: UnitId(3),
            target: UnitId(1),
        }
    );
}
