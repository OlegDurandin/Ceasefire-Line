//! Scenario package (ZIP, designer 2026-12-05) for the editor: the same
//! export and import checks as `sim package`, from the crate
//! `ceasefire-package`; the browser only fetches and saves the files.

use std::collections::BTreeMap;

use ceasefire_package::{
    check_scenario, export, open, parse_locales, scenario_revision, ExportInput, PackageConfig,
};
use wasm_bindgen::prelude::*;

use crate::Core;

fn pkg_err(e: ceasefire_package::PackageError) -> JsError {
    JsError::new(&e.to_string())
}

/// Files by relative path: a scenario folder or the shared tables.
#[wasm_bindgen]
#[derive(Default)]
pub struct PackageFiles {
    files: BTreeMap<String, Vec<u8>>,
}

#[wasm_bindgen]
impl PackageFiles {
    #[wasm_bindgen(constructor)]
    pub fn new() -> PackageFiles {
        PackageFiles::default()
    }

    pub fn add(&mut self, path: String, bytes: Vec<u8>) {
        self.files.insert(path, bytes);
    }
}

/// A package that passed every check: identifier, manifest, warnings, files.
#[wasm_bindgen]
pub struct OpenedPackage {
    id: String,
    manifest: String,
    warnings: Vec<String>,
    files: BTreeMap<String, Vec<u8>>,
}

#[wasm_bindgen]
impl OpenedPackage {
    pub fn id(&self) -> String {
        self.id.clone()
    }

    /// `manifest.json` as JSON text.
    #[wasm_bindgen(js_name = manifestJson)]
    pub fn manifest_json(&self) -> String {
        self.manifest.clone()
    }

    pub fn warnings(&self) -> Vec<String> {
        self.warnings.clone()
    }

    /// The files' paths, in order.
    pub fn paths(&self) -> Vec<String> {
        self.files.keys().cloned().collect()
    }

    pub fn file(&self, path: &str) -> Option<Vec<u8>> {
        self.files.get(path).cloned()
    }
}

#[wasm_bindgen]
impl Core {
    /// The package of a scenario folder; the scenario must pass the import
    /// check first. The revision is `scenario.json` `package_version`
    /// (designer 2026-12-17: the editor's «Ревизия пакета»). `config` — `data/package.json`, `tables` — the shared
    /// tables it names, `locales` — the common texts as one JSON object
    /// `{"ru": {…}, "en": {…}}` (data/locale; the scenario's own must complete them).
    #[wasm_bindgen(js_name = exportPackage)]
    pub fn export_package(
        &self,
        id: &str,
        config: &str,
        files: &PackageFiles,
        tables: &PackageFiles,
        locales: &str,
    ) -> Result<Vec<u8>, JsError> {
        let config = PackageConfig::from_json(config).map_err(pkg_err)?;
        let locales = parse_locales(locales).map_err(pkg_err)?;
        let revision = scenario_revision(&files.files).map_err(pkg_err)?;
        check_scenario(&self.data, &files.files, &locales).map_err(pkg_err)?;
        export(
            &ExportInput {
                id,
                package_version: revision,
                files: &files.files,
                tables: &tables.files,
            },
            &config,
        )
        .map_err(pkg_err)
    }

    /// Opens a package and checks it (safety, manifest, hashes, versions,
    /// the scenario against these tables) before anything is installed.
    #[wasm_bindgen(js_name = openPackage)]
    pub fn open_package(
        &self,
        archive: &[u8],
        config: &str,
        tables: &PackageFiles,
        locales: &str,
    ) -> Result<OpenedPackage, JsError> {
        let config = PackageConfig::from_json(config).map_err(pkg_err)?;
        let p = open(archive, &config, &tables.files).map_err(pkg_err)?;
        let locales = parse_locales(locales).map_err(pkg_err)?;
        let checked = check_scenario(&self.data, &p.files, &locales).map_err(pkg_err)?;
        let manifest = p.manifest.to_json().map_err(pkg_err)?;
        let mut warnings = p.warnings;
        warnings.extend(checked.warnings);
        Ok(OpenedPackage {
            id: p.manifest.id,
            manifest,
            warnings,
            files: p.files,
        })
    }
}

