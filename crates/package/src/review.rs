//! Stage 6 step 7: everything `sim check-data` says about one scenario, as a
//! list — errors and warnings, each with what it is about (an area of the
//! editor) and where (hexes, the core's issue, text keys). One function for
//! `sim check-data`, the package check ([`crate::check_scenario`]) and the
//! editor's «Проверка» panel (WASM).
//!
//! What stays in `sim check-data`: the checks of the whole `data/` folder
//! (the menu `index.json` and its groups, the common locales, the academy
//! catalog and lesson solutions, the scenarios cut out by `build.json`).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use ceasefire_core::data::GameData;
use ceasefire_core::game::{GameState, ScenarioSetup};
use ceasefire_core::map_art::{art_fingerprint, rule_roads_fingerprint, RULE_ROADS_KEY, TILES_KEY};
use ceasefire_core::scenario::{
    load_map, load_map_objects, load_scenario, map_labels, offset_to_axial, validate,
    validate_map_objects,
};
use serde::Serialize;

use crate::card::{check_card, CardLimits};
use crate::names::forbidden_names;
use crate::texts::{merge, text_problems, Locales, LOCALE_DIR};

/// Stops `sim check-data` (and a package) or only tells.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Level {
    Error,
    Warning,
}

/// What a finding is about — the place in the editor that fixes it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Area {
    /// The files do not load, a game does not start, scenario-wide fields.
    Scenario,
    Units,
    /// Sources, cities, objectives, key hexes, exits, neutral zones, victory.
    Objectives,
    /// Events and decisions (R-EVT-01/02).
    Events,
    /// The scenario's texts: complete, in every language, own keys.
    Texts,
    /// AGENTS.md «Содержание и тон»: real names; R-UI-04: names after a preposition.
    Names,
    /// The card picture `card.webp`.
    Card,
    /// The baked tiles against `map.json` (R-UI-01).
    Tiles,
    /// The road audit of the baked tiles (R-UI-01).
    Roads,
    /// R-AI-01: AI sectors.
    Ai,
}

/// What a finding says, for the editor's texts `check.<code>` (designer
/// 2026-12-17: the «Проверка» tab speaks the interface language; `sim
/// check-data` keeps printing [`Finding::message`]). A core issue has no
/// code: the editor names it by `issue.<kind>`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Code {
    NoScenarioJson,
    NoMapJson,
    NotUtf8,
    ScenarioLoad,
    GameStart,
    Card,
    LabelNoText,
    RealName,
    NameAfterPreposition,
    AiSectorsBad,
    AiSectorOffMap,
    AiSectorNeutral,
    AiSectorImpassable,
    TilesJsonBad,
    TilesMapBad,
    RuleRoadsChanged,
    TilesRebake,
    TilesNoFingerprint,
    RoadAuditMapBad,
    RoadAuditStale,
    RoadNotDrawn,
    TrackNotDrawn,
    RoadUnruled,
    RoadExceptionStale,
    NoCommonLocales,
    LocaleBadFile,
    LocaleBad,
    LocaleMissingLang,
    LocaleKeysMissing,
    LocaleKeysTwice,
    JsonBad,
    KeysWithoutText,
}

