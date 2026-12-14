//! The scenario editor in the desktop app (designer 2026-12-07 (6), stage 6):
//! the author's working scenarios as folders `<app data>/editor/<id>/`, apart
//! from the installed packages (`user-scenarios/`, user_scenarios.rs) and
//! from the built-in scenarios of the app (never written). The client side is
//! client/src/editor/backend.ts (`tauriBackend`); what the dev server does
//! with data/scenarios/<id> (client/save-path.ts) this does here.
//!
//! Safety: an id is a package id (`a–z 0–9 _`); a path inside a folder is a
//! package path (crates/package: segments of `A–Z a–z 0–9 _ - .`, no hidden
//! or device names); the page writes only the editor's documents and the card
//! picture, and installs whole folders through a hidden staging folder. Paths
//! outside the app data folder are never named by the page: the map folder
//! and the package's target are chosen in system dialogs here.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use tauri::ipc::{InvokeBody, Request, Response};
use tauri::{AppHandle, Manager, State};

/// The error text the client reads as «no such scenario or file».
pub const NOT_FOUND: &str = "not found";
/// Files the editor may overwrite inside a working scenario (client/save-path.ts `SAVABLE`).
pub const SAVABLE: [&str; 6] = [
    "map.json",
    "scenario.json",
    "events.json",
    "briefing.json",
    "locale/ru.json",
    "locale/en.json",
];
/// The package card picture (designer 2026-12-13).
pub const CARD_FILE: &str = "card.webp";
/// The largest folder accepted in one piece (data/package.json `max_archive_bytes` ×4: unpacked tiles).
pub const MAX_FOLDER: usize = 256 * 1024 * 1024;
/// The most files of one folder (a mapgen map with its tiles has a few hundred).
pub const MAX_FILES: usize = 20_000;
/// The pseudo-file carrying a picked folder's name in a packed reply (never a package path).
pub const FOLDER_NAME: &str = "@folder";

pub struct EditorStore {
    dir: PathBuf,
}

impl EditorStore {
    /// `<app data>/editor`, created if missing.
    pub fn open(app: &AppHandle) -> Result<Self, Box<dyn std::error::Error>> {
        Ok(Self::at(&app.path().app_data_dir()?.join("editor"))?)
    }

    /// The store in `dir`, created if missing.
    pub fn at(dir: &Path) -> io::Result<Self> {
        fs::create_dir_all(dir)?;
        Ok(Self {
            dir: dir.to_path_buf(),
        })
    }

    fn folder(&self, id: &str) -> Result<PathBuf, String> {
        check_id(id)?;
        Ok(self.dir.join(id))
    }

    /// The folder of an existing working scenario (it has scenario.json).
    fn existing(&self, id: &str) -> Result<PathBuf, String> {
        let dir = self.folder(id)?;
        if dir.join("scenario.json").is_file() {
            Ok(dir)
        } else {
            Err(NOT_FOUND.to_owned())
        }
    }

    /// The ids of the working scenarios (folders with scenario.json), sorted.
    pub fn list(&self) -> io::Result<Vec<String>> {
        let mut out: Vec<String> = fs::read_dir(&self.dir)?
            .filter_map(|e| e.ok())
            .filter_map(|e| e.file_name().to_str().map(str::to_owned))
            .filter(|id| check_id(id).is_ok() && self.dir.join(id).join("scenario.json").is_file())
            .collect();
        out.sort();
        Ok(out)
    }

    /// Every file of a working scenario by relative path.
    pub fn read_folder(&self, id: &str) -> Result<Vec<(String, Vec<u8>)>, String> {
        read_tree(&self.existing(id)?)
    }

    pub fn read_file(&self, id: &str, path: &str) -> Result<Vec<u8>, String> {
        if !safe_path(path) {
            return Err(format!("unsafe path `{path}`"));
        }
        let dir = self.existing(id)?;
        match fs::read(join(&dir, path)) {
            Ok(b) => Ok(b),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Err(NOT_FOUND.to_owned()),
            Err(e) => Err(e.to_string()),
        }
    }

