//! Relief byte → height in metres (`notes/formats/bfd.md`, "Relief byte → metres").
//!
//! The byte is a compressive (roughly exponential) height code: 46 is sea level, 47..255
//! land, 0..45 sea floor. Heights between samples are interpolated **in byte space** and
//! then converted ([`metres_f`]): that reproduces the engine's own terrain heights better
//! than converting first (mission-editor heights, `bfd.md`).
//!
//! Land (confidence **Likely** up to byte ~150, **Medium/history** above):
//! - bytes 46..~150 from the `Height` the mission editor stored for 1,913 land units
//!   (coastal guns, bunkers, searchlights) over all three data sets, fitted against the
//!   relief at their positions: `h ≈ 83 m · (exp((v − 46)/54) − 1)`, median error 3 m;
//! - nine lake surfaces (flat, so one byte each) agree with that fit to a few metres up to
//!   Lake Winnipeg (byte 115, 217 m) and carry the curve above it (Geneva, Baikal, Victoria,
//!   Kivu, Issyk-Kul, Sevan, Titicaca at byte 232 = 3,812 m; surface heights from general
//!   geography, i.e. history-grade);
//! - above 232 the last slope is extrapolated (OpenSH choice): 255 ≈ 7,000 m.
//!
//! Sea floor (confidence **Low**, history-grade): stock bytes at places of known depth
//! (Dogger Bank 39, central North Sea 27, Celtic Sea 21, Gotland Deep 7, Norwegian Trench 6,
//! the deep ocean 0) fit `depth ≈ 90 m · (exp((46 − v)/30) − 1)`, so the byte saturates at
//! about 330 m: 0 means "deep ocean". Byte 0 maps to [`DEEP_OCEAN`] (OpenSH choice). The mods
//! re-made the shelf bathymetry with other values (`bfd.md`).
//!
//! Under the sea mask the relief byte is not the floor by itself: whole bays, sounds and
//! fjords hold exactly 46 (no bathymetry), next to channels whose bytes fall to the 30s
//! (`bfd.md`, "Sea floor"). The floor there is [`sea_floor_f`]: [`SEA_FILL`] below the
//! byte's depth (confidence **Likely** that 46 under the sea is a fill, **Low** for its
//! depth, fitted to the observer's side-by-side screenshot of the original stock game,
//! 2026-12-12).
//!
//! Everything that needs a height goes through [`metres`] / [`metres_f`] (land, and the
//! raw byte scale), or [`sea_floor_f`] (the floor where the mask is sea).

use std::sync::LazyLock;

/// Relief byte of sea level.
pub const SEA_LEVEL: u8 = 46;
/// Relief byte used for land at or below sea level and for ice shelves (a fill value).
pub const BELOW_SEA_LEVEL_FILL: u8 = 49;
/// Height of relief byte 0, the saturated deep ocean (OpenSH choice: deeper than any boat
/// goes; the data only says "at least ~330 m").
pub const DEEP_OCEAN: f32 = -1_000.0;

/// Land knots (byte, metres): the mission-editor fit up to 115, lake surfaces above, an
/// extrapolated top (see the module docs). Between knots, `ln(1 + h / 50 m)` is linear.
const LAND_KNOTS: [(f64, f64); 18] = [
    (46.0, 0.0),
    (48.0, 4.0),     // Ladoga 5 m; fit 3 m
    (50.0, 6.0),     // fit
    (53.0, 13.0),    // Lough Neagh 15 m; fit 11 m
    (60.0, 27.0),    // Onega 33 m; fit 25 m
    (70.0, 45.0),    // fit
    (83.0, 78.0),    // Ontario 75 m; fit 82 m
    (100.0, 145.0),  // fit
    (110.0, 183.0),  // Superior 183 m (Erie 108 = 174, Michigan 109 = 176); fit 188 m
    (115.0, 217.0),  // Winnipeg 217 m; fit 215 m
    (136.0, 380.0),  // Geneva 135 = 372 m, Constance 138 = 395 m
    (145.0, 460.0),  // Baikal 144 = 456 m, Malawi 146 = 468 m
    (182.0, 1134.0), // Victoria
    (192.0, 1460.0), // Kivu (Great Salt Lake 187 = 1280 m)
    (197.0, 1610.0), // Issyk-Kul 1607 m, Van 198 = 1640 m
    (206.0, 1900.0), // Sevan, Tahoe
    (232.0, 3812.0), // Titicaca
    (255.0, 7060.0), // extrapolated with the 206..232 slope
];
const LAND_H0: f64 = 50.0;
/// Depth of the sea floor under the sea mask where the relief byte is 46 or above (no
/// bathymetry), and the offset of every sea byte's depth there (metres; Low: fitted to one
/// observation of the original, a floor 10–20 m under a surfaced boat's keel in a sound of
/// byte 46, with the tiles' 5 m coastal shelf on top; the stock navigation course orders
/// periscope depth over such water, so the original's floor there is deeper than that).
pub const SEA_FILL: f32 = 15.0;
/// Sea floor fit: `depth = SEA_A · (exp((46 − v) / SEA_K) − 1)`.
const SEA_A: f64 = 90.0;
const SEA_K: f64 = 30.0;

