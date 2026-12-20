use super::*;

#[test]
fn shallow_meter_blends_targets_in_stored_stops() {
    let base = ExposureScene::UnderWater.settings(&ExposureSettings::default());
    let target = |depth| {
        let mut s = base;
        scene::surface_meter(&mut s, depth, 2.0, 4.0);
        target_ev(-4.0, &s)
    };
    let deep = target_ev(-4.0, &base);
    assert_eq!(target(0.0), -1.0);
    assert_eq!(target(5.0), deep);
    assert!((target(0.425) - 0.5 * (deep - 1.0)).abs() < 1e-5);
}

#[test]
fn bins_cover_the_range() {
    assert_eq!(histogram_bin(0.0), 0);
    assert_eq!(histogram_bin(-1.0), 0);
    assert_eq!(histogram_bin(f32::NAN), 0);
    assert_eq!(histogram_bin(1e-9), 0);
    assert_eq!(histogram_bin(1e9), HISTOGRAM_BINS - 1);
    assert_eq!(histogram_bin(f32::INFINITY), HISTOGRAM_BINS - 1);
    // Monotonic, and a bin's centre lands in that bin.
    let mut last = 0;
    for i in -200..=160 {
        let l = (i as f32 * 0.1).exp2();
        let b = histogram_bin(l);
        assert!(b >= last);
        last = b;
    }
    for b in 1..HISTOGRAM_BINS {
        assert_eq!(histogram_bin(bin_log2(b).exp2()), b, "bin {b}");
    }
}

#[test]
fn the_tone_curve_inverts() {
    for y in [0.0005, 0.01, 0.1, 0.38, 0.6, 0.9] {
        let v = tone_curve_inverse(y);
        assert!((tone_curve(v) - y).abs() < 1e-4 * y.max(0.01), "{y} {v}");
    }
    // A data colour drawn at radiance r shows as stored at exposure x: x r → y.
    let x = display_exposure(0.38, 0.02).unwrap();
    assert!((tone_curve(x * 0.02) - 0.38).abs() < 1e-4);
    assert_eq!(display_exposure(0.38, 0.0), None);
}

#[test]
fn centre_weighs_more_and_fits_in_u32() {
    let w = |x, y, size, c| pixel_weight((x, y), (size, size), c, (0.0, 1.0));
    assert_eq!(w(0, 0, 100, 3.0), 2);
    assert_eq!(w(50, 50, 101, 3.0), 8);
    assert_eq!(w(50, 50, 101, 0.0), 2);
    assert!(w(30, 50, 101, 2.0) > w(10, 50, 101, 2.0));
    let max = u64::from(pixel_weight((0, 0), (1, 1), MAX_CENTER_WEIGHT, (0.0, 1.0)));
    assert!(16384u64 * 16384 * max <= u64::from(u32::MAX));
    // The sky counts less, never nothing.
    let sky = |s| pixel_weight((50, 50), (101, 101), 3.0, (s, SKY_WEIGHT));
    assert_eq!(sky(1.0), 3);
    assert_eq!(sky(0.0), 8);
    assert_eq!(pixel_weight((0, 0), (100, 100), 0.0, (1.0, 0.0)), 1);
}

#[test]
fn the_meter_tells_sky_from_sea() {
    // Level camera, 60° vertical field of view, 16:9.
    let cam = crate::camera::Camera::look_at(
        glam::Vec3::new(0.0, 10.0, 0.0),
        glam::Vec3::new(0.0, 10.0, -100.0),
        60f32.to_radians(),
        0.1,
        1000.0,
    );
    let v = MeterView::new(&cam, 16.0 / 9.0);
    assert_eq!(v.sky_share(0.0, 0.5), 1.0);
    assert_eq!(v.sky_share(0.9, -0.2), 0.0);
    assert_eq!(v.sky_share(0.0, 0.0), 0.0, "the horizon itself is sea");
    // Pitched down 45°: the whole view is below the horizon.
    let down = crate::camera::Camera::look_at(
        glam::Vec3::new(0.0, 10.0, 0.0),
        glam::Vec3::new(0.0, -90.0, -100.0),
        60f32.to_radians(),
        0.1,
        1000.0,
    );
    let v = MeterView::new(&down, 16.0 / 9.0);
    assert_eq!(v.sky_share(1.0, 1.0), 0.0);
}

