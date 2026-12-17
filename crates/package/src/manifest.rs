//! `manifest.json` of a scenario package (designer 2026-12-05).

use std::collections::{BTreeMap, BTreeSet};

use ceasefire_core::scenario::MAP_SCHEMA_VERSION;
use serde::{Deserialize, Serialize};

use crate::{sha256_hex, ExportInput, PackageConfig, PackageError, FORMAT};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    /// Always [`FORMAT`].
    pub format: String,
    /// The package format (`data/package.json` `format_version`).
    pub format_version: u32,
    /// The scenario identifier: the folder name `data/scenarios/<id>`.
    pub id: String,
    /// The author's revision of this scenario, from 1.
    pub package_version: u32,
    /// `map.json` `schema_version` (absent = 1).
    pub map_version: u32,
    /// `data/package.json` `tables_version` the scenario is made for.
    pub tables_version: u32,
    /// SHA-256 of the shared tables at export, for information.
    pub tables_sha256: BTreeMap<String, String>,
    pub licenses: Licenses,
    /// Every file of the package but the manifest, in path order.
    pub files: Vec<FileEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Licenses {
    /// License files of the package (`LICENSE*`).
    pub files: Vec<String>,
    /// The map's data sources (`map.json` `geo.sources`).
    pub sources: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FileEntry {
    pub path: String,
    pub size: u64,
    pub sha256: String,
}

/// A scenario identifier: `a–z 0–9 _`, 1–64 characters (a folder name on
/// every system).
pub fn check_id(id: &str) -> Result<(), PackageError> {
    let ok = !id.is_empty()
        && id.len() <= 64
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_');
    if ok {
        Ok(())
    } else {
        Err(PackageError::Manifest(format!(
            "identifier `{id}`: only a–z, 0–9 and `_`, 1–64 characters"
        )))
    }
}

/// `map.json` `schema_version` (absent = 1) and `geo.sources`.
fn map_facts(files: &BTreeMap<String, Vec<u8>>) -> Result<(u32, Vec<String>), PackageError> {
    for need in ["scenario.json", "map.json"] {
        if !files.contains_key(need) {
            return Err(PackageError::Scenario(format!("no {need} in the package")));
        }
    }
    let map: serde_json::Value = serde_json::from_slice(&files["map.json"])
        .map_err(|e| PackageError::Scenario(format!("map.json: {e}")))?;
    let version = match map.get("schema_version") {
        None | Some(serde_json::Value::Null) => 1,
        Some(v) => v
            .as_u64()
            .and_then(|n| u32::try_from(n).ok())
            .ok_or_else(|| {
                PackageError::Scenario(format!("map.json: schema_version {v} is not a number"))
            })?,
    };
    let sources = map
        .pointer("/geo/sources")
        .and_then(|s| s.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|s| s.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default();
    Ok((version, sources))
}

/// `scenario.json` `id`, when present, is the package identifier.
/// Stage 6 (designer 2026-12-17): the author's revision of the scenario —
/// `scenario.json` `package_version` (the editor's «Ревизия пакета»), 1 when
/// the field is absent; the package manifest takes it from here.
pub fn scenario_revision(files: &BTreeMap<String, Vec<u8>>) -> Result<u32, PackageError> {
    let bytes = files
        .get("scenario.json")
        .ok_or_else(|| PackageError::Scenario("no scenario.json".to_owned()))?;
    let scenario: serde_json::Value = serde_json::from_slice(bytes)
        .map_err(|e| PackageError::Scenario(format!("scenario.json: {e}")))?;
    match scenario.get("package_version") {
        None | Some(serde_json::Value::Null) => Ok(1),
        Some(v) => v
            .as_u64()
            .and_then(|n| u32::try_from(n).ok())
            .filter(|&n| n >= 1)
            .ok_or_else(|| {
                PackageError::Scenario(format!(
                    "scenario.json: package_version {v} is not a whole number from 1"
                ))
            }),
    }
}

fn check_scenario_id(files: &BTreeMap<String, Vec<u8>>, id: &str) -> Result<(), PackageError> {
    let scenario: serde_json::Value = serde_json::from_slice(&files["scenario.json"])
        .map_err(|e| PackageError::Scenario(format!("scenario.json: {e}")))?;
    match scenario.get("id").and_then(|v| v.as_str()) {
        Some(own) if own != id => Err(PackageError::Manifest(format!(
            "identifier `{id}`, scenario.json says `{own}`"
        ))),
        _ => Ok(()),
    }
}

fn license_files(files: &BTreeMap<String, Vec<u8>>) -> Vec<String> {
    files
        .keys()
        .filter(|p| {
            p.rsplit('/')
                .next()
                .is_some_and(|n| n.starts_with("LICENSE"))
        })
        .cloned()
        .collect()
}

impl Manifest {
    pub fn build(input: &ExportInput, config: &PackageConfig) -> Result<Self, PackageError> {
        if input.package_version == 0 {
            return Err(PackageError::Manifest(
                "package_version starts at 1".to_owned(),
            ));
        }
        let (map_version, sources) = map_facts(input.files)?;
        check_scenario_id(input.files, input.id)?;
        if map_version != MAP_SCHEMA_VERSION {
            return Err(PackageError::MapVersion {
                found: map_version,
                supported: MAP_SCHEMA_VERSION,
            });
        }
        let licenses = Licenses {
            files: license_files(input.files),
            sources,
        };
        if !licenses.sources.is_empty() && licenses.files.is_empty() {
            return Err(PackageError::Licenses(
                "the map is built from open data (map.json geo.sources) but the folder has no LICENSE* file".to_owned(),
            ));
        }
        let mut tables_sha256 = BTreeMap::new();
        for name in &config.tables {
            let bytes = input.tables.get(name).ok_or_else(|| {
                PackageError::Config(format!("table {name} is not given to the export"))
            })?;
            tables_sha256.insert(name.clone(), sha256_hex(bytes));
        }
        Ok(Manifest {
            format: FORMAT.to_owned(),
            format_version: config.format_version,
            id: input.id.to_owned(),
            package_version: input.package_version,
            map_version,
            tables_version: config.tables_version,
            tables_sha256,
            licenses,
            files: input
                .files
                .iter()
                .map(|(path, bytes)| FileEntry {
                    path: path.clone(),
                    size: bytes.len() as u64,
                    sha256: sha256_hex(bytes),
                })
                .collect(),
        })
    }

    pub fn to_json(&self) -> Result<String, PackageError> {
        serde_json::to_string_pretty(self)
            .map(|s| s + "\n")
            .map_err(|e| PackageError::Manifest(e.to_string()))
    }

    pub fn parse(bytes: &[u8]) -> Result<Self, PackageError> {
        serde_json::from_slice(bytes).map_err(|e| PackageError::Manifest(e.to_string()))
    }

    /// The manifest against the archive's files and this build; returns the
    /// warnings (shared tables changed within the same version).
    pub fn verify(
        &self,
        files: &BTreeMap<String, Vec<u8>>,
        config: &PackageConfig,
        tables: &BTreeMap<String, Vec<u8>>,
    ) -> Result<Vec<String>, PackageError> {
        if self.format != FORMAT {
            return Err(PackageError::Manifest(format!(
                "format `{}`, expected `{FORMAT}`",
                self.format
            )));
        }
        if self.format_version != config.format_version {
            return Err(PackageError::FormatVersion {
                found: self.format_version,
                expected: config.format_version,
            });
        }
        check_id(&self.id)?;
        if self.package_version == 0 {
            return Err(PackageError::Manifest(
                "package_version starts at 1".to_owned(),
            ));
        }
        // Exactly the archive's files, each with its size and SHA-256.
        let mut listed = BTreeSet::new();
        for e in &self.files {
            if !listed.insert(e.path.as_str()) {
                return Err(PackageError::Manifest(format!(
                    "`{}` is listed twice",
                    e.path
                )));
            }
            let Some(bytes) = files.get(&e.path) else {
                return Err(PackageError::Missing {
                    path: e.path.clone(),
                });
            };
            let actual = bytes.len() as u64;
            if actual != e.size {
                return Err(PackageError::SizeMismatch {
                    path: e.path.clone(),
                    listed: e.size,
                    actual,
                });
            }
            let hash = sha256_hex(bytes);
            if hash != e.sha256 {
                return Err(PackageError::HashMismatch {
                    path: e.path.clone(),
                    listed: e.sha256.clone(),
                    actual: hash,
                });
            }
        }
        if let Some(extra) = files.keys().find(|p| !listed.contains(p.as_str())) {
            return Err(PackageError::Unlisted {
                path: extra.clone(),
            });
        }
        let (map_version, sources) = map_facts(files)?;
        check_scenario_id(files, &self.id)?;
        if map_version != MAP_SCHEMA_VERSION {
            return Err(PackageError::MapVersion {
                found: map_version,
                supported: MAP_SCHEMA_VERSION,
            });
        }
        if self.map_version != map_version {
            return Err(PackageError::MapVersionMismatch {
                listed: self.map_version,
                actual: map_version,
            });
        }
        for f in &self.licenses.files {
            if !files.contains_key(f) {
                return Err(PackageError::Licenses(format!(
                    "license file `{f}` is not in the package"
                )));
            }
        }
        if self.licenses.sources != sources {
            return Err(PackageError::Licenses(
                "the sources differ from map.json geo.sources".to_owned(),
            ));
        }
        if !sources.is_empty() && self.licenses.files.is_empty() {
            return Err(PackageError::Licenses(
                "the map is built from open data but the package names no license file".to_owned(),
            ));
        }
        let mut warnings = Vec::new();
        // Designer 2026-12-07: another tables version is a warning, the
        // import goes on (the scenario itself is still checked against these
        // tables by `check_scenario`).
        if self.tables_version != config.tables_version {
            warnings.push(format!(
                "the package is made for tables version {}; this build has tables version {} (data/package.json): balance may differ",
                self.tables_version, config.tables_version
            ));
            return Ok(warnings);
        }
        for name in &config.tables {
            let local = tables.get(name).map(|b| sha256_hex(b));
            if local.as_ref() != self.tables_sha256.get(name) {
                warnings.push(format!(
                    "{name} differs from the one the package was made with (same tables version {}): balance may differ",
                    self.tables_version
                ));
            }
        }
        Ok(warnings)
    }
}