impl Code {
    pub const ALL: &'static [Code] = &[
        Code::NoScenarioJson,
        Code::NoMapJson,
        Code::NotUtf8,
        Code::ScenarioLoad,
        Code::GameStart,
        Code::Card,
        Code::LabelNoText,
        Code::RealName,
        Code::NameAfterPreposition,
        Code::AiSectorsBad,
        Code::AiSectorOffMap,
        Code::AiSectorNeutral,
        Code::AiSectorImpassable,
        Code::TilesJsonBad,
        Code::TilesMapBad,
        Code::RuleRoadsChanged,
        Code::TilesRebake,
        Code::TilesNoFingerprint,
        Code::RoadAuditMapBad,
        Code::RoadAuditStale,
        Code::RoadNotDrawn,
        Code::TrackNotDrawn,
        Code::RoadUnruled,
        Code::RoadExceptionStale,
        Code::NoCommonLocales,
        Code::LocaleBadFile,
        Code::LocaleBad,
        Code::LocaleMissingLang,
        Code::LocaleKeysMissing,
        Code::LocaleKeysTwice,
        Code::JsonBad,
        Code::KeysWithoutText,
    ];

    /// The name in JSON and in the text key `check.<name>`.
    pub fn as_str(self) -> &'static str {
        match self {
            Code::NoScenarioJson => "no_scenario_json",
            Code::NoMapJson => "no_map_json",
            Code::NotUtf8 => "not_utf8",
            Code::ScenarioLoad => "scenario_load",
            Code::GameStart => "game_start",
            Code::Card => "card",
            Code::LabelNoText => "label_no_text",
            Code::RealName => "real_name",
            Code::NameAfterPreposition => "name_after_preposition",
            Code::AiSectorsBad => "ai_sectors_bad",
            Code::AiSectorOffMap => "ai_sector_off_map",
            Code::AiSectorNeutral => "ai_sector_neutral",
            Code::AiSectorImpassable => "ai_sector_impassable",
            Code::TilesJsonBad => "tiles_json_bad",
            Code::TilesMapBad => "tiles_map_bad",
            Code::RuleRoadsChanged => "rule_roads_changed",
            Code::TilesRebake => "tiles_rebake",
            Code::TilesNoFingerprint => "tiles_no_fingerprint",
            Code::RoadAuditMapBad => "road_audit_map_bad",
            Code::RoadAuditStale => "road_audit_stale",
            Code::RoadNotDrawn => "road_not_drawn",
            Code::TrackNotDrawn => "track_not_drawn",
            Code::RoadUnruled => "road_unruled",
            Code::RoadExceptionStale => "road_exception_stale",
            Code::NoCommonLocales => "no_common_locales",
            Code::LocaleBadFile => "locale_bad_file",
            Code::LocaleBad => "locale_bad",
            Code::LocaleMissingLang => "locale_missing_lang",
            Code::LocaleKeysMissing => "locale_keys_missing",
            Code::LocaleKeysTwice => "locale_keys_twice",
            Code::JsonBad => "json_bad",
            Code::KeysWithoutText => "keys_without_text",
        }
    }
}

/// One thing the check says.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Finding {
    pub level: Level,
    pub area: Area,
    /// The text `sim check-data` prints (English, as the CLI).
    pub message: String,
    /// The editor's text `check.<code>` (none — a core issue, see `issue`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub code: Option<Code>,
    /// The placeholders of that text (`{name}` → value).
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub params: BTreeMap<String, String>,
    /// The core's `ScenarioIssue` (JSON, `kind` and its fields) when the core found it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub issue: Option<serde_json::Value>,
    /// Hexes in offset coordinates `[col, row]` (as in the files).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub hexes: Vec<[i32; 2]>,
    /// Text keys it is about.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub keys: Vec<String>,
}

impl Finding {
    fn new(level: Level, area: Area, code: Option<Code>, message: impl Into<String>) -> Self {
        Finding {
            level,
            area,
            message: message.into(),
            code,
            params: BTreeMap::new(),
            issue: None,
            hexes: Vec::new(),
            keys: Vec::new(),
        }
    }

    fn error(area: Area, code: Code, message: impl Into<String>) -> Self {
        Self::new(Level::Error, area, Some(code), message)
    }

    fn warning(area: Area, code: Code, message: impl Into<String>) -> Self {
        Self::new(Level::Warning, area, Some(code), message)
    }

    /// An error whose message is also its `{error}` param.
    fn failed(area: Area, code: Code, message: impl Into<String>) -> Self {
        let message = message.into();
        Self::error(area, code, message.clone()).with("error", message)
    }

    fn with(mut self, name: &str, value: impl Into<String>) -> Self {
        self.params.insert(name.to_owned(), value.into());
        self
    }

    fn hexes(mut self, hexes: Vec<[i32; 2]>) -> Self {
        self.hexes = hexes;
        self
    }

    fn keys(mut self, keys: Vec<String>) -> Self {
        self.keys = keys;
        self
    }
}

/// The check of one scenario: its unit count (when it loads) and the findings
/// in the order `sim check-data` meets them.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Review {
    pub units: Option<usize>,
    pub findings: Vec<Finding>,
}

impl Review {
    pub fn errors(&self) -> impl Iterator<Item = &Finding> {
        self.findings.iter().filter(|f| f.level == Level::Error)
    }

    pub fn warnings(&self) -> impl Iterator<Item = &Finding> {
        self.findings.iter().filter(|f| f.level == Level::Warning)
    }

