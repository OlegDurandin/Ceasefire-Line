//! `sim build-scenario [--data DIR] [--check] [ID ...]`: assembles a scenario
//! from another one (designer 2026-11-30: «Синай-67» is cut out of «Шестидневной
//! войны», the orders of battle and the map have one source).
//!
//! `data/scenarios/<id>/build.json` holds the build spec and the scenario's
//! own parts:
//! - `source` — the scenario to cut from; `rect` {`col`, `row`, `cols`,
//!   `rows`} — the cut-out in the source's offset coordinates; hex [c, r] of
//!   the source becomes [c − col, r − row] (odd-q stays odd-q while `col` is
//!   even);
//! - `scenario` and `map` — the two files as written, field by field; a field
//!   whose value is the string `"$source"` is taken from the source (see
//!   [`scenario_field`] and [`map_field`]), every other field is the
//!   scenario's own;
//! - `units` — which units: `nations` (ground units standing in the cut-out,
//!   units at an off-map base, keeping their hex) and `overrides`
//!   [{`class`, `hex` (source), `offmap_base`?, `drop`?}] — each matches
//!   exactly one source unit of those nations, which is taken even outside
//!   the cut-out; `offmap_base` moves it to that base (hex [0, 0]),
//!   `drop` removes keys;
//! - `map_parts` — `exclude` {layer: [sides in source coordinates]},
//!   `historical_roads` {`ids`, `note_suffix`}, `crossing_sources`
//!   {`names`, `drop`, `key_order` — these keys first, in this order}.
//!
//! Without `--check` it writes `scenario.json` and `map.json`; with
//! `--check` it only compares them (`sim check-data` runs the check too).
//! Painted tiles and the hillshade are not cut: the source's are baked from
//! another DEM projection and hillshade scale, so they stay as baked.

use std::fs;
use std::path::{Path, PathBuf};

use crate::ojson::{self, J};

pub struct Options {
    data: PathBuf,
    check: bool,
    ids: Vec<String>,
}

pub fn parse_options(args: &[String]) -> Result<Options, String> {
    let mut o = Options {
        data: PathBuf::from("data"),
        check: false,
        ids: Vec::new(),
    };
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--data" => {
                o.data = PathBuf::from(it.next().ok_or("missing value for --data")?);
            }
            "--check" => o.check = true,
            s if s.starts_with("--") => return Err(format!("unknown option {s}")),
            id => o.ids.push(id.to_owned()),
        }
    }
    Ok(o)
}

pub fn run(o: &Options) -> Result<(), String> {
    let ids = if o.ids.is_empty() {
        built_scenarios(&o.data)?
    } else {
        o.ids.clone()
    };
    for id in &ids {
        let built = build(&o.data, id)?;
        let dir = o.data.join("scenarios").join(id);
        if o.check {
            check(&dir, id, &built)?;
            println!("{id}: up to date with {}", built.source);
        } else {
            for (name, text) in built.files() {
                fs::write(dir.join(name), text).map_err(|e| format!("{id}/{name}: {e}"))?;
            }
            println!("{id}: built from {}", built.source);
        }
    }
    Ok(())
}

/// Scenario folders with a `build.json`, sorted.
pub fn built_scenarios(data: &Path) -> Result<Vec<String>, String> {
    let dir = data.join("scenarios");
    let mut ids: Vec<String> = fs::read_dir(&dir)
        .map_err(|e| format!("{}: {e}", dir.display()))?
        .filter_map(|e| e.ok())
        .filter(|e| e.path().join("build.json").is_file())
        .filter_map(|e| e.file_name().into_string().ok())
        .collect();
    ids.sort();
    Ok(ids)
}

