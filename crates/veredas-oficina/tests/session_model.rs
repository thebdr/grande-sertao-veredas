//! Session control and health's words (C-254), the model alone, with no Qt: how the session pane
//! writes an age on portal's clock, a size, a stamp on the plant's clock and a UTC moment.

use veredas_oficina::session::{age, moment, plant_time, size};

#[test]
fn an_age_is_counted_on_portal_s_clock_and_never_before_anything_arrived() {
    let now = 1_765_281_600_000;
    assert_eq!(age(0, now), "never", "portal's 0: nothing arrived");
    assert_eq!(age(now, now), "0 s ago");
    assert_eq!(age(now - 999, now), "0 s ago");
    assert_eq!(age(now - 1_000, now), "1 s ago");
    assert_eq!(age(now - 59_999, now), "59 s ago");
    assert_eq!(age(now - 60_000, now), "1 min 0 s ago");
    assert_eq!(age(now - 3_599_999, now), "59 min 59 s ago");
    assert_eq!(age(now - 3_600_000, now), "1 h 0 min ago");
    assert_eq!(age(now - (26 * 3600 + 7 * 60 + 5) * 1000, now), "26 h 7 min ago");
    // A last arrival read a moment after the now it is set against: no time ago, not a negative.
    assert_eq!(age(now + 1_500, now), "0 s ago");
    assert_eq!(age(1, i64::MAX), format!("{} h {} min ago", (i64::MAX - 1) / 1000 / 3600, (i64::MAX - 1) / 1000 % 3600 / 60));
    assert_eq!(age(i64::MAX, i64::MIN), "0 s ago");
}

#[test]
fn a_size_is_bytes_then_kib_mib_and_gib_to_a_tenth() {
    assert_eq!(size(0), "0 B");
    assert_eq!(size(1023), "1023 B");
    assert_eq!(size(1024), "1.0 KiB");
    assert_eq!(size(1536), "1.5 KiB");
    assert_eq!(size(1024 * 1024 - 1), "1.0 MiB", "never 1024.0 of a unit");
    assert_eq!(size(1024 * 1024 - 52), "1023.9 KiB");
    assert_eq!(size(1024 * 1024), "1.0 MiB");
    assert_eq!(size(12 * 1024 * 1024 + 300 * 1024), "12.3 MiB");
    assert_eq!(size(1024 * 1024 * 1024), "1.0 GiB");
    assert_eq!(size(5 * 1024 * 1024 * 1024 * 1024), "5120.0 GiB", "no unit past GiB");
}

#[test]
fn a_stamp_reads_as_the_plant_s_wall_clock_and_a_moment_as_utc_to_the_second() {
    // 2026-12-09 10:00:07.123 on the store's axis: the plant's local clock read as if UTC.
    let ms = 1_796_810_407_123;
    assert_eq!(plant_time(ms), "2026-12-09 10:00:07");
    assert_eq!(moment(ms), "2026-12-09T10:00:07Z");
    // Before 1970, the second it falls in, not the one after.
    assert_eq!(plant_time(-1), "1969-12-31 23:59:59");
    assert_eq!(moment(-1), "1969-12-31T23:59:59Z");
    assert_eq!(moment(0), "1970-01-01T00:00:00Z");
    assert_eq!(plant_time(951_782_400_000), "2000-02-29 00:00:00");
}