    /// The errors as one line: the core's issues together («scenario
    /// issues: …», as before step 7), the rest by their message; `None` —
    /// no error.
    pub fn error_text(&self) -> Option<String> {
        let mut parts: Vec<String> = Vec::new();
        let mut issues: Vec<String> = Vec::new();
        for f in self.errors() {
            match &f.issue {
                Some(_) => {
                    if issues.is_empty() {
                        parts.push(String::new());
                    }
                    issues.push(f.message.clone());
                }
                None => parts.push(f.message.clone()),
            }
        }
        if parts.is_empty() {
            return None;
        }
        let joined: Vec<String> = parts
            .into_iter()
            .map(|p| {
                if p.is_empty() {
                    format!("scenario issues: {}", issues.join(", "))
                } else {
                    p
                }
            })
            .collect();
        Some(joined.join("; "))
    }
}

/// R-UI-01 (designer 2026-12-05): `bake.road_exceptions` of the bake
/// profiles `data/mapgen*.json` as (scenario, kind, "col,row/col,row").
pub type RoadExceptions = BTreeSet<(String, String, String)>;

/// What the check needs beyond the scenario's files and the common texts.
#[derive(Debug, Clone, Copy, Default)]
pub struct ReviewContext<'a> {
    /// The scenario's folder name (messages, road exceptions); none — the
    /// `id` of `scenario.json`.
    pub id: Option<&'a str>,
    /// `data/names_check.json`: the repository's content rules on the
    /// scenario's own texts (real names, names after a preposition); none —
    /// not checked (a package from elsewhere).
    pub names: Option<&'a serde_json::Value>,
    /// The bake profiles' road exceptions; none — no road audit.
    pub road_exceptions: Option<&'a RoadExceptions>,
    /// `data/package.json` `card`; none — the card picture is not checked here.
    pub card: Option<&'a CardLimits>,
}

fn utf8<'a>(files: &'a BTreeMap<String, Vec<u8>>, name: &str) -> Result<Option<&'a str>, String> {
    files
        .get(name)
        .map(|b| std::str::from_utf8(b).map_err(|e| format!("{name}: not UTF-8 ({e})")))
        .transpose()
}

/// A file that is not UTF-8 (`message` — from [`utf8`]).
fn not_utf8(area: Area, name: &str, message: String) -> Finding {
    Finding::error(area, Code::NotUtf8, message).with("file", name)
}

