//! ZIP reading and writing with the import's safety checks (designer
//! 2026-12-05): size limits, names, duplicates, no way out of the folder, no
//! links, no encryption.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{Cursor, Read, Write};

use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use crate::{Limits, PackageError, MANIFEST};

/// Names on Windows that are devices, not files (any extension).
const RESERVED: [&str; 22] = [
    "con", "prn", "aux", "nul", "com1", "com2", "com3", "com4", "com5", "com6", "com7", "com8",
    "com9", "lpt1", "lpt2", "lpt3", "lpt4", "lpt5", "lpt6", "lpt7", "lpt8", "lpt9",
];

/// A safe relative path: segments of `A–Z a–z 0–9 _ - .` joined by `/`, no
/// segment empty or starting with a dot (so no `..`, no hidden files), no
/// device names, at most `max_len` bytes.
pub fn check_name(path: &str, max_len: usize) -> Result<(), PackageError> {
    let bad = |why| {
        Err(PackageError::UnsafeName {
            path: path.to_owned(),
            why,
        })
    };
    if path.is_empty() {
        return bad("empty name");
    }
    if path.len() > max_len {
        return bad("the path is longer than the limit");
    }
    if path.starts_with('/') || path.starts_with('\\') {
        return bad("absolute path");
    }
    if path.contains('\\') {
        return bad("backslash in the path");
    }
    for seg in path.split('/') {
        if seg.is_empty() {
            return bad("empty path segment");
        }
        if seg == ".." || seg == "." {
            return bad("the path leaves the folder");
        }
        if seg.starts_with('.') {
            return bad("hidden file or folder");
        }
        if !seg
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'))
        {
            return bad("characters other than A–Z, a–z, 0–9, `_`, `-`, `.`");
        }
        let stem = seg.split('.').next().unwrap_or(seg).to_ascii_lowercase();
        if RESERVED.contains(&stem.as_str()) {
            return bad("a device name on Windows");
        }
    }
    Ok(())
}

fn zip_err(e: impl std::fmt::Display) -> PackageError {
    PackageError::Zip(e.to_string())
}

fn compressed(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    [".png", ".webp", ".jpg", ".jpeg"]
        .iter()
        .any(|ext| lower.ends_with(ext))
}

/// The archive: the manifest first, then the files in path order; fixed
/// time stamp (1980-01-01) and permissions, deflate except already
/// compressed pictures — the same input gives the same bytes.
pub fn write(manifest: &[u8], files: &BTreeMap<String, Vec<u8>>) -> Result<Vec<u8>, PackageError> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let base = SimpleFileOptions::DEFAULT.unix_permissions(0o644);
    let deflate = base.compression_method(CompressionMethod::Deflated);
    let store = base.compression_method(CompressionMethod::Stored);
    zip.start_file(MANIFEST, deflate).map_err(zip_err)?;
    zip.write_all(manifest).map_err(zip_err)?;
    for (path, bytes) in files {
        let options = if compressed(path) { store } else { deflate };
        zip.start_file(path.as_str(), options).map_err(zip_err)?;
        zip.write_all(bytes).map_err(zip_err)?;
    }
    Ok(zip.finish().map_err(zip_err)?.into_inner())
}

/// Every file of the archive by path, after the safety checks. Folder
/// entries (`name/`) are allowed and skipped.
pub fn read(archive: &[u8], limits: &Limits) -> Result<BTreeMap<String, Vec<u8>>, PackageError> {
    let size = archive.len() as u64;
    if size > limits.max_archive_bytes {
        return Err(PackageError::ArchiveTooLarge {
            size,
            limit: limits.max_archive_bytes,
        });
    }
    let mut zip = ZipArchive::new(Cursor::new(archive)).map_err(zip_err)?;
    if zip.len() > limits.max_files {
        return Err(PackageError::TooManyFiles {
            count: zip.len(),
            limit: limits.max_files,
        });
    }
    let mut out = BTreeMap::new();
    let mut seen = BTreeSet::new();
    let mut total: u64 = 0;
    for i in 0..zip.len() {
        let (name, declared) = {
            let raw = zip.by_index_raw(i).map_err(zip_err)?;
            let name = raw.name().map_err(zip_err)?.into_owned();
            if raw.is_symlink() {
                return Err(PackageError::Symlink { path: name });
            }
            if raw.encrypted() {
                return Err(PackageError::Encrypted { path: name });
            }
            if raw.is_dir() {
                let folder = name.trim_end_matches('/');
                check_name(folder, limits.max_path_len)?;
                continue;
            }
            (name, raw.size())
        };
        check_name(&name, limits.max_path_len)?;
        if !seen.insert(name.to_lowercase()) {
            return Err(PackageError::Duplicate { path: name });
        }
        if declared > limits.max_file_bytes {
            return Err(PackageError::FileTooLarge {
                path: name,
                size: declared,
                limit: limits.max_file_bytes,
            });
        }
        total = total.saturating_add(declared);
        if total > limits.max_total_bytes {
            return Err(PackageError::TotalTooLarge {
                limit: limits.max_total_bytes,
            });
        }
        let file = zip.by_index(i).map_err(zip_err)?;
        // Never trust the declared size: read at most one byte over it.
        let mut bytes = Vec::new();
        file.take(declared.saturating_add(1))
            .read_to_end(&mut bytes)
            .map_err(|e| PackageError::Zip(format!("`{name}`: {e}")))?;
        if bytes.len() as u64 != declared {
            return Err(PackageError::Zip(format!(
                "`{name}`: unpacks to {} bytes, the archive says {declared}",
                bytes.len()
            )));
        }
        out.insert(name, bytes);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn safe_names_pass_and_unsafe_ones_name_the_reason() {
        for ok in ["map.json", "tiles/0/0_0.webp", "LICENSE-DATA.md", "a.b.c"] {
            assert_eq!(check_name(ok, 160), Ok(()), "{ok}");
        }
        for bad in [
            "",
            "/etc/passwd",
            "../x.json",
            "tiles/../../x",
            "a//b",
            ".hidden",
            "tiles/.DS_Store",
            "a\\b",
            "карта.json",
            "a b.json",
            "C:x",
            "nul.json",
            "tiles/",
        ] {
            assert!(check_name(bad, 160).is_err(), "{bad:?}");
        }
        assert!(check_name(&"a".repeat(161), 160).is_err());
    }
}
