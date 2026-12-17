//! Scenario package (designer decision 2026-12-05): one ZIP with the files of
//! a scenario folder (`data/scenarios/<id>/`) at its root and a
//! `manifest.json` — identifier, versions of the package format, of the
//! package, of the map schema and of the shared tables, SHA-256 and size of
//! every file, licenses of the map's sources.
//!
//! Everything here works on bytes in memory: no file system, so the same
//! code runs in `sim package` and in the browser (WASM). The rules core has
//! no ZIP and no hashing; this crate only calls its loaders to check a
//! scenario before it is installed.
//!
//! Import refuses, with an error that names the problem: archives and files
//! over the limits of `data/package.json`, names outside the safe alphabet,
//! absolute paths, `..`, hidden files, duplicates (also by case), symbolic
//! links, encrypted entries, a manifest that does not list exactly the files,
//! a size or SHA-256 that differs, a foreign format or map version,
//! texts that are incomplete or repeat a common key ([`check_texts`]).

mod card;
mod check;
mod manifest;
mod names;
mod review;
mod texts;
mod zipio;

use std::collections::BTreeMap;

use serde::Deserialize;
use sha2::{Digest, Sha256};

pub use card::{check_card, webp_size, CardLimits, CARD};
pub use check::{check_scenario, ScenarioCheck};
pub use manifest::{scenario_revision, FileEntry, Licenses, Manifest};
pub use names::{forbidden_names, name_hits, NameHit};
pub use review::{
    case_hits, check_tiles, review_scenario, road_audit, road_exceptions, sector_warnings, Area,
    Code, Finding, Level, Review, ReviewContext, RoadExceptions,
};
pub use texts::{
    check_texts, merge, parse_locale, parse_locales, scenario_named_common_keys, text_problems,
    Locales, TextProblem, LOCALE_DIR,
};

/// The name of the manifest at the root of the archive.
pub const MANIFEST: &str = "manifest.json";
/// `manifest.json` `format`: what the archive is.
pub const FORMAT: &str = "ceasefire-line-scenario";

/// Package settings: `data/package.json`.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PackageConfig {
    #[serde(default, rename = "_comment")]
    _comment: Option<String>,
    /// The package format this build writes and reads.
    pub format_version: u32,
    /// The version of the shared tables (`tables`): raised by hand when a
    /// change to them breaks scenarios made for the previous ones.
    pub tables_version: u32,
    /// The shared tables (files of `data/`) a scenario is made for; their
    /// SHA-256 go into the manifest for information.
    pub tables: Vec<String>,
    pub limits: Limits,
    /// The optional card picture `card.webp` (designer 2026-12-13).
    pub card: CardLimits,
}

/// Import limits (designer 2026-12-05: «размер»).
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Limits {
    /// The ZIP file itself.
    pub max_archive_bytes: u64,
    /// One unpacked file.
    pub max_file_bytes: u64,
    /// All unpacked files together.
    pub max_total_bytes: u64,
    /// Entries in the archive (files and folders, the manifest included).
    pub max_files: usize,
    /// A path inside the package, bytes.
    pub max_path_len: usize,
}

impl PackageConfig {
    pub fn from_json(text: &str) -> Result<Self, PackageError> {
        serde_json::from_str(text).map_err(|e| PackageError::Config(e.to_string()))
    }
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum PackageError {
    #[error("package settings (data/package.json): {0}")]
    Config(String),
    #[error("not a ZIP archive or a damaged one: {0}")]
    Zip(String),
    #[error("the archive is {size} bytes, more than the limit {limit}")]
    ArchiveTooLarge { size: u64, limit: u64 },
    #[error("the archive has {count} entries, more than the limit {limit}")]
    TooManyFiles { count: usize, limit: usize },
    #[error("`{path}` is {size} bytes, more than the limit {limit} for a file")]
    FileTooLarge { path: String, size: u64, limit: u64 },
    #[error("the files unpack to more than {limit} bytes")]
    TotalTooLarge { limit: u64 },
    #[error("unsafe name in the archive: `{path}` ({why})")]
    UnsafeName { path: String, why: &'static str },
    #[error("`{path}` is in the archive twice (names compared without case)")]
    Duplicate { path: String },
    #[error("`{path}` is a symbolic link; links are not allowed")]
    Symlink { path: String },
    #[error("`{path}` is encrypted; packages are not encrypted")]
    Encrypted { path: String },
    #[error("no manifest.json at the root of the archive")]
    NoManifest,
    #[error("manifest.json: {0}")]
    Manifest(String),
    #[error("`{path}` is in the archive but not in manifest.json")]
    Unlisted { path: String },
    #[error("`{path}` is in manifest.json but not in the archive")]
    Missing { path: String },
    #[error("`{path}`: size {actual} bytes, manifest.json says {listed}")]
    SizeMismatch {
        path: String,
        listed: u64,
        actual: u64,
    },
    #[error(
        "`{path}`: SHA-256 {actual}, manifest.json says {listed} — the file is damaged or changed"
    )]
    HashMismatch {
        path: String,
        listed: String,
        actual: String,
    },
    #[error("package format version {found}; this build reads version {expected}")]
    FormatVersion { found: u32, expected: u32 },
    #[error("map schema version {found} is not supported (this build reads {supported})")]
    MapVersion { found: u32, supported: u32 },
    #[error("manifest.json says map version {listed}, map.json has {actual}")]
    MapVersionMismatch { listed: u32, actual: u32 },
    #[error("licenses: {0}")]
    Licenses(String),
    #[error("scenario: {0}")]
    Scenario(String),
    #[error("texts: {0}")]
    Texts(String),
    #[error("card.webp: {0}")]
    Card(String),
}