    /// One of the editor's documents (`SAVABLE`) or the card picture, into an existing working scenario.
    pub fn write_file(&self, id: &str, path: &str, bytes: &[u8]) -> Result<(), String> {
        if !SAVABLE.contains(&path) && path != CARD_FILE {
            return Err(format!("the editor does not write `{path}`"));
        }
        if path == CARD_FILE {
            card_problem(bytes)?;
        } else if bytes.len() > MAX_FOLDER {
            return Err(format!("`{path}` is larger than {MAX_FOLDER} bytes"));
        }
        let target = join(&self.existing(id)?, path);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        write_atomic(&target, bytes).map_err(|e| e.to_string())
    }

    /// Only the card picture may be removed.
    pub fn remove_file(&self, id: &str, path: &str) -> Result<(), String> {
        if path != CARD_FILE {
            return Err(format!("the editor does not remove `{path}`"));
        }
        match fs::remove_file(join(&self.existing(id)?, path)) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e.to_string()),
            _ => Ok(()),
        }
    }

    /// A whole scenario folder (a new scenario, a copy, an imported package):
    /// a hidden staging folder, read back, then renamed into place. An
    /// existing one is replaced only with `replace`; «exists» otherwise.
    pub fn put_folder(
        &self,
        id: &str,
        files: &[(String, Vec<u8>)],
        replace: bool,
    ) -> Result<&'static str, String> {
        let target = self.folder(id)?;
        check_files(files)?;
        if !files.iter().any(|(p, _)| p == "scenario.json")
            || !files.iter().any(|(p, _)| p == "map.json")
        {
            return Err("no scenario.json or map.json".to_owned());
        }
        if target.exists() && !replace {
            return Ok("exists");
        }
        let staging = self.dir.join(format!(".{id}.import"));
        let result = (|| -> Result<(), String> {
            remove_dir(&staging)?;
            for (p, b) in files {
                let path = join(&staging, p);
                if let Some(parent) = path.parent() {
                    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                }
                fs::write(&path, b).map_err(|e| e.to_string())?;
            }
            let mut back = read_tree(&staging)?;
            let mut want: Vec<_> = files.to_vec();
            back.sort();
            want.sort();
            if back != want {
                return Err("files read back differ".to_owned());
            }
            Ok(())
        })();
        if let Err(e) = result {
            let _ = remove_dir(&staging);
            return Err(e);
        }
        if target.exists() {
            let old = self.dir.join(format!(".{id}.old"));
            remove_dir(&old)?;
            fs::rename(&target, &old).map_err(|e| e.to_string())?;
            fs::rename(&staging, &target).map_err(|e| e.to_string())?;
            remove_dir(&old)?;
        } else {
            fs::rename(&staging, &target).map_err(|e| e.to_string())?;
        }
        Ok("installed")
    }

    /// Deletes a working scenario (its folder).
    pub fn remove(&self, id: &str) -> Result<(), String> {
        remove_dir(&self.folder(id)?)
    }

    /// The saved scenario's texts for a hint run: scenario.json, map.json, events.json.
    pub fn scenario_texts(&self, id: &str) -> Result<(String, String, Option<String>), String> {
        let text = |p: &str| {
            self.read_file(id, p)
                .and_then(|b| String::from_utf8(b).map_err(|e| format!("{p}: {e}")))
        };
        let events = match text("events.json") {
            Ok(t) => Some(t),
            Err(e) if e == NOT_FOUND => None,
            Err(e) => return Err(e),
        };
        Ok((text("scenario.json")?, text("map.json")?, events))
    }
}

/// crates/package `check_id`: `a–z 0–9 _`, 1–64 bytes.
pub fn check_id(id: &str) -> Result<(), String> {
    if !id.is_empty()
        && id.len() <= 64
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
    {
        Ok(())
    } else {
        Err(format!("bad scenario id `{id}`"))
    }
}