#[wasm_bindgen]
impl Core {
    /// Stage 6 step 7, the editor's «Проверка»: everything `sim check-data`
    /// says about one scenario (`ceasefire_package::review_scenario`, the
    /// same code). `files` — the scenario folder's JSON files (and
    /// `card.webp`), `locales` — the common texts `{"ru": {…}, "en": {…}}`,
    /// `names` — `data/names_check.json`, `profiles` — the bake profiles
    /// `data/mapgen*.json` as `{"<file>": "<text>"}` (road exceptions),
    /// `config` — `data/package.json` (the card picture's limits). JSON
    /// `{"units": n | null, "findings": [{level, area, message, issue?, hexes?, keys?}]}`.
    #[wasm_bindgen(js_name = reviewScenario)]
    pub fn review_scenario(
        &self,
        id: &str,
        files: &PackageFiles,
        locales: &str,
        names: Option<String>,
        profiles: Option<String>,
        config: Option<String>,
    ) -> Result<String, JsError> {
        let locales = parse_locales(locales).map_err(pkg_err)?;
        let names: Option<serde_json::Value> = names
            .map(|n| serde_json::from_str(&n))
            .transpose()
            .map_err(|e| JsError::new(&format!("names_check.json: {e}")))?;
        let exceptions = profiles
            .map(|p| {
                let map: BTreeMap<String, String> = serde_json::from_str(&p)
                    .map_err(|e| JsError::new(&format!("mapgen profiles: {e}")))?;
                ceasefire_package::road_exceptions(&map).map_err(|e| JsError::new(&e))
            })
            .transpose()?;
        let config = config
            .map(|c| PackageConfig::from_json(&c))
            .transpose()
            .map_err(pkg_err)?;
        let review = ceasefire_package::review_scenario(
            &self.data,
            &files.files,
            &locales,
            &ceasefire_package::ReviewContext {
                id: Some(id),
                names: names.as_ref(),
                road_exceptions: exceptions.as_ref(),
                card: config.as_ref().map(|c| &c.card),
            },
        );
        serde_json::to_string(&review).map_err(|e| JsError::new(&e.to_string()))
    }
}

/// Stage 6 step 6, AGENTS.md «Содержание и тон»: the real names the rule
/// forbids in `texts` (one language's texts as a JSON object), by
/// `data/names_check.json` — the same check as `sim check-data`. JSON
/// `[{"key": …, "name": …}]`.
#[wasm_bindgen(js_name = forbiddenNames)]
pub fn forbidden_names(config: &str, lang: &str, texts: &str) -> Result<String, JsError> {
    let cfg: serde_json::Value = serde_json::from_str(config)
        .map_err(|e| JsError::new(&format!("names_check.json: {e}")))?;
    let texts: serde_json::Value =
        serde_json::from_str(texts).map_err(|e| JsError::new(&format!("texts: {e}")))?;
    let hits: Vec<serde_json::Value> = ceasefire_package::forbidden_names(&cfg, lang, &texts)
        .into_iter()
        .map(|h| serde_json::json!({ "key": h.key, "name": h.name }))
        .collect();
    Ok(serde_json::Value::Array(hits).to_string())
}

/// Designer 2026-12-13: a scenario's card picture `card.webp` within the
/// limits of `data/package.json` `card` — the check of export and import,
/// before the editor writes the file.
#[wasm_bindgen(js_name = checkCard)]
pub fn check_card(bytes: Vec<u8>, config: &str) -> Result<(), JsError> {
    let config = PackageConfig::from_json(config).map_err(pkg_err)?;
    let files = BTreeMap::from([(ceasefire_package::CARD.to_owned(), bytes)]);
    ceasefire_package::check_card(&files, &config.card).map_err(pkg_err)
}
