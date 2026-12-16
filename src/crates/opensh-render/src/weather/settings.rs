use super::*;

/// How the clouds are drawn (a graphics option of our own; `documentation/rendering/
/// clouds.md`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CloudQuality {
    /// No clouds (no deck, no cloud shadows).
    Off,
    /// The 2.5D deck on a sphere shell at the cloud base (`weather.md`, "Shading").
    #[default]
    Flat,
    /// The main view's sky shows a ray-marched cloud layer over the same cloud map
    /// (`pass::clouds`); reflections, shadows and the light under the clouds keep the deck.
    Volumetric,
}

impl CloudQuality {
    /// Any clouds are drawn.
    pub fn on(self) -> bool {
        self != Self::Off
    }
}

impl FromStr for CloudQuality {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Ok(match s.to_ascii_lowercase().as_str() {
            "off" | "none" => Self::Off,
            "flat" | "deck" => Self::Flat,
            "volumetric" | "volume" => Self::Volumetric,
            _ => return Err(format!("unknown clouds {s:?}: off, flat or volumetric")),
        })
    }
}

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
    /// Thicken and thin the fog by position (the fog patches, [`Weather::fog_patches`]);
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
