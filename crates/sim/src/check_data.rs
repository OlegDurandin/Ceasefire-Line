//! `sim check-data`: loads `data/*.json` and builds a game from every
//! scenario in `data/scenarios/` (the pre-commit check of AGENTS.md); plays
//! the academy lessons' scripted solutions (R-TUT-05).

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use ceasefire_core::game::GameState;
use ceasefire_core::scenario::{load_scenario, map_labels};
use ceasefire_package::{check_card, check_texts, Locales, CARD, LOCALE_DIR};

use crate::combat_matrix::load;

pub struct Options {
    data: PathBuf,
}

pub fn parse_options(args: &[String]) -> Result<Options, String> {
    let mut o = Options {
        data: PathBuf::from("data"),
    };
    let mut it = args.iter();
    while let Some(flag) = it.next() {
        let value = it
            .next()
            .ok_or_else(|| format!("missing value for {flag}"))?;
        match flag.as_str() {
            "--data" => o.data = PathBuf::from(value),
            _ => return Err(format!("unknown option {flag}")),
        }
    }
    Ok(o)
}

pub fn run(o: &Options) -> Result<(), String> {
    let data = Arc::new(load(&o.data)?);
    // R-MODE-02: difficulty variant files (`sim ai-vs-ai --difficulty-file`) load.
    let variants = o.data.join("difficulty-variants");
    if variants.is_dir() {
        let mut files: Vec<_> = fs::read_dir(&variants)
            .map_err(|e| format!("{}: {e}", variants.display()))?
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.extension().is_some_and(|x| x == "json"))
            .collect();
        files.sort();
        for f in files {
            let text = fs::read_to_string(&f).map_err(|e| format!("{}: {e}", f.display()))?;
            ceasefire_core::data::DifficultyRules::from_variant_json(&text)
                .map_err(|e| format!("{}: {e}", f.display()))?;
            println!("{}: ok", f.display());
        }
    }
    // Scenario package (designer 2026-12-05): its settings load.
    let (package, _) = crate::package::config_and_tables(&o.data)?;
    let dir = o.data.join("scenarios");
    let mut ids: Vec<String> = fs::read_dir(&dir)
        .map_err(|e| format!("{}: {e}", dir.display()))?
        .filter_map(|e| e.ok())
        .filter(|e| e.path().join("scenario.json").is_file())
        .filter_map(|e| e.file_name().into_string().ok())
        .collect();
    ids.sort();
    if ids.is_empty() {
        return Err(format!("no scenarios in {}", dir.display()));
    }
    // The start menu's list (client) names exactly the scenario folders.
    let index = dir.join("index.json");
    let text = fs::read_to_string(&index).map_err(|e| format!("{}: {e}", index.display()))?;
    let v: serde_json::Value =
        serde_json::from_str(&text).map_err(|e| format!("{}: {e}", index.display()))?;
    let mut listed: Vec<String> = v["scenarios"]
        .as_array()
        .ok_or_else(|| format!("{}: `scenarios` list missing", index.display()))?
        .iter()
        .filter_map(|x| x.as_str().map(str::to_owned))
        .collect();
    // R-ACAD-01: the academy's playable lessons are scenario folders too (the
    // catalog data/academy.json lists them, not index.json).
    let academy = crate::tutorial::academy(&o.data)?;
    let tutorials: Vec<String> = academy.available().map(|l| l.id.clone()).collect();
    listed.extend(tutorials.iter().cloned());
    listed.sort();
    if listed != ids {
        return Err(format!(
            "{}: lists {listed:?}, folders are {ids:?}",
            index.display()
        ));
    }
    // R-UI-02: map labels name locale keys.
    let ru_path = o.data.join("locale").join("ru.json");
    let ru: serde_json::Value = serde_json::from_str(
        &fs::read_to_string(&ru_path).map_err(|e| format!("{}: {e}", ru_path.display()))?,
    )
    .map_err(|e| format!("{}: {e}", ru_path.display()))?;
    // R-UI-04: other locales carry exactly ru.json's keys and placeholders.
    check_locales(&o.data.join("locale"), &ru)?;
    // R-UI-04 (designer 2026-12-07): no name placeholder after a preposition.
    check_case_free(&o.data)?;
    // Designer 2026-12-07 (stage 6 step 2): a scenario's own texts
    // (`<id>/locale/<lang>.json`) complete the common ones — every key its
    // files name has a text in every language, no key in both places.
    let common = crate::package::common_locales(&o.data)?;
    let mut own: BTreeMap<String, Locales> = BTreeMap::new();
    for id in &ids {
        let texts =
            check_texts(&common, &text_files(&dir.join(id))?).map_err(|e| format!("{id}: {e}"))?;
        own.insert(id.clone(), texts);
        // Designer 2026-12-13: the optional card picture, as the package checks it.
        let card = dir.join(id).join(CARD);
        if card.is_file() {
            let bytes = fs::read(&card).map_err(|e| format!("{}: {e}", card.display()))?;
            check_card(&BTreeMap::from([(CARD.to_owned(), bytes)]), &package.card)
                .map_err(|e| format!("{id}: {e}"))?;
        }
    }
    // The common texts plus one scenario's own, in Russian.
    let has = |id: &str, k: &str| {
        ru.get(k).and_then(|v| v.as_str()).is_some()
            || own
                .get(id)
                .and_then(|l| l.get("ru"))
                .is_some_and(|t| t.contains_key(k))
    };
    // AGENTS.md «Содержание и тон»: no real names outside briefings.
    check_names(&o.data, &ids)?;
    // Designer 2026-11-30: the menu groups of index.json.
    check_groups(&v, &ids, &has).map_err(|e| format!("{}: {e}", index.display()))?;
    // T-MODE-02: historical tactical battles load and build.
    crate::historical_sim::check(&o.data, &data)?;
    // R-ACAD-01: the catalog's texts are in the locale.
    let missing: Vec<String> = academy
        .text_keys()
        .into_iter()
        .filter(|k| ru.get(k).and_then(|v| v.as_str()).is_none())
        .collect();
    if !missing.is_empty() {
        return Err(format!("academy.json: keys not in ru.json: {missing:?}"));
    }
    // Designer 2026-11-30: a scenario with build.json («Синай-67») is cut out
    // of its source; its files must be exactly the build.
    for id in crate::build_scenario::built_scenarios(&o.data)? {
        let built = crate::build_scenario::build(&o.data, &id)?;
        crate::build_scenario::check(&dir.join(&id), &id, &built)?;
        // R-UI-01: its tiles paint the cut-out as assembled from the source.
        check_tiles(
            &dir.join(&id),
            &id,
            &built.map,
            &format!("the cut-out of {}", built.source),
        )?;
        println!("{id}: built from {} (up to date)", built.source);
    }
    let built = crate::build_scenario::built_scenarios(&o.data)?;
    // R-UI-01 (designer 2026-12-05): known road exceptions of the bake profiles.
    let exceptions = road_exceptions(&o.data)?;
    for id in &ids {
        let d = dir.join(id);
        let read = |n: &str| fs::read_to_string(d.join(n));
        let scenario = read("scenario.json").map_err(|e| format!("{id}/scenario.json: {e}"))?;
        let map = read("map.json").map_err(|e| format!("{id}/map.json: {e}"))?;
        let events = read("events.json").ok();
        let setup =
            load_scenario(&scenario, &map, events.as_deref()).map_err(|e| format!("{id}: {e}"))?;
        let units = setup.units.len();
        for l in map_labels(&map).map_err(|e| format!("{id}: {e}"))? {
            if !has(id, &l.key) {
                return Err(format!(
                    "{id}/map.json: label key {} is not in ru.json (common or the scenario's)",
                    l.key
                ));
            }
        }
        // Scenario checks (units, sources, objectives on impassable or neutral
        // hexes, layer clashes, …) are errors here.
        let mut issues = ceasefire_core::scenario::validate(&data, &setup);
        // R-UI-02: map objects on the map (their sprites: `sim assets-check`).
        let objects = ceasefire_core::scenario::load_map_objects(&scenario)
            .map_err(|e| format!("{id}: {e}"))?;
        issues.extend(ceasefire_core::scenario::validate_map_objects(
            &setup.map, &objects,
        ));
        if !issues.is_empty() {
            let list: Vec<String> = issues
                .iter()
                .map(|i| serde_json::to_string(i).unwrap_or_else(|_| format!("{i:?}")))
                .collect();
            return Err(format!("{id}: scenario issues: {}", list.join(", ")));
        }
        // R-AI-01: AI sector hexes a ground unit cannot stand on — a warning.
        for w in sector_warnings(&scenario, &data, &setup)? {
            println!("{id}: warning: {w}");
        }
        GameState::new(Arc::clone(&data), setup).map_err(|e| format!("{id}: {e}"))?;
        // R-UI-01: the baked tiles paint this map.json (built ones: above).
        if !built.contains(id) {
            check_tiles(&d, id, &map, "map.json")?;
        }
        for w in road_audit_warnings(&d, id, &map, &exceptions)? {
            println!("{id}: warning: {w}");
        }
        // R-TUT-05: a lesson's scripted solution passes all its steps.
        if let Some(card) = academy.lesson(id) {
            let (_, lesson, _) = crate::tutorial::load_lesson(&data, &d)?;
            academy.check_lesson(card, &lesson)?;
            let missing: Vec<&str> = lesson
                .text_keys()
                .into_iter()
                .filter(|k| !has(id, k))
                .collect();
            if !missing.is_empty() {
                return Err(format!(
                    "{id}/tutorial.json: keys not in ru.json: {missing:?}"
                ));
            }
        }
        if tutorials.contains(id) {
            crate::tutorial::play(&data, &d, false).map_err(|e| format!("{id}: {e}"))?;
            println!("{id}: ok ({units} units, lesson solution passes)");
            continue;
        }
        println!("{id}: ok ({units} units)");
    }
    println!("data: ok ({} scenarios)", ids.len());
    Ok(())
}