#[test]
fn flashes_are_clipped_and_the_sky_view_anchored() {
    // At exposure 0 a pixel counts at most 4 EV over mid-grey.
    let clip = (KEY.log2() + FLASH_CLIP_EV).exp2();
    assert!((clip_luminance(1e4, Some(0.0), Some(FLASH_CLIP_EV)) - clip).abs() < 1e-3);
    assert_eq!(clip_luminance(0.1, Some(0.0), Some(FLASH_CLIP_EV)), 0.1);
    assert_eq!(clip_luminance(1e4, None, Some(FLASH_CLIP_EV)), 1e4);
    // A view filled by the sky (metered at the horizon sky) moves part way only.
    let s = ExposureSettings::default();
    let meter = MeterFrame {
        horizon: 1.0,
        ..MeterFrame::default()
    };
    let a = meter.anchor_log2(&s).unwrap();
    assert_eq!(a, -ANCHOR_BELOW_HORIZON_EV);
    let sky_view = anchored(0.0, Some(a), s.anchor_share);
    assert!((sky_view - (-ANCHOR_BELOW_HORIZON_EV * s.anchor_share)).abs() < 1e-6);
    // A normal view (at the anchor) is unchanged; no horizon, no anchor.
    assert_eq!(anchored(a, Some(a), s.anchor_share), a);
    assert_eq!(MeterFrame::default().anchor_log2(&s), None);
}

#[test]
fn scene_kinds_change_only_their_own_values() {
    let s = ExposureSettings::default();
    assert_eq!(ExposureScene::of(false, false, 0.5), ExposureScene::Outside);
    assert_eq!(ExposureScene::of(false, false, -0.2), ExposureScene::Night);
    assert_eq!(
        ExposureScene::of(false, true, 0.5),
        ExposureScene::UnderWater
    );
    assert_eq!(ExposureScene::of(true, true, 0.5), ExposureScene::Interior);
    assert_eq!(ExposureScene::Outside.settings(&s), s);
    let night = ExposureScene::Night.settings(&s);
    assert!(night.brighten_speed < s.brighten_speed);
    assert_eq!((night.min_ev, night.max_ev), (s.min_ev, s.max_ev));
    let water = ExposureScene::UnderWater.settings(&s);
    assert_eq!(water.adaptation_strength, 1.0);
    assert!(water.max_ev > s.max_ev);
    assert_eq!((water.sky_weight, water.anchor_share), (1.0, 0.0));
    assert_eq!(water.horizon_ceiling_ev, None);
    let room = ExposureScene::Interior.settings(&s);
    assert_eq!((room.sky_weight, room.anchor_share), (1.0, 0.0));
    let shown = scene::display_settings(&s, 0.5);
    assert_eq!(
        (shown.adaptation_strength, shown.compensation_ev),
        (0.0, -1.0)
    );
}

#[test]
fn light_units_name_physical_values() {
    // The top-of-atmosphere sun is 128 klx; a white wall under it about 40 700 cd/m².
    assert_eq!(units::lux(1.0), 128_000.0);
    assert!((units::nits(1.0) - 40_743.7).abs() < 1.0);
    // A sunny scene (EV100 about 15) maps to an exposure near 1, and back.
    let ev = units::exposure_of_ev100(15.0);
    assert!(ev.abs() < 1.5, "{ev}");
    assert!((units::ev100_of_exposure(ev) - 15.0).abs() < 1e-4);
    // Metering a mid-grey scene at the exposure that shows it at mid-grey gives that EV.
    let l = KEY / ev.exp2();
    assert!((units::ev100(l) - 15.0).abs() < 1e-3);
}

