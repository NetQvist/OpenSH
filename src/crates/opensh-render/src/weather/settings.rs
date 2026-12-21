/// How the clouds are drawn (`opensh_gfx::options::CloudQuality`).
pub use opensh_gfx::options::CloudQuality;

/// Quality and on/off switches for the weather's costs (`Renderer::set_weather_settings`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WeatherSettings {
    /// How the clouds (sky, reflections) and their shadows are drawn.
    pub clouds: CloudQuality,
    /// Particle count multiplier for rain and snow (0 = no particles; 1 = default).
    pub precipitation_density: f32,
    /// The distant rain behind the drops round the eye (`Weather::rain_drops_drawn` of
    /// them): thousands of faint streaks, so rain fills the picture.
    pub distant_rain: bool,
    /// Rain rings on the sea.
    pub rain_ripples: bool,
    /// Draw the stars.
    pub stars: bool,
}

impl Default for WeatherSettings {
    fn default() -> Self {
        Self {
            clouds: CloudQuality::Flat,
            precipitation_density: 1.0,
            distant_rain: true,
            rain_ripples: true,
            stars: true,
        }
    }
}

impl WeatherSettings {
    /// The cheap path: the flat cloud deck, no particles, ripples or stars
    /// (the fog and the light stay).
    pub const LOW: Self = Self {
        clouds: CloudQuality::Flat,
        precipitation_density: 0.0,
        distant_rain: false,
        rain_ripples: false,
        stars: false,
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
