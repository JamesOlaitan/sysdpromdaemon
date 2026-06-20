use std::time::{SystemTime, UNIX_EPOCH};

/// Writes one structured logfmt line to stderr, always prefixed with a UTC
/// timestamp and level. Callers pass the remaining `key=value` fields.
pub fn event(level: &str, fields: &str) {
    eprintln!("ts={} level={} {}", timestamp(), level, fields);
}

/// Renders a state as the word a systemd user expects to read in a log.
pub fn state(active: bool) -> &'static str {
    if active {
        "active"
    } else {
        "inactive"
    }
}

/// Current time as an RFC 3339 UTC string with second precision, e.g.
/// `2026-06-19T12:34:56Z`. The standard library has no calendar support and we
/// don't pull in chrono, so the date math lives here.
pub fn timestamp() -> String {
    // A clock set before the epoch is the only realistic failure. we treat it as
    // the epoch rather than panic.
    let since_epoch = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    let secs = since_epoch.as_secs();

    let days = (secs / 86_400) as i64;
    let secs_of_day = secs % 86_400;
    let (year, month, day) = civil_from_days(days);
    let hour = secs_of_day / 3_600;
    let minute = (secs_of_day % 3_600) / 60;
    let second = secs_of_day % 60;

    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z")
}

/// Converts a count of days since 1970-01-01 into (year, month, day) using
/// Howard Hinnant's civil-date algorithm.
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let day_of_era = (z - era * 146_097) as u64; // [0, 146096]
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365; // [0, 399]
    let year = year_of_era as i64 + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100); // [0, 365]
    let month_zero = (5 * day_of_year + 2) / 153; // [0, 11], March-based
    let day = (day_of_year - (153 * month_zero + 2) / 5 + 1) as u32; // [1, 31]
    let month = if month_zero < 10 {
        month_zero + 3
    } else {
        month_zero - 9
    } as u32; // [1, 12]
    let year = if month <= 2 { year + 1 } else { year };

    (year, month, day)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn epoch_is_unix_zero() {
        assert_eq!(civil_from_days(0), (1970, 1, 1));
    }

    #[test]
    fn known_dates_convert() {
        // 2000-01-01 is 10957 days after the epoch.
        assert_eq!(civil_from_days(10_957), (2000, 1, 1));
        // 2026-06-19 is 20623 days after the epoch.
        assert_eq!(civil_from_days(20_623), (2026, 6, 19));
    }
}
