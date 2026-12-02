//! UTC timestamps for exports and the inspector. UTC on purpose: an export
//! goes to other people, and the core has no time zone database.

use std::time::{SystemTime, UNIX_EPOCH};

/// `2026-11-18 03:02:37.233 UTC`.
pub fn utc_millis(at: SystemTime) -> String {
    let (secs, millis) = match at.duration_since(UNIX_EPOCH) {
        Ok(since) => (since.as_secs() as i64, since.subsec_millis()),
        Err(before) => {
            let before = before.duration();
            let (mut secs, millis) = (-(before.as_secs() as i64), before.subsec_millis());
            if millis > 0 {
                secs -= 1;
            }
            (secs, (1000 - millis) % 1000)
        }
    };
    format!("{}.{millis:03} UTC", date_time(secs))
}

/// `2026-11-18 03:02:37 UTC`.
pub fn utc_seconds(secs: i64) -> String {
    format!("{} UTC", date_time(secs))
}

fn date_time(secs: i64) -> String {
    let (days, rest) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    let (year, month, day) = civil(days);
    format!(
        "{year:04}-{month:02}-{day:02} {:02}:{:02}:{:02}",
        rest / 3600,
        rest % 3600 / 60,
        rest % 60
    )
}

/// Days since 1970-01-01 to (year, month, day): Howard Hinnant's
/// `civil_from_days`, exact for the whole proleptic Gregorian calendar.
fn civil(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = (if mp < 10 { mp + 3 } else { mp - 9 }) as u32;
    let year = yoe + era * 400 + i64::from(month <= 2);
    (year, month, day)
}
