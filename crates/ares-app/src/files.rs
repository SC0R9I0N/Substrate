//! Filesystem listing for the sidebar tree.

use std::time::{SystemTime, UNIX_EPOCH};

use serde::Serialize;

/// One entry returned by `list_directory`.
#[derive(Debug, Clone, Serialize)]
pub struct FileEntry {
    pub name: String,
    pub path: String,
    pub is_dir: bool,
    pub size: u64,
    /// Modified time as Unix seconds (0 if unavailable).
    pub modified: u64,
}

/// List the immediate children of `path`, directories first then files, each
/// group sorted case-insensitively by name.
pub fn list_directory(path: &str) -> anyhow::Result<Vec<FileEntry>> {
    let mut entries = Vec::new();
    for entry in std::fs::read_dir(path)? {
        let entry = match entry {
            Ok(e) => e,
            Err(_) => continue,
        };
        let metadata = match entry.metadata() {
            Ok(m) => m,
            Err(_) => continue,
        };
        let modified = metadata
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_secs())
            .unwrap_or(0);
        entries.push(FileEntry {
            name: entry.file_name().to_string_lossy().into_owned(),
            path: entry.path().to_string_lossy().into_owned(),
            is_dir: metadata.is_dir(),
            size: if metadata.is_dir() { 0 } else { metadata.len() },
            modified,
        });
    }

    entries.sort_by(|a, b| match (a.is_dir, b.is_dir) {
        (true, false) => std::cmp::Ordering::Less,
        (false, true) => std::cmp::Ordering::Greater,
        _ => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
    });
    Ok(entries)
}

/// Current time in Unix seconds (used as a fallback).
#[allow(dead_code)]
pub fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_current_dir_with_dirs_first() {
        // The crate root always has Cargo.toml and src/.
        let entries = list_directory(env!("CARGO_MANIFEST_DIR")).unwrap();
        assert!(!entries.is_empty());
        // Directories should sort before files.
        let first_file = entries.iter().position(|e| !e.is_dir);
        let last_dir = entries.iter().rposition(|e| e.is_dir);
        if let (Some(ff), Some(ld)) = (first_file, last_dir) {
            assert!(ld < ff, "dirs should precede files");
        }
    }

    #[test]
    fn missing_dir_errors() {
        assert!(list_directory("Z:/definitely/not/here/ares").is_err());
    }
}
