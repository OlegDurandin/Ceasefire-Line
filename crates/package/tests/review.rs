//! Stage 6 step 7: `review_scenario` — everything `sim check-data` says
//! about one scenario, as findings with an area and a place (hexes, the
//! core's issue, text keys) for the editor's «Проверка» panel.

mod common;

use std::collections::BTreeMap;

use ceasefire_package::{
    review_scenario, road_exceptions, Area, Code, Finding, Level, Review, ReviewContext,
    RoadExceptions, LOCALE_DIR,
};
use common::{config, data, locales, repo_root, scenario_files, scenario_ids};
use serde_json::{json, Value};

fn names() -> Value {
    serde_json::from_str(common::data_str("names_check.json")).expect("names_check.json")
}

/// The road exceptions of the repository's bake profiles.
fn exceptions() -> RoadExceptions {
    let mut profiles = BTreeMap::new();
    for e in std::fs::read_dir(repo_root().join("data"))
        .expect("data")
        .flatten()
    {
        let name = e.file_name().into_string().expect("name");
        if name.starts_with("mapgen") && name.ends_with(".json") {
            profiles.insert(
                name.clone(),
                std::fs::read_to_string(e.path()).expect("profile"),
            );
        }
    }
    road_exceptions(&profiles).expect("road exceptions")
}

fn review(id: &str, files: &BTreeMap<String, Vec<u8>>) -> Review {
    let names = names();
    let ex = exceptions();
    let cfg = config();
    review_scenario(
        &data(),
        files,
        &locales(),
        &ReviewContext {
            id: Some(id),
            names: Some(&names),
            road_exceptions: Some(&ex),
            card: Some(&cfg.card),
        },
    )
}

fn edit_json(files: &mut BTreeMap<String, Vec<u8>>, path: &str, f: impl FnOnce(&mut Value)) {
    let mut v: Value = serde_json::from_slice(&files[path]).expect("json");
    f(&mut v);
    files.insert(path.to_owned(), serde_json::to_vec(&v).expect("json"));
}

fn find(r: &Review, area: Area) -> Vec<&Finding> {
    r.findings.iter().filter(|f| f.area == area).collect()
}

/// The repository's scenarios pass: no error, no warning (as `sim check-data`).
#[test]
fn review_every_scenario_is_clean() {
    let ids = scenario_ids();
    assert!(ids.len() >= 18, "{ids:?}");
    for id in ids {
        let r = review(&id, &scenario_files(&id));
        assert!(r.findings.is_empty(), "{id}: {:?}", r.findings);
        assert!(r.units.is_some_and(|n| n > 0), "{id}");
    }
}

