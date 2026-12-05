//! `data/mapgen.json`: classification parameters (R-UI-01).

use std::collections::BTreeMap;

use serde::Deserialize;

/// First matching rule wins: relief ≥ `min_relief_m` OR slope ≥ `min_slope_deg`.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReliefRule {
    pub terrain: String,
    pub min_relief_m: f64,
    pub min_slope_deg: f64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HillshadeConfig {
    pub px_per_km: f64,
    /// Light from (degrees clockwise from north); 315 = north-west (R-UI-06).
    pub azimuth_deg: f64,
    pub altitude_deg: f64,
    pub z_factor: f64,
}

/// An OSM area kind: any of `tags` (key, value) makes a way or multipolygon count.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AreaRule {
    pub terrain: String,
    pub tags: Vec<(String, String)>,
    /// Share of the hex's samples inside such areas for the hex to take this terrain.
    pub min_share: f64,
}

/// Water inside this box is ignored (Lake Hula, drained before 1967).
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WaterExclude {
    pub name: String,
    /// West, south, east, north.
    pub bbox: [f64; 4],
}

/// Water of a past year drawn by hand (R-UI-01): the Dead Sea at its 1967
/// level, whose southern basin is evaporation ponds and dry land today.
/// Added after `water_exclude`, so a box there can drop today's outline.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WaterAdd {
    pub name: String,
    /// Closed ring of [lon, lat] points (the last point may repeat the first).
    pub ring: Vec<[f64; 2]>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OsmConfig {
    /// R-ACAD-03: visual railway kinds; never gameplay roads. Empty preserves existing maps.
    #[serde(default)]
    pub railways: Vec<String>,
    /// Extra degrees around the bbox when reading OSM.
    pub margin_deg: f64,
    /// `highway` values drawn as roads.
    pub roads: Vec<String>,
    /// Added with `--secondary-roads`.
    pub secondary_roads: Vec<String>,
    /// `waterway` values drawn as canals/major rivers on hex sides.
    pub rivers: Vec<String>,
    /// Set by the opt-in terrain layers when reading the extract.
    #[serde(skip)]
    pub major_river_width_m: Option<f64>,
    pub river_min_length_km: f64,
    /// How strongly a river's hex-side path sticks to the OSM line.
    pub river_line_weight: f64,
    /// Checked in order before the relief rules; the first reaching its share wins.
    pub areas: Vec<AreaRule>,
    /// `place` values read and listed in `geo.places` for the editor.
    pub places: Vec<String>,
    /// Places of these kinds always make their hex a city.
    pub city_kinds: Vec<String>,
    /// Other listed places make a city only with at least this population
    /// (OSM populations are present-day: historical cities are fixed in the editor).
    pub city_min_population: u64,
    pub water_exclude: Vec<WaterExclude>,
    #[serde(default)]
    pub water_add: Vec<WaterAdd>,
    /// If not empty, a `waterway=canal` way is kept only when its name (any
    /// language) contains one of these (the Suez Canal, not irrigation canals).
    #[serde(default)]
    pub canal_names: Vec<String>,
}

/// Sea from the DEM: extracts carry coastlines, not sea polygons.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SeaConfig {
    pub terrain: String,
    /// Samples at or below this elevation (or without data) count as sea.
    pub max_elevation_m: f64,
    /// Optional floor: samples below it are land, not sea (the Jordan valley
    /// and the Dead Sea lie below sea level; the sea in the DEM is at 0 m).
    #[serde(default)]
    pub min_elevation_m: Option<f64>,
    /// Share of such samples that makes the hex sea.
    pub min_share: f64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    #[serde(default, rename = "_comment")]
    _comment: Option<String>,
    pub earth_radius_km: f64,
    /// Samples per hex: a square lattice of n × n points, those inside the hexagon kept.
    pub samples_per_hex_side: u32,
    /// Finite-difference step for slopes.
    pub slope_step_m: f64,
    pub relief_rules: Vec<ReliefRule>,
    #[serde(default)]
    pub highland: Option<HighlandRule>,
    #[serde(default)]
    pub terrain_layers: Option<TerrainLayers>,
    pub default_terrain: String,
    /// Terrain id → one character in map.json rows.
    pub legend: BTreeMap<String, char>,
    /// Character for a mountain hex with a pass.
    pub pass_char: char,
    pub osm: OsmConfig,
    /// Optional: sea by elevation, checked before the OSM areas.
    #[serde(default)]
    pub sea: Option<SeaConfig>,
    /// A road over a canal or river side makes a bridge (false: crossings
    /// stay open, e.g. the Suez Canal in 1967 had ferries only).
    #[serde(default = "yes")]
    pub auto_bridges: bool,
    pub hillshade: HillshadeConfig,
    pub bake: BakeConfig,
}

