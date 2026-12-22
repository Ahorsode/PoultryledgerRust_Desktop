//! Timestamps: UTC RFC 3339 text with milliseconds, e.g. `2026-12-14T09:30:00.000Z`.
//! Fixed width, so they sort correctly as text in SQLite.

use time::format_description::well_known::Rfc3339;
use time::macros::format_description;
use time::{Date, Duration, OffsetDateTime, UtcOffset};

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

/// The same moment `days` later (or earlier).
pub fn add_days(stamp: &str, days: i64) -> Option<String> {
    let t = OffsetDateTime::parse(stamp, &Rfc3339).ok()?;
    t.checked_add(Duration::days(days)).map(format)
}

/// Midnight UTC of the stamp's day (`setHours(0, 0, 0, 0)` on the web's server).
pub fn day_start(stamp: &str) -> String {
    format!("{}T00:00:00.000Z", day_key(stamp))
}

/// `toISOString().split('T')[0]`.
pub fn day_key(stamp: &str) -> &str {
    stamp.get(..10).unwrap_or(stamp)
}

/// The UTC days from `start`'s to `end`'s, oldest first.
pub fn days_between(start: &str, end: &str) -> Vec<String> {
    let fmt = format_description!("[year]-[month]-[day]");
    let (Ok(mut day), Ok(last)) = (
        Date::parse(day_key(start), &fmt),
        Date::parse(day_key(end), &fmt),
    ) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    while day <= last {
        out.extend(day.format(&fmt));
        match day.next_day() {
            Some(next) => day = next,
            None => break,
        }
    }
    out
}

/// The Monday of the stamp's UTC week, as `YYYY-MM-DD`.
pub fn week_key(stamp: &str) -> Option<String> {
    let fmt = format_description!("[year]-[month]-[day]");
    let day = Date::parse(day_key(stamp), &fmt).ok()?;
    let back = i64::from(day.weekday().number_days_from_monday());
    day.checked_sub(Duration::days(back))?.format(&fmt).ok()
}

/// Whole days from `from` to `to`, rounded down (`Math.floor(ms / day)`).
pub fn whole_days(from: &str, to: &str) -> i64 {
    match (epoch_millis(from), epoch_millis(to)) {
        (Some(a), Some(b)) => (b - a).div_euclid(86_400_000) as i64,
        _ => 0,
    }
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

    #[test]
    fn days_and_weeks_are_utc() {
        assert_eq!(
            add_days("2026-12-31T09:30:00.000Z", 1).unwrap(),
            "2027-01-01T09:30:00.000Z"
        );
        assert_eq!(
            day_start("2026-12-31T09:30:00.000Z"),
            "2026-12-31T00:00:00.000Z"
        );
        assert_eq!(
            days_between("2026-12-30T10:00:00.000Z", "2027-01-01T01:00:00.000Z"),
            ["2026-12-30", "2026-12-31", "2027-01-01"]
        );
        // A Tuesday, a Monday and a Sunday.
        assert_eq!(week_key("2026-12-22T00:00:00.000Z").unwrap(), "2026-12-21");
        assert_eq!(week_key("2026-12-21T23:59:59.999Z").unwrap(), "2026-12-21");
        assert_eq!(week_key("2026-12-27T12:00:00.000Z").unwrap(), "2026-12-21");
        assert_eq!(
            whole_days("2026-12-21T12:00:00.000Z", "2026-12-23T11:00:00.000Z"),
            1
        );
        assert_eq!(
            whole_days("2026-12-23T12:00:00.000Z", "2026-12-23T11:00:00.000Z"),
            -1
        );
    }
}
