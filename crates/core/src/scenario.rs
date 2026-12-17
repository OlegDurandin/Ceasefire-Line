//! Scenario and map loading (`data/scenarios/<id>/scenario.json`, `map.json`)
//! and scenario validation. JSON comes in as strings; the core does no I/O.
//!
//! Hexes in the files are offset coordinates `[col, row]` (flat-top, odd-q:
//! odd columns are shifted down), converted to axial on load.

use std::collections::{BTreeMap, BTreeSet};

use serde::Deserialize;

use crate::data::{DifficultyOverrides, GameData, TargetClass, UnitTag};
use crate::error::RuleError;
use crate::game::{
    CityValue, ClosedBorder, Decision, DecisionCost, Effect, KeyHex, NeutralZone, Objective,
    Predicate, ScenarioEvent, ScenarioSetup, ScheduledIncome, SideState, TechBoost, UnitSetup,
    VictoryThreshold, WarSetup,
};
use crate::hex::Hex;
use crate::map::{HexCell, HexMap, RiverRank};
use crate::side::SideId;
use crate::supply::SupplySource;
use crate::tech::TechLevels;

/// Offset `[col, row]` (odd-q) → axial.
pub fn offset_to_axial([col, row]: [i32; 2]) -> Hex {
    Hex::new(col, row - (col - (col & 1)) / 2)
}

/// Axial → offset `[col, row]` (odd-q).
pub fn axial_to_offset(h: Hex) -> [i32; 2] {
    [h.q, h.r + (h.q - (h.q & 1)) / 2]
}

fn parse<'a, T: Deserialize<'a>>(json: &'a str, what: &str) -> Result<T, RuleError> {
    serde_json::from_str(json).map_err(|e| RuleError::Parse(format!("{what}: {e}")))
}

