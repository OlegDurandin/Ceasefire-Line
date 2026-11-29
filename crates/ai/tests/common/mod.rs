#![allow(dead_code)]
//! Test data from the repository at RUN time (designer decision 2026-11-29):
//! a test binary built in one checkout reads the data of the checkout it
//! runs in, never the one it was compiled in. Cargo sets `CARGO_MANIFEST_DIR`
//! for the test process; without it the root is searched from the current
//! directory. Never `env!("CARGO_MANIFEST_DIR")` or `include_str!` of data.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

fn is_root(dir: &Path) -> bool {
    dir.join("data/rules.json").is_file() && dir.join("Cargo.toml").is_file()
}

/// The repository root: the nearest ancestor (inclusive) of the runtime
/// `CARGO_MANIFEST_DIR`, else of the current directory, with `data/rules.json`.
pub fn repo_root() -> &'static Path {
    static ROOT: OnceLock<PathBuf> = OnceLock::new();
    ROOT.get_or_init(|| {
        let manifest = std::env::var_os("CARGO_MANIFEST_DIR").map(PathBuf::from);
        let cwd = std::env::current_dir().ok();
        manifest
            .iter()
            .chain(cwd.iter())
            .find_map(|start| start.ancestors().find(|d| is_root(d)).map(Path::to_path_buf))
            .expect("repository root (data/rules.json) not found from CARGO_MANIFEST_DIR or the current directory")
    })
}

/// A file of the repository (`rel` from the root), read once per test process.
pub fn repo_str(rel: &str) -> &'static str {
    static CACHE: OnceLock<Mutex<BTreeMap<String, &'static str>>> = OnceLock::new();
    let mut cache = CACHE
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    cache.entry(rel.to_owned()).or_insert_with(|| {
        let path = repo_root().join(rel);
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
        Box::leak(text.into_boxed_str())
    })
}

/// A file under `data/` (`rel` from `data/`).
pub fn data_str(rel: &str) -> &'static str {
    repo_str(&format!("data/{rel}"))
}