/// Each kind of problem lands in its area with its place: a unit off the
/// map (units, its hex and the core's issue), an event after the end
/// (events), a missing text (texts, the key), a real name and a name after
/// a preposition (names, the key), a stale bake (tiles), a card that is not
/// WebP (card); all reported at once.
#[test]
fn review_reports_every_area_with_its_place() {
    let id = "golan67";
    let mut files = scenario_files(id);
    edit_json(&mut files, "scenario.json", |s| {
        s["units"][0]["hex"] = json!([99, 99]);
        s["last_turn"] = json!(4);
    });
    edit_json(&mut files, "events.json", |e| {
        e["events"][0]["trigger"]["turn"] = json!(9);
        e["events"][0]["window"]["title"] = json!("event.golan67.no_such_title");
    });
    for lang in ["ru", "en"] {
        let path = format!("{LOCALE_DIR}/{lang}.json");
        edit_json(&mut files, &path, |t| {
            t["event.golan67.isr_reserves"] = json!(if lang == "ru" {
                "Даян приказал наступать на {target}"
            } else {
                "Dayan ordered the attack"
            });
        });
    }
    files.insert("card.webp".to_owned(), b"not a picture".to_vec());
    edit_json(&mut files, "map.json", |m| {
        let row = m["terrain"][0].as_str().expect("row").to_owned();
        let first = if row.starts_with('p') { "h" } else { "p" };
        m["terrain"][0] = json!(format!("{first}{}", &row[1..]));
    });
    let r = review(id, &files);
    assert!(r.units.is_some());
    let units = find(&r, Area::Units);
    assert!(
        units
            .iter()
            .any(|f| f.hexes == vec![[99, 99]] && f.issue.as_ref().is_some_and(|i| i["unit"] == 0)),
        "{units:?}"
    );
    let events = find(&r, Area::Events);
    assert!(
        events
            .iter()
            .any(|f| f.issue.as_ref().is_some_and(
                |i| i["kind"] == "event_turn_after_end" && i["event"] == "isr_reserves"
            )),
        "{events:?}"
    );
    let texts = find(&r, Area::Texts);
    assert!(
        texts
            .iter()
            .any(|f| f.keys.contains(&"event.golan67.no_such_title".to_owned())),
        "{texts:?}"
    );
    let names = find(&r, Area::Names);
    assert!(
        names.iter().any(|f| f.message.contains("Даян")
            && f.keys == vec!["event.golan67.isr_reserves".to_owned()]),
        "{names:?}"
    );
    assert!(
        names.iter().any(|f| f.message.contains("«на {target}»")),
        "{names:?}"
    );
    assert_eq!(find(&r, Area::Card).len(), 1, "{:?}", r.findings);
    let tiles = find(&r, Area::Tiles);
    assert!(
        tiles.len() == 1 && tiles[0].message.starts_with("перепечь тайлы golan67"),
        "{tiles:?}"
    );
    assert!(r.findings.iter().all(|f| f.level == Level::Error));
    // Designer 2026-12-17: each finding but a core issue has a code and its
    // params for the editor's texts `check.<code>`; the message stays.
    let code = |c: Code| r.findings.iter().find(|f| f.code == Some(c));
    let real: Vec<_> = r
        .findings
        .iter()
        .filter(|f| f.code == Some(Code::RealName))
        .collect();
    assert!(
        real.iter().any(|f| f.params["name"] == "Даян"
            && f.params["key"] == "event.golan67.isr_reserves"
            && f.params["file"] == "locale/ru.json"),
        "{real:?}"
    );
    assert_eq!(
        code(Code::NameAfterPreposition).expect("case").params["what"],
        "«на {target}»"
    );
    assert_eq!(code(Code::TilesRebake).expect("tiles").area, Area::Tiles);
    assert!(code(Code::Card).is_some());
    assert!(code(Code::KeysWithoutText)
        .is_some_and(|f| f.params["lang"] == "en"
            && f.params["keys"].contains("event.golan67.no_such_title")));
    assert!(r
        .findings
        .iter()
        .all(|f| f.issue.is_some() == f.code.is_none()));
    // Every param a finding carries is a placeholder of its texts.
    let ru: Value = serde_json::from_str(common::data_str("locale/ru.json")).expect("ru");
    let en: Value = serde_json::from_str(common::data_str("locale/en.json")).expect("en");
    for f in r.findings.iter().filter(|f| f.code.is_some()) {
        let key = format!("check.{}", f.code.expect("code").as_str());
        for name in f.params.keys() {
            for t in [&ru, &en] {
                let text = t[&key].as_str().unwrap_or_default();
                assert!(
                    text.contains(&format!("{{{name}}}")),
                    "{key}: no {{{name}}} in {text:?}"
                );
            }
        }
    }
    // One line for `sim check-data`: the core's issues together.
    let text = r.error_text().expect("errors");
    assert!(
        text.contains("scenario issues: {\"kind\":\"off_map\""),
        "{text}"
    );
}

