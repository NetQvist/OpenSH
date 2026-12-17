use super::*;
use crate::scene::ColorSpace;

fn images() -> SkyImages {
    SkyImages {
        picture: TextureData {
            label: "sky".into(),
            width: 8,
            height: 4,
            pixels: vec![255; 8 * 4 * 4],
            color_space: ColorSpace::Srgb,
        },
        columns: 4,
        rows: 2,
        rings: vec![(-6.0, 0.48), (0.0, 0.467), (90.0, 0.0)],
        azimuth_sign: -1.0,
        band: vec![(0.06, 1.0), (0.64, 0.43), (2.6, 0.0)],
        sun: None,
        halo: None,
        moon: None,
        moon_half_angle: 0.0,
        reflection: None,
        cloud_rings: vec![(-6.0, 0.98), (0.0, 0.9), (90.0, 0.0)],
        cloud_axes: [1.0, 0.0, 0.0, -1.0],
        cloud_depth: vec![(-6.0, 0.95), (90.0, 0.9)],
    }
}

fn look() -> SkyLook {
    SkyLook {
        tiles: (4, 5, 0.25),
        sun_half_angle: 0.02,
        sun_color: Vec3::ONE,
        halo_color: Vec3::splat(0.8),
        halo: 1.0,
        band_color: Vec3::new(0.65, 0.69, 0.73),
        weather_type: 0.0,
        clouds_color: Vec3::ONE,
        clouds_reflection: 0.9,
        sun_reflect: Vec3::ONE,
        cloud_fog: None,
    }
}

#[test]
fn cloud_fog_follows_the_dome_through_the_data_ends() {
    let mut s = DataSkyState::default();
    s.set_images(Some(&images()));
    s.look = Some(look());
    // Without the data's ends the layer keeps the weather's fog.
    assert_eq!(s.uniforms(1.0, 1.0).sun_reflect[3], 0.0);
    // Stock's ends (0.86, 0.872) lie before the whole dome: all fog.
    s.look = Some(SkyLook {
        cloud_fog: Some((0.86, 0.872)),
        ..look()
    });
    let u = s.uniforms(1.0, 1.0);
    assert_eq!(u.sun_reflect[3], 1.0);
    assert!(u.cloud_fog.iter().flatten().all(|&f| f == 1.0));
    // Ends inside the dome's range: fogged towards the rim (farther), clear overhead.
    s.look = Some(SkyLook {
        cloud_fog: Some((0.91, 0.95)),
        ..look()
    });
    let u = s.uniforms(1.0, 1.0);
    let top = u.cloud_fog[RING_SAMPLES / 4 - 1][3];
    let rim = u.cloud_fog[0][0];
    assert!(top == 0.0 && rim > 0.5, "{top} {rim}");
    assert_eq!(cloud_fog_share(0.5, (2.0, 2.1)), 0.0);
    assert_eq!(cloud_fog_share(0.5, (0.4, 0.4)), 1.0);
}

#[test]
fn band_shows_at_the_horizon_brightness() {
    let mut s = DataSkyState::default();
    s.set_images(Some(&images()));
    s.look = Some(look());
    let u = s.uniforms(2.0, 1.0);
    assert_eq!(u.tiles, [4.0, 5.0, 0.25, 1.0]);
    let band = Vec3::from_slice(&u.band_color[..3]);
    assert!((luminance(band) - 2.0).abs() < 1e-3);
    // Rings: the zenith in the middle, the horizon near the rim.
    assert!(u.rings[RING_SAMPLES / 4 - 1][3] < 1e-6);
    assert!(u.rings[0][0] > 0.46);
    assert_eq!(u.band[0][0], 1.0);
    assert_eq!(u.band[1][3], 0.0);
    // No sun or halo texture: neither is drawn.
    assert_eq!((u.sun[0], u.sun[1]), (0.0, 0.0));
}