/// A path inside a scenario package (crates/package, client/save-path.ts
/// `safePackagePath`): segments of `A–Z a–z 0–9 _ - .` joined by `/`, none
/// empty, hidden or a device name, at most 160 bytes.
pub fn safe_path(rel: &str) -> bool {
    const DEVICES: [&str; 4] = ["con", "prn", "aux", "nul"];
    let device = |s: &str| {
        let stem = s.split('.').next().unwrap_or(s).to_ascii_lowercase();
        DEVICES.contains(&stem.as_str())
            || ((stem.starts_with("com") || stem.starts_with("lpt"))
                && stem.len() == 4
                && matches!(stem.as_bytes()[3], b'1'..=b'9'))
    };
    !rel.is_empty()
        && rel.len() <= 160
        && rel.split('/').all(|s| {
            let b = s.as_bytes();
            !b.is_empty()
                && b[0] != b'.'
                && b.iter()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-' | b'.'))
                && !device(s)
        })
}

fn join(dir: &Path, rel: &str) -> PathBuf {
    rel.split('/').fold(dir.to_path_buf(), |p, s| p.join(s))
}

fn check_files(files: &[(String, Vec<u8>)]) -> Result<(), String> {
    if files.len() > MAX_FILES {
        return Err(format!("more than {MAX_FILES} files"));
    }
    let mut total = 0usize;
    let mut seen = std::collections::BTreeSet::new();
    for (p, b) in files {
        if !safe_path(p) {
            return Err(format!("unsafe path `{p}`"));
        }
        if !seen.insert(p.as_str()) {
            return Err(format!("`{p}` twice"));
        }
        total += b.len();
        if total > MAX_FOLDER {
            return Err(format!("the folder is larger than {MAX_FOLDER} bytes"));
        }
    }
    Ok(())
}

/// Designer 2026-12-13: a card picture is a WebP (RIFF … WEBP); its size in
/// pixels and bytes was checked in WASM (crates/package `check_card`) first.
pub fn card_problem(bytes: &[u8]) -> Result<(), String> {
    if bytes.len() > MAX_FOLDER {
        return Err("the card picture is too large".to_owned());
    }
    if bytes.len() >= 16 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Ok(())
    } else {
        Err("not a WebP picture".to_owned())
    }
}

fn remove_dir(dir: &Path) -> Result<(), String> {
    match fs::remove_dir_all(dir) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e.to_string()),
        _ => Ok(()),
    }
}

/// Through a hidden temporary file and a rename: never half a file.
fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("file");
    let tmp = path.with_file_name(format!(".{name}.tmp"));
    fs::write(&tmp, bytes)?;
    fs::rename(&tmp, path)
}

/// The files of a folder by relative path, sorted: hidden files left out,
/// symbolic links and unsafe names refused, at most `MAX_FILES` files and
/// `MAX_FOLDER` bytes.
pub fn read_tree(dir: &Path) -> Result<Vec<(String, Vec<u8>)>, String> {
    let mut out = Vec::new();
    let mut total = 0usize;
    let mut stack = vec![(dir.to_path_buf(), String::new())];
    while let Some((at, prefix)) = stack.pop() {
        let mut names: Vec<_> = fs::read_dir(&at)
            .map_err(|e| format!("{}: {e}", at.display()))?
            .filter_map(|e| e.ok())
            .collect();
        names.sort_by_key(|e| e.file_name());
        for entry in names {
            let name = entry.file_name();
            let Some(name) = name.to_str() else {
                return Err(format!("{}: a file name that is not UTF-8", at.display()));
            };
            if name.starts_with('.') {
                continue;
            }
            let rel = format!("{prefix}{name}");
            let kind = entry.file_type().map_err(|e| e.to_string())?;
            if kind.is_symlink() {
                return Err(format!("{rel}: symbolic links are not read"));
            }
            if kind.is_dir() {
                stack.push((entry.path(), format!("{rel}/")));
                continue;
            }
            if !safe_path(&rel) {
                return Err(format!("unsafe path `{rel}`"));
            }
            let bytes = fs::read(entry.path()).map_err(|e| format!("{rel}: {e}"))?;
            total += bytes.len();
            if total > MAX_FOLDER || out.len() >= MAX_FILES {
                return Err(format!("{}: the folder is too large", dir.display()));
            }
            out.push((rel, bytes));
        }
    }
    out.sort();
    Ok(out)
}