fn invalid(msg: String) -> RuleError {
    RuleError::InvalidData(msg)
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct LegendEntry {
    terrain: String,
    #[serde(default)]
    pass: bool,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RiverFile {
    a: [i32; 2],
    b: [i32; 2],
    rank: RiverRank,
}

/// The map schema this loader reads (`map.json` `schema_version`; absent = 1).
pub const MAP_SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct MapFile {
    #[serde(default)]
    schema_version: Option<u32>,
    #[serde(default, rename = "_comment")]
    _comment: Option<String>,
    width: usize,
    height: usize,
    legend: BTreeMap<String, LegendEntry>,
    terrain: Vec<String>,
    /// Character → side id; any other character means "nobody".
    control_legend: BTreeMap<String, u8>,
    control: Vec<String>,
    /// R-MOVE-06 (stage 4b): character → nation id; any other character
    /// means "no nation".
    #[serde(default)]
    nation_legend: BTreeMap<String, String>,
    /// R-MOVE-06 (stage 4b): rows of nation characters, like `control`
    /// (empty — no nations on the map).
    #[serde(default)]
    nations: Vec<String>,
    #[serde(default)]
    roads: Vec<Vec<[i32; 2]>>,
    /// R-MOVE-01: dirt roads, polylines of hexes like `roads`.
    #[serde(default)]
    tracks: Vec<Vec<[i32; 2]>>,
    /// R-AIR-01: airfield hexes.
    #[serde(default)]
    airfields: Vec<[i32; 2]>,
    #[serde(default)]
    ports: Vec<PortFile>,
    #[serde(default)]
    canals: Vec<[[i32; 2]; 2]>,
    #[serde(default)]
    rivers: Vec<RiverFile>,
    #[serde(default)]
    rails: Vec<Vec<[i32; 2]>>,
    #[serde(default)]
    bridges: Vec<[[i32; 2]; 2]>,
    /// R-MOVE-02: destroyed bridges (remains on the canal edge).
    #[serde(default)]
    destroyed_bridges: Vec<[[i32; 2]; 2]>,
    /// R-MOVE-02: ferries — supply across the canal only.
    #[serde(default)]
    ferries: Vec<[[i32; 2]; 2]>,
    /// Sources of bridges and ferries (map, date) or `"assumption": true`;
    /// the rules ignore them.
    #[serde(default)]
    #[allow(dead_code)]
    crossing_sources: Option<serde_json::Value>,
    /// Where a generated map came from (mapgen); not used by the rules.
    #[serde(default)]
    #[allow(dead_code)]
    geo: Option<GeoFile>,
    /// R-UI-01: historical road layer with sources (mapgen `roads`); the rules
    /// use `roads`, which mapgen derives from it when `roads_from` says so.
    #[serde(default)]
    #[allow(dead_code)]
    historical_roads: Vec<serde_json::Value>,
    #[serde(default)]
    #[allow(dead_code)]
    roads_from: Option<String>,
    /// OSM-derived roads, bridges and terrain kept while the historical layer
    /// is in use, so it can be switched back.
    #[serde(default)]
    #[allow(dead_code)]
    osm_backup: Option<serde_json::Value>,
    /// R-AIR-01: the airfields' lon/lat and sources behind `airfields` (mapgen).
    #[serde(default)]
    #[allow(dead_code)]
    airfield_sources: Option<serde_json::Value>,
    /// R-UI-02: text labels of seas and regions (client only; the rules
    /// ignore them).
    #[serde(default)]
    labels: Vec<MapLabel>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct PortFile {
    hex: [i32; 2],
    mpp: u32,
}

/// R-UI-02: a text label on the map (sea, region), as in SC. Drawn by the
/// client; the core only checks its shape and that it lies on the map.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MapLabel {
    /// Locale key `label.*` (`data/locale/ru.json`).
    pub key: String,
    /// Fractional offset coordinates `[col, row]`: whole numbers are the
    /// centre of that hex, positions between centres interpolate linearly
    /// (the odd-q shift of half a row changes linearly between columns).
    pub pos: [f64; 2],
    /// Degrees, clockwise on screen.
    #[serde(default)]
    pub rotation: f64,
    pub size: LabelSize,
    /// Where the name comes from (a dated map sheet), for settlement labels;
    /// data only, not drawn.
    #[serde(default)]
    pub source: Option<String>,
}

/// R-UI-02: label sizes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LabelSize {
    Sea,
    Region,
    Small,
}

/// R-UI-02: the map's text labels; each must lie on the map (hex centres
/// span `0..=width-1`, plus half a hex of margin).
pub fn map_labels(json: &str) -> Result<Vec<MapLabel>, RuleError> {
    let file: MapFile = parse(json, "map.json")?;
    check_labels(&file)?;
    Ok(file.labels)
}

fn check_labels(file: &MapFile) -> Result<(), RuleError> {
    let inside = |v: f64, n: usize| v.is_finite() && v >= -0.5 && v <= n as f64 - 0.5;
    for l in &file.labels {
        if !l.key.starts_with("label.") {
            return Err(invalid(format!(
                "map label {}: key must start with `label.`",
                l.key
            )));
        }
        if !(inside(l.pos[0], file.width) && inside(l.pos[1], file.height))
            || !l.rotation.is_finite()
        {
            return Err(invalid(format!(
                "map label {}: {:?} is off the map",
                l.key, l.pos
            )));
        }
    }
    Ok(())
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
#[allow(dead_code)]
struct GeoFile {
    /// West, south, east, north (degrees).
    bbox: [f64; 4],
    /// Distance between neighbouring hex centres.
    hex_km: f64,
    #[serde(default)]
    hillshade: Option<String>,
    #[serde(default)]
    sources: Vec<String>,
    /// Named places from OSM, for the editor.
    #[serde(default)]
    places: Vec<PlaceFile>,
    /// Extent of the bbox in km (east, south).
    #[serde(default)]
    size_km: Option<[f64; 2]>,
    /// R-UI-01: the land's look (`desert`, `temperate`, `steppe`,
    /// `foothills`): the client's war map colours (R-UI-02) and the texture set
    /// of `mapgen bake` (sprites.json `biome_terrain`); none — desert.
    #[serde(default)]
    biome: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
#[allow(dead_code)]
struct PlaceFile {
    name: String,
    kind: String,
    hex: [i32; 2],
    #[serde(default)]
    population: Option<u64>,
}

/// R-MODE-02: the largest `difficulty_scale_easy` of a side.
pub const MAX_DIFFICULTY_SCALE: f64 = 4.0;

fn scale_one() -> f64 {
    1.0
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct SideFile {
    id: u8,
    /// Short tag for logs and localisation keys.
    #[allow(dead_code)]
    key: String,
    #[serde(default)]
    tech: TechLevels,
    national_morale_pct: u8,
    #[serde(default)]
    mpp: u32,
    #[serde(default)]
    base_income: u32,
    #[serde(default = "one")]
    loss_sensitivity: u8,
    /// R-ECO-03: class → count, or `{count, alt}` — `alt: true` marks a
    /// historical unit that fought elsewhere («альтернатива», R-UI-07).
    #[serde(default)]
    purchase_limits: BTreeMap<String, LimitFile>,
    /// R-TURN-02: unit classes of the side that fight at night without penalties.
    #[serde(default)]
    night_combat: Vec<String>,
    /// R-MODE-02, GDD section 16 (rev 265): multiplier of the MPP and
    /// readiness penalties of difficulty levels 1–2 when the AI plays this
    /// side (default 1; experience is not scaled).
    #[serde(default = "scale_one")]
    difficulty_scale_easy: f64,
    /// Where `night_combat` comes from (a reference or «предположение»); the rules ignore it.
    #[serde(default)]
    #[allow(dead_code)]
    night_combat_source: Option<String>,
    /// R-UI-03: ring and control colour ("#rrggbb"); client data, the rules ignore it.
    #[serde(default)]
    #[allow(dead_code)]
    color: Option<String>,
    /// R-UI-03: default facing of the side's models ("left" | "right", towards
    /// the enemy); client data, the rules ignore it.
    #[serde(default)]
    #[allow(dead_code)]
    facing: Option<String>,
    /// R-UI-03: horizontal stripes of the small flag on the unit's plate,
    /// `[["#rrggbb", share], …]` top to bottom; client data.
    #[serde(default)]
    #[allow(dead_code)]
    flag: Option<serde_json::Value>,
}

fn one() -> u8 {
    1
}

/// R-ECO-03 limit entry: a bare count, or a count with the «альтернатива» flag.
#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum LimitFile {
    Count(u32),
    Entry {
        count: u32,
        #[serde(default)]
        alt: bool,
    },
}

impl LimitFile {
    fn count(&self) -> u32 {
        match self {
            Self::Count(n) | Self::Entry { count: n, .. } => *n,
        }
    }

    fn alt(&self) -> bool {
        matches!(self, Self::Entry { alt: true, .. })
    }
}

fn full_strength() -> u8 {
    10
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct UnitFile {
    class: String,
    side: u8,
    hex: [i32; 2],
    #[serde(default = "full_strength")]
    strength: u8,
    morale_pct: u8,
    #[serde(default)]
    exp: u16,
    #[serde(default)]
    entrenchment: u8,
    #[serde(default)]
    supply: Option<u8>,
    #[serde(default)]
    hq_rating: Option<u8>,
    #[serde(default)]
    formation: Option<String>,
    #[serde(default)]
    nation: Option<String>,
    /// R-UI-03: optional sprite model id; does not change unit statistics.
    #[serde(default)]
    model: Option<String>,
    /// R-UI-04: the formation's name, a locale key (`formation.*`).
    #[serde(default)]
    name: Option<String>,
    /// R-AIR-01: aircraft based off the map (an `offmap_bases` id); `hex` is ignored then.
    #[serde(default)]
    offmap_base: Option<String>,
    /// The unit exists only when every listed scenario option has this value
    /// (e.g. `{"first_strike": "free"}`).
    #[serde(default)]
    when: BTreeMap<String, String>,
    /// Where the unit and its position come from, and whether a source
    /// confirms it (section 14: unconfirmed data is marked); the rules ignore them.
    #[serde(default)]
    #[allow(dead_code)]
    source: Option<String>,
    #[serde(default)]
    #[allow(dead_code)]
    confirmed: Option<bool>,
    #[serde(default, rename = "_comment")]
    #[allow(dead_code)]
    comment: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct HexValue {
    hex: [i32; 2],
    value: u32,
}

/// R-SUP-01: a supply source; `stockpile` — isolated owner phases it holds
/// out on its stores (`source_isolation`).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct SourceFile {
    hex: [i32; 2],
    value: u32,
    #[serde(default)]
    stockpile: u8,
    #[serde(default, rename = "_comment")]
    _comment: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ObjectiveFile {
    hex: [i32; 2],
    nm_value: u8,
    vp: i32,
    /// R-ECO-01: MPP each own phase while held.
    #[serde(default)]
    income: u32,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct KeyHexFile {
    hex: [i32; 2],
    side: u8,
    nm_per_turn: u8,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct VictoryFile {
    side: u8,
    decisive: i32,
    victory: i32,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct IncomeFile {
    side: u8,
    from_turn: u32,
    #[serde(default)]
    until_turn: Option<u32>,
    amount: u32,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ScenarioFile {
    #[serde(default, rename = "_comment")]
    _comment: Option<String>,
    #[allow(dead_code)]
    id: String,
    hex_km: f64,
    #[serde(default)]
    supply_decay_ap: Option<f64>,
    /// R-TURN-02 (`company_scale`): turn length, hour of turn 1, night window;
    /// any field missing takes `rules.json` `time`.
    #[serde(default)]
    time: crate::time::TimeSetup,
    /// R-SCALE-01 (`company_scale`): ranges in km replacing those of
    /// `rules.json` / `units.json` in this scenario.
    #[serde(default)]
    ranges: crate::scale::RangeOverrides,
    seed: u64,
    #[serde(default = "first_turn")]
    start_turn: u32,
    #[serde(default)]
    last_turn: Option<u32>,
    sides: Vec<SideFile>,
    #[serde(default)]
    difficulty_overrides: DifficultyOverrides,
    #[serde(default)]
    sources: Vec<SourceFile>,
    #[serde(default)]
    cities: Vec<HexValue>,
    #[serde(default)]
    objectives: Vec<ObjectiveFile>,
    #[serde(default)]
    key_hexes: Vec<KeyHexFile>,
    #[serde(default)]
    victory: Vec<VictoryFile>,
    #[serde(default)]
    scheduled_income: Vec<IncomeFile>,
    #[serde(default)]
    tech_boosts: Vec<BoostFile>,
    /// R-MOVE-06: neutral closed territory by country, offset hexes.
    #[serde(default)]
    neutral: Vec<NeutralFile>,
    /// Stage 4b: nations inside the sides (map `nations`, unit `nation`).
    #[serde(default)]
    nations: Vec<NationFile>,
    /// R-MOVE-06 (stage 4b): closed borders of a side to a nation.
    #[serde(default)]
    closed_borders: Vec<ClosedBorderFile>,
    /// R-UI-04: calendar date of the first turn ("YYYY-MM-DD"); client data,
    /// the rules ignore it.
    #[serde(default)]
    #[allow(dead_code)]
    start_date: Option<String>,
    /// Stage 6 (designer 2026-12-17): the author's package revision (the
    /// editor's «Ревизия пакета», the package manifest's `package_version`);
    /// the rules ignore it.
    #[serde(default)]
    #[allow(dead_code)]
    package_version: Option<u32>,
    /// R-AI-01: hints for the computer opponent (priorities, aggressiveness);
    /// read by the AI crate, the rules ignore them.
    #[serde(default)]
    #[allow(dead_code)]
    ai: Option<serde_json::Value>,
    /// R-AIR-01: bases off the map.
    #[serde(default)]
    offmap_bases: Vec<OffMapBaseFile>,
    /// Scenario options and their chosen values (e.g. `first_strike`:
    /// `historical` | `free`); units carry `when` conditions on them.
    #[serde(default)]
    options: BTreeMap<String, String>,
    /// Rule variants on or off for this scenario (names of `rules.variants`).
    #[serde(default)]
    variants: BTreeMap<String, bool>,
    /// R-NM-02: sudden-death threshold per side (`null` — never breaks).
    #[serde(default)]
    sudden_death: Vec<SuddenDeathFile>,
    /// R-NM-02: exit hexes per side.
    #[serde(default)]
    exits: Vec<ExitFile>,
    /// R-NM-02: VP per enemy step lost, per side.
    #[serde(default)]
    vp_per_enemy_step: Vec<SideVpFile>,
    /// R-NM-02: VP for a side's hex supply at a hex («коридор снабжения»).
    #[serde(default)]
    supply_vp: Vec<SupplyVpFile>,
    /// R-UI-02: pictures on the map (client data, `load_map_objects`).
    #[serde(default)]
    #[allow(dead_code)]
    map_objects: Vec<MapObject>,
    units: Vec<UnitFile>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct SupplyVpFile {
    side: u8,
    hex: [i32; 2],
    min_supply: u8,
    vp: i32,
    #[serde(default, rename = "_comment")]
    _comment: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct SuddenDeathFile {
    side: u8,
    threshold: Option<u8>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ExitFile {
    side: u8,
    hexes: Vec<[i32; 2]>,
    vp_per_step: i32,
    #[serde(default)]
    open: bool,
    /// Where the hexes come from (data notes).
    #[serde(default, rename = "_comment")]
    _comment: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct SideVpFile {
    side: u8,
    vp: i32,
    /// R-NM-02: `vp` per this many enemy steps (default 1).
    #[serde(default = "one_step")]
    per_steps: u32,
}

fn one_step() -> u32 {
    1
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct OffMapBaseFile {
    id: String,
    side: u8,
    edge: crate::game::MapEdge,
    distance_km: f64,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct NationFile {
    id: String,
    side: u8,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ClosedBorderFile {
    side: u8,
    nation: String,
    #[serde(default)]
    open: bool,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct NeutralFile {
    id: String,
    hexes: Vec<[i32; 2]>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct BoostFile {
    id: String,
    side: u8,
    branch: crate::tech::TechBranch,
    cost: u32,
    turns: u32,
}

fn first_turn() -> u32 {
    1
}

fn unit_setup(u: UnitFile) -> UnitSetup {
    UnitSetup {
        class: u.class,
        side: SideId(u.side),
        hex: offset_to_axial(u.hex),
        strength: u.strength,
        morale_pct: u.morale_pct,
        exp: u.exp,
        entrenchment: u.entrenchment,
        supply: u.supply,
        hq_rating: u.hq_rating,
        formation: u.formation,
        nation: u.nation,
        model: u.model,
        name: u.name,
        offmap_base: u.offmap_base,
    }
}

#[derive(Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum PredicateFile {
    Turn {
        turn: u32,
    },
    HexControl {
        hex: [i32; 2],
        side: u8,
    },
    NmAtMost {
        side: u8,
        pct: u8,
    },
    LossesAtLeast {
        side: u8,
        steps: u32,
    },
    UnitNear {
        side: u8,
        hex: [i32; 2],
        km: u32,
    },
    SupplyAtHex {
        hex: [i32; 2],
        side: u8,
        min: u8,
    },
    ControlChanged {
        hex: [i32; 2],
        #[serde(default)]
        to_side: Option<u8>,
    },
    NationCeasefire {
        nation: String,
    },
    NationLosses {
        nation: String,
        steps: u32,
    },
    NationObjectivesLost {
        nation: String,
        #[serde(default)]
        count: Option<u32>,
    },
    ForceRatio {
        side: u8,
        nation: String,
        km: u32,
        ratio_pct: u32,
    },
    AnyOf {
        of: Vec<PredicateFile>,
    },
    AllOf {
        of: Vec<PredicateFile>,
    },
    Not {
        of: Box<PredicateFile>,
    },
}

impl From<PredicateFile> for Predicate {
    fn from(p: PredicateFile) -> Self {
        match p {
            PredicateFile::Turn { turn } => Predicate::Turn { turn },
            PredicateFile::HexControl { hex, side } => Predicate::HexControl {
                hex: offset_to_axial(hex),
                side: SideId(side),
            },
            PredicateFile::NmAtMost { side, pct } => Predicate::NmAtMost {
                side: SideId(side),
                pct,
            },
            PredicateFile::LossesAtLeast { side, steps } => Predicate::LossesAtLeast {
                side: SideId(side),
                steps,
            },
            PredicateFile::UnitNear { side, hex, km } => Predicate::UnitNear {
                side: SideId(side),
                hex: offset_to_axial(hex),
                km,
            },
            PredicateFile::SupplyAtHex { hex, side, min } => Predicate::SupplyAtHex {
                hex: offset_to_axial(hex),
                side: SideId(side),
                min,
            },
            PredicateFile::ControlChanged { hex, to_side } => Predicate::ControlChanged {
                hex: offset_to_axial(hex),
                to_side: to_side.map(SideId),
            },
            PredicateFile::NationCeasefire { nation } => Predicate::NationCeasefire { nation },
            PredicateFile::NationLosses { nation, steps } => {
                Predicate::NationLosses { nation, steps }
            }
            PredicateFile::NationObjectivesLost { nation, count } => {
                Predicate::NationObjectivesLost { nation, count }
            }
            PredicateFile::ForceRatio {
                side,
                nation,
                km,
                ratio_pct,
            } => Predicate::ForceRatio {
                side: SideId(side),
                nation,
                km,
                ratio_pct,
            },
            PredicateFile::AnyOf { of } => Predicate::AnyOf {
                of: of.into_iter().map(Into::into).collect(),
            },
            PredicateFile::Not { of } => Predicate::Not {
                of: Box::new((*of).into()),
            },
            PredicateFile::AllOf { of } => Predicate::AllOf {
                of: of.into_iter().map(Into::into).collect(),
            },
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum EffectFile {
    DistantBlockade {
        side: u8,
        mpp: u32,
        phases: u32,
    },
    Reinforcements {
        units: Vec<UnitFile>,
    },
    Mpp {
        side: u8,
        amount: i32,
    },
    Nm {
        side: u8,
        change: i32,
    },
    ShiftLastTurn {
        turns: i32,
    },
    SetLastTurn {
        turn: u32,
    },
    Message {
        key: String,
    },
    UnitsMorale {
        side: u8,
        change: i32,
        #[serde(default)]
        nation: Option<String>,
    },
    UnitsEntrenchment {
        side: u8,
        change: i32,
        #[serde(default)]
        nation: Option<String>,
    },
    OpenExits {
        side: u8,
    },
    WithdrawUnit {
        side: u8,
        name: String,
    },
    UnitsReadinessPenalty {
        side: u8,
        pct: u8,
        #[serde(default)]
        nation: Option<String>,
    },
    DestroyBridge {
        a: [i32; 2],
        b: [i32; 2],
    },
    ObjectiveIncomeMod {
        hex: [i32; 2],
        mult: f64,
        phases: u32,
    },
    NationCeasefire {
        nation: String,
    },
    OpenBorder {
        side: u8,
        nation: String,
    },
}

impl From<EffectFile> for Effect {
    fn from(e: EffectFile) -> Self {
        match e {
            EffectFile::Reinforcements { units } => Effect::Reinforcements {
                units: units.into_iter().map(unit_setup).collect(),
            },
            EffectFile::DistantBlockade { side, mpp, phases } => Effect::DistantBlockade {
                side: SideId(side),
                mpp,
                phases,
            },
            EffectFile::Mpp { side, amount } => Effect::Mpp {
                side: SideId(side),
                amount,
            },
            EffectFile::Nm { side, change } => Effect::Nm {
                side: SideId(side),
                change,
            },
            EffectFile::ShiftLastTurn { turns } => Effect::ShiftLastTurn { turns },
            EffectFile::SetLastTurn { turn } => Effect::SetLastTurn { turn },
            EffectFile::Message { key } => Effect::Message { key },
            EffectFile::UnitsMorale {
                side,
                change,
                nation,
            } => Effect::UnitsMorale {
                side: SideId(side),
                change,
                nation,
            },
            EffectFile::UnitsEntrenchment {
                side,
                change,
                nation,
            } => Effect::UnitsEntrenchment {
                side: SideId(side),
                change,
                nation,
            },
            EffectFile::OpenExits { side } => Effect::OpenExits { side: SideId(side) },
            EffectFile::WithdrawUnit { side, name } => Effect::WithdrawUnit {
                side: SideId(side),
                name,
            },
            EffectFile::UnitsReadinessPenalty { side, pct, nation } => {
                Effect::UnitsReadinessPenalty {
                    side: SideId(side),
                    pct,
                    nation,
                }
            }
            EffectFile::DestroyBridge { a, b } => Effect::DestroyBridge {
                a: offset_to_axial(a),
                b: offset_to_axial(b),
            },
            EffectFile::ObjectiveIncomeMod { hex, mult, phases } => Effect::ObjectiveIncomeMod {
                hex: offset_to_axial(hex),
                mult,
                phases,
            },
            EffectFile::NationCeasefire { nation } => Effect::NationCeasefire { nation },
            EffectFile::OpenBorder { side, nation } => Effect::OpenBorder {
                side: SideId(side),
                nation,
            },
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct EventFile {
    id: String,
    /// A note for designers; ignored.
    #[serde(default, rename = "_comment")]
    _comment: Option<String>,
    #[serde(default)]
    phase_of: Option<u8>,
    /// R-UI-07: show as a window until clicked.
    #[serde(default)]
    important: bool,
    /// R-UI-07: the window's title and text keys and illustration id (client
    /// data); the core keeps the title (a window shows once per game).
    #[serde(default)]
    window: Option<serde_json::Value>,
    /// R-EVT-01: fires every time its trigger holds, not once.
    #[serde(default)]
    repeatable: bool,
    /// R-UI-07: events sharing a group show one window per game (by default).
    #[serde(default)]
    window_group: Option<String>,
    trigger: PredicateFile,
    #[serde(default)]
    conditions: Vec<PredicateFile>,
    effects: Vec<EffectFile>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct EventsFile {
    #[serde(default, rename = "_comment")]
    _comment: Option<String>,
    events: Vec<EventFile>,
    /// R-EVT-02 (stage 4b).
    #[serde(default)]
    decisions: Vec<DecisionFile>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct DecisionCostFile {
    #[serde(default)]
    nm: u8,
    #[serde(default)]
    mpp: u32,
    #[serde(default)]
    last_turn_shift: i32,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct DecisionAiFile {
    when: PredicateFile,
}

/// R-EVT-02: a decision (`events.json` `decisions`).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct DecisionFile {
    id: String,
    #[serde(default, rename = "_comment")]
    _comment: Option<String>,
    side: u8,
    title: String,
    text: String,
    #[serde(default = "first_turn")]
    from_turn: u32,
    #[serde(default)]
    until_turn: Option<u32>,
    #[serde(default)]
    cost: DecisionCostFile,
    effects: Vec<EffectFile>,
    /// R-AI-01: when the computer takes it; absent — never.
    #[serde(default)]
    ai: Option<DecisionAiFile>,
}

impl From<DecisionFile> for Decision {
    fn from(d: DecisionFile) -> Self {
        Decision {
            id: d.id,
            side: SideId(d.side),
            title: d.title,
            text: d.text,
            from_turn: d.from_turn,
            until_turn: d.until_turn,
            cost: DecisionCost {
                nm: d.cost.nm,
                mpp: d.cost.mpp,
                last_turn_shift: d.cost.last_turn_shift,
            },
            effects: d.effects.into_iter().map(Into::into).collect(),
            ai_when: d.ai.map(|a| a.when.into()),
        }
    }
}

/// R-EVT-01, R-EVT-02: `events.json` — events and decisions.
fn parse_events(json: &str) -> Result<(Vec<ScenarioEvent>, Vec<Decision>), RuleError> {
    // R-EVT-02: `until_turn` before `from_turn` is `ScenarioIssue::DecisionTurns`
    // (stage 6 step 5: the editor shows it at the decision, not as a load error).
    let file: EventsFile = parse(json, "events.json")?;
    let decisions = file.decisions.into_iter().map(Into::into).collect();
    let events = file
        .events
        .into_iter()
        .map(|e| {
            if e.window_group
                .as_deref()
                .is_some_and(|g| g.trim().is_empty())
            {
                return Err(invalid(format!(
                    "event `{}`: window_group must not be empty",
                    e.id
                )));
            }
            for effect in &e.effects {
                if let EffectFile::ObjectiveIncomeMod { mult, .. } = effect {
                    if !mult.is_finite() || *mult < 0.0 {
                        return Err(invalid(format!(
                            "event `{}`: objective_income_mod mult must be ≥ 0",
                            e.id
                        )));
                    }
                }
            }
            let window = e
                .window
                .as_ref()
                .and_then(|w| w.get("title"))
                .and_then(|t| t.as_str())
                .map(str::to_owned);
            Ok(ScenarioEvent {
                id: e.id,
                important: e.important,
                window,
                window_group: e.window_group,
                repeatable: e.repeatable,
                phase_of: e.phase_of.map(SideId),
                trigger: e.trigger.into(),
                conditions: e.conditions.into_iter().map(Into::into).collect(),
                effects: e.effects.into_iter().map(Into::into).collect(),
            })
        })
        .collect::<Result<_, RuleError>>()?;
    Ok((events, decisions))
}

/// R-UI-02: a picture on the map at a hex (`scenario.json` `map_objects`),
/// drawn by the client above the baked tiles; the rules ignore it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub struct MapObject {
    /// Offset `[col, row]`, as in the files.
    pub hex: [i32; 2],
    /// Asset id in `assets/manifest.json` (e.g. `obj_oil_field`).
    pub sprite: String,
    /// Optional starting look (e.g. `burning`); the client may derive it
    /// from the game state.
    #[serde(default)]
    pub state: Option<String>,
}

#[derive(Deserialize)]
struct MapObjectsOnly {
    #[serde(default)]
    map_objects: Vec<MapObject>,
}

/// R-UI-02: the scenario's map objects (`scenario.json` `map_objects`).
pub fn load_map_objects(scenario_json: &str) -> Result<Vec<MapObject>, RuleError> {
    let file: MapObjectsOnly = parse(scenario_json, "scenario.json")?;
    Ok(file.map_objects)
}

/// R-UI-02: map objects must sit on the map. Sprites are checked against the
/// asset manifest by `sim assets-check`.
pub fn validate_map_objects(map: &HexMap, objects: &[MapObject]) -> Vec<ScenarioIssue> {
    objects
        .iter()
        .filter(|o| map.cell(offset_to_axial(o.hex)).is_none())
        .map(|o| ScenarioIssue::MarkerOffMap {
            what: "map object",
            hex: o.hex,
        })
        .collect()
}

/// `map.json` → map and initial hex control.
pub fn load_map(json: &str) -> Result<(HexMap, BTreeMap<Hex, SideId>), RuleError> {
    let file: MapFile = parse(json, "map.json")?;
    build_map(&file)
}

/// R-MOVE-06 (stage 4b): `map.json` `nations` rows → nation of each tagged hex.
fn map_nations(file: &MapFile) -> Result<BTreeMap<Hex, String>, RuleError> {
    let mut out = BTreeMap::new();
    if file.nations.is_empty() {
        return Ok(out);
    }
    if file.nations.len() != file.height {
        return Err(invalid(format!("map: need {} nations rows", file.height)));
    }
    for (row, line) in file.nations.iter().enumerate() {
        let chars: Vec<char> = line.chars().collect();
        if chars.len() != file.width {
            return Err(invalid(format!(
                "map nations row {row}: need {} characters",
                file.width
            )));
        }
        for (col, ch) in chars.iter().enumerate() {
            if let Some(n) = file.nation_legend.get(&ch.to_string()) {
                out.insert(offset_to_axial([col as i32, row as i32]), n.clone());
            }
        }
    }
    Ok(out)
}

fn build_map(file: &MapFile) -> Result<(HexMap, BTreeMap<Hex, SideId>), RuleError> {
    if let Some(version) = file.schema_version {
        if version != MAP_SCHEMA_VERSION {
            return Err(invalid(format!("unsupported map schema_version {version}")));
        }
    }
    check_labels(file)?;
    if file
        .legend
        .values()
        .any(|entry| entry.terrain == "depression")
    {
        return Err(invalid("map: terrain `depression` was removed in R-MOVE-01 (GDD rev 278); choose a supported terrain".to_owned()));
    }
    if file.terrain.len() != file.height || file.control.len() != file.height {
        return Err(invalid(format!(
            "map: need {} terrain and control rows",
            file.height
        )));
    }
    let mut map = HexMap::default();
    let mut control = BTreeMap::new();
    for (row, (t_line, c_line)) in file.terrain.iter().zip(&file.control).enumerate() {
        let t: Vec<char> = t_line.chars().collect();
        let c: Vec<char> = c_line.chars().collect();
        if t.len() != file.width || c.len() != file.width {
            return Err(invalid(format!(
                "map row {row}: need {} characters",
                file.width
            )));
        }
        for col in 0..file.width {
            let hex = offset_to_axial([col as i32, row as i32]);
            let entry = file
                .legend
                .get(&t[col].to_string())
                .ok_or_else(|| invalid(format!("map [{col},{row}]: no legend for '{}'", t[col])))?;
            map.insert(
                hex,
                HexCell {
                    terrain: entry.terrain.clone(),
                    pass: entry.pass,
                },
            );
            if let Some(&side) = file.control_legend.get(&c[col].to_string()) {
                control.insert(hex, SideId(side));
            }
        }
    }
    for road in &file.roads {
        for pair in road.windows(2) {
            map.add_road(offset_to_axial(pair[0]), offset_to_axial(pair[1]))
                .map_err(|_| {
                    invalid(format!("road {:?} → {:?}: not adjacent", pair[0], pair[1]))
                })?;
        }
    }
    for track in &file.tracks {
        for pair in track.windows(2) {
            map.add_track(offset_to_axial(pair[0]), offset_to_axial(pair[1]))
                .map_err(|_| {
                    invalid(format!("track {:?} → {:?}: not adjacent", pair[0], pair[1]))
                })?;
        }
    }
    for [a, b] in &file.canals {
        map.add_canal(offset_to_axial(*a), offset_to_axial(*b))?;
    }
    for river in &file.rivers {
        map.add_river(
            offset_to_axial(river.a),
            offset_to_axial(river.b),
            river.rank,
        )?;
    }
    for rail in &file.rails {
        for pair in rail.windows(2) {
            map.add_rail(offset_to_axial(pair[0]), offset_to_axial(pair[1]))?;
        }
    }
    for h in &file.airfields {
        if map.cell(offset_to_axial(*h)).is_none() {
            return Err(invalid(format!("airfield {h:?} is off the map")));
        }
        map.add_airfield(offset_to_axial(*h));
    }
    for port in &file.ports {
        map.add_port(offset_to_axial(port.hex), port.mpp)?;
    }
    for [a, b] in &file.bridges {
        map.add_bridge(offset_to_axial(*a), offset_to_axial(*b))?;
    }
    for [a, b] in &file.destroyed_bridges {
        map.destroy_bridge(offset_to_axial(*a), offset_to_axial(*b))?;
    }
    for [a, b] in &file.ferries {
        map.add_ferry(offset_to_axial(*a), offset_to_axial(*b))?;
    }
    Ok((map, control))
}

/// Builds a [`ScenarioSetup`] from `scenario.json`, `map.json` and the
/// optional `events.json` texts.
pub fn load_scenario(
    scenario_json: &str,
    map_json: &str,
    events_json: Option<&str>,
) -> Result<ScenarioSetup, RuleError> {
    let file: ScenarioFile = parse(scenario_json, "scenario.json")?;
    let map_file: MapFile = parse(map_json, "map.json")?;
    let (map, control) = build_map(&map_file)?;
    let nation_hexes = map_nations(&map_file)?;
    let (events, decisions) = events_json
        .map(parse_events)
        .transpose()?
        .unwrap_or_default();
    // R-NM-02: one record per side (the file's list becomes a map by side).
    for (field, sides) in [
        (
            "sudden_death",
            file.sudden_death.iter().map(|x| x.side).collect::<Vec<_>>(),
        ),
        (
            "vp_per_enemy_step",
            file.vp_per_enemy_step.iter().map(|x| x.side).collect(),
        ),
    ] {
        let mut seen = BTreeSet::new();
        if let Some(side) = sides.into_iter().find(|s| !seen.insert(*s)) {
            return Err(invalid(format!("{field}: side {side} listed twice")));
        }
    }
    let mut nation_sides = BTreeMap::new();
    for n in &file.nations {
        if nation_sides.insert(n.id.clone(), SideId(n.side)).is_some() {
            return Err(invalid(format!("nation `{}` listed twice", n.id)));
        }
    }
    let war = WarSetup {
        nation_hexes,
        nation_sides,
        closed_borders: file
            .closed_borders
            .iter()
            .map(|b| ClosedBorder {
                side: SideId(b.side),
                nation: b.nation.clone(),
                open: b.open,
            })
            .collect(),
        decisions,
    };
    let hex = offset_to_axial;
    // R-MODE-02: `difficulty_scale_easy` in hundredths, 0 < scale <= 4.
    let mut scale_pcts: BTreeMap<u8, u16> = BTreeMap::new();
    for s in &file.sides {
        if !(s.difficulty_scale_easy > 0.0 && s.difficulty_scale_easy <= MAX_DIFFICULTY_SCALE) {
            return Err(RuleError::InvalidData(format!(
                "side {}: difficulty_scale_easy {} outside (0, {MAX_DIFFICULTY_SCALE}]",
                s.id, s.difficulty_scale_easy
            )));
        }
        let pct = crate::math::round_half_up(s.difficulty_scale_easy * 100.0);
        scale_pcts.insert(s.id, u16::try_from(pct).unwrap_or(100));
    }
    Ok(ScenarioSetup {
        hex_km: Some(file.hex_km),
        supply_decay_ap: file.supply_decay_ap,
        scale: crate::scale::ScaleSetup {
            time: file.time,
            ranges: file.ranges,
        },
        seed: file.seed,
        start_turn: file.start_turn,
        difficulty_overrides: file.difficulty_overrides,
        sides: file
            .sides
            .into_iter()
            .map(|s| SideState {
                id: SideId(s.id),
                tech: s.tech,
                national_morale_pct: s.national_morale_pct,
                mpp: s.mpp,
                base_income: s.base_income,
                purchase_alt: s
                    .purchase_limits
                    .iter()
                    .filter(|(_, l)| l.alt())
                    .map(|(c, _)| c.clone())
                    .collect(),
                purchase_limits: s
                    .purchase_limits
                    .iter()
                    .map(|(c, l)| (c.clone(), l.count()))
                    .collect(),
                purchased: BTreeMap::new(),
                loss_sensitivity: s.loss_sensitivity,
                steps_lost: 0,
                income_bonus_pct: 0,
                exp_bonus: 0,
                spotting_bonus: 0,
                readiness_bonus_pct: 0,
                night_combat: s.night_combat,
                difficulty_scale_easy_pct: scale_pcts.get(&s.id).copied().unwrap_or(100),
            })
            .collect(),
        map,
        control,
        sources: file
            .sources
            .iter()
            .map(|s| {
                let value = u8::try_from(s.value)
                    .map_err(|_| invalid(format!("source {:?}: value", s.hex)))?;
                Ok(SupplySource {
                    hex: hex(s.hex),
                    value,
                })
            })
            .collect::<Result<_, RuleError>>()?,
        stockpiles: file
            .sources
            .iter()
            .filter(|s| s.stockpile > 0)
            .map(|s| (hex(s.hex), s.stockpile))
            .collect(),
        // Units of the chosen scenario options only (`when`).
        units: file
            .units
            .into_iter()
            .filter(|u| u.when.iter().all(|(k, v)| file.options.get(k) == Some(v)))
            .map(unit_setup)
            .collect(),
        cities: file
            .cities
            .iter()
            .map(|c| CityValue {
                hex: hex(c.hex),
                value: c.value,
            })
            .collect(),
        scheduled_income: file
            .scheduled_income
            .iter()
            .map(|e| ScheduledIncome {
                side: SideId(e.side),
                from_turn: e.from_turn,
                until_turn: e.until_turn,
                amount: e.amount,
            })
            .collect(),
        objectives: file
            .objectives
            .iter()
            .map(|o| Objective {
                hex: hex(o.hex),
                nm_value: o.nm_value,
                vp: o.vp,
                income: o.income,
            })
            .collect(),
        key_hexes: file
            .key_hexes
            .iter()
            .map(|k| KeyHex {
                hex: hex(k.hex),
                side: SideId(k.side),
                nm_per_turn: k.nm_per_turn,
            })
            .collect(),
        last_turn: file.last_turn,
        victory: file
            .victory
            .iter()
            .map(|v| VictoryThreshold {
                side: SideId(v.side),
                decisive: v.decisive,
                victory: v.victory,
            })
            .collect(),
        events,
        tech_boosts: file
            .tech_boosts
            .into_iter()
            .map(|b| TechBoost {
                id: b.id,
                side: SideId(b.side),
                branch: b.branch,
                cost: b.cost,
                turns: b.turns,
            })
            .collect(),
        variants: file.variants.clone(),
        conditions: crate::game::VictoryConditions {
            sudden_death: file
                .sudden_death
                .iter()
                .map(|x| (SideId(x.side), x.threshold))
                .collect(),
            exits: file
                .exits
                .iter()
                .map(|x| crate::game::ExitZone {
                    side: SideId(x.side),
                    hexes: x.hexes.iter().map(|h| hex(*h)).collect(),
                    vp_per_step: x.vp_per_step,
                    open: x.open,
                })
                .collect(),
            vp_per_enemy_step: file
                .vp_per_enemy_step
                .iter()
                .map(|x| {
                    (
                        SideId(x.side),
                        crate::game::StepVp {
                            vp: x.vp,
                            per_steps: x.per_steps,
                        },
                    )
                })
                .collect(),
            supply_vp: file
                .supply_vp
                .iter()
                .map(|x| crate::game::SupplyVp {
                    side: SideId(x.side),
                    hex: hex(x.hex),
                    min_supply: x.min_supply,
                    vp: x.vp,
                })
                .collect(),
        },
        offmap_bases: file
            .offmap_bases
            .into_iter()
            .map(|b| crate::game::OffMapBase {
                id: b.id,
                side: SideId(b.side),
                edge: b.edge,
                distance_km: b.distance_km,
            })
            .collect(),
        neutral: file
            .neutral
            .into_iter()
            .map(|n| NeutralZone {
                id: n.id,
                hexes: n.hexes.into_iter().map(offset_to_axial).collect(),
            })
            .collect(),
        war,
    })
}

/// Problems that make a scenario unplayable. Hexes are reported in offset
/// coordinates, as in the files.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ScenarioIssue {
    /// R-MODE-02.
    InvalidDifficultyOverride {
        message: String,
    },
    UnknownSide {
        unit: usize,
        side: u8,
    },
    UnknownClass {
        unit: usize,
        class: String,
    },
    UnknownTerrain {
        hex: [i32; 2],
        terrain: String,
    },
    OffMap {
        unit: usize,
        hex: [i32; 2],
    },
    /// Ground unit on terrain it cannot enter (mountains without a pass).
    Impassable {
        unit: usize,
        hex: [i32; 2],
    },
    /// R-TURN-03: more than one unit of a layer in a hex.
    LayerClash {
        hex: [i32; 2],
        layer: &'static str,
    },
    /// R-HQ-02: a side with line units but no HQ.
    NoHq {
        side: u8,
    },
    /// Sources, cities, objectives or key hexes on terrain no ground unit can
    /// enter (water, mountains without a pass).
    MarkerImpassable {
        what: &'static str,
        hex: [i32; 2],
    },
    /// Sources, cities, objectives or key hexes off the map.
    MarkerOffMap {
        what: &'static str,
        hex: [i32; 2],
    },
    /// R-MOVE-01: water belongs to nobody.
    ControlledWater {
        hex: [i32; 2],
    },
    /// R-MOVE-06: neutral closed territory holds no units, control or
    /// scenario markers (`what`: unit, control, source, city, objective,
    /// key hex, event).
    Neutral {
        what: &'static str,
        hex: [i32; 2],
    },
    /// R-TECH-02.
    DuplicateBoost {
        id: String,
    },
    BoostUnknownSide {
        boost: String,
        side: u8,
    },
    /// R-EVT-01.
    DuplicateEvent {
        id: String,
    },
    EventUnknownSide {
        event: String,
        side: u8,
    },
    EventUnknownClass {
        event: String,
        class: String,
    },
    EventHexOffMap {
        event: String,
        hex: [i32; 2],
    },
    /// R-EVT-01 `control_changed`, `objective_income_mod`: the hex must be an
    /// objective of the scenario.
    EventHexNotObjective {
        event: String,
        hex: [i32; 2],
    },
    /// R-EVT-02.
    DuplicateDecision {
        id: String,
    },
    /// Stage 4b: an event, decision or closed border names a nation that no
    /// unit, map hex or `nations` entry has.
    UnknownNation {
        record: String,
        nation: String,
    },
    /// Stage 4b: a nation on two sides (`nations`, units).
    NationOnTwoSides {
        nation: String,
    },
    /// R-EVT-01 (stage 4b): a per-unit effect names a nation of another side.
    EffectNationOtherSide {
        event: String,
        nation: String,
        side: u8,
    },
    /// R-NM-02: a victory record (`victory`, `sudden_death`, `exits`,
    /// `vp_per_enemy_step`, `key_hexes`, `supply_vp`) names an unknown side.
    VictoryUnknownSide {
        record: &'static str,
        side: u8,
    },
    /// R-NM-02: two threshold records of one side (the first would decide).
    DuplicateVictory {
        side: u8,
    },
    /// R-NM-02: the decisive threshold below the ordinary one (no ordinary
    /// victory could happen).
    DecisiveBelowVictory {
        side: u8,
        decisive: i32,
        victory: i32,
    },
    /// R-NM-01/02: NM is 0–100, a higher sudden-death threshold always breaks.
    SuddenDeathOver100 {
        side: u8,
        threshold: u8,
    },
    /// Two cities, objectives or key hexes in one hex (`what`).
    DuplicateMarker {
        what: &'static str,
        hex: [i32; 2],
    },
    /// R-NM-02: the date ends before the scenario starts.
    LastTurnBeforeStart {
        start_turn: u32,
        last_turn: u32,
    },
    /// R-EVT-01/02: a `turn` trigger or condition (not under `not`), or a
    /// decision's `from_turn`, after the latest last turn the scenario can
    /// reach (its `last_turn`, later by events that shift or set it): the
    /// record never fires.
    EventTurnAfterEnd {
        event: String,
        turn: u32,
        last_turn: u32,
    },
    /// R-EVT-02: a decision's window closes before it opens.
    DecisionTurns {
        id: String,
        from_turn: u32,
        until_turn: u32,
    },
    /// R-EVT-01: `set_last_turn` before the scenario's first turn.
    EventSetTurnBeforeStart {
        event: String,
        turn: u32,
        start_turn: u32,
    },
    /// R-EVT-01 `open_exits`: the side has no exit zone (R-NM-02).
    EventNoExits {
        event: String,
        side: u8,
    },
    /// R-EVT-01 `withdraw_unit`: no unit of that side carries the name (on
    /// the map at the start or arriving by an event or decision).
    EventUnknownUnit {
        event: String,
        name: String,
    },
    /// R-EVT-01 `destroy_bridge`: no bridge or ferry on that hex side.
    EventNoCrossing {
        event: String,
        a: [i32; 2],
        b: [i32; 2],
    },
    /// R-EVT-01: a ground reinforcement on terrain no ground unit can enter.
    EventHexImpassable {
        event: String,
        hex: [i32; 2],
    },
    /// R-EVT-01: `any_of` / `all_of` without conditions (never true / always
    /// true — almost certainly unfinished).
    EventEmptyGroup {
        event: String,
    },
}

/// Scenario checks beyond what `GameState::new` enforces, reported all at once.
pub fn validate(data: &GameData, setup: &ScenarioSetup) -> Vec<ScenarioIssue> {
    let mut issues = Vec::new();
    if let Err(error) = setup.validate_difficulty(data) {
        issues.push(ScenarioIssue::InvalidDifficultyOverride {
            message: error.to_string(),
        });
    }
    let off = axial_to_offset;
    for hex in setup.map.hexes() {
        if let Some(cell) = setup.map.cell(hex) {
            if data.terrain.get(&cell.terrain).is_err() {
                issues.push(ScenarioIssue::UnknownTerrain {
                    hex: off(hex),
                    terrain: cell.terrain.clone(),
                });
            }
        }
    }
    for hex in setup.control.keys() {
        let water = setup
            .map
            .cell(*hex)
            .and_then(|c| data.terrain.get(&c.terrain).ok())
            .is_some_and(|t| t.def.impassable);
        if water {
            issues.push(ScenarioIssue::ControlledWater { hex: off(*hex) });
        }
    }
    let sides: BTreeSet<SideId> = setup.sides.iter().map(|s| s.id).collect();
    let mut layers: BTreeMap<(Hex, &'static str), usize> = BTreeMap::new();
    let mut line_units: BTreeSet<SideId> = BTreeSet::new();
    let mut hqs: BTreeSet<SideId> = BTreeSet::new();
    for (i, u) in setup.units.iter().enumerate() {
        if !sides.contains(&u.side) {
            issues.push(ScenarioIssue::UnknownSide {
                unit: i,
                side: u.side.0,
            });
        }
        let Ok(class) = data.units.get(&u.class) else {
            issues.push(ScenarioIssue::UnknownClass {
                unit: i,
                class: u.class.clone(),
            });
            continue;
        };
        // R-AIR-01: aircraft sit on bases (several per base, or off the map)
        // and need no HQ; `GameState::new` checks their base.
        if class.target_class == TargetClass::Air {
            continue;
        }
        let layer = match class.target_class {
            TargetClass::Air => "air",
            TargetClass::Naval => "naval",
            _ => "ground",
        };
        *layers.entry((u.hex, layer)).or_insert(0) += 1;
        if layer == "naval" {
            continue; // GameState validates naval bases; ships need no HQ.
        }
        if class.has_tag(UnitTag::Hq) {
            hqs.insert(u.side);
        } else {
            line_units.insert(u.side);
        }
        let Some(cell) = setup.map.cell(u.hex) else {
            issues.push(ScenarioIssue::OffMap {
                unit: i,
                hex: off(u.hex),
            });
            continue;
        };
        let blocked = data
            .terrain
            .get(&cell.terrain)
            .is_ok_and(|t| t.def.impassable || (t.def.requires_pass && !cell.pass));
        if layer == "ground" && blocked {
            issues.push(ScenarioIssue::Impassable {
                unit: i,
                hex: off(u.hex),
            });
        }
    }
    for ((hex, layer), n) in layers {
        if n > 1 {
            issues.push(ScenarioIssue::LayerClash {
                hex: off(hex),
                layer,
            });
        }
    }
    for side in line_units.difference(&hqs) {
        issues.push(ScenarioIssue::NoHq { side: side.0 });
    }
    let markers = setup
        .sources
        .iter()
        .map(|s| ("source", s.hex))
        .chain(setup.cities.iter().map(|c| ("city", c.hex)))
        .chain(setup.objectives.iter().map(|o| ("objective", o.hex)))
        .chain(setup.key_hexes.iter().map(|k| ("key hex", k.hex)))
        .chain(
            setup
                .conditions
                .exits
                .iter()
                .flat_map(|z| z.hexes.iter().map(|h| ("exit", *h))),
        );
    for (what, hex) in markers {
        let Some(cell) = setup.map.cell(hex) else {
            issues.push(ScenarioIssue::MarkerOffMap {
                what,
                hex: off(hex),
            });
            continue;
        };
        let blocked = data
            .terrain
            .get(&cell.terrain)
            .is_ok_and(|t| t.def.impassable || (t.def.requires_pass && !cell.pass));
        if blocked {
            issues.push(ScenarioIssue::MarkerImpassable {
                what,
                hex: off(hex),
            });
        }
    }
    let mut boost_ids = BTreeSet::new();
    for b in &setup.tech_boosts {
        if !boost_ids.insert(b.id.as_str()) {
            issues.push(ScenarioIssue::DuplicateBoost { id: b.id.clone() });
        }
        if !sides.contains(&b.side) {
            issues.push(ScenarioIssue::BoostUnknownSide {
                boost: b.id.clone(),
                side: b.side.0,
            });
        }
    }
    if let Err(nation) = crate::game::scenario_nations(setup) {
        issues.push(ScenarioIssue::NationOnTwoSides { nation });
    }
    check_events(data, setup, &sides, &mut issues);
    validate_neutral(setup, &mut issues);
    validate_victory(setup, &sides, &mut issues);
    issues
}

/// R-NM-02: victory records — known sides, one threshold record per side,
/// decisive not below victory, sudden death within NM, the date after the
/// start, one city / objective / key hex per hex. Checked here and not only
/// when a game starts, so the editor shows them on the fly (stage 6 step 4).
fn validate_victory(
    setup: &ScenarioSetup,
    sides: &BTreeSet<SideId>,
    issues: &mut Vec<ScenarioIssue>,
) {
    let c = &setup.conditions;
    let records = setup
        .victory
        .iter()
        .map(|v| ("victory", v.side))
        .chain(c.sudden_death.keys().map(|s| ("sudden_death", *s)))
        .chain(c.exits.iter().map(|z| ("exits", z.side)))
        .chain(
            c.vp_per_enemy_step
                .keys()
                .map(|s| ("vp_per_enemy_step", *s)),
        )
        .chain(setup.key_hexes.iter().map(|k| ("key_hexes", k.side)))
        .chain(c.supply_vp.iter().map(|s| ("supply_vp", s.side)));
    let mut unknown = BTreeSet::new();
    for (record, side) in records {
        if !sides.contains(&side) && unknown.insert((record, side)) {
            issues.push(ScenarioIssue::VictoryUnknownSide {
                record,
                side: side.0,
            });
        }
    }
    let mut seen = BTreeSet::new();
    for v in &setup.victory {
        if !seen.insert(v.side) {
            issues.push(ScenarioIssue::DuplicateVictory { side: v.side.0 });
        }
        if v.decisive < v.victory {
            issues.push(ScenarioIssue::DecisiveBelowVictory {
                side: v.side.0,
                decisive: v.decisive,
                victory: v.victory,
            });
        }
    }
    for (side, threshold) in &c.sudden_death {
        if let Some(t) = threshold.filter(|t| *t > 100) {
            issues.push(ScenarioIssue::SuddenDeathOver100 {
                side: side.0,
                threshold: t,
            });
        }
    }
    if let Some(last) = setup.last_turn.filter(|t| *t < setup.start_turn) {
        issues.push(ScenarioIssue::LastTurnBeforeStart {
            start_turn: setup.start_turn,
            last_turn: last,
        });
    }
    let markers = setup
        .cities
        .iter()
        .map(|x| ("city", x.hex))
        .chain(setup.objectives.iter().map(|o| ("objective", o.hex)))
        .chain(setup.key_hexes.iter().map(|k| ("key hex", k.hex)));
    let mut placed = BTreeSet::new();
    let mut reported = BTreeSet::new();
    for (what, hex) in markers {
        if !placed.insert((what, hex)) && reported.insert((what, hex)) {
            issues.push(ScenarioIssue::DuplicateMarker {
                what,
                hex: axial_to_offset(hex),
            });
        }
    }
}

/// R-MOVE-06: nothing of the scenario inside neutral territory.
fn validate_neutral(setup: &ScenarioSetup, issues: &mut Vec<ScenarioIssue>) {
    let closed: BTreeSet<Hex> = setup
        .neutral
        .iter()
        .flat_map(|z| z.hexes.iter().copied())
        .collect();
    for h in &closed {
        if setup.map.cell(*h).is_none() {
            issues.push(ScenarioIssue::MarkerOffMap {
                what: "neutral",
                hex: axial_to_offset(*h),
            });
        }
    }
    let mut hit = |what: &'static str, hex: Hex| {
        if closed.contains(&hex) {
            issues.push(ScenarioIssue::Neutral {
                what,
                hex: axial_to_offset(hex),
            });
        }
    };
    for u in &setup.units {
        hit("unit", u.hex);
    }
    for h in setup.control.keys() {
        hit("control", *h);
    }
    for s in &setup.sources {
        hit("source", s.hex);
    }
    for c in &setup.cities {
        hit("city", c.hex);
    }
    for o in &setup.objectives {
        hit("objective", o.hex);
    }
    for k in &setup.key_hexes {
        hit("key hex", k.hex);
    }
    for h in setup.conditions.exits.iter().flat_map(|z| &z.hexes) {
        hit("exit", *h);
    }
    let effects = setup.events.iter().flat_map(|e| &e.effects);
    for effect in effects.chain(setup.war.decisions.iter().flat_map(|d| &d.effects)) {
        if let Effect::Reinforcements { units } = effect {
            for u in units {
                hit("event", u.hex);
            }
        }
    }
}

/// R-EVT-01, R-EVT-02 (stage 6 step 5): the checks of events and decisions
/// alone, without starting a game — each issue names its event or decision,
/// so the editor shows it there. Part of [`validate`].
pub fn validate_events(data: &GameData, setup: &ScenarioSetup) -> Vec<ScenarioIssue> {
    let sides: BTreeSet<SideId> = setup.sides.iter().map(|s| s.id).collect();
    let mut issues = Vec::new();
    check_events(data, setup, &sides, &mut issues);
    issues
}

/// The latest last turn the scenario can reach: `last_turn`, later by every
/// positive `shift_last_turn`, or a later `set_last_turn`; `None` — no date.
fn latest_turn(setup: &ScenarioSetup) -> Option<u32> {
    let last = setup.last_turn?;
    let effects = setup
        .events
        .iter()
        .flat_map(|e| &e.effects)
        .chain(setup.war.decisions.iter().flat_map(|d| &d.effects));
    let mut shifted = last;
    let mut set = last;
    for e in effects {
        match e {
            Effect::ShiftLastTurn { turns } if *turns > 0 => {
                shifted = shifted.saturating_add(turns.unsigned_abs())
            }
            Effect::SetLastTurn { turn } => set = set.max(*turn),
            _ => {}
        }
    }
    Some(shifted.max(set))
}

/// R-EVT-01, R-EVT-02: events and decisions — unique ids, known sides,
/// nations and classes, hexes on the map, turns within the scenario, effects
/// that name what the scenario has. Decisions are checked as events (their
/// side, their `ai.when`, `from_turn` and effects).
fn check_events(
    data: &GameData,
    setup: &ScenarioSetup,
    sides: &BTreeSet<SideId>,
    issues: &mut Vec<ScenarioIssue>,
) {
    let latest = latest_turn(setup);
    for d in &setup.war.decisions {
        if let Some(until) = d.until_turn.filter(|u| *u < d.from_turn) {
            issues.push(ScenarioIssue::DecisionTurns {
                id: d.id.clone(),
                from_turn: d.from_turn,
                until_turn: until,
            });
        }
    }
    // R-EVT-01 `withdraw_unit`: names of each side's units, at the start or arriving.
    let arriving = setup
        .events
        .iter()
        .flat_map(|e| &e.effects)
        .chain(setup.war.decisions.iter().flat_map(|d| &d.effects))
        .flat_map(|e| match e {
            Effect::Reinforcements { units } => units.as_slice(),
            _ => &[],
        });
    let named: BTreeSet<(SideId, &str)> = setup
        .units
        .iter()
        .chain(arriving)
        .filter_map(|u| u.name.as_deref().map(|n| (u.side, n)))
        .collect();
    let nations = crate::game::scenario_nations(setup).unwrap_or_default();
    for b in &setup.war.closed_borders {
        if !nations.contains_key(&b.nation) {
            issues.push(ScenarioIssue::UnknownNation {
                record: "closed_borders".into(),
                nation: b.nation.clone(),
            });
        }
        if !sides.contains(&b.side) {
            issues.push(ScenarioIssue::EventUnknownSide {
                event: "closed_borders".into(),
                side: b.side.0,
            });
        }
    }
    let as_events: Vec<ScenarioEvent> = setup
        .war
        .decisions
        .iter()
        .map(|d| ScenarioEvent {
            id: d.id.clone(),
            important: false,
            window: None,
            window_group: None,
            repeatable: false,
            phase_of: Some(d.side),
            trigger: d
                .ai_when
                .clone()
                .unwrap_or(Predicate::Turn { turn: d.from_turn }),
            // R-EVT-02: the window opens on `from_turn` (checked against the date).
            conditions: vec![Predicate::Turn { turn: d.from_turn }],
            effects: d.effects.clone(),
        })
        .collect();
    let mut ids = BTreeSet::new();
    let mut decision_ids = BTreeSet::new();
    for (decision, e) in setup
        .events
        .iter()
        .map(|e| (false, e))
        .chain(as_events.iter().map(|e| (true, e)))
    {
        let ev = || e.id.clone();
        let fresh = if decision {
            decision_ids.insert(e.id.as_str())
        } else {
            ids.insert(e.id.as_str())
        };
        if !fresh {
            issues.push(if decision {
                ScenarioIssue::DuplicateDecision { id: ev() }
            } else {
                ScenarioIssue::DuplicateEvent { id: ev() }
            });
        }
        let mut side_refs: Vec<SideId> = e.phase_of.into_iter().collect();
        let mut hexes = Vec::new();
        let mut objective_refs = Vec::new();
        let mut nation_refs: Vec<&String> = Vec::new();
        let mut nation_side_mismatch: Vec<(String, SideId)> = Vec::new();
        // Nested any_of / all_of: every leaf is checked. `turn` under `not`
        // means «before», so only turns outside `not` must be reachable.
        let mut stack: Vec<(&Predicate, bool)> = std::iter::once(&e.trigger)
            .chain(&e.conditions)
            .map(|p| (p, false))
            .collect();
        let mut late_turns = BTreeSet::new();
        let mut empty_group = false;
        while let Some((p, negated)) = stack.pop() {
            match p {
                Predicate::HexControl { hex, side } => {
                    side_refs.push(*side);
                    hexes.push(*hex);
                }
                Predicate::NmAtMost { side, .. } | Predicate::LossesAtLeast { side, .. } => {
                    side_refs.push(*side)
                }
                Predicate::UnitNear { side, hex, .. }
                | Predicate::SupplyAtHex { side, hex, .. } => {
                    side_refs.push(*side);
                    hexes.push(*hex);
                }
                Predicate::ControlChanged { hex, to_side } => {
                    side_refs.extend(*to_side);
                    hexes.push(*hex);
                    objective_refs.push(*hex);
                }
                Predicate::Turn { turn } => {
                    if !negated && latest.is_some_and(|l| *turn > l) {
                        late_turns.insert(*turn);
                    }
                }
                Predicate::NationCeasefire { nation }
                | Predicate::NationLosses { nation, .. }
                | Predicate::NationObjectivesLost { nation, .. } => nation_refs.push(nation),
                Predicate::ForceRatio { side, nation, .. } => {
                    side_refs.push(*side);
                    nation_refs.push(nation);
                }
                Predicate::AnyOf { of } | Predicate::AllOf { of } => {
                    empty_group |= of.is_empty();
                    stack.extend(of.iter().map(|q| (q, negated)));
                }
                Predicate::Not { of } => stack.push((of, !negated)),
            }
        }
        if let Some(last_turn) = latest {
            for turn in late_turns {
                issues.push(ScenarioIssue::EventTurnAfterEnd {
                    event: ev(),
                    turn,
                    last_turn,
                });
            }
        }
        if empty_group {
            issues.push(ScenarioIssue::EventEmptyGroup { event: ev() });
        }
        for effect in &e.effects {
            match effect {
                Effect::Reinforcements { units } => {
                    for u in units {
                        side_refs.push(u.side);
                        hexes.push(u.hex);
                        let Ok(class) = data.units.get(&u.class) else {
                            issues.push(ScenarioIssue::EventUnknownClass {
                                event: ev(),
                                class: u.class.clone(),
                            });
                            continue;
                        };
                        // Ground units only: aircraft name a base, ships a port.
                        let ground =
                            !matches!(class.target_class, TargetClass::Air | TargetClass::Naval);
                        let blocked = setup.map.cell(u.hex).is_some_and(|cell| {
                            data.terrain.get(&cell.terrain).is_ok_and(|t| {
                                t.def.impassable || (t.def.requires_pass && !cell.pass)
                            })
                        });
                        if ground && blocked {
                            issues.push(ScenarioIssue::EventHexImpassable {
                                event: ev(),
                                hex: axial_to_offset(u.hex),
                            });
                        }
                    }
                }
                Effect::OpenExits { side } => {
                    side_refs.push(*side);
                    if !setup.conditions.exits.iter().any(|z| z.side == *side) {
                        issues.push(ScenarioIssue::EventNoExits {
                            event: ev(),
                            side: side.0,
                        });
                    }
                }
                Effect::WithdrawUnit { side, name } => {
                    side_refs.push(*side);
                    if !named.contains(&(*side, name.as_str())) {
                        issues.push(ScenarioIssue::EventUnknownUnit {
                            event: ev(),
                            name: name.clone(),
                        });
                    }
                }
                Effect::DestroyBridge { a, b } => {
                    hexes.push(*a);
                    hexes.push(*b);
                    if !setup.map.has_crossing(*a, *b) {
                        issues.push(ScenarioIssue::EventNoCrossing {
                            event: ev(),
                            a: axial_to_offset(*a),
                            b: axial_to_offset(*b),
                        });
                    }
                }
                Effect::SetLastTurn { turn } if *turn < setup.start_turn => {
                    issues.push(ScenarioIssue::EventSetTurnBeforeStart {
                        event: ev(),
                        turn: *turn,
                        start_turn: setup.start_turn,
                    });
                }
                Effect::DistantBlockade { side, .. }
                | Effect::Mpp { side, .. }
                | Effect::Nm { side, .. } => side_refs.push(*side),
                Effect::UnitsMorale { side, nation, .. }
                | Effect::UnitsEntrenchment { side, nation, .. }
                | Effect::UnitsReadinessPenalty { side, nation, .. } => {
                    side_refs.push(*side);
                    if let Some(n) = nation {
                        nation_refs.push(n);
                        if nations.get(n).is_some_and(|s| s != side) {
                            nation_side_mismatch.push((n.clone(), *side));
                        }
                    }
                }
                Effect::ObjectiveIncomeMod { hex, .. } => {
                    hexes.push(*hex);
                    objective_refs.push(*hex);
                }
                Effect::NationCeasefire { nation } => nation_refs.push(nation),
                Effect::OpenBorder { side, nation } => {
                    side_refs.push(*side);
                    nation_refs.push(nation);
                }
                _ => {}
            }
        }
        for nation in nation_refs
            .into_iter()
            .filter(|n| !nations.contains_key(*n))
        {
            issues.push(ScenarioIssue::UnknownNation {
                record: ev(),
                nation: nation.clone(),
            });
        }
        for (nation, side) in nation_side_mismatch {
            issues.push(ScenarioIssue::EffectNationOtherSide {
                event: ev(),
                nation,
                side: side.0,
            });
        }
        for side in side_refs.into_iter().filter(|s| !sides.contains(s)) {
            issues.push(ScenarioIssue::EventUnknownSide {
                event: ev(),
                side: side.0,
            });
        }
        for hex in hexes.into_iter().filter(|h| setup.map.cell(*h).is_none()) {
            issues.push(ScenarioIssue::EventHexOffMap {
                event: ev(),
                hex: axial_to_offset(hex),
            });
        }
        for hex in objective_refs
            .into_iter()
            .filter(|h| !setup.objectives.iter().any(|o| o.hex == *h))
        {
            issues.push(ScenarioIssue::EventHexNotObjective {
                event: ev(),
                hex: axial_to_offset(hex),
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offset_axial_round_trip_and_adjacency() {
        for col in 0..6 {
            for row in 0..6 {
                assert_eq!(axial_to_offset(offset_to_axial([col, row])), [col, row]);
                // Same row, next column, and same column, next row, are neighbours.
                assert!(offset_to_axial([col, row]).is_adjacent(offset_to_axial([col + 1, row])));
                assert!(offset_to_axial([col, row]).is_adjacent(offset_to_axial([col, row + 1])));
            }
        }
    }

    const MAP: &str = r#"{"width": 2, "height": 1, "legend": {"p": {"terrain": "plain"}},
        "terrain": ["pp"], "control_legend": {}, "control": [".."]LABELS}"#;

    #[test]
    fn r_ui_02_map_labels_parse_and_stay_on_the_map() {
        let ok = MAP.replace(
            "LABELS",
            r#", "labels": [{"key": "label.x.sea", "pos": [1.5, -0.25], "rotation": -12, "size": "sea"}]"#,
        );
        let labels = map_labels(&ok).unwrap();
        assert_eq!(labels.len(), 1);
        assert_eq!(labels[0].size, LabelSize::Sea);
        assert_eq!(labels[0].rotation, -12.0);
        assert!(load_map(&ok).is_ok());
        assert!(map_labels(&MAP.replace("LABELS", "")).unwrap().is_empty());
        for bad in [
            r#", "labels": [{"key": "label.x", "pos": [2.0, 0], "size": "small"}]"#,
            r#", "labels": [{"key": "place.x", "pos": [0, 0], "size": "small"}]"#,
            r#", "labels": [{"key": "label.x", "pos": [0, 0], "size": "huge"}]"#,
            r#", "labels": [{"key": "label.x", "pos": [0, 0], "size": "small", "color": 1}]"#,
        ] {
            assert!(load_map(&MAP.replace("LABELS", bad)).is_err(), "{bad}");
        }
    }
}
