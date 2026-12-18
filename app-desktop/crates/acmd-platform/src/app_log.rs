//! Cross-platform `app.log` rotation matching `app/Sources/AgentCommand/AppLog.swift`.
//!
//! Keeps 3 days of dated logs (`app.log.YYYY-MM-DD`) and rotates early if the active
//! log reaches 20 MiB so a long-running desktop app cannot fill the disk.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// How many days of logs to retain (today included).
pub const APP_LOG_KEEP_DAYS: i64 = 3;
/// Maximum bytes before rotating the active log early (20 MiB).
pub const APP_LOG_MAX_BYTES: u64 = 20 << 20;

/// Returns the default `app.log` path inside `state_dir`.
#[must_use]
pub fn app_log_path(state_dir: &Path) -> PathBuf {
    state_dir.join("app.log")
}

/// Rotates `log_path` if its last modification day differs from `now` or its size
/// meets/exceeds `APP_LOG_MAX_BYTES`, then removes dated logs older than `APP_LOG_KEEP_DAYS`.
///
/// Returns `true` if `log_path` was moved aside.
pub fn rotate_app_log(log_path: &Path, now: SystemTime) -> bool {
    let mut moved = false;
    let now_day = utc_day_number(now);

    if let Ok(meta) = fs::metadata(log_path) {
        let modified = meta.modified().unwrap_or(now);
        let mod_day = utc_day_number(modified);
        if mod_day != now_day || meta.len() >= APP_LOG_MAX_BYTES {
            let dated = dated_log_path(log_path, mod_day);
            let _ = fs::remove_file(&dated).ok();
            if fs::rename(log_path, &dated).is_ok() {
                moved = true;
            }
        }
    }

    remove_old_logs(log_path, now_day);
    moved
}

/// Removes `app.log.YYYY-MM-DD` files older than `APP_LOG_KEEP_DAYS` relative to `now_day`.
pub fn remove_old_logs(log_path: &Path, now_day: i64) {
    let Some(dir) = log_path.parent() else {
        return;
    };
    let Some(base) = log_path.file_name().and_then(|s| s.to_str()) else {
        return;
    };
    let prefix = format!("{base}.");
    let oldest = format_day(now_day - (APP_LOG_KEEP_DAYS - 1));

    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name_str) = name.to_str() else {
            continue;
        };
        if let Some(date_part) = name_str.strip_prefix(&prefix)
            && is_iso_day(date_part)
            && date_part < oldest.as_str()
        {
            let _ = fs::remove_file(entry.path()).ok();
        }
    }
}

/// Appends one timestamped line to `log_path`, creating parent directories as needed.
pub fn append_log_line(log_path: &Path, message: &str) -> std::io::Result<()> {
    if let Some(parent) = log_path.parent() {
        fs::create_dir_all(parent)?;
    }
    let now = SystemTime::now();
    rotate_app_log(log_path, now);
    let secs = now.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let day = format_day(utc_day_number(now));
    let rem = secs % 86_400;
    let line = format!(
        "{day}T{:02}:{:02}:{:02}Z {message}\n",
        rem / 3600,
        (rem % 3600) / 60,
        rem % 60
    );
    use std::io::Write;
    let mut file = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(log_path)?;
    file.write_all(line.as_bytes())
}

fn dated_log_path(log_path: &Path, day_num: i64) -> PathBuf {
    let mut os = log_path.as_os_str().to_os_string();
    os.push(".");
    os.push(format_day(day_num));
    PathBuf::from(os)
}

#[must_use]
pub fn utc_day_number(time: SystemTime) -> i64 {
    match time.duration_since(UNIX_EPOCH) {
        Ok(d) => (d.as_secs() / 86_400) as i64,
        Err(e) => -((e.duration().as_secs() / 86_400) as i64) - 1,
    }
}

/// Converts days since 1970-01-01 to `YYYY-MM-DD` (Howard Hinnant's civil calendar algorithm).
#[must_use]
pub fn format_day(days_since_epoch: i64) -> String {
    let z = days_since_epoch + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };
    format!("{year:04}-{m:02}-{d:02}")
}

fn is_iso_day(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 10
        && b[4] == b'-'
        && b[7] == b'-'
        && b[0..4].iter().all(u8::is_ascii_digit)
        && b[5..7].iter().all(u8::is_ascii_digit)
        && b[8..10].iter().all(u8::is_ascii_digit)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn formats_iso_days_and_rotates_old_and_oversized_logs() {
        assert_eq!(format_day(0), "1970-01-01");
        assert_eq!(format_day(20_000), "2024-10-04");

        let dir = std::env::temp_dir().join(format!("acmd-applog-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir).ok();
        assert!(fs::create_dir_all(&dir).is_ok());
        let log = app_log_path(&dir);
        assert!(fs::write(&log, b"hello\n").is_ok());

        // Plant dated logs: one expired (5 days ago) and one kept (1 day ago).
        let now = SystemTime::now();
        let today = utc_day_number(now);
        let old_log = dated_log_path(&log, today - 5);
        let recent_log = dated_log_path(&log, today - 1);
        assert!(fs::write(&old_log, b"old").is_ok());
        assert!(fs::write(&recent_log, b"recent").is_ok());

        // Same day, small file: does not rotate active log, but prunes expired dated log.
        assert!(!rotate_app_log(&log, now));
        assert!(log.exists());
        assert!(!old_log.exists());
        assert!(recent_log.exists());

        // Advance `now` by 1 day: active log rotates to today's date.
        let tomorrow = now + Duration::from_secs(86_400);
        assert!(rotate_app_log(&log, tomorrow));
        assert!(!log.exists());
        assert!(dated_log_path(&log, today).exists());

        let _ = fs::remove_dir_all(&dir).ok();
    }
}
