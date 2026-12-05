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

impl RoadGaps {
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
}
