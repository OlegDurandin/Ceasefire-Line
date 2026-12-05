//! R-UI-01: paint just the rule road sides absent from the source linework.

use std::collections::BTreeSet;

use ceasefire_core::{map::HexMap, scenario::axial_to_offset};

use crate::{
    config::{BakeConfig, RoadStyle},
    features::{road_edges, Off},
    geo::{Grid, Projection},
    osm::Line,
};

pub struct RoadGaps {
    pub roads: Vec<[Off; 2]>,
    pub tracks: Vec<[Off; 2]>,
    /// Painted sides without a rule road or track (the audit reports them).
    pub unruled: Vec<[Off; 2]>,
}

pub fn missing(
    grid: &Grid,
    proj: &Projection,
    map: &HexMap,
    lines: &[Line],
    styles: &[RoadStyle],
) -> RoadGaps {
    let painted: Vec<_> = lines
        .iter()
        .filter(|line| styles.iter().any(|style| style.kind == line.kind))
        .cloned()
        .collect();
    let covered = road_edges(grid, proj, &painted);
    let to_offset = |e: ceasefire_core::hex::HexEdge| {
        let (a, b) = e.hexes();
        let mut side = [axial_to_offset(a), axial_to_offset(b)];
        side.sort_unstable();
        side
    };
    let in_grid = |side: &[Off; 2]| {
        side.iter().all(|[col, row]| {
            (0..grid.cols as i32).contains(col) && (0..grid.rows as i32).contains(row)
        })
    };
    let roads: BTreeSet<_> = map.roads().map(to_offset).filter(in_grid).collect();
    let tracks: BTreeSet<_> = map.tracks().map(to_offset).filter(in_grid).collect();
    RoadGaps {
        roads: roads.difference(&covered).copied().collect(),
        tracks: tracks
            .difference(&covered)
            .filter(|side| !roads.contains(*side))
            .copied()
            .collect(),
        unruled: covered
            .iter()
            .filter(|side| !roads.contains(*side) && !tracks.contains(*side))
            .copied()
            .collect(),
    }
}

/// R-UI-01: how a painted line crosses the side `[a, b]` (for `road-audit
/// --edges`). `depth_a`/`depth_b` — the line's closest approach to each hex
/// centre in corner radii R (0 — through the centre, ~1 — only a corner);
/// `cross` — where it crosses the shared side, 0 at its middle, 1 at a corner.
pub struct SideCrossing {
    pub kind: String,
    pub depth_a: f64,
    pub depth_b: f64,
    pub cross: Option<f64>,
}

pub fn side_crossings(
    grid: &Grid,
    proj: &Projection,
    side: &[Off; 2],
    lines: &[Line],
) -> Vec<SideCrossing> {
    let [a, b] = *side;
    let (ca, cb) = (
        grid.center(a[0] as u32, a[1] as u32),
        grid.center(b[0] as u32, b[1] as u32),
    );
    let mid = crate::geo::Km {
        x: (ca.x + cb.x) / 2.0,
        y: (ca.y + cb.y) / 2.0,
    };
    let r = grid.radius_km;
    let dist = |p: crate::geo::Km, c: crate::geo::Km| (p.x - c.x).hypot(p.y - c.y) / r;
    let mut out = Vec::new();
    for line in lines {
        if !road_edges(grid, proj, std::slice::from_ref(line)).contains(side) {
            continue;
        }
        let km: Vec<_> = line
            .pts
            .iter()
            .map(|&(lon, lat)| proj.to_km(lon, lat))
            .collect();
        let pts = crate::features::densify(&km, r / 40.0);
        let (mut depth_a, mut depth_b, mut cross) = (f64::MAX, f64::MAX, None::<f64>);
        let mut prev: Option<(Option<Off>, crate::geo::Km)> = None;
        for p in pts {
            let h = crate::features::hex_at(grid, p);
            if h == Some(a) {
                depth_a = depth_a.min(dist(p, ca));
            }
            if h == Some(b) {
                depth_b = depth_b.min(dist(p, cb));
            }
            if let Some((ph, pp)) = prev {
                if (ph == Some(a) && h == Some(b)) || (ph == Some(b) && h == Some(a)) {
                    let x = crate::geo::Km {
                        x: (pp.x + p.x) / 2.0,
                        y: (pp.y + p.y) / 2.0,
                    };
                    let off = dist(x, mid) * 2.0;
                    cross = Some(cross.map_or(off, |c: f64| c.min(off)));
                }
            }
            prev = Some((h, p));
        }
        out.push(SideCrossing {
            kind: line.kind.clone(),
            depth_a,
            depth_b,
            cross,
        });
    }
    out
}