/// `--check`: the files on disk are what the build writes.
pub fn check(dir: &Path, id: &str, built: &Built) -> Result<(), String> {
    for (name, text) in built.files() {
        let disk = fs::read_to_string(dir.join(name)).map_err(|e| format!("{id}/{name}: {e}"))?;
        if let Some(d) = first_difference(&disk, text) {
            return Err(format!(
                "{id}/{name} differs from the build out of {} ({d}); \
                 edit {}/ or {id}/build.json and run `cargo run -p sim -- build-scenario {id}`",
                built.source, built.source
            ));
        }
    }
    Ok(())
}

fn first_difference(disk: &str, built: &str) -> Option<String> {
    if disk == built {
        return None;
    }
    let (a, b): (Vec<&str>, Vec<&str>) = (disk.lines().collect(), built.lines().collect());
    let n = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let show =
        |l: Option<&&str>| l.map_or("<end>".to_owned(), |s| s.trim().chars().take(100).collect());
    Some(format!(
        "line {}: file `{}`, build `{}`",
        n + 1,
        show(a.get(n)),
        show(b.get(n))
    ))
}

pub struct Built {
    pub source: String,
    pub scenario: String,
    pub map: String,
}

impl Built {
    fn files(&self) -> [(&'static str, &String); 2] {
        [("scenario.json", &self.scenario), ("map.json", &self.map)]
    }
}

fn read(path: &Path) -> Result<J, String> {
    let text = fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    ojson::parse(&text).map_err(|e| format!("{}: {e}", path.display()))
}

/// Builds scenario `id` from its `build.json`.
pub fn build(data: &Path, id: &str) -> Result<Built, String> {
    let dir = data.join("scenarios");
    let spec = read(&dir.join(id).join("build.json"))?;
    let source = spec
        .get("source")
        .and_then(J::as_str)
        .ok_or(format!("{id}/build.json: `source` missing"))?;
    let src = Source {
        scenario: read(&dir.join(&source).join("scenario.json"))?,
        map: read(&dir.join(&source).join("map.json"))?,
    };
    let (scenario, map) = assemble(&spec, &src).map_err(|e| format!("{id}/build.json: {e}"))?;
    Ok(Built {
        source,
        scenario: scenario.pretty(),
        map: map.pretty(),
    })
}

struct Source {
    scenario: J,
    map: J,
}

#[derive(Clone, Copy)]
struct Rect {
    col: i64,
    row: i64,
    cols: i64,
    rows: i64,
}

impl Rect {
    fn inside(&self, (c, r): (i64, i64)) -> bool {
        (self.col..self.col + self.cols).contains(&c)
            && (self.row..self.row + self.rows).contains(&r)
    }

    fn shift(&self, (c, r): (i64, i64)) -> J {
        J::hex(c - self.col, r - self.row)
    }
}

const FROM_SOURCE: &str = "\"$source\"";

fn assemble(spec: &J, src: &Source) -> Result<(J, J), String> {
    let r = spec.get("rect").ok_or("`rect` missing")?;
    let num = |k: &str| {
        r.get(k)
            .and_then(J::as_i64)
            .ok_or(format!("`rect.{k}` missing"))
    };
    let rect = Rect {
        col: num("col")?,
        row: num("row")?,
        cols: num("cols")?,
        rows: num("rows")?,
    };
    // Odd-q offset rows: an odd column shift would move half-rows.
    if rect.col % 2 != 0 {
        return Err("`rect.col` must be even (odd-q offset coordinates)".into());
    }
    let none = J::Obj(Vec::new());
    let units = spec.get("units").unwrap_or(&none);
    let parts = spec.get("map_parts").unwrap_or(&none);
    let fill = |template: &str, f: &dyn Fn(&str) -> Result<J, String>| -> Result<J, String> {
        let J::Obj(fields) = spec.get(template).ok_or(format!("`{template}` missing"))? else {
            return Err(format!("`{template}` is not an object"));
        };
        let mut out = Vec::with_capacity(fields.len());
        for (k, v) in fields {
            let v = match v {
                J::Scalar(s) if s == FROM_SOURCE => {
                    f(k).map_err(|e| format!("{template}.{k}: {e}"))?
                }
                v => v.clone(),
            };
            out.push((k.clone(), v));
        }
        Ok(J::Obj(out))
    };
    let scenario = fill("scenario", &|k| {
        scenario_field(k, &src.scenario, rect, units)
    })?;
    let map = fill("map", &|k| map_field(k, &src.map, rect, parts))?;
    Ok((scenario, map))
}

fn field<'a>(v: &'a J, k: &str) -> Result<&'a J, String> {
    v.get(k).ok_or(format!("the source has no `{k}`"))
}

