//! `mapgen tactical` (T-SCALE-01, T-TECH-01): the tactical map of a battle
//! from the same DEM and OSM as the strategic map, one size finer — the
//! tactical hex is the strategic hex / `divisor` (10) — cut out 10 × 14
//! around the battle hex. Output: a tactical map file (terrain, height levels
//! 0–3 for lines of sight, mean elevation, OSM places) read by
//! `crates/tactical` (`map::TacMapFile`).
//!
//! Orientation: the map's "up" points along `bearing_deg` (clockwise from
//! north; 0 — north up). The attacker enters from the bottom edge, so for a
//! battle the bearing is the direction of the attack. The anchor (the battle
//! hex's centre, or `--center`) lies in the middle of the top (defender's)
//! half.

use std::collections::BTreeMap;

use serde::Deserialize;

use crate::config::OsmConfig;
use crate::dem::Elevation;
use crate::features::AreaKm;
use crate::geo::{BBox, Km, Projection};
use crate::osm::OsmData;

const SQRT3: f64 = 1.732_050_807_568_877_2;

/// `data/mapgen-tactical.json`.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TacConfig {
    #[serde(default, rename = "_comment")]
    _comment: Option<String>,
    pub earth_radius_km: f64,
    /// Tactical hex = strategic hex / divisor (T-SCALE-01: 10).
    pub divisor: f64,
    pub cols: u32,
    pub rows: u32,
    pub samples_per_hex_side: u32,
    /// Height levels: one level per this many metres above the cut-out's
    /// lowest hex, at most `max_level`.
    pub level_step_m: f64,
    pub max_level: u8,
    /// A hex is a hill (T-TERR-01) when its slope or its rise above the
    /// mean of its neighbours reaches these.
    pub hill_min_slope_deg: f64,
    pub hill_min_rise_m: f64,
    /// A wadi: at least this far below the mean of its neighbours.
    pub wadi_min_drop_m: f64,
    pub default_terrain: String,
    /// Tactical terrain id → one character in the rows.
    pub legend: BTreeMap<String, char>,
    /// OSM reading (same structure as the strategic config's `osm`); its
    /// `areas` (→ tactical terrain) are checked in order before the relief.
    pub osm: OsmConfig,
}

impl TacConfig {
    pub fn from_json(json: &str) -> Result<Self, String> {
        let c: TacConfig =
            serde_json::from_str(json).map_err(|e| format!("mapgen-tactical.json: {e}"))?;
        let mut needed: Vec<&str> = c.osm.areas.iter().map(|a| a.terrain.as_str()).collect();
        needed.extend([c.default_terrain.as_str(), "hill", "wadi"]);
        for t in needed {
            if !c.legend.contains_key(t) {
                return Err(format!("mapgen-tactical.json: no legend for `{t}`"));
            }
        }
        Ok(c)
    }
}

/// Where the cut-out lies: the anchor (lon, lat), the map's up direction and
/// the tactical hex size.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Frame {
    pub anchor: (f64, f64),
    pub bearing_deg: f64,
    pub hex_km: f64,
}

/// Centre of tactical hex [col, row] in screen km (x right, y down) from the
/// map's top-left corner; flat-top, odd columns shifted down (the core's
/// odd-q offset).
fn screen_center(r: f64, col: u32, row: u32) -> (f64, f64) {
    let h = SQRT3 * r;
    let shift = if col % 2 == 1 { h / 2.0 } else { 0.0 };
    (
        r + 1.5 * r * f64::from(col),
        h / 2.0 + h * f64::from(row) + shift,
    )
}

/// The cut-out: screen km ↔ geographic km of a projection centred on the
/// anchor.
pub struct Cutout {
    pub proj: Projection,
    origin: Km,
    /// Screen point of the anchor.
    anchor_screen: (f64, f64),
    cos: f64,
    sin: f64,
    pub radius_km: f64,
}

impl Cutout {
    pub fn new(frame: Frame, cfg: &TacConfig) -> Self {
        let (lon, lat) = frame.anchor;
        let d = 0.5;
        let proj = Projection::new(
            BBox {
                west: lon - d,
                south: lat - d,
                east: lon + d,
                north: lat + d,
            },
            cfg.earth_radius_km,
        );
        let r = frame.hex_km / SQRT3;
        // The anchor: middle of the top half.
        let (mut sx, mut sy, mut n) = (0.0, 0.0, 0.0);
        for row in 0..cfg.rows / 2 {
            for col in 0..cfg.cols {
                let (x, y) = screen_center(r, col, row);
                sx += x;
                sy += y;
                n += 1.0;
            }
        }
        let t = frame.bearing_deg.to_radians();
        Self {
            proj,
            origin: proj.to_km(lon, lat),
            anchor_screen: (sx / n, sy / n),
            cos: t.cos(),
            sin: t.sin(),
            radius_km: r,
        }
    }

