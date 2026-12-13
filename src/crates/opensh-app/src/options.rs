//! Renderer options from command-line values.

use opensh_render::{
    BackendChoice, BloomSettings, ContextOptions, GraphicsSettings, RendererOptions, ShadowSettings,
};

/// Renderer options for the chosen backend and MSAA count (adapter fallback allowed, default
/// shadows and bloom). Override fields with struct update syntax.
pub fn renderer_options(backend: BackendChoice, msaa_samples: u32) -> RendererOptions {
    RendererOptions {
        context: ContextOptions {
            backend,
            allow_fallback: true,
        },
        msaa_samples,
        shadows: ShadowSettings::default(),
        bloom: BloomSettings::default(),
        graphics: GraphicsSettings::default(),
    }
}

/// Bloom settings with the given strength (negative values count as off).
pub fn bloom_with_strength(strength: f32) -> BloomSettings {
    BloomSettings {
        strength: strength.max(0.0),
        ..BloomSettings::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn options_carry_the_flags() {
        let o = renderer_options(BackendChoice::default(), 1);
        assert_eq!(o.msaa_samples, 1);
        assert!(o.context.allow_fallback);
        assert_eq!(bloom_with_strength(-3.0).strength, 0.0);
        assert_eq!(bloom_with_strength(0.5).strength, 0.5);
    }
}