fn list<'a>(v: &'a J, k: &str) -> Result<&'a Vec<J>, String> {
    field(v, k)?
        .as_array()
        .ok_or(format!("source `{k}` is not a list"))
}

/// Objects with a `hex` inside the cut-out, hex shifted, in source order.
fn hexed_objects(items: &[J], rect: Rect) -> Vec<J> {
    items
        .iter()
        .filter_map(|x| {
            let h = x.get("hex")?.as_hex()?;
            rect.inside(h).then(|| {
                let mut y = x.clone();
                y.set("hex", rect.shift(h));
                y
            })
        })
        .collect()
}

/// A scenario field taken from the source: `sources`, `cities` (in the
/// cut-out) and `units`.
fn scenario_field(k: &str, src: &J, rect: Rect, spec: &J) -> Result<J, String> {
    match k {
        "sources" | "cities" => Ok(J::Arr(hexed_objects(list(src, k)?, rect))),
        "units" => units(list(src, k)?, rect, spec),
        _ => Err("no rule to take it from the source".into()),
    }
}

fn units(all: &[J], rect: Rect, spec: &J) -> Result<J, String> {
    let nations: Vec<String> = spec
        .get("nations")
        .and_then(J::as_array)
        .ok_or("`units.nations` missing")?
        .iter()
        .filter_map(J::as_str)
        .collect();
    let empty = Vec::new();
    let overrides = spec
        .get("overrides")
        .and_then(J::as_array)
        .unwrap_or(&empty);
    let of_nations: Vec<(usize, &J)> = all
        .iter()
        .enumerate()
        .filter(|(_, u)| {
            u.get("nation")
                .and_then(J::as_str)
                .is_some_and(|n| nations.contains(&n))
        })
        .collect();
    // Each override matches exactly one unit (class and source hex).
    let mut matched: Vec<Option<&J>> = vec![None; all.len()];
    for o in overrides {
        let class = o
            .get("class")
            .and_then(J::as_str)
            .ok_or("override without `class`")?;
        let hex = o
            .get("hex")
            .and_then(J::as_hex)
            .ok_or("override without `hex`")?;
        let hits: Vec<usize> = of_nations
            .iter()
            .filter(|(_, u)| {
                u.get("class").and_then(J::as_str).as_deref() == Some(class.as_str())
                    && u.get("hex").and_then(J::as_hex) == Some(hex)
            })
            .map(|&(i, _)| i)
            .collect();
        match hits.as_slice() {
            [i] if matched[*i].is_none() => matched[*i] = Some(o),
            [_] => return Err(format!("two overrides for {class} at {hex:?}")),
            _ => {
                return Err(format!(
                    "override {class} at {hex:?} matches {} units of {nations:?}",
                    hits.len()
                ))
            }
        }
    }
    let mut out = Vec::new();
    for (i, u) in of_nations {
        let hex = u
            .get("hex")
            .and_then(J::as_hex)
            .ok_or("unit without `hex`")?;
        let offmap = u.get("offmap_base").is_some();
        if !(offmap || rect.inside(hex) || matched[i].is_some()) {
            continue;
        }
        let mut u = u.clone();
        if !offmap && rect.inside(hex) {
            u.set("hex", rect.shift(hex));
        }
        if let Some(o) = matched[i] {
            if let Some(base) = o.get("offmap_base") {
                u.set("hex", J::hex(0, 0));
                u.set_after("nation", "offmap_base", base.clone());
            } else if !offmap && !rect.inside(hex) {
                return Err(format!(
                    "unit {hex:?} is outside the cut-out: give it an `offmap_base`"
                ));
            }
            for k in o.get("drop").and_then(J::as_array).unwrap_or(&empty) {
                let k = k.as_str().ok_or("`drop` takes key names")?;
                u.remove(&k);
            }
        }
        out.push(u);
    }
    Ok(J::Arr(out))
}

