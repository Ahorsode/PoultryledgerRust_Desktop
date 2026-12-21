//! Timestamps: UTC RFC 3339 text with milliseconds, e.g. `2026-12-14T09:30:00.000Z`.
//! Fixed width, so they sort correctly as text in SQLite.

use time::format_description::well_known::Rfc3339;
use time::macros::format_description;
use time::{Date, OffsetDateTime, UtcOffset};

/// Now, in the stored format.
pub fn now() -> String {
    format(OffsetDateTime::now_utc())
}

pub fn format(t: OffsetDateTime) -> String {
    let t = t.to_offset(UtcOffset::UTC);
    let fmt =
        format_description!("[year]-[month]-[day]T[hour]:[minute]:[second].[subsecond digits:3]Z");
    t.format(&fmt).expect("valid timestamp format")
}

/// Parses any RFC 3339 timestamp into the stored format.
pub fn normalize(s: &str) -> Option<String> {
    OffsetDateTime::parse(s, &Rfc3339).ok().map(format)
}

/// `new Date("YYYY-MM-DD")` in JavaScript is UTC midnight of that day.
pub fn date_input_to_timestamp(s: &str) -> Option<String> {
    let fmt = format_description!("[year]-[month]-[day]");
    let date = Date::parse(s.trim(), &fmt).ok()?;
    Some(format(date.midnight().assume_utc()))
}

/// Milliseconds since the Unix epoch (`new Date().getTime()`).
pub fn epoch_millis(stamp: &str) -> Option<i128> {
    OffsetDateTime::parse(stamp, &Rfc3339)
        .ok()
        .map(|t| t.unix_timestamp_nanos() / 1_000_000)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_fixed_width_utc() {
        assert_eq!(
            normalize("2026-12-14T10:30:00+01:00").unwrap(),
            "2026-12-14T09:30:00.000Z"
        );
        assert_eq!(
            normalize("2026-12-14T09:30:00.123456Z").unwrap(),
            "2026-12-14T09:30:00.123Z"
        );
        assert_eq!(now().len(), 24);
        assert!(normalize("yesterday").is_none());
    }

    #[test]
    fn date_inputs_are_utc_midnight() {
        assert_eq!(
            date_input_to_timestamp("2026-03-05").unwrap(),
            "2026-03-05T00:00:00.000Z"
        );
        assert!(date_input_to_timestamp("").is_none());
        assert!(date_input_to_timestamp("05/03/2026").is_none());
    }

    #[test]
    fn epoch_millis_matches_get_time() {
        assert_eq!(epoch_millis("1970-01-01T00:00:01.500Z"), Some(1500));
    }
}
