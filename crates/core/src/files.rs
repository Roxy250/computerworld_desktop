//! Writing results without ever touching the customer's original files.

use std::cmp::Ordering;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

use crate::{AppError, Result};

/// `folder/name`, or `name (2)` and so on if that is taken.
pub fn free_path(folder: &Path, name: &str) -> PathBuf {
    let (stem, ext) = match name.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() => (stem, format!(".{ext}")),
        _ => (name, String::new()),
    };
    let mut path = folder.join(name);
    let mut number = 2;
    while path.exists() {
        path = folder.join(format!("{stem} ({number}){ext}"));
        number += 1;
    }
    path
}

/// Writes a new file in `folder`, never replacing one.
pub fn write_new(folder: &Path, name: &str, data: &[u8]) -> Result<PathBuf> {
    let path = free_path(folder, name);
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)?;
    file.write_all(data)?;
    Ok(path)
}

/// Stops a result from being saved over one of the files it was made from.
pub fn check_not_original(to: &Path, originals: &[PathBuf]) -> Result<()> {
    let Ok(to) = fs::canonicalize(to) else {
        return Ok(()); // Does not exist yet.
    };
    if originals
        .iter()
        .any(|p| fs::canonicalize(p).is_ok_and(|p| p == to))
    {
        return Err(AppError::InvalidInput(
            "That is the original file. Choose another name.".to_owned(),
        ));
    }
    Ok(())
}

/// The file name without folder or extension.
pub fn stem(path: &Path) -> String {
    path.file_stem()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "file".to_owned())
}

pub fn name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Lower-case extension without the dot.
pub fn extension(path: &Path) -> String {
    path.extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default()
}

/// Name order as people expect it: "page 2" comes before "page 10".
pub fn natural_order(a: &str, b: &str) -> Ordering {
    let (mut a, mut b) = (a.chars().peekable(), b.chars().peekable());
    loop {
        match (a.peek().copied(), b.peek().copied()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(x), Some(y)) if x.is_ascii_digit() && y.is_ascii_digit() => {
                let number = |chars: &mut std::iter::Peekable<std::str::Chars<'_>>| {
                    let mut digits = String::new();
                    while let Some(c) = chars.next_if(char::is_ascii_digit) {
                        digits.push(c);
                    }
                    digits.trim_start_matches('0').to_owned()
                };
                let (x, y) = (number(&mut a), number(&mut b));
                let order = x.len().cmp(&y.len()).then_with(|| x.cmp(&y));
                if order != Ordering::Equal {
                    return order;
                }
            }
            (Some(x), Some(y)) => {
                let order = x.to_lowercase().cmp(y.to_lowercase());
                if order != Ordering::Equal {
                    return order;
                }
                a.next();
                b.next();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_sort_by_value() {
        let mut names = ["p10.png", "P2.png", "p1.png", "a.png"];
        names.sort_by(|a, b| natural_order(a, b));
        assert_eq!(names, ["a.png", "p1.png", "P2.png", "p10.png"]);
    }

    #[test]
    fn never_replaces_and_protects_originals() {
        let dir = std::env::temp_dir().join(format!("cw-files-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let first = write_new(&dir, "a.jpg", b"1").unwrap();
        let second = write_new(&dir, "a.jpg", b"2").unwrap();
        assert_eq!(second, dir.join("a (2).jpg"));
        assert_eq!(fs::read(&first).unwrap(), b"1");
        assert!(check_not_original(&first, std::slice::from_ref(&first)).is_err());
        assert!(check_not_original(&dir.join("new.jpg"), &[first]).is_ok());
        fs::remove_dir_all(dir).unwrap();
    }
}
