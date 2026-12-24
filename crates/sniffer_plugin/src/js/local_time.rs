//! Native local wall-clock time formatting without `chrono`.
//!
//! - Unix (Linux, macOS, Android Bionic): thread-safe POSIX `localtime_r`
//!   (authoritative on Android where `/usr/share/zoneinfo` is absent).
//! - Windows: Win32 `GetLocalTime` from `kernel32.dll` (linked by `std`).
//! - Fallback (null `localtime_r` or other targets): pure-Rust UTC civil date
//!   conversion from Unix epoch seconds.

use std::time::{SystemTime, UNIX_EPOCH};

/// Broken-down local wall-clock date/time plus Unix epoch milliseconds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct LocalDateTime {
    pub year: u32,
    pub month: u32,
    pub day: u32,
    pub hours: u32,
    pub minutes: u32,
    pub seconds: u32,
    pub timestamp_ms: i64,
}

/// Returns the current local date/time and Unix epoch timestamp in milliseconds.
pub(crate) fn current_local_time() -> LocalDateTime {
    let duration = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    let epoch_secs = i64::try_from(duration.as_secs()).unwrap_or(i64::MAX);
    let timestamp_ms = i64::try_from(duration.as_millis()).unwrap_or(i64::MAX);

    let (year, month, day, hours, minutes, seconds) = local_components(epoch_secs);

    LocalDateTime {
        year,
        month,
        day,
        hours,
        minutes,
        seconds,
        timestamp_ms,
    }
}

/// Formats a [`LocalDateTime`] into the JSON contract returned by `host_get_local_time`.
pub(crate) fn format_local_time_json(dt: LocalDateTime) -> String {
    serde_json::json!({
        "time": format!("{:02}:{:02}:{:02}", dt.hours, dt.minutes, dt.seconds),
        "date": format!("{:02}.{:02}.{:04}", dt.day, dt.month, dt.year),
        "hours": dt.hours,
        "minutes": dt.minutes,
        "seconds": dt.seconds,
        "timestamp": dt.timestamp_ms
    })
    .to_string()
}

#[cfg(unix)]
fn local_components(epoch_secs: i64) -> (u32, u32, u32, u32, u32, u32) {
    let secs = libc::time_t::try_from(epoch_secs).unwrap_or(0);
    // SAFETY: `libc::tm` is a C plain-old-data struct whose all-zero bit
    // pattern is valid before `localtime_r` populates its fields.
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    // SAFETY: `secs` and `tm` are valid aligned stack pointers; POSIX
    // `localtime_r` is thread-safe and writes only into `tm`.
    let res = unsafe { libc::localtime_r(&raw const secs, &raw mut tm) };

    if res.is_null() {
        return utc_from_epoch_secs(epoch_secs);
    }

    let year = u32::try_from(tm.tm_year.saturating_add(1900)).unwrap_or(1970);
    let month = u32::try_from(tm.tm_mon.saturating_add(1)).unwrap_or(1);
    let day = u32::try_from(tm.tm_mday).unwrap_or(1);
    let hours = u32::try_from(tm.tm_hour).unwrap_or(0);
    let minutes = u32::try_from(tm.tm_min).unwrap_or(0);
    let seconds = u32::try_from(tm.tm_sec).unwrap_or(0);
    (year, month, day, hours, minutes, seconds)
}

#[cfg(windows)]
fn local_components(_epoch_secs: i64) -> (u32, u32, u32, u32, u32, u32) {
    #[repr(C)]
    #[derive(Default)]
    struct SystemTimeWin {
        year: u16,
        month: u16,
        day_of_week: u16,
        day: u16,
        hour: u16,
        minute: u16,
        second: u16,
        milliseconds: u16,
    }

    unsafe extern "system" {
        fn GetLocalTime(lp_system_time: *mut SystemTimeWin);
    }

    let mut st = SystemTimeWin::default();
    // SAFETY: `st` is a valid, aligned `SYSTEMTIME` output buffer matching the
    // Win32 `GetLocalTime` ABI exported by `kernel32.dll`.
    unsafe {
        GetLocalTime(&raw mut st);
    }

    (
        u32::from(st.year),
        u32::from(st.month),
        u32::from(st.day),
        u32::from(st.hour),
        u32::from(st.minute),
        u32::from(st.second),
    )
}

#[cfg(not(any(unix, windows)))]
fn local_components(epoch_secs: i64) -> (u32, u32, u32, u32, u32, u32) {
    utc_from_epoch_secs(epoch_secs)
}

/// Converts Unix epoch seconds to UTC `(year, month, day, hours, minutes, seconds)`
/// using Howard Hinnant's `civil_from_days` algorithm.
#[cfg(any(not(windows), test))]
fn utc_from_epoch_secs(epoch_secs: i64) -> (u32, u32, u32, u32, u32, u32) {
    let days = epoch_secs.div_euclid(86_400);
    let secs_of_day = epoch_secs.rem_euclid(86_400);

    let hours = u32::try_from(secs_of_day / 3_600).unwrap_or(0);
    let minutes = u32::try_from((secs_of_day % 3_600) / 60).unwrap_or(0);
    let seconds = u32::try_from(secs_of_day % 60).unwrap_or(0);

    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097; // [0, 146096]
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365; // [0, 399]
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100); // [0, 365]
    let mp = (5 * doy + 2) / 153; // [0, 11]
    let d = doy - (153 * mp + 2) / 5 + 1; // [1, 31]
    let m = if mp < 10 { mp + 3 } else { mp - 9 }; // [1, 12]
    let year = y + i64::from(m <= 2);

    (
        u32::try_from(year).unwrap_or(1970),
        u32::try_from(m).unwrap_or(1),
        u32::try_from(d).unwrap_or(1),
        hours,
        minutes,
        seconds,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_local_time_json_matches_js_contract() {
        let dt = LocalDateTime {
            year: 2026,
            month: 2,
            day: 1,
            hours: 4,
            minutes: 5,
            seconds: 9,
            timestamp_ms: 1_769_918_709_000,
        };

        let parsed: serde_json::Value =
            serde_json::from_str(&format_local_time_json(dt)).expect("valid JSON");
        assert_eq!(parsed["time"], "04:05:09");
        assert_eq!(parsed["date"], "01.02.2026");
        assert_eq!(parsed["hours"], 4);
        assert_eq!(parsed["minutes"], 5);
        assert_eq!(parsed["seconds"], 9);
        assert_eq!(parsed["timestamp"], 1_769_918_709_000i64);
    }

    #[test]
    fn utc_from_epoch_secs_handles_epoch_leap_day_and_modern_date() {
        assert_eq!(utc_from_epoch_secs(0), (1970, 1, 1, 0, 0, 0));
        // 2024-02-29 23:59:59 UTC
        assert_eq!(
            utc_from_epoch_secs(1_709_251_199),
            (2024, 2, 29, 23, 59, 59)
        );
        // 2026-12-24 12:34:56 UTC
        assert_eq!(
            utc_from_epoch_secs(1_798_115_696),
            (2026, 12, 24, 12, 34, 56)
        );
    }

    #[test]
    fn current_local_time_returns_valid_ranges() {
        let dt = current_local_time();
        assert!(dt.year >= 2024);
        assert!((1..=12).contains(&dt.month));
        assert!((1..=31).contains(&dt.day));
        assert!(dt.hours <= 23);
        assert!(dt.minutes <= 59);
        assert!(dt.seconds <= 60);
        assert!(dt.timestamp_ms > 0);
    }
}
