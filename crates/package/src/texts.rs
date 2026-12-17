//! The texts of a scenario (designer 2026-12-07, stage 6 step 2): the keys
//! of its own names, events and briefing live in the scenario folder,
//! `locale/<lang>.json`, one file per interface language of `data/locale`;
//! the common `data/locale/<lang>.json` keep the interface and the keys
//! several scenarios share. The game sees common + scenario texts merged; a
//! key in both is an error, and every key the scenario's files name must
//! have a text in every language — the same check for `sim check-data`,
//! `sim package` and the editor (WASM).

use std::collections::{BTreeMap, BTreeSet};

use crate::review::Code;
use crate::PackageError;

/// Texts by language: language → key → text.
pub type Locales = BTreeMap<String, BTreeMap<String, String>>;

/// The folder of a scenario's texts inside its folder (and its package).
pub const LOCALE_DIR: &str = "locale";

/// How many missing keys an error lists before «and N more».
const LIST: usize = 12;

fn texts_err(msg: String) -> PackageError {
    PackageError::Texts(msg)
}

/// One locale file: a JSON object of strings.
pub fn parse_locale(name: &str, bytes: &[u8]) -> Result<BTreeMap<String, String>, PackageError> {
    let v: serde_json::Value =
        serde_json::from_slice(bytes).map_err(|e| texts_err(format!("{name}: {e}")))?;
    let obj = v
        .as_object()
        .ok_or_else(|| texts_err(format!("{name}: not a JSON object")))?;
    obj.iter()
        .map(|(k, v)| {
            v.as_str()
                .map(|s| (k.clone(), s.to_owned()))
                .ok_or_else(|| texts_err(format!("{name}: `{k}` is not a string")))
        })
        .collect()
}

/// The common locales from `{"ru": {…}, "en": {…}}` (the editor hands them
/// to WASM as one JSON text).
pub fn parse_locales(text: &str) -> Result<Locales, PackageError> {
    let v: serde_json::Value =
        serde_json::from_str(text).map_err(|e| texts_err(format!("common locales: {e}")))?;
    let obj = v
        .as_object()
        .ok_or_else(|| texts_err("common locales: not a JSON object".to_owned()))?;
    let mut out = Locales::new();
    for (lang, texts) in obj {
        let bytes = serde_json::to_vec(texts).map_err(|e| texts_err(e.to_string()))?;
        out.insert(
            lang.clone(),
            parse_locale(&format!("data/locale/{lang}.json"), &bytes)?,
        );
    }
    Ok(out)
}

/// A string that names a locale key: dotted segments, the first one a
/// namespace of the known keys (`formation`, `event`, `briefing`, …).
fn key_like(s: &str, namespaces: &BTreeSet<&str>) -> bool {
    let mut parts = s.split('.');
    let Some(first) = parts.next() else {
        return false;
    };
    let mut rest = 0;
    for p in parts {
        if p.is_empty() || !p.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
            return false;
        }
        rest += 1;
    }
    rest > 0 && namespaces.contains(first)
}

fn collect_keys(v: &serde_json::Value, namespaces: &BTreeSet<&str>, out: &mut BTreeSet<String>) {
    match v {
        serde_json::Value::String(s) if key_like(s, namespaces) => {
            out.insert(s.clone());
        }
        serde_json::Value::Array(a) => a.iter().for_each(|x| collect_keys(x, namespaces, out)),
        serde_json::Value::Object(o) => o.values().for_each(|x| collect_keys(x, namespaces, out)),
        _ => {}
    }
}

fn listed(keys: &[&String]) -> String {
    let shown: Vec<&str> = keys.iter().take(LIST).map(|k| k.as_str()).collect();
    let more = keys.len().saturating_sub(LIST);
    if more > 0 {
        format!("{} and {more} more", shown.join(", "))
    } else {
        shown.join(", ")
    }
}

/// A problem of a scenario's texts: the message ([`check_texts`] returns the
/// first one), the keys it is about (all of them, for the editor) and its
/// code and params for the editor's texts `check.<code>` (designer 2026-12-17).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextProblem {
    pub message: String,
    pub keys: Vec<String>,
    pub code: Code,
    pub params: BTreeMap<String, String>,
}

impl TextProblem {
    fn new(code: Code, message: String) -> Self {
        TextProblem {
            message,
            keys: Vec::new(),
            code,
            params: BTreeMap::new(),
        }
    }

    fn with_keys(code: Code, message: String, keys: &[&String]) -> Self {
        TextProblem {
            keys: keys.iter().map(|k| (*k).clone()).collect(),
            ..Self::new(code, message)
        }
    }

    fn with(mut self, name: &str, value: impl Into<String>) -> Self {
        self.params.insert(name.to_owned(), value.into());
        self
    }
}