/// R-UI-01: optional classification of additional terrain and edge layers.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TerrainLayers {
    pub high_mountains_min_elevation_m: f64,
    pub high_mountains_min_relief_m: f64,
    pub high_mountains_min_slope_deg: f64,
    pub high_mountains_pass_char: char,
    pub plateau_min_elevation_m: f64,
    pub plateau_max_relief_m: f64,
    pub plateau_max_slope_deg: f64,
    pub depression_max_elevation_m: f64,
    pub jungle_max_abs_latitude_deg: f64,
    pub woodland_min_share: f64,
    pub scrub_min_share: f64,
    pub major_river_min_width_m: f64,
    pub stream_min_length_km: f64,
}

impl TerrainLayers {
    pub fn osm_config(&self, base: &OsmConfig) -> OsmConfig {
        let mut osm = base.clone();
        osm.major_river_width_m = Some(self.major_river_min_width_m);
        osm.railways.push("rail".into());
        for kind in ["stream", "river", "canal", "wadi"] {
            osm.rivers.push(kind.into());
        }
        osm.areas
            .retain(|rule| rule.terrain != "forest" && rule.terrain != "scrub");
        osm.areas.extend([
            AreaRule {
                terrain: "forest".into(),
                tags: [("natural", "wood"), ("landuse", "forest")]
                    .map(|(k, v)| (k.into(), v.into()))
                    .to_vec(),
                min_share: self.woodland_min_share,
            },
            AreaRule {
                terrain: "scrub".into(),
                tags: [("natural", "scrub"), ("landuse", "scrub")]
                    .map(|(k, v)| (k.into(), v.into()))
                    .to_vec(),
                min_share: self.scrub_min_share,
            },
        ]);
        osm
    }
}

/// R-ACAD-03: absolute elevation overrides OSM land cover in high mountains.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HighlandRule {
    pub min_elevation_m: f64,
    pub terrain: String,
}

/// `mapgen bake`: the painted map under the hexes (R-UI-01, R-UI-02).
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BakeConfig {
    /// Resolution of the finest zoom level.
    pub px_per_km: f64,
    pub tile_px: u32,
    /// Size of one terrain texture pixel on the ground.
    pub texture_km_per_px: f64,
    /// Width of the soft border between terrain types, in hexes (distance between centres).
    pub blend_blur_hex: f64,
    /// Optional painted tint per terrain id.
    #[serde(default)]
    pub terrain_tints: BTreeMap<String, TerrainTint>,
    /// Authored rails and natural waterways from map.json.
    #[serde(default)]
    pub map_edges: Option<MapEdgeStyles>,
    /// No trees closer to a river line than this share of a hex (distance
    /// between centres), so the channel shows through forest.
    pub river_clear_hex: f64,
    /// Multiply strength of the relief shading (0 = none).
    pub shade_strength: f64,
    /// Hypsometric tint, stops by elevation.
    pub tint: Vec<TintStop>,
    pub water: WaterStyle,
    pub vegetation: Vec<VegetationRule>,
    /// `highway` classes drawn, thinnest first.
    pub roads: Vec<RoadStyle>,
    /// Classes of the historical road layer (`mapgen roads`), thinnest first.
    pub historical_roads: Vec<RoadStyle>,
    pub road_color: String,
    pub road_edge_color: String,
    pub road_edge_km: f64,
    pub city: CityStyle,
    /// Seed for the scatter of trees.
    pub seed: u64,
    /// Known differences between the rule roads and the drawing (designer
    /// 2026-12-05): the fallback does not paint them, `road-audit` and
    /// `sim check-data` do not count them.
    #[serde(default)]
    pub road_exceptions: Vec<RoadException>,
}

