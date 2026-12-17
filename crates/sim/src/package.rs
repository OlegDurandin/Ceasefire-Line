//! `sim package`: the scenario package (ZIP, designer 2026-12-05) on disk —
//! export of a scenario folder, verification and installation of a package.
//! The format and its checks live in the crate `ceasefire-package` (shared
//! with the editor in the browser); here only files and folders.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use ceasefire_package::{
    check_scenario, export, open, parse_locale, scenario_revision, ExportInput, Locales, Package,
    PackageConfig,
};

use crate::combat_matrix::load;

pub enum Options {
    Export {
        data: PathBuf,
        id: String,
        out: Option<PathBuf>,
        /// `--revision N`; none — scenario.json `package_version` (1 without it).
        revision: Option<u32>,
    },
    Verify {
        data: PathBuf,
        file: PathBuf,
    },
    Import {
        data: PathBuf,
        file: PathBuf,
        out: Option<PathBuf>,
        replace: bool,
    },
}

pub fn parse_options(args: &[String]) -> Result<Options, String> {
    let usage = "usage: sim package export ID [--data DIR] [--out FILE] [--revision N]\n       \
                 sim package verify FILE [--data DIR]\n       \
                 sim package import FILE [--data DIR] [--out DIR] [--replace]";
    let (cmd, rest) = args.split_first().ok_or(usage)?;
    let (target, rest) = rest.split_first().ok_or(usage)?;
    let mut data = PathBuf::from("data");
    let mut out = None;
    let mut revision = None;
    let mut replace = false;
    let mut it = rest.iter();
    while let Some(flag) = it.next() {
        if flag == "--replace" {
            replace = true;
            continue;
        }
        let value = it
            .next()
            .ok_or_else(|| format!("missing value for {flag}"))?;
        match flag.as_str() {
            "--data" => data = PathBuf::from(value),
            "--out" => out = Some(PathBuf::from(value)),
            "--revision" => {
                revision = Some(
                    value
                        .parse()
                        .map_err(|_| format!("--revision {value}: a whole number from 1"))?,
                )
            }
            _ => return Err(format!("unknown option {flag}\n{usage}")),
        }
    }
    let file = PathBuf::from(target);
    match cmd.as_str() {
        "export" => Ok(Options::Export {
            data,
            id: target.clone(),
            out,
            revision,
        }),
        "verify" => Ok(Options::Verify { data, file }),
        "import" => Ok(Options::Import {
            data,
            file,
            out,
            replace,
        }),
        _ => Err(usage.to_owned()),
    }
}

pub fn run(o: &Options) -> Result<(), String> {
    match o {
        Options::Export {
            data,
            id,
            out,
            revision,
        } => {
            let out = out
                .clone()
                .unwrap_or_else(|| PathBuf::from(format!("{id}.zip")));
            let bytes = export_scenario(data, id, *revision)?;
            fs::write(&out, &bytes).map_err(|e| format!("{}: {e}", out.display()))?;
            println!("{id}: package {} ({} bytes)", out.display(), bytes.len());
            Ok(())
        }
        Options::Verify { data, file } => {
            let p = verify_file(data, file)?;
            println!(
                "{}: ok — {} revision {}, {} files, map v{}, tables v{}",
                file.display(),
                p.manifest.id,
                p.manifest.package_version,
                p.files.len(),
                p.manifest.map_version,
                p.manifest.tables_version
            );
            Ok(())
        }
        Options::Import {
            data,
            file,
            out,
            replace,
        } => {
            let out = out.clone().unwrap_or_else(|| data.join("scenarios"));
            let p = verify_file(data, file)?;
            let target = install(&p, &out, *replace)?;
            println!(
                "{}: installed {} ({} files)",
                file.display(),
                target.display(),
                p.files.len()
            );
            if out == data.join("scenarios") && !listed(data, &p.manifest.id)? {
                println!(
                    "{}: note: not in {}/scenarios/index.json — add it there for the menu (sim check-data requires it)",
                    p.manifest.id,
                    data.display()
                );
            }
            Ok(())
        }
    }
}

fn read_json(path: &Path) -> Result<String, String> {
    fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))
}

/// `data/package.json` and the shared tables it names.
pub fn config_and_tables(
    data: &Path,
) -> Result<(PackageConfig, BTreeMap<String, Vec<u8>>), String> {
    let path = data.join("package.json");
    let config = PackageConfig::from_json(&read_json(&path)?)
        .map_err(|e| format!("{}: {e}", path.display()))?;
    let mut tables = BTreeMap::new();
    for t in &config.tables {
        let p = data.join(t);
        tables.insert(
            t.clone(),
            fs::read(&p).map_err(|e| format!("{}: {e}", p.display()))?,
        );
    }
    Ok((config, tables))
}

