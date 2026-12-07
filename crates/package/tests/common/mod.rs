#![allow(dead_code)]

mod repo_data;
#[allow(unused_imports)]
pub use repo_data::{data_str, repo_root, repo_str};

use std::collections::BTreeMap;
use std::io::{Cursor, Write};
use std::path::Path;
use std::sync::Arc;

use ceasefire_core::data::{GameData, GameDataJson};
use ceasefire_package::{parse_locale, Locales, PackageConfig};
use zip::write::SimpleFileOptions;
use zip::ZipWriter;

pub fn data() -> Arc<GameData> {
    Arc::new(
        GameData::from_json(GameDataJson {
            rules: data_str("rules.json"),
            terrain: data_str("terrain.json"),
            units: data_str("units.json"),
            tech: data_str("tech.json"),
        })
        .expect("data/*.json must load"),
    )
}

/// The common texts `data/locale/<lang>.json` by language.
pub fn locales() -> Locales {
    ["en", "ru"]
        .iter()
        .map(|l| {
            let name = format!("locale/{l}.json");
            let t = parse_locale(&name, data_str(&name).as_bytes()).expect("locale");
            ((*l).to_owned(), t)
        })
        .collect()
}

pub fn config() -> PackageConfig {
    PackageConfig::from_json(data_str("package.json")).expect("data/package.json")
}

pub fn tables(config: &PackageConfig) -> BTreeMap<String, Vec<u8>> {
    config
        .tables
        .iter()
        .map(|t| (t.clone(), data_str(t).as_bytes().to_vec()))
        .collect()
}

/// The scenario folders of `data/scenarios/` (those with scenario.json).
pub fn scenario_ids() -> Vec<String> {
    let dir = repo_root().join("data/scenarios");
    let mut ids: Vec<String> = std::fs::read_dir(&dir)
        .expect("data/scenarios")
        .filter_map(|e| e.ok())
        .filter(|e| e.path().join("scenario.json").is_file())
        .filter_map(|e| e.file_name().into_string().ok())
        .collect();
    ids.sort();
    ids
}

/// Every file of a folder by relative path (hidden files skipped, as `sim
/// package export` does).
pub fn folder_files(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    fn walk(root: &Path, dir: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
        for e in std::fs::read_dir(dir).expect("read_dir").flatten() {
            let name = e.file_name().into_string().expect("UTF-8 name");
            if name.starts_with('.') {
                continue;
            }
            let path = e.path();
            if path.is_dir() {
                walk(root, &path, out);
            } else {
                let rel = path.strip_prefix(root).expect("inside");
                let rel: Vec<String> = rel
                    .components()
                    .map(|c| c.as_os_str().to_string_lossy().into_owned())
                    .collect();
                out.insert(rel.join("/"), std::fs::read(&path).expect("read"));
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(dir, dir, &mut out);
    out
}

pub fn scenario_files(id: &str) -> BTreeMap<String, Vec<u8>> {
    folder_files(&repo_root().join("data/scenarios").join(id))
}

/// A hand-made archive (for broken packages): names written as given.
pub fn zip_of(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, bytes) in entries {
        zip.start_file(*name, SimpleFileOptions::DEFAULT)
            .expect("start");
        zip.write_all(bytes).expect("write");
    }
    zip.finish().expect("finish").into_inner()
}