/// Checks one scenario's files (paths relative to its folder) against the
/// tables and the common texts — everything `sim check-data` checks per
/// scenario, all at once.
pub fn review_scenario(
    data: &Arc<GameData>,
    files: &BTreeMap<String, Vec<u8>>,
    common: &Locales,
    ctx: &ReviewContext,
) -> Review {
    let mut out = Vec::new();
    let mut units = None;
    let scenario = match utf8(files, "scenario.json") {
        Ok(Some(s)) => Some(s),
        Ok(None) => {
            out.push(Finding::error(
                Area::Scenario,
                Code::NoScenarioJson,
                "no scenario.json in the package",
            ));
            None
        }
        Err(e) => {
            out.push(not_utf8(Area::Scenario, "scenario.json", e));
            None
        }
    };
    let map = match utf8(files, "map.json") {
        Ok(Some(s)) => Some(s),
        Ok(None) => {
            out.push(Finding::error(
                Area::Scenario,
                Code::NoMapJson,
                "no map.json in the package",
            ));
            None
        }
        Err(e) => {
            out.push(not_utf8(Area::Scenario, "map.json", e));
            None
        }
    };
    let events = utf8(files, "events.json").unwrap_or_else(|e| {
        out.push(not_utf8(Area::Events, "events.json", e));
        None
    });
    let id = ctx
        .id
        .map(str::to_owned)
        .or_else(|| {
            scenario
                .and_then(|s| serde_json::from_str::<serde_json::Value>(s).ok())
                .and_then(|v| v["id"].as_str().map(str::to_owned))
        })
        .unwrap_or_else(|| "scenario".to_owned());
    let setup = match (scenario, map) {
        (Some(s), Some(m)) => match load_scenario(s, m, events) {
            Ok(setup) => Some(setup),
            Err(e) => {
                out.push(Finding::failed(
                    Area::Scenario,
                    Code::ScenarioLoad,
                    e.to_string(),
                ));
                None
            }
        },
        _ => None,
    };
    // Designer 2026-12-07: the texts are complete (common + own), no key in both.
    let own = texts(common, files, ctx, &mut out);
    if let Some(limits) = ctx.card {
        if let Err(e) = check_card(files, limits) {
            out.push(Finding::failed(Area::Card, Code::Card, e.to_string()));
        }
    }
    let (Some(scenario), Some(map), Some(setup)) = (scenario, map, setup) else {
        return Review {
            units,
            findings: out,
        };
    };
    units = Some(setup.units.len());
    // R-UI-02: map labels name text keys.
    match map_labels(map) {
        Ok(labels) => {
            let all = merge(common, &own);
            for l in labels {
                if !all.values().all(|t| t.contains_key(&l.key)) {
                    out.push(
                        Finding::error(
                            Area::Texts,
                            Code::LabelNoText,
                            format!("texts: map.json: label key {} has no text", l.key),
                        )
                        .with("key", l.key.as_str())
                        .keys(vec![l.key.clone()]),
                    );
                }
            }
        }
        Err(e) => out.push(Finding::failed(
            Area::Scenario,
            Code::ScenarioLoad,
            e.to_string(),
        )),
    }
    // The core's scenario checks (units, markers, victory, events, …) are errors.
    let mut issues = validate(data, &setup);
    match load_map_objects(scenario) {
        Ok(objects) => issues.extend(validate_map_objects(&setup.map, &objects)),
        Err(e) => out.push(Finding::failed(
            Area::Scenario,
            Code::ScenarioLoad,
            e.to_string(),
        )),
    }
    let clean = issues.is_empty();
    for i in issues {
        let text = serde_json::to_string(&i).unwrap_or_else(|_| format!("{i:?}"));
        let v = serde_json::to_value(&i).unwrap_or(serde_json::Value::Null);
        out.push(issue_finding(v, text));
    }
    // R-AI-01: AI sector hexes a ground unit cannot stand on — warnings.
    match sector_warnings(scenario, data, &setup) {
        Ok(w) => out.extend(w),
        Err(e) => out.push(Finding::failed(Area::Ai, Code::AiSectorsBad, e)),
    }
    if clean {
        if let Err(e) = GameState::new(Arc::clone(data), setup) {
            out.push(Finding::failed(
                Area::Scenario,
                Code::GameStart,
                e.to_string(),
            ));
        }
    }
    // R-UI-01: the baked tiles paint this map.json; the road audit.
    let tiles = utf8(files, "tiles.json").unwrap_or_else(|e| {
        out.push(not_utf8(Area::Tiles, "tiles.json", e));
        None
    });
    let year = start_year(scenario);
    out.extend(check_tiles(&id, map, year, tiles, "map.json"));
    if let (Some(ex), Some(tiles)) = (ctx.road_exceptions, tiles) {
        out.extend(road_audit(&id, map, tiles, ex));
    }
    Review {
        units,
        findings: out,
    }
}

/// The texts' findings; the scenario's own texts (empty when they are broken).
fn texts(
    common: &Locales,
    files: &BTreeMap<String, Vec<u8>>,
    ctx: &ReviewContext,
    out: &mut Vec<Finding>,
) -> Locales {
    let (own, problems) = text_problems(common, files);
    for p in problems {
        let mut f =
            Finding::error(Area::Texts, p.code, format!("texts: {}", p.message)).keys(p.keys);
        f.params = p.params;
        out.push(f);
    }
    let Some(cfg) = ctx.names else {
        return own;
    };
    // AGENTS.md «Содержание и тон»: no real names outside briefings.
    for (lang, texts) in &own {
        let v = serde_json::to_value(texts).unwrap_or_default();
        for hit in forbidden_names(cfg, lang, &v) {
            out.push(
                Finding::error(
                    Area::Names,
                    Code::RealName,
                    format!(
                        "{LOCALE_DIR}/{lang}.json: {}: real name «{}» (data/names_check.json)",
                        hit.key, hit.name
                    ),
                )
                .with("file", format!("{LOCALE_DIR}/{lang}.json"))
                .with("key", hit.key.as_str())
                .with("name", hit.name.as_str())
                .keys(vec![hit.key]),
            );
        }
    }
    // R-UI-04 (designer 2026-12-07): no name placeholder after a preposition.
    if let Some(ru) = own.get("ru") {
        let v = serde_json::to_value(ru).unwrap_or_default();
        for (key, what) in case_hits(&v) {
            out.push(
                Finding::error(
                    Area::Names,
                    Code::NameAfterPreposition,
                    format!(
                        "{LOCALE_DIR}/ru.json: {key}: {what} — a name placeholder after a preposition (put the name after a colon or dash)"
                    ),
                )
                .with("file", format!("{LOCALE_DIR}/ru.json"))
                .with("key", key.as_str())
                .with("what", what)
                .keys(vec![key]),
            );
        }
    }
    own
}