/// The band's stored colour comes out on the screen at every hour: the exposure puts
/// the band's drawn radiance through the tone curve back to its display luminance
/// (the bands of the daylight comparison's fixed hours: clear noon, 21:00 dusk,
/// overcast 19:00 and the night).
#[test]
fn display_exposure_shows_the_band_as_stored() {
    let mut s = DataSkyState::default();
    assert_eq!(s.display_exposure(1.0, 0.0), None);
    s.set_images(Some(&images()));
    for (band, horizon) in [
        ([208u8, 226, 239], 3.0e3),
        ([49, 62, 82], 4.0),
        ([86, 93, 105], 60.0),
        ([4, 5, 6], 1.0e-3),
    ] {
        s.look = Some(SkyLook {
            band_color: Vec3::from_array(band.map(|c| f32::from(c) / 255.0)),
            ..look()
        });
        let x = s.display_exposure(horizon, 0.0).unwrap();
        let u = s.uniforms(horizon, 1.0);
        let drawn = luminance(Vec3::from_slice(&u.band_color[..3]));
        let shown = crate::exposure::tone_curve(x * drawn);
        let stored = luminance(srgb_to_linear_rgb_clamped(s.look.unwrap().band_color));
        assert!((shown - stored).abs() < 2e-3 * stored.max(0.05), "{band:?}");
        let deck = s.display_exposure(horizon, 1.0).unwrap();
        if stored <= 0.18 {
            assert_eq!(deck, x);
        } else {
            let partial = s.display_exposure(horizon, 0.5).unwrap();
            assert!(deck < partial && partial < x);
            assert!((0.18..0.31).contains(&crate::exposure::tone_curve(deck * drawn)));
        }
    }
    s.set_images(None);
    assert_eq!(s.display_exposure(1.0, 1.0), None);
}

#[test]
fn off_without_look_or_pictures() {
    let mut s = DataSkyState::default();
    assert_eq!(s.uniforms(1.0, 1.0).tiles[3], 0.0);
    s.look = Some(look());
    assert_eq!(s.uniforms(1.0, 1.0).tiles[3], 0.0);
    s.set_images(Some(&images()));
    assert_eq!(s.uniforms(1.0, 1.0).tiles[3], 1.0);
    s.set_images(None);
    assert_eq!(s.uniforms(1.0, 1.0).tiles[3], 0.0);
}

#[test]
fn atlas_stacks_picture_reflection_and_sun() {
    let mut i = images();
    let blank = |w, h, v: u8| TextureData {
        label: String::new(),
        width: w,
        height: h,
        pixels: vec![v; (w * h * 4) as usize],
        color_space: ColorSpace::Srgb,
    };
    assert_eq!(AtlasLayers::of(&i), AtlasLayers::default());
    assert_eq!(atlas(&i).height, 4);
    // A reflection of another size is not used.
    i.reflection = Some(blank(4, 4, 9));
    assert_eq!(AtlasLayers::of(&i).reflection, 0);
    i.reflection = Some(blank(8, 4, 9));
    i.sun = Some(blank(2, 2, 200));
    let l = AtlasLayers::of(&i);
    assert_eq!((l.count, l.reflection, l.sun), (3, 1, 2));
    let a = atlas(&i);
    assert_eq!((a.width, a.height), (8, 12));
    assert_eq!(a.pixels[0], 255);
    assert_eq!(a.pixels[8 * 4 * 4], 9);
    // The sun fills the first tile (2 × 2 of the 4 × 2 grid) of the last layer.
    let sun = 8 * 8 * 4;
    assert_eq!(a.pixels[sun], 200);
    assert_eq!(a.pixels[sun + 4], 200);
    assert_eq!(a.pixels[sun + 2 * 4], 0);
    let mut s = DataSkyState::default();
    s.set_images(Some(&i));
    s.look = Some(look());
    let u = s.uniforms(1.0, 1.0);
    assert_eq!(
        (u.sun_color[3], u.band_color[3], u.halo_color[3]),
        (3.0, 2.0, 1.0)
    );
}

#[test]
fn night_band_colour_does_not_blow_up_the_scale() {
    let k = horizon_scale(1e-3, Vec3::new(0.0, 2.0 / 255.0, 9.0 / 255.0));
    assert!(k <= 1e-3 / BAND_LUMA_FLOOR + 1e-6);
}

#[test]
fn the_moon_picture_follows_the_phase_and_fades_in_from_ten_above_to_ten_below() {
    // New, first quarter, full, last quarter, and the cycle's end.
    assert_eq!(moon_tile(0.0), 0);
    assert_eq!(moon_tile(0.25), 4);
    assert_eq!(moon_tile(0.5), 8);
    assert_eq!(moon_tile(0.75), 12);
    assert_eq!(moon_tile(0.99), 0);
    assert_eq!(moon_opacity(20.0), 0.0);
    assert_eq!(moon_opacity(MOON_FADE_START_DEG), 0.0);
    assert!((moon_opacity(0.0) - 0.5).abs() < 1e-6, "half at sunset");
    assert_eq!(moon_opacity(MOON_FADE_END_DEG), 1.0);
    assert_eq!(moon_opacity(-40.0), 1.0);
}
