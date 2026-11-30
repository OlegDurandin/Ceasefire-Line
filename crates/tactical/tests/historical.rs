//! T-MODE-02: the historical battle «Тель-Фахр, 9 июня 1967» on the
//! «Голаны-67» data (T2): its map from `mapgen tactical`, the synthetic
//! fallback, orders of battle with sources, support, replay.

mod common;

use ceasefire_core::tactical::Role;
use ceasefire_tactical::battle::TurnMode;
use ceasefire_tactical::map::TacMap;
use ceasefire_tactical::{
    build_historical, replay_historical, Action, HistoricalBattle, TacCommand, TacMapFile,
};
use common::*;

fn tel_faher() -> (HistoricalBattle, TacMapFile) {
    (
        HistoricalBattle::from_json(data_str("tactical/tel_faher67/battle.json")).unwrap(),
        TacMapFile::from_json(data_str("tactical/tel_faher67/map.json")).unwrap(),
    )
}

#[test]
fn t_mode_02_tel_faher_builds_on_the_generated_map() {
    let (hb, file) = tel_faher();
    let b = build_historical(
        rules(),
        &data(),
        &hb,
        Some(&file),
        hb.seed,
        TurnMode::default(),
    )
    .unwrap();
    // T-SCALE-02: 8 turns, day.
    assert_eq!((b.max_turns, b.night, b.turn), (8, false, 1));
    assert_eq!((b.map.cols, b.map.rows), (10, 14));
    // T-SCALE-01: three key points by hand, in the defender's half, all his.
    assert_eq!(b.map.key_points.len(), 3);
    for k in &b.map.key_points {
        assert!(b.map.in_defender_half(*k));
        assert_eq!(b.control.get(k), Some(&Role::Defender));
    }
    let faher = TacMap::at(4, 1);
    assert_eq!(b.map.cell(faher).unwrap().terrain, "fortified");
    // The level comes from the DEM: Tel Faher above the valley floor.
    assert!(b.map.level(faher) > b.map.level(TacMap::at(4, 12)));
    // Orders of battle: every unit with a source; the defender entrenched.
    assert!(hb.units.iter().all(|u| !u.source.is_empty()));
    assert!(hb.units.iter().any(|u| !u.confirmed));
    let def = b.unit_at(faher).unwrap();
    assert_eq!(def.role, Role::Defender);
    assert_eq!(def.entrench, 3);
    assert_eq!(
        def.name.as_deref(),
        Some("tac.tel_faher67.unit.syr_187_faher")
    );
    // Attackers start in the bottom rows; the recon company arrives later.
    for u in b.alive(Role::Attacker) {
        assert!(TacMap::offset(u.hex).1 >= 11, "{u:?}");
    }
    assert!(b.units.values().any(|u| u.arrives == Some(5)));
    // Hidden mines in front of Tel Azaziat.
    let mines: Vec<_> = b.map.cells.values().filter(|c| c.mine).collect();
    assert_eq!(mines.len(), 2);
    assert!(mines.iter().all(|c| !c.mine_known));
    // T-SUP-01/02 from the battle file.
    let (a, d) = (&b.support[0], &b.support[1]);
    assert_eq!((a.artillery, a.air, a.mortar, a.any), (3, 1, 1, 0));
    assert_eq!((d.artillery, d.air, d.mortar), (2, 0, 1));
}

#[test]
fn t_scale_01_synthetic_map_without_data() {
    let (hb, _) = tel_faher();
    let a = build_historical(rules(), &data(), &hb, None, 7, TurnMode::default()).unwrap();
    let b = build_historical(rules(), &data(), &hb, None, 7, TurnMode::default()).unwrap();
    assert_eq!(a.map, b.map, "the same seed, the same map");
    assert_eq!(a.map.cells.len(), 140);
    // The hand-made parts stay: key points and fortifications.
    assert_eq!(a.map.key_points.len(), 3);
    assert_eq!(a.map.cell(TacMap::at(4, 1)).unwrap().terrain, "fortified");
    let c = build_historical(rules(), &data(), &hb, None, 8, TurnMode::default()).unwrap();
    assert_ne!(a.map, c.map, "another seed, another synthetic map");
}

#[test]
fn t_scale_01_map_file_is_checked() {
    let (_, mut file) = tel_faher();
    file.terrain[0].push('o');
    assert!(file.to_map(&rules()).is_err());
    let (_, mut file) = tel_faher();
    file.levels[3] = "9999999999".into();
    assert!(file.to_map(&rules()).is_err());
}

/// T-TECH-01, T-RES-04: the historical battle replays from its seed and log.
#[test]
fn t_tech_01_historical_replay() {
    let (hb, file) = tel_faher();
    let r = rules();
    let d = data();
    let mut b = build_historical(r.clone(), &d, &hb, Some(&file), 5, TurnMode::default()).unwrap();
    for _ in 0..20 {
        if b.result.is_some() {
            break;
        }
        let me = b.active;
        let u = b.alive(me).find(|u| !u.activated).unwrap().id;
        b.apply(TacCommand::Act {
            unit: u,
            support: None,
            action: Action::Wait,
        })
        .unwrap();
    }
    let again = replay_historical(r, &d, &hb, Some(&file), 5, TurnMode::default(), &b.log).unwrap();
    assert_eq!(again.units, b.units);
    assert_eq!(again.turn, b.turn);
}