/// A mapgen map folder chosen by the author: it must have map.json (client
/// `newFromMap` takes map.json, the hillshade, tiles and licenses from it).
pub fn read_map_folder(dir: &Path) -> Result<Vec<(String, Vec<u8>)>, String> {
    if !dir.join("map.json").is_file() {
        return Err(format!(
            "{}: no map.json (a mapgen map folder has map.json, hillshade, tiles and LICENSE-DATA.md)",
            dir.display()
        ));
    }
    read_tree(dir)
}

/// Files in one byte string (client/src/editor/backend.ts `pack`/`unpack`):
/// for each file, the path's length (u32 LE), the path (UTF-8), the bytes'
/// length (u32 LE), the bytes.
pub fn pack(files: &[(String, Vec<u8>)]) -> Vec<u8> {
    let mut out = Vec::with_capacity(files.iter().map(|(p, b)| 8 + p.len() + b.len()).sum());
    for (p, b) in files {
        out.extend_from_slice(&(p.len() as u32).to_le_bytes());
        out.extend_from_slice(p.as_bytes());
        out.extend_from_slice(&(b.len() as u32).to_le_bytes());
        out.extend_from_slice(b);
    }
    out
}

pub fn unpack(mut bytes: &[u8]) -> Result<Vec<(String, Vec<u8>)>, String> {
    let mut out = Vec::new();
    let take = |n: usize, bytes: &mut &[u8]| -> Result<Vec<u8>, String> {
        if bytes.len() < n {
            return Err("a packed folder is cut short".to_owned());
        }
        let (head, rest) = bytes.split_at(n);
        *bytes = rest;
        Ok(head.to_vec())
    };
    while !bytes.is_empty() {
        let len = |b: Vec<u8>| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize;
        let n = len(take(4, &mut bytes)?);
        let path = String::from_utf8(take(n, &mut bytes)?).map_err(|e| e.to_string())?;
        let m = len(take(4, &mut bytes)?);
        out.push((path, take(m, &mut bytes)?));
    }
    Ok(out)
}

fn header<'a>(request: &'a Request<'_>, name: &str) -> Result<&'a str, String> {
    request
        .headers()
        .get(name)
        .and_then(|v| v.to_str().ok())
        .ok_or_else(|| format!("no {name} header"))
}

fn raw<'a>(request: &'a Request<'_>) -> Result<&'a [u8], String> {
    match request.body() {
        InvokeBody::Raw(bytes) => Ok(bytes),
        _ => Err("the body must be sent as raw bytes".to_owned()),
    }
}

