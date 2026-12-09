//! Wall-clock helpers on `std` only.

use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};
use std::time::{SystemTime, UNIX_EPOCH};

/// Nanoseconds since the Unix epoch; 0 for a clock set before it, which
/// every caller treats as "very old", never as an error.
pub fn now_nanos() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos())
}

pub fn now_ms() -> u64 {
    (now_nanos() / 1_000_000) as u64
}

pub fn now_secs() -> u64 {
    (now_nanos() / 1_000_000_000) as u64
}

/// A random 64-bit value that is not a security boundary (ids, file names).
pub fn random_u64() -> u64 {
    let mut hasher = RandomState::new().build_hasher();
    hasher.write_u128(now_nanos());
    hasher.write_u32(std::process::id());
    hasher.finish()
}

/// UTC time as `2026-11-23T09:58:07Z`.
pub fn iso_utc(unix_secs: u64) -> String {
    let days = (unix_secs / 86_400) as i64;
    let secs = unix_secs % 86_400;
    let (y, m, d) = civil_from_days(days);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        secs / 3600,
        secs % 3600 / 60,
        secs % 60
    )
}

/// Seconds east of UTC that the person's zone has at `unix_secs`, for what is
/// shown to a person (files, hooks and state stay in UTC). The zone is the
/// system's (DST included on Unix, the current offset on Windows), unless
/// `QUIPU_UTC_OFFSET` says otherwise: `+03:00`, `-0530`, `+3`. Tests see UTC.
pub fn local_offset(unix_secs: u64) -> i64 {
    if cfg!(test) {
        return 0;
    }
    if let Ok(text) = std::env::var("QUIPU_UTC_OFFSET")
        && let Some(secs) = parse_offset(&text)
    {
        return secs;
    }
    system_offset(unix_secs as i64)
}

/// `+03:00`, `-0530` or `+3` as seconds east of UTC.
pub fn parse_offset(text: &str) -> Option<i64> {
    let text = text.trim();
    let (sign, rest) = match text.as_bytes().first()? {
        b'+' => (1, &text[1..]),
        b'-' => (-1, &text[1..]),
        _ => (1, text),
    };
    let digits: String = rest.chars().filter(|c| *c != ':').collect();
    if digits.is_empty() || digits.len() > 4 || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let (hours, minutes) = if digits.len() <= 2 {
        (digits.parse::<i64>().ok()?, 0)
    } else {
        let (h, m) = digits.split_at(digits.len() - 2);
        (h.parse::<i64>().ok()?, m.parse::<i64>().ok()?)
    };
    (hours <= 14 && minutes < 60).then_some(sign * (hours * 3600 + minutes * 60))
}

#[cfg(unix)]
fn system_offset(at: i64) -> i64 {
    use core::ffi::c_char;
    /// `struct tm` as macOS and glibc lay it out on a 64-bit system.
    #[repr(C)]
    struct Tm {
        fields: [i32; 9],
        gmtoff: i64,
        zone: *const c_char,
    }
    unsafe extern "C" {
        fn localtime_r(time: *const i64, out: *mut Tm) -> *mut Tm;
    }
    let mut tm = std::mem::MaybeUninit::<Tm>::zeroed();
    // SAFETY: `tm` is writable and big enough; the result is read only when
    // the call says it filled it in.
    unsafe {
        if localtime_r(&at, tm.as_mut_ptr()).is_null() {
            0
        } else {
            tm.assume_init().gmtoff
        }
    }
}

#[cfg(windows)]
fn system_offset(_at: i64) -> i64 {
    #[repr(C)]
    struct SystemTime([u16; 8]);
    #[repr(C)]
    struct ZoneInfo {
        bias: i32,
        standard_name: [u16; 32],
        standard_date: SystemTime,
        standard_bias: i32,
        daylight_name: [u16; 32],
        daylight_date: SystemTime,
        daylight_bias: i32,
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetTimeZoneInformation(info: *mut ZoneInfo) -> u32;
    }
    let mut info = std::mem::MaybeUninit::<ZoneInfo>::zeroed();
    // SAFETY: `info` is writable and the size the call expects.
    unsafe {
        let id = GetTimeZoneInformation(info.as_mut_ptr());
        if id == 0xFFFF_FFFF {
            return 0;
        }
        let info = info.assume_init();
        let extra = if id == 2 {
            info.daylight_bias
        } else {
            info.standard_bias
        };
        -((info.bias + extra) as i64) * 60
    }
}