/// R-UI-01: one known exception — a side of the map `scenario` where the
/// rules and the drawing knowingly differ.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RoadException {
    /// Scenario folder name the side belongs to.
    pub scenario: String,
    /// Offset hexes `[[col, row], [col, row]]`.
    pub side: [[i32; 2]; 2],
    /// `road` / `track` — a rule side drawn on a neighbouring side;
    /// `unruled` — a drawn line over a side without a rule road.
    pub kind: ExceptionKind,
    pub note: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ExceptionKind {
    Road,
    Track,
    Unruled,
}

impl BakeConfig {
    /// Exceptions of one map, sides in canonical (sorted) order.
    pub fn exceptions_for(&self, scenario: &str, kind: ExceptionKind) -> Vec<[[i32; 2]; 2]> {
        self.road_exceptions
            .iter()
            .filter(|e| e.scenario == scenario && e.kind == kind)
            .map(|e| {
                let mut side = e.side;
                side.sort_unstable();
                side
            })
            .collect()
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TerrainTint {
    pub color: String,
    pub alpha: f32,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MapEdgeStyles {
    pub stream: RoadStyle,
    pub river: RoadStyle,
    pub major: RoadStyle,
    pub rail: RoadStyle,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TintStop {
    pub elevation_m: f64,
    pub color: String,
    pub alpha: f64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WaterStyle {
    pub color: String,
    pub edge_color: String,
    pub edge_km: f64,
    /// Smaller lakes and ponds are left out (mostly later reservoirs).
    pub min_lake_km2: f64,
    /// `waterway` class → line width, km.
    pub river_km: BTreeMap<String, f64>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VegetationRule {
    /// R-ACAD-03: optional tree line; clips ground tint and crowns as well as trunks.
    #[serde(default)]
    pub max_elevation_m: Option<f64>,
    pub kind: String,
    pub tags: Vec<(String, String)>,
    /// Ground tint under the trees.
    pub ground_color: String,
    pub ground_alpha: f64,
    /// Distance between trees and how far each is moved from its cell (0..1).
    pub spacing_km: f64,
    pub jitter: f64,
    pub crown_km: f64,
    pub crown_color: String,
    pub highlight_color: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RoadStyle {
    pub kind: String,
    pub width_km: f64,
    /// Own colour (else `road_color`) and dashes (dirt roads).
    #[serde(default)]
    pub color: Option<String>,
    #[serde(default)]
    pub dash_km: Option<f64>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CityStyle {
    pub size_km: f64,
    pub roof_color: String,
    pub edge_color: String,
}

impl Config {
    pub fn from_json(json: &str) -> Result<Self, String> {
        let c: Config = serde_json::from_str(json).map_err(|e| format!("mapgen.json: {e}"))?;
        let mut seen = std::collections::BTreeSet::new();
        for (t, ch) in &c.legend {
            if !seen.insert(*ch) || *ch == c.pass_char {
                return Err(format!(
                    "mapgen.json: legend character '{ch}' for `{t}` is not unique"
                ));
            }
        }
        for t in c
            .relief_rules
            .iter()
            .map(|r| &r.terrain)
            .chain(c.highland.iter().map(|r| &r.terrain))
            .chain([&c.default_terrain])
        {
            if !c.legend.contains_key(t) {
                return Err(format!(
                    "mapgen.json: terrain `{t}` has no legend character"
                ));
            }
        }
        if let Some(layers) = &c.terrain_layers {
            for id in [
                "wadi",
                "plateau",
                "high_mountains",
                "jungle",
                "scrub",
                "depression",
                "forest",
            ] {
                if !c.legend.contains_key(id) {
                    return Err(format!(
                        "mapgen.json: terrain {id} needs a legend character"
                    ));
                }
            }
            if layers.high_mountains_pass_char == c.pass_char
                || seen.contains(&layers.high_mountains_pass_char)
            {
                return Err("mapgen.json: high mountain pass character must be unique".into());
            }
            if !(0.0..=90.0).contains(&layers.jungle_max_abs_latitude_deg)
                || !(0.0..=1.0).contains(&layers.woodland_min_share)
                || !(0.0..=1.0).contains(&layers.scrub_min_share)
                || layers.stream_min_length_km <= 0.0
                || layers.major_river_min_width_m <= 0.0
                || layers.depression_max_elevation_m >= 0.0
            {
                return Err("mapgen.json: invalid terrain_layers threshold".into());
            }
        }
        if c.samples_per_hex_side < 2 {
            return Err("mapgen.json: samples_per_hex_side must be ≥ 2".into());
        }
        Ok(c)
    }
}

fn yes() -> bool {
    true
}
