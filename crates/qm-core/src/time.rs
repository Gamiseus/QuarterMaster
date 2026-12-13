#![cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::indexing_slicing
    )
)]
//! Wall-clock time as RFC 3339 text: now in UTC, now in local time with its offset, and
//! parsing that text (and the text jiff wrote before) back to a comparable instant.

use std::fmt;
use std::time::{SystemTime, UNIX_EPOCH};

/// An instant in UTC; its text is RFC 3339 with `Z`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Timestamp {
    secs: i64,
    nanos: u32,
}

/// An instant with the local UTC offset it had; its text is RFC 3339 with the offset.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LocalTime {
    at: Timestamp,
    offset_secs: i32,
}

impl Timestamp {
    pub fn now() -> Self {
        let d = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default();
        Self {
            secs: d.as_secs() as i64,
            nanos: d.subsec_nanos(),
        }
    }

    /// Milliseconds since 1970-01-01 UTC.
    pub fn as_millisecond(self) -> i64 {
        self.secs * 1000 + i64::from(self.nanos / 1_000_000)
    }

    /// Reads `YYYY-MM-DDTHH:MM:SS[.fraction](Z|+HH:MM|-HH:MM)`, with or without a trailing
    /// `[Area/City]` zone name (jiff's local-time text had one; the offset fixes the instant).
    pub fn parse(s: &str) -> Option<Self> {
        let s = match s.find('[') {
            Some(i) if s.ends_with(']') => s.get(..i)?,
            _ => s,
        };
        let num = |from: usize, to: usize| -> Option<i64> {
            s.get(from..to)
                .filter(|t| t.bytes().all(|c| c.is_ascii_digit()))?
                .parse()
                .ok()
        };
        let at = |i: usize| s.as_bytes().get(i).copied();
        if at(4) != Some(b'-')
            || at(7) != Some(b'-')
            || !matches!(at(10), Some(b'T' | b't' | b' '))
            || at(13) != Some(b':')
            || at(16) != Some(b':')
        {
            return None;
        }
        let (year, month, day) = (num(0, 4)?, num(5, 7)?, num(8, 10)?);
        let (hour, minute, second) = (num(11, 13)?, num(14, 16)?, num(17, 19)?);
        let days = days_from_civil(year, month, day);
        if civil_from_days(days) != (year, month, day) || hour > 23 || minute > 59 || second > 60 {
            return None;
        }
        let mut rest = s.get(19..)?;
        let mut nanos = 0u32;
        if let Some(frac) = rest.strip_prefix(['.', ',']) {
            let digits = frac.bytes().take_while(u8::is_ascii_digit).count();
            if digits == 0 || digits > 9 {
                return None;
            }
            nanos = frac.get(..digits)?.parse::<u32>().ok()? * 10u32.pow(9 - digits as u32);
            rest = frac.get(digits..)?;
        }
        let offset = match rest.as_bytes() {
            [b'Z' | b'z'] => 0,
            [sign @ (b'+' | b'-'), _, _, b':', _, _] => {
                let hm = |from: usize| -> Option<i64> {
                    rest.get(from..from + 2)
                        .filter(|t| t.bytes().all(|c| c.is_ascii_digit()))?
                        .parse()
                        .ok()
                };
                let secs = hm(1)? * 3600 + hm(4)? * 60;
                if *sign == b'-' {
                    -secs
                } else {
                    secs
                }
            }
            _ => return None,
        };
        // A leap second reads as the last second of its minute.
        let second = second.min(59);
        Some(Self {
            secs: days * 86_400 + hour * 3600 + minute * 60 + second - offset,
            nanos,
        })
    }
}

impl LocalTime {
    pub fn now() -> Self {
        let at = Timestamp::now();
        Self {
            at,
            offset_secs: local_offset_secs(at),
        }
    }

    /// The local time through a pattern of `%Y`, `%m`, `%d`, `%H`, `%M` and `%S`, all
    /// zero-padded; any other character is copied.
    pub fn strftime(&self, pattern: &str) -> String {
        let c = Civil::of(self.at.secs + i64::from(self.offset_secs));
        let mut out = String::new();
        let mut chars = pattern.chars();
        while let Some(ch) = chars.next() {
            if ch != '%' {
                out.push(ch);
                continue;
            }
            match chars.next() {
                Some('Y') => out.push_str(&format!("{:04}", c.year)),
                Some('m') => out.push_str(&format!("{:02}", c.month)),
                Some('d') => out.push_str(&format!("{:02}", c.day)),
                Some('H') => out.push_str(&format!("{:02}", c.hour)),
                Some('M') => out.push_str(&format!("{:02}", c.minute)),
                Some('S') => out.push_str(&format!("{:02}", c.second)),
                Some(other) => {
                    out.push('%');
                    out.push(other);
                }
                None => out.push('%'),
            }
        }
        out
    }
}

impl fmt::Display for Timestamp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write_civil(f, self.secs, self.nanos)?;
        f.write_str("Z")
    }
}

