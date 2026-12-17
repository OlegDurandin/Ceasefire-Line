//! Scenario package (designer 2026-12-05): export → import of every scenario
//! byte for byte, and refusals with a clear error on broken packages.

mod common;

use std::collections::BTreeMap;

use ceasefire_package::{
    check_scenario, export, open, scenario_revision, ExportInput, Manifest, PackageError, CARD,
    LOCALE_DIR, MANIFEST,
};
use common::{config, data, locales, scenario_files, scenario_ids, tables, zip_of};

const SMALL: &str = "academy_01_cyprus74";

fn pack(id: &str) -> (Vec<u8>, BTreeMap<String, Vec<u8>>) {
    let cfg = config();
    let files = scenario_files(id);
    let bytes = export(
        &ExportInput {
            id,
            package_version: 1,
            files: &files,
            tables: &tables(&cfg),
        },
        &cfg,
    )
    .unwrap_or_else(|e| panic!("{id}: export: {e}"));
    (bytes, files)
}

/// The package's entries (manifest first) for tampering.
fn entries(id: &str) -> (Manifest, BTreeMap<String, Vec<u8>>) {
    let cfg = config();
    let (bytes, _) = pack(id);
    let p = open(&bytes, &cfg, &tables(&cfg)).expect("open");
    (p.manifest, p.files)
}

fn rezip(manifest: &Manifest, files: &BTreeMap<String, Vec<u8>>) -> Vec<u8> {
    let text = manifest.to_json().expect("manifest");
    let mut list: Vec<(&str, &[u8])> = vec![(MANIFEST, text.as_bytes())];
    list.extend(files.iter().map(|(p, b)| (p.as_str(), b.as_slice())));
    zip_of(&list)
}

fn open_err(bytes: &[u8]) -> PackageError {
    let cfg = config();
    open(bytes, &cfg, &tables(&cfg)).expect_err("the package must be refused")
}

#[test]
fn pkg_roundtrip_every_scenario_byte_for_byte() {
    let cfg = config();
    let data = data();
    let locales = locales();
    let ids = scenario_ids();
    assert!(ids.len() >= 18, "{ids:?}");
    for id in ids {
        let (bytes, files) = pack(&id);
        let p = open(&bytes, &cfg, &tables(&cfg)).unwrap_or_else(|e| panic!("{id}: open: {e}"));
        assert_eq!(p.manifest.id, id);
        assert!(p.warnings.is_empty(), "{id}: {:?}", p.warnings);
        assert_eq!(
            p.files.keys().collect::<Vec<_>>(),
            files.keys().collect::<Vec<_>>(),
            "{id}"
        );
        for (path, b) in &files {
            assert!(
                p.files[path] == *b,
                "{id}/{path} differs after the round trip"
            );
        }
        assert_eq!(
            p.manifest.licenses.files,
            vec!["LICENSE-DATA.md".to_owned()],
            "{id}"
        );
        assert_eq!(p.manifest.licenses.sources.len(), 2, "{id}");
        let checked = check_scenario(&data, &p.files, &locales)
            .unwrap_or_else(|e| panic!("{id}: check: {e}"));
        assert!(checked.units > 0, "{id}");
        assert!(checked.warnings.is_empty(), "{id}: {:?}", checked.warnings);
    }
}

#[test]
fn pkg_export_is_deterministic() {
    assert_eq!(pack(SMALL).0, pack(SMALL).0);
}

#[test]
fn pkg_manifest_carries_versions_and_hashes() {
    let (m, files) = entries(SMALL);
    assert_eq!(m.format, ceasefire_package::FORMAT);
    assert_eq!(
        (
            m.format_version,
            m.package_version,
            m.map_version,
            m.tables_version
        ),
        (1, 1, 1, 1)
    );
    assert_eq!(
        m.tables_sha256.keys().collect::<Vec<_>>(),
        ["rules.json", "tech.json", "terrain.json", "units.json"]
    );
    assert_eq!(m.files.len(), files.len());
    let map = m
        .files
        .iter()
        .find(|f| f.path == "map.json")
        .expect("map.json");
    assert_eq!(
        map.sha256,
        ceasefire_package::sha256_hex(&files["map.json"])
    );
}

#[test]
fn pkg_broken_hash_is_refused() {
    let (m, mut files) = entries(SMALL);
    let map = files.get_mut("map.json").unwrap();
    let i = map.iter().position(|b| *b == b'0').unwrap();
    map[i] = b'1';
    match open_err(&rezip(&m, &files)) {
        PackageError::HashMismatch { path, .. } => assert_eq!(path, "map.json"),
        e => panic!("{e}"),
    }
}