/// tiles.json key of the road audit: sides where the rule roads and the
/// drawn linework differ (before the fallback), and the rule roads they were
/// compared with. `sim check-data` warns about those not in the profile's
/// `bake.road_exceptions`.
pub const AUDIT_KEY: &str = "road_audit";

/// A side as `"col,row/col,row"` (canonical order), as in the audit record.
pub fn side_key(side: &[Off; 2]) -> String {
    let mut s = *side;
    s.sort_unstable();
    let [[c1, r1], [c2, r2]] = s;
    format!("{c1},{r1}/{c2},{r2}")
}

impl RoadGaps {
    /// Gaps without the profile's known exceptions of map `scenario`, and
    /// how many sides the exceptions took out.
    pub fn except(&self, cfg: &BakeConfig, scenario: &str) -> (RoadGaps, usize) {
        use crate::config::ExceptionKind as K;
        let keep = |sides: &[[Off; 2]], kind| {
            let ex = cfg.exceptions_for(scenario, kind);
            sides
                .iter()
                .filter(|s| !ex.contains(s))
                .copied()
                .collect::<Vec<_>>()
        };
        let kept = RoadGaps {
            roads: keep(&self.roads, K::Road),
            tracks: keep(&self.tracks, K::Track),
            unruled: keep(&self.unruled, K::Unruled),
        };
        let total = |g: &RoadGaps| g.roads.len() + g.tracks.len() + g.unruled.len();
        let excepted = total(self) - total(&kept);
        (kept, excepted)
    }

    /// The tiles.json record ([`AUDIT_KEY`]) of these (raw) gaps.
    pub fn record(&self, rule_roads_hash: &str) -> serde_json::Value {
        let s = |sides: &[[Off; 2]]| sides.iter().map(side_key).collect::<Vec<_>>();
        serde_json::json!({
            "_comment": "mapgen road-audit / bake (R-UI-01): sides \"col,row/col,row\" where map.json rule roads and the drawn linework differ, before the fallback; known ones are bake.road_exceptions of the profile",
            "rule_roads_fnv1a64": rule_roads_hash,
            "missing_roads": s(&self.roads),
            "missing_tracks": s(&self.tracks),
            "unruled": s(&self.unruled),
        })
    }