/// The area of a core issue (by its `kind` and fields) and its hexes;
/// `text` — the issue as JSON in the core's field order (the message).
fn issue_finding(v: serde_json::Value, text: String) -> Finding {
    let kind = v["kind"].as_str().unwrap_or_default();
    let area = if v.get("event").is_some()
        || kind.starts_with("event_")
        || kind.starts_with("decision")
        || matches!(
            kind,
            "duplicate_event"
                | "duplicate_decision"
                | "unknown_nation"
                | "effect_nation_other_side"
        ) {
        Area::Events
    } else if v.get("unit").is_some()
        || matches!(kind, "layer_clash" | "no_hq" | "nation_on_two_sides")
    {
        Area::Units
    } else if kind.starts_with("marker_")
        || kind.starts_with("victory_")
        || matches!(
            kind,
            "neutral"
                | "duplicate_marker"
                | "duplicate_victory"
                | "decisive_below_victory"
                | "sudden_death_over100"
        )
    {
        Area::Objectives
    } else {
        Area::Scenario
    };
    let hexes = ["hex", "a", "b"]
        .iter()
        .filter_map(|k| {
            let h = v.get(*k)?.as_array()?;
            Some([
                i32::try_from(h.first()?.as_i64()?).ok()?,
                i32::try_from(h.get(1)?.as_i64()?).ok()?,
            ])
        })
        .collect();
    let mut f = Finding::new(Level::Error, area, None, text).hexes(hexes);
    f.issue = Some(v);
    f
}

fn start_year(scenario: &str) -> Option<i64> {
    serde_json::from_str::<serde_json::Value>(scenario)
        .ok()
        .and_then(|s| s["start_date"].as_str()?.get(..4)?.parse().ok())
}

/// R-UI-01 (designer 2026-11-30): a baked map's `tiles.json` keeps the
/// fingerprint of the map.json it painted (`ceasefire_core::map_art`); a
/// different fingerprint means the terrain, the frame or the drawn roads
/// changed after the bake — an error; rule roads changed after a bake with
/// the fallback — a warning. No tiles.json — nothing to check. `what` names
/// the map in the message («map.json», «the cut-out of …»).
pub fn check_tiles(
    id: &str,
    map: &str,
    year: Option<i64>,
    tiles: Option<&str>,
    what: &str,
) -> Vec<Finding> {
    let mut out = Vec::new();
    let Some(text) = tiles else {
        return out;
    };
    let tiles: serde_json::Value = match serde_json::from_str(text) {
        Ok(v) => v,
        Err(e) => {
            return vec![Finding::error(
                Area::Tiles,
                Code::TilesJsonBad,
                format!("{id}/tiles.json: {e}"),
            )
            .with("error", e.to_string())]
        }
    };
    let now = match art_fingerprint(map, year) {
        Ok(h) => h,
        Err(e) => {
            return vec![
                Finding::error(Area::Tiles, Code::TilesMapBad, format!("{id}: {e}"))
                    .with("error", e.to_string()),
            ]
        }
    };
    if let Some(before) = tiles[RULE_ROADS_KEY].as_str() {
        match load_map(map) {
            Ok((rule_map, _)) => {
                let current = rule_roads_fingerprint(&rule_map);
                if before != current {
                    out.push(Finding::warning(
                        Area::Tiles,
                        Code::RuleRoadsChanged,
                        format!("rule roads changed after bake ({before} → {current}); re-bake to show current roads"),
                    ));
                }
            }
            Err(e) => out.push(
                Finding::error(Area::Tiles, Code::TilesMapBad, format!("{id}: {e}"))
                    .with("error", e.to_string()),
            ),
        }
    }
    match tiles[TILES_KEY].as_str() {
        Some(h) if h == now => {}
        Some(h) => out.push(Finding::error(
            Area::Tiles,
            Code::TilesRebake,
            format!(
                "перепечь тайлы {id}: {what} paints differently from the bake \
                 (terrain, frame or drawn roads; tiles.json {TILES_KEY} {h}, now {now}); \
                 run `cargo run -p mapgen -- bake --map data/scenarios/{id} ...`"
            ),
        )),
        None => out.push(Finding::error(
            Area::Tiles,
            Code::TilesNoFingerprint,
            format!(
                "{id}/tiles.json: no {TILES_KEY}; re-bake, or write it for the current map.json"
            ),
        )),
    }
    out
}