/// Designer 2026-11-30: `groups` of data/scenarios/index.json — each names
/// scenario folders (each scenario in one group at most) with `from` ≤ `to`
/// as YYYY-MM-DD; the heading `scenario_group.<id>.name` and the rows'
/// `scenario.<id>.short` are in ru.json, the common one or the scenario's
/// (`has(id, key)`; other locales: [`check_locales`], `check_texts`).
fn check_groups(
    index: &serde_json::Value,
    ids: &[String],
    has: &dyn Fn(&str, &str) -> bool,
) -> Result<(), String> {
    let Some(groups) = index.get("groups") else {
        return Ok(());
    };
    let groups = groups.as_array().ok_or("`groups` is not a list")?;
    let mut seen: Vec<&str> = Vec::new();
    let date = |v: &serde_json::Value| {
        v.as_str()
            .filter(|s| {
                let b = s.as_bytes();
                b.len() == 10
                    && b[4] == b'-'
                    && b[7] == b'-'
                    && b.iter()
                        .enumerate()
                        .all(|(i, c)| i == 4 || i == 7 || c.is_ascii_digit())
            })
            .map(str::to_owned)
    };
    for g in groups {
        let gid = g["id"].as_str().ok_or("a group without `id`")?;
        let heading = format!("scenario_group.{gid}.name");
        if !has("", &heading) {
            return Err(format!("group {gid}: {heading} is not in ru.json"));
        }
        let members = g["scenarios"]
            .as_array()
            .filter(|m| !m.is_empty())
            .ok_or(format!("group {gid}: `scenarios` missing"))?;
        for m in members {
            let id = m["id"]
                .as_str()
                .ok_or(format!("group {gid}: a scenario without `id`"))?;
            if !ids.iter().any(|x| x == id) {
                return Err(format!("group {gid}: {id} is not a scenario folder"));
            }
            if seen.contains(&id) {
                return Err(format!("group {gid}: {id} is in two groups"));
            }
            seen.push(id);
            let short = format!("scenario.{id}.short");
            if !has(id, &short) {
                return Err(format!("group {gid}: {short} is not in ru.json"));
            }
            match (date(&m["from"]), date(&m["to"])) {
                (Some(a), Some(b)) if a <= b => {}
                _ => {
                    return Err(format!(
                        "group {gid}: {id} needs dates `from` ≤ `to` (YYYY-MM-DD)"
                    ))
                }
            }
        }
    }
    Ok(())
}

