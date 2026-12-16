//! The clock's text: the mission time in UTC and the elapsed time.

use opensh_core::astro::UtcDateTime;

/// Formats a UTC time as `YYYY-MM-DD HH:MM:SS`.
pub fn format_utc(t: &UtcDateTime) -> String {
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
        t.year,
        t.month,
        t.day,
        t.hour,
        t.minute,
        t.second.floor() as u32
    )
}

/// Formats seconds as `H:MM:SS`.
pub fn format_elapsed(seconds: f64) -> String {
    let s = seconds.max(0.0).floor() as u64;
    format!("{}:{:02}:{:02}", s / 3600, (s / 60) % 60, s % 60)
}
