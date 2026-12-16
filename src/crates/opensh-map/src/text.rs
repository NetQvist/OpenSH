//! Numbers as the maps write them: degrees, angle on bow, latitude and longitude,
//! measurements, ages, scale bar labels.

use super::tools::Measurement;
use super::view::distance_text;
use opensh_core::angle::{compass_degrees, wrap_pi};
use opensh_core::units::MS_TO_KNOTS;

/// Compass degrees under the maps' old name, for `overlays.rs` and `render.rs` (to call
/// [`compass_degrees`] directly).
pub(super) use opensh_core::angle::compass_degrees as deg;

/// Signed AOB as the TDC dial shows it: `60 S` / `60 P`.
pub(super) fn aob_text(aob: f64) -> String {
    let a = wrap_pi(aob);
    format!(
        "{:.0} {}",
        a.abs().to_degrees(),
        if a >= 0.0 { "S" } else { "P" }
    )
}

/// Degrees and decimal minutes: `47o30.2'N`.
pub(super) fn angle_minutes(deg: f64, ns: [char; 2]) -> String {
    let hemi = if deg < 0.0 { ns[1] } else { ns[0] };
    let m = deg.abs() * 60.0;
    format!("{}o{:04.1}'{hemi}", (m / 60.0).floor(), m % 60.0)
}

pub(super) fn measurement_text(
    m: Measurement,
    words: &opensh_player::messages::Messages,
) -> String {
    use crate::text_ids as tx;
    match m {
        Measurement::RangeBearing { range, bearing, .. } => words.line(
            tx::AT_BEARING,
            &[
                &distance_text(range),
                &format!("{:03.0}", compass_degrees(bearing)),
            ],
        ),
        Measurement::Radius(r) => words.line(tx::RADIUS, &[&distance_text(r)]),
        Measurement::AngleOnBow(a) => words.line(tx::AOB_MEASURED, &[&aob_text(a)]),
        Measurement::Speed { speed, course } => words.line(
            tx::SPEED_ON,
            &[
                &format!("{:.1}", speed * MS_TO_KNOTS),
                &format!("{:03.0}", compass_degrees(course)),
            ],
        ),
    }
}

/// The scale bar's six labels for parts of `part` metres and their unit (`M` below a
/// 10 km bar, else `KM`; whole numbers, halves rounded up as observed).
pub(super) fn scale_labels(part: f64) -> ([String; 6], &'static str) {
    let metres = part * 5.0 < 10_000.0 - 1e-6;
    let (div, unit) = if metres { (1.0, "M") } else { (1000.0, "KM") };
    let labels = std::array::from_fn(|k| format!("{:.0}", (part * k as f64 / div).round()));
    (labels, unit)
}

/// Age of a fix as `40 s`, `12 min` or `2 h 05`.
pub(super) fn age_text(seconds: f64) -> String {
    let s = seconds.max(0.0).round() as u64;
    if s < 60 {
        format!("{s} s")
    } else if s < 3600 {
        format!("{} min", s / 60)
    } else {
        format!("{} h {:02}", s / 3600, (s / 60) % 60)
    }
}