/// The JSON files of a scenario folder (top level and `locale/`) by
/// relative path, for [`check_texts`].
fn text_files(dir: &Path) -> Result<BTreeMap<String, Vec<u8>>, String> {
    let mut out = BTreeMap::new();
    for (sub, prefix) in [
        (dir.to_path_buf(), String::new()),
        (dir.join(LOCALE_DIR), format!("{LOCALE_DIR}/")),
    ] {
        if !sub.is_dir() {
            continue;
        }
        for e in fs::read_dir(&sub).map_err(|e| format!("{}: {e}", sub.display()))? {
            let path = e.map_err(|e| e.to_string())?.path();
            let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            if path.is_file() && name.ends_with(".json") && !name.starts_with('.') {
                let bytes = fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
                out.insert(format!("{prefix}{name}"), bytes);
            }
        }
    }
    Ok(out)
}

/// R-UI-01 (designer 2026-11-30): a baked map's `tiles.json` keeps the
/// fingerprint of the map.json it painted (`ceasefire_core::map_art`); a
/// different fingerprint now means the terrain, the frame or the drawn roads
/// changed after the bake. No tiles.json — nothing to check.
fn check_tiles(dir: &Path, id: &str, map: &str, what: &str) -> Result<(), String> {
    use ceasefire_core::map_art::{art_fingerprint, TILES_KEY};
    let Ok(text) = fs::read_to_string(dir.join("tiles.json")) else {
        return Ok(());
    };
    let tiles: serde_json::Value =
        serde_json::from_str(&text).map_err(|e| format!("{id}/tiles.json: {e}"))?;
    let year = fs::read_to_string(dir.join("scenario.json"))
        .ok()
        .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
        .and_then(|s| s["start_date"].as_str()?.get(..4)?.parse().ok());
    let now = art_fingerprint(map, year).map_err(|e| format!("{id}: {e}"))?;
    if let Some(before) = tiles[ceasefire_core::map_art::RULE_ROADS_KEY].as_str() {
        let (rule_map, _) =
            ceasefire_core::scenario::load_map(map).map_err(|e| format!("{id}: {e}"))?;
        let current = ceasefire_core::map_art::rule_roads_fingerprint(&rule_map);
        if before != current {
            println!("{id}: warning: rule roads changed after bake ({before} → {current}); re-bake to show current roads");
        }
    }
    match tiles[TILES_KEY].as_str() {
        Some(h) if h == now => Ok(()),
        Some(h) => Err(format!(
            "перепечь тайлы {id}: {what} paints differently from the bake \
             (terrain, frame or drawn roads; tiles.json {TILES_KEY} {h}, now {now}); \
             run `cargo run -p mapgen -- bake --map data/scenarios/{id} ...`"
        )),
        None => Err(format!(
            "{id}/tiles.json: no {TILES_KEY}; re-bake, or write it for the current map.json"
        )),
    }
}

/// R-UI-01 (designer 2026-12-05): `bake.road_exceptions` of every bake
/// profile `data/mapgen*.json` as (scenario, kind, "col,row/col,row").
type RoadExceptions = std::collections::BTreeSet<(String, String, String)>;

fn road_exceptions(data: &Path) -> Result<RoadExceptions, String> {
    let mut files: Vec<PathBuf> = fs::read_dir(data)
        .map_err(|e| format!("{}: {e}", data.display()))?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            p.extension().is_some_and(|x| x == "json")
                && p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.starts_with("mapgen"))
        })
        .collect();
    files.sort();
    let mut out = RoadExceptions::new();
    for f in files {
        let text = fs::read_to_string(&f).map_err(|e| format!("{}: {e}", f.display()))?;
        let v: serde_json::Value =
            serde_json::from_str(&text).map_err(|e| format!("{}: {e}", f.display()))?;
        for e in v
            .pointer("/bake/road_exceptions")
            .and_then(|x| x.as_array())
            .into_iter()
            .flatten()
        {
            let bad = || format!("{}: bad road exception {e}", f.display());
            let scenario = e["scenario"].as_str().ok_or_else(bad)?;
            let kind = e["kind"].as_str().ok_or_else(bad)?;
            let mut side: Vec<[i64; 2]> = e["side"]
                .as_array()
                .ok_or_else(bad)?
                .iter()
                .map(|h| Some([h.get(0)?.as_i64()?, h.get(1)?.as_i64()?]))
                .collect::<Option<_>>()
                .ok_or_else(bad)?;
            if side.len() != 2 || !matches!(kind, "road" | "track" | "unruled") {
                return Err(bad());
            }
            side.sort_unstable();
            let key = format!(
                "{},{}/{},{}",
                side[0][0], side[0][1], side[1][0], side[1][1]
            );
            out.insert((scenario.to_owned(), kind.to_owned(), key));
        }
    }
    Ok(out)
}

