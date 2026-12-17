//! `sim check-data`: loads `data/*.json` and builds a game from every
//! scenario in `data/scenarios/` (the pre-commit check of AGENTS.md); plays
//! the academy lessons' scripted solutions (R-TUT-05). The per-scenario
//! checks are `ceasefire_package::review_scenario` (stage 6 step 7: the same
//! code as the package check and the editor's «Проверка» panel).

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use ceasefire_package::{
    case_hits, check_card, check_texts, review_scenario, Locales, ReviewContext, RoadExceptions,
    CARD, LOCALE_DIR,
};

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
    // Designer 2026-12-12 (editor step 6): no common key names a scenario
    // folder — a copy of the scenario would rename it into a key without a
    // text. The academy catalog's keys are common by decision 2026-12-07.
    let exempt: std::collections::BTreeSet<String> = academy.text_keys().into_iter().collect();
    let named = ceasefire_package::scenario_named_common_keys(&common, &ids, &exempt);
    if !named.is_empty() {
        return Err(format!(
            "data/locale: keys name a scenario folder (they live in its folder or in a shared \
             namespace such as `event.war67`, `label.geo`): {named:?}"
        ));
    }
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
        let d = dir.join(&id);
        let tiles = fs::read_to_string(d.join("tiles.json")).ok();
        let year = fs::read_to_string(d.join("scenario.json"))
            .ok()
            .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
            .and_then(|s| s["start_date"].as_str()?.get(..4)?.parse().ok());
        let cut_out = format!("the cut-out of {}", built.source);
        for f in ceasefire_package::check_tiles(&id, &built.map, year, tiles.as_deref(), &cut_out) {
            match f.level {
                ceasefire_package::Level::Error => return Err(f.message),
                ceasefire_package::Level::Warning => println!("{id}: warning: {}", f.message),
            }
        }
        println!("{id}: built from {} (up to date)", built.source);
    }
    // R-UI-01 (designer 2026-12-05): known road exceptions of the bake profiles.
    let exceptions = road_exceptions(&o.data)?;
    let names_path = o.data.join("names_check.json");
    let names: serde_json::Value = serde_json::from_str(
        &fs::read_to_string(&names_path).map_err(|e| format!("{}: {e}", names_path.display()))?,
    )
    .map_err(|e| format!("{}: {e}", names_path.display()))?;
    for id in &ids {
        let d = dir.join(id);
        // Stage 6 step 7: everything about one scenario — it loads, texts and
        // map labels, the core's issues (units, markers, victory, events), AI
        // sectors (warnings), a game starts, the tiles paint this map.json,
        // the road audit (warnings) — by the package's check, as the editor.
        let review = review_scenario(
            &data,
            &text_files(&d)?,
            &common,
            &ReviewContext {
                id: Some(id),
                names: Some(&names),
                road_exceptions: Some(&exceptions),
                card: None,
            },
        );
        if let Some(e) = review.error_text() {
            return Err(format!("{id}: {e}"));
        }
        for w in review.warnings() {
            println!("{id}: warning: {}", w.message);
        }
        let units = review.units.unwrap_or(0);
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

/// R-UI-01 (designer 2026-12-05): `bake.road_exceptions` of every bake
/// profile `data/mapgen*.json` (read by `ceasefire_package::road_exceptions`).
fn road_exceptions(data: &Path) -> Result<RoadExceptions, String> {
    let mut profiles = BTreeMap::new();
    for e in fs::read_dir(data).map_err(|e| format!("{}: {e}", data.display()))? {
        let p = e.map_err(|e| e.to_string())?.path();
        let mapgen = p.extension().is_some_and(|x| x == "json")
            && p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with("mapgen"));
        if mapgen {
            let text = fs::read_to_string(&p).map_err(|e| format!("{}: {e}", p.display()))?;
            profiles.insert(p.display().to_string(), text);
        }
    }
    ceasefire_package::road_exceptions(&profiles)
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
        for hit in ceasefire_package::forbidden_names(&cfg, &lang, &locale) {
            errors.push(format!(
                "{}: {}: real name «{}»",
                file.display(),
                hit.key,
                hit.name
            ));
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
