//! Scenario package (ZIP, designer 2026-12-05) for the editor: the same
//! export and import checks as `sim package`, from the crate
//! `ceasefire-package`; the browser only fetches and saves the files.

use std::collections::BTreeMap;

use ceasefire_package::{check_scenario, export, open, ExportInput, PackageConfig};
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
    /// check first. `config` — `data/package.json`, `tables` — the shared
    /// tables it names, `locale` — `ru.json` (label keys → warnings).
    #[wasm_bindgen(js_name = exportPackage)]
    pub fn export_package(
        &self,
        id: &str,
        revision: u32,
        config: &str,
        files: &PackageFiles,
        tables: &PackageFiles,
        locale: Option<String>,
    ) -> Result<Vec<u8>, JsError> {
        let config = PackageConfig::from_json(config).map_err(pkg_err)?;
        let ru = locale.and_then(|l| serde_json::from_str(&l).ok());
        check_scenario(&self.data, &files.files, ru.as_ref()).map_err(pkg_err)?;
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
        locale: Option<String>,
    ) -> Result<OpenedPackage, JsError> {
        let config = PackageConfig::from_json(config).map_err(pkg_err)?;
        let p = open(archive, &config, &tables.files).map_err(pkg_err)?;
        let ru = locale.and_then(|l| serde_json::from_str(&l).ok());
        let checked = check_scenario(&self.data, &p.files, ru.as_ref()).map_err(pkg_err)?;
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
