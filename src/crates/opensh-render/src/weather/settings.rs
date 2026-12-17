/// How the clouds are drawn (`opensh_gfx::options::CloudQuality`).
pub use opensh_gfx::options::CloudQuality;

/// Quality and on/off switches for the weather's costs (`Renderer::set_weather_settings`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WeatherSettings {
    /// How the clouds (sky, reflections) and their shadows are drawn.
    pub clouds: CloudQuality,
    /// Particle count multiplier for rain and snow (0 = no particles; 1 = default).
    pub precipitation_density: f32,
    /// Rain rings on the sea.
    pub rain_ripples: bool,
    /// Draw the stars.
    pub stars: bool,
    /// Thicken and thin the fog by position (the fog patches, [`super::Weather::fog_patches`]);
    /// off: the weather's fog everywhere.
    pub fog_patches: bool,
}

impl Default for WeatherSettings {
    fn default() -> Self {
        Self {
            clouds: CloudQuality::Flat,
            precipitation_density: 1.0,
            rain_ripples: true,
            stars: true,
            fog_patches: true,
        }
    }
}

impl WeatherSettings {
    /// The cheap path: the flat cloud deck, no particles, ripples, stars or fog patches
    /// (an even fog and the light stay).
    pub const LOW: Self = Self {
        clouds: CloudQuality::Flat,
        precipitation_density: 0.0,
        rain_ripples: false,
        stars: false,
        fog_patches: false,
    };

    pub(super) fn sanitized(self) -> Self {
        Self {
            precipitation_density: if self.precipitation_density.is_finite() {
                self.precipitation_density.clamp(0.0, 4.0)
            } else {
                1.0
            },
            ..self
        }
    }
}
