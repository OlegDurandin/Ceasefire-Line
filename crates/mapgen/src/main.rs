//! mapgen: DEM (GeoTIFF) → Ceasefire Line `map.json` + hillshade (stage 2),
//! and `mapgen bake`: the painted map of a (possibly edited) map.json in tiles.
//!
//! `mapgen --dem <tif|dir>... --bbox W,S,E,N --hex-km 5 [--config data/mapgen.json] --out <dir>`
//! `mapgen bake --map <dir> --dem <tif|dir>... [--osm <pbf>...] [--config ...] [--assets assets] [--sprites data/sprites.json]`
//! `mapgen retile --map <dir>`: lossless tiles of an earlier bake → lossy WebP (same pixels checked by fnv1a64).
//! `mapgen tile-hash --map <dir>`: writes the map.json fingerprint (`map_fnv1a64`,
//! `ceasefire_core::map_art`) into tiles.json of a bake made before the
//! fingerprint existed — only when the tiles are known to show this map.json.
//! `mapgen road-audit --map <dir> --config ... [--osm <pbf>...] [--edges] [--write]`:
//! rule roads of map.json against the drawn linework (R-UI-01); known
//! exceptions are the profile's `bake.road_exceptions`; `--write` puts the
//! record (`road_audit`) into tiles.json without re-baking — `bake` writes it too.
//!
//! `mapgen tactical --dem <tif|dir>... [--osm <pbf>...] --bbox W,S,E,N --hex-km KM --hex C,R
//! [--center LON,LAT] [--bearing DEG] [--config data/mapgen-tactical.json] --out FILE`:
//! the tactical map of a battle (T-SCALE-01): the strategic map's bbox and
//! hex size, the battle hex [C, R]; tactical hex = strategic / 10, a 10 × 14
//! cut-out around the hex (or around `--center`), the map's up along
//! `--bearing` (the attack's direction). See `tactical.rs`.
//!
//! Deterministic: inputs are sorted, outputs depend only on them.

mod bake;
mod config;
mod dem;
mod features;
mod geo;
mod hillshade;
mod osm;
mod output;
mod relief;
/// Tests read `data/` at run time (designer decision 2026-11-29).
#[cfg(test)]
mod repo_data;
mod roads_layer;
mod rule_roads;
mod tactical;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use config::Config;
use dem::{Elevation, Mosaic, Tile};
use features::AreaKm;
use geo::{BBox, Grid, Projection};
use osm::OsmData;

struct Args {
    dem: Vec<PathBuf>,
    osm: Vec<PathBuf>,
    secondary_roads: bool,
    bbox: BBox,
    hex_km: f64,
    config: PathBuf,
    out: PathBuf,
}

fn usage() -> String {
    "usage: mapgen --dem <tif|dir>... [--osm <file.osm.pbf>...] [--secondary-roads] --bbox W,S,E,N --hex-km KM [--config data/mapgen.json] --out DIR".into()
}

fn parse(args: &[String]) -> Result<Args, String> {
    let (mut dem, mut bbox, mut hex_km, mut config, mut out) = (
        Vec::new(),
        None,
        None,
        PathBuf::from("data/mapgen.json"),
        None,
    );
    let (mut osm, mut secondary_roads) = (Vec::new(), false);
    let mut it = args.iter();
    while let Some(flag) = it.next() {
        if flag == "--secondary-roads" {
            secondary_roads = true;
            continue;
        }
        let v = it
            .next()
            .ok_or_else(|| format!("missing value for {flag}\n{}", usage()))?;
        match flag.as_str() {
            "--dem" => dem.push(PathBuf::from(v)),
            "--osm" => osm.push(PathBuf::from(v)),
            "--bbox" => bbox = Some(BBox::parse(v)?),
            "--hex-km" => hex_km = Some(v.parse::<f64>().map_err(|e| format!("--hex-km: {e}"))?),
            "--config" => config = PathBuf::from(v),
            "--out" => out = Some(PathBuf::from(v)),
            _ => return Err(format!("unknown option {flag}\n{}", usage())),
        }
    }
    osm.sort();
    Ok(Args {
        dem,
        osm,
        secondary_roads,
        bbox: bbox.ok_or_else(usage)?,
        hex_km: hex_km.ok_or_else(usage)?,
        config,
        out: out.ok_or_else(usage)?,
    })
}

/// .tif/.tiff files given directly or found (non-recursively) in directories, sorted.
fn tiff_files(paths: &[PathBuf]) -> Result<Vec<PathBuf>, String> {
    let mut out = Vec::new();
    for p in paths {
        if p.is_dir() {
            for e in fs::read_dir(p)
                .map_err(|e| format!("{}: {e}", p.display()))?
                .flatten()
            {
                let f = e.path();
                if f.extension().is_some_and(|x| {
                    x.eq_ignore_ascii_case("tif") || x.eq_ignore_ascii_case("tiff")
                }) {
                    out.push(f);
                }
            }
        } else {
            out.push(p.clone());
        }
    }
    out.sort();
    Ok(out)
}

pub struct Generated {
    pub map: serde_json::Value,
    pub hillshade: image::GrayImage,
    pub hillshade_meta: serde_json::Value,
}

/// The whole pipeline on any elevation source.
/// The whole pipeline on any elevation source and optional OSM data.
pub fn generate(
    dem: &dyn Elevation,
    osm: Option<&OsmData>,
    bbox: BBox,
    hex_km: f64,
    cfg: &Config,
    sources: &[String],
) -> Result<Generated, String> {
    let proj = Projection::new(bbox, cfg.earth_radius_km);
    let grid = Grid::fit(proj.size_km(), hex_km)?;
    let empty = OsmData::default();
    let osm = osm.unwrap_or(&empty);
    let areas: Vec<AreaKm> = osm.areas.iter().map(|a| AreaKm::new(a, &proj)).collect();
    let layers = cfg.terrain_layers.as_ref();
    let layered_osm = layers.map(|settings| settings.osm_config(&cfg.osm));
    let area_rules = &layered_osm.as_ref().unwrap_or(&cfg.osm).areas;
    let wadis = layers.map(|_| {
        let lines: Vec<_> = osm
            .rivers
            .iter()
            .filter(|l| l.kind == "wadi")
            .cloned()
            .collect();
        features::line_cells(&grid, &proj, &lines)
    });
    let (cols, rows) = (grid.cols as usize, grid.rows as usize);
    let mut terrain = vec![vec![String::new(); cols]; rows];
    for row in 0..grid.rows {
        for col in 0..grid.cols {
            // Sea by elevation first, then OSM areas (in config order), then relief.
            if let Some(sea) = &cfg.sea {
                if relief::low_share(
                    dem,
                    &proj,
                    &grid,
                    col,
                    row,
                    cfg.samples_per_hex_side,
                    sea.min_elevation_m.unwrap_or(f64::NEG_INFINITY)..=sea.max_elevation_m,
                ) >= sea.min_share
                {
                    terrain[row as usize][col as usize] = sea.terrain.clone();
                    continue;
                }
            }
            // R-ACAD-03: high plateaus remain mountains even with low relief or OSM woodland.
            if let Some(rule) = cfg.highland.as_ref().filter(|_| layers.is_none()) {
                if relief::hex_stats(dem, &proj, &grid, col, row, cfg)
                    .is_some_and(|s| s.mean_m >= rule.min_elevation_m)
                {
                    terrain[row as usize][col as usize] = rule.terrain.clone();
                    continue;
                }
            }
            let shares = features::area_shares(&grid, &areas, col, row, cfg.samples_per_hex_side);
            let by_area = area_rules
                .iter()
                .find(|rule| {
                    shares
                        .get(&rule.terrain)
                        .is_some_and(|s| *s >= rule.min_share)
                })
                .map(|rule| rule.terrain.clone());
            terrain[row as usize][col as usize] = if let Some(layers) = layers {
                let stats = relief::hex_stats(dem, &proj, &grid, col, row, cfg);
                let is_wadi = wadis
                    .as_ref()
                    .is_some_and(|cells| cells.contains(&[col as i32, row as i32]));
                let shape = stats
                    .and_then(|sample| relief::layered_terrain(sample, layers, is_wadi))
                    .or_else(|| is_wadi.then_some("wadi"));
                let at = grid.center(col, row);
                let (_, latitude) = proj.to_lonlat(at);
                match (by_area.as_deref(), shape) {
                    (Some(area @ ("water" | "city")), _) | (_, Some(area)) => area.to_owned(),
                    (Some("forest"), None)
                        if latitude.abs() <= layers.jungle_max_abs_latitude_deg =>
                    {
                        "jungle".into()
                    }
                    (Some(area), None) => area.to_owned(),
                    (None, None) => relief::classify(stats, cfg),
                }
            } else {
                by_area.unwrap_or_else(|| {
                    let stats = relief::hex_stats(dem, &proj, &grid, col, row, cfg);
                    relief::classify(stats, cfg)
                })
            };
        }
    }
    // Places are listed for the editor; big ones (config) make their hex a
    // city (never water).
    let mut places = Vec::new();
    for p in &osm.places {
        let Some([col, row]) = features::hex_at(&grid, proj.to_km(p.at.0, p.at.1)) else {
            continue;
        };
        let cell = &mut terrain[row as usize][col as usize];
        let big = cfg.osm.city_kinds.contains(&p.kind)
            || p.population
                .is_some_and(|n| n >= cfg.osm.city_min_population);
        if big && cell != "water" {
            *cell = "city".to_owned();
        }
        places.push(serde_json::json!({ "name": p.name, "kind": p.kind, "hex": [col, row], "population": p.population }));
    }
    let roads = features::road_edges(&grid, &proj, &osm.roads);
    let water_edges = |lines: &[osm::Line], min_length| {
        features::river_edges(&grid, &proj, lines, min_length, cfg.osm.river_line_weight)
    };
    let at = |[c, r]: [i32; 2]| terrain[r as usize][c as usize].as_str();
    let land_edge = |[a, b]: &[[i32; 2]; 2]| {
        [*a, *b]
            .into_iter()
            .all(|hex| !matches!(at(hex), "sea" | "water"))
    };
    let mut ranked = std::collections::BTreeMap::new();
    let mut rails = std::collections::BTreeSet::new();
    let canals = if let Some(layers) = layers {
        let lines = |kind| {
            osm.rivers
                .iter()
                .filter(|l| l.kind == kind)
                .cloned()
                .collect::<Vec<_>>()
        };
        let canals = water_edges(&lines("canal"), cfg.osm.river_min_length_km);
        for (rank, minimum) in [
            ("stream", layers.stream_min_length_km),
            ("river", cfg.osm.river_min_length_km),
            ("major", cfg.osm.river_min_length_km),
        ] {
            for edge in water_edges(&lines(rank), minimum)
                .into_iter()
                .filter(land_edge)
            {
                if !canals.contains(&edge) {
                    ranked.insert(edge, rank);
                }
            }
        }
        let lines: Vec<_> = osm
            .railways
            .iter()
            .filter(|l| l.kind == "rail")
            .cloned()
            .collect();
        rails.extend(
            features::road_edges(&grid, &proj, &lines)
                .into_iter()
                .filter(land_edge),
        );
        canals
    } else {
        water_edges(&osm.rivers, cfg.osm.river_min_length_km)
    };
    // A road over a waterway has a bridge when enabled.
    let bridges: Vec<[[i32; 2]; 2]> = if cfg.auto_bridges {
        roads
            .iter()
            .filter(|edge| canals.contains(*edge) || ranked.contains_key(*edge))
            .copied()
            .collect()
    } else {
        Vec::new()
    };
    // A mountain hex with a road is a pass.
    let mut pass = vec![vec![false; cols]; rows];
    for [a, b] in roads.iter().chain(&rails) {
        for [c, r] in [a, b] {
            if matches!(
                terrain[*r as usize][*c as usize].as_str(),
                "mountains" | "high_mountains"
            ) {
                pass[*r as usize][*c as usize] = true;
            }
        }
    }
    let legend: Vec<(String, char)> = cfg.legend.iter().map(|(k, v)| (k.clone(), *v)).collect();
    let roads: Vec<[[i32; 2]; 2]> = roads.into_iter().collect();
    let canals: Vec<[[i32; 2]; 2]> = canals.into_iter().collect();
    let mut map = output::map_json(&output::MapInput {
        grid: &grid,
        terrain: &terrain,
        pass: &pass,
        legend: &legend,
        pass_char: cfg.pass_char,
        high_pass_char: layers.map(|l| l.high_mountains_pass_char),
        bbox,
        hex_km,
        sources,
        roads: &roads,
        canals: &canals,
        bridges: &bridges,
        places: &places,
        size_km: proj.size_km(),
    })?;
    if layers.is_some() {
        let rivers: Vec<_> = ranked
            .into_iter()
            .map(|([a, b], rank)| serde_json::json!({ "a": a, "b": b, "rank": rank }))
            .collect();
        map["schema_version"] = serde_json::json!(1);
        map["rivers"] = serde_json::json!(rivers);
        map["rails"] = serde_json::json!(rails);
    }
    let hillshade = hillshade::hillshade(dem, &proj, &cfg.hillshade);
    let hillshade_meta = output::hillshade_json(
        &grid,
        hillshade.width(),
        hillshade.height(),
        cfg.hillshade.px_per_km,
    );
    Ok(Generated {
        map,
        hillshade,
        hillshade_meta,
    })
}

