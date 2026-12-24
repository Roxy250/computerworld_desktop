//! Task C implements both functions. Keep the signatures.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Info,
    Warn,
    Error,
}

const LOG_FILE_NAME: &str = "computerworld.log";
const OLD_LOG_FILE_NAME: &str = "computerworld.old.log";
const MAX_LOG_BYTES: u64 = 1_048_576;

static LOG_PATH: Mutex<Option<PathBuf>> = Mutex::new(None);

/// Call once at startup. Logging must never crash the app.
pub fn init(dir: &Path) {
    let _ = fs::create_dir_all(dir);

    let path = dir.join(LOG_FILE_NAME);
    if fs::metadata(&path).is_ok_and(|metadata| metadata.len() > MAX_LOG_BYTES) {
        let old_path = dir.join(OLD_LOG_FILE_NAME);
        let _ = fs::remove_file(&old_path);
        let _ = fs::rename(&path, &old_path);
    }

    if let Ok(mut guard) = LOG_PATH.lock() {
        *guard = Some(path);
    }
}

/// Never pass customer names, ID numbers or passwords.
pub fn log(level: Level, message: &str) {
    let Ok(guard) = LOG_PATH.lock() else {
        return;
    };
    let Some(path) = guard.as_ref() else {
        return;
    };
    let Some(timestamp) = utc_timestamp() else {
        return;
    };

    let level_text = match level {
        Level::Info => "INFO",
        Level::Warn => "WARN",
        Level::Error => "ERROR",
    };
    let message = single_line(message);
    let line = format!("{timestamp} {level_text} {message}\n");

    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
        let _ = file.write_all(line.as_bytes());
    }
}

fn single_line(message: &str) -> String {
    message
        .chars()
        .map(|character| match character {
            '\n' | '\r' => ' ',
            other => other,
        })
        .collect()
}

fn utc_timestamp() -> Option<String> {
    let now = SystemTime::now();
    let elapsed = now.duration_since(UNIX_EPOCH).ok()?;
    let seconds = elapsed.as_secs();
    let days = i64::try_from(seconds / 86_400).ok()?;
    let time = seconds % 86_400;
    let hour = time / 3_600;
    let minute = (time % 3_600) / 60;
    let second = time % 60;
    let (year, month, day) = civil_from_days(days);

    Some(format!(
        "{year:04}-{month:02}-{day:02} {hour:02}:{minute:02}:{second:02} UTC"
    ))
}

fn civil_from_days(days_since_epoch: i64) -> (i64, u32, u32) {
    let z = days_since_epoch + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let day_of_era = z - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_part = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_part + 2) / 5 + 1;
    let month = if month_part < 10 {
        month_part + 3
    } else {
        month_part - 9
    };
    let year = if month <= 2 { year + 1 } else { year };

    (year, month as u32, day as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    // One test, because the log path is shared by the whole process.
    #[test]
    fn writes_lines_and_rotates_a_large_file() {
        let dir = std::env::temp_dir().join(format!("cw-log-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        log(Level::Info, "before init is ignored");

        init(&dir);
        log(Level::Warn, "first\nsecond");
        log(Level::Error, "third");
        let text = fs::read_to_string(dir.join(LOG_FILE_NAME)).unwrap();
        assert_eq!(text.lines().count(), 2);
        assert!(text.contains("UTC WARN first second"));
        assert!(text.contains("UTC ERROR third"));

        let large = vec![b'x'; MAX_LOG_BYTES as usize + 1];
        fs::write(dir.join(LOG_FILE_NAME), large).unwrap();
        init(&dir);
        assert!(dir.join(OLD_LOG_FILE_NAME).exists());
        assert!(!dir.join(LOG_FILE_NAME).exists());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn converts_days_to_dates() {
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(civil_from_days(11_016), (2000, 2, 29));
    }
}