/// The scenario's own texts (`locale/<lang>.json` of `files`), checked
/// against the common ones:
/// - only `locale/<lang>.json` for the languages of `common`, and then all
///   of them, with the same keys;
/// - no key both in the scenario and in the common texts;
/// - every key the scenario's JSON files name (strings shaped like a key of
///   a known namespace, and `side.<key>` of each side) has a text in every
///   language, common or own.
///
/// A scenario without a `locale/` folder is fine while the common texts
/// cover it. The error is the first of [`text_problems`].
pub fn check_texts(
    common: &Locales,
    files: &BTreeMap<String, Vec<u8>>,
) -> Result<Locales, PackageError> {
    let (own, problems) = text_problems(common, files);
    match problems.into_iter().next() {
        Some(p) => Err(texts_err(p.message)),
        None => Ok(own),
    }
}

/// [`check_texts`] reporting every problem (stage 6 step 7, the editor's
/// «Проверка»), in the order `check_texts` meets them; the own texts that
/// parsed.
pub fn text_problems(
    common: &Locales,
    files: &BTreeMap<String, Vec<u8>>,
) -> (Locales, Vec<TextProblem>) {
    let mut problems = Vec::new();
    let mut own = Locales::new();
    if common.is_empty() {
        problems.push(TextProblem::new(
            Code::NoCommonLocales,
            "no common locales (data/locale)".to_owned(),
        ));
        return (own, problems);
    }
    let langs: Vec<&String> = common.keys().collect();
    let prefix = format!("{LOCALE_DIR}/");
    for (path, bytes) in files {
        let Some(name) = path.strip_prefix(&prefix) else {
            continue;
        };
        let Some(lang) = name
            .strip_suffix(".json")
            .filter(|l| common.contains_key(*l))
        else {
            let list = langs
                .iter()
                .map(|l| l.as_str())
                .collect::<Vec<_>>()
                .join(", ");
            problems.push(
                TextProblem::new(
                    Code::LocaleBadFile,
                    format!(
                        "`{path}`: a scenario's texts are `{LOCALE_DIR}/<lang>.json` for the interface languages ({list})"
                    ),
                )
                .with("path", path.as_str())
                .with("langs", list),
            );
            continue;
        };
        match parse_locale(path, bytes) {
            Ok(t) => {
                own.insert(lang.to_owned(), t);
            }
            Err(PackageError::Texts(m)) => {
                problems.push(TextProblem::new(Code::LocaleBad, m.clone()).with("error", m))
            }
            Err(e) => problems.push(
                TextProblem::new(Code::LocaleBad, e.to_string()).with("error", e.to_string()),
            ),
        }
    }
    if !own.is_empty() {
        for lang in &langs {
            if !own.contains_key(*lang) {
                problems.push(
                    TextProblem::new(
                        Code::LocaleMissingLang,
                        format!(
                            "`{LOCALE_DIR}/{lang}.json` is missing: a scenario's texts come in every interface language"
                        ),
                    )
                    .with("file", format!("{LOCALE_DIR}/{lang}.json")),
                );
            }
        }
        let first = langs[0];
        for lang in &langs[1..] {
            let (Some(a), Some(b)) = (own.get(first), own.get(*lang)) else {
                continue;
            };
            let a: BTreeSet<&String> = a.keys().collect();
            let b: BTreeSet<&String> = b.keys().collect();
            let only_a: Vec<&String> = a.difference(&b).copied().collect();
            let only_b: Vec<&String> = b.difference(&a).copied().collect();
            if !only_a.is_empty() {
                problems.push(
                    TextProblem::with_keys(
                        Code::LocaleKeysMissing,
                        format!(
                            "keys of `{LOCALE_DIR}/{first}.json` missing in `{LOCALE_DIR}/{lang}.json`: {}",
                            listed(&only_a)
                        ),
                        &only_a,
                    )
                    .with("from", format!("{LOCALE_DIR}/{first}.json"))
                    .with("to", format!("{LOCALE_DIR}/{lang}.json"))
                    .with("keys", listed(&only_a)),
                );
            }
            if !only_b.is_empty() {
                problems.push(
                    TextProblem::with_keys(
                        Code::LocaleKeysMissing,
                        format!(
                            "keys of `{LOCALE_DIR}/{lang}.json` missing in `{LOCALE_DIR}/{first}.json`: {}",
                            listed(&only_b)
                        ),
                        &only_b,
                    )
                    .with("from", format!("{LOCALE_DIR}/{lang}.json"))
                    .with("to", format!("{LOCALE_DIR}/{first}.json"))
                    .with("keys", listed(&only_b)),
                );
            }
        }
        for (lang, texts) in &own {
            let twice: Vec<&String> = texts
                .keys()
                .filter(|k| common[lang].contains_key(*k))
                .collect();
            if !twice.is_empty() {
                problems.push(
                    TextProblem::with_keys(
                        Code::LocaleKeysTwice,
                        format!(
                            "keys of `{LOCALE_DIR}/{lang}.json` also in data/locale/{lang}.json (a key lives in one place): {}",
                            listed(&twice)
                        ),
                        &twice,
                    )
                    .with("file", format!("{LOCALE_DIR}/{lang}.json"))
                    .with("keys", listed(&twice)),
                );
            }
        }
    }
    // The keys the scenario names.
    let namespaces: BTreeSet<&str> = common
        .values()
        .chain(own.values())
        .flat_map(|t| t.keys())
        .filter_map(|k| k.split('.').next())
        .collect();
    let mut keys = BTreeSet::new();
    for (path, bytes) in files {
        if path.starts_with(&prefix) || !path.ends_with(".json") {
            continue;
        }
        let v: serde_json::Value = match serde_json::from_slice(bytes) {
            Ok(v) => v,
            Err(e) => {
                problems.push(
                    TextProblem::new(Code::JsonBad, format!("{path}: {e}"))
                        .with("file", path.as_str())
                        .with("error", e.to_string()),
                );
                continue;
            }
        };
        collect_keys(&v, &namespaces, &mut keys);
        if path == "scenario.json" {
            for s in v["sides"].as_array().into_iter().flatten() {
                if let Some(k) = s["key"].as_str() {
                    keys.insert(format!("side.{k}"));
                }
            }
        }
    }
    for lang in &langs {
        let mine = own.get(*lang);
        let missing: Vec<&String> = keys
            .iter()
            .filter(|k| {
                !common[*lang].contains_key(*k) && !mine.is_some_and(|m| m.contains_key(*k))
            })
            .collect();
        if !missing.is_empty() {
            problems.push(
                TextProblem::with_keys(
                    Code::KeysWithoutText,
                    format!(
                        "keys without a text in {lang} (data/locale/{lang}.json or `{LOCALE_DIR}/{lang}.json`): {}",
                        listed(&missing)
                    ),
                    &missing,
                )
                .with("lang", lang.as_str())
                .with("keys", listed(&missing)),
            );
        }
    }
    (own, problems)
}

