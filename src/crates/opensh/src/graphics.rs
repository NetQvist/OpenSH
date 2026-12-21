//! The Graphics page's options (`opensh_ui::settings::GraphicsOptions`) as renderer
//! settings (`documentation/game/settings.md`, "Graphics"): display quality (with TAA,
//! upscaling, motion blur and the HDR paper white), shadows, bloom, vertical sync, the MSAA
//! count, the outside cameras' field of view and the frame cap. Pure mappings; the window
//! applies them (`window/shell/display.rs`).

use std::time::Duration;

use opensh_render::{BloomSettings, GraphicsSettings, PostAa, ShadowSettings, VSync};
use opensh_ui::settings::{AntiAliasing, GraphicsOptions, ShadowQuality, VideoSettings};

// The page's hull map choices are the renderer's.
const _: () = assert!(
    opensh_ui::settings::HULL_MAPS_MAX as usize == opensh_render::hullwater::MAX_MAPS
        && opensh_ui::settings::HULL_MAPS_DEFAULT as usize
            == opensh_render::hullwater::DEFAULT_MAPS
);

/// The renderer's display quality for the options.
pub fn renderer_graphics(g: &GraphicsOptions) -> GraphicsSettings {
    GraphicsSettings {
        post_aa: match g.anti_aliasing {
            AntiAliasing::Fxaa => PostAa::Fxaa,
            AntiAliasing::Taa => PostAa::Taa,
            _ => PostAa::Off,
        },
        render_scale: g.render_scale as f32 / 100.0,
        gamma: g.gamma,
        anisotropy: g.anisotropy.clamp(1, 16) as u16,
        sharpen: g.sharpen.min(100) as f32 / 100.0,
        ui_filter: g.ui_filter,
        crisp_text: g.crisp_text,
        surface_detail: if g.surface_detail { 1.0 } else { 0.0 },
        reflections: g.reflections,
        upscaling: g.upscaling,
        motion_blur: if g.motion_blur { 1.0 } else { 0.0 },
        paper_white: g.paper_white as f32,
        lingering_foam: g.lingering_foam,
        hull_maps: g.hull_maps,
    }
    .sanitized()
}

/// Sun shadows for a quality: map size, cascades and distance (High is the renderer's
/// default: 4 cascades of 2048², 400 m).
pub fn shadow_settings(q: ShadowQuality) -> ShadowSettings {
    let full = ShadowSettings::default();
    match q {
        ShadowQuality::Off => ShadowSettings::OFF,
        ShadowQuality::Low => ShadowSettings {
            cascades: 2,
            resolution: 1024,
            distance: 150.0,
            ..full
        },
        ShadowQuality::Medium => ShadowSettings {
            cascades: 3,
            resolution: 2048,
            distance: 250.0,
            ..full
        },
        ShadowQuality::High => full,
    }
}

/// Bloom on (the renderer's default glare) or off.
pub fn bloom_settings(on: bool) -> BloomSettings {
    if on {
        BloomSettings::default()
    } else {
        BloomSettings::OFF
    }
}

/// Vertical sync of the video settings.
pub fn vsync(v: &VideoSettings) -> VSync {
    match (v.vsync, v.graphics.adaptive_vsync) {
        (false, _) => VSync::Off,
        (true, false) => VSync::On,
        (true, true) => VSync::Adaptive,
    }
}

/// The outside cameras' vertical field of view in radians.
pub fn outside_fov(g: &GraphicsOptions) -> f32 {
    (g.fov as f32).to_radians()
}

/// The shortest time between frames under the frame cap (`None`: no cap).
pub fn frame_interval(g: &GraphicsOptions) -> Option<Duration> {
    (g.frame_cap > 0).then(|| Duration::from_secs_f64(1.0 / f64::from(g.frame_cap)))
}

/// Applies the options the renderer changes live: display quality, shadows, bloom, the
/// clouds, the distant rain and, unless `--msaa` was given, the MSAA count.
pub fn apply(renderer: &mut opensh_render::Renderer, g: &GraphicsOptions, msaa: bool) {
    if msaa {
        renderer.set_msaa_samples(g.anti_aliasing.samples());
    }
    renderer.set_graphics(renderer_graphics(g));
    renderer.set_shadow_settings(shadow_settings(g.shadows));
    renderer.set_bloom_settings(bloom_settings(g.bloom));
    let mut weather = renderer.weather_settings();
    weather.clouds = g.clouds;
    weather.distant_rain = g.distant_rain;
    renderer.set_weather_settings(weather);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn options_map_to_renderer_settings() {
        let mut g = GraphicsOptions::default();
        let d = renderer_graphics(&g);
        assert!(!d.needs_compose(), "the defaults draw directly");
        assert_eq!(d.anisotropy, 16);
        assert!(d.crisp_text && d.sharpen == 0.0);
        g.sharpen = 50;
        assert_eq!(renderer_graphics(&g).sharpen, 0.5);
        assert_eq!(d.surface_detail, 0.0);
        g.surface_detail = true;
        assert_eq!(renderer_graphics(&g).surface_detail, 1.0);
        assert_eq!(d.reflections, opensh_render::Reflections::High);
        g.anti_aliasing = AntiAliasing::Fxaa;
        g.render_scale = 75;
        let r = renderer_graphics(&g);
        assert_eq!((r.post_aa, r.render_scale), (PostAa::Fxaa, 0.75));
        assert_eq!(d.post_aa, PostAa::Off);
        assert!(!d.temporal() && d.motion_blur == 0.0);
        g.anti_aliasing = AntiAliasing::Taa;
        g.motion_blur = true;
        g.upscaling = opensh_render::Upscaling::Performance;
        let t = renderer_graphics(&g);
        assert_eq!((t.post_aa, t.motion_blur), (PostAa::Taa, 1.0));
        assert_eq!(t.upscaling, opensh_render::Upscaling::Performance);
        assert_eq!(shadow_settings(ShadowQuality::Off).cascades, 0);
        assert_eq!(
            shadow_settings(ShadowQuality::High),
            ShadowSettings::default()
        );
        assert!(shadow_settings(ShadowQuality::Low).resolution < 2048);
        assert!(!bloom_settings(false).enabled());
        assert_eq!(frame_interval(&g), None);
        g.frame_cap = 50;
        assert_eq!(frame_interval(&g), Some(Duration::from_millis(20)));
        let v = VideoSettings {
            vsync: true,
            ..Default::default()
        };
        assert_eq!(vsync(&v), VSync::On);
        assert!((outside_fov(&g).to_degrees() - 50.0).abs() < 1e-4);
    }
}
