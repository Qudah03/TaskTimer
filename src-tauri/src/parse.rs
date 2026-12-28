//! Reading the ways people write durations, dates and times of day.

use calamine::{Data, DataType};
use chrono::{NaiveDate, NaiveTime, Timelike};

#[derive(Clone, Copy, PartialEq, Debug, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DateOrder {
    Dmy,
    Mdy,
}

pub fn cell_text(c: &Data) -> String {
    match c {
        Data::Empty => String::new(),
        Data::DateTime(d) => {
            let v = d.as_f64();
            if d.is_duration() || v < 1.0 {
                return hms((v * 86_400.0).round() as i64);
            }
            match d.as_datetime() {
                Some(t) if t.time() == NaiveTime::MIN => t.format("%Y-%m-%d").to_string(),
                Some(t) => t.format("%Y-%m-%d %H:%M").to_string(),
                None => v.to_string(),
            }
        }
        other => other.as_string().unwrap_or_else(|| other.to_string()).trim().to_string(),
    }
}

pub fn hms(s: i64) -> String {
    format!("{:02}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
}

/// "1:30", "1:30:15", "1.5", "1,5", "1h 30m", "90 min". Plain numbers are hours.
pub fn duration(text: &str) -> Option<i64> {
    let t = text.trim().to_lowercase().replace(',', ".");
    if t.is_empty() {
        return None;
    }
    if t.contains(':') {
        let parts: Vec<&str> = t.split(':').collect();
        let whole = |s: &str| if s.bytes().all(|b| b.is_ascii_digit()) { s.parse::<i64>().ok() } else { None };
        let (h, m, s) = match parts[..] {
            [h, m] => (whole(h)?, whole(m)?, 0),
            [h, m, s] => (whole(h)?, whole(m)?, whole(s)?),
            _ => return None,
        };
        return (m < 60 && s < 60 && h < 10_000).then_some(h * 3600 + m * 60 + s);
    }
    let mut total = 0.0;
    let mut number = String::new();
    let mut unit = String::new();
    let mut any_unit = false;
    let mut flush = |number: &mut String, unit: &mut String| -> Option<()> {
        let n: f64 = number.parse().ok()?;
        total += n * match unit.as_str() {
            "" | "h" | "hr" | "hrs" | "hour" | "hours" | "std" | "stunden" | "stunde" => 3600.0,
            "m" | "min" | "mins" | "minute" | "minutes" | "minuten" => 60.0,
            "s" | "sec" | "secs" | "second" | "seconds" | "sek" => 1.0,
            _ => return None,
        };
        number.clear();
        unit.clear();
        Some(())
    };
    for c in t.chars() {
        if c.is_ascii_digit() || c == '.' {
            if !unit.is_empty() {
                flush(&mut number, &mut unit)?;
            }
            number.push(c);
        } else if c.is_alphabetic() {
            any_unit = true;
            unit.push(c);
        } else if !c.is_whitespace() {
            return None;
        }
    }
    if unit.is_empty() && any_unit {
        return None; // "1h 30": the 30 has no unit
    }
    flush(&mut number, &mut unit)?;
    (total < 36_000_000.0).then_some(total.round() as i64)
}

pub fn cell_duration(c: &Data) -> Option<i64> {
    match c {
        Data::DateTime(d) => {
            let v = d.as_f64();
            (0.0..400.0).contains(&v).then(|| (v * 86_400.0).round() as i64)
        }
        Data::Float(f) => (*f >= 0.0 && *f < 10_000.0).then(|| (f * 3600.0).round() as i64),
        Data::Int(i) => (0..10_000).contains(i).then_some(i * 3600),
        other => duration(&cell_text(other)),
    }
}

pub fn date(text: &str, order: DateOrder) -> Option<NaiveDate> {
    // Drop a time of day written after the date.
    let t = text.trim().split([' ', 'T']).next()?;
    let sep = ['-', '/', '.'].into_iter().find(|s| t.contains(*s))?;
    let parts: Vec<&str> = t.trim_end_matches('.').split(sep).collect();
    let [a, b, c] = parts[..] else { return None };
    let n = |s: &str| s.parse::<u32>().ok();
    let (y, m, d) = if a.len() == 4 {
        (a, n(b)?, n(c)?)
    } else if sep == '.' || order == DateOrder::Dmy {
        (c, n(b)?, n(a)?)
    } else {
        (c, n(a)?, n(b)?)
    };
    let year = match y.len() {
        4 => y.parse().ok()?,
        2 => 2000 + y.parse::<i32>().ok()?,
        _ => return None,
    };
    NaiveDate::from_ymd_opt(year, m, d)
}

pub fn cell_date(c: &Data, order: DateOrder) -> Option<NaiveDate> {
    let serial = |v: f64| {
        // A date that lost its cell format. 1954 to 2119.
        (20_000.0..80_000.0)
            .contains(&v)
            .then(|| NaiveDate::from_ymd_opt(1899, 12, 30).unwrap() + chrono::Duration::days(v as i64))
    };
    match c {
        Data::DateTime(d) if !d.is_duration() && d.as_f64() >= 1.0 => d.as_datetime().map(|t| t.date()),
        Data::DateTime(_) => None,
        Data::Float(f) => serial(*f),
        Data::Int(i) => serial(*i as f64),
        other => date(&cell_text(other), order),
    }
}

/// Seconds after midnight.
pub fn time_of_day(text: &str) -> Option<i64> {
    let t = text.trim().to_uppercase();
    // Exports sometimes carry the date too: "2026-12-28 09:24".
    let t = match t.split_once([' ', 'T']) {
        Some((d, rest)) if d.contains(['-', '/', '.']) => rest.to_string(),
        _ => t,
    };
    let t = t.trim_end_matches("UHR").trim();
    ["%H:%M:%S", "%H:%M", "%I:%M:%S %p", "%I:%M %p", "%I:%M%p"]
        .iter()
        .find_map(|f| NaiveTime::parse_from_str(t, f).ok())
        .map(|t| t.num_seconds_from_midnight() as i64)
}

pub fn cell_time_of_day(c: &Data) -> Option<i64> {
    match c {
        Data::DateTime(d) => Some((d.as_f64().fract() * 86_400.0).round() as i64 % 86_400),
        Data::Float(f) if (0.0..1.0).contains(f) => Some((f * 86_400.0).round() as i64 % 86_400),
        other => time_of_day(&cell_text(other)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn durations() {
        for (t, want) in [
            ("1:30", Some(5400)),
            ("01:30:15", Some(5415)),
            ("25:00", Some(90_000)),
            ("1.5", Some(5400)),
            ("1,5", Some(5400)),
            ("8", Some(28_800)),
            ("1h 30m", Some(5400)),
            ("1h30min", Some(5400)),
            ("90 min", Some(5400)),
            ("2 Std", Some(7200)),
            ("0", Some(0)),
            ("", None),
            ("1:75", None),
            ("-1", None),
            ("1h 30", None),
            ("abc", None),
            ("1:+5", None),
            ("1.2.3", None),
        ] {
            assert_eq!(duration(t), want, "{t:?}");
        }
    }

    #[test]
    fn dates() {
        let d = NaiveDate::from_ymd_opt(2026, 12, 3);
        for t in ["2026-12-03", "2026-12-03T08:00", "2026/12/03", "3.12.2026", "03.12.26", "03/12/2026", "3/12/2026 09:00"] {
            assert_eq!(date(t, DateOrder::Dmy), d, "{t}");
        }
        assert_eq!(date("12/03/2026", DateOrder::Mdy), d);
        assert_eq!(date("03.12.2026", DateOrder::Mdy), d);
        for t in ["", "Total", "31/02/2026", "12/2026", "13/13/2026"] {
            assert_eq!(date(t, DateOrder::Dmy), None, "{t}");
        }
        assert_eq!(cell_date(&Data::Float(46359.0), DateOrder::Dmy), d);
    }

    #[test]
    fn times() {
        assert_eq!(time_of_day("09:24"), Some(33_840));
        assert_eq!(time_of_day("9:24 pm"), Some(77_040));
        assert_eq!(time_of_day("2026-12-28 09:24"), Some(33_840));
        assert_eq!(time_of_day("9:24 Uhr"), Some(33_840));
        assert_eq!(time_of_day("25:00"), None);
    }
}
