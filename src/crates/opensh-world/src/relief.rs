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
//! Sea floor ([`SEA_KNOTS`], *reference*): steps of 32 m from 448 m (byte 1), of 9 m in the
//! middle and of 1-4 m near the coast, up to 17 m at 46 and 16 m at 47, the shallowest sea.
//! Byte 0 is the deep ocean, [`DEEP_OCEAN`]. The packs re-made the shelf's bytes (`bfd.md`),
//! not the scale.
//!
//! Whole bays, sounds and fjords hold exactly 46 (no bathymetry): 17 m of water. On land the
//! byte 46 is sea level, so the floor under the sea mask has its own reading,
//! [`sea_floor_f`].
//!
//! Everything that needs a height goes through [`metres`] / [`metres_f`] (land, and the
//! raw byte scale), or [`sea_floor_f`] (the floor where the mask is sea).

use std::sync::LazyLock;

/// Relief byte of sea level.
pub const SEA_LEVEL: u8 = 46;
/// Relief byte used for land at or below sea level and for ice shelves (a fill value).
pub const BELOW_SEA_LEVEL_FILL: u8 = 49;
/// Height of relief byte 0, the deep ocean (*reference*).
pub const DEEP_OCEAN: f32 = -1_500.0;
/// Relief byte of the shallowest sea floor.
const SEA_TOP: f32 = 47.0;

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
/// Sea knots (byte, depth in metres), even steps between them (*reference*).
const SEA_KNOTS: [(f64, f64); 17] = [
    (0.0, 1500.0),
    (1.0, 448.0),
    (7.0, 256.0),
    (8.0, 234.0),
    (9.0, 220.0),
    (17.0, 148.0),
    (18.0, 137.0),
    (20.0, 120.0),
    (21.0, 111.0),
    (24.0, 90.0),
    (26.0, 80.0),
    (36.0, 40.0),
    (40.0, 28.0),
    (45.0, 18.0),
    (46.0, 17.0),
    (47.0, 16.0),
    (255.0, 16.0),
];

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
    let v = v.max(0.0);
    let i = SEA_KNOTS
        .windows(2)
        .position(|w| v <= w[1].0)
        .unwrap_or(SEA_KNOTS.len() - 2);
    let (a, b) = (SEA_KNOTS[i], SEA_KNOTS[i + 1]);
    let t = ((v - a.0) / (b.0 - a.0)).clamp(0.0, 1.0);
    -(a.1 + (b.1 - a.1) * t)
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

/// Height in metres of the sea floor under the sea mask for a fractional relief value: the
/// byte's sea depth, land bytes counting as the shallowest one (47, 16 m). Continuous and
/// rising with `relief`.
pub fn sea_floor_f(relief: f32) -> f32 {
    sea(f64::from(relief.min(SEA_TOP))) as f32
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
        assert!((1.0..3.0).contains(&metres(47)));
    }

    #[test]
    fn the_sea_floor_has_the_shelfs_depths() {
        // Water without bathymetry (46), land bytes bled into the sea.
        assert_eq!(sea_floor_f(46.0), -17.0);
        assert_eq!(sea_floor_f(60.0), -16.0);
        // Dogger Bank, the central North Sea, the Celtic Sea, the Gotland Deep.
        for (byte, depth) in [(39.0, 31.0), (27.0, 76.0), (21.0, 111.0), (7.0, 256.0)] {
            assert_eq!(sea_floor_f(byte), -depth, "{byte}");
        }
        for (byte, depth) in [(4.0, 352.0), (13.0, 184.0), (22.0, 104.0), (30.0, 64.0)] {
            assert_eq!(sea_floor_f(byte), -depth, "{byte}");
        }
        assert_eq!(sea_floor_f(0.0), DEEP_OCEAN);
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
