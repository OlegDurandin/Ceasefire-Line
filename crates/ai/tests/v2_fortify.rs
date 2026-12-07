//! R-AI-01, R-ENG-01, R-AIR-05 — AI v2 «Укрепить» and «Удар по источнику»
//! (designer decision 2026-12-05, Б): the AI fortifies an objective under
//! threat, not a quiet rear hex; it strikes an enemy source when the supply
//! and income the enemy loses until the source recovers pay for the sortie
//! better than a strike on a unit, never a main source (10) and not under
//! two SAMs without a gain.

mod common;

use common::data_str;
use std::collections::BTreeMap;
use std::sync::Arc;

use ceasefire_ai::{AiHints, AiParams, AiV1};
use ceasefire_core::data::{GameData, GameDataJson};
use ceasefire_core::game::{
    CityValue, Command, GameState, Objective, ScenarioSetup, SideState, UnitId, UnitSetup,
};
use ceasefire_core::hex::Hex;
use ceasefire_core::map::{HexCell, HexMap};
use ceasefire_core::side::SideId;
use ceasefire_core::supply::SupplySource;
use ceasefire_core::tech::{TechBranch, TechLevels};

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
        .unwrap(),
    )
}

fn side(id: SideId, tech: TechLevels) -> SideState {
    SideState {
        id,
        tech,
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

fn unit(class: &str, side: SideId, hex: Hex, supply: u8) -> UnitSetup {
    UnitSetup {
        class: class.into(),
        side,
        hex,
        strength: 10,
        morale_pct: 90,
        exp: 0,
        entrenchment: 0,
        supply: Some(supply),
        hq_rating: None,
        formation: None,
        nation: None,
        model: None,
        name: None,
        offmap_base: None,
    }
}

/// Plain q 0..=19, r −3..=3; A holds q ≤ `split`, B the rest; both rule
/// variants on. A's main source (0, 0), B's main source (19, 0).
struct Board {
    units: Vec<UnitSetup>,
    split: i32,
    sources: Vec<(Hex, u8)>,
    cities: Vec<(Hex, u32)>,
    objectives: Vec<(Hex, i32)>,
    variants: bool,
}

impl Board {
    fn new(split: i32) -> Self {
        Self {
            units: Vec::new(),
            split,
            sources: vec![(Hex::new(0, 0), 10), (Hex::new(19, 0), 10)],
            cities: Vec::new(),
            objectives: Vec::new(),
            variants: true,
        }
    }

    fn build(self) -> GameState {
        let mut map = HexMap::default();
        let mut control = BTreeMap::new();
        for q in 0..=19 {
            for r in -3..=3 {
                map.insert(Hex::new(q, r), HexCell::new("plain"));
                control.insert(Hex::new(q, r), if q <= self.split { A } else { B });
            }
        }
        let tech = TechLevels::default()
            .with(TechBranch::Aviation, 2)
            .with(TechBranch::AirDefense, 2);
        let sc = ScenarioSetup {
            hex_km: None,
            supply_decay_ap: None,
            scale: Default::default(),
            difficulty_overrides: Default::default(),
            seed: 1,
            start_turn: 1,
            sides: vec![side(A, tech.clone()), side(B, tech)],
            map,
            control,
            sources: self
                .sources
                .iter()
                .map(|(hex, value)| SupplySource {
                    hex: *hex,
                    value: *value,
                })
                .collect(),
            units: self.units,
            cities: self
                .cities
                .iter()
                .map(|(hex, value)| CityValue {
                    hex: *hex,
                    value: *value,
                })
                .collect(),
            scheduled_income: vec![],
            objectives: self
                .objectives
                .iter()
                .map(|(hex, vp)| Objective {
                    hex: *hex,
                    nm_value: 5,
                    vp: *vp,
                    income: 0,
                })
                .collect(),
            key_hexes: vec![],
            last_turn: Some(10),
            victory: vec![],
            events: vec![],
            tech_boosts: vec![],
            neutral: vec![],
            offmap_bases: vec![],
            stockpiles: Default::default(),
            variants: if self.variants {
                BTreeMap::from([("fortify".into(), true), ("source_strike".into(), true)])
            } else {
                BTreeMap::new()
            },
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

/// The commands the AI gives in A's first phase.
fn phase(p: AiParams, s: &GameState) -> Vec<Command> {
    let mut ai = AiV1::new(p, AiHints::default(), 1);
    let mut s = s.clone();
    let mut out = Vec::new();
    for _ in 0..60 {
        let c = ai.next(&s);
        if c == Command::EndPhase {
            break;
        }
        out.push(c.clone());
        s.apply(c).expect("legal commands");
    }
    out
}

fn fortified(cmds: &[Command]) -> Vec<UnitId> {
    cmds.iter()
        .filter_map(|c| match c {
            Command::Fortify { unit } => Some(*unit),
            _ => None,
        })
        .collect()
}

fn source_strikes(cmds: &[Command]) -> Vec<Hex> {
    cmds.iter()
        .filter_map(|c| match c {
            Command::AirStrikeSource { hex, .. } => Some(*hex),
            _ => None,
        })
        .collect()
}

// ---------------------------------------------------------------- R-ENG-01

const ENGINEER: UnitId = UnitId(1);

/// A's engineer on A's objective (4, 0) worth 20 VP, A's infantry behind it
/// at (2, 0); B's infantry at `enemy` (none — no threat).
fn fort_game(enemy: Option<Hex>, variants: bool) -> GameState {
    let mut b = Board::new(5);
    b.variants = variants;
    b.units.push(unit("engineer", A, Hex::new(4, 0), 10));
    b.units.push(unit("infantry", A, Hex::new(2, 0), 10));
    if let Some(h) = enemy {
        b.units.push(unit("infantry", B, h, 10));
    }
    b.objectives.push((Hex::new(4, 0), 20));
    b.build()
}

#[test]
fn r_eng_01_r_ai_01_v2_fortifies_an_objective_under_threat() {
    // B's infantry three hexes off — near the objective, out of contact
    // (its ZOC does not reach the engineer).
    let s = fort_game(Some(Hex::new(7, 0)), true);
    assert_eq!(fortified(&phase(params("v2"), &s)), vec![ENGINEER]);
    // v1 never fortifies (the weight is off).
    assert!(fortified(&phase(params("v1"), &s)).is_empty());
    // The scenario without the variant: no order.
    let off = fort_game(Some(Hex::new(7, 0)), false);
    assert!(fortified(&phase(params("v2"), &off)).is_empty());
}

#[test]
fn r_eng_01_r_ai_01_v2_does_not_fortify_a_quiet_rear() {
    // B's only unit far beyond the objective's radius: no threat, no gain.
    let s = fort_game(Some(Hex::new(15, 0)), true);
    assert!(fortified(&phase(params("v2"), &s)).is_empty());
    let empty = fort_game(None, true);
    assert!(fortified(&phase(params("v2"), &empty)).is_empty());
}

// ---------------------------------------------------------------- R-AIR-05

const STRIKE: UnitId = UnitId(1);

/// A's strike aircraft at its city and main source (0, 0); B holds q ≥ 4 with a source
/// at (6, 0) of base `base` and a city there (value 10). B's four infantry
/// brigades at (7..8, −1..0) draw their supply from it (B's main source is
/// far off at (19, 0)) under `unit_sams` SAMs three hexes from the source
/// (out of its umbrella); `source_sams` SAMs next to the source.
fn source_game(base: u8, unit_sams: usize, source_sams: usize) -> GameState {
    let mut b = Board::new(3);
    b.sources.push((Hex::new(6, 0), base));
    b.cities.push((Hex::new(0, 0), 1));
    b.cities.push((Hex::new(6, 0), 10));
    b.units.push(unit("strike", A, Hex::new(0, 0), 10));
    for h in [
        Hex::new(7, 0),
        Hex::new(7, -1),
        Hex::new(8, 0),
        Hex::new(8, -1),
    ] {
        b.units.push(unit("infantry", B, h, base));
    }
    for h in [Hex::new(9, 0), Hex::new(9, -1)]
        .into_iter()
        .take(unit_sams)
    {
        b.units.push(unit("sam_mobile", B, h, base));
    }
    for h in [Hex::new(5, 0), Hex::new(6, 1)]
        .into_iter()
        .take(source_sams)
    {
        b.units.push(unit("sam_mobile", B, h, base));
    }
    b.build()
}

#[test]
fn r_air_05_r_ai_01_v2_strikes_a_source_when_it_beats_a_unit_strike() {
    // The infantry under two umbrellas: striking it loses aircraft; the
    // source in the open feeds all four brigades and the city.
    let s = source_game(8, 2, 0);
    let f = s.forecast_source_strike(STRIKE, Hex::new(6, 0)).unwrap();
    assert_eq!(f.umbrella.losses.expected, 0.0, "the source is in the open");
    let cmds = phase(params("v2"), &s);
    assert_eq!(source_strikes(&cmds), vec![Hex::new(6, 0)]);
    assert!(
        !cmds.iter().any(|c| matches!(c, Command::AirStrike { .. })),
        "no losing strike on the covered infantry: {cmds:?}"
    );
    // v1 does not weigh sources (the weights are off).
    assert!(source_strikes(&phase(params("v1"), &s)).is_empty());
    // The infantry in the open: striking a brigade pays more than the source.
    let open = phase(params("v2"), &source_game(8, 0, 0));
    assert!(source_strikes(&open).is_empty());
    assert!(open.iter().any(|c| matches!(c, Command::AirStrike { .. })));
}

#[test]
fn r_air_05_r_ai_01_v2_spares_a_main_source_and_one_under_two_sams() {
    // A main source (10) is protected (the core refuses the sortie).
    let main = source_game(10, 2, 0);
    assert!(main.forecast_source_strike(STRIKE, Hex::new(6, 0)).is_err());
    assert!(source_strikes(&phase(params("v2"), &main)).is_empty());
    // Two SAMs over the source: the aircraft lost outweigh the supply.
    let covered = source_game(8, 2, 2);
    let f = covered
        .forecast_source_strike(STRIKE, Hex::new(6, 0))
        .unwrap();
    assert!(f.umbrella.losses.expected > 0.0);
    assert!(source_strikes(&phase(params("v2"), &covered)).is_empty());
}

#[test]
fn r_ai_01_v2_fortify_and_source_weights_in_ai_json() {
    let v2 = AiParams::for_player(data_str("ai.json"), "v2").unwrap();
    assert!(v2.v2.fortify_weight > 0.0);
    assert!(v2.v2.fortify_radius > 0);
    assert!(v2.v2.source_supply_weight > 0.0);
    let v1 = AiParams::for_player(data_str("ai.json"), "v1").unwrap();
    assert_eq!(v1.v2.fortify_weight, 0.0);
    assert_eq!(v1.v2.source_supply_weight, 0.0);
    assert_eq!(v1.v2.source_income_weight, 0.0);
}