/// A map field taken from the source.
fn map_field(k: &str, src: &J, rect: Rect, parts: &J) -> Result<J, String> {
    match k {
        "width" => Ok(J::int(rect.cols)),
        "height" => Ok(J::int(rect.rows)),
        // Row strings of the grid.
        "terrain" | "control" | "nations" => {
            let rows = list(src, k)?;
            let mut out = Vec::new();
            for r in rect.row..rect.row + rect.rows {
                let line = rows
                    .get(r as usize)
                    .and_then(J::as_str)
                    .ok_or(format!("source `{k}` has no row {r}"))?;
                let cut: String = line
                    .chars()
                    .skip(rect.col as usize)
                    .take(rect.cols as usize)
                    .collect();
                if cut.chars().count() != rect.cols as usize {
                    return Err(format!("source `{k}` row {r} is too short"));
                }
                out.push(J::str(&cut));
            }
            Ok(J::Arr(out))
        }
        "legend" | "control_legend" | "nation_legend" | "roads_from" => Ok(field(src, k)?.clone()),
        // Hex sides with both hexes in the cut-out, minus `exclude`.
        "roads" | "tracks" | "canals" | "bridges" | "ferries" => {
            let exclude: Vec<Vec<(i64, i64)>> = parts
                .get("exclude")
                .and_then(|e| e.get(k))
                .and_then(J::as_array)
                .map(|a| a.iter().filter_map(side).collect())
                .unwrap_or_default();
            let mut used = vec![false; exclude.len()];
            let mut out = Vec::new();
            for s in list(src, k)? {
                let h = side(s).ok_or(format!("bad side in source `{k}`"))?;
                if !h.iter().all(|&x| rect.inside(x)) {
                    continue;
                }
                if let Some(i) = exclude.iter().position(|e| same_side(e, &h)) {
                    used[i] = true;
                    continue;
                }
                out.push(J::Arr(h.iter().map(|&x| rect.shift(x)).collect()));
            }
            if let Some(i) = used.iter().position(|u| !u) {
                return Err(format!(
                    "excluded side {:?} is not in the cut-out",
                    exclude[i]
                ));
            }
            Ok(J::Arr(out))
        }
        "airfields" => Ok(J::Arr(
            list(src, k)?
                .iter()
                .filter_map(J::as_hex)
                .filter(|&h| rect.inside(h))
                .map(|h| rect.shift(h))
                .collect(),
        )),
        "airfield_sources" => Ok(J::Arr(hexed_objects(list(src, k)?, rect))),
        "historical_roads" => {
            let p = parts.get(k).ok_or("`map_parts.historical_roads` missing")?;
            let ids = names(p, "ids")?;
            let suffix = p.get("note_suffix").and_then(J::as_str).unwrap_or_default();
            let roads = list(src, k)?;
            let mut out = Vec::new();
            for id in &ids {
                let mut r = roads
                    .iter()
                    .find(|r| r.get("id").and_then(J::as_str).as_deref() == Some(id))
                    .ok_or(format!("road {id} not in the source"))?
                    .clone();
                if let Some(note) = r.get("note").and_then(J::as_str) {
                    if let Some(own) = note.strip_suffix(suffix.as_str()) {
                        r.set("note", J::str(own));
                    }
                }
                out.push(r);
            }
            Ok(J::Arr(out))
        }
        "crossing_sources" => {
            let p = parts.get(k).ok_or("`map_parts.crossing_sources` missing")?;
            let wanted = names(p, "names")?;
            let drop = names(p, "drop").unwrap_or_default();
            let order = names(p, "key_order").unwrap_or_default();
            let mut out = Vec::new();
            for name in &wanted {
                let mut c = list(src, k)?
                    .iter()
                    .find(|c| c.get("name").and_then(J::as_str).as_deref() == Some(name))
                    .ok_or(format!("crossing {name} not in the source"))?
                    .clone();
                for d in &drop {
                    c.remove(d);
                }
                c.order(&order);
                if let Some(sides) = c.get("sides").and_then(J::as_array) {
                    let mut moved = Vec::new();
                    for s in sides {
                        let h = side(s).ok_or(format!("crossing {name}: bad side"))?;
                        if !h.iter().all(|&x| rect.inside(x)) {
                            return Err(format!("crossing {name}: side outside the cut-out"));
                        }
                        moved.push(J::Arr(h.iter().map(|&x| rect.shift(x)).collect()));
                    }
                    c.set("sides", J::Arr(moved));
                }
                out.push(c);
            }
            Ok(J::Arr(out))
        }
        _ => Err("no rule to take it from the source".into()),
    }
}