fn write(out: &Path, g: &Generated) -> Result<(), String> {
    fs::create_dir_all(out).map_err(|e| format!("{}: {e}", out.display()))?;
    let pretty = |v: &serde_json::Value| {
        serde_json::to_string_pretty(v)
            .map(|s| s + "\n")
            .map_err(|e| e.to_string())
    };
    fs::write(out.join("map.json"), pretty(&g.map)?).map_err(|e| e.to_string())?;
    fs::write(out.join("hillshade.json"), pretty(&g.hillshade_meta)?).map_err(|e| e.to_string())?;
    let sources: Vec<&str> = g.map["geo"]["sources"]
        .as_array()
        .map(|a| a.iter().filter_map(|v| v.as_str()).collect())
        .unwrap_or_default();
    // Copernicus DEM notices are always required; the ODbL part only with OSM.
    fs::write(out.join("LICENSE-DATA.md"), license_text(&sources)).map_err(|e| e.to_string())?;
    g.hillshade
        .save(out.join("hillshade.png"))
        .map_err(|e| e.to_string())
}

/// Copernicus WorldDEM-30 licence, Article 6(b): notice for adapted data.
pub const COPERNICUS_NOTICE: &str = "produced using Copernicus WorldDEM-30 © DLR e.V. 2010-2014 and © Airbus Defence and Space GmbH 2014-2018 provided under COPERNICUS by the European Union and ESA; all rights reserved";
/// Article 6(c): the liability sentence for the licence covering distribution.
pub const COPERNICUS_LIABILITY: &str = "The organisations in charge of the Copernicus programme by law or by delegation do not incur any liability for any use of the Copernicus WorldDEM-30";
pub const OSM_NOTICE: &str = "© OpenStreetMap contributors (ODbL)";

/// Licence notes for a generated map: Copernicus DEM (always) and ODbL for
/// OpenStreetMap-derived data (when used). Scenario files, code and art are
/// not covered.
fn license_text(sources: &[&str]) -> String {
    let osm = sources.iter().any(|s| s.contains("OpenStreetMap"));
    let mut t = String::from(
        "# Лицензия данных карты\n\n\
         `map.json`, `hillshade.png`, `hillshade.json`, `tiles.json` и `tiles/` в этой папке построены утилитой `mapgen` из открытых данных.\n\n\
         ## Рельеф: Copernicus DEM GLO-30\n\n\
         Типы местности по рельефу и отмывка — изменённые данные Copernicus WorldDEM-30 (лицензия Copernicus WorldDEM-30, статья 6):\n\n",
    );
    t.push_str(&format!(
        "> {COPERNICUS_NOTICE}\n\n> {COPERNICUS_LIABILITY}\n\n"
    ));
    t.push_str(
        "Проект не связан с программой Copernicus, Европейским союзом, ESA, DLR или Airbus и не одобрен ими. \
         Эти условия действуют и для всех, кто получает карту от нас дальше (статья 6(e)).\n",
    );
    if osm {
        t.push_str(
            "\n## OpenStreetMap\n\n\
             Дороги, реки, водоёмы, леса и сады, застройка и названия — из OpenStreetMap: © OpenStreetMap contributors, \
             Open Database License (ODbL) 1.0, https://opendatacommons.org/licenses/odbl/. \
             `map.json` — производная база данных и распространяется на тех же условиях (ODbL 1.0) с указанием источника.\n",
        );
    }
    t.push_str(
        "\nЭто не распространяется на `scenario.json`, `events.json`, код и графику игры.\n",
    );
    t
}

fn run(args: &[String]) -> Result<(), String> {
    if args.first().map(String::as_str) == Some("road-audit") {
        return run_road_audit(&args[1..]);
    }
    if args.first().map(String::as_str) == Some("bake") {
        return run_bake(&args[1..]);
    }
    if args.first().map(String::as_str) == Some("retile") {
        return run_retile(&args[1..]);
    }
    if args.first().map(String::as_str) == Some("tile-hash") {
        return run_tile_hash(&args[1..]);
    }
    if args.first().map(String::as_str) == Some("roads") {
        return run_roads(&args[1..]);
    }
    if args.first().map(String::as_str) == Some("airfields") {
        return run_airfields(&args[1..]);
    }
    if args.first().map(String::as_str) == Some("tactical") {
        return run_tactical(&args[1..]);
    }
    let a = parse(args)?;
    let cfg = Config::from_json(
        &fs::read_to_string(&a.config).map_err(|e| format!("{}: {e}", a.config.display()))?,
    )?;
    let files = tiff_files(&a.dem)?;
    if files.is_empty() {
        return Err("no DEM tiles (--dem)".into());
    }
    let tiles = files
        .iter()
        .map(|f| Tile::open(f))
        .collect::<Result<Vec<_>, _>>()?;
    let mut sources = vec![COPERNICUS_NOTICE.to_owned()];
    let osm = if a.osm.is_empty() {
        None
    } else {
        sources.push(OSM_NOTICE.to_owned());
        let layered_osm = cfg
            .terrain_layers
            .as_ref()
            .map(|layers| layers.osm_config(&cfg.osm));
        Some(osm::read(
            &a.osm,
            a.bbox,
            layered_osm.as_ref().unwrap_or(&cfg.osm),
            a.secondary_roads,
        )?)
    };
    let g = generate(
        &Mosaic(tiles),
        osm.as_ref(),
        a.bbox,
        a.hex_km,
        &cfg,
        &sources,
    )?;
    write(&a.out, &g)?;
    eprintln!(
        "{} × {} hexes → {}",
        g.map["width"],
        g.map["height"],
        a.out.join("map.json").display()
    );
    Ok(())
}

struct BakeArgs {
    map: PathBuf,
    dem: Vec<PathBuf>,
    osm: Vec<PathBuf>,
    config: PathBuf,
    assets: PathBuf,
    sprites: PathBuf,
}