    pub fn add_to(
        &self,
        grid: &Grid,
        proj: &Projection,
        lines: &mut Vec<Line>,
        styles: &mut Vec<RoadStyle>,
        config: &BakeConfig,
    ) {
        for (edges, kind, template, dash) in [
            (&self.roads, "rule_road", "secondary", None),
            (&self.tracks, "rule_track", "track", Some(0.18)),
        ] {
            if edges.is_empty() {
                continue;
            }
            let default = RoadStyle {
                kind: kind.to_owned(),
                width_km: 0.075,
                color: None,
                dash_km: dash,
            };
            let mut style = config
                .historical_roads
                .iter()
                .find(|style| style.kind == template)
                .cloned()
                .unwrap_or(default);
            style.kind = kind.to_owned();
            styles.insert(0, style);
            for edge in edges {
                let pts = edge
                    .iter()
                    .map(|&[col, row]| proj.to_lonlat(grid.center(col as u32, row as u32)))
                    .collect();
                lines.push(Line {
                    kind: kind.to_owned(),
                    pts,
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use ceasefire_core::scenario::offset_to_axial;

    use super::*;
    use crate::geo::BBox;

    #[test]
    fn r_ui_01_only_missing_rule_roads_get_fallback_lines() {
        let config =
            crate::config::Config::from_json(crate::repo_data::data_str("mapgen.json")).unwrap();
        let projection =
            Projection::new(BBox::parse("35,32,36,33").unwrap(), config.earth_radius_km);
        let grid = Grid::fit(projection.size_km(), 5.0).unwrap();
        let projection_line = |hexes: [Off; 2], kind: &str| Line {
            kind: kind.to_owned(),
            pts: hexes
                .into_iter()
                .map(|[c, r]| projection.to_lonlat(grid.center(c as u32, r as u32)))
                .collect(),
        };
        let printed = [[1, 1], [1, 2]];
        let fallback = [[2, 1], [2, 2]];
        let track = [[3, 1], [3, 2]];
        let mut lines = vec![
            projection_line(printed, "primary"),
            projection_line(fallback, "unpainted"),
        ];
        let mut map = HexMap::default();
        for [a, b] in [printed, fallback] {
            map.add_road(offset_to_axial(a), offset_to_axial(b))
                .unwrap();
        }
        let [a, b] = track;
        map.add_track(offset_to_axial(a), offset_to_axial(b))
            .unwrap();
        let mut styles = config.bake.roads.clone();
        let gaps = missing(&grid, &projection, &map, &lines, &styles);
        assert_eq!(gaps.roads, [fallback]);
        assert_eq!(gaps.tracks, [track]);
        assert!(gaps.unruled.is_empty());
        gaps.add_to(&grid, &projection, &mut lines, &mut styles, &config.bake);
        assert_eq!(lines.len(), 4);
        assert_eq!(lines[2].kind, "rule_road");
        assert_eq!(lines[3].kind, "rule_track");
        let covered = missing(&grid, &projection, &map, &lines, &styles);
        assert!(covered.roads.is_empty() && covered.tracks.is_empty());
    }

    /// Designer 2026-12-05: a known exception is neither counted nor painted
    /// by the fallback; the audit record keeps the raw gaps.
    #[test]
    fn r_ui_01_known_exceptions_are_not_counted() {
        use crate::config::{ExceptionKind, RoadException};
        let mut config =
            crate::config::Config::from_json(crate::repo_data::data_str("mapgen.json")).unwrap();
        let gaps = RoadGaps {
            roads: vec![[[2, 1], [2, 2]], [[4, 1], [4, 2]]],
            tracks: vec![[[3, 1], [3, 2]]],
            unruled: vec![[[1, 1], [1, 2]]],
        };
        for (scenario, side, kind) in [
            ("m", [[2, 2], [2, 1]], ExceptionKind::Road),
            ("m", [[1, 1], [1, 2]], ExceptionKind::Unruled),
            // Another map, or the same side of another kind: not taken out.
            ("other", [[4, 1], [4, 2]], ExceptionKind::Road),
            ("m", [[3, 1], [3, 2]], ExceptionKind::Road),
        ] {
            config.bake.road_exceptions.push(RoadException {
                scenario: scenario.to_owned(),
                side,
                kind,
                note: String::new(),
            });
        }
        let (kept, excepted) = gaps.except(&config.bake, "m");
        assert_eq!(excepted, 2);
        assert_eq!(kept.roads, [[[4, 1], [4, 2]]]);
        assert_eq!(kept.tracks, [[[3, 1], [3, 2]]]);
        assert!(kept.unruled.is_empty());
        let record = gaps.record("h");
        assert_eq!(record["rule_roads_fnv1a64"], "h");
        assert_eq!(record["missing_roads"][0], "2,1/2,2");
        assert_eq!(record["unruled"][0], "1,1/1,2");
        assert_eq!(side_key(&[[2, 2], [2, 1]]), "2,1/2,2");
    }
}