/// Every file of a scenario folder by relative path; hidden files (`.DS_Store`)
/// are left out, symbolic links refused.
pub fn folder_files(dir: &Path) -> Result<BTreeMap<String, Vec<u8>>, String> {
    fn walk(root: &Path, dir: &Path, out: &mut BTreeMap<String, Vec<u8>>) -> Result<(), String> {
        let mut entries: Vec<_> = fs::read_dir(dir)
            .map_err(|e| format!("{}: {e}", dir.display()))?
            .filter_map(|e| e.ok())
            .collect();
        entries.sort_by_key(|e| e.file_name());
        for e in entries {
            let path = e.path();
            let Some(name) = e.file_name().to_str().map(str::to_owned) else {
                return Err(format!("{}: the name is not UTF-8", path.display()));
            };
            if name.starts_with('.') {
                continue;
            }
            let meta =
                fs::symlink_metadata(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            if meta.file_type().is_symlink() {
                return Err(format!("{}: symbolic links are not packed", path.display()));
            }
            if meta.is_dir() {
                walk(root, &path, out)?;
                continue;
            }
            let rel: Vec<String> = path
                .strip_prefix(root)
                .map_err(|e| e.to_string())?
                .components()
                .map(|c| c.as_os_str().to_string_lossy().into_owned())
                .collect();
            let bytes = fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            out.insert(rel.join("/"), bytes);
        }
        Ok(())
    }
    let mut out = BTreeMap::new();
    walk(dir, dir, &mut out)?;
    Ok(out)
}

/// The common texts `data/locale/<lang>.json` by language (designer
/// 2026-12-07: a scenario's own texts complete them).
pub fn common_locales(data: &Path) -> Result<Locales, String> {
    let dir = data.join("locale");
    let mut out = Locales::new();
    for e in fs::read_dir(&dir).map_err(|e| format!("{}: {e}", dir.display()))? {
        let path = e.map_err(|e| e.to_string())?.path();
        let Some(lang) = path
            .file_name()
            .and_then(|n| n.to_str())
            .and_then(|n| n.strip_suffix(".json"))
        else {
            continue;
        };
        let bytes = fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let texts = parse_locale(&path.display().to_string(), &bytes).map_err(|e| e.to_string())?;
        out.insert(lang.to_owned(), texts);
    }
    Ok(out)
}

/// The package of `data/scenarios/<id>`; the scenario must pass the import
/// check first (a package that would be refused is not written). The
/// revision is `revision` if given, else scenario.json `package_version`
/// (designer 2026-12-17; 1 without it).
pub fn export_scenario(data: &Path, id: &str, revision: Option<u32>) -> Result<Vec<u8>, String> {
    let (config, tables) = config_and_tables(data)?;
    let dir = data.join("scenarios").join(id);
    if !dir.join("scenario.json").is_file() {
        return Err(format!("{}: no scenario.json", dir.display()));
    }
    let files = folder_files(&dir)?;
    let revision = match revision {
        Some(r) => r,
        None => scenario_revision(&files).map_err(|e| format!("{id}: {e}"))?,
    };
    let game = Arc::new(load(data)?);
    check_scenario(&game, &files, &common_locales(data)?).map_err(|e| format!("{id}: {e}"))?;
    export(
        &ExportInput {
            id,
            package_version: revision,
            files: &files,
            tables: &tables,
        },
        &config,
    )
    .map_err(|e| format!("{id}: {e}"))
}

/// Opens and checks a package file (safety, manifest, hashes, versions, the
/// scenario against the tables of `data`); prints the warnings.
pub fn verify_file(data: &Path, file: &Path) -> Result<Package, String> {
    let (config, tables) = config_and_tables(data)?;
    let size = fs::metadata(file)
        .map_err(|e| format!("{}: {e}", file.display()))?
        .len();
    if size > config.limits.max_archive_bytes {
        return Err(format!(
            "{}: the archive is {size} bytes, more than the limit {}",
            file.display(),
            config.limits.max_archive_bytes
        ));
    }
    let bytes = fs::read(file).map_err(|e| format!("{}: {e}", file.display()))?;
    let p = open(&bytes, &config, &tables).map_err(|e| format!("{}: {e}", file.display()))?;
    let game = Arc::new(load(data)?);
    let checked = check_scenario(&game, &p.files, &common_locales(data)?)
        .map_err(|e| format!("{}: {e}", file.display()))?;
    for w in p.warnings.iter().chain(&checked.warnings) {
        println!("{}: warning: {w}", file.display());
    }
    Ok(p)
}

/// Writes a checked package to `out/<id>`: first into a hidden staging
/// folder, read back and compared, then renamed into place. An existing
/// folder is replaced only with `replace`.
pub fn install(p: &Package, out: &Path, replace: bool) -> Result<PathBuf, String> {
    let id = &p.manifest.id;
    let target = out.join(id);
    if target.exists() && !replace {
        return Err(format!(
            "{}: already exists; --replace to overwrite it",
            target.display()
        ));
    }
    let staging = out.join(format!(".{id}.import"));
    if staging.exists() {
        fs::remove_dir_all(&staging).map_err(|e| format!("{}: {e}", staging.display()))?;
    }
    fs::create_dir_all(&staging).map_err(|e| format!("{}: {e}", staging.display()))?;
    let result = (|| {
        for (rel, bytes) in &p.files {
            // Paths were checked by the package reader: relative, safe segments.
            let path = rel
                .split('/')
                .fold(staging.clone(), |acc, seg| acc.join(seg));
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
            }
            fs::write(&path, bytes).map_err(|e| format!("{}: {e}", path.display()))?;
        }
        let back = folder_files(&staging)?;
        if back != p.files {
            return Err(format!("{}: files read back differ", staging.display()));
        }
        Ok(())
    })();
    if let Err(e) = result {
        let _ = fs::remove_dir_all(&staging);
        return Err(e);
    }
    if target.exists() {
        let old = out.join(format!(".{id}.old"));
        if old.exists() {
            fs::remove_dir_all(&old).map_err(|e| format!("{}: {e}", old.display()))?;
        }
        fs::rename(&target, &old).map_err(|e| format!("{}: {e}", target.display()))?;
        fs::rename(&staging, &target).map_err(|e| format!("{}: {e}", target.display()))?;
        fs::remove_dir_all(&old).map_err(|e| format!("{}: {e}", old.display()))?;
    } else {
        fs::rename(&staging, &target).map_err(|e| format!("{}: {e}", target.display()))?;
    }
    Ok(target)
}