fn parse_bake(args: &[String]) -> Result<BakeArgs, String> {
    let usage = "usage: mapgen bake --map DIR --dem <tif|dir>... [--osm <file.osm.pbf>...] [--config data/mapgen.json] [--assets assets] [--sprites data/sprites.json]";
    let mut a = BakeArgs {
        map: PathBuf::new(),
        dem: Vec::new(),
        osm: Vec::new(),
        config: PathBuf::from("data/mapgen.json"),
        assets: PathBuf::from("assets"),
        sprites: PathBuf::from("data/sprites.json"),
    };
    let mut it = args.iter();
    while let Some(flag) = it.next() {
        let v = PathBuf::from(
            it.next()
                .ok_or_else(|| format!("missing value for {flag}\n{usage}"))?,
        );
        match flag.as_str() {
            "--map" => a.map = v,
            "--dem" => a.dem.push(v),
            "--osm" => a.osm.push(v),
            "--config" => a.config = v,
            "--assets" => a.assets = v,
            "--sprites" => a.sprites = v,
            _ => return Err(format!("unknown option {flag}\n{usage}")),
        }
    }
    if a.map.as_os_str().is_empty() {
        return Err(usage.into());
    }
    a.osm.sort();
    Ok(a)
}

fn read_json(p: &Path) -> Result<serde_json::Value, String> {
    let t = fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()))?;
    serde_json::from_str(&t).map_err(|e| format!("{}: {e}", p.display()))
}

/// Terrain ids per [row][col] from map.json (legend characters).
fn hex_terrain(map: &serde_json::Value) -> Result<Vec<Vec<String>>, String> {
    let legend = map["legend"].as_object().ok_or("map.json: no legend")?;
    map["terrain"]
        .as_array()
        .ok_or("map.json: no terrain")?
        .iter()
        .map(|row| {
            row.as_str()
                .ok_or("map.json: terrain row")?
                .chars()
                .map(|ch| {
                    legend
                        .get(&ch.to_string())
                        .and_then(|l| l["terrain"].as_str())
                        .map(str::to_owned)
                        .ok_or_else(|| format!("map.json: unknown character '{ch}'"))
                })
                .collect()
        })
        .collect()
}

/// bbox, projection and grid of a generated map; checks its size.
fn map_geometry(map: &serde_json::Value, cfg: &Config) -> Result<(BBox, Projection, Grid), String> {
    let geo = &map["geo"];
    let b: Vec<f64> = geo["bbox"]
        .as_array()
        .map(|v| v.iter().filter_map(serde_json::Value::as_f64).collect())
        .unwrap_or_default();
    let [west, south, east, north] = b[..] else {
        return Err("map.json: geo.bbox is required".into());
    };
    let bbox = BBox {
        west,
        south,
        east,
        north,
    };
    let hex_km = geo["hex_km"].as_f64().ok_or("map.json: geo.hex_km")?;
    let proj = Projection::new(bbox, cfg.earth_radius_km);
    let grid = Grid::fit(proj.size_km(), hex_km)?;
    if Some(u64::from(grid.cols)) != map["width"].as_u64()
        || Some(u64::from(grid.rows)) != map["height"].as_u64()
    {
        return Err("map.json: width/height do not match geo.bbox and hex_km".into());
    }
    Ok((bbox, proj, grid))
}

/// The year of `scenario.json`'s `start_date` next to the map, if any.
fn scenario_year(dir: &Path) -> Option<i64> {
    let s = read_json(&dir.join("scenario.json")).ok()?;
    s["start_date"].as_str()?.get(..4)?.parse().ok()
}

/// `mapgen roads --map DIR (--use historical|osm | --remove historical) [--config …]`
fn run_roads(args: &[String]) -> Result<(), String> {
    let usage = "usage: mapgen roads --map DIR (--use historical|osm | --remove historical) [--year YYYY] [--config data/mapgen.json]";
    let (mut dir, mut action, mut config) = (None, None, PathBuf::from("data/mapgen.json"));
    let mut year: Option<i64> = None;
    let mut it = args.iter();
    while let Some(flag) = it.next() {
        let v = it
            .next()
            .ok_or_else(|| format!("missing value for {flag}\n{usage}"))?;
        match (flag.as_str(), v.as_str()) {
            ("--map", _) => dir = Some(PathBuf::from(v)),
            ("--use", "historical" | "osm") => action = Some(v.clone()),
            ("--remove", "historical") => action = Some("remove".to_owned()),
            ("--config", _) => config = PathBuf::from(v),
            ("--year", _) => year = Some(v.parse().map_err(|e| format!("--year: {e}"))?),
            _ => return Err(format!("bad option {flag} {v}\n{usage}")),
        }
    }
    let (dir, action) = (dir.ok_or(usage)?, action.ok_or(usage)?);
    let cfg = Config::from_json(
        &fs::read_to_string(&config).map_err(|e| format!("{}: {e}", config.display()))?,
    )?;
    let path = dir.join("map.json");
    let mut map = read_json(&path)?;
    let (_, proj, grid) = map_geometry(&map, &cfg)?;
    let year = year.or_else(|| scenario_year(&dir));
    let msg = roads_layer::apply(
        &mut map,
        &grid,
        &proj,
        &action,
        cfg.pass_char,
        year,
        cfg.auto_bridges,
    )?;
    let text = serde_json::to_string_pretty(&map).map_err(|e| e.to_string())? + "\n";
    fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()))?;
    eprintln!("{msg} → {}", path.display());
    Ok(())
}

/// `mapgen airfields --map DIR --from FILE [--config …]`: airfields given as
/// lon/lat with sources (R-AIR-01) → `airfields` hexes of map.json; the list
/// itself is kept as `airfield_sources`. Points off the map are skipped.
fn run_airfields(args: &[String]) -> Result<(), String> {
    let usage = "usage: mapgen airfields --map DIR --from FILE.json [--config data/mapgen.json]";
    let (mut dir, mut from, mut config) = (None, None, PathBuf::from("data/mapgen.json"));
    let mut it = args.iter();
    while let Some(flag) = it.next() {
        let v = it
            .next()
            .ok_or_else(|| format!("missing value for {flag}\n{usage}"))?;
        match flag.as_str() {
            "--map" => dir = Some(PathBuf::from(v)),
            "--from" => from = Some(PathBuf::from(v)),
            "--config" => config = PathBuf::from(v),
            _ => return Err(format!("bad option {flag}\n{usage}")),
        }
    }
    let (dir, from) = (dir.ok_or(usage)?, from.ok_or(usage)?);
    let cfg = Config::from_json(
        &fs::read_to_string(&config).map_err(|e| format!("{}: {e}", config.display()))?,
    )?;
    let list = read_json(&from)?;
    let path = dir.join("map.json");
    let mut map = read_json(&path)?;
    let (bbox, proj, grid) = map_geometry(&map, &cfg)?;
    let mut hexes: BTreeSet<[i32; 2]> = BTreeSet::new();
    let mut kept = Vec::new();
    for a in list.as_array().ok_or("airfields: a JSON array")? {
        let (Some(lon), Some(lat)) = (a["lon"].as_f64(), a["lat"].as_f64()) else {
            return Err(format!("airfield without lon/lat: {a}"));
        };
        if lon < bbox.west || lon > bbox.east || lat < bbox.south || lat > bbox.north {
            continue;
        }
        let p = proj.to_km(lon, lat);
        let mut best: Option<(f64, [i32; 2])> = None;
        for row in 0..grid.rows {
            for col in 0..grid.cols {
                let c = grid.center(col, row);
                let d = (c.x - p.x).hypot(c.y - p.y);
                if best.is_none_or(|(b, _)| d < b) {
                    best = Some((d, [col as i32, row as i32]));
                }
            }
        }
        if let Some((_, h)) = best {
            hexes.insert(h);
            let mut a = a.clone();
            a["hex"] = serde_json::json!(h);
            kept.push(a);
        }
    }
    let obj = map.as_object_mut().ok_or("map.json is not an object")?;
    obj.insert("airfields".into(), serde_json::json!(hexes));
    obj.insert("airfield_sources".into(), serde_json::Value::Array(kept));
    let text = serde_json::to_string_pretty(&map).map_err(|e| e.to_string())? + "\n";
    fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()))?;
    eprintln!("airfields: {} hexes → {}", hexes.len(), path.display());
    Ok(())
}

fn painted_roads<'a>(
    map: &serde_json::Value,
    dir: &Path,
    cfg: &'a Config,
    osm: &OsmData,
) -> Result<(Vec<osm::Line>, &'a [config::RoadStyle]), String> {
    if map["roads_from"].as_str() == Some(roads_layer::FROM_HISTORICAL) {
        Ok((
            roads_layer::layer_lines(map, scenario_year(dir))?,
            &cfg.bake.historical_roads,
        ))
    } else {
        Ok((osm.roads.clone(), &cfg.bake.roads))
    }
}