/// `2026-11-23T12:58:07+03:00`: the time as the person's clock shows it.
pub fn iso_local(unix_secs: u64) -> String {
    let off = local_offset(unix_secs);
    let shifted = (unix_secs as i64 + off).max(0) as u64;
    let utc = iso_utc(shifted);
    let (sign, abs) = if off < 0 { ('-', -off) } else { ('+', off) };
    format!(
        "{}{sign}{:02}:{:02}",
        &utc[..19],
        abs / 3600,
        abs % 3600 / 60
    )
}

/// The day, as the person's clock shows it: `2026-11-23`.
pub fn local_day(unix_secs: u64) -> String {
    iso_local(unix_secs)[..10].to_string()
}

/// Parses `2026-11-23T09:58:07Z` (fractional seconds allowed) into Unix
/// seconds. Only UTC, which is what agent transcripts use.
pub fn parse_iso_utc(text: &str) -> Option<u64> {
    let b = text.as_bytes();
    if b.len() < 20
        || b[4] != b'-'
        || b[7] != b'-'
        || b[10] != b'T'
        || b[13] != b':'
        || b[16] != b':'
        || !text.ends_with('Z')
    {
        return None;
    }
    let num = |from: usize, to: usize| text.get(from..to)?.parse::<i64>().ok();
    let (year, month, day) = (num(0, 4)?, num(5, 7)?, num(8, 10)?);
    let (hour, minute, second) = (num(11, 13)?, num(14, 16)?, num(17, 19)?);
    if !(1..=12).contains(&month)
        || !(1..=31).contains(&day)
        || hour > 23
        || minute > 59
        || second > 60
    {
        return None;
    }
    // Inverse of `civil_from_days`.
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let mp = (month + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    u64::try_from(days * 86_400 + hour * 3600 + minute * 60 + second).ok()
}

/// Days since 1970-01-01 to a proleptic Gregorian date (the standard
/// era-based conversion).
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

#[cfg(test)]
mod tests {
    use super::{iso_local, iso_utc, local_day, parse_iso_utc, parse_offset};

    #[test]
    fn parse_is_the_inverse_of_format() {
        for secs in [0, 951_782_400, 1_795_427_887, 4_102_444_799] {
            assert_eq!(parse_iso_utc(&iso_utc(secs)), Some(secs));
        }
        assert_eq!(
            parse_iso_utc("2026-11-23T09:58:07.120Z"),
            Some(1_795_427_887)
        );
        for bad in [
            "",
            "2026-11-23",
            "2026-13-01T00:00:00Z",
            "2026-11-23T09:58:07+03:00",
            "xxxx-11-23T09:58:07Z",
        ] {
            assert_eq!(parse_iso_utc(bad), None, "{bad}");
        }
    }

    #[test]
    fn offsets_are_read_in_the_forms_people_write_them() {
        assert_eq!(parse_offset("+03:00"), Some(10_800));
        assert_eq!(parse_offset("+3"), Some(10_800));
        assert_eq!(parse_offset("-0530"), Some(-19_800));
        assert_eq!(parse_offset("0"), Some(0));
        for bad in ["", "+", "+15", "+03:75", "abc", "+3:00:00"] {
            assert_eq!(parse_offset(bad), None, "{bad}");
        }
    }

    #[test]
    fn a_local_time_carries_its_offset() {
        // Tests run in UTC; the shifting itself is checked through iso_utc.
        assert_eq!(iso_local(1_795_427_887), "2026-11-23T09:58:07+00:00");
        assert_eq!(local_day(1_795_427_887), "2026-11-23");
    }

    #[test]
    fn known_dates() {
        assert_eq!(iso_utc(0), "1970-01-01T00:00:00Z");
        assert_eq!(iso_utc(951_782_400), "2000-02-29T00:00:00Z");
        assert_eq!(iso_utc(1_795_427_887), "2026-11-23T09:58:07Z");
    }
}
