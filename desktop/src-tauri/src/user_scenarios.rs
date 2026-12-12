//! User scenarios (designer 2026-12-07, stage 6): the packages the player
//! installs, as files in `<app data>/user-scenarios/` — `<id>.zip` (the
//! package, checked by the client in WASM before it is sent) and `<id>.json`
//! (the client's record for the menu). The id is the package id
//! (`a–z 0–9 _`, crates/package `check_id`), so no path leaves the folder.
//! The client side is client/src/user-scenarios.ts (`tauriStore`).

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use tauri::ipc::{InvokeBody, Request, Response};
use tauri::{AppHandle, Manager, State};

/// The error text the client reads as «no such scenario» (`NOT_INSTALLED`).
const NOT_INSTALLED: &str = "not installed";
/// The largest archive accepted (data/package.json `max_archive_bytes`).
const MAX_ARCHIVE: usize = 64 * 1024 * 1024;

pub struct UserScenarios {
    dir: PathBuf,
}

impl UserScenarios {
    /// `<app data>/user-scenarios`, created if missing.
    pub fn open(app: &AppHandle) -> Result<Self, Box<dyn std::error::Error>> {
        Ok(Self::at(
            &app.path().app_data_dir()?.join("user-scenarios"),
        )?)
    }

    /// The store in `dir`, created if missing.
    pub fn at(dir: &Path) -> io::Result<Self> {
        fs::create_dir_all(dir)?;
        Ok(Self {
            dir: dir.to_path_buf(),
        })
    }

    fn path(&self, id: &str, ext: &str) -> Result<PathBuf, String> {
        check_id(id)?;
        Ok(self.dir.join(format!("{id}.{ext}")))
    }

    /// The records of the scenarios that have both a record and an archive.
    pub fn list(&self) -> io::Result<Vec<String>> {
        let mut out = Vec::new();
        let mut names: Vec<_> = fs::read_dir(&self.dir)?
            .filter_map(|e| e.ok())
            .filter_map(|e| e.file_name().to_str().map(str::to_owned))
            .collect();
        names.sort();
        for name in names {
            let Some(id) = name.strip_suffix(".json") else {
                continue;
            };
            if check_id(id).is_err() || !self.dir.join(format!("{id}.zip")).is_file() {
                continue;
            }
            out.push(fs::read_to_string(self.dir.join(&name))?);
        }
        Ok(out)
    }

    pub fn archive(&self, id: &str) -> Result<Vec<u8>, String> {
        match fs::read(self.path(id, "zip")?) {
            Ok(b) => Ok(b),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Err(NOT_INSTALLED.to_owned()),
            Err(e) => Err(e.to_string()),
        }
    }

    pub fn put_archive(&self, id: &str, bytes: &[u8]) -> Result<(), String> {
        if bytes.len() > MAX_ARCHIVE {
            return Err(format!("the archive is larger than {MAX_ARCHIVE} bytes"));
        }
        write_atomic(&self.path(id, "zip")?, bytes).map_err(|e| e.to_string())
    }

    pub fn put_meta(&self, id: &str, meta: &str) -> Result<(), String> {
        write_atomic(&self.path(id, "json")?, meta.as_bytes()).map_err(|e| e.to_string())
    }

    /// The record first (the menu stops listing it), then the archive.
    pub fn remove(&self, id: &str) -> Result<(), String> {
        for ext in ["json", "zip"] {
            match fs::remove_file(self.path(id, ext)?) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e.to_string()),
                _ => {}
            }
        }
        Ok(())
    }
}

/// crates/package `check_id`: `a–z 0–9 _`, 1–64 bytes.
fn check_id(id: &str) -> Result<(), String> {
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

/// Through a hidden temporary file and a rename: never half a file.
fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("file");
    let tmp = path.with_file_name(format!(".{name}.tmp"));
    fs::write(&tmp, bytes)?;
    fs::rename(&tmp, path)
}

#[tauri::command]
pub fn user_scenarios_list(store: State<'_, UserScenarios>) -> Result<Vec<String>, String> {
    store.list().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn user_scenario_archive(
    store: State<'_, UserScenarios>,
    id: String,
) -> Result<Response, String> {
    store.archive(&id).map(Response::new)
}

/// The archive is the raw body, the id the header `x-scenario-id`.
#[tauri::command]
pub fn user_scenario_put_archive(
    store: State<'_, UserScenarios>,
    request: Request<'_>,
) -> Result<(), String> {
    let InvokeBody::Raw(bytes) = request.body() else {
        return Err("the archive must be sent as raw bytes".to_owned());
    };
    let id = request
        .headers()
        .get("x-scenario-id")
        .and_then(|v| v.to_str().ok())
        .ok_or("no x-scenario-id header")?;
    store.put_archive(id, bytes)
}

#[tauri::command]
pub fn user_scenario_put_meta(
    store: State<'_, UserScenarios>,
    id: String,
    meta: String,
) -> Result<(), String> {
    store.put_meta(&id, &meta)
}

#[tauri::command]
pub fn user_scenario_remove(store: State<'_, UserScenarios>, id: String) -> Result<(), String> {
    store.remove(&id)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp() -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "cl-user-scenarios-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn put_list_read_remove() {
        let dir = temp();
        let s = UserScenarios::at(&dir).unwrap();
        assert!(s.list().unwrap().is_empty());
        assert_eq!(s.archive("golan67").unwrap_err(), NOT_INSTALLED);
        s.put_archive("golan67", b"PK").unwrap();
        // No record yet: not listed.
        assert!(s.list().unwrap().is_empty());
        s.put_meta("golan67", "{\"id\":\"golan67\"}").unwrap();
        assert_eq!(s.list().unwrap(), vec!["{\"id\":\"golan67\"}".to_owned()]);
        assert_eq!(s.archive("golan67").unwrap(), b"PK");
        s.remove("golan67").unwrap();
        assert!(s.list().unwrap().is_empty());
        assert_eq!(s.archive("golan67").unwrap_err(), NOT_INSTALLED);
        s.remove("golan67").unwrap();
        // No temporary files left.
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 0);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn ids_never_leave_the_folder() {
        let dir = temp();
        let s = UserScenarios::at(&dir).unwrap();
        for id in [
            "../x",
            "a/b",
            "",
            ".hidden",
            "Golan",
            "a.b",
            &"x".repeat(65),
        ] {
            assert!(s.put_archive(id, b"PK").is_err(), "{id}");
            assert!(s.put_meta(id, "{}").is_err(), "{id}");
            assert!(s.archive(id).is_err(), "{id}");
            assert!(s.remove(id).is_err(), "{id}");
        }
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 0);
        fs::remove_dir_all(dir).unwrap();
    }
}
