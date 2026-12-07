//! R-NM-01 in the attack evaluation of AI v1 (stage 4b step 8.0b,
//! `attack.nm_weight`): an enemy step is worth its MPP × (1 − w + w ×
//! vp(enemy step) / vp(own step)), vp(step) = loss_sensitivity /
//! steps_per_loss + VP per enemy step. Against a side that loses 2 NM per
//! 10 steps (Israel), a side with sensitivity 1 takes attacks it would not
//! take on the MPP exchange alone.

mod common;

use common::data_str;
use std::collections::BTreeMap;
use std::sync::Arc;

use ceasefire_ai::params::SideHints;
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
const ATTACKER: UnitId = UnitId(1);
const DEFENDER: UnitId = UnitId(2);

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

fn side(id: SideId, loss_sensitivity: u8) -> SideState {
    SideState {
        id,
        tech: TechLevels::default(),
        national_morale_pct: 100,
        mpp: 0,
        base_income: 0,
        purchase_limits: BTreeMap::new(),
        purchase_alt: Default::default(),
        purchased: BTreeMap::new(),
        loss_sensitivity,
        steps_lost: 0,
        income_bonus_pct: 0,
        exp_bonus: 0,
        spotting_bonus: 0,
        readiness_bonus_pct: 0,
        difficulty_scale_easy_pct: 100,
        night_combat: Vec::new(),
    }
}

fn unit(side: SideId, hex: Hex, strength: u8, entrenchment: u8) -> UnitSetup {
    UnitSetup {
        class: "infantry".into(),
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

/// Plain q 0..=5, r −2..=2; A holds q ≤ 2, B q ≥ 3. A's infantry (2,0)
/// of `strength` faces B's full infantry (3,0) with `entrenchment`; B's
/// sensitivity is 2, A's 1.
fn duel(strength: u8, entrenchment: u8) -> GameState {
    let mut map = HexMap::default();
    let mut control = BTreeMap::new();
    for q in 0..=5 {
        for r in -2..=2 {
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
        sides: vec![side(A, 1), side(B, 2)],
        map,
        control,
        sources: vec![src(0, 0), src(5, 0)],
        units: vec![
            unit(A, Hex::new(2, 0), strength, 0),
            unit(B, Hex::new(3, 0), 10, entrenchment),
        ],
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
    GameState::new(data(), sc).unwrap().0
}

/// A's first phase with v1 (aggressiveness hint 0, seed 1): does it attack?
fn attacks(s: &GameState, nm_weight: f64) -> bool {
    let mut params: serde_json::Value = serde_json::from_str(data_str("ai.json")).unwrap();
    params["attack"]["nm_weight"] = serde_json::json!(nm_weight);
    let mut hints = AiHints::default();
    hints.sides.insert(
        A,
        SideHints {
            aggressiveness: Some(0.0),
            ..Default::default()
        },
    );
    let mut ai = AiV1::new(AiParams::from_json(&params.to_string()).unwrap(), hints, 1);
    let mut s = s.clone();
    for _ in 0..50 {
        let c = ai.next(&s);
        if c == Command::EndPhase {
            return false;
        }
        if matches!(c, Command::Attack { unit, target } if unit == ATTACKER && target == DEFENDER) {
            return true;
        }
        s.apply(c).expect("legal commands");
    }
    false
}

/// R-NM-01 (stage 4b step 8.0b): of the duels whose expected exchange of
/// steps is below the defensive bar on MPP (E[defender] − E[attacker] <
/// 0.36) but above it once B's steps count double (2 E[defender] −
/// E[attacker] > 0.56), v1 attacks only with `nm_weight` 1.
#[test]
fn r_nm_01_v1_weighs_the_enemy_loss_sensitivity() {
    let mut found = 0;
    for strength in 1..=10 {
        for entrenchment in 0..=3 {
            let s = duel(strength, entrenchment);
            let f = s.forecast_attack(ATTACKER, DEFENDER).unwrap();
            let (d, a) = (f.defender_losses.expected, f.attacker_losses.expected);
            if d - a < 0.36 && 2.0 * d - a > 0.56 {
                found += 1;
                assert!(
                    !attacks(&s, 0.0),
                    "MPP only: no attack ({strength}, {entrenchment})"
                );
                assert!(
                    attacks(&s, 1.0),
                    "with R-NM-01: attack ({strength}, {entrenchment})"
                );
            }
        }
    }
    assert!(found > 0, "some duel lies between the two bars");
}
