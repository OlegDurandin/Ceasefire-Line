#![allow(dead_code)]

mod repo_data;
#[allow(unused_imports)]
pub use repo_data::{data_str, repo_root, repo_str};

use std::collections::BTreeMap;

use ceasefire_core::combat::Combatant;
use ceasefire_core::data::{GameData, GameDataJson};
use ceasefire_core::tech::TechLevels;

/// A scenario's texts in `lang`: the common `data/locale/<lang>.json` plus
/// its own `data/scenarios/<id>/locale/<lang>.json` (designer 2026-12-07).
pub fn texts(lang: &str, scenario: &str) -> BTreeMap<String, String> {
    let mut all: BTreeMap<String, String> =
        serde_json::from_str(data_str(&format!("locale/{lang}.json"))).expect("locale");
    let own = repo_root()
        .join("data/scenarios")
        .join(scenario)
        .join("locale")
        .join(format!("{lang}.json"));
    if own.is_file() {
        let own: BTreeMap<String, String> =
            serde_json::from_str(&std::fs::read_to_string(&own).expect("read")).expect("json");
        for (k, v) in own {
            assert!(all.insert(k.clone(), v).is_none(), "{k} twice");
        }
    }
    all
}

pub fn data() -> GameData {
    GameData::from_json(GameDataJson {
        rules: data_str("rules.json"),
        terrain: data_str("terrain.json"),
        units: data_str("units.json"),
        tech: data_str("tech.json"),
    })
    .expect("data/*.json must load")
}

pub fn unit<'a>(
    data: &'a GameData,
    id: &str,
    tech: &TechLevels,
    strength: u8,
    readiness_pct: u8,
    exp_stars: u8,
    entrenchment: u8,
) -> Combatant<'a> {
    let class = data.units.get(id).expect("unit class");
    Combatant {
        class,
        stats: data.tech.unit_stats(class, tech).expect("stats"),
        strength,
        readiness_pct,
        exp_stars,
        entrenchment,
    }
}

pub fn assert_close(actual: f64, expected: f64, tol: f64, what: &str) {
    assert!(
        (actual - expected).abs() <= tol,
        "{what}: expected {expected} ± {tol}, got {actual}"
    );
}

/// Small scenarios for GameState tests.
pub mod scenario {
    use std::collections::BTreeMap;
    use std::sync::Arc;

    use ceasefire_core::game::{GameState, ScenarioSetup, SideState, UnitSetup};
    use ceasefire_core::hex::Hex;
    use ceasefire_core::map::{HexCell, HexMap};
    use ceasefire_core::side::SideId;
    use ceasefire_core::supply::SupplySource;
    use ceasefire_core::tech::TechLevels;

    pub const A: SideId = SideId(0);
    pub const B: SideId = SideId(1);

    /// Plain hexes q in 0..=6, r in -3..=3; side A controls q <= 2, side B the rest.
    pub fn board() -> (HexMap, BTreeMap<Hex, SideId>) {
        let mut map = HexMap::default();
        let mut control = BTreeMap::new();
        for q in 0..=6 {
            for r in -3..=3 {
                map.insert(Hex::new(q, r), HexCell::new("plain"));
                control.insert(Hex::new(q, r), if q <= 2 { A } else { B });
            }
        }
        (map, control)
    }

    pub fn unit(class: &str, side: SideId, hex: Hex) -> UnitSetup {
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

    pub fn setup(
        map: HexMap,
        control: BTreeMap<Hex, SideId>,
        units: Vec<UnitSetup>,
    ) -> ScenarioSetup {
        ScenarioSetup {
            hex_km: None,
            supply_decay_ap: None,
            scale: Default::default(),
            difficulty_overrides: Default::default(),
            seed: 42,
            start_turn: 1,
            sides: vec![side(A), side(B)],
            map,
            control,
            sources: vec![SupplySource {
                hex: Hex::new(0, 0),
                value: 10,
            }],
            units,
            cities: vec![],
            scheduled_income: vec![],
            objectives: vec![],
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

    pub fn side(id: SideId) -> SideState {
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

    /// HQ of rating `rating`: neutral effect at 5 (R-HQ-02).
    pub fn hq(side: SideId, hex: Hex, rating: u8) -> UnitSetup {
        UnitSetup {
            hq_rating: Some(rating),
            ..unit("hq", side, hex)
        }
    }

    pub fn start(setup: ScenarioSetup) -> GameState {
        GameState::new(Arc::new(super::data()), setup)
            .expect("valid setup")
            .0
    }
}