fn run_road_audit(args: &[String]) -> Result<(), String> {
    use serde_json::json;

    let edges = args.iter().any(|a| a == "--edges");
    let write = args.iter().any(|a| a == "--write");
    let args: Vec<String> = args
        .iter()
        .filter(|a| *a != "--edges" && *a != "--write")
        .cloned()
        .collect();
    let a = parse_bake(&args)?;
    let cfg = Config::from_json(
        &fs::read_to_string(&a.config).map_err(|e| format!("{}: {e}", a.config.display()))?,
    )?;
    let map = read_json(&a.map.join("map.json"))?;
    let (bbox, proj, grid) = map_geometry(&map, &cfg)?;
    let historical = map["roads_from"].as_str() == Some(roads_layer::FROM_HISTORICAL);
    if !historical && a.osm.is_empty() {
        return Err("road-audit: pass the bake's OSM extracts with --osm".into());
    }
    let osm = if historical {
        OsmData::default()
    } else {
        let mut oc = cfg.osm.clone();
        oc.roads = cfg
            .bake
            .roads
            .iter()
            .map(|road| road.kind.clone())
            .collect();
        oc.secondary_roads.clear();
        oc.rivers.clear();
        oc.railways.clear();
        oc.areas.clear();
        oc.places.clear();
        osm::read(&a.osm, bbox, &oc, false)?
    };
    let (lines, styles) = painted_roads(&map, &a.map, &cfg, &osm)?;
    let (rule_map, _) =
        ceasefire_core::scenario::load_map(&map.to_string()).map_err(|e| e.to_string())?;
    let raw_gaps = rule_roads::missing(&grid, &proj, &rule_map, &lines, styles);
    let scenario = scenario_name(&a.map);
    let (gaps, excepted) = raw_gaps.except(&cfg.bake, &scenario);
    println!(
        "{}",
        json!({
            "scenario": scenario,
            "source": if historical { "historical" } else { "osm" },
            "roads": rule_map.roads().count(), "tracks": rule_map.tracks().count(),
            "missing_roads": gaps.roads.len(), "missing_tracks": gaps.tracks.len(),
            "unruled_sides": gaps.unruled.len(), "excepted": excepted,
        })
    );
    if write {
        let hash = ceasefire_core::map_art::rule_roads_fingerprint(&rule_map);
        write_road_audit(&a.map, raw_gaps.record(&hash))?;
    }
    if edges {
        let osm_lines = if a.osm.is_empty() {
            Vec::new()
        } else {
            let mut oc = cfg.osm.clone();
            oc.roads = AUDIT_HIGHWAYS.iter().map(|k| (*k).to_owned()).collect();
            oc.secondary_roads.clear();
            oc.rivers.clear();
            oc.railways.clear();
            oc.areas.clear();
            oc.places.clear();
            osm::read(&a.osm, bbox, &oc, false)?.roads
        };
        for (kind, sides) in [("road", &gaps.roads), ("track", &gaps.tracks)] {
            for side in sides.iter() {
                let origin = edge_origins(&grid, &proj, &map, &osm_lines, side);
                println!(
                    "{}",
                    json!({ "side": side, "kind": kind, "origin": origin })
                );
            }
        }
        for side in &gaps.unruled {
            let origin = edge_origins(&grid, &proj, &map, &osm_lines, side);
            let painted: Vec<_> = rule_roads::side_crossings(&grid, &proj, side, &lines)
                .into_iter()
                .map(|c| {
                    let round = |x: f64| (x * 100.0).round() / 100.0;
                    json!({
                        "class": c.kind, "depth_a": round(c.depth_a),
                        "depth_b": round(c.depth_b), "cross": c.cross.map(round),
                    })
                })
                .collect();
            println!(
                "{}",
                json!({ "side": side, "kind": "unruled", "origin": origin, "painted": painted })
            );
        }
    }
    Ok(())
}

/// R-UI-01: where an unpainted rule road side comes from — every OSM
/// `highway` class and every historical layer line (any year) over it.
fn edge_origins(
    grid: &Grid,
    proj: &Projection,
    map: &serde_json::Value,
    osm_lines: &[osm::Line],
    side: &[features::Off; 2],
) -> serde_json::Value {
    let covers = |line: &osm::Line| {
        features::road_edges(grid, proj, std::slice::from_ref(line)).contains(side)
    };
    let osm_classes: std::collections::BTreeSet<&str> = osm_lines
        .iter()
        .filter(|l| covers(l))
        .map(|l| l.kind.as_str())
        .collect();
    let mut layer = Vec::new();
    for r in map["historical_roads"].as_array().into_iter().flatten() {
        let pts: Vec<_> = r["pts"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|p| Some((p[0].as_f64()?, p[1].as_f64()?)))
            .collect();
        let line = osm::Line {
            kind: String::new(),
            pts,
        };
        if covers(&line) {
            layer.push(serde_json::json!({
                "id": r["id"], "class": r["class"], "from": r["from"], "to": r["to"],
            }));
        }
    }
    serde_json::json!({ "osm": osm_classes, "historical": layer })
}

/// OSM `highway` classes checked by `road-audit --edges`.
const AUDIT_HIGHWAYS: &[&str] = &[
    "motorway",
    "motorway_link",
    "trunk",
    "trunk_link",
    "primary",
    "primary_link",
    "secondary",
    "secondary_link",
    "tertiary",
    "tertiary_link",
    "unclassified",
    "residential",
    "track",
    "service",
];

fn run_bake(args: &[String]) -> Result<(), String> {
    let a = parse_bake(args)?;
    let cfg = Config::from_json(
        &fs::read_to_string(&a.config).map_err(|e| format!("{}: {e}", a.config.display()))?,
    )?;
    let map = read_json(&a.map.join("map.json"))?;
    let (bbox, proj, grid) = map_geometry(&map, &cfg)?;
    let terrain = hex_terrain(&map)?;
    if a.dem.is_empty() {
        return Err("mapgen bake: --dem is required".into());
    }
    let tiles = tiff_files(&a.dem)?
        .iter()
        .map(|f| Tile::open(f))
        .collect::<Result<Vec<_>, _>>()?;
    let dem = Mosaic(tiles);
    let mut sources = vec![COPERNICUS_NOTICE.to_owned()];
    let osm = if a.osm.is_empty() {
        OsmData::default()
    } else {
        sources.push(OSM_NOTICE.to_owned());
        let mut oc = cfg.osm.clone();
        oc.roads = cfg.bake.roads.iter().map(|r| r.kind.clone()).collect();
        oc.secondary_roads.clear();
        oc.areas.retain(|r| r.terrain == "water");
        oc.areas
            .extend(cfg.bake.vegetation.iter().map(|v| config::AreaRule {
                terrain: format!("{}{}", bake::VEG, v.kind),
                tags: v.tags.clone(),
                min_share: 1.0,
            }));
        osm::read(&a.osm, bbox, &oc, false)?
    };
    // City icons: the main place in each city hex, else its centre.
    let mut cities = Vec::new();
    for (row, line) in terrain.iter().enumerate() {
        for (col, t) in line.iter().enumerate() {
            if t != "city" {
                continue;
            }
            let best = osm
                .places
                .iter()
                .filter(|p| {
                    features::hex_at(&grid, proj.to_km(p.at.0, p.at.1))
                        == Some([col as i32, row as i32])
                })
                .max_by(|x, y| {
                    let rank = |p: &osm::Place| {
                        (
                            cfg.osm.city_kinds.contains(&p.kind),
                            p.population.unwrap_or(0),
                        )
                    };
                    rank(x).cmp(&rank(y)).then_with(|| y.name.cmp(&x.name))
                });
            cities.push(match best {
                Some(p) => proj.to_km(p.at.0, p.at.1),
                None => grid.center(col as u32, row as u32),
            });
        }
    }
    // Art from sprites.json; missing pictures are drawn procedurally.
    let sprites = read_json(&a.sprites)?;
    let overrides = biome_textures(&sprites, &map);
    let textures = load_textures(&sprites, &a.assets, overrides.as_ref())?;
    let (tree, city) = (
        map_object(&sprites, &a.assets, "tree"),
        map_object(&sprites, &a.assets, "city"),
    );
    let (mut road_lines, road_styles) = painted_roads(&map, &a.map, &cfg, &osm)?;
    let (rule_map, _) =
        ceasefire_core::scenario::load_map(&map.to_string()).map_err(|e| e.to_string())?;
    let raw_gaps = rule_roads::missing(&grid, &proj, &rule_map, &road_lines, road_styles);
    // Designer 2026-12-05: known exceptions are not painted by the fallback.
    let (gaps, _) = raw_gaps.except(&cfg.bake, &scenario_name(&a.map));
    let mut road_styles = road_styles.to_vec();
    gaps.add_to(&grid, &proj, &mut road_lines, &mut road_styles, &cfg.bake);
    let has_new_layers = rule_map.rivers().next().is_some() || rule_map.rails().next().is_some();
    if has_new_layers && cfg.bake.map_edges.is_none() {
        return Err(
            "bake: map uses river or rail layers, specify a config with bake.map_edges".into(),
        );
    }
    let img = bake::bake(&bake::BakeInput {
        map_edges: has_new_layers.then_some(&rule_map),
        dem: &dem,
        osm: &osm,
        map: &bake::HexMap { terrain },
        grid: &grid,
        proj: &proj,
        cities: &cities,
        roads: &road_lines,
        road_styles: &road_styles,
        art: bake::Art {
            terrain: &textures,
            tree: tree.as_ref(),
            city: city.as_ref(),
        },
        cfg: &cfg.bake,
        shade: &cfg.hillshade,
    })?;
    write_tiles(
        &a.map,
        img,
        cfg.bake.tile_px,
        cfg.bake.px_per_km,
        grid.radius_km,
        &map_hash(&a.map)?,
        Some(&ceasefire_core::map_art::rule_roads_fingerprint(&rule_map)),
    )?;
    write_road_audit(
        &a.map,
        raw_gaps.record(&ceasefire_core::map_art::rule_roads_fingerprint(&rule_map)),
    )?;
    let srcs: Vec<&str> = sources.iter().map(String::as_str).collect();
    fs::write(a.map.join("LICENSE-DATA.md"), license_text(&srcs)).map_err(|e| e.to_string())?;
    Ok(())
}

/// R-UI-01: the texture set of the map's biome (map.json `geo.biome`, e.g.
/// `temperate`, `steppe`, `foothills`) from sprites.json `biome_terrain`;
/// none when the map names no biome or the biome has no set (the desert
/// theatres use `terrain` alone).
fn biome_textures(
    sprites: &serde_json::Value,
    map: &serde_json::Value,
) -> Option<BTreeMap<String, String>> {
    let biome = map["geo"]["biome"].as_str()?;
    let set = sprites["biome_terrain"][biome].as_object()?;
    Some(
        set.iter()
            .filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_owned())))
            .collect(),
    )
}

