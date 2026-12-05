//! Per-hex relief statistics from the DEM and terrain by relief (R-UI-01).

use std::ops::RangeInclusive;

use crate::config::Config;
use crate::dem::Elevation;
use crate::geo::{Grid, Km, Projection};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ReliefStats {
    pub mean_m: f64,
    pub relief_m: f64,
    pub slope_deg: f64,
    pub samples: usize,
}

/// Slope (degrees) at a point from central differences `step` metres apart.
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

/// `None` if no sample of the hex has elevation data.
pub fn hex_stats(
    dem: &dyn Elevation,
    proj: &Projection,
    grid: &Grid,
    col: u32,
    row: u32,
    cfg: &Config,
) -> Option<ReliefStats> {
    let (mut sum, mut min, mut max, mut n) = (0.0, f64::INFINITY, f64::NEG_INFINITY, 0usize);
    let (mut slope_sum, mut slope_n) = (0.0, 0usize);
    for p in grid.samples(col, row, cfg.samples_per_hex_side) {
        let (lon, lat) = proj.to_lonlat(p);
        if let Some(z) = dem.elevation(lon, lat) {
            sum += z;
            min = min.min(z);
            max = max.max(z);
            n += 1;
        }
        if let Some(s) = slope_at(dem, proj, p, cfg.slope_step_m) {
            slope_sum += s;
            slope_n += 1;
        }
    }
    (n > 0).then(|| ReliefStats {
        mean_m: sum / n as f64,
        relief_m: max - min,
        slope_deg: if slope_n > 0 {
            slope_sum / slope_n as f64
        } else {
            0.0
        },
        samples: n,
    })
}

/// Share of the hex's samples with elevation in `band` (min ..= max; an
/// open floor is `f64::NEG_INFINITY`), or without elevation data.
pub fn low_share(
    dem: &dyn Elevation,
    proj: &Projection,
    grid: &Grid,
    col: u32,
    row: u32,
    samples: u32,
    band: RangeInclusive<f64>,
) -> f64 {
    let (mut low, mut n) = (0usize, 0usize);
    for p in grid.samples(col, row, samples) {
        let (lon, lat) = proj.to_lonlat(p);
        n += 1;
        if dem.elevation(lon, lat).is_none_or(|z| band.contains(&z)) {
            low += 1;
        }
    }
    if n == 0 {
        0.0
    } else {
        low as f64 / n as f64
    }
}

/// First rule whose relief or slope threshold is reached; else the default.
pub fn classify(stats: Option<ReliefStats>, cfg: &Config) -> String {
    let Some(s) = stats else {
        return cfg.default_terrain.clone();
    };
    cfg.relief_rules
        .iter()
        .find(|r| s.relief_m >= r.min_relief_m || s.slope_deg >= r.min_slope_deg)
        .map_or_else(|| cfg.default_terrain.clone(), |r| r.terrain.clone())
}

/// R-UI-01: absolute elevation and slope overrides for the opt-in layer.
pub fn layered_terrain(
    s: ReliefStats,
    layers: &crate::config::TerrainLayers,
    wadi: bool,
) -> Option<&'static str> {
    if s.mean_m >= layers.high_mountains_min_elevation_m
        && (s.relief_m >= layers.high_mountains_min_relief_m
            || s.slope_deg >= layers.high_mountains_min_slope_deg)
    {
        Some("high_mountains")
    } else if s.mean_m <= layers.depression_max_elevation_m {
        Some("depression")
    } else if wadi {
        Some("wadi")
    } else if s.mean_m >= layers.plateau_min_elevation_m
        && s.relief_m <= layers.plateau_max_relief_m
        && s.slope_deg <= layers.plateau_max_slope_deg
    {
        Some("plateau")
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geo::BBox;

    /// Sea at 0 m west of 35.0° E, a rift at −400 m east of it.
    struct SeaAndRift;
    impl Elevation for SeaAndRift {
        fn elevation(&self, lon: f64, _lat: f64) -> Option<f64> {
            Some(if lon < 35.0 { 0.0 } else { -400.0 })
        }
    }

    #[test]
    fn r_ui_01_layered_relief_uses_elevation_and_steepness() {
        let cfg =
            Config::from_json(crate::repo_data::data_str("mapgen-terrain-layers.json")).unwrap();
        let layers = cfg.terrain_layers.unwrap();
        let at = |mean_m, relief_m, slope_deg| {
            layered_terrain(
                ReliefStats {
                    mean_m,
                    relief_m,
                    slope_deg,
                    samples: 9,
                },
                &layers,
                false,
            )
        };
        assert_eq!(at(-200.0, 100.0, 3.0), Some("depression"));
        assert_eq!(at(900.0, 120.0, 2.0), Some("plateau"));
        assert_eq!(at(2500.0, 1000.0, 12.0), Some("high_mountains"));
        assert_eq!(at(2500.0, 120.0, 2.0), Some("plateau"));
        assert_eq!(at(1200.0, 900.0, 19.0), None);
        assert_eq!(at(0.0, 0.0, 0.0), None);
    }

    #[test]
    fn sea_floor_keeps_land_below_sea_level() {
        let bbox = BBox::parse("34.8,31.0,35.2,31.3").unwrap();
        let proj = Projection::new(bbox, 6371.0);
        let grid = Grid::fit(proj.size_km(), 5.0).unwrap();
        let (west, east) = (0, grid.cols - 1);
        let share = |col, min| low_share(&SeaAndRift, &proj, &grid, col, 1, 9, min..=0.5);
        assert_eq!(share(west, f64::NEG_INFINITY), 1.0);
        assert_eq!(
            share(east, f64::NEG_INFINITY),
            1.0,
            "without a floor the rift is sea"
        );
        assert_eq!(share(west, -0.5), 1.0);
        assert_eq!(share(east, -0.5), 0.0, "with it the rift is land");
    }
}