    /// Screen km → geographic km (x east, y south). Screen up = the bearing.
    fn to_geo(&self, x: f64, y: f64) -> Km {
        let (dx, dy) = (x - self.anchor_screen.0, y - self.anchor_screen.1);
        Km {
            x: self.origin.x + dx * self.cos - dy * self.sin,
            y: self.origin.y + dx * self.sin + dy * self.cos,
        }
    }

    /// Geographic km → screen km.
    fn to_screen(&self, p: Km) -> (f64, f64) {
        let (gx, gy) = (p.x - self.origin.x, p.y - self.origin.y);
        (
            self.anchor_screen.0 + gx * self.cos + gy * self.sin,
            self.anchor_screen.1 - gx * self.sin + gy * self.cos,
        )
    }

    pub fn center_lonlat(&self, col: u32, row: u32) -> (f64, f64) {
        let (x, y) = screen_center(self.radius_km, col, row);
        self.proj.to_lonlat(self.to_geo(x, y))
    }

    /// Lattice samples inside the hexagon, as geographic km.
    fn samples(&self, col: u32, row: u32, n: u32) -> Vec<Km> {
        let (cx, cy) = screen_center(self.radius_km, col, row);
        let r = self.radius_km;
        let h = SQRT3 * r / 2.0;
        let mut out = Vec::new();
        for i in 0..n {
            for j in 0..n {
                let fx = f64::from(i) / f64::from(n - 1) * 2.0 - 1.0;
                let fy = f64::from(j) / f64::from(n - 1) * 2.0 - 1.0;
                let (dx, dy) = (fx * r, fy * h);
                if dy.abs() <= h && SQRT3 * dx.abs() + dy.abs() <= SQRT3 * r {
                    out.push(self.to_geo(cx + dx, cy + dy));
                }
            }
        }
        out
    }

    /// The cell under a geographic point, if on the map.
    fn cell_at(&self, p: Km, cols: u32, rows: u32) -> Option<(u32, u32)> {
        let (x, y) = self.to_screen(p);
        let mut best: Option<((u32, u32), f64)> = None;
        for row in 0..rows {
            for col in 0..cols {
                let (cx, cy) = screen_center(self.radius_km, col, row);
                let d = (cx - x).hypot(cy - y);
                if best.is_none_or(|b| d < b.1) {
                    best = Some(((col, row), d));
                }
            }
        }
        best.filter(|b| b.1 <= self.radius_km).map(|b| b.0)
    }

    /// A bbox (degrees) around the cut-out, for reading OSM.
    pub fn bbox(&self, cfg: &TacConfig, margin_deg: f64) -> BBox {
        let mut b = BBox {
            west: f64::INFINITY,
            south: f64::INFINITY,
            east: f64::NEG_INFINITY,
            north: f64::NEG_INFINITY,
        };
        for row in [0, cfg.rows - 1] {
            for col in [0, cfg.cols - 1] {
                let (lon, lat) = self.center_lonlat(col, row);
                b.west = b.west.min(lon);
                b.east = b.east.max(lon);
                b.south = b.south.min(lat);
                b.north = b.north.max(lat);
            }
        }
        b.west -= margin_deg;
        b.east += margin_deg;
        b.south -= margin_deg;
        b.north += margin_deg;
        b
    }
}

/// Pairs of opposite neighbours both on the map: their mean is the hex's
/// expected elevation on an even slope, so the rise and drop below do not
/// mistake a ramp (or the map's edge) for a hill or a wadi.
fn opposite_pairs(col: u32, row: u32, cols: u32, rows: u32) -> Vec<[(u32, u32); 2]> {
    let h = ceasefire_core::scenario::offset_to_axial([col as i32, row as i32]);
    let n = h.neighbors();
    let on = |x: ceasefire_core::hex::Hex| {
        let [c, r] = ceasefire_core::scenario::axial_to_offset(x);
        (c >= 0 && r >= 0 && (c as u32) < cols && (r as u32) < rows).then_some((c as u32, r as u32))
    };
    (0..3)
        .filter_map(|i| Some([on(n[i])?, on(n[i + 3])?]))
        .collect()
}

/// Slope (degrees) at a point from central differences `step_m` apart.
fn slope_at(dem: &dyn Elevation, proj: &Projection, p: Km, step_m: f64) -> Option<f64> {
    let s = step_m / 1000.0;
    let z = |dx: f64, dy: f64| {
        let (lon, lat) = proj.to_lonlat(Km {
            x: p.x + dx,
            y: p.y + dy,
        });
        dem.elevation(lon, lat)
    };
    let dzdx = (z(s, 0.0)? - z(-s, 0.0)?) / (2.0 * step_m);
    let dzdy = (z(0.0, s)? - z(0.0, -s)?) / (2.0 * step_m);
    Some(dzdx.hypot(dzdy).atan().to_degrees())
}