/// R-UI-01 (designer 2026-12-05): the road audit of the baked tiles
/// (`road_audit` of tiles.json, written by `mapgen bake` / `road-audit
/// --write`) against the profiles' known exceptions — a drawn road without a
/// rule road, a rule road the tiles do not draw (a bake without the
/// fallback), an exception that no longer differs. No record — nothing to check.
fn road_audit_warnings(
    dir: &Path,
    id: &str,
    map: &str,
    exceptions: &RoadExceptions,
) -> Result<Vec<String>, String> {
    use ceasefire_core::map_art::{rule_roads_fingerprint, RULE_ROADS_KEY};
    let Ok(text) = fs::read_to_string(dir.join("tiles.json")) else {
        return Ok(Vec::new());
    };
    let tiles: serde_json::Value =
        serde_json::from_str(&text).map_err(|e| format!("{id}/tiles.json: {e}"))?;
    let audit = &tiles["road_audit"];
    if audit.is_null() {
        return Ok(Vec::new());
    }
    let (rule_map, _) =
        ceasefire_core::scenario::load_map(map).map_err(|e| format!("{id}: {e}"))?;
    let now = rule_roads_fingerprint(&rule_map);
    if audit["rule_roads_fnv1a64"].as_str() != Some(now.as_str()) {
        return Ok(vec![format!(
            "the road audit of tiles.json is for other rule roads; run `mapgen road-audit \
             --write` (or re-bake) for {id}"
        )]);
    }
    let sides = |key: &str| -> Vec<String> {
        audit[key]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|s| s.as_str().map(str::to_owned))
            .collect()
    };
    let fallback = tiles[RULE_ROADS_KEY].is_string();
    let mut out = Vec::new();
    let mut found = std::collections::BTreeSet::new();
    for (key, kind, what) in [
        ("missing_roads", "road", "rule road not drawn, side"),
        ("missing_tracks", "track", "rule track not drawn, side"),
        ("unruled", "unruled", "road drawn, not in the rules, side"),
    ] {
        for side in sides(key) {
            let entry = (id.to_owned(), kind.to_owned(), side);
            if exceptions.contains(&entry) {
                found.insert(entry);
            } else if kind == "unruled" || !fallback {
                // A bake with the fallback paints the missing rule sides.
                out.push(format!("{what} {}", entry.2));
            }
        }
    }
    for e in exceptions
        .iter()
        .filter(|e| e.0 == id && !found.contains(*e))
    {
        out.push(format!(
            "road exception {} {} no longer differs; remove it from bake.road_exceptions",
            e.1, e.2
        ));
    }
    Ok(out)
}

/// R-AI-01: hexes of the scenario's AI sectors (`ai.sectors[].hexes`) that no
/// ground unit can enter — water, mountains without a pass, neutral closed
/// territory (R-MOVE-06). Warnings, not errors: a sector is only a hint.
fn sector_warnings(
    scenario: &str,
    data: &ceasefire_core::data::GameData,
    setup: &ceasefire_core::game::ScenarioSetup,
) -> Result<Vec<String>, String> {
    use ceasefire_core::scenario::offset_to_axial;
    let v: serde_json::Value =
        serde_json::from_str(scenario).map_err(|e| format!("scenario.json: {e}"))?;
    let closed: std::collections::BTreeSet<_> = setup
        .neutral
        .iter()
        .flat_map(|z| z.hexes.iter().copied())
        .collect();
    let mut out = Vec::new();
    let sectors = v
        .pointer("/ai/sectors")
        .and_then(|s| s.as_array())
        .cloned()
        .unwrap_or_default();
    for sector in &sectors {
        let id = sector.get("id").and_then(|i| i.as_str()).unwrap_or("?");
        let hexes = sector
            .get("hexes")
            .and_then(|h| h.as_array())
            .cloned()
            .unwrap_or_default();
        for h in &hexes {
            let (Some(c), Some(r)) = (
                h.get(0).and_then(|x| x.as_i64()),
                h.get(1).and_then(|x| x.as_i64()),
            ) else {
                continue;
            };
            let hex = offset_to_axial([c as i32, r as i32]);
            let what = match setup.map.cell(hex) {
                None => Some("off the map"),
                Some(_) if closed.contains(&hex) => Some("neutral closed territory"),
                Some(cell) => data
                    .terrain
                    .get(&cell.terrain)
                    .is_ok_and(|t| t.def.impassable || (t.def.requires_pass && !cell.pass))
                    .then_some("impassable terrain"),
            };
            if let Some(what) = what {
                out.push(format!("AI sector {id}: hex [{c}, {r}] is {what}"));
            }
        }
    }
    Ok(out)
}