fn land(v: f64) -> f64 {
    let enc = |h: f64| (1.0 + h / LAND_H0).ln();
    let i = LAND_KNOTS
        .windows(2)
        .position(|w| v <= w[1].0)
        .unwrap_or(LAND_KNOTS.len() - 2);
    let (a, b) = (LAND_KNOTS[i], LAND_KNOTS[i + 1]);
    let t = ((v - a.0) / (b.0 - a.0)).clamp(0.0, 1.0);
    let e = enc(a.1) + (enc(b.1) - enc(a.1)) * t;
    LAND_H0 * (e.exp() - 1.0)
}

fn sea(v: f64) -> f64 {
    if v <= 0.0 {
        return f64::from(DEEP_OCEAN);
    }
    let depth = SEA_A * (((f64::from(SEA_LEVEL) - v) / SEA_K).exp() - 1.0);
    if v < 1.0 {
        // Between byte 0 (saturated) and 1: blend to the deep-ocean value.
        let d1 = SEA_A * (((f64::from(SEA_LEVEL) - 1.0) / SEA_K).exp() - 1.0);
        return -(d1 + (-f64::from(DEEP_OCEAN) - d1) * (1.0 - v));
    }
    -depth
}

fn height(v: f64) -> f64 {
    if v >= f64::from(SEA_LEVEL) {
        land(v)
    } else {
        sea(v)
    }
}

static TABLE: LazyLock<[f32; 256]> = LazyLock::new(|| {
    let mut t = [0.0f32; 256];
    for (v, out) in t.iter_mut().enumerate() {
        *out = height(v as f64) as f32;
    }
    t
});

/// Height in metres for a relief byte (see the module docs for confidence).
pub fn metres(relief: u8) -> f32 {
    TABLE[usize::from(relief)]
}

/// Height in metres for a fractional relief value (bytes interpolated between samples),
/// clamped to 0..=255. Continuous and increasing.
pub fn metres_f(relief: f32) -> f32 {
    let v = relief.clamp(0.0, 255.0);
    let i = (v as usize).min(254);
    let t = v - i as f32;
    TABLE[i] + (TABLE[i + 1] - TABLE[i]) * t
}

/// Height in metres of the sea floor under the sea mask for a fractional relief value:
/// [`SEA_FILL`] below the byte's own sea depth, bytes at or above sea level (46) counting
/// as 46 (the fill). Always at most `−SEA_FILL`; continuous and increasing in `relief`.
pub fn sea_floor_f(relief: f32) -> f32 {
    metres_f(relief.min(f32::from(SEA_LEVEL))) - SEA_FILL
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn monotonic_and_anchored() {
        assert_eq!(metres(SEA_LEVEL), 0.0);
        assert_eq!(metres(0), DEEP_OCEAN);
        for v in 1..=255u8 {
            assert!(metres(v) > metres(v - 1), "{v}");
        }
        // Knots are hit exactly; the mission-editor fit holds between them.
        assert!((metres(110) - 183.0).abs() < 0.01);
        assert!((metres(232) - 3812.0).abs() < 0.1);
        let fit = |v: f32| 83.0 * (((v - 46.0) / 54.0).exp() - 1.0);
        for v in [60u8, 80, 90, 100, 115] {
            let (a, b) = (metres(v), fit(f32::from(v)));
            assert!((a - b).abs() < 0.12 * b + 3.0, "{v}: {a} vs {b}");
        }
        // About 1.5-2 m per step near sea level, shelf depths as surveyed.
        assert!((1.0..3.0).contains(&metres(47)));
        assert!((15.0..40.0).contains(&-metres(39)));
        assert!((200.0..300.0).contains(&-metres(7)));
    }

    #[test]
    fn sea_floor_under_the_mask_has_the_fill() {
        // 46 (and land bytes bled into the sea) is the fill, not a floor at sea level.
        assert_eq!(sea_floor_f(46.0), -SEA_FILL);
        assert_eq!(sea_floor_f(60.0), -SEA_FILL);
        // Sea bytes keep their graded depth below the fill.
        assert!((sea_floor_f(39.0) - (metres(39) - SEA_FILL)).abs() < 1e-4);
        assert_eq!(sea_floor_f(0.0), DEEP_OCEAN - SEA_FILL);
        let mut last = sea_floor_f(0.0);
        for i in 1..=500 {
            let v = sea_floor_f(i as f32 * 0.1);
            assert!(v >= last, "{i}");
            last = v;
        }
    }

    #[test]
    fn fractional_values_interpolate() {
        assert_eq!(metres_f(46.0), 0.0);
        assert_eq!(metres_f(110.0), metres(110));
        let mid = metres_f(110.5);
        assert!(mid > metres(110) && mid < metres(111));
        assert_eq!(metres_f(-3.0), DEEP_OCEAN);
        assert_eq!(metres_f(300.0), metres(255));
        assert!(metres_f(0.5) < metres(1) && metres_f(0.5) > DEEP_OCEAN);
    }
}