fn names(p: &J, k: &str) -> Result<Vec<String>, String> {
    Ok(p.get(k)
        .and_then(J::as_array)
        .ok_or(format!("`{k}` missing"))?
        .iter()
        .filter_map(J::as_str)
        .collect())
}

fn side(s: &J) -> Option<Vec<(i64, i64)>> {
    let a = s.as_array()?;
    let h: Vec<(i64, i64)> = a.iter().filter_map(J::as_hex).collect();
    (h.len() == 2 && a.len() == 2).then_some(h)
}

fn same_side(a: &[(i64, i64)], b: &[(i64, i64)]) -> bool {
    (a[0] == b[0] && a[1] == b[1]) || (a[0] == b[1] && a[1] == b[0])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn data_root() -> PathBuf {
        PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").expect("cargo sets CARGO_MANIFEST_DIR"))
            .join("../../data")
    }

    /// The order-preserving reader prints the build's source files back
    /// byte for byte (2-space layout; the build relies on it).
    #[test]
    fn source_files_round_trip() {
        let dir = data_root().join("scenarios").join("sixday67");
        for name in ["scenario.json", "map.json"] {
            let p = dir.join(name);
            let text = fs::read_to_string(&p).expect("read");
            let v = ojson::parse(&text).expect("parse");
            assert!(v.pretty() == text, "{} does not round-trip", p.display());
        }
    }

    /// Designer 2026-11-30: «Синай-67» is the cut-out of «Шестидневной войны»
    /// and its files are exactly the build (also `sim check-data`).
    #[test]
    fn sinai67_is_built_from_sixday67() {
        let data = data_root();
        assert_eq!(
            built_scenarios(&data).expect("list"),
            vec!["sinai67".to_owned()]
        );
        let built = build(&data, "sinai67").expect("build");
        assert_eq!(built.source, "sixday67");
        check(&data.join("scenarios").join("sinai67"), "sinai67", &built).expect("up to date");
    }

    fn spec(units: &str, parts: &str) -> J {
        ojson::parse(&format!(
            r#"{{"source": "s", "rect": {{"col": 0, "row": 2, "cols": 2, "rows": 2}},
               "units": {units}, "map_parts": {parts},
               "scenario": {{"id": "t", "units": "$source", "sources": "$source"}},
               "map": {{"width": "$source", "height": "$source", "terrain": "$source", "roads": "$source", "labels": []}}}}"#
        ))
        .expect("spec")
    }

    fn source() -> Source {
        Source {
            scenario: ojson::parse(
                r#"{"sources": [{"hex": [0, 1], "value": 5}, {"hex": [1, 3], "value": 8}],
                    "units": [
                      {"class": "tank", "hex": [1, 2], "nation": "a", "name": "in"},
                      {"class": "tank", "hex": [5, 0], "nation": "a", "name": "out"},
                      {"class": "tank", "hex": [0, 3], "nation": "b", "name": "other nation"},
                      {"class": "fighter", "hex": [0, 0], "nation": "a", "offmap_base": "x", "name": "offmap"},
                      {"class": "fighter", "hex": [4, 4], "nation": "a", "name": "air", "_comment": "c"}
                    ]}"#,
            )
            .expect("scenario"),
            map: ojson::parse(
                r#"{"terrain": ["aaa", "bbb", "cde", "fgh"],
                    "roads": [[[0, 2], [1, 2]], [[0, 3], [1, 2]], [[1, 1], [1, 2]]]}"#,
            )
            .expect("map"),
        }
    }

    #[test]
    fn cut_shift_select_and_override() {
        let s = spec(
            r#"{"nations": ["a"], "overrides": [{"class": "fighter", "hex": [4, 4], "offmap_base": "home", "drop": ["_comment"]}]}"#,
            r#"{"exclude": {"roads": [[[1, 2], [0, 3]]]}}"#,
        );
        let (sc, map) = assemble(&s, &source()).expect("assemble");
        let names: Vec<String> = sc
            .get("units")
            .and_then(J::as_array)
            .expect("units")
            .iter()
            .filter_map(|u| u.get("name").and_then(J::as_str))
            .collect();
        assert_eq!(names, ["in", "offmap", "air"]);
        let u = &sc.get("units").and_then(J::as_array).expect("units")[0];
        assert_eq!(u.get("hex").and_then(J::as_hex), Some((1, 0)));
        let air = &sc.get("units").and_then(J::as_array).expect("units")[2];
        assert_eq!(air.get("hex").and_then(J::as_hex), Some((0, 0)));
        assert_eq!(
            air.get("offmap_base").and_then(J::as_str).as_deref(),
            Some("home")
        );
        assert!(air.get("_comment").is_none());
        let offmap = &sc.get("units").and_then(J::as_array).expect("units")[1];
        assert_eq!(offmap.get("hex").and_then(J::as_hex), Some((0, 0)));
        assert_eq!(
            sc.get("sources").and_then(J::as_array).map(Vec::len),
            Some(1)
        );
        assert_eq!(map.get("width").and_then(J::as_i64), Some(2));
        let terrain: Vec<String> = map
            .get("terrain")
            .and_then(J::as_array)
            .expect("terrain")
            .iter()
            .filter_map(J::as_str)
            .collect();
        assert_eq!(terrain, ["cd", "fg"]);
        let roads = map.get("roads").and_then(J::as_array).expect("roads");
        assert_eq!(roads.len(), 1);
        assert_eq!(side(&roads[0]), Some(vec![(0, 0), (1, 0)]));
        assert_eq!(map.get("labels"), Some(&J::Arr(Vec::new())));
    }

    #[test]
    fn stale_overrides_and_exclusions_are_errors() {
        let bad_unit = spec(
            r#"{"nations": ["a"], "overrides": [{"class": "tank", "hex": [9, 9]}]}"#,
            "{}",
        );
        assert!(assemble(&bad_unit, &source()).is_err());
        let outside = spec(
            r#"{"nations": ["a"], "overrides": [{"class": "tank", "hex": [5, 0]}]}"#,
            "{}",
        );
        assert!(assemble(&outside, &source()).is_err());
        let bad_side = spec(
            r#"{"nations": ["a"]}"#,
            r#"{"exclude": {"roads": [[[0, 2], [0, 3]]]}}"#,
        );
        assert!(assemble(&bad_side, &source()).is_err());
    }

    #[test]
    fn first_difference_names_the_line() {
        assert_eq!(first_difference("a\nb\n", "a\nb\n"), None);
        let d = first_difference("a\nb\n", "a\nc\n").expect("differs");
        assert!(d.starts_with("line 2"), "{d}");
    }
}
