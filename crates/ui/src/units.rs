//! Durations as people read and type them: "30 s", "500 ms", "2 min".
//! Files keep milliseconds; only the text in the interface changes.

use std::time::Duration;
use time::OffsetDateTime;

/// An elapsed time with millisecond precision: `12.345 s`, `1m 05.123 s`,
/// `1h 02m 05.123 s`.
pub fn elapsed_text(d: Duration) -> String {
    let total_ms = d.as_millis();
    let ms = total_ms % 1000;
    let secs = (total_ms / 1000) % 60;
    let mins = (total_ms / 60_000) % 60;
    let hours = total_ms / 3_600_000;
    if hours > 0 {
        format!("{hours}h {mins:02}m {secs:02}.{ms:03} s")
    } else if mins > 0 {
        format!("{mins}m {secs:02}.{ms:03} s")
    } else {
        format!("{secs}.{ms:03} s")
    }
}

/// The age of an RFC 3339 timestamp for a history row: `just now`, `3 min`,
/// `2 h`. `None` at 24 hours or more, and when the timestamp does not parse.
pub fn relative_time(ts: &str, now: OffsetDateTime) -> Option<String> {
    let t = OffsetDateTime::parse(ts, &time::format_description::well_known::Rfc3339).ok()?;
    let secs = (now - t).whole_seconds();
    if secs >= 86_400 {
        return None;
    }
    let secs = secs.max(0);
    Some(if secs < 60 {
        "just now".to_string()
    } else if secs < 3600 {
        format!("{} min", secs / 60)
    } else {
        format!("{} h", secs / 3600)
    })
}

/// A duration in milliseconds as the largest whole unit: `30000` reads
/// "30 s", `120000` reads "2 min", `1500` reads "1500 ms".
pub fn format_ms(ms: u64) -> String {
    if ms >= 60_000 && ms.is_multiple_of(60_000) {
        format!("{} min", ms / 60_000)
    } else if ms >= 1000 && ms.is_multiple_of(1000) {
        format!("{} s", ms / 1000)
    } else {
        format!("{ms} ms")
    }
}

/// A typed duration in milliseconds. A bare number is milliseconds; the
/// units `ms`, `s`, `m` and `min` are accepted, with or without a space.
/// `None` when the text is not a duration.
pub fn parse_ms(text: &str) -> Option<u64> {
    let t = text.trim().to_ascii_lowercase();
    let split = t.find(|c: char| !c.is_ascii_digit()).unwrap_or(t.len());
    let (num, unit) = t.split_at(split);
    let n: u64 = num.parse().ok()?;
    let factor = match unit.trim() {
        "" | "ms" => 1,
        "s" | "sec" => 1000,
        "m" | "min" => 60_000,
        _ => return None,
    };
    n.checked_mul(factor)
}

/// An optional duration as the text of a field: empty when it is not set.
pub fn ms_text(v: Option<u64>) -> String {
    v.map(format_ms).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_the_largest_whole_unit() {
        assert_eq!(format_ms(0), "0 ms");
        assert_eq!(format_ms(500), "500 ms");
        assert_eq!(format_ms(1500), "1500 ms");
        assert_eq!(format_ms(30_000), "30 s");
        assert_eq!(format_ms(90_000), "90 s");
        assert_eq!(format_ms(120_000), "2 min");
    }

    #[test]
    fn parses_numbers_and_units() {
        assert_eq!(parse_ms("5000"), Some(5000));
        assert_eq!(parse_ms(" 30s "), Some(30_000));
        assert_eq!(parse_ms("30 s"), Some(30_000));
        assert_eq!(parse_ms("500ms"), Some(500));
        assert_eq!(parse_ms("2 MIN"), Some(120_000));
        assert_eq!(parse_ms("1m"), Some(60_000));
        assert_eq!(parse_ms(""), None);
        assert_eq!(parse_ms("s"), None);
        assert_eq!(parse_ms("5 h"), None);
        assert_eq!(parse_ms("1.5s"), None);
        assert_eq!(parse_ms("99999999999999999999"), None);
    }

    #[test]
    fn relative_time_shows_the_age_under_a_day() {
        let now = time::macros::datetime!(2026-11-21 12:00:00 UTC);
        assert_eq!(
            relative_time("2026-11-21T11:59:55Z", now).as_deref(),
            Some("just now")
        );
        assert_eq!(
            relative_time("2026-11-21T11:59:01Z", now).as_deref(),
            Some("just now")
        );
        assert_eq!(
            relative_time("2026-11-21T11:59:00Z", now).as_deref(),
            Some("1 min")
        );
        assert_eq!(
            relative_time("2026-11-21T11:57:00Z", now).as_deref(),
            Some("3 min")
        );
        assert_eq!(
            relative_time("2026-11-21T11:00:00Z", now).as_deref(),
            Some("1 h")
        );
        assert_eq!(
            relative_time("2026-11-20T12:01:00Z", now).as_deref(),
            Some("23 h")
        );
        assert_eq!(relative_time("2026-11-20T12:00:00Z", now), None);
        assert_eq!(relative_time("not a time", now), None);
    }

    #[test]
    fn elapsed_text_shows_milliseconds_and_minutes() {
        assert_eq!(elapsed_text(Duration::from_millis(12_345)), "12.345 s");
        assert_eq!(elapsed_text(Duration::from_millis(59_999)), "59.999 s");
        assert_eq!(elapsed_text(Duration::from_millis(65_123)), "1m 05.123 s");
        assert_eq!(
            elapsed_text(Duration::from_millis(3_725_123)),
            "1h 02m 05.123 s"
        );
    }

    #[test]
    fn every_formatted_value_parses_back() {
        for ms in [0, 1, 999, 1000, 1500, 59_000, 60_000, 61_000, 3_600_000] {
            assert_eq!(parse_ms(&format_ms(ms)), Some(ms), "{ms}");
        }
    }
}