/// AGENTS.md «Содержание и тон» (designer 2026-11-29): real names of
/// commanders, ministers and heads of state appear only in briefings. Names
/// come from `data/names_check.json`; keys listed under `unit_names` are
/// official unit names where a person's name is allowed; any other hit is an
/// error.
fn check_names(data: &Path, scenarios: &[String]) -> Result<(), String> {
    let path = data.join("names_check.json");
    let cfg: serde_json::Value = serde_json::from_str(
        &fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?,
    )
    .map_err(|e| format!("{}: {e}", path.display()))?;
    // The game's locales, the scenarios' own (designer 2026-12-07) and the
    // tactical battles' (T-MODE-02).
    let mut files: Vec<PathBuf> = Vec::new();
    let mut dirs = vec![data.join("locale"), data.join("tactical").join("locale")];
    dirs.extend(
        scenarios
            .iter()
            .map(|id| data.join("scenarios").join(id).join(LOCALE_DIR)),
    );
    for dir in dirs {
        if !dir.is_dir() {
            continue;
        }
        files.extend(
            fs::read_dir(&dir)
                .map_err(|e| format!("{}: {e}", dir.display()))?
                .filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| p.extension().is_some_and(|x| x == "json")),
        );
    }
    files.sort();
    let mut errors = Vec::new();
    for file in &files {
        let lang = file
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or_default()
            .to_owned();
        let locale: serde_json::Value = serde_json::from_str(
            &fs::read_to_string(file).map_err(|e| format!("{}: {e}", file.display()))?,
        )
        .map_err(|e| format!("{}: {e}", file.display()))?;
        for (key, name) in name_hits(&cfg, &lang, &locale) {
            let what = format!("{}: {key}: real name «{name}»", file.display());
            if cfg
                .pointer("/unit_names")
                .and_then(|p| p.get(&key))
                .is_none()
            {
                errors.push(what);
            }
        }
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "real names outside briefings (data/names_check.json): {}",
            errors.join("; ")
        ))
    }
}

/// (key, name) of every name of `cfg.names[lang]` found in the values of
/// keys with a checked prefix: a name counts where no letter precedes it
/// (endings may follow) and it is not inside an `allow` phrase.
fn name_hits(
    cfg: &serde_json::Value,
    lang: &str,
    locale: &serde_json::Value,
) -> Vec<(String, String)> {
    let strings = |v: Option<&serde_json::Value>| -> Vec<String> {
        v.and_then(|v| v.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|x| x.as_str().map(str::to_owned))
                    .collect()
            })
            .unwrap_or_default()
    };
    let prefixes = strings(cfg.get("prefixes"));
    let names = strings(cfg.pointer(&format!("/names/{lang}")));
    let allow = strings(cfg.get("allow"));
    let mut out = Vec::new();
    let Some(map) = locale.as_object() else {
        return out;
    };
    for (key, value) in map {
        if !prefixes.iter().any(|p| key.starts_with(p.as_str())) {
            continue;
        }
        let Some(text) = value.as_str() else { continue };
        let allowed: Vec<(usize, usize)> = allow
            .iter()
            .flat_map(|a| {
                text.match_indices(a.as_str())
                    .map(|(i, m)| (i, i + m.len()))
            })
            .collect();
        for name in &names {
            let found = text.match_indices(name.as_str()).any(|(i, m)| {
                let free = !text[..i]
                    .chars()
                    .next_back()
                    .is_some_and(char::is_alphabetic);
                let end = i + m.len();
                free && !allowed.iter().any(|&(a, b)| a <= i && end <= b)
            });
            if found {
                out.push((key.clone(), name.clone()));
            }
        }
    }
    out
}

/// R-UI-04: every other `data/locale/*.json` has exactly the keys of
/// `ru.json`, each with the same `{…}` placeholders.
fn check_locales(dir: &Path, ru: &serde_json::Value) -> Result<(), String> {
    let mut files: Vec<PathBuf> = fs::read_dir(dir)
        .map_err(|e| format!("{}: {e}", dir.display()))?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "json") && !p.ends_with("ru.json"))
        .collect();
    files.sort();
    for path in &files {
        let other: serde_json::Value = serde_json::from_str(
            &fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?,
        )
        .map_err(|e| format!("{}: {e}", path.display()))?;
        let problems = locale_parity(ru, &other);
        if !problems.is_empty() {
            return Err(format!(
                "{}: differs from ru.json: {}",
                path.display(),
                problems.join("; ")
            ));
        }
        println!("{}: ok", path.display());
    }
    Ok(())
}

/// Missing and extra keys and placeholder mismatches of `other` against `ru`.
fn locale_parity(ru: &serde_json::Value, other: &serde_json::Value) -> Vec<String> {
    let (Some(ru), Some(other)) = (ru.as_object(), other.as_object()) else {
        return vec!["not a JSON object".to_owned()];
    };
    let mut out = Vec::new();
    for (k, v) in ru {
        match other.get(k) {
            None => out.push(format!("missing key {k}")),
            Some(w) => {
                let a = placeholders(v.as_str().unwrap_or(""));
                let b = placeholders(w.as_str().unwrap_or(""));
                if a != b {
                    out.push(format!("{k}: placeholders {b:?}, ru.json has {a:?}"));
                }
            }
        }
    }
    out.extend(
        other
            .keys()
            .filter(|k| !ru.contains_key(*k))
            .map(|k| format!("extra key {k}")),
    );
    out
}

/// Sorted distinct `{…}` placeholders of a locale string (innermost braces
/// only). A plural form `{n|turn|turns}` (R-UI-05: the forms differ between
/// languages) counts as `{n}`.
fn placeholders(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = s;
    while let Some(i) = rest.find('{') {
        let tail = &rest[i..];
        match tail[1..].find(['{', '}']) {
            Some(j) if tail.as_bytes()[j + 1] == b'}' => {
                let inner = &tail[1..j + 1];
                let name = inner.split('|').next().unwrap_or(inner);
                out.push(format!("{{{name}}}"));
                rest = &tail[j + 2..];
            }
            Some(j) => rest = &tail[j + 1..],
            None => break,
        }
    }
    out.sort_unstable();
    out.dedup();
    out
}