/// Terrain textures named by sprites.json. `overrides` (the biome's set)
/// come first and fall back to sprites.json, and a missing file is then
/// skipped (drawn procedurally); without overrides a missing file is an error.
fn load_textures(
    sprites: &serde_json::Value,
    assets: &Path,
    overrides: Option<&BTreeMap<String, String>>,
) -> Result<BTreeMap<String, image::RgbImage>, String> {
    let mut files: BTreeMap<String, Vec<String>> = BTreeMap::new();
    if let Some(o) = overrides {
        for (id, f) in o {
            files.entry(id.clone()).or_default().push(f.clone());
        }
    }
    if let Some(t) = sprites["terrain"].as_object() {
        for (id, f) in t {
            if let Some(f) = f.as_str() {
                files.entry(id.clone()).or_default().push(f.to_owned());
            }
        }
    }
    let mut textures = BTreeMap::new();
    for (id, list) in files {
        let mut found = false;
        for f in &list {
            let p = assets.join("terrain").join(format!("{f}.png"));
            if overrides.is_some() && !p.exists() {
                eprintln!("texture {} missing for `{id}`", p.display());
                continue;
            }
            let img = image::open(&p).map_err(|e| format!("{}: {e}", p.display()))?;
            textures.insert(id.clone(), img.to_rgb8());
            found = true;
            break;
        }
        if !found && overrides.is_some() {
            eprintln!("no texture for `{id}`: drawn procedurally");
        }
    }
    Ok(textures)
}

fn map_object(sprites: &serde_json::Value, assets: &Path, role: &str) -> Option<image::RgbaImage> {
    let id = sprites["map_objects"][role].as_str()?;
    image::open(assets.join("objects").join(format!("{id}.png")))
        .ok()
        .map(|i| i.to_rgba8())
}

/// R-UI-01: the painted parts' fingerprint of DIR/map.json, in the year of
/// DIR/scenario.json.
fn map_hash(dir: &Path) -> Result<String, String> {
    let p = dir.join("map.json");
    let text = fs::read_to_string(&p).map_err(|e| format!("{}: {e}", p.display()))?;
    ceasefire_core::map_art::art_fingerprint(&text, scenario_year(dir)).map_err(|e| e.to_string())
}

/// R-UI-01: quality of the lossy WebP tiles (libwebp scale 0–100). The
/// painted map has no transparency, so every tile is lossy WebP; textures keep
/// their resolution (`px_per_km`), only the encoding changes.
const WEBP_QUALITY: f32 = 85.0;

/// One tile as lossy WebP. libwebp with its default single-threaded settings
/// is deterministic: the same pixels give the same bytes.
fn encode_tile(part: &image::RgbImage) -> Result<Vec<u8>, String> {
    let (w, h) = part.dimensions();
    webp::Encoder::from_rgb(part.as_raw(), w, h)
        .encode_simple(false, WEBP_QUALITY)
        .map(|m| m.to_vec())
        .map_err(|e| format!("webp: {e:?}"))
}

/// Tile pyramid and tiles.json of a baked map (`img` at `px_per_km`, hexes of
/// corner radius `radius_km`).
///
/// `map_hash` — [`ceasefire_core::map_art`] fingerprint of the map.json the
/// picture was painted from (`sim check-data` compares it with map.json).
fn write_tiles(
    map_dir: &Path,
    img: image::RgbImage,
    tile: u32,
    px_per_km: f64,
    radius_km: f64,
    map_hash: &str,
    rule_roads_hash: Option<&str>,
) -> Result<(), String> {
    let digest = fnv1a(img.as_raw());
    let (width, height) = img.dimensions();
    let dir = map_dir.join("tiles");
    if dir.exists() {
        fs::remove_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    let mut levels = Vec::new();
    for (z, level) in bake::pyramid(img, tile).iter().enumerate() {
        let (cols, rows) = (level.width().div_ceil(tile), level.height().div_ceil(tile));
        let zdir = dir.join(z.to_string());
        fs::create_dir_all(&zdir).map_err(|e| format!("{}: {e}", zdir.display()))?;
        for ty in 0..rows {
            for tx in 0..cols {
                let (x0, y0) = (tx * tile, ty * tile);
                let (w, h) = (tile.min(level.width() - x0), tile.min(level.height() - y0));
                let part = image::imageops::crop_imm(level, x0, y0, w, h).to_image();
                let path = zdir.join(format!("{tx}_{ty}.webp"));
                let bytes = encode_tile(&part).map_err(|e| format!("{}: {e}", path.display()))?;
                fs::write(&path, bytes).map_err(|e| format!("{}: {e}", path.display()))?;
            }
        }
        levels.push(serde_json::json!({
            "z": z, "width": level.width(), "height": level.height(), "cols": cols, "rows": rows,
        }));
    }
    let r = radius_km;
    let mut meta = serde_json::json!({
        "_comment": "mapgen bake: painted map tiles (R-UI-01). tiles/<z>/<x>_<y>.webp, lossy WebP of `quality` (no transparency); level z is 2^z times smaller. fnv1a64 is over the full-size pixels before encoding. map_fnv1a64 is the fingerprint of what the tiles paint from map.json (terrain, frame, drawn roads; ceasefire_core::map_art); `sim check-data` asks to re-bake when map.json no longer matches it.",
        "format": "webp",
        "quality": WEBP_QUALITY,
        "tile_px": tile,
        "px_per_km": px_per_km,
        "hex_radius_km": r,
        "top_left_from_hex00_km": [-r, -r * 3f64.sqrt() / 2.0],
        "width_px": width,
        "height_px": height,
        "levels": levels,
        "fnv1a64": format!("{digest:016x}"),
        (ceasefire_core::map_art::TILES_KEY): map_hash,
    });
    if let Some(hash) = rule_roads_hash {
        meta[ceasefire_core::map_art::RULE_ROADS_KEY] = serde_json::json!(hash);
    }
    let pretty = serde_json::to_string_pretty(&meta).map_err(|e| e.to_string())? + "\n";
    fs::write(map_dir.join("tiles.json"), pretty).map_err(|e| e.to_string())?;
    eprintln!(
        "{width} × {height} px, {} levels, fnv1a64 {digest:016x} → {}",
        meta["levels"].as_array().map_or(0, Vec::len),
        dir.display()
    );
    Ok(())
}

/// `mapgen retile --map DIR`: re-encodes the tiles of an earlier bake that
/// were written losslessly (WebP lossless / PNG before 2026-11-29) as lossy
/// WebP, without the raw DEM/OSM. The full-size picture is put together from
/// level 0 and must match `fnv1a64` of tiles.json, so the result is exactly
/// what `mapgen bake` writes today.
fn run_retile(args: &[String]) -> Result<(), String> {
    let usage = "usage: mapgen retile --map DIR";
    let dir = match args {
        [flag, v] if flag == "--map" => PathBuf::from(v),
        _ => return Err(usage.into()),
    };
    let meta = read_json(&dir.join("tiles.json"))?;
    if meta.get("quality").is_some() {
        return Err(format!(
            "{}: tiles are lossy already; re-bake instead",
            dir.display()
        ));
    }
    let num = |k: &str| {
        meta[k]
            .as_f64()
            .ok_or_else(|| format!("tiles.json: no `{k}`"))
    };
    let (tile, width, height) = (
        num("tile_px")? as u32,
        num("width_px")? as u32,
        num("height_px")? as u32,
    );
    let ext = meta["format"].as_str().ok_or("tiles.json: no `format`")?;
    let level0 = &meta["levels"][0];
    let (cols, rows) = (
        level0["cols"].as_u64().ok_or("tiles.json: no level 0")? as u32,
        level0["rows"].as_u64().ok_or("tiles.json: no level 0")? as u32,
    );
    let mut img = image::RgbImage::new(width, height);
    for ty in 0..rows {
        for tx in 0..cols {
            let p = dir.join(format!("tiles/0/{tx}_{ty}.{ext}"));
            let part = image::open(&p)
                .map_err(|e| format!("{}: {e}", p.display()))?
                .to_rgb8();
            image::imageops::replace(&mut img, &part, i64::from(tx * tile), i64::from(ty * tile));
        }
    }
    let digest = format!("{:016x}", fnv1a(img.as_raw()));
    if meta["fnv1a64"].as_str() != Some(digest.as_str()) {
        return Err(format!(
            "{}: level 0 gives fnv1a64 {digest}, tiles.json says {}; re-bake instead",
            dir.display(),
            meta["fnv1a64"]
        ));
    }
    // The picture is the same: keep its fingerprint (older bakes: map.json now).
    let hash = match meta[ceasefire_core::map_art::TILES_KEY].as_str() {
        Some(h) => h.to_owned(),
        None => map_hash(&dir)?,
    };
    write_tiles(
        &dir,
        img,
        tile,
        num("px_per_km")?,
        num("hex_radius_km")?,
        &hash,
        meta[ceasefire_core::map_art::RULE_ROADS_KEY].as_str(),
    )?;
    match meta.get(rule_roads::AUDIT_KEY) {
        Some(audit) => write_road_audit(&dir, audit.clone()),
        None => Ok(()),
    }
}

/// The map folder's name — the scenario id of `bake.road_exceptions`.
fn scenario_name(map_dir: &Path) -> String {
    map_dir
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default()
        .to_owned()
}

/// R-UI-01: put the road audit record ([`rule_roads::AUDIT_KEY`]) into the
/// map's tiles.json, leaving the rest as it is.
fn write_road_audit(map_dir: &Path, record: serde_json::Value) -> Result<(), String> {
    let path = map_dir.join("tiles.json");
    let mut meta = read_json(&path)?;
    meta[rule_roads::AUDIT_KEY] = record;
    let pretty = serde_json::to_string_pretty(&meta).map_err(|e| e.to_string())? + "\n";
    fs::write(&path, pretty).map_err(|e| format!("{}: {e}", path.display()))
}

/// `mapgen tile-hash --map DIR`: tiles.json of an older bake gets the
/// fingerprint of the current map.json, without re-baking (R-UI-01).
fn run_tile_hash(args: &[String]) -> Result<(), String> {
    let dir = match args {
        [flag, v] if flag == "--map" => PathBuf::from(v),
        _ => return Err("usage: mapgen tile-hash --map DIR".into()),
    };
    let path = dir.join("tiles.json");
    let mut meta = read_json(&path)?;
    let hash = map_hash(&dir)?;
    meta[ceasefire_core::map_art::TILES_KEY] = serde_json::Value::String(hash.clone());
    let pretty = serde_json::to_string_pretty(&meta).map_err(|e| e.to_string())? + "\n";
    fs::write(&path, pretty).map_err(|e| format!("{}: {e}", path.display()))?;
    eprintln!(
        "{}: {} {hash}",
        path.display(),
        ceasefire_core::map_art::TILES_KEY
    );
    Ok(())
}

/// FNV-1a 64 over the full-size pixels: a fingerprint to check determinism.
fn fnv1a(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, &b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    })
}