/// R-AI-01: an AI sector hex on water or in neutral closed territory is a
/// warning with its hex; passable hexes are not. A package check (no
/// repository context) skips the content rules and the road audit.
#[test]
fn r_ai_01_sector_hexes_on_impassable_ground_warn() {
    let id = "sixday67";
    let mut files = scenario_files(id);
    // Dead Sea water (35,23), Lebanon (33,0), and a passable plain hex.
    edit_json(&mut files, "scenario.json", |s| {
        s["ai"]["sectors"][0]["hexes"] = json!([[35, 23], [33, 0], [30, 18]]);
    });
    let r = review(id, &files);
    let ai = find(&r, Area::Ai);
    assert_eq!(ai.len(), 2, "{ai:?}");
    assert!(ai.iter().all(|f| f.level == Level::Warning));
    assert_eq!(ai[0].hexes, vec![[35, 23]]);
    assert!(ai[0].message.contains("impassable"));
    assert!(ai[1].message.contains("neutral"));
    assert_eq!(ai[0].code, Some(Code::AiSectorImpassable));
    assert_eq!(ai[1].code, Some(Code::AiSectorNeutral));
    assert_eq!(ai[0].params["hex"], "[35, 23]");
    assert!(!ai[0].params["sector"].is_empty());
    assert!(r.error_text().is_none());
    let checked =
        ceasefire_package::check_scenario(&data(), &files, &locales()).expect("warnings only");
    assert_eq!(checked.warnings.len(), 2, "{:?}", checked.warnings);
}

/// The findings as the editor gets them (WASM): JSON with `level`, `area`,
/// `message` and the place fields only when there is a place.
#[test]
fn review_serializes_for_the_editor() {
    let id = "golan67";
    let mut files = scenario_files(id);
    edit_json(&mut files, "scenario.json", |s| {
        s["units"][0]["hex"] = json!([99, 99]);
    });
    let v = serde_json::to_value(review(id, &files)).expect("json");
    let f = &v["findings"][0];
    assert_eq!(f["level"], "error");
    assert_eq!(f["area"], "units");
    assert_eq!(f["hexes"], json!([[99, 99]]));
    assert_eq!(f["issue"]["kind"], "off_map");
    assert!(f.get("keys").is_none());
    assert!(f.get("code").is_none() && f.get("params").is_none());
    assert_eq!(v["units"], 12);
    edit_json(&mut files, "scenario.json", |s| {
        s["units"][0]["hex"] = json!([1, 1]);
    });
    files.insert("card.webp".to_owned(), b"not a picture".to_vec());
    let v = serde_json::to_value(review(id, &files)).expect("json");
    let card = v["findings"]
        .as_array()
        .expect("findings")
        .iter()
        .find(|f| f["area"] == "card")
        .expect("card");
    assert_eq!(card["code"], "card");
    assert!(card["params"]["error"].is_string());
}

/// Designer 2026-12-17: the «Проверка» tab shows findings in the interface
/// language — every code has a text `check.<code>` in ru and en with the
/// same placeholders; the ru text keeps the case rule (no placeholder after
/// a preposition, `case_hits`).
#[test]
fn review_codes_have_texts_in_every_language() {
    let ru: Value = serde_json::from_str(common::data_str("locale/ru.json")).expect("ru");
    let en: Value = serde_json::from_str(common::data_str("locale/en.json")).expect("en");
    let holes = |t: &str| -> Vec<String> {
        let mut out: Vec<String> = t
            .match_indices('{')
            .filter_map(|(i, _)| Some(t[i + 1..i + 1 + t[i + 1..].find('}')?].to_owned()))
            .collect();
        out.sort();
        out
    };
    let mut mine = serde_json::Map::new();
    for c in Code::ALL {
        let key = format!("check.{}", c.as_str());
        let (Some(r), Some(e)) = (ru[&key].as_str(), en[&key].as_str()) else {
            panic!("{key}: no text in ru or en");
        };
        assert!(!r.is_empty() && !e.is_empty(), "{key}");
        assert_eq!(holes(r), holes(e), "{key}: placeholders differ");
        mine.insert(key, json!(r));
    }
    let hits = ceasefire_package::case_hits(&Value::Object(mine));
    assert!(hits.is_empty(), "{hits:?}");
    let codes: std::collections::BTreeSet<_> = Code::ALL.iter().map(|c| c.as_str()).collect();
    assert_eq!(codes.len(), Code::ALL.len(), "duplicate code names");
}