/// Common keys `<namespace>.<id>.…` that name a scenario folder `<id>`
/// (designer 2026-12-12, editor step 6): a copy of the scenario
/// (`renameKeys` in the editor) renames every `<namespace>.<id>.` in its
/// files, and a common key named that way would turn into a key with no
/// text. Such a key lives in the scenario's folder (one scenario names it)
/// or in a shared namespace (`event.war67.…`, `label.geo.…`). Keys in
/// `exempt` (the academy catalog, decision 2026-12-07) are left out.
pub fn scenario_named_common_keys(
    common: &Locales,
    ids: &[String],
    exempt: &BTreeSet<String>,
) -> Vec<String> {
    let ids: BTreeSet<&str> = ids.iter().map(String::as_str).collect();
    let mut out: BTreeSet<String> = BTreeSet::new();
    for texts in common.values() {
        for k in texts.keys() {
            let mut parts = k.splitn(3, '.');
            let (Some(_), Some(id), Some(_)) = (parts.next(), parts.next(), parts.next()) else {
                continue;
            };
            if ids.contains(id) && !exempt.contains(k) {
                out.insert(k.clone());
            }
        }
    }
    out.into_iter().collect()
}

/// Common + a scenario's own texts (disjoint after [`check_texts`]).
pub fn merge(common: &Locales, own: &Locales) -> Locales {
    let mut out = common.clone();
    for (lang, texts) in own {
        let into = out.entry(lang.clone()).or_default();
        for (k, v) in texts {
            into.insert(k.clone(), v.clone());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn locales(pairs: &[(&str, &[(&str, &str)])]) -> Locales {
        pairs
            .iter()
            .map(|(lang, kv)| {
                (
                    (*lang).to_owned(),
                    kv.iter()
                        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
                        .collect(),
                )
            })
            .collect()
    }

    fn files(pairs: &[(&str, &str)]) -> BTreeMap<String, Vec<u8>> {
        pairs
            .iter()
            .map(|(p, t)| ((*p).to_owned(), t.as_bytes().to_vec()))
            .collect()
    }

    fn common() -> Locales {
        locales(&[
            (
                "en",
                &[("ui.ok", "OK"), ("side.a", "A"), ("formation.shared", "S")],
            ),
            (
                "ru",
                &[("ui.ok", "ОК"), ("side.a", "А"), ("formation.shared", "С")],
            ),
        ])
    }

    const SCENARIO: &str = r#"{"sides":[{"key":"a"}],"units":[{"name":"formation.own"},{"name":"formation.shared"}],"sources":["map.json"]}"#;

    #[test]
    fn own_texts_complete_the_common_ones() {
        let f = files(&[
            ("scenario.json", SCENARIO),
            ("locale/ru.json", r#"{"formation.own":"Своя"}"#),
            ("locale/en.json", r#"{"formation.own":"Own"}"#),
        ]);
        let own = check_texts(&common(), &f).expect("complete");
        assert_eq!(own["en"]["formation.own"], "Own");
        let all = merge(&common(), &own);
        assert_eq!(all["ru"].len(), 4);
    }

    #[test]
    fn a_missing_text_is_an_error() {
        let f = files(&[("scenario.json", SCENARIO)]);
        let e = check_texts(&common(), &f).unwrap_err().to_string();
        assert!(e.contains("formation.own"), "{e}");
        let f = files(&[("scenario.json", r#"{"sides":[{"key":"b"}]}"#)]);
        let e = check_texts(&common(), &f).unwrap_err().to_string();
        assert!(e.contains("side.b"), "{e}");
    }

    #[test]
    fn a_key_in_two_places_is_an_error() {
        let f = files(&[
            ("scenario.json", SCENARIO),
            ("locale/ru.json", r#"{"formation.own":"Своя","ui.ok":"Да"}"#),
            ("locale/en.json", r#"{"formation.own":"Own","ui.ok":"Yes"}"#),
        ]);
        let e = check_texts(&common(), &f).unwrap_err().to_string();
        assert!(e.contains("ui.ok") && e.contains("one place"), "{e}");
    }

    #[test]
    fn languages_must_match() {
        let f = files(&[
            ("scenario.json", SCENARIO),
            ("locale/ru.json", r#"{"formation.own":"Своя"}"#),
        ]);
        let e = check_texts(&common(), &f).unwrap_err().to_string();
        assert!(e.contains("locale/en.json"), "{e}");
        let f = files(&[
            ("scenario.json", SCENARIO),
            (
                "locale/ru.json",
                r#"{"formation.own":"Своя","formation.x":"X"}"#,
            ),
            ("locale/en.json", r#"{"formation.own":"Own"}"#),
        ]);
        let e = check_texts(&common(), &f).unwrap_err().to_string();
        assert!(e.contains("formation.x"), "{e}");
        let f = files(&[("scenario.json", SCENARIO), ("locale/de.json", r#"{}"#)]);
        assert!(check_texts(&common(), &f).is_err());
        let f = files(&[
            ("scenario.json", SCENARIO),
            ("locale/ru.json", r#"{"formation.own": 1}"#),
            ("locale/en.json", r#"{"formation.own":"Own"}"#),
        ]);
        assert!(check_texts(&common(), &f).is_err());
    }

    #[test]
    fn only_strings_shaped_like_known_keys_count() {
        let ns: BTreeSet<&str> = ["formation", "ui"].into_iter().collect();
        assert!(key_like("formation.isr_7", &ns));
        assert!(key_like("ui.refusal.NoSupply", &ns));
        assert!(!key_like("map.json", &ns));
        assert!(!key_like("formation", &ns));
        assert!(!key_like("formation.", &ns));
        assert!(!key_like("formation.a b", &ns));
        assert!(!key_like("https://example.org/formation.x", &ns));
    }

    #[test]
    fn common_keys_naming_a_scenario_are_found() {
        let c = locales(&[(
            "ru",
            &[
                ("event.golan67.superpower_pressure.title", "x"),
                ("event.war67.syr_withdrawal_order.title", "x"),
                ("label.geo.kinneret", "x"),
                ("academy.academy_01_cyprus74.title", "x"),
                ("formation.golan67_7", "x"),
                ("event.golan67", "x"),
            ],
        )]);
        let ids = ["golan67".to_owned(), "academy_01_cyprus74".to_owned()];
        let exempt: BTreeSet<String> = ["academy.academy_01_cyprus74.title".to_owned()].into();
        assert_eq!(
            scenario_named_common_keys(&c, &ids, &exempt),
            ["event.golan67.superpower_pressure.title"]
        );
        assert_eq!(
            scenario_named_common_keys(&c, &ids[..1], &BTreeSet::new()).len(),
            1
        );
        assert_eq!(
            scenario_named_common_keys(&c, &ids, &BTreeSet::new()).len(),
            2
        );
    }

    #[test]
    fn common_locales_parse_from_one_text() {
        let l = parse_locales(r#"{"ru":{"a.b":"x"},"en":{"a.b":"y"}}"#).expect("parse");
        assert_eq!(l["en"]["a.b"], "y");
        assert!(parse_locales(r#"{"ru":{"a.b":1}}"#).is_err());
    }
}