#[tauri::command]
pub fn editor_list(store: State<'_, EditorStore>) -> Result<Vec<String>, String> {
    store.list().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn editor_read_folder(store: State<'_, EditorStore>, id: String) -> Result<Response, String> {
    store.read_folder(&id).map(|f| Response::new(pack(&f)))
}

#[tauri::command]
pub fn editor_read_file(
    store: State<'_, EditorStore>,
    id: String,
    path: String,
) -> Result<Response, String> {
    store.read_file(&id, &path).map(Response::new)
}

/// The bytes are the raw body; the id and path the headers `x-scenario-id`, `x-path`.
#[tauri::command]
pub fn editor_write_file(
    store: State<'_, EditorStore>,
    request: Request<'_>,
) -> Result<(), String> {
    store.write_file(
        header(&request, "x-scenario-id")?,
        header(&request, "x-path")?,
        raw(&request)?,
    )
}

#[tauri::command]
pub fn editor_remove_file(
    store: State<'_, EditorStore>,
    id: String,
    path: String,
) -> Result<(), String> {
    store.remove_file(&id, &path)
}

/// The packed files are the raw body; headers `x-scenario-id`, `x-replace` (`1` replaces).
#[tauri::command]
pub fn editor_put_folder(
    store: State<'_, EditorStore>,
    request: Request<'_>,
) -> Result<String, String> {
    let files = unpack(raw(&request)?)?;
    let replace = header(&request, "x-replace").is_ok_and(|v| v == "1");
    store
        .put_folder(header(&request, "x-scenario-id")?, &files, replace)
        .map(str::to_owned)
}

#[tauri::command]
pub fn editor_remove(store: State<'_, EditorStore>, id: String) -> Result<(), String> {
    store.remove(&id)
}

/// «Новый сценарий» from a mapgen map folder: the system folder dialog, then
/// the folder's files packed, the first one `@folder` (its name). Empty — cancelled.
#[tauri::command]
pub async fn editor_pick_map_folder(app: AppHandle) -> Result<Response, String> {
    use tauri_plugin_dialog::DialogExt;
    let picked =
        tauri::async_runtime::spawn_blocking(move || app.dialog().file().blocking_pick_folder())
            .await
            .map_err(|e| e.to_string())?;
    let Some(picked) = picked else {
        return Ok(Response::new(Vec::new()));
    };
    let dir = picked.into_path().map_err(|e| e.to_string())?;
    let name = dir
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("map")
        .to_owned();
    let mut files = vec![(FOLDER_NAME.to_owned(), name.into_bytes())];
    files.extend(read_map_folder(&dir)?);
    Ok(Response::new(pack(&files)))
}

/// Export: the package (raw body, made and checked in WASM) to a file the
/// author picks in the system save dialog; header `x-file-name` — the
/// suggested name. The written path, or null — cancelled.
#[tauri::command]
pub async fn editor_save_package(
    app: AppHandle,
    request: Request<'_>,
) -> Result<Option<String>, String> {
    use tauri_plugin_dialog::DialogExt;
    let bytes = raw(&request)?.to_vec();
    if bytes.len() > MAX_FOLDER {
        return Err("the package is too large".to_owned());
    }
    let name = header(&request, "x-file-name")
        .map(str::to_owned)
        .unwrap_or_else(|_| "scenario.zip".to_owned());
    let picked = tauri::async_runtime::spawn_blocking(move || {
        app.dialog()
            .file()
            .set_file_name(name)
            .add_filter("ZIP", &["zip"])
            .blocking_save_file()
    })
    .await
    .map_err(|e| e.to_string())?;
    let Some(picked) = picked else {
        return Ok(None);
    };
    let path = picked.into_path().map_err(|e| e.to_string())?;
    write_atomic(&path, &bytes).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(Some(path.display().to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp() -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "cl-editor-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn folder() -> Vec<(String, Vec<u8>)> {
        vec![
            ("map.json".into(), b"{\"m\":1}".to_vec()),
            ("scenario.json".into(), b"{\"id\":\"demo\"}".to_vec()),
            ("tiles/0/0_0.webp".into(), b"RIFF0000WEBPVP8 ".to_vec()),
        ]
    }

    #[test]
    fn put_read_write_remove() {
        let dir = temp();
        let s = EditorStore::at(&dir).unwrap();
        assert!(s.list().unwrap().is_empty());
        assert_eq!(s.read_folder("demo").unwrap_err(), NOT_FOUND);
        assert_eq!(s.put_folder("demo", &folder(), false).unwrap(), "installed");
        assert_eq!(s.list().unwrap(), vec!["demo".to_owned()]);
        assert_eq!(s.read_folder("demo").unwrap(), folder());
        // An existing one is replaced only when asked.
        let mut other = folder();
        other[0].1 = b"{\"m\":2}".to_vec();
        assert_eq!(s.put_folder("demo", &other, false).unwrap(), "exists");
        assert_eq!(s.read_file("demo", "map.json").unwrap(), b"{\"m\":1}");
        assert_eq!(s.put_folder("demo", &other, true).unwrap(), "installed");
        assert_eq!(s.read_file("demo", "map.json").unwrap(), b"{\"m\":2}");
        // The editor's documents: the first own text makes locale/.
        s.write_file("demo", "locale/ru.json", b"{}").unwrap();
        assert_eq!(s.read_file("demo", "locale/ru.json").unwrap(), b"{}");
        assert_eq!(s.read_file("demo", "events.json").unwrap_err(), NOT_FOUND);
        let (scn, map, events) = s.scenario_texts("demo").unwrap();
        assert_eq!(
            (scn.as_str(), map.as_str(), events),
            ("{\"id\":\"demo\"}", "{\"m\":2}", None)
        );
        // The card: only a WebP, removable.
        assert!(s
            .write_file("demo", CARD_FILE, b"PNG not webp....")
            .is_err());
        s.write_file("demo", CARD_FILE, b"RIFF\0\0\0\0WEBPVP8 x")
            .unwrap();
        s.remove_file("demo", CARD_FILE).unwrap();
        s.remove_file("demo", CARD_FILE).unwrap();
        assert_eq!(s.read_file("demo", CARD_FILE).unwrap_err(), NOT_FOUND);
        s.remove("demo").unwrap();
        assert!(s.list().unwrap().is_empty());
        // No staging, old or temporary files left.
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 0);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn only_editor_documents_are_written() {
        let dir = temp();
        let s = EditorStore::at(&dir).unwrap();
        s.put_folder("demo", &folder(), false).unwrap();
        for path in [
            "tiles/0/0_0.webp",
            "build.json",
            "../x.json",
            "manifest.json",
        ] {
            assert!(s.write_file("demo", path, b"{}").is_err(), "{path}");
        }
        assert!(s.remove_file("demo", "map.json").is_err());
        // Not into a scenario that is not there.
        assert!(s.write_file("other", "map.json", b"{}").is_err());
        assert!(!dir.join("other").exists());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn ids_and_paths_never_leave_the_folder() {
        let dir = temp();
        let s = EditorStore::at(&dir).unwrap();
        for id in [
            "../x",
            "a/b",
            "",
            ".hidden",
            "Golan",
            "a.b",
            &"x".repeat(65),
        ] {
            assert!(s.put_folder(id, &folder(), true).is_err(), "{id}");
            assert!(s.read_folder(id).is_err(), "{id}");
            assert!(s.remove(id).is_err(), "{id}");
            assert!(s.write_file(id, "map.json", b"{}").is_err(), "{id}");
        }
        for path in [
            "../map.json",
            "/etc/passwd",
            "a//b",
            ".git/x",
            "tiles/../../x",
            "nul.json",
            "a\\b",
        ] {
            assert!(!safe_path(path), "{path}");
            let mut bad = folder();
            bad.push((path.to_owned(), b"x".to_vec()));
            assert!(s.put_folder("demo", &bad, true).is_err(), "{path}");
            assert!(s.read_file("demo", path).is_err(), "{path}");
        }
        assert!(
            safe_path("tiles/3/0_0.webp")
                && safe_path("LICENSE-DATA.md")
                && safe_path("locale/ru.json")
        );
        // A folder without the scenario's two files is refused.
        assert!(s.put_folder("demo", &folder()[2..], false).is_err());
        // The same path twice is refused.
        let mut twice = folder();
        twice.push(("map.json".into(), b"{}".to_vec()));
        assert!(s.put_folder("demo", &twice, false).is_err());
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 0);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn map_folder_needs_map_json_and_skips_hidden_files() {
        let dir = temp();
        assert!(read_map_folder(&dir).is_err());
        fs::write(dir.join("map.json"), b"{}").unwrap();
        fs::write(dir.join(".DS_Store"), b"x").unwrap();
        fs::create_dir_all(dir.join("tiles/0")).unwrap();
        fs::write(dir.join("tiles/0/0_0.webp"), b"w").unwrap();
        let files = read_map_folder(&dir).unwrap();
        let paths: Vec<_> = files.iter().map(|(p, _)| p.as_str()).collect();
        assert_eq!(paths, vec!["map.json", "tiles/0/0_0.webp"]);
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink("/etc", dir.join("link")).unwrap();
            assert!(read_map_folder(&dir).is_err());
        }
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn pack_round_trips_and_rejects_cut_input() {
        let files = folder();
        let packed = pack(&files);
        assert_eq!(unpack(&packed).unwrap(), files);
        assert!(unpack(&[]).unwrap().is_empty());
        assert!(unpack(&packed[..packed.len() - 1]).is_err());
        assert!(unpack(&[5, 0, 0, 0, b'a']).is_err());
        // The client's layout: u32 LE length, path, u32 LE length, bytes.
        assert_eq!(
            pack(&[("a".into(), vec![7])]),
            vec![1, 0, 0, 0, b'a', 1, 0, 0, 0, 7]
        );
    }
}
