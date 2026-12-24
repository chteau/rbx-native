//! `DateTime`: a UTC instant in milliseconds. rbx-native has no time-zone
//! table, so local time is UTC.

use mlua::{
    Lua, MetaMethod, Result, Table, UserData, UserDataFields, UserDataMethods, UserDataRef,
};

#[derive(Debug, Clone, Copy, PartialEq)]
struct LuaDateTime {
    millis: i64,
}

const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

const WEEKDAYS: [&str; 7] = [
    "Sunday",
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
];

/// Days since 1970-01-01 to a proleptic Gregorian (year, month, day).
fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

/// The inverse of [`civil_from_days`].
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let yoe = year.rem_euclid(400);
    let mp = (month + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn days_in_month(year: i64, month: i64) -> i64 {
    match month {
        2 if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// Milliseconds since the epoch for a UTC date and time, `None` when a
/// field is out of range.
fn from_fields(fields: [i64; 7]) -> Option<i64> {
    let [year, month, day, hour, minute, second, millis] = fields;
    let valid = (1..=12).contains(&month)
        && (1..=days_in_month(year, month)).contains(&day)
        && (0..24).contains(&hour)
        && (0..60).contains(&minute)
        && (0..60).contains(&second)
        && (0..1000).contains(&millis);
    valid.then(|| {
        let seconds =
            days_from_civil(year, month, day) * 86_400 + hour * 3600 + minute * 60 + second;
        seconds * 1000 + millis
    })
}

/// `YYYY-MM-DDTHH:MM:SS`, an optional fraction, then `Z` or `±HH:MM`.
fn parse_iso(text: &str) -> Option<i64> {
    let number = |s: &str| -> Option<i64> {
        s.bytes()
            .all(|b| b.is_ascii_digit())
            .then(|| s.parse().ok())?
    };
    let (date, time) = text.split_once(['T', 't'])?;
    let mut date = date.splitn(3, '-');
    let year = number(date.next()?)?;
    let month = number(date.next()?)?;
    let day = number(date.next()?)?;
    let (clock, offset) = match time.find(['Z', 'z', '+', '-']) {
        Some(at) => time.split_at(at),
        None => (time, ""),
    };
    let (clock, fraction) = clock.split_once('.').unwrap_or((clock, ""));
    let mut clock = clock.splitn(3, ':');
    let hour = number(clock.next()?)?;
    let minute = number(clock.next()?)?;
    let second = number(clock.next()?)?;
    let millis = match fraction {
        "" => 0,
        digits => number(&format!("{digits:0<3}")[..3])?,
    };
    let offset = match offset {
        "" | "Z" | "z" => 0,
        signed => {
            let sign = if signed.starts_with('-') { -1 } else { 1 };
            let rest = signed[1..].replace(':', "");
            if rest.len() != 4 {
                return None;
            }
            sign * (number(&rest[..2])? * 60 + number(&rest[2..])?)
        }
    };
    from_fields([year, month, day, hour, minute, second, millis]).map(|ms| ms - offset * 60_000)
}

/// What a locale's `L`, `LL`, `LLL`, `LLLL` and `LT` stand for. Others read as
/// `en-us`, as Roblox formats an unknown locale.
fn long_format(locale: &str, token: &str) -> &'static str {
    match (locale.to_ascii_lowercase().as_str(), token) {
        ("fr-fr", "L") => "DD/MM/YYYY",
        ("fr-fr" | "de-de", "LT") => "HH:mm",
        ("de-de", "L") => "DD.MM.YYYY",
        (_, "L") => "MM/DD/YYYY",
        (_, "LL") => "MMMM D, YYYY",
        (_, "LLL") => "MMMM D, YYYY h:mm A",
        (_, "LLLL") => "dddd, MMMM D, YYYY h:mm A",
        _ => "h:mm A",
    }
}

impl LuaDateTime {
    /// Year, month, day, hour, minute, second, millisecond (UTC).
    fn parts(&self) -> [i64; 7] {
        let secs = self.millis.div_euclid(1000);
        let (year, month, day) = civil_from_days(secs.div_euclid(86_400));
        let rem = secs.rem_euclid(86_400);
        [
            year,
            month,
            day,
            rem / 3600,
            rem % 3600 / 60,
            rem % 60,
            self.millis.rem_euclid(1000),
        ]
    }

    /// `FormatUniversalTime`: the year, month, day (of the month, the year
    /// and the week), hour, minute, second and AM/PM tokens and the
    /// locale's `L`, `LL`, `LLL`, `LT`; anything else is copied, as Roblox
    /// does (`Do` is `D` then `o`).
    fn format(&self, pattern: &str, locale: &str) -> String {
        let [year, month, day, hour, minute, second, _] = self.parts();
        let days = self.millis.div_euclid(86_400_000);
        let year_day = days - days_from_civil(year, 1, 1) + 1;
        let weekday = WEEKDAYS[(days + 4).rem_euclid(7) as usize];
        let month_name = MONTHS[(month - 1) as usize];
        let twelve = if hour % 12 == 0 { 12 } else { hour % 12 };
        let tokens: [(&str, String); 20] = [
            ("YYYY", format!("{year:04}")),
            ("YY", format!("{:02}", year % 100)),
            ("MMMM", month_name.into()),
            ("MMM", month_name[..3].into()),
            ("MM", format!("{month:02}")),
            ("M", month.to_string()),
            ("DDDD", format!("{year_day:03}")),
            ("DDD", year_day.to_string()),
            ("DD", format!("{day:02}")),
            ("D", day.to_string()),
            ("dddd", weekday.into()),
            ("ddd", weekday[..3].into()),
            ("HH", format!("{hour:02}")),
            ("H", hour.to_string()),
            ("hh", format!("{twelve:02}")),
            ("h", twelve.to_string()),
            ("mm", format!("{minute:02}")),
            ("ss", format!("{second:02}")),
            ("A", if hour < 12 { "AM" } else { "PM" }.into()),
            ("a", if hour < 12 { "am" } else { "pm" }.into()),
        ];
        let mut out = String::new();
        let mut rest = pattern;
        'outer: while !rest.is_empty() {
            for long in ["LLLL", "LLL", "LL", "LT", "L"] {
                if let Some(after) = rest.strip_prefix(long) {
                    out.push_str(&self.format(long_format(locale, long), locale));
                    rest = after;
                    continue 'outer;
                }
            }
            for (token, value) in &tokens {
                if let Some(after) = rest.strip_prefix(token) {
                    out.push_str(value);
                    rest = after;
                    continue 'outer;
                }
            }
            let mut chars = rest.chars();
            out.extend(chars.next());
            rest = chars.as_str();
        }
        out
    }

    fn iso(&self) -> String {
        let [year, month, day, hour, minute, second, _] = self.parts();
        format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z")
    }
}

impl UserData for LuaDateTime {
    fn add_fields<F: UserDataFields<Self>>(fields: &mut F) {
        fields.add_meta_field(MetaMethod::Type, "DateTime");
        fields.add_field_method_get("UnixTimestamp", |_, this| Ok(this.millis.div_euclid(1000)));
        fields.add_field_method_get("UnixTimestampMillis", |_, this| Ok(this.millis));
    }

    fn add_methods<M: UserDataMethods<Self>>(methods: &mut M) {
        methods.add_method("ToIsoDate", |_, this, ()| Ok(this.iso()));
        for name in ["ToUniversalTime", "ToLocalTime"] {
            methods.add_method(name, |lua, this, ()| {
                let table = lua.create_table()?;
                let keys = [
                    "Year",
                    "Month",
                    "Day",
                    "Hour",
                    "Minute",
                    "Second",
                    "Millisecond",
                ];
                for (key, value) in keys.into_iter().zip(this.parts()) {
                    table.set(key, value)?;
                }
                Ok(table)
            });
        }
        for name in ["FormatUniversalTime", "FormatLocalTime"] {
            methods.add_method(
                name,
                |_, this, (pattern, locale): (String, Option<String>)| {
                    Ok(this.format(&pattern, locale.as_deref().unwrap_or("en-us")))
                },
            );
        }
        methods.add_meta_method(MetaMethod::Eq, |_, this, other: UserDataRef<Self>| {
            Ok(*this == *other)
        });
        methods.add_meta_method(MetaMethod::ToString, |_, this, ()| {
            Ok(this.millis.to_string())
        });
    }
}

pub(super) fn constructors(lua: &Lua) -> Result<Table> {
    let table = lua.create_table()?;
    table.set(
        "now",
        lua.create_function(|lua, ()| {
            let millis = (crate::tape::clock(lua, crate::tape::epoch) * 1000.0) as i64;
            Ok(LuaDateTime { millis })
        })?,
    )?;
    table.set(
        "fromUnixTimestamp",
        lua.create_function(|_, seconds: f64| {
            Ok(LuaDateTime {
                millis: (seconds.floor() as i64).saturating_mul(1000),
            })
        })?,
    )?;
    table.set(
        "fromUnixTimestampMillis",
        lua.create_function(|_, millis: f64| {
            Ok(LuaDateTime {
                millis: millis.floor() as i64,
            })
        })?,
    )?;
    // `nil` for a string that isn't a valid ISO 8601 date and time.
    table.set(
        "fromIsoDate",
        lua.create_function(|_, text: String| {
            Ok(parse_iso(&text).map(|millis| LuaDateTime { millis }))
        })?,
    )?;
    let from_fields = lua.create_function(
        |_, (year, rest): (i64, mlua::Variadic<Option<i64>>)| {
            // Month and day default to 1, the time fields to 0.
            let field = |i: usize, default| rest.get(i).copied().flatten().unwrap_or(default);
            let fields = [
                year,
                field(0, 1),
                field(1, 1),
                field(2, 0),
                field(3, 0),
                field(4, 0),
                field(5, 0),
            ];
            from_fields(fields)
                .map(|millis| LuaDateTime { millis })
                .ok_or_else(|| {
                    mlua::Error::runtime(
                        "Error interpreting year, month, day, hour, minute, second as a precise point in time. Fields out of range.",
                    )
                })
        },
    )?;
    table.set("fromUniversalTime", from_fields.clone())?;
    table.set("fromLocalTime", from_fields)?;
    Ok(table)
}
