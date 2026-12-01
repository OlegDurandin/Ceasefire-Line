//! T-MODE-02/T-SCALE-01/T-SUP-01: Sinai historical battles use real maps.
mod common;
use ceasefire_core::tactical::Role;
use ceasefire_tactical::{build_historical, HistoricalBattle, TacMapFile};
use common::{data, data_str, rules};

#[test]
fn t_mode_02_sinai_battles_have_sources_reserves_and_military_points() {
    let catalog: Vec<serde_json::Value> =
        serde_json::from_str(data_str("tactical/battles.json")).unwrap();
    for entry in catalog.iter().filter(|e| e["id"] != "tel_faher67") {
        let id = entry["id"].as_str().unwrap();
        let night = id == "abu_ageila67";
        let hb =
            HistoricalBattle::from_json(data_str(&format!("tactical/{id}/battle.json"))).unwrap();
        let file = TacMapFile::from_json(data_str(&format!("tactical/{id}/map.json"))).unwrap();
        let b = build_historical(
            rules(),
            &data(),
            &hb,
            Some(&file),
            hb.seed,
            Default::default(),
        )
        .unwrap();
        assert_eq!(
            (b.map.cols, b.map.rows, b.max_turns, b.night),
            (10, 14, 8, night)
        );
        assert!(hb
            .units
            .iter()
            .all(|u| !u.source.is_empty() && !u.confirmed));
        assert!(hb
            .units
            .iter()
            .any(|u| u.arrives == Some(3) && u.cell[0] == 0));
        for h in &b.map.key_points {
            assert!(b.map.in_defender_half(*h));
            assert_eq!(b.control.get(h), Some(&Role::Defender));
        }
        assert_eq!(b.support[0].air, u8::from(!night));
        assert_eq!(b.support[0].artillery, 3);
        assert_eq!(b.support[1].artillery, 3);
    }
}