fn pair(v: &str, what: &str) -> Result<(f64, f64), String> {
    let p: Vec<f64> = v
        .split(',')
        .map(|x| x.trim().parse::<f64>().map_err(|e| format!("{what}: {e}")))
        .collect::<Result<_, _>>()?;
    match p[..] {
        [a, b] => Ok((a, b)),
        _ => Err(format!("{what}: need two numbers")),
    }
}

/// `mapgen tactical` (T-SCALE-01, T-TECH-01).
fn run_tactical(args: &[String]) -> Result<(), String> {
    let usage = "usage: mapgen tactical --dem <tif|dir>... [--osm <pbf>...] --bbox W,S,E,N --hex-km KM --hex C,R [--center LON,LAT] [--bearing DEG] [--config data/mapgen-tactical.json] --out FILE";
    let (mut dem, mut osm_files, mut bbox, mut hex_km, mut hex, mut center) =
        (Vec::new(), Vec::new(), None, None, None, None);
    let (mut bearing, mut config, mut out) =
        (0.0, PathBuf::from("data/mapgen-tactical.json"), None);
    let mut it = args.iter();
    while let Some(flag) = it.next() {
        let v = it
            .next()
            .ok_or_else(|| format!("missing value for {flag}\n{usage}"))?;
        match flag.as_str() {
            "--dem" => dem.push(PathBuf::from(v)),
            "--osm" => osm_files.push(PathBuf::from(v)),
            "--bbox" => bbox = Some(BBox::parse(v)?),
            "--hex-km" => hex_km = Some(v.parse::<f64>().map_err(|e| format!("--hex-km: {e}"))?),
            "--hex" => hex = Some(pair(v, "--hex")?),
            "--center" => center = Some(pair(v, "--center")?),
            "--bearing" => bearing = v.parse::<f64>().map_err(|e| format!("--bearing: {e}"))?,
            "--config" => config = PathBuf::from(v),
            "--out" => out = Some(PathBuf::from(v)),
            _ => return Err(format!("unknown option {flag}\n{usage}")),
        }
    }
    osm_files.sort();
    let (bbox, hex_km, hex, out) = (
        bbox.ok_or(usage)?,
        hex_km.ok_or(usage)?,
        hex.ok_or(usage)?,
        out.ok_or(usage)?,
    );
    let cfg = tactical::TacConfig::from_json(
        &fs::read_to_string(&config).map_err(|e| format!("{}: {e}", config.display()))?,
    )?;
    // The battle hex on the strategic grid.
    let proj = Projection::new(bbox, cfg.earth_radius_km);
    let grid = Grid::fit(proj.size_km(), hex_km)?;
    let (c, r) = (hex.0 as u32, hex.1 as u32);
    if c >= grid.cols || r >= grid.rows {
        return Err(format!(
            "--hex {c},{r} is off the {} × {} map",
            grid.cols, grid.rows
        ));
    }
    let hex_centre = proj.to_lonlat(grid.center(c, r));
    let anchor = center.unwrap_or(hex_centre);
    let off = proj.to_km(anchor.0, anchor.1);
    let hc = grid.center(c, r);
    eprintln!(
        "battle hex [{c}, {r}] centre {:.5}, {:.5}; anchor {:.2} km from it",
        hex_centre.0,
        hex_centre.1,
        (off.x - hc.x).hypot(off.y - hc.y)
    );
    let frame = tactical::Frame {
        anchor,
        bearing_deg: bearing,
        hex_km: hex_km / cfg.divisor,
    };
    let files = tiff_files(&dem)?;
    let tiles = files
        .iter()
        .map(|f| Tile::open(f))
        .collect::<Result<Vec<_>, _>>()?;
    let mut sources = Vec::new();
    if !tiles.is_empty() {
        sources.push(COPERNICUS_NOTICE.to_owned());
    } else {
        return Err("no DEM tiles (--dem): without data the battle keeps its synthetic map".into());
    }
    let cut = tactical::Cutout::new(frame, &cfg);
    let osm = if osm_files.is_empty() {
        osm::OsmData::default()
    } else {
        sources.push(OSM_NOTICE.to_owned());
        osm::read(
            &osm_files,
            cut.bbox(&cfg, cfg.osm.margin_deg),
            &cfg.osm,
            false,
        )?
    };
    let mut map = tactical::generate(&Mosaic(tiles), &osm, frame, &cfg, &sources)?;
    map["strategic"] = serde_json::json!({ "bbox": [bbox.west, bbox.south, bbox.east, bbox.north], "hex_km": hex_km, "hex": [c, r] });
    let text = serde_json::to_string_pretty(&map).map_err(|e| e.to_string())? + "\n";
    fs::write(&out, text).map_err(|e| format!("{}: {e}", out.display()))?;
    eprintln!(
        "{} × {} tactical hexes → {}",
        cfg.cols,
        cfg.rows,
        out.display()
    );
    Ok(())
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// West: a low plain; a 400 m escarpment along lon 35.5; east of it, a
    /// 2500 m cone around (35.9, 33.3).
    struct Synthetic;
    impl Elevation for Synthetic {
        fn elevation(&self, lon: f64, lat: f64) -> Option<f64> {
            let step = 400.0 / (1.0 + (-(lon - 35.5) * 80.0).exp());
            let d = (lon - 35.9).hypot(lat - 33.3);
            let cone = (2500.0 * (1.0 - d / 0.12)).max(0.0);
            Some(-200.0 + step + cone)
        }
    }

    fn cfg() -> Config {
        Config::from_json(crate::repo_data::data_str("mapgen.json")).unwrap()
    }

    #[test]
    fn classifies_plain_escarpment_and_mountain() {
        let bbox = BBox::parse("35.30,33.00,36.10,33.45").unwrap();
        let g = generate(&Synthetic, None, bbox, 5.0, &cfg(), &[]).unwrap();
        let rows: Vec<String> = g.map["terrain"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r.as_str().unwrap().to_owned())
            .collect();
        let at = |col: usize, row: usize| rows[row].as_bytes()[col] as char;
        assert_eq!(at(0, rows.len() - 1), 'p', "low plain in the south-west");
        assert!(
            rows.iter().any(|r| r.contains('m')),
            "the cone is mountains:\n{}",
            rows.join("\n")
        );
        assert!(
            rows.iter().any(|r| r.contains('h')),
            "the escarpment is hills:\n{}",
            rows.join("\n")
        );
    }

    #[test]
    fn output_is_deterministic_and_loads_in_the_core() {
        let bbox = BBox::parse("35.45,32.60,36.50,33.45").unwrap();
        let a = generate(&Synthetic, None, bbox, 5.0, &cfg(), &["test".into()]).unwrap();
        let b = generate(&Synthetic, None, bbox, 5.0, &cfg(), &["test".into()]).unwrap();
        assert_eq!(a.map.to_string(), b.map.to_string());
        assert_eq!(a.hillshade.as_raw(), b.hillshade.as_raw());
        assert_eq!(
            (a.map["width"].as_u64(), a.map["height"].as_u64()),
            (Some(22), Some(18))
        );
        let (map, control) = ceasefire_core::scenario::load_map(&a.map.to_string()).unwrap();
        assert_eq!(map.hexes().count(), 22 * 18);
        assert!(control.is_empty(), "control is drawn in the editor");
    }

    fn square(w: f64, s: f64, e: f64, n: f64) -> Vec<[(f64, f64); 2]> {
        vec![
            [(w, s), (e, s)],
            [(e, s), (e, n)],
            [(e, n), (w, n)],
            [(w, n), (w, s)],
        ]
    }

    #[test]
    fn r_ui_01_opt_in_terrain_and_edge_layers() {
        use osm::{Area, Line};

        struct Flat;
        impl Elevation for Flat {
            fn elevation(&self, _: f64, _: f64) -> Option<f64> {
                Some(300.0)
            }
        }

        let cfg =
            Config::from_json(crate::repo_data::data_str("mapgen-terrain-layers.json")).unwrap();
        let bbox = BBox::parse("107.0,12.0,107.8,12.7").unwrap();
        let line = |kind: &str, lon| Line {
            kind: kind.into(),
            pts: vec![(lon, 12.05), (lon, 12.65)],
        };
        let osm = OsmData {
            areas: vec![
                Area {
                    terrain: "forest".into(),
                    segments: square(107.04, 12.05, 107.19, 12.33),
                },
                Area {
                    terrain: "scrub".into(),
                    segments: square(107.05, 12.40, 107.22, 12.62),
                },
            ],
            rivers: vec![
                line("wadi", 107.27),
                line("stream", 107.34),
                line("river", 107.44),
                line("major", 107.56),
                line("canal", 107.68),
            ],
            railways: vec![Line {
                kind: "rail".into(),
                pts: vec![(107.04, 12.37), (107.73, 12.37)],
            }],
            ..OsmData::default()
        };
        let generated = generate(&Flat, Some(&osm), bbox, 5.0, &cfg, &[]).unwrap();
        assert_eq!(generated.map["schema_version"], 1);
        let (map, _) = ceasefire_core::scenario::load_map(&generated.map.to_string()).unwrap();
        for terrain in ["jungle", "scrub", "wadi"] {
            assert!(
                map.hexes().any(|h| map.cell(h).unwrap().terrain == terrain),
                "{terrain}"
            );
        }
        let ranks: std::collections::BTreeSet<_> = map.rivers().map(|(_, rank)| rank).collect();
        assert_eq!(ranks.len(), 3);
        assert!(map.rails().count() > 0);
        assert!(map.canals().count() > 0);
        assert!(map.rivers().all(|(edge, _)| {
            let (a, b) = edge.hexes();
            !map.has_canal(a, b)
        }));
    }

    /// R-UI-01: `water_add` puts back water of the scenario's year (the Dead
    /// Sea of 1967) after `water_exclude` has dropped today's outline.
    #[test]
    fn r_ui_01_water_add_replaces_todays_outline() {
        use osm::Area;
        let mut cfg = cfg();
        cfg.osm.water_exclude = vec![config::WaterExclude {
            name: "today".into(),
            bbox: [35.0, 31.0, 36.0, 32.0],
        }];
        cfg.osm.water_add = vec![config::WaterAdd {
            name: "1967".into(),
            ring: vec![[35.1, 31.1], [35.4, 31.1], [35.4, 31.6], [35.1, 31.6]],
        }];
        let mut data = OsmData {
            railways: Vec::new(),
            areas: vec![Area {
                terrain: "water".into(),
                segments: square(35.2, 31.3, 35.3, 31.5),
            }],
            ..OsmData::default()
        };
        osm::drop_excluded_water(&mut data, &cfg.osm);
        assert_eq!(data.areas.len(), 1, "today's outline is replaced");
        let ring = &data.areas[0].segments;
        assert_eq!(ring.len(), 4, "the ring is closed");
        assert_eq!(ring[3], [(35.1, 31.6), (35.1, 31.1)]);
    }

    #[test]
    fn osm_features_end_to_end() {
        use osm::{Area, Line, Place};
        let cfg = cfg();
        let bbox = BBox::parse("35.30,32.70,36.10,33.45").unwrap();
        let mut data = OsmData {
            railways: Vec::new(),
            // A lake in the south and a "Hula" lake inside the exclusion box.
            areas: vec![
                Area {
                    terrain: "water".into(),
                    segments: square(35.52, 32.72, 35.65, 32.88),
                },
                Area {
                    terrain: "water".into(),
                    segments: square(35.57, 33.04, 35.64, 33.14),
                },
            ],
            // A river north–south and a road east–west across it and over the cone.
            rivers: vec![Line {
                kind: "river".into(),
                pts: vec![(35.62, 33.44), (35.62, 32.95)],
            }],
            roads: vec![Line {
                kind: "primary".into(),
                pts: vec![(35.31, 33.30), (36.09, 33.30)],
            }],
            places: vec![
                Place {
                    name: "Testtown".into(),
                    kind: "city".into(),
                    population: None,
                    at: (35.40, 33.00),
                },
                // A small town is listed but stays relief.
                Place {
                    name: "Smalltown".into(),
                    kind: "town".into(),
                    population: Some(900),
                    at: (35.40, 32.80),
                },
            ],
        };
        osm::drop_excluded_water(&mut data, &cfg.osm);
        assert_eq!(data.areas.len(), 1, "Hula is dropped");
        let g = generate(&Synthetic, Some(&data), bbox, 5.0, &cfg, &[]).unwrap();
        let rows: Vec<String> = g.map["terrain"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r.as_str().unwrap().to_owned())
            .collect();
        let all = rows.join("\n");
        assert!(all.contains('w'), "the lake is water:\n{all}");
        assert!(all.contains('c'), "the town is a city:\n{all}");
        assert!(
            all.contains('P'),
            "the road over the mountain makes a pass:\n{all}"
        );
        assert!(!g.map["roads"].as_array().unwrap().is_empty());
        assert!(!g.map["canals"].as_array().unwrap().is_empty());
        assert!(
            !g.map["bridges"].as_array().unwrap().is_empty(),
            "road over the river has a bridge"
        );
        assert_eq!(g.map["geo"]["places"][0]["name"], "Testtown");
        assert_eq!(g.map["geo"]["places"][1]["name"], "Smalltown");
        assert_eq!(all.matches('c').count(), 1, "only the city:\n{all}");
        let (map, _) = ceasefire_core::scenario::load_map(&g.map.to_string()).unwrap();
        assert!(map.bridges().count() > 0);
    }

    /// R-ACAD-03/R-UI-01: railways change baked art only; no movement road is created.
    #[test]
    fn r_acad_03_railways_are_visual_and_opt_in() {
        let mut cfg = cfg();
        cfg.bake.px_per_km = 8.0;
        let bbox = BBox::parse("35.30,32.70,35.55,32.95").unwrap();
        let proj = Projection::new(bbox, cfg.earth_radius_km);
        let grid = Grid::fit(proj.size_km(), 5.0).unwrap();
        let empty = OsmData::default();
        let rails = OsmData {
            railways: vec![osm::Line {
                kind: "rail".into(),
                pts: vec![(35.31, 32.85), (35.54, 32.85)],
            }],
            ..OsmData::default()
        };
        let a = generate(&Synthetic, Some(&empty), bbox, 5.0, &cfg, &[]).unwrap();
        let b = generate(&Synthetic, Some(&rails), bbox, 5.0, &cfg, &[]).unwrap();
        assert_eq!(
            a.map, b.map,
            "railways must not affect game data, roads or bridges"
        );
        let terrain = vec![vec!["plain".to_owned(); grid.cols as usize]; grid.rows as usize];
        let textures = BTreeMap::new();
        let render = |osm: &OsmData, cfg: &Config| {
            bake::bake(&bake::BakeInput {
                map_edges: None,
                dem: &Synthetic,
                osm,
                map: &bake::HexMap {
                    terrain: terrain.clone(),
                },
                grid: &grid,
                proj: &proj,
                cities: &[],
                roads: &osm.roads,
                road_styles: &cfg.bake.roads,
                art: bake::Art {
                    terrain: &textures,
                    tree: None,
                    city: None,
                },
                cfg: &cfg.bake,
                shade: &cfg.hillshade,
            })
            .unwrap()
        };
        assert_eq!(
            render(&empty, &cfg),
            render(&rails, &cfg),
            "no rail style: existing bake unchanged"
        );
        cfg.bake.roads.push(config::RoadStyle {
            kind: "rail".into(),
            width_km: 0.15,
            color: Some("#302d29".into()),
            dash_km: Some(0.12),
        });
        let art = render(&rails, &cfg);
        assert_ne!(art, render(&empty, &cfg));
        assert_eq!(art, render(&rails, &cfg), "deterministic pixels");
    }

    #[test]
    fn bake_is_deterministic_and_paints_every_layer() {
        use osm::{Area, Line, Place};
        let mut cfg = cfg();
        cfg.bake.px_per_km = 12.0;
        let bbox = BBox::parse("35.30,32.70,36.10,33.45").unwrap();
        let proj = Projection::new(bbox, cfg.earth_radius_km);
        let grid = Grid::fit(proj.size_km(), 5.0).unwrap();
        let rows = grid.rows as usize;
        let cols = grid.cols as usize;
        let mut terrain = vec![vec!["plain".to_owned(); cols]; rows];
        terrain[2][2] = "city".into();
        let data = OsmData {
            railways: Vec::new(),
            areas: vec![
                Area {
                    terrain: "water".into(),
                    segments: square(35.52, 32.72, 35.65, 32.88),
                },
                Area {
                    terrain: format!("{}forest", bake::VEG),
                    segments: square(35.80, 33.20, 35.95, 33.35),
                },
            ],
            rivers: vec![Line {
                kind: "river".into(),
                pts: vec![(35.70, 33.44), (35.70, 32.95)],
            }],
            roads: vec![Line {
                kind: "primary".into(),
                pts: vec![(35.31, 33.10), (36.09, 33.10)],
            }],
            places: vec![Place {
                name: "Testtown".into(),
                kind: "city".into(),
                population: None,
                at: (35.40, 33.30),
            }],
        };
        let mut textures = BTreeMap::new();
        textures.insert(
            "plain".to_owned(),
            image::RgbImage::from_pixel(64, 64, image::Rgb([200, 160, 100])),
        );
        let cities = [grid.center(2, 2)];
        let run = || {
            bake::bake(&bake::BakeInput {
                map_edges: None,
                dem: &Synthetic,
                osm: &data,
                map: &bake::HexMap {
                    terrain: terrain.clone(),
                },
                grid: &grid,
                proj: &proj,
                cities: &cities,
                roads: &data.roads,
                road_styles: &cfg.bake.roads,
                art: bake::Art {
                    terrain: &textures,
                    tree: None,
                    city: None,
                },
                cfg: &cfg.bake,
                shade: &cfg.hillshade,
            })
            .unwrap()
        };
        let (a, b) = (run(), run());
        assert_eq!(
            fnv1a(a.as_raw()),
            fnv1a(b.as_raw()),
            "same inputs, same pixels"
        );
        let at = |lon: f64, lat: f64| {
            let k = proj.to_km(lon, lat);
            let p = cfg.bake.px_per_km;
            a.get_pixel((k.x * p) as u32, (k.y * p) as u32).0
        };
        let lake = at(35.585, 32.80);
        assert!(lake[2] > lake[0], "lake is blue: {lake:?}");
        let road = at(35.40, 33.10);
        assert!(road[0] > 200 && road[1] > 190, "road is light: {road:?}");
        let forest = at(35.875, 33.275);
        assert!(
            forest[1] > forest[2] && forest[0] < 150,
            "forest is green: {forest:?}"
        );
        // The pyramid ends in one tile.
        let levels = bake::pyramid(a, 64);
        let last = levels.last().unwrap();
        assert!(last.width() <= 64 && last.height() <= 64);
    }

    /// R-UI-01: a river through a forest is painted over it, and the forest
    /// keeps a tree-free band of `river_clear_hex` along the channel.
    #[test]
    fn r_ui_01_bake_river_over_forest_with_a_clear_buffer() {
        use osm::{Area, Line};
        let mut cfg = cfg();
        cfg.bake.px_per_km = 12.0;
        let bbox = BBox::parse("35.30,32.70,36.10,33.45").unwrap();
        let proj = Projection::new(bbox, cfg.earth_radius_km);
        let grid = Grid::fit(proj.size_km(), 5.0).unwrap();
        let terrain = vec![vec!["forest".to_owned(); grid.cols as usize]; grid.rows as usize];
        let data = OsmData {
            railways: Vec::new(),
            areas: vec![Area {
                terrain: format!("{}forest", bake::VEG),
                segments: square(35.40, 32.75, 35.75, 33.05),
            }],
            rivers: vec![Line {
                kind: "river".into(),
                pts: vec![(35.575, 33.10), (35.575, 32.72)],
            }],
            ..OsmData::default()
        };
        let textures = BTreeMap::new();
        let a = bake::bake(&bake::BakeInput {
            map_edges: None,
            dem: &Synthetic,
            osm: &data,
            map: &bake::HexMap { terrain },
            grid: &grid,
            proj: &proj,
            cities: &[],
            roads: &[],
            road_styles: &cfg.bake.roads,
            art: bake::Art {
                terrain: &textures,
                tree: None,
                city: None,
            },
            cfg: &cfg.bake,
            shade: &cfg.hillshade,
        })
        .unwrap();
        let p = cfg.bake.px_per_km;
        let river = proj.to_km(35.575, 32.90);
        let at = |dx_km: f64| {
            a.get_pixel(((river.x + dx_km) * p) as u32, (river.y * p) as u32)
                .0
        };
        let water = bake::rgb(&cfg.bake.water.color).unwrap();
        let on = at(0.0);
        for ch in 0..3 {
            let want = (water[ch] * 255.0).round() as i32;
            assert!(
                (i32::from(on[ch]) - want).abs() <= 2,
                "river pixel {on:?} is the water colour"
            );
        }
        // Crown pixels in a row across the river: none inside the buffer.
        let crown = bake::rgb(&cfg.bake.vegetation[0].crown_color).unwrap();
        let is_crown =
            |c: [u8; 3]| (0..3).all(|ch| (f32::from(c[ch]) / 255.0 - crown[ch]).abs() < 0.03);
        let buffer = cfg.bake.river_clear_hex * grid.radius_km * 3f64.sqrt();
        let step = 1.0 / p;
        let count = |from: f64, to: f64| {
            let mut n = 0;
            let mut d = from;
            while d < to {
                for y in -20..=20 {
                    let c = a
                        .get_pixel(
                            ((river.x + d) * p) as u32,
                            ((river.y + f64::from(y) * step) * p) as u32,
                        )
                        .0;
                    n += usize::from(is_crown(c));
                }
                d += step;
            }
            n
        };
        let rule = &cfg.bake.vegetation[0];
        let near = buffer - rule.crown_km * 1.2 - step;
        assert_eq!(count(-near, near), 0, "no trees within the buffer");
        assert!(count(buffer + 0.3, buffer + 2.0) > 0, "trees beyond it");
    }

    struct HeightBands;
    impl Elevation for HeightBands {
        fn elevation(&self, lon: f64, _: f64) -> Option<f64> {
            Some(if lon < 35.5 { 1500.0 } else { 4000.0 })
        }
    }

    /// R-ACAD-03: absolute elevation takes priority over flat relief and OSM forest.
    #[test]
    fn r_acad_03_highland_precedes_landuse() {
        let mut v: serde_json::Value =
            serde_json::from_str(repo_data::data_str("mapgen.json")).unwrap();
        v["highland"] = serde_json::json!({"min_elevation_m":3000.0,"terrain":"mountains"});
        v["osm"]["areas"] =
            serde_json::json!([{"terrain":"forest","tags":[["natural","wood"]],"min_share":0.5}]);
        let cfg = Config::from_json(&v.to_string()).unwrap();
        let bbox = BBox::parse("35.30,32.70,35.70,33.10").unwrap();
        let data = OsmData {
            railways: Vec::new(),
            areas: vec![osm::Area {
                terrain: "forest".into(),
                segments: square(35.30, 32.70, 35.70, 33.10),
            }],
            ..OsmData::default()
        };
        let a = generate(&HeightBands, Some(&data), bbox, 5.0, &cfg, &[]).unwrap();
        let rows = a.map["terrain"].as_array().unwrap();
        assert!(
            rows.iter().any(|r| r.as_str().unwrap().contains('t')),
            "forest in the valley"
        );
        assert!(
            rows.iter().all(|r| r.as_str().unwrap().ends_with('m')),
            "flat high ground stays mountain despite landuse"
        );
    }

    /// R-ACAD-03: the altitude cap clips the green ground, shadows and crowns, not just tree centres.
    #[test]
    fn r_acad_03_bake_vegetation_stays_below_its_altitude_cap() {
        let mut v: serde_json::Value =
            serde_json::from_str(repo_data::data_str("mapgen.json")).unwrap();
        v["bake"]["vegetation"][0]["max_elevation_m"] = 2800.0.into();
        let mut cfg = Config::from_json(&v.to_string()).unwrap();
        cfg.bake.px_per_km = 3.0;
        let bbox = BBox::parse("35.30,32.70,35.70,33.10").unwrap();
        let proj = Projection::new(bbox, cfg.earth_radius_km);
        let grid = Grid::fit(proj.size_km(), 5.0).unwrap();
        let map = bake::HexMap {
            terrain: vec![vec!["mountains".into(); grid.cols as usize]; grid.rows as usize],
        };
        let data = OsmData {
            railways: Vec::new(),
            areas: vec![osm::Area {
                terrain: format!("{}forest", bake::VEG),
                segments: square(35.30, 32.70, 35.70, 33.10),
            }],
            ..OsmData::default()
        };
        let textures = BTreeMap::new();
        let render = |cfg: &config::BakeConfig| {
            bake::bake(&bake::BakeInput {
                map_edges: None,
                dem: &HeightBands,
                osm: &data,
                map: &map,
                grid: &grid,
                proj: &proj,
                cities: &[],
                roads: &[],
                road_styles: &[],
                art: bake::Art {
                    terrain: &textures,
                    tree: None,
                    city: None,
                },
                cfg,
                shade: &cfg_hillshade(),
            })
            .unwrap()
        };
        let capped = render(&cfg.bake);
        let mut bare = cfg.bake.clone();
        bare.vegetation.clear();
        let bare = render(&bare);
        let mut valley_changes = 0;
        for (x, y, p) in capped.enumerate_pixels() {
            let (lon, _) = proj.to_lonlat(geo::Km {
                x: f64::from(x) / cfg.bake.px_per_km,
                y: f64::from(y) / cfg.bake.px_per_km,
            });
            if lon > 35.51 {
                assert_eq!(p, bare.get_pixel(x, y), "highland vegetation at {lon}");
            }
            if lon < 35.49 && p != bare.get_pixel(x, y) {
                valley_changes += 1;
            }
        }
        assert!(valley_changes > 100, "forest remains in the valley");
    }

    fn cfg_hillshade() -> config::HillshadeConfig {
        cfg().hillshade
    }
    /// R-UI-01: a DEM map takes its biome's texture set (map.json
    /// `geo.biome`, sprites.json `biome_terrain`); no biome or one without a
    /// set — the plain `terrain` textures.
    #[test]
    fn r_ui_01_biome_textures_of_a_dem_map() {
        let sprites = serde_json::json!({
            "terrain": {"plain": "terrain_plain"},
            "biome_terrain": {"temperate": {"plain": "terrain_farmland", "forest": "terrain_forest"}}
        });
        let map = |geo: serde_json::Value| serde_json::json!({ "geo": geo });
        let set = biome_textures(&sprites, &map(serde_json::json!({"biome": "temperate"})))
            .expect("temperate set");
        assert_eq!(set["plain"], "terrain_farmland");
        assert_eq!(set["forest"], "terrain_forest");
        assert!(biome_textures(&sprites, &map(serde_json::json!({"biome": "desert"}))).is_none());
        assert!(biome_textures(&sprites, &map(serde_json::json!({}))).is_none());
    }

    #[test]
    fn licence_text_carries_the_mandatory_notices() {
        let dem_only = license_text(&[COPERNICUS_NOTICE]);
        assert!(dem_only.contains(COPERNICUS_NOTICE), "Copernicus 6(b)");
        assert!(dem_only.contains(COPERNICUS_LIABILITY), "Copernicus 6(c)");
        assert!(!dem_only.contains("ODbL"), "no OSM, no ODbL section");
        let with_osm = license_text(&[COPERNICUS_NOTICE, OSM_NOTICE]);
        assert!(with_osm.contains("ODbL") && with_osm.contains("© OpenStreetMap contributors"));
    }
}
