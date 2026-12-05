//! R-UI-01: fingerprint of what the painted map (`mapgen bake`) takes from
//! `map.json`, so a map edited after its bake is caught (designer
//! 2026-11-30: «перепечь тайлы»).
//!
//! The bake paints, from `map.json`:
//! - the frame: `geo.bbox`, `geo.hex_km`, `width`, `height` (projection and
//!   grid);
//! - the hex terrain as the legend names it (textures, city icons on `city`
//!   hexes); a pass and a mountain both paint as `mountains`, so only the
//!   terrain id counts, not the letter;
//! - roads: with `roads_from` = `historical_roads`, the lines of that layer
//!   in use in the scenario's year (class and lon/lat points; notes and
//!   sources do not count); otherwise roads come from OSM, not from the map,
//!   and do not count.
//!
//! Relief, water, vegetation and place names come from the DEM and OSM, not
//! from `map.json`, and are not in the fingerprint.
//! The fingerprint is FNV-1a 64 over compact JSON of these parts (`serde_json`
//! with sorted keys), as 16 hex digits.

use serde_json::{json, Value};

use crate::error::RuleError;

/// `tiles.json` key of the fingerprint.
pub const TILES_KEY: &str = "map_fnv1a64";

/// R-UI-01: an independent fingerprint lets older tiles retain their original
/// terrain check. Only a bake can attest which rule roads it painted.
pub const RULE_ROADS_KEY: &str = "rule_roads_fnv1a64";

pub fn rule_roads_fingerprint(map: &crate::map::HexMap) -> String {
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for (kind, edge) in map
        .roads()
        .map(|edge| (0, edge))
        .chain(map.tracks().map(|edge| (1, edge)))
    {
        let (a, b) = edge.hexes();
        for byte in [kind]
            .into_iter()
            .chain([a.q, a.r, b.q, b.r].into_iter().flat_map(i32::to_le_bytes))
        {
            hash = (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
        }
    }
    format!("{hash:016x}")
}

/// The fingerprint of `map.json`'s painted parts; `year` — the scenario's
/// start year (which historical roads are in use).
pub fn art_fingerprint(map_json: &str, year: Option<i64>) -> Result<String, RuleError> {
    let map: Value = serde_json::from_str(map_json)
        .map_err(|e| RuleError::InvalidData(format!("map.json: {e}")))?;
    let bad = |what: &str| RuleError::InvalidData(format!("map.json: {what}"));
    let legend = map["legend"].as_object().ok_or_else(|| bad("no legend"))?;
    let mut terrain = Vec::new();
    for row in map["terrain"].as_array().ok_or_else(|| bad("no terrain"))? {
        let mut ids = Vec::new();
        for ch in row.as_str().ok_or_else(|| bad("terrain row"))?.chars() {
            let id = legend
                .get(&ch.to_string())
                .and_then(|l| l["terrain"].as_str())
                .ok_or_else(|| bad(&format!("unknown terrain character '{ch}'")))?;
            ids.push(id);
        }
        terrain.push(ids);
    }
    let roads = if map["roads_from"].as_str() == Some("historical_roads") {
        let mut lines = Vec::new();
        for r in map["historical_roads"].as_array().into_iter().flatten() {
            let in_use = year.is_none_or(|y| {
                r["from"].as_i64().is_none_or(|f| f <= y) && r["to"].as_i64().is_none_or(|t| y <= t)
            });
            if !in_use {
                continue;
            }
            let pts: Vec<Value> = r["pts"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|p| json!([p[0], p[1]]))
                .collect();
            lines.push(json!({"class": r["class"], "pts": pts}));
        }
        json!({"historical": lines})
    } else {
        Value::Null
    };
    let mut parts = json!({
        "bbox": map["geo"]["bbox"],
        "hex_km": map["geo"]["hex_km"],
        "width": map["width"],
        "height": map["height"],
        "terrain": terrain,
        "roads": roads,
    });
    for key in ["rivers", "rails"] {
        if map[key].as_array().is_some_and(|layer| !layer.is_empty()) {
            parts[key] = map[key].clone();
        }
    }
    let text = serde_json::to_string(&parts).map_err(|e| bad(&e.to_string()))?;
    let h = text.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    });
    Ok(format!("{h:016x}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn map(terrain: &str, extra: &str) -> String {
        format!(
            r#"{{"geo": {{"bbox": [0, 0, 1, 1], "hex_km": 10}}, "width": 2, "height": 1,
                "legend": {{"p": {{"terrain": "plain"}}, "m": {{"terrain": "mountains"}}, "P": {{"terrain": "mountains"}}}},
                "terrain": ["{terrain}"] {extra}}}"#
        )
    }

    #[test]
    fn r_ui_01_rule_road_hash_uses_hex_sides_and_road_class() {
        use crate::{hex::Hex, map::HexMap};

        let a = Hex::new(0, 0);
        let b = Hex::new(1, 0);
        let mut map = HexMap::default();
        let empty = rule_roads_fingerprint(&map);
        map.add_road(a, b).unwrap();
        let road = rule_roads_fingerprint(&map);
        map.add_road(b, a).unwrap();
        assert_eq!(rule_roads_fingerprint(&map), road);
        let mut track = HexMap::default();
        track.add_track(a, b).unwrap();
        assert_ne!(empty, road);
        assert_ne!(rule_roads_fingerprint(&track), road);
    }

    /// R-UI-01: terrain and the historical roads of the year change the
    /// fingerprint; pass letters, notes and other years' roads do not.
    #[test]
    fn r_ui_01_fingerprint_follows_what_is_painted() {
        let base = art_fingerprint(&map("pm", ""), Some(1967)).expect("hash");
        assert_eq!(base.len(), 16);
        assert_eq!(
            art_fingerprint(&map("pP", ""), Some(1967)).expect("hash"),
            base
        );
        assert_ne!(
            art_fingerprint(&map("pp", ""), Some(1967)).expect("hash"),
            base
        );
        let road = |note: &str, from: i64| {
            map(
                "pm",
                &format!(
                    r#", "roads_from": "historical_roads", "historical_roads": [
                       {{"id": "a", "class": "primary", "note": "{note}", "from": {from}, "pts": [[0.1, 0.2, "x"], [0.3, 0.4, ""]]}}]"#
                ),
            )
        };
        let with = art_fingerprint(&road("n1", 1950), Some(1967)).expect("hash");
        assert_ne!(with, base);
        assert_eq!(
            art_fingerprint(&road("n2", 1950), Some(1967)).expect("hash"),
            with
        );
        // A road built after the scenario's year is not painted.
        let later = art_fingerprint(&road("n1", 1970), Some(1967)).expect("hash");
        assert_ne!(later, with);
        for layer in [
            r#", "rivers": [{"a":[0,0],"b":[1,0],"rank":"stream"}]"#,
            r#", "rails": [[[0,0],[1,0]]]"#,
        ] {
            assert_ne!(
                art_fingerprint(&map("pm", layer), Some(1967)).expect("hash"),
                base
            );
        }
        assert_eq!(
            art_fingerprint(&map("pm", r#", "rivers": [], "rails": []"#), Some(1967))
                .expect("hash"),
            base
        );
        // OSM roads (no `roads_from`) are not map data: road sides do not count.
        assert_eq!(
            art_fingerprint(&map("pm", r#", "roads": [[[0, 0], [1, 0]]]"#), Some(1967))
                .expect("hash"),
            base
        );
    }
}