#[test]
fn trimmed_mean_ignores_the_tails() {
    let mut h = [0u32; HISTOGRAM_BINS];
    let mid = histogram_bin(0.25);
    h[0] = 10; // black pixels
    h[mid] = 70;
    h[HISTOGRAM_BINS - 1] = 20; // the sun
    let m = trimmed_mean_log2(&h, 0.1, 0.8).unwrap();
    assert!((m - bin_log2(mid)).abs() < 1e-5, "{m}");
    // Without trimming, the tails pull the mean.
    let all = trimmed_mean_log2(&h, 0.0, 1.0).unwrap();
    assert!((all - bin_log2(mid)).abs() > 0.1);
    assert_eq!(trimmed_mean_log2(&[0; HISTOGRAM_BINS], 0.1, 0.9), None);
    // Fractional boundaries split a bin.
    let mut h = [0u32; HISTOGRAM_BINS];
    h[10] = 1;
    h[20] = 1;
    let m = trimmed_mean_log2(&h, 0.25, 1.0).unwrap();
    // 25 % of 2 pixels: half of the first one is left out.
    let expect = (0.5 * bin_log2(10) + bin_log2(20)) / 1.5;
    assert!((m - expect).abs() < 1e-5);
}

/// The target exposure of a frame given as (luminance, pixel count) parts, metered
/// with the default settings and the ceiling for `horizon` and `glitter`.
fn frame_target(parts: &[(f32, u32)], horizon: f32, glitter: f32) -> f32 {
    let s = ExposureSettings::default();
    let mut h = [0u32; HISTOGRAM_BINS];
    for &(l, n) in parts {
        h[histogram_bin(l)] += n;
    }
    let m = trimmed_mean_log2(&h, s.low_percentile, s.high_percentile).unwrap();
    let m = meter_ceiling_log2(horizon, glitter, &s).map_or(m, |c| m.min(c));
    target_ev(m, &s)
}

#[test]
fn glitter_does_not_darken_the_frame() {
    // A view of the sea under a horizon sky of luminance 1: a tenth of sky, the sea a
    // fifth of it (metered about 2 EV below the horizon, as the daylight views away
    // from the sun). Looking into the sun the sky round the sun is twice as bright and
    // the glitter covers half the frame at the horizon's brightness.
    let away = [(1.0, 100), (0.2, 900)];
    let into_sun = [(2.0, 100), (1.0, 450), (0.3, 450)];
    let without = frame_target(&away, 0.0, 1.0) - frame_target(&into_sun, 0.0, 1.0);
    assert!(
        without > 1.0,
        "without a ceiling the glitter darkens: {without}"
    );
    let with = frame_target(&away, 1.0, 1.0) - frame_target(&into_sun, 1.0, 1.0);
    assert!(
        with.abs() < 0.5,
        "the glitter darkens the frame by {with} EV"
    );
    // The view away from the sun meters as without the ceiling.
    assert_eq!(frame_target(&away, 1.0, 1.0), frame_target(&away, 0.0, 1.0));
    // With the sun low or hidden the ceiling lets the bright view meter as it is.
    assert_eq!(
        frame_target(&into_sun, 1.0, 0.0),
        frame_target(&into_sun, 0.0, 0.0)
    );
    assert_eq!(glitter_weight(0.0, 1.0), 0.0);
    assert_eq!(glitter_weight(0.5, 1.0), 1.0);
    assert_eq!(glitter_weight(0.5, 0.0), 0.0);
    let no = ExposureSettings {
        horizon_ceiling_ev: None,
        ..ExposureSettings::default()
    };
    assert_eq!(meter_ceiling_log2(1.0, 1.0, &no), None);
    assert_eq!(
        meter_ceiling_log2(0.0, 1.0, &ExposureSettings::default()),
        None
    );
}

#[test]
fn darker_scenes_get_more_exposure_within_limits() {
    let s = ExposureSettings::default();
    assert!(target_ev(-6.0, &s) > target_ev(-2.0, &s));
    assert_eq!(target_ev(-30.0, &s), s.max_ev);
    assert_eq!(target_ev(20.0, &s), s.min_ev);
    // At mid-grey only the compensation is left.
    assert!((target_ev(KEY.log2(), &s) - s.compensation_ev).abs() < 1e-6);
    // Partial adaptation: a scene 4 EV darker gets 4 × strength EV more.
    let d = target_ev(-8.0, &s) - target_ev(-4.0, &s);
    assert!((d - 4.0 * s.adaptation_strength).abs() < 1e-5, "{d}");
}

