//! When a session was last active, and when to grey it out.

use std::time::{SystemTime, UNIX_EPOCH};

use acmd_wire::Session;

/// Greys a session out after a day, unless the setting says otherwise.
#[must_use]
pub const fn default_inactive_hours() -> u32 {
    24
}

/// Seconds since 1970 of an RFC 3339 time such as `2026-12-24T09:30:00.5+02:00`.
#[must_use]
pub fn unix_seconds(time: &str) -> Option<i64> {
    let number = |from: usize, to: usize| time.get(from..to)?.parse::<i64>().ok();
    let (year, month, day) = (number(0, 4)?, number(5, 7)?, number(8, 10)?);
    let (hour, minute, second) = (number(11, 13)?, number(14, 16)?, number(17, 19)?);
    if !(1..=12).contains(&month) {
        return None;
    }
    // Days since 1970, counting years from March so that a leap day comes last.
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let year_of_era = y.rem_euclid(400);
    let day_of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    let days = era * 146_097 + day_of_era - 719_468;

    let zone = time[19..].trim_start_matches(|c: char| c == '.' || c.is_ascii_digit());
    let offset = match zone.as_bytes().first()? {
        b'Z' | b'z' => 0,
        sign @ (b'+' | b'-') => {
            let hours: i64 = zone.get(1..3)?.parse().ok()?;
            let minutes: i64 = zone.get(4..6)?.parse().ok()?;
            let ahead = hours * 3600 + minutes * 60;
            if *sign == b'+' { ahead } else { -ahead }
        }
        _ => return None,
    };
    Some(days * 86_400 + hour * 3600 + minute * 60 + second - offset)
}

/// Now, in seconds since 1970.
#[must_use]
pub fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
}

/// When a session was last active: its last event, else when it was made.
#[must_use]
pub fn last_active(s: &Session) -> Option<i64> {
    [&s.last_event_at, &s.created_at]
        .into_iter()
        .flatten()
        .find_map(|t| unix_seconds(t))
}

/// How long a session has been inactive, in seconds, if that's `hours` or more.
/// 0 hours is never. One that's working or needs you is never inactive.
#[must_use]
pub fn inactive_for(s: &Session, now: i64, hours: u32) -> Option<i64> {
    if hours == 0 || matches!(s.status.as_str(), "busy" | "waiting" | "error" | "starting") {
        return None;
    }
    let idle = now - last_active(s)?;
    (idle >= i64::from(hours) * 3600).then_some(idle)
}

/// A length of time in its largest unit: `3 days`, `5 hours`.
#[must_use]
pub fn in_words(seconds: i64) -> String {
    let (n, unit) = match seconds {
        ..3600 => (seconds / 60, "minute"),
        3600..86_400 => (seconds / 3600, "hour"),
        _ => (seconds / 86_400, "day"),
    };
    format!("{n} {unit}{}", if n == 1 { "" } else { "s" })
}

/// A length of time as short as it can be: `now`, `5m`, `3h`, `2d`.
#[must_use]
pub fn in_short(seconds: i64) -> String {
    match seconds {
        ..60 => "now".to_string(),
        60..3600 => format!("{}m", seconds / 60),
        3600..86_400 => format!("{}h", seconds / 3600),
        _ => format!("{}d", seconds / 86_400),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_daemons_times() {
        for (text, want) in [
            ("1970-01-01T00:00:00Z", Some(0)),
            ("2000-02-29T12:00:00Z", Some(951_825_600)),
            ("2026-12-24T07:58:16.8043518Z", Some(1_798_099_096)),
            ("2026-12-24T09:58:16+02:00", Some(1_798_099_096)),
            ("2026-12-24T02:28:16.5-05:30", Some(1_798_099_096)),
            ("", None),
            ("yesterday", None),
            ("2026-12-24T07:58:16", None),
        ] {
            assert_eq!(unix_seconds(text), want, "{text}");
        }
    }

    #[test]
    fn a_session_goes_inactive_after_the_time_set() {
        let mut s = Session {
            status: "done".to_string(),
            created_at: Some("2026-12-01T00:00:00Z".to_string()),
            last_event_at: Some("2026-12-24T00:00:00Z".to_string()),
            ..Session::default()
        };
        let at = |t: &str| unix_seconds(t).unwrap_or_default();
        assert_eq!(inactive_for(&s, at("2026-12-24T23:59:59Z"), 24), None);
        let idle = inactive_for(&s, at("2026-12-26T01:00:00Z"), 24);
        assert_eq!(idle.map(in_words).as_deref(), Some("2 days"));
        assert_eq!(inactive_for(&s, at("2027-12-26T01:00:00Z"), 0), None);
        for status in ["busy", "waiting", "error"] {
            s.status = status.to_string();
            assert_eq!(inactive_for(&s, at("2027-01-01T00:00:00Z"), 24), None);
        }
        s.status = "paused".to_string();
        s.last_event_at = None;
        assert!(inactive_for(&s, at("2026-12-02T00:00:00Z"), 24).is_some());
    }

    #[test]
    fn lengths_of_time_read_naturally() {
        assert_eq!(in_words(3600), "1 hour");
        assert_eq!(in_words(90), "1 minute");
        assert_eq!(in_words(86_400 * 9), "9 days");
    }

    #[test]
    fn a_short_time_has_one_letter() {
        let times = [5, 60, 7200, 180_000].map(in_short);
        assert_eq!(times, ["now", "1m", "2h", "2d"]);
    }
}