/// The tactical map as JSON. `osm` may be empty (relief only).
pub fn generate(
    dem: &dyn Elevation,
    osm: &OsmData,
    frame: Frame,
    cfg: &TacConfig,
    sources: &[String],
) -> Result<serde_json::Value, String> {
    let cut = Cutout::new(frame, cfg);
    let (cols, rows) = (cfg.cols, cfg.rows);
    let areas: Vec<AreaKm> = osm
        .areas
        .iter()
        .map(|a| AreaKm::new(a, &cut.proj))
        .collect();
    let step_m = frame.hex_km * 1000.0 / 4.0;
    let mut mean = vec![vec![0.0f64; cols as usize]; rows as usize];
    let mut slope = vec![vec![0.0f64; cols as usize]; rows as usize];
    let mut by_area: Vec<Vec<Option<String>>> = vec![vec![None; cols as usize]; rows as usize];
    for row in 0..rows {
        for col in 0..cols {
            let samples = cut.samples(col, row, cfg.samples_per_hex_side);
            let (mut sum, mut n, mut ssum, mut sn) = (0.0, 0usize, 0.0, 0usize);
            let mut hits: BTreeMap<&str, usize> = BTreeMap::new();
            for p in &samples {
                let (lon, lat) = cut.proj.to_lonlat(*p);
                if let Some(z) = dem.elevation(lon, lat) {
                    sum += z;
                    n += 1;
                }
                if let Some(s) = slope_at(dem, &cut.proj, *p, step_m) {
                    ssum += s;
                    sn += 1;
                }
                for a in &areas {
                    if a.contains(*p) {
                        *hits.entry(a.terrain.as_str()).or_insert(0) += 1;
                    }
                }
            }
            if n == 0 {
                return Err(format!(
                    "no elevation data under tactical hex [{col}, {row}] (lon/lat {:?})",
                    cut.center_lonlat(col, row)
                ));
            }
            mean[row as usize][col as usize] = sum / n as f64;
            slope[row as usize][col as usize] = if sn > 0 { ssum / sn as f64 } else { 0.0 };
            let total = samples.len().max(1) as f64;
            by_area[row as usize][col as usize] = cfg
                .osm
                .areas
                .iter()
                .find(|rule| {
                    hits.get(rule.terrain.as_str())
                        .is_some_and(|k| *k as f64 / total >= rule.min_share)
                })
                .map(|rule| rule.terrain.clone());
        }
    }
    let lowest = mean.iter().flatten().copied().fold(f64::INFINITY, f64::min);
    let mut terrain_rows = Vec::new();
    let mut level_rows = Vec::new();
    let mut elevation_rows = Vec::new();
    for row in 0..rows {
        let (mut t, mut l, mut e) = (String::new(), String::new(), Vec::new());
        for col in 0..cols {
            let z = mean[row as usize][col as usize];
            let pairs = opposite_pairs(col, row, cols, rows);
            let around = if pairs.is_empty() {
                z
            } else {
                pairs
                    .iter()
                    .flatten()
                    .map(|(c, r)| mean[*r as usize][*c as usize])
                    .sum::<f64>()
                    / (2 * pairs.len()) as f64
            };
            let terrain = by_area[row as usize][col as usize]
                .clone()
                .unwrap_or_else(|| {
                    if slope[row as usize][col as usize] >= cfg.hill_min_slope_deg
                        || z - around >= cfg.hill_min_rise_m
                    {
                        "hill".to_owned()
                    } else if around - z >= cfg.wadi_min_drop_m {
                        "wadi".to_owned()
                    } else {
                        cfg.default_terrain.clone()
                    }
                });
            t.push(cfg.legend[&terrain]);
            let level =
                (((z - lowest) / cfg.level_step_m).floor().max(0.0) as u8).min(cfg.max_level);
            l.push(char::from(b'0' + level));
            e.push(z.round() as i64);
        }
        terrain_rows.push(t);
        level_rows.push(l);
        elevation_rows.push(e);
    }
    let mut places: Vec<serde_json::Value> = osm
        .places
        .iter()
        .filter_map(|p| {
            let (c, r) = cut.cell_at(cut.proj.to_km(p.at.0, p.at.1), cols, rows)?;
            Some(serde_json::json!({"name": p.name, "kind": p.kind, "cell": [c, r]}))
        })
        .collect();
    places.sort_by_key(|p| p.to_string());
    let corners: Vec<[f64; 2]> = [(0, 0), (cols - 1, 0), (cols - 1, rows - 1), (0, rows - 1)]
        .iter()
        .map(|(c, r)| {
            let (lon, lat) = cut.center_lonlat(*c, *r);
            [round6(lon), round6(lat)]
        })
        .collect();
    let legend: BTreeMap<String, String> = cfg
        .legend
        .iter()
        .map(|(k, v)| (v.to_string(), k.clone()))
        .collect();
    Ok(serde_json::json!({
        "_comment": "Tactical map (T-SCALE-01), generated by `mapgen tactical` from Copernicus DEM GLO-30 and OpenStreetMap (see LICENSE-DATA.md). Rows top to bottom, odd-q offset; `levels` — height levels 0–3 for lines of sight; `elevation_m` — mean elevation of the hex; the map's up points along `bearing_deg`.",
        "cols": cols,
        "rows": rows,
        "hex_m": (frame.hex_km * 1000.0).round(),
        "bearing_deg": frame.bearing_deg,
        "anchor": [round6(frame.anchor.0), round6(frame.anchor.1)],
        "corner_centres": corners,
        "legend": legend,
        "terrain": terrain_rows,
        "levels": level_rows,
        "elevation_m": elevation_rows,
        "places": places,
        "sources": sources,
    }))
}

