//! How the app writes times, on this machine's clock.

use chrono::{DateTime, Datelike, Local, TimeZone};

/// "14:32" today, "3 Dec 14:32" on another day this year, and
/// "3 Dec 2025 14:32" before that. A time it can't read is shown as it is.
#[must_use]
pub fn stamp(at: &str) -> String {
    stamp_on(at, &Local::now())
}

fn stamp_on<Z: TimeZone>(at: &str, now: &DateTime<Z>) -> String
where
    Z::Offset: std::fmt::Display,
{
    let Ok(at) = DateTime::parse_from_rfc3339(at) else {
        return at.to_string();
    };
    let at = at.with_timezone(&now.timezone());
    let form = if at.date_naive() == now.date_naive() {
        "%H:%M"
    } else if at.year() == now.year() {
        "%-d %b %H:%M"
    } else {
        "%-d %b %Y %H:%M"
    };
    at.format(form).to_string()
}

/// The full date and time, to the second.
#[must_use]
pub fn full(at: &str) -> String {
    DateTime::parse_from_rfc3339(at).map_or_else(
        |_| at.to_string(),
        |t| {
            t.with_timezone(&Local)
                .format("%A %-d %B %Y, %H:%M:%S")
                .to_string()
        },
    )
}

/// How long it was from the earliest of these times to the latest.
#[must_use]
pub fn span<'a>(times: impl IntoIterator<Item = &'a str>) -> Option<String> {
    let times: Vec<_> = times
        .into_iter()
        .filter_map(|t| DateTime::parse_from_rfc3339(t).ok())
        .collect();
    let (first, last) = (times.iter().min()?, times.iter().max()?);
    Some(length((*last - *first).num_seconds()))
}

/// "under 1s", "45s", "2m 10s" or "1h 5m".
fn length(seconds: i64) -> String {
    let two = |big: i64, a: char, small: i64, b: char| {
        if small == 0 {
            format!("{big}{a}")
        } else {
            format!("{big}{a} {small}{b}")
        }
    };
    match seconds {
        ..1 => "under 1s".to_string(),
        1..60 => format!("{seconds}s"),
        60..3600 => two(seconds / 60, 'm', seconds % 60, 's'),
        _ => two(seconds / 3600, 'h', seconds % 3600 / 60, 'm'),
    }
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn a_stamp_is_as_short_as_the_day_allows_in_local_time() {
        let now = DateTime::parse_from_rfc3339("2026-12-24T01:30:00+02:00").expect("a time");
        assert_eq!(stamp_on("2026-12-23T22:05:09Z", &now), "00:05");
        assert_eq!(stamp_on("2026-12-23T21:59:00.123Z", &now), "23 Dec 23:59");
        assert_eq!(stamp_on("2025-12-03T12:32:00Z", &now), "3 Dec 2025 14:32");
        assert_eq!(stamp_on("yesterday", &now), "yesterday");
    }

    #[test]
    fn a_span_runs_from_the_first_time_to_the_last() {
        let at = |s: &'static str| ["2026-12-24T10:00:00Z", s];
        assert_eq!(
            span(at("2026-12-24T10:00:00.4Z")).as_deref(),
            Some("under 1s")
        );
        assert_eq!(span(at("2026-12-24T10:00:45Z")).as_deref(), Some("45s"));
        assert_eq!(span(at("2026-12-24T10:02:00Z")).as_deref(), Some("2m"));
        assert_eq!(span(at("2026-12-24T10:02:10Z")).as_deref(), Some("2m 10s"));
        assert_eq!(span(at("2026-12-24T11:05:10Z")).as_deref(), Some("1h 5m"));
        assert_eq!(span(["never"]), None);
    }
}
