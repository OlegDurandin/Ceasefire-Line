//! Tactical AI (T-TECH-01): plays a real dumped battle to the end, every
//! command legal, deterministic by seed.

mod common;

use common::{data_str, repo_str};
use std::sync::Arc;

use ceasefire_ai::tactical::TacticalAi;
use ceasefire_core::data::{GameData, GameDataJson};
use ceasefire_tactical::battle::TurnMode;
use ceasefire_tactical::{build_battle, BattleInput, TacResult, TacRules};

fn play(seed: u64, mode: TurnMode) -> (TacResult, usize) {
    let rules = Arc::new(TacRules::from_json(data_str("tactical.json")).unwrap());
    let data = GameData::from_json(GameDataJson {
        rules: data_str("rules.json"),
        terrain: data_str("terrain.json"),
        units: data_str("units.json"),
        tech: data_str("tech.json"),
    })
    .unwrap();
    let input: BattleInput =
        serde_json::from_str(repo_str("crates/tactical/tests/fixtures/battle.json")).unwrap();
    let mut b = build_battle(rules, &data, &input, seed, mode).unwrap();
    let ai = TacticalAi::new(seed);
    let mut n = 0;
    while b.result.is_none() {
        b.apply(ai.next(&b)).expect("the AI's command is legal");
        n += 1;
        assert!(n < 3000, "the battle ends");
    }
    (b.result.unwrap(), n)
}

#[test]
fn t_tech_01_ai_plays_a_dumped_battle_deterministically() {
    for mode in [TurnMode::Alternating, TurnMode::IgougoOverwatch] {
        let (a, n) = play(3, mode);
        let (b, m) = play(3, mode);
        assert_eq!((a.clone(), n), (b, m), "same seed, same battle");
        assert!(a.turns >= 1 && n > 0);
    }
}

/// T-UNIT-02 (OOB verification 2026-11-30): the AI plays «Тель-Фахр» with
/// the dug-in Pz IV — every command legal, the fixed fire point never moves.
#[test]
fn t_unit_02_ai_keeps_the_fixed_fire_point() {
    use ceasefire_tactical::{build_historical, HistoricalBattle, TacMapFile};
    let rules = Arc::new(TacRules::from_json(data_str("tactical.json")).unwrap());
    let data = GameData::from_json(GameDataJson {
        rules: data_str("rules.json"),
        terrain: data_str("terrain.json"),
        units: data_str("units.json"),
        tech: data_str("tech.json"),
    })
    .unwrap();
    let hb = HistoricalBattle::from_json(data_str("tactical/tel_faher67/battle.json")).unwrap();
    let file = TacMapFile::from_json(data_str("tactical/tel_faher67/map.json")).unwrap();
    for seed in 1..=4 {
        let mut b = build_historical(
            rules.clone(),
            &data,
            &hb,
            Some(&file),
            seed,
            TurnMode::default(),
        )
        .unwrap();
        let fixed: Vec<_> = b
            .units
            .values()
            .filter(|u| u.kind == "dug_in_tank")
            .map(|u| (u.id, u.hex))
            .collect();
        assert_eq!(fixed.len(), 1, "one dug-in Pz IV");
        let ai = TacticalAi::new(seed);
        let mut n = 0;
        while b.result.is_none() {
            b.apply(ai.next(&b)).expect("the AI's command is legal");
            for (id, h) in &fixed {
                if let Some(u) = b.unit(*id).filter(|u| u.steps > 0) {
                    assert_eq!(u.hex, *h, "a fixed fire point stays");
                }
            }
            n += 1;
            assert!(n < 3000, "the battle ends");
        }
    }
}
