//! The update time as the user types and reads it: local wall-clock time,
//! `2026-10-30 18:00`, stored as Unix seconds.

use chrono::{DateTime, Datelike, Local, NaiveDateTime, TimeZone};

const FORMAT: &str = "%Y-%m-%d %H:%M";

/// `text` in `tz`, as Unix seconds, if it is a time after `now`.
pub(crate) fn parse_in<Tz: TimeZone>(text: &str, tz: &Tz, now: i64) -> Result<i64, String> {
    let naive = NaiveDateTime::parse_from_str(text.trim(), FORMAT)
        .map_err(|_| t!("updateplanning2-when-format").to_string())?;
    let at = tz
        .from_local_datetime(&naive)
        .earliest()
        .ok_or(t!("updateplanning2-when-skipped"))?
        .timestamp();
    if at <= now {
        return Err(t!("updateplanning2-when-passed").to_string());
    }
    Ok(at)
}

pub(crate) fn parse(text: &str, now: i64) -> Result<i64, String> {
    parse_in(text, &Local, now)
}

/// Tomorrow at 18:00 local, the field's first value.
pub(crate) fn default_text(now: i64) -> String {
    let today = DateTime::from_timestamp(now, 0)
        .unwrap_or_default()
        .with_timezone(&Local)
        .date_naive();
    let tomorrow = today.succ_opt().unwrap_or(today);
    format!("{} 18:00", tomorrow.format("%Y-%m-%d"))
}

/// "Thu 30 Oct, 18:00" in `tz`.
pub(crate) fn label_in<Tz: TimeZone>(at: i64, tz: &Tz) -> String
where
    Tz::Offset: std::fmt::Display,
{
    let local = DateTime::from_timestamp(at, 0)
        .unwrap_or_default()
        .with_timezone(tz);
    let weekday = WEEKDAYS[local.weekday().num_days_from_monday() as usize];
    let month = MONTHS[local.month0() as usize];
    t!(
        "core-date-short",
        weekday = crate::i18n::text(weekday),
        day = local.day(),
        month = crate::i18n::text(month),
        time = local.format("%H:%M"),
    )
}

/// Short day names, Monday first, as the UI language writes them.
const WEEKDAYS: [&str; 7] = [
    key!("core-weekday-mon"),
    key!("core-weekday-tue"),
    key!("core-weekday-wed"),
    key!("core-weekday-thu"),
    key!("core-weekday-fri"),
    key!("core-weekday-sat"),
    key!("core-weekday-sun"),
];

/// Short month names, January first.
const MONTHS: [&str; 12] = [
    key!("core-month-jan"),
    key!("core-month-feb"),
    key!("core-month-mar"),
    key!("core-month-apr"),
    key!("core-month-may"),
    key!("core-month-jun"),
    key!("core-month-jul"),
    key!("core-month-aug"),
    key!("core-month-sep"),
    key!("core-month-oct"),
    key!("core-month-nov"),
    key!("core-month-dec"),
];

pub(crate) fn label(at: i64) -> String {
    label_in(at, &Local)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::FixedOffset;

    #[test]
    fn local_text_round_trips_through_a_zone() {
        let paris = FixedOffset::east_opt(3600).unwrap();
        let at = parse_in("2026-10-30 18:00", &paris, 0).unwrap();
        assert_eq!(at, 1_793_379_600);
        assert_eq!(label_in(at, &paris), "Fri 30 Oct, 18:00");
    }

    #[test]
    fn past_and_malformed_times_are_refused() {
        let utc = FixedOffset::east_opt(0).unwrap();
        assert!(parse_in("2026-10-30 18:00", &utc, 1_900_000_000)
            .unwrap_err()
            .contains("passed"));
        assert!(parse_in("30/10 6pm", &utc, 0).unwrap_err().contains("YYYY"));
    }

    #[test]
    fn the_default_parses_as_a_future_time() {
        let now = chrono::Utc::now().timestamp();
        assert!(parse(&default_text(now), now).is_ok());
    }
}