#[test]
fn adaptation_is_exponential_and_asymmetric() {
    let s = ExposureSettings::default();
    assert_eq!(adapt(0.0, 2.0, 0.0, &s), 0.0);
    let up = adapt(0.0, 2.0, 0.1, &s);
    let down = adapt(0.0, -2.0, 0.1, &s);
    assert!(up > 0.0 && up < 2.0);
    assert!(-down > up, "darkening is faster: {up} {down}");
    // Two half steps equal one full step.
    let half = adapt(adapt(0.0, 2.0, 0.05, &s), 2.0, 0.05, &s);
    assert!((half - up).abs() < 1e-5);
    // Converges, never overshoots.
    assert!((adapt(0.0, 2.0, 100.0, &s) - 2.0).abs() < 1e-5);
    assert!(adapt(0.0, 2.0, 1e9, &s) <= 2.0);
}

#[test]
fn sanitize_repairs_bad_values() {
    let s = ExposureSettings {
        min_ev: 5.0,
        max_ev: 1.0,
        low_percentile: 0.9,
        high_percentile: 0.2,
        brighten_speed: -1.0,
        compensation_ev: f32::NAN,
        ..ExposureSettings::default()
    }
    .sanitized();
    assert_eq!((s.min_ev, s.max_ev), (5.0, 5.0));
    assert!(s.low_percentile < s.high_percentile);
    assert_eq!(s.brighten_speed, 0.0);
    assert_eq!(
        s.compensation_ev,
        ExposureSettings::default().compensation_ev
    );
    let manual = ExposureSettings::MANUAL;
    assert!(!manual.is_auto());
    assert_eq!(
        ExposureSettings {
            mode: ExposureMode::Auto,
            ..manual
        },
        ExposureSettings::default()
    );
}

#[test]
fn the_local_tone_step_spares_the_mid_tones() {
    let t = LocalTone::DEFAULT;
    // Within the dead zone round the frame's level: no change.
    assert_eq!(local_tone_ev(KEY, KEY, &t), 0.0);
    assert_eq!(local_tone_ev(KEY * 2.5, KEY, &t), 0.0);
    assert_eq!(
        local_tone_ev(KEY * 4.0, KEY, &t),
        0.0,
        "the sky stays as it is"
    );
    // A bright neighbourhood 4 EV over the frame's level is held down, a dark one 3 EV
    // under it lifted.
    let up = local_tone_ev(KEY * 16.0, KEY, &t);
    assert!((up + 0.35 * 1.5).abs() < 1e-5, "{up}");
    assert!((local_tone_ev(KEY / 8.0, KEY, &t) - 0.35 * 1.5).abs() < 1e-5);
    // A dark frame is not lifted as a whole: its level is its own.
    assert_eq!(local_tone_ev(KEY / 16.0, KEY / 16.0, &t), 0.0);
    // Never more than the limit; off is off.
    assert_eq!(local_tone_ev(KEY * 1e6, KEY, &t), -t.max_ev);
    assert_eq!(local_tone_ev(KEY * 1e6, KEY, &LocalTone::OFF), 0.0);
}

#[test]
fn a_rebased_reading_shows_the_same_picture() {
    let r = ExposureReading {
        exposure_ev: 12.0,
        metered_log2: -14.0,
        target_ev: 12.5,
    };
    // A frame stored 2^5 times brighter: metered 5 EV higher, exposed 5 EV less.
    let s = r.rebased(5.0);
    assert_eq!(
        (s.exposure_ev, s.metered_log2, s.target_ev),
        (7.0, -9.0, 7.5)
    );
    assert_eq!(
        s.exposure_ev + s.metered_log2,
        r.exposure_ev + r.metered_log2
    );
    assert_eq!(s.rebased(-5.0), r);
    assert_eq!(r.rebased(0.0), r);
}

#[test]
fn a_jump_of_the_data_sky_snaps_but_its_drift_and_flashes_adapt() {
    use scene::{DISPLAY_SNAP_EV, display_snaps};
    // A clock step from dusk into the night: +3.4 EV at once.
    assert!(display_snaps(Some(5.6), 9.0, false));
    // And back to day.
    assert!(display_snaps(Some(9.0), 1.0, false));
    // The sky's own drift from frame to frame adapts.
    assert!(!display_snaps(
        Some(5.6),
        5.6 + 0.9 * DISPLAY_SNAP_EV,
        false
    ));
    // A flash keeps its adaptation; nothing to snap from on the first frame.
    assert!(!display_snaps(Some(9.0), 6.0, true));
    assert!(!display_snaps(None, 9.0, false));
}
