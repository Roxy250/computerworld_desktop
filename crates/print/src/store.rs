//! Printed sheets kept for a while so they can be reprinted. Only the finished
//! sheet is kept, never the customer's file.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

pub fn folder() -> PathBuf {
    cw_core::data_dir().join("prints")
}

/// Saves a copy named by date and time.
pub fn keep(folder: &Path, name: &str, data: &[u8]) -> io::Result<()> {
    fs::create_dir_all(folder)?;
    let stamp = chrono::Local::now().format("%d-%b_%H-%M-%S");
    fs::write(folder.join(format!("{stamp}_{name}")), data)
}

fn sheets(folder: &Path) -> Vec<(SystemTime, PathBuf)> {
    let Ok(entries) = fs::read_dir(folder) else {
        return Vec::new();
    };
    entries
        .filter_map(|entry| {
            let entry = entry.ok()?;
            let path = entry.path();
            if !file_name(&path).to_lowercase().ends_with(".pdf") {
                return None;
            }
            Some((entry.metadata().ok()?.modified().ok()?, path))
        })
        .collect()
}

/// Kept sheets, newest first.
pub fn list(folder: &Path) -> Vec<PathBuf> {
    let mut found = sheets(folder);
    found.sort_by(|a, b| b.cmp(a));
    found.into_iter().map(|(_, path)| path).collect()
}

/// Deletes sheets older than `days`; all of them when `days` is 0.
pub fn purge(folder: &Path, days: u16, now: SystemTime) {
    let limit = Duration::from_secs(u64::from(days) * 24 * 60 * 60);
    for (modified, path) in sheets(folder) {
        let old = now.duration_since(modified).is_ok_and(|age| age >= limit);
        if (days == 0 || old)
            && let Err(e) = fs::remove_file(path)
        {
            eprintln!("could not delete an old sheet: {e}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_sheets_are_deleted_and_recent_ones_stay() {
        let dir = std::env::temp_dir().join(format!("cw-store-{}", std::process::id()));
        keep(&dir, "a.pdf", b"x").unwrap();
        let now = SystemTime::now();
        purge(&dir, 1, now);
        assert_eq!(list(&dir).len(), 1);
        purge(&dir, 1, now + Duration::from_secs(2 * 24 * 60 * 60));
        assert!(list(&dir).is_empty());
        keep(&dir, "b.pdf", b"x").unwrap();
        purge(&dir, 0, now);
        assert!(list(&dir).is_empty());
        fs::remove_dir_all(dir).unwrap();
    }
}