/// Russian prepositions that would govern the case of a name put after them.
const PREPOSITIONS: &[&str] = &[
    "без",
    "в",
    "во",
    "вдоль",
    "вместо",
    "вне",
    "внутри",
    "возле",
    "вокруг",
    "для",
    "до",
    "за",
    "из",
    "изо",
    "к",
    "ко",
    "кроме",
    "между",
    "мимо",
    "на",
    "над",
    "о",
    "об",
    "обо",
    "около",
    "от",
    "ото",
    "перед",
    "по",
    "под",
    "после",
    "при",
    "про",
    "против",
    "ради",
    "с",
    "со",
    "среди",
    "у",
    "через",
];

/// Placeholders that are numbers or hex coordinates, never names: allowed
/// after a preposition («за {cost} MPP», «в {hex}», «до {h}:00»).
const NOT_NAMES: &[&str] = &[
    "base", "cost", "death", "h", "hex", "hexes", "hi", "lead", "left", "lo", "m", "max",
    "minutes", "n", "need", "pct", "total", "turn", "turns",
];

/// R-UI-04 (designer 2026-12-07): the Russian locales (game and tactical)
/// never put a name placeholder right after a preposition — names are not
/// declined, so «За {side}» would read «За Сирия».
fn check_case_free(data: &Path) -> Result<(), String> {
    let mut errors = Vec::new();
    let mut paths = vec![
        data.join("locale").join("ru.json"),
        data.join("tactical").join("locale").join("ru.json"),
    ];
    // The scenarios' own texts (designer 2026-12-07, stage 6 step 2).
    let scenarios = data.join("scenarios");
    if scenarios.is_dir() {
        let mut own: Vec<PathBuf> = fs::read_dir(&scenarios)
            .map_err(|e| format!("{}: {e}", scenarios.display()))?
            .filter_map(|e| e.ok().map(|e| e.path().join(LOCALE_DIR).join("ru.json")))
            .collect();
        own.sort();
        paths.extend(own);
    }
    for path in paths {
        if !path.is_file() {
            continue;
        }
        let locale: serde_json::Value = serde_json::from_str(
            &fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?,
        )
        .map_err(|e| format!("{}: {e}", path.display()))?;
        for (key, what) in case_hits(&locale) {
            errors.push(format!("{}: {key}: {what}", path.display()));
        }
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "name placeholders after a preposition (put the name after a colon or dash): {}",
            errors.join("; ")
        ))
    }
}

