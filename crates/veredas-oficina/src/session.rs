//! Session control and health (C-254), its part with no Qt and no portal: how the session pane
//! words what the project's portal instance and its session say (an age on portal's clock, a size,
//! a stamp on the plant's clock).

use crate::trail::utc;

/// How long before `now_ms` something arrived at `last_ms`, both on portal's arrival clock:
/// "never" for nothing yet (portal's 0), whole seconds under a minute, minutes and seconds under an
/// hour, hours and minutes after. A last arrival after now (two reads of one clock a moment apart)
/// is "0 s ago".
pub fn age(last_ms: i64, now_ms: i64) -> String {
    if last_ms == 0 {
        return "never".to_string();
    }
    let s = now_ms.saturating_sub(last_ms).max(0) / 1000;
    match s {
        0..60 => format!("{s} s ago"),
        60..3600 => format!("{} min {} s ago", s / 60, s % 60),
        _ => format!("{} h {} min ago", s / 3600, s % 3600 / 60),
    }
}

/// A size in bytes as a person reads it: bytes under a KiB, then KiB, MiB or GiB to a tenth, the
/// next unit taken where the tenth would round to 1024.0.
pub fn size(bytes: u64) -> String {
    const UNITS: [&str; 3] = ["KiB", "MiB", "GiB"];
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let mut value = bytes as f64 / 1024.0;
    let mut unit = 0;
    while (value * 10.0).round() >= 10_240.0 && unit + 1 < UNITS.len() {
        value /= 1024.0;
        unit += 1;
    }
    format!("{value:.1} {}", UNITS[unit])
}

/// A stamp on the store's axis (the plant's local clock read as if UTC, portal's `now_ms` and a
/// log's `last_ts`) as the plant's wall clock reads it, to the second: no zone, since it is the
/// plant's own.
pub fn plant_time(ms: i64) -> String {
    let t = utc(ms.div_euclid(1000) * 1000);
    // `YYYY-MM-DDTHH:MM:SS.000Z` to `YYYY-MM-DD HH:MM:SS`.
    format!("{} {}", &t[..10], &t[11..19])
}

/// A moment on portal's arrival clock (unix milliseconds) as UTC to the second, as the logs pane
/// writes arrivals.
pub fn moment(ms: i64) -> String {
    let t = utc(ms.div_euclid(1000) * 1000);
    format!("{}Z", &t[..19])
}