/// SHA-256 as 64 lowercase hex digits.
pub fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(64);
    for b in digest.iter() {
        out.push(char::from(HEX[usize::from(b >> 4)]));
        out.push(char::from(HEX[usize::from(b & 0x0f)]));
    }
    out
}

const HEX: &[u8; 16] = b"0123456789abcdef";

/// What goes into a package: the scenario folder's files (path relative to
/// the folder, `/` separators) and the local shared tables by file name.
pub struct ExportInput<'a> {
    pub id: &'a str,
    /// The author's revision of this scenario (1, 2, …).
    pub package_version: u32,
    pub files: &'a BTreeMap<String, Vec<u8>>,
    pub tables: &'a BTreeMap<String, Vec<u8>>,
}

/// A checked package: the manifest, the files (manifest excluded) and the
/// warnings the import shows but does not stop on.
#[derive(Debug)]
pub struct Package {
    pub manifest: Manifest,
    pub files: BTreeMap<String, Vec<u8>>,
    pub warnings: Vec<String>,
}

/// Writes the package (deterministic: entries sorted, fixed time stamps).
pub fn export(input: &ExportInput, config: &PackageConfig) -> Result<Vec<u8>, PackageError> {
    manifest::check_id(input.id)?;
    let mut seen = std::collections::BTreeSet::new();
    for (path, bytes) in input.files {
        zipio::check_name(path, config.limits.max_path_len)?;
        if path == MANIFEST {
            return Err(PackageError::UnsafeName {
                path: path.clone(),
                why: "the name is reserved for the package manifest",
            });
        }
        if !seen.insert(path.to_lowercase()) {
            return Err(PackageError::Duplicate { path: path.clone() });
        }
        let size = bytes.len() as u64;
        if size > config.limits.max_file_bytes {
            return Err(PackageError::FileTooLarge {
                path: path.clone(),
                size,
                limit: config.limits.max_file_bytes,
            });
        }
    }
    card::check_card(input.files, &config.card)?;
    let manifest = Manifest::build(input, config)?;
    let text = manifest.to_json()?;
    let archive = zipio::write(text.as_bytes(), input.files)?;
    let size = archive.len() as u64;
    if size > config.limits.max_archive_bytes {
        return Err(PackageError::ArchiveTooLarge {
            size,
            limit: config.limits.max_archive_bytes,
        });
    }
    Ok(archive)
}

/// Reads and checks a package: limits and names, the manifest against the
/// files (sizes, SHA-256), the format, table and map versions, the
/// licenses, the card picture. `tables` — the local shared tables by file name: another tables
/// version, or their hashes differing from the manifest's, is only a warning
/// (designer 2026-12-07).
/// The scenario itself is checked by [`check_scenario`].
pub fn open(
    archive: &[u8],
    config: &PackageConfig,
    tables: &BTreeMap<String, Vec<u8>>,
) -> Result<Package, PackageError> {
    let mut files = zipio::read(archive, &config.limits)?;
    let manifest_bytes = files.remove(MANIFEST).ok_or(PackageError::NoManifest)?;
    let manifest = Manifest::parse(&manifest_bytes)?;
    let warnings = manifest.verify(&files, config, tables)?;
    card::check_card(&files, &config.card)?;
    Ok(Package {
        manifest,
        files,
        warnings,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_of_abc_is_the_standard_vector() {
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }
}