/// (key, «preposition {name}») for every name placeholder of a locale whose
/// previous word (an opening « may stand between) is a preposition.
fn case_hits(locale: &serde_json::Value) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let Some(map) = locale.as_object() else {
        return out;
    };
    for (key, value) in map {
        let Some(text) = value.as_str() else { continue };
        for (i, _) in text.match_indices('{') {
            let Some(len) = text[i + 1..].find('}') else {
                continue;
            };
            let inner = &text[i + 1..i + 1 + len];
            let name = inner.split(['|', ':']).next().unwrap_or(inner);
            if name.is_empty() || name.contains('{') || NOT_NAMES.contains(&name) {
                continue;
            }
            let before = text[..i].trim_end_matches('«');
            let trimmed = before.trim_end();
            if trimmed.len() == before.len() {
                continue; // glued to a word or a sign: «{a}–{b}», «+{n}»
            }
            let mut word: Vec<char> = trimmed
                .chars()
                .rev()
                .take_while(|c| c.is_alphabetic())
                .collect();
            word.reverse();
            let word: String = word.into_iter().collect();
            if PREPOSITIONS.contains(&word.to_lowercase().as_str()) {
                out.push((key.clone(), format!("«{word} {{{name}}}»")));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn r_ui_04_locale_parity_reports_keys_and_placeholders() {
        let ru = json!({"a": "Ход {n} из {m}", "b": "{amount:+} MPP", "c": "x"});
        let ok = json!({"a": "Turn {n} of {m}", "b": "{amount:+} MPP", "c": "y"});
        assert!(locale_parity(&ru, &ok).is_empty());
        let bad = json!({"a": "Turn {n} of {k}", "b": "MPP", "d": "z"});
        let p = locale_parity(&ru, &bad);
        assert_eq!(p.len(), 4, "{p:?}");
        assert!(p.iter().any(|x| x.starts_with("a: placeholders")));
        assert!(p.iter().any(|x| x.starts_with("b: placeholders")));
        assert!(p.contains(&"missing key c".to_owned()));
        assert!(p.contains(&"extra key d".to_owned()));
    }

    #[test]
    fn r_ui_04_name_after_a_preposition_is_reported() {
        let ru = json!({
            "bad": "За {side} против ИИ",
            "quoted": "ход к «{goal}»",
            "lower": "Атака на {unit}",
            "ok_colon": "Высадка: {unit}",
            "ok_dash": "Огонь — {who}",
            "ok_number": "за {cost} MPP в {hex}, ещё на {n} {n|ход|хода|ходов}",
            "ok_noun": "ход к точке «{goal}»",
            "ok_glued": "мост {a}–{b}",
        });
        let mut hits = case_hits(&ru);
        hits.sort();
        assert_eq!(
            hits,
            vec![
                ("bad".to_owned(), "«За {side}»".to_owned()),
                ("lower".to_owned(), "«на {unit}»".to_owned()),
                ("quoted".to_owned(), "«к {goal}»".to_owned()),
            ]
        );
    }

    /// R-UI-04 (designer 2026-12-07): the real locales pass. Data path taken
    /// at run time.
    #[test]
    fn r_ui_04_locales_put_no_name_after_a_preposition() {
        let root = PathBuf::from(
            std::env::var("CARGO_MANIFEST_DIR").expect("cargo sets CARGO_MANIFEST_DIR"),
        )
        .join("../../data");
        check_case_free(&root).unwrap();
        // The scenarios' own texts are checked too (designer 2026-12-07).
        let dir = std::env::temp_dir().join(format!("cl-case-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let own = dir.join("scenarios").join("demo").join(LOCALE_DIR);
        fs::create_dir_all(&own).expect("scratch");
        fs::write(
            own.join("ru.json"),
            r#"{"event.demo.x": "Атака на {target}"}"#,
        )
        .expect("write");
        let e = check_case_free(&dir).unwrap_err();
        assert!(e.contains("event.demo.x"), "{e}");
        fs::remove_dir_all(&dir).expect("cleanup");
    }

    #[test]
    fn r_ui_05_plural_forms_count_as_their_placeholder() {
        assert_eq!(
            placeholders("{n} {n|ход|хода|ходов}, {side}"),
            placeholders("{side}: {n} {n|turn|turns}")
        );
        assert_eq!(placeholders("{n} {n|turn|turns}"), vec!["{n}"]);
    }

    #[test]
    fn r_ui_04_placeholders_skip_unbalanced_braces() {
        assert_eq!(placeholders("{b} {a} {x"), vec!["{a}", "{b}"]);
        assert_eq!(placeholders("{{n}}"), vec!["{n}"]);
        assert_eq!(placeholders("{supply}0%"), vec!["{supply}"]);
    }

    /// R-AI-01: an AI sector hex on water or in neutral closed territory is
    /// reported; passable hexes are not. Data path taken at run time.
    #[test]
    fn r_ai_01_sector_hexes_on_impassable_ground_warn() {
        let root = PathBuf::from(
            std::env::var("CARGO_MANIFEST_DIR").expect("cargo sets CARGO_MANIFEST_DIR"),
        )
        .join("../../data");
        let data = load(&root).expect("data");
        let d = root.join("scenarios").join("sixday67");
        let scenario = fs::read_to_string(d.join("scenario.json")).expect("scenario.json");
        let map = fs::read_to_string(d.join("map.json")).expect("map.json");
        let setup = load_scenario(&scenario, &map, None).expect("scenario");
        assert!(sector_warnings(&scenario, &data, &setup)
            .expect("parse")
            .is_empty());
        let mut v: serde_json::Value = serde_json::from_str(&scenario).expect("json");
        // Dead Sea water (35,23), Lebanon (33,0), and a passable plain hex.
        v["ai"]["sectors"][0]["hexes"] = json!([[35, 23], [33, 0], [30, 18]]);
        let w = sector_warnings(&v.to_string(), &data, &setup).expect("parse");
        assert_eq!(w.len(), 2, "{w:?}");
        assert!(w[0].contains("[35, 23]") && w[0].contains("impassable"));
        assert!(w[1].contains("[33, 0]") && w[1].contains("neutral"));
    }

    /// Designer 2026-11-30: the menu groups name scenario folders once each,
    /// with locale keys and ordered dates.
    #[test]
    fn menu_groups_are_checked() {
        let ids = vec!["a".to_owned(), "b".to_owned()];
        let ru =
            json!({"scenario_group.g.name": "G", "scenario.a.short": "A", "scenario.b.short": "B"});
        let has = |_: &str, k: &str| ru.get(k).is_some();
        let ok = json!({"groups": [{"id": "g", "scenarios": [
            {"id": "a", "from": "1967-06-05", "to": "1967-06-08"},
            {"id": "b", "from": "1967-06-09", "to": "1967-06-09"}]}]});
        assert!(check_groups(&ok, &ids, &has).is_ok());
        assert!(check_groups(&json!({}), &ids, &has).is_ok());
        let unknown = json!({"groups": [{"id": "g", "scenarios": [{"id": "c", "from": "1967-06-05", "to": "1967-06-05"}]}]});
        assert!(check_groups(&unknown, &ids, &has).is_err());
        let twice = json!({"groups": [{"id": "g", "scenarios": [
            {"id": "a", "from": "1967-06-05", "to": "1967-06-05"},
            {"id": "a", "from": "1967-06-05", "to": "1967-06-05"}]}]});
        assert!(check_groups(&twice, &ids, &has).is_err());
        let backwards = json!({"groups": [{"id": "g", "scenarios": [{"id": "a", "from": "1967-06-08", "to": "1967-06-05"}]}]});
        assert!(check_groups(&backwards, &ids, &has).is_err());
        let no_key = json!({"groups": [{"id": "h", "scenarios": [{"id": "a", "from": "1967-06-05", "to": "1967-06-05"}]}]});
        assert!(check_groups(&no_key, &ids, &has).is_err());
    }

    /// R-UI-01 (designer 2026-11-30): tiles baked from another map.json ask
    /// for a re-bake; the same map passes; no tiles — nothing to check.
    #[test]
    fn r_ui_01_stale_tiles_ask_for_a_rebake() {
        let dir = std::env::temp_dir().join(format!("cl-tiles-{}", std::process::id()));
        fs::create_dir_all(&dir).expect("dir");
        let map = r#"{"geo": {"bbox": [0, 0, 1, 1], "hex_km": 10}, "width": 1, "height": 1,
            "legend": {"p": {"terrain": "plain"}, "h": {"terrain": "hills"}}, "terrain": ["p"]}"#;
        assert!(check_tiles(&dir, "t", map, "map.json").is_ok());
        let hash = ceasefire_core::map_art::art_fingerprint(map, None).expect("hash");
        fs::write(
            dir.join("tiles.json"),
            format!(r#"{{"map_fnv1a64": "{hash}"}}"#),
        )
        .expect("write");
        assert!(check_tiles(&dir, "t", map, "map.json").is_ok());
        let e = check_tiles(&dir, "t", &map.replace(r#"["p"]"#, r#"["h"]"#), "map.json")
            .expect_err("stale");
        assert!(e.starts_with("перепечь тайлы t"), "{e}");
        fs::write(dir.join("tiles.json"), "{}").expect("write");
        assert!(check_tiles(&dir, "t", map, "map.json").is_err());
        fs::remove_dir_all(&dir).ok();
    }

    /// R-UI-01 (designer 2026-12-05): the road audit of tiles.json warns
    /// about drawn roads without rule roads and undrawn rule roads, except
    /// the profiles' known exceptions; a stale exception and a stale audit
    /// are warnings too.
    #[test]
    fn r_ui_01_road_audit_warns_unless_excepted() {
        let dir = std::env::temp_dir().join(format!("cl-road-audit-{}", std::process::id()));
        let data = dir.join("data");
        let map_dir = data.join("scenarios").join("t");
        fs::create_dir_all(&map_dir).expect("dir");
        let map = r#"{"geo": {"bbox": [0, 0, 1, 1], "hex_km": 10}, "width": 3, "height": 3,
            "legend": {"p": {"terrain": "plain"}}, "terrain": ["ppp", "ppp", "ppp"],
            "control_legend": {}, "control": ["...", "...", "..."],
            "roads": [[[0, 0], [1, 0]]]}"#;
        let (rule_map, _) = ceasefire_core::scenario::load_map(map).expect("map");
        let hash = ceasefire_core::map_art::rule_roads_fingerprint(&rule_map);
        let tiles = |fallback: bool, hash: &str| {
            let mut t = json!({"road_audit": {"rule_roads_fnv1a64": hash,
                "missing_roads": ["0,0/1,0"], "missing_tracks": [],
                "unruled": ["1,1/1,2", "0,1/0,2"]}});
            if fallback {
                t[ceasefire_core::map_art::RULE_ROADS_KEY] = json!(hash);
            }
            fs::write(map_dir.join("tiles.json"), t.to_string()).expect("write");
        };
        fs::write(
            data.join("mapgen-t.json"),
            json!({"bake": {"road_exceptions": [
                {"scenario": "t", "side": [[1, 2], [1, 1]], "kind": "unruled", "note": ""},
                {"scenario": "t", "side": [[2, 0], [2, 1]], "kind": "road", "note": ""},
                {"scenario": "u", "side": [[0, 1], [0, 2]], "kind": "unruled", "note": ""}
            ]}})
            .to_string(),
        )
        .expect("write");
        let ex = road_exceptions(&data).expect("exceptions");
        assert_eq!(ex.len(), 3);
        tiles(false, &hash);
        let w = road_audit_warnings(&map_dir, "t", map, &ex).expect("warnings");
        assert_eq!(w.len(), 3, "{w:?}");
        assert!(
            w[0].starts_with("rule road not drawn, side 0,0/1,0"),
            "{w:?}"
        );
        assert!(
            w[1].starts_with("road drawn, not in the rules, side 0,1/0,2"),
            "{w:?}"
        );
        assert!(w[2].contains("road 2,0/2,1 no longer differs"), "{w:?}");
        // The fallback of the bake paints the missing rule side.
        tiles(true, &hash);
        let w = road_audit_warnings(&map_dir, "t", map, &ex).expect("warnings");
        assert_eq!(w.len(), 2, "{w:?}");
        tiles(false, "other");
        let w = road_audit_warnings(&map_dir, "t", map, &ex).expect("warnings");
        assert!(w.len() == 1 && w[0].contains("road-audit"), "{w:?}");
        fs::remove_dir_all(&dir).ok();
    }

    /// AGENTS.md: a real name in an event is found (with an ending); a region
    /// in `allow`, a name inside a longer word and briefings are not.
    #[test]
    fn names_rule_finds_real_names_outside_briefings() {
        let cfg = json!({
            "prefixes": ["event.", "formation."],
            "names": {"ru": ["Хусейн", "Шарон", "Хаким Амер"]},
            "allow": ["ха-Шарон"]
        });
        let ru = json!({
            "event.a": "просил короля Хусейна остаться",
            "formation.b": "бригада «ха-Шарон»",
            "event.c": "Американский танк, юсейн",
            "briefing.d": "король Хусейн",
            "event.e": "Иордания соглашается"
        });
        let hits = name_hits(&cfg, "ru", &ru);
        assert_eq!(hits, vec![("event.a".to_owned(), "Хусейн".to_owned())]);
    }

    fn scenario_dirs(data: &Path) -> Vec<String> {
        let mut ids: Vec<String> = fs::read_dir(data.join("scenarios"))
            .expect("scenarios")
            .filter_map(|e| e.ok())
            .filter(|e| e.path().join("scenario.json").is_file())
            .filter_map(|e| e.file_name().into_string().ok())
            .collect();
        ids.sort();
        ids
    }

    /// The repository's data passes the names rule (official unit names allowed).
    #[test]
    fn names_rule_passes_on_repository_data() {
        let root = PathBuf::from(
            std::env::var("CARGO_MANIFEST_DIR").expect("cargo sets CARGO_MANIFEST_DIR"),
        )
        .join("../../data");
        check_names(&root, &scenario_dirs(&root)).expect("no real names outside briefings");
    }
}