impl fmt::Display for LocalTime {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write_civil(f, self.at.secs + i64::from(self.offset_secs), self.at.nanos)?;
        let sign = if self.offset_secs < 0 { '-' } else { '+' };
        let mins = self.offset_secs.unsigned_abs() / 60;
        write!(f, "{sign}{:02}:{:02}", mins / 60, mins % 60)
    }
}

/// `YYYY-MM-DDTHH:MM:SS` and the fraction with its trailing zeros dropped, as jiff wrote it.
fn write_civil(f: &mut fmt::Formatter<'_>, secs: i64, nanos: u32) -> fmt::Result {
    let c = Civil::of(secs);
    write!(
        f,
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}",
        c.year, c.month, c.day, c.hour, c.minute, c.second
    )?;
    if nanos != 0 {
        let frac = format!("{nanos:09}");
        write!(f, ".{}", frac.trim_end_matches('0'))?;
    }
    Ok(())
}

struct Civil {
    year: i64,
    month: i64,
    day: i64,
    hour: i64,
    minute: i64,
    second: i64,
}

impl Civil {
    fn of(secs: i64) -> Self {
        let (year, month, day) = civil_from_days(secs.div_euclid(86_400));
        let s = secs.rem_euclid(86_400);
        Self {
            year,
            month,
            day,
            hour: s / 3600,
            minute: s / 60 % 60,
            second: s % 60,
        }
    }
}

/// Days since 1970-01-01 of a proleptic Gregorian date (Howard Hinnant's algorithm).
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (month + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

#[cfg(windows)]
fn local_offset_secs(at: Timestamp) -> i32 {
    #[repr(C)]
    #[derive(Default)]
    struct SystemTimeParts {
        year: u16,
        month: u16,
        day_of_week: u16,
        day: u16,
        hour: u16,
        minute: u16,
        second: u16,
        millis: u16,
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn SystemTimeToTzSpecificLocalTime(
            zone: *const std::ffi::c_void,
            utc: *const SystemTimeParts,
            local: *mut SystemTimeParts,
        ) -> i32;
    }
    let c = Civil::of(at.secs);
    let utc = SystemTimeParts {
        year: c.year as u16,
        month: c.month as u16,
        day: c.day as u16,
        hour: c.hour as u16,
        minute: c.minute as u16,
        second: c.second as u16,
        ..SystemTimeParts::default()
    };
    let mut local = SystemTimeParts::default();
    // SAFETY: both pointers are to live SYSTEMTIME-layout values; a null zone is the current one.
    if unsafe { SystemTimeToTzSpecificLocalTime(std::ptr::null(), &utc, &mut local) } == 0 {
        return 0;
    }
    let local_secs = days_from_civil(local.year.into(), local.month.into(), local.day.into())
        * 86_400
        + i64::from(local.hour) * 3600
        + i64::from(local.minute) * 60
        + i64::from(local.second);
    (local_secs - at.secs).try_into().unwrap_or(0)
}

#[cfg(not(windows))]
fn local_offset_secs(_at: Timestamp) -> i32 {
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_jiff_zoned_and_timestamp_text_to_the_same_instant() {
        let zoned = Timestamp::parse("2026-12-10T15:00:00.123456-05:00[America/New_York]");
        let utc = Timestamp::parse("2026-12-10T20:00:00.123456Z");
        assert!(zoned.is_some());
        assert_eq!(zoned, utc);
        assert_eq!(
            utc.map(|t| t.to_string()).as_deref(),
            Some("2026-12-10T20:00:00.123456Z")
        );
        assert_eq!(
            Timestamp::parse("2026-12-10T20:00:00+00:00[UTC]"),
            Timestamp::parse("2026-12-10T20:00:00Z")
        );
    }

    #[test]
    fn orders_instants_across_offsets() {
        let a = Timestamp::parse("2026-12-10T21:00:00+02:00").unwrap();
        let b = Timestamp::parse("2026-12-10T20:00:00Z").unwrap();
        assert!(a < b);
        assert_eq!(b.as_millisecond(), 1_796_932_800_000);
    }

    #[test]
    fn rejects_malformed_text() {
        for s in [
            "",
            "2026-12-10",
            "2026-12-10T20:00:00",
            "2026-02-30T20:00:00Z",
            "2026-12-10T24:00:00Z",
            "2026-12-10T20:00:00.Z",
            "2026-12-10T20:00:00+0500",
            "+026-12-10T20:00:00Z",
        ] {
            assert_eq!(Timestamp::parse(s), None, "{s}");
        }
    }

    #[test]
    fn local_text_round_trips_and_formats() {
        let now = LocalTime::now();
        assert_eq!(Timestamp::parse(&now.to_string()), Some(now.at));
        let t = LocalTime {
            at: Timestamp::parse("2026-01-02T03:04:05.5Z").unwrap(),
            offset_secs: -5 * 3600 - 30 * 60,
        };
        assert_eq!(t.to_string(), "2026-01-01T21:34:05.5-05:30");
        assert_eq!(t.strftime("%Y%m%d-%H%M%S"), "20260101-213405");
        assert_eq!(t.strftime("%Y.%m.%d-%H.%M.%S"), "2026.01.01-21.34.05");
    }
}