#[test]
fn pkg_size_mismatch_is_refused() {
    let (m, mut files) = entries(SMALL);
    files.get_mut("events.json").unwrap().push(b'\n');
    assert!(matches!(
        open_err(&rezip(&m, &files)),
        PackageError::SizeMismatch { .. }
    ));
}

#[test]
fn pkg_foreign_tables_version_only_warns() {
    // Designer 2026-12-07: another tables version is a warning, import allowed.
    let (mut m, files) = entries(SMALL);
    m.tables_version = 2;
    let cfg = config();
    let p = open(&rezip(&m, &files), &cfg, &tables(&cfg)).expect("opens with a warning");
    assert_eq!(p.warnings.len(), 1, "{:?}", p.warnings);
    assert!(
        p.warnings[0].contains("tables version 2"),
        "{:?}",
        p.warnings
    );
    // A build with newer tables opens a package of the old ones too.
    let mut cfg = config();
    cfg.tables_version = 2;
    let (bytes, _) = pack(SMALL);
    let p = open(&bytes, &cfg, &tables(&cfg)).expect("opens with a warning");
    assert_eq!(p.warnings.len(), 1, "{:?}", p.warnings);
    assert!(p.warnings[0].contains("this build has tables version 2"));
}

#[test]
fn pkg_changed_tables_of_the_same_version_only_warn() {
    let cfg = config();
    let (bytes, _) = pack(SMALL);
    let mut local = tables(&cfg);
    local.get_mut("rules.json").unwrap().push(b'\n');
    let p = open(&bytes, &cfg, &local).expect("same version opens");
    assert_eq!(p.warnings.len(), 1);
    assert!(p.warnings[0].starts_with("rules.json"), "{:?}", p.warnings);
}

#[test]
fn pkg_foreign_format_and_map_versions_are_refused() {
    let (mut m, files) = entries(SMALL);
    m.format_version = 9;
    assert_eq!(
        open_err(&rezip(&m, &files)),
        PackageError::FormatVersion {
            found: 9,
            expected: 1
        }
    );

    let (mut m, files) = entries(SMALL);
    m.map_version = 2;
    assert_eq!(
        open_err(&rezip(&m, &files)),
        PackageError::MapVersionMismatch {
            listed: 2,
            actual: 1
        }
    );

    // map.json of a schema this build does not read (manifest consistent).
    let (mut m, mut files) = entries(SMALL);
    let mut map: serde_json::Value = serde_json::from_slice(&files["map.json"]).unwrap();
    map["schema_version"] = 2.into();
    let bytes = serde_json::to_vec(&map).unwrap();
    let entry = m.files.iter_mut().find(|f| f.path == "map.json").unwrap();
    entry.size = bytes.len() as u64;
    entry.sha256 = ceasefire_package::sha256_hex(&bytes);
    m.map_version = 2;
    files.insert("map.json".into(), bytes);
    assert_eq!(
        open_err(&rezip(&m, &files)),
        PackageError::MapVersion {
            found: 2,
            supported: 1
        }
    );
}

#[test]
fn pkg_manifest_and_files_must_match() {
    let (m, mut files) = entries(SMALL);
    files.insert("extra.json".into(), b"{}".to_vec());
    assert_eq!(
        open_err(&rezip(&m, &files)),
        PackageError::Unlisted {
            path: "extra.json".into()
        }
    );
    let (m, mut files) = entries(SMALL);
    files.remove("events.json");
    assert_eq!(
        open_err(&rezip(&m, &files)),
        PackageError::Missing {
            path: "events.json".into()
        }
    );
    let (mut m, files) = entries(SMALL);
    m.id = "golan67".into();
    assert!(matches!(
        open_err(&rezip(&m, &files)),
        PackageError::Manifest(_)
    ));
    let (_, files) = entries(SMALL);
    let list: Vec<(&str, &[u8])> = files
        .iter()
        .map(|(p, b)| (p.as_str(), b.as_slice()))
        .collect();
    assert_eq!(open_err(&zip_of(&list)), PackageError::NoManifest);
    assert!(matches!(
        open_err(&zip_of(&[(MANIFEST, b"{\"format\": 1}")])),
        PackageError::Manifest(_)
    ));
}

