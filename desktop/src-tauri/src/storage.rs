//! The client's key–value storage as files (client/src/desktop-storage.ts):
//! one file per key in `<app data>/storage/`, the file name is the key with
//! unsafe characters percent-encoded (no path can leave the folder).

use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use tauri::{AppHandle, Manager, State};

/// The folder of the storage files.
pub struct Store {
    dir: PathBuf,
}

impl Store {
    /// `<app data>/storage` (macOS: `~/Library/Application Support/<identifier>/storage`), created if missing.
    pub fn open(app: &AppHandle) -> Result<Self, Box<dyn std::error::Error>> {
        let dir = app.path().app_data_dir()?.join("storage");
        fs::create_dir_all(&dir)?;
        Ok(Self { dir })
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// Every key and its value.
    pub fn load(&self) -> io::Result<HashMap<String, String>> {
        let mut all = HashMap::new();
        for entry in fs::read_dir(&self.dir)? {
            let entry = entry?;
            let name = entry.file_name();
            let Some(key) = name.to_str().and_then(key_of) else {
                continue;
            };
            if entry.file_type()?.is_file() {
                all.insert(key, fs::read_to_string(entry.path())?);
            }
        }
        Ok(all)
    }

    /// Write the value through a temporary file and a rename (never half a save).
    pub fn set(&self, key: &str, value: &str) -> io::Result<()> {
        let name = file_name(key);
        let tmp = self.dir.join(format!(".{name}.tmp"));
        fs::write(&tmp, value)?;
        fs::rename(&tmp, self.dir.join(name))
    }

    pub fn remove(&self, key: &str) -> io::Result<()> {
        match fs::remove_file(self.dir.join(file_name(key))) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            other => other,
        }
    }

    /// The stored value of a key, if any.
    pub fn get(&self, key: &str) -> Option<String> {
        fs::read_to_string(self.dir.join(file_name(key))).ok()
    }
}

fn safe(b: u8, first: bool) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b == b'-' || (b == b'.' && !first)
}

/// The file name of a key: `A-Z a-z 0-9 _ -` and inner dots kept, every other byte as `%XX`.
pub fn file_name(key: &str) -> String {
    let mut out = String::with_capacity(key.len());
    for (i, b) in key.bytes().enumerate() {
        if safe(b, i == 0) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    if out.is_empty() {
        out.push('%');
    }
    out
}

/// The key of a file name made by [`file_name`]; None for anything else (temporary files, strays).
pub fn key_of(name: &str) -> Option<String> {
    if name == "%" {
        return Some(String::new());
    }
    let bytes = name.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'%' {
            let hex = name.get(i + 1..i + 3)?;
            let v = u8::from_str_radix(hex, 16).ok()?;
            if safe(v, out.is_empty()) || hex.to_ascii_uppercase() != hex {
                return None;
            }
            out.push(v);
            i += 3;
        } else if safe(b, i == 0) {
            out.push(b);
            i += 1;
        } else {
            return None;
        }
    }
    String::from_utf8(out).ok()
}

#[tauri::command]
pub fn storage_load(store: State<'_, Store>) -> Result<HashMap<String, String>, String> {
    store.load().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn storage_set(
    app: AppHandle,
    store: State<'_, Store>,
    key: String,
    value: String,
) -> Result<(), String> {
    store.set(&key, &value).map_err(|e| e.to_string())?;
    if key == crate::menu::SETTINGS_KEY {
        // The interface language may have changed: the menu follows it.
        crate::menu::install(&app).map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[tauri::command]
pub fn storage_remove(store: State<'_, Store>, key: String) -> Result<(), String> {
    store.remove(&key).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_names_round_trip_and_stay_in_the_folder() {
        for key in [
            "cl.settings",
            "cl.save.golan67",
            "cl.academy.save.academy_01",
            "../etc/passwd",
            ".hidden",
            "a/b\\c",
            "ключ",
            "",
            "%41",
        ] {
            let name = file_name(key);
            assert!(
                !name.contains('/') && !name.contains('\\') && !name.starts_with('.'),
                "{name}"
            );
            assert_eq!(key_of(&name).as_deref(), Some(key), "{key}");
        }
        assert_eq!(file_name("cl.save.golan67"), "cl.save.golan67");
        assert_eq!(key_of(".cl.settings.tmp"), None);
        assert_eq!(key_of("%41"), None, "a safe byte is never encoded");
    }
}