/// R-UI-01 (designer 2026-12-05): the road exceptions of the bake profiles
/// (`data/mapgen*.json` texts by file name).
pub fn road_exceptions(profiles: &BTreeMap<String, String>) -> Result<RoadExceptions, String> {
    let mut out = RoadExceptions::new();
    for (name, text) in profiles {
        let v: serde_json::Value =
            serde_json::from_str(text).map_err(|e| format!("{name}: {e}"))?;
        for e in v
            .pointer("/bake/road_exceptions")
            .and_then(|x| x.as_array())
            .into_iter()
            .flatten()
        {
            let bad = || format!("{name}: bad road exception {e}");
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

/// The two hexes of a side "c,r/c,r".
fn side_hexes(side: &str) -> Vec<[i32; 2]> {
    side.split('/')
        .filter_map(|h| {
            let (c, r) = h.split_once(',')?;
            Some([c.trim().parse().ok()?, r.trim().parse().ok()?])
        })
        .collect()
}

/// R-UI-01 (designer 2026-12-05): the road audit of the baked tiles
/// (`road_audit` of tiles.json, written by `mapgen bake` / `road-audit
/// --write`) against the profiles' known exceptions — a drawn road without a
/// rule road, a rule road the tiles do not draw (a bake without the
/// fallback), an exception that no longer differs. No record — nothing.
pub fn road_audit(id: &str, map: &str, tiles: &str, exceptions: &RoadExceptions) -> Vec<Finding> {
    let Ok(tiles) = serde_json::from_str::<serde_json::Value>(tiles) else {
        return Vec::new(); // check_tiles reports it
    };
    let audit = &tiles["road_audit"];
    if audit.is_null() {
        return Vec::new();
    }
    let rule_map = match load_map(map) {
        Ok((m, _)) => m,
        Err(e) => {
            return vec![
                Finding::error(Area::Roads, Code::RoadAuditMapBad, format!("{id}: {e}"))
                    .with("error", e.to_string()),
            ]
        }
    };
    let now = rule_roads_fingerprint(&rule_map);
    if audit["rule_roads_fnv1a64"].as_str() != Some(now.as_str()) {
        return vec![Finding::warning(
            Area::Roads,
            Code::RoadAuditStale,
            format!(
                "the road audit of tiles.json is for other rule roads; run `mapgen road-audit \
                 --write` (or re-bake) for {id}"
            ),
        )];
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
    let mut found = BTreeSet::new();
    for (key, kind, what, code) in [
        (
            "missing_roads",
            "road",
            "rule road not drawn, side",
            Code::RoadNotDrawn,
        ),
        (
            "missing_tracks",
            "track",
            "rule track not drawn, side",
            Code::TrackNotDrawn,
        ),
        (
            "unruled",
            "unruled",
            "road drawn, not in the rules, side",
            Code::RoadUnruled,
        ),
    ] {
        for side in sides(key) {
            let entry = (id.to_owned(), kind.to_owned(), side);
            if exceptions.contains(&entry) {
                found.insert(entry);
            } else if kind == "unruled" || !fallback {
                // A bake with the fallback paints the missing rule sides.
                out.push(
                    Finding::warning(Area::Roads, code, format!("{what} {}", entry.2))
                        .with("side", entry.2.as_str())
                        .hexes(side_hexes(&entry.2)),
                );
            }
        }
    }
    for e in exceptions
        .iter()
        .filter(|e| e.0 == id && !found.contains(*e))
    {
        out.push(
            Finding::warning(
                Area::Roads,
                Code::RoadExceptionStale,
                format!(
                    "road exception {} {} no longer differs; remove it from bake.road_exceptions",
                    e.1, e.2
                ),
            )
            .with("kind", e.1.as_str())
            .with("side", e.2.as_str())
            .hexes(side_hexes(&e.2)),
        );
    }
    out
}

/// R-AI-01: hexes of the scenario's AI sectors (`ai.sectors[].hexes`) that no
/// ground unit can enter — water, mountains without a pass, neutral closed
/// territory (R-MOVE-06). Warnings, not errors: a sector is only a hint.
pub fn sector_warnings(
    scenario: &str,
    data: &GameData,
    setup: &ScenarioSetup,
) -> Result<Vec<Finding>, String> {
    let v: serde_json::Value =
        serde_json::from_str(scenario).map_err(|e| format!("scenario.json: {e}"))?;
    let closed: BTreeSet<_> = setup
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
            let off = [c as i32, r as i32];
            let hex = offset_to_axial(off);
            let what = match setup.map.cell(hex) {
                None => Some(("off the map", Code::AiSectorOffMap)),
                Some(_) if closed.contains(&hex) => {
                    Some(("neutral closed territory", Code::AiSectorNeutral))
                }
                Some(cell) => data
                    .terrain
                    .get(&cell.terrain)
                    .is_ok_and(|t| t.def.impassable || (t.def.requires_pass && !cell.pass))
                    .then_some(("impassable terrain", Code::AiSectorImpassable)),
            };
            if let Some((what, code)) = what {
                out.push(
                    Finding::warning(
                        Area::Ai,
                        code,
                        format!("AI sector {id}: hex [{c}, {r}] is {what}"),
                    )
                    .with("sector", id)
                    .with("hex", format!("[{c}, {r}]"))
                    .hexes(vec![off]),
                );
            }
        }
    }
    Ok(out)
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

/// R-UI-04 (designer 2026-12-07): (key, «preposition {name}») for every name
/// placeholder of a Russian locale whose previous word (an opening « may
/// stand between) is a preposition — names are not declined, so «За {side}»
/// would read «За Сирия».
pub fn case_hits(locale: &serde_json::Value) -> Vec<(String, String)> {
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

    /// R-UI-01 (designer 2026-11-30): tiles baked from another map.json ask
    /// for a re-bake; the same map passes; no tiles — nothing to check.
    #[test]
    fn r_ui_01_stale_tiles_ask_for_a_rebake() {
        let map = r#"{"geo": {"bbox": [0, 0, 1, 1], "hex_km": 10}, "width": 1, "height": 1,
            "legend": {"p": {"terrain": "plain"}, "h": {"terrain": "hills"}}, "terrain": ["p"]}"#;
        assert!(check_tiles("t", map, None, None, "map.json").is_empty());
        let hash = art_fingerprint(map, None).expect("hash");
        let tiles = format!(r#"{{"map_fnv1a64": "{hash}"}}"#);
        assert!(check_tiles("t", map, None, Some(&tiles), "map.json").is_empty());
        let stale = check_tiles(
            "t",
            &map.replace(r#"["p"]"#, r#"["h"]"#),
            None,
            Some(&tiles),
            "map.json",
        );
        assert_eq!(stale.len(), 1);
        assert_eq!(stale[0].level, Level::Error);
        assert!(
            stale[0].message.starts_with("перепечь тайлы t"),
            "{stale:?}"
        );
        assert_eq!(check_tiles("t", map, None, Some("{}"), "map.json").len(), 1);
    }

    /// R-UI-01 (designer 2026-12-05): the road audit of tiles.json warns
    /// about drawn roads without rule roads and undrawn rule roads, except
    /// the profiles' known exceptions; a stale exception and a stale audit
    /// are warnings too. Each names the side's hexes.
    #[test]
    fn r_ui_01_road_audit_warns_unless_excepted() {
        let map = r#"{"geo": {"bbox": [0, 0, 1, 1], "hex_km": 10}, "width": 3, "height": 3,
            "legend": {"p": {"terrain": "plain"}}, "terrain": ["ppp", "ppp", "ppp"],
            "control_legend": {}, "control": ["...", "...", "..."],
            "roads": [[[0, 0], [1, 0]]]}"#;
        let (rule_map, _) = load_map(map).expect("map");
        let hash = rule_roads_fingerprint(&rule_map);
        let tiles = |fallback: bool, hash: &str| {
            let mut t = json!({"road_audit": {"rule_roads_fnv1a64": hash,
                "missing_roads": ["0,0/1,0"], "missing_tracks": [],
                "unruled": ["1,1/1,2", "0,1/0,2"]}});
            if fallback {
                t[RULE_ROADS_KEY] = json!(hash);
            }
            t.to_string()
        };
        let profiles = BTreeMap::from([(
            "mapgen-t.json".to_owned(),
            json!({"bake": {"road_exceptions": [
                {"scenario": "t", "side": [[1, 2], [1, 1]], "kind": "unruled", "note": ""},
                {"scenario": "t", "side": [[2, 0], [2, 1]], "kind": "road", "note": ""},
                {"scenario": "u", "side": [[0, 1], [0, 2]], "kind": "unruled", "note": ""}
            ]}})
            .to_string(),
        )]);
        let ex = road_exceptions(&profiles).expect("exceptions");
        assert_eq!(ex.len(), 3);
        let w = road_audit("t", map, &tiles(false, &hash), &ex);
        assert_eq!(w.len(), 3, "{w:?}");
        assert!(w
            .iter()
            .all(|f| f.level == Level::Warning && f.area == Area::Roads));
        assert!(
            w[0].message
                .starts_with("rule road not drawn, side 0,0/1,0"),
            "{w:?}"
        );
        assert_eq!(w[0].hexes, vec![[0, 0], [1, 0]]);
        assert!(
            w[1].message
                .starts_with("road drawn, not in the rules, side 0,1/0,2"),
            "{w:?}"
        );
        assert!(
            w[2].message.contains("road 2,0/2,1 no longer differs"),
            "{w:?}"
        );
        // The fallback of the bake paints the missing rule side.
        assert_eq!(road_audit("t", map, &tiles(true, &hash), &ex).len(), 2);
        let w = road_audit("t", map, &tiles(false, "other"), &ex);
        assert!(w.len() == 1 && w[0].message.contains("road-audit"), "{w:?}");
        let bad = BTreeMap::from([(
            "mapgen-x.json".to_owned(),
            json!({"bake": {"road_exceptions": [{"scenario": "t", "side": [[1, 2]], "kind": "road"}]}}).to_string(),
        )]);
        assert!(road_exceptions(&bad).is_err());
    }

    fn issue(v: serde_json::Value) -> Finding {
        let text = v.to_string();
        issue_finding(v, text)
    }

    #[test]
    fn core_issues_go_to_their_area_with_their_hexes() {
        let f = issue(json!({"kind": "off_map", "unit": 3, "hex": [9, 9]}));
        assert_eq!((f.area, f.hexes.clone()), (Area::Units, vec![[9, 9]]));
        let f = issue(json!({"kind": "event_no_crossing", "event": "e", "a": [1, 2], "b": [1, 3]}));
        assert_eq!(
            (f.area, f.hexes.clone()),
            (Area::Events, vec![[1, 2], [1, 3]])
        );
        assert_eq!(
            issue(json!({"kind": "decision_turns", "id": "d"})).area,
            Area::Events
        );
        assert_eq!(issue(json!({"kind": "no_hq", "side": 1})).area, Area::Units);
        assert_eq!(
            issue(json!({"kind": "marker_impassable", "what": "city", "hex": [0, 0]})).area,
            Area::Objectives
        );
        assert_eq!(
            issue(
                json!({"kind": "decisive_below_victory", "side": 0, "decisive": 1, "victory": 2})
            )
            .area,
            Area::Objectives
        );
        assert_eq!(
            issue(json!({"kind": "last_turn_before_start", "start_turn": 3, "last_turn": 2})).area,
            Area::Scenario
        );
    }

    #[test]
    fn error_text_keeps_the_core_issues_together() {
        let r = Review {
            units: Some(1),
            findings: vec![
                Finding::error(Area::Texts, Code::LocaleBad, "texts: x"),
                issue(json!({"kind": "no_hq", "side": 1})),
                Finding::warning(Area::Ai, Code::AiSectorOffMap, "w"),
                issue(json!({"kind": "no_hq", "side": 0})),
            ],
        };
        assert_eq!(
            r.error_text().as_deref(),
            Some(
                r#"texts: x; scenario issues: {"kind":"no_hq","side":1}, {"kind":"no_hq","side":0}"#
            )
        );
        assert_eq!(r.warnings().count(), 1);
        let none = Review {
            units: None,
            findings: vec![Finding::warning(Area::Ai, Code::AiSectorOffMap, "w")],
        };
        assert_eq!(none.error_text(), None);
    }
}