#[test]
fn pkg_licenses_must_be_in_the_package() {
    let (mut m, mut files) = entries(SMALL);
    files.remove("LICENSE-DATA.md");
    m.files.retain(|f| f.path != "LICENSE-DATA.md");
    assert!(matches!(
        open_err(&rezip(&m, &files)),
        PackageError::Licenses(_)
    ));
    m.licenses.files.clear();
    assert!(matches!(
        open_err(&rezip(&m, &files)),
        PackageError::Licenses(_)
    ));
    // Export refuses an open-data map without a license file as well.
    let cfg = config();
    let e = export(
        &ExportInput {
            id: SMALL,
            package_version: 1,
            files: &files,
            tables: &tables(&cfg),
        },
        &cfg,
    )
    .unwrap_err();
    assert!(matches!(e, PackageError::Licenses(_)), "{e}");
}

#[test]
fn pkg_unsafe_archives_are_refused() {
    let m = b"{}" as &[u8];
    for name in [
        "../evil.json",
        "/abs.json",
        "tiles/../../x.json",
        ".hidden",
        "a\\b.json",
    ] {
        assert!(
            matches!(
                open_err(&zip_of(&[(MANIFEST, m), (name, b"x")])),
                PackageError::UnsafeName { .. }
            ),
            "{name}"
        );
    }
    assert!(matches!(
        open_err(&zip_of(&[
            (MANIFEST, m),
            ("Map.json", b"x"),
            ("map.json", b"y")
        ])),
        PackageError::Duplicate { .. }
    ));
    // A symbolic link.
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    zip.add_symlink(
        "link.json",
        "/etc/passwd",
        zip::write::SimpleFileOptions::DEFAULT,
    )
    .unwrap();
    let bytes = zip.finish().unwrap().into_inner();
    assert!(matches!(open_err(&bytes), PackageError::Symlink { .. }));
    // Not a ZIP at all.
    assert!(matches!(open_err(b"not a zip"), PackageError::Zip(_)));
}

#[test]
fn pkg_limits_are_enforced() {
    let (bytes, _) = pack(SMALL);
    let base = config();
    let t = tables(&base);
    let mut cfg = base.clone();
    cfg.limits.max_archive_bytes = 1000;
    assert!(matches!(
        open(&bytes, &cfg, &t).unwrap_err(),
        PackageError::ArchiveTooLarge { .. }
    ));
    let mut cfg = base.clone();
    cfg.limits.max_files = 3;
    assert!(matches!(
        open(&bytes, &cfg, &t).unwrap_err(),
        PackageError::TooManyFiles { .. }
    ));
    let mut cfg = base.clone();
    cfg.limits.max_file_bytes = 10_000;
    assert!(matches!(
        open(&bytes, &cfg, &t).unwrap_err(),
        PackageError::FileTooLarge { .. }
    ));
    let mut cfg = base;
    cfg.limits.max_total_bytes = 50_000;
    assert!(matches!(
        open(&bytes, &cfg, &t).unwrap_err(),
        PackageError::TotalTooLarge { .. }
    ));
}

#[test]
fn pkg_broken_scenario_fails_the_check() {
    let (_, mut files) = entries(SMALL);
    let mut scn: serde_json::Value = serde_json::from_slice(&files["scenario.json"]).unwrap();
    // A unit off the map.
    scn["units"][0]["hex"] = serde_json::json!([999, 999]);
    files.insert("scenario.json".into(), serde_json::to_vec(&scn).unwrap());
    let e = check_scenario(&data(), &files, &locales()).unwrap_err();
    assert!(matches!(e, PackageError::Scenario(_)), "{e}");
}