/// The id is in the menu list or the academy catalog.
fn listed(data: &Path, id: &str) -> Result<bool, String> {
    let index: serde_json::Value =
        serde_json::from_str(&read_json(&data.join("scenarios").join("index.json"))?)
            .map_err(|e| format!("index.json: {e}"))?;
    let in_menu = index["scenarios"]
        .as_array()
        .is_some_and(|a| a.iter().any(|x| x.as_str() == Some(id)));
    let academy = crate::tutorial::academy(data)?;
    let in_academy = academy.available().any(|l| l.id == id);
    Ok(in_menu || in_academy)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn data_root() -> PathBuf {
        PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").expect("cargo sets CARGO_MANIFEST_DIR"))
            .join("../../data")
    }

    fn scratch(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("cl-package-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("scratch dir");
        dir
    }

    /// Designer 2026-12-05: export → file → import → folder, byte for byte,
    /// for every scenario of data/scenarios.
    #[test]
    fn pkg_sim_roundtrip_on_disk_every_scenario() {
        let data = data_root();
        let dir = scratch("roundtrip");
        let mut ids: Vec<String> = fs::read_dir(data.join("scenarios"))
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.path().join("scenario.json").is_file())
            .filter_map(|e| e.file_name().into_string().ok())
            .collect();
        ids.sort();
        assert!(ids.len() >= 18);
        let out = dir.join("installed");
        fs::create_dir_all(&out).unwrap();
        for id in &ids {
            let zip = dir.join(format!("{id}.zip"));
            fs::write(&zip, export_scenario(&data, id, None).unwrap()).unwrap();
            let p = verify_file(&data, &zip).unwrap();
            let target = install(&p, &out, false).unwrap();
            assert_eq!(target, out.join(id));
            let original = folder_files(&data.join("scenarios").join(id)).unwrap();
            let installed = folder_files(&target).unwrap();
            assert_eq!(
                original.keys().collect::<Vec<_>>(),
                installed.keys().collect::<Vec<_>>(),
                "{id}"
            );
            for (path, bytes) in &original {
                assert!(installed[path] == *bytes, "{id}/{path} differs");
            }
        }
        // An existing folder needs --replace; with it the folder is replaced.
        let zip = dir.join("golan67.zip");
        let p = verify_file(&data, &zip).unwrap();
        assert!(install(&p, &out, false)
            .unwrap_err()
            .contains("already exists"));
        fs::write(out.join("golan67").join("stale.json"), "{}").unwrap();
        install(&p, &out, true).unwrap();
        assert!(!out.join("golan67").join("stale.json").exists());
        assert!(!out.join(".golan67.import").exists() && !out.join(".golan67.old").exists());
        fs::remove_dir_all(&dir).unwrap();
    }

    /// Designer 2026-12-07 (stage 6 step 2): a package brings its own texts.
    /// Installed into a data copy that does not have the scenario, it passes
    /// the checks there and its names and briefing have texts, while the
    /// common data/locale stay byte for byte as they were.
    #[test]
    fn pkg_sim_texts_travel_with_the_package_into_a_clean_copy() {
        let data = data_root();
        let dir = scratch("clean");
        let copy = dir.join("data");
        fs::create_dir_all(copy.join("scenarios")).unwrap();
        for f in [
            "rules.json",
            "terrain.json",
            "units.json",
            "tech.json",
            "package.json",
        ] {
            fs::copy(data.join(f), copy.join(f)).unwrap();
        }
        fs::create_dir_all(copy.join("locale")).unwrap();
        for lang in ["ru", "en"] {
            let f = format!("{lang}.json");
            fs::copy(data.join("locale").join(&f), copy.join("locale").join(&f)).unwrap();
        }
        let common = common_locales(&copy).unwrap();
        for id in ["golan67", "sinai67", "academy_01_cyprus74"] {
            // The scenario's own keys are not in the common texts.
            let own = folder_files(&data.join("scenarios").join(id).join("locale")).unwrap();
            let ru = ceasefire_package::parse_locale("ru.json", &own["ru.json"]).unwrap();
            assert!(!ru.is_empty(), "{id}");
            assert!(ru.keys().all(|k| !common["ru"].contains_key(k)), "{id}");
            let zip = dir.join(format!("{id}.zip"));
            fs::write(&zip, export_scenario(&data, id, None).unwrap()).unwrap();
            let p = verify_file(&copy, &zip).unwrap();
            let target = install(&p, &copy.join("scenarios"), false).unwrap();
            let files = folder_files(&target).unwrap();
            let installed = ceasefire_package::check_texts(&common, &files).unwrap();
            assert_eq!(installed["ru"], ru, "{id}");
        }
        let all = |id: &str, k: &str| {
            let files = folder_files(&copy.join("scenarios").join(id)).unwrap();
            let own = ceasefire_package::check_texts(&common, &files).unwrap();
            ceasefire_package::merge(&common, &own)["ru"]
                .get(k)
                .cloned()
        };
        assert_eq!(
            all("golan67", "scenario.golan67.name").as_deref(),
            Some("Голаны-67")
        );
        assert!(all("golan67", "briefing.golan67.essay").is_some());
        assert!(all("sinai67", "briefing.sinai67.essay").is_some());
        for lang in ["ru", "en"] {
            let f = format!("{lang}.json");
            assert!(
                fs::read(copy.join("locale").join(&f)).unwrap()
                    == fs::read(data.join("locale").join(&f)).unwrap()
            );
        }
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn pkg_sim_broken_file_is_refused_and_nothing_installed() {
        let data = data_root();
        let dir = scratch("broken");
        let mut bytes = export_scenario(&data, "academy_01_cyprus74", None).unwrap();
        // Damage a byte in the middle of the archive.
        let mid = bytes.len() / 2;
        bytes[mid] ^= 0xff;
        let zip = dir.join("broken.zip");
        fs::write(&zip, &bytes).unwrap();
        let e = verify_file(&data, &zip).unwrap_err();
        assert!(e.contains("broken.zip"), "{e}");
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn pkg_sim_options_parse() {
        let a = |s: &str| s.split(' ').map(str::to_owned).collect::<Vec<_>>();
        assert!(matches!(
            parse_options(&a("export golan67 --revision 3")).unwrap(),
            Options::Export {
                revision: Some(3),
                ..
            }
        ));
        assert!(matches!(
            parse_options(&a("export golan67")).unwrap(),
            Options::Export { revision: None, .. }
        ));
        assert!(matches!(
            parse_options(&a("import x.zip --replace --out /tmp/x")).unwrap(),
            Options::Import { replace: true, .. }
        ));
        assert!(parse_options(&a("export")).is_err());
        assert!(parse_options(&a("unpack x.zip")).is_err());
    }
}