fn round6(x: f64) -> f64 {
    (x * 1e6).round() / 1e6
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg() -> TacConfig {
        TacConfig::from_json(crate::repo_data::data_str("mapgen-tactical.json")).unwrap()
    }

    /// A ramp rising to the east (100 m per km) with a 60 m knoll.
    struct Ramp {
        knoll: (f64, f64),
    }
    impl Elevation for Ramp {
        fn elevation(&self, lon: f64, lat: f64) -> Option<f64> {
            let base = (lon - 35.60) * 93.0 * 100.0;
            let d = ((lon - self.knoll.0) * 93.0).hypot((lat - self.knoll.1) * 111.0);
            Some(base + if d < 0.6 { 80.0 } else { 0.0 })
        }
    }

    fn frame(bearing: f64) -> Frame {
        Frame {
            anchor: (35.69, 33.22),
            bearing_deg: bearing,
            hex_km: 0.5,
        }
    }

    #[test]
    fn t_scale_01_cutout_size_orientation_and_levels() {
        let c = cfg();
        let dem = Ramp {
            knoll: (35.69, 33.22),
        };
        let m = generate(&dem, &OsmData::default(), frame(90.0), &c, &[]).unwrap();
        let rows: Vec<&str> = m["levels"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r.as_str().unwrap())
            .collect();
        assert_eq!((rows.len(), rows[0].len()), (14, 10));
        // Up = east: the ramp rises toward the top.
        let lvl = |col: usize, row: usize| rows[row].as_bytes()[col] - b'0';
        assert!(lvl(5, 0) > lvl(5, 13), "{rows:?}");
        assert!(rows.iter().flat_map(|r| r.bytes()).all(|b| b <= b'3'));
        // The knoll is a hill near the middle of the top half.
        let terrain: Vec<&str> = m["terrain"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r.as_str().unwrap())
            .collect();
        let hill = c.legend["hill"];
        let hills: Vec<(usize, usize)> = (0..14)
            .flat_map(|r| (0..10).map(move |col| (col, r)))
            .filter(|(col, r)| terrain[*r].chars().nth(*col) == Some(hill))
            .collect();
        assert!(
            hills
                .iter()
                .any(|(col, r)| (3..=6).contains(col) && (2..=5).contains(r)),
            "{terrain:?}"
        );
        // North up: the ramp rises to the right instead.
        let n = generate(&dem, &OsmData::default(), frame(0.0), &c, &[]).unwrap();
        let rows_n: Vec<&str> = n["levels"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r.as_str().unwrap())
            .collect();
        assert!(
            rows_n[7].as_bytes()[9] > rows_n[7].as_bytes()[0],
            "{rows_n:?}"
        );
    }

    #[test]
    fn deterministic_and_anchor_in_the_top_half() {
        let c = cfg();
        let dem = Ramp {
            knoll: (35.69, 33.22),
        };
        let a = generate(&dem, &OsmData::default(), frame(90.0), &c, &[]).unwrap();
        let b = generate(&dem, &OsmData::default(), frame(90.0), &c, &[]).unwrap();
        assert_eq!(a.to_string(), b.to_string());
        let cut = Cutout::new(frame(90.0), &c);
        let p = cut.proj.to_km(35.69, 33.22);
        let (col, row) = cut.cell_at(p, 10, 14).unwrap();
        assert!(
            (4..=5).contains(&col) && (3..=4).contains(&row),
            "{col} {row}"
        );
        // 0.5 km hexes: neighbouring centres 0.5 km apart.
        let (a0, b0) = (cut.center_lonlat(4, 3), cut.center_lonlat(4, 4));
        let d = ((a0.0 - b0.0) * 93.2).hypot((a0.1 - b0.1) * 111.2);
        assert!((d - 0.5).abs() < 0.01, "{d}");
    }
}