/// Designer 2026-12-07 (stage 6 step 2): a package carries its own texts;
/// without them, or with a text missing in one language, or with a key the
/// common texts already have, the check refuses it.
#[test]
fn pkg_texts_must_be_complete_and_own() {
    let id = "golan67";
    let (_, files) = entries(id);
    let en = format!("{LOCALE_DIR}/en.json");
    let ru = format!("{LOCALE_DIR}/ru.json");
    assert!(
        files.contains_key(&ru) && files.contains_key(&en),
        "{id}: no locale/"
    );
    check_scenario(&data(), &files, &locales()).expect("complete");
    // No texts at all: the scenario's own keys have no text.
    let mut bare = files.clone();
    bare.remove(&ru);
    bare.remove(&en);
    let e = check_scenario(&data(), &bare, &locales()).unwrap_err();
    assert!(matches!(e, PackageError::Texts(_)), "{e}");
    assert!(e.to_string().contains("without a text"), "{e}");
    // One language only.
    let mut half = files.clone();
    half.remove(&en);
    let e = check_scenario(&data(), &half, &locales()).unwrap_err();
    assert!(e.to_string().contains("locale/en.json"), "{e}");
    // A key of the common texts repeated.
    let mut twice = files.clone();
    for (lang, path) in [("ru", &ru), ("en", &en)] {
        let mut t: serde_json::Map<String, serde_json::Value> =
            serde_json::from_slice(&twice[path]).unwrap();
        t.insert(
            "ui.title".into(),
            locales()[lang]["ui.title"].clone().into(),
        );
        twice.insert(path.clone(), serde_json::to_vec(&t).unwrap());
    }
    let e = check_scenario(&data(), &twice, &locales()).unwrap_err();
    assert!(e.to_string().contains("ui.title"), "{e}");
}

/// Designer 2026-12-13: a package may carry its card picture `card.webp`
/// (WebP within the limits of `data/package.json` `card`); export and
/// import refuse another format or a bigger picture.
#[test]
fn pkg_card_picture_is_checked() {
    let cfg = config();
    let t = tables(&cfg);
    let mut files = scenario_files(SMALL);
    let illustration = common::repo_root().join("assets/briefing/briefing_golan67.webp");
    let card = std::fs::read(illustration).expect("illustration");
    assert_eq!(ceasefire_package::webp_size(&card), Some((1600, 900)));
    files.insert(CARD.to_owned(), card.clone());
    let input = |files| ExportInput {
        id: SMALL,
        package_version: 1,
        files,
        tables: &t,
    };
    let bytes = export(&input(&files), &cfg).expect("export with a card");
    let p = open(&bytes, &cfg, &t).expect("open with a card");
    assert_eq!(p.files[CARD], card);
    // Too big in pixels or bytes: refused on import (and on export).
    let mut small = cfg.clone();
    small.card.max_width = 1000;
    assert!(matches!(
        open(&bytes, &small, &t).unwrap_err(),
        PackageError::Card(_)
    ));
    assert!(matches!(
        export(&input(&files), &small).unwrap_err(),
        PackageError::Card(_)
    ));
    let mut small = cfg.clone();
    small.card.max_bytes = 1000;
    assert!(matches!(
        open(&bytes, &small, &t).unwrap_err(),
        PackageError::Card(_)
    ));
    // Not WebP: a PNG under the name.
    let mut png = files.clone();
    png.insert(CARD.to_owned(), files["hillshade.png"].clone());
    let e = export(&input(&png), &cfg).unwrap_err();
    assert!(e.to_string().contains("not a WebP"), "{e}");
}

/// Stage 6 (designer 2026-12-17): the package revision is scenario.json's
/// `package_version` (none — 1); the core accepts the field, export writes
/// it into the manifest.
#[test]
fn pkg_revision_comes_from_scenario_json() {
    let cfg = config();
    let mut files = scenario_files(SMALL);
    assert_eq!(scenario_revision(&files).unwrap(), 1);
    let with = |files: &mut BTreeMap<String, Vec<u8>>, v: serde_json::Value| {
        let mut s: serde_json::Value = serde_json::from_slice(&files["scenario.json"]).unwrap();
        s["package_version"] = v;
        files.insert(
            "scenario.json".to_owned(),
            serde_json::to_vec_pretty(&s).unwrap(),
        );
    };
    with(&mut files, serde_json::json!(3));
    assert_eq!(scenario_revision(&files).unwrap(), 3);
    check_scenario(&data(), &files, &locales()).expect("the core reads package_version");
    let bytes = export(
        &ExportInput {
            id: SMALL,
            package_version: scenario_revision(&files).unwrap(),
            files: &files,
            tables: &tables(&cfg),
        },
        &cfg,
    )
    .unwrap();
    let p = open(&bytes, &cfg, &tables(&cfg)).unwrap();
    assert_eq!(p.manifest.package_version, 3);
    for bad in [
        serde_json::json!(0),
        serde_json::json!("2"),
        serde_json::json!(1.5),
    ] {
        with(&mut files, bad.clone());
        let e = scenario_revision(&files).unwrap_err();
        assert!(matches!(e, PackageError::Scenario(_)), "{bad}: {e}");
        assert!(e.to_string().contains("package_version"), "{e}");
    }
}
