use super::*;

/// Most snow flakes drawn around the camera (heavy snow, density 1). Rain:
/// [`Weather::rain_drops_drawn`].
pub(crate) const MAX_SNOW_FLAKES: f32 = 16_000.0;
/// Precipitation clock wrap (s): long enough that the repeat is never seen.
pub(super) const TIME_WRAP_S: f64 = 3600.0;
/// Clouds drift faster than the wind at the sea (wind grows with height). *Guess.*
pub(super) const CLOUD_DRIFT_FACTOR: f64 = 1.5;
/// The macro noise of the cloud map repeats every this many tiles.
pub(super) const MACRO_TILES: f64 = 4.0;

/// `Weather` block of the frame uniforms (`frame.wgsl`), 22 × vec4.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable)]
pub(crate) struct WeatherUniforms {
    /// Extinction at sea level and scale height of the fog (x, y) and precipitation (z, w).
    pub fog: [f32; 4],
    /// x, y: spray extinction and height; z: 1 = weather on (fog applied); w unused.
    pub fog2: [f32; 4],
    /// rgb: isotropic in-scattered radiance of the fog; w: share of the sun forward-
    /// scattered (single scattering albedo × mean cloud transmittance).
    pub fog_light: [f32; 4],
    /// Cover, base (m), optical depth, overcast blend (0 broken texture, 1 overcast).
    pub clouds: [f32; 4],
    /// xy: texture offset (tiles), z: 1 / tile size (1/m), w: 1 = clouds drawn.
    pub cloud_map: [f32; 4],
    /// xy: macro noise offset (macro tiles); z: mean sun transmittance; w: the twilight
    /// glow's gain in the sky and its reflections, minus 1 ([`twilight_sky_gain`]).
    pub cloud_map2: [f32; 4],
    /// rgb: irradiance on the top of the deck (sun, sky, moon).
    pub cloud_light: [f32; 4],
    /// rgb: direct sun illuminance at the deck.
    pub cloud_sun: [f32; 4],
    /// xyz: unit direction to the moon; w: cos of its disc radius (0 = no moon).
    pub moon_dir: [f32; 4],
    /// rgb: moonlight at the ground (before clouds); w: radiance of the full disc.
    pub moon_light: [f32; 4],
    /// rgb: mean radiance of the moonlit sky; w: moon illuminance above the air (for the
    /// sky pass's moonlit atmosphere).
    pub moon_sky: [f32; 4],
    /// Celestial → world rotation columns; `stars_x.w`: star brightness (0 = off);
    /// `stars_y.w`: how much the sky pass dims the overcast sky (1 − [`OVERCAST_SKY_SEEN`] at
    /// full share, 0 for none); `stars_z.w`: how dark the sky is for the eye
    /// ([`dark_sky_visibility`]).
    pub stars_x: [f32; 4],
    pub stars_y: [f32; 4],
    pub stars_z: [f32; 4],
    /// rgb: radiance of the moonless night sky and the twilight glow; w: luminance of the
    /// sky just above the horizon, glow and clouds included (the sea glint's soft cap).
    pub night_sky: [f32; 4],
    /// Kind (0 none, 1 rain, 2 snow), intensity, wetness, clock (s, wrapped).
    pub precip: [f32; 4],
    /// xyz: wind velocity (m/s); w: rain ripple strength on the sea.
    pub wind: [f32; 4],
    /// rgb: hue of the outdoor fill light ([`fill_hue`], luminance 1); w: 1 = set.
    pub fill_tint: [f32; 4],
    /// The cloud transition wipe (`weather.wgsl` `wx_overcast_share`): x 1 = the data's
    /// mask is set ([`WeatherState::cloud_wipe_span_m`]); y, z: the unit direction the
    /// change sweeps along (x, z: with the wind); w: 1 / the mask's span (1/m).
    pub wipe: [f32; 4],
    /// The data's clear-weather cloud layer (`weather.wgsl` `wx_thin_depth`): x its share
    /// of the sky's look (0 = not drawn, [`thin_cloud_share`]); y: the fog's share
    /// ([`fog_share`]), by which the data sky's clouds fade into the fog; z: the fog
    /// banks' strength; w unused.
    pub thin: [f32; 4],
    /// The data's cloud layer on the cloud dome (`weather.wgsl` `wx_layer`, under the
    /// data's sky): x the weather type in force (its cloud texture's layer), y the share
    /// of the next type (wiped through the transition mask), z the layer's mean opacity,
    /// w 1 = drawn (the clouds' source for the sky, the sea's reflection and the shadows).
    pub layer: [f32; 4],
}

impl WeatherUniforms {
    /// Every weather term off (the frame looks as without weather).
    pub fn off() -> Self {
        let mut u = Self::zeroed();
        u.cloud_map2[2] = 1.0;
        u
    }
}

/// Cache of the moonlit sky (a sky-dome integral) by quantised moon elevation.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct MoonSkyCache {
    key: Option<i32>,
    /// Sky irradiance per unit moon illuminance above the air.
    irradiance: Vec3,
}

/// The renderer's weather state ([`crate::Renderer::set_weather`] and friends).
#[derive(Debug, Clone, Default)]
pub(crate) struct WeatherState {
    pub weather: Option<Weather>,
    pub night: Option<NightSky>,
    /// The data's horizon haze colour (sRGB, [`crate::WaterLook::haze`]): the fog takes its
    /// hue ([`haze_light`]).
    pub haze: Option<Vec3>,
    /// The data's ambient light colour (sRGB, [`crate::WaterLook::ambient`]): the outdoor
    /// fill light takes its hue ([`fill_hue`]).
    pub ambient: Option<Vec3>,
    /// The data's sunlight colour (sRGB, [`crate::WaterLook::sun`]): a low sun takes its hue
    /// ([`low_sun_hue`]).
    pub sun_light: Option<Vec3>,
    /// The data's cloud colour (sRGB, [`crate::WaterLook::clouds`]): the deck takes its hue
    /// ([`cloud_hue`]).
    pub clouds: Option<Vec3>,
    /// The mean opacity of the data's clear-weather cloud layer
    /// ([`crate::Renderer::set_cloud_layers`]); `None`: no layer.
    pub thin_clouds: Option<f32>,
    /// The mean opacity of the data's cloud texture of each weather type (0 each without
    /// it; [`crate::Renderer::set_cloud_layers`]); `None` until the layers are set.
    pub layer_means: Option<[f32; 3]>,
    pub settings: WeatherSettings,
    pub(super) moon_cache: MoonSkyCache,
    /// The last [`horizon_radiance`] by its sun direction and sky (the game changes its
    /// lighting every few simulated seconds, not every frame).
    pub(super) horizon_cache: Option<(Vec3, SkyDesc, Vec3)>,
    /// Luminance of the haze at the horizon (the fog's light, which the sea fades into; with
    /// no weather the sky just above the horizon with the night glows): the data sky's
    /// brightness reference (`data_sky`). Set by [`Self::prepare`].
    pub sky_horizon: f32,
    /// How far the wind has carried the rain and snow.
    pub(crate) rain_drift: crate::storm::RainDrift,
    /// The data's sky is drawn and sets the exposure (the renderer sets it every frame).
    pub data_sky: bool,
    /// The length (m) one repeat of the cloud map covers, from the data's cloud dome
    /// (`Renderer::set_cloud_tile`); `None`: the deck kind's own ([`CloudKind::tile_m`]).
    pub cloud_tile_m: Option<f32>,
    /// The span (m) the data's cloud transition mask is laid over
    /// (`Renderer::set_cloud_transition`); `None`: no mask, the deck blends as a whole.
    pub cloud_wipe_span_m: Option<f32>,
    /// The lightning's light this frame (`Renderer::set_lightning`; radiance, linear RGB):
    /// added to the ambient, the fog's light and the light on the deck. Zero without a
    /// flash.
    pub flash: Vec3,
    /// The light and layer of the volumetric clouds this frame (set by [`Self::prepare`]).
    pub volume: CloudVolume,
}

/// The volumetric clouds' layer and light (`pass::clouds`), from the same inputs as the
/// deck's (`documentation/rendering/clouds.md`).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(crate) struct CloudVolume {
    /// Unit direction towards the light on the layer: the sun, or the moon when it gives
    /// more light at the layer.
    pub light_dir: Vec3,
    /// That light's illuminance at the layer (linear), in the hue of the data's cloud
    /// colour and scaled as the overcast deck's light ([`OVERCAST_DECK_RADIANCE`]).
    pub light: Vec3,
    /// Thickness of the layer from the cloud base (m; [`CloudKind::thickness_m`]).
    pub thickness_m: f32,
    /// Extinction of the densest cloud (1/m; [`CLOUD_EXTINCTION_SCALE`]).
    pub extinction: f32,
    /// The storm deck's share of the layer's shape (0 … 1; [`Weather::storm_blend`]).
    pub storm: f32,
}

/// The layer's full-density extinction over its mean (optical depth / thickness): the
/// eroded clouds fill about a third of a column on average, so a column through them then
/// has about the deck kind's optical depth. *Our fit* (stills against the flat deck).
pub(super) const CLOUD_EXTINCTION_SCALE: f32 = 3.0;

impl CloudKind {
    /// Thickness of the volumetric layer above the base in metres. *Our fit* within the
    /// usual ranges (fair cumulus about 1 km, stratus under 1 km, nimbostratus 2 km and
    /// more).
    pub fn thickness_m(self) -> f32 {
        match self {
            Self::Broken => 1500.0,
            Self::Overcast => 900.0,
            Self::Storm => 2000.0,
        }
    }
}

impl Weather {
    /// The volumetric layer's thickness, blended by [`Weather::cloud_mix`].
    pub fn cloud_thickness_m(&self) -> f32 {
        let (a, b) = (self.cloud_kind, self.cloud_kind.heavier());
        let t = self.cloud_mix.clamp(0.0, 1.0);
        a.thickness_m() + (b.thickness_m() - a.thickness_m()) * t
    }
}

impl WeatherState {
    pub fn set_settings(&mut self, s: WeatherSettings) {
        self.settings = s.sanitized();
    }

    /// Precipitation particles to draw this frame.
    pub fn particle_count(&self) -> u32 {
        let Some(w) = &self.weather else { return 0 };
        let max = match w.precipitation {
            PrecipitationKind::None => return 0,
            PrecipitationKind::Rain => {
                return w.rain_drops_drawn(self.settings.precipitation_density);
            }
            PrecipitationKind::Snow => MAX_SNOW_FLAKES,
        };
        let i = w.precipitation_intensity.clamp(0.0, 1.0);
        (max * i * self.settings.precipitation_density).round() as u32
    }

    /// Drops of the distant rain drawn behind the near ones this frame
    /// ([`WeatherSettings::distant_rain`]; 0 without rain).
    pub fn distant_drops(&self) -> u32 {
        if !self.settings.distant_rain {
            return 0;
        }
        let Some(w) = self
            .weather
            .as_ref()
            .filter(|w| w.precipitation == PrecipitationKind::Rain)
        else {
            return 0;
        };
        let strength = w.precipitation_intensity.clamp(0.0, 1.0);
        let density = self.settings.precipitation_density.min(1.0);
        (DISTANT_RAIN_DROPS as f32 * strength * density).round() as u32
    }

    /// Rain splash instances and their strength (0 … 1) this frame: rain only, by its
    /// intensity and the precipitation density setting (`crate::storm`).
    pub fn splashes(&self) -> (u32, f32) {
        let Some(w) = self
            .weather
            .as_ref()
            .filter(|w| w.precipitation == PrecipitationKind::Rain)
        else {
            return (0, 0.0);
        };
        let i = w.precipitation_intensity.clamp(0.0, 1.0);
        let n = (crate::storm::MAX_SPLASHES * i * self.settings.precipitation_density).round();
        (n as u32, i.sqrt())
    }

    /// The lighting under this weather and night sky, and the uniform block.
    pub fn prepare(&mut self, lighting: &Lighting) -> (Lighting, WeatherUniforms) {
        if let Some(w) = &self.weather {
            let wind = Vec2::new(w.wind.x, w.wind.z).as_dvec2();
            self.rain_drift.step(w.time_s, wind);
        }
        let night = self.night;
        let moon_sky_per_unit = night.map_or(Vec3::ZERO, |n| self.moon_sky(n.moon_direction));
        let horizon_clear = self.horizon_clear(lighting);
        let mut lit = *lighting;
        if let Some(c) = self.sun_light {
            lit.sun_color = low_sun_hue(lit.sun_color, lit.direction_to_sun, c);
        }
        let (l, mut u, volume) = prepare_with_volume(
            &lit,
            self.weather.as_ref(),
            night.as_ref(),
            moon_sky_per_unit,
            self.haze.map(|color| Haze {
                color,
                data_sky: self.data_sky,
            }),
            horizon_clear,
            (self.cloud_tile_m, self.thin_clouds, self.clouds),
        );
        self.volume = volume;
        if let Some(hue) = self.ambient.and_then(fill_hue) {
            u.fill_tint = hue.extend(1.0).to_array();
        }
        let mut l = l;
        if let (Some(span), Some(w)) = (self.cloud_wipe_span_m, self.weather.as_ref())
            && span > 0.0
            && u.cloud_map[3] > 0.5
        {
            let dir = Vec2::new(w.wind.x, w.wind.z)
                .try_normalize()
                .unwrap_or(Vec2::X);
            u.wipe = [1.0, dir.x, dir.y, 1.0 / span];
        }
        if self.flash.max_element() > 0.0 && self.weather.is_some() {
            add_flash(&mut l, &mut u, self.flash);
        }
        let haze = luminance(Vec3::new(u.fog_light[0], u.fog_light[1], u.fog_light[2]));
        self.sky_horizon = if haze > 0.0 {
            haze
        } else if u.night_sky[3] > 0.0 {
            let glow = luminance(Vec3::new(u.night_sky[0], u.night_sky[1], u.night_sky[2]));
            u.night_sky[3] + glow * u.cloud_map2[3].max(0.0)
        } else {
            luminance(horizon_clear)
        };
        let s = self.settings;
        if !s.clouds.on() {
            u.cloud_map[3] = 0.0;
            u.thin[0] = 0.0;
            u.thin[2] = 0.0;
        }
        if !s.stars {
            u.stars_x[3] = 0.0;
        }
        if !s.rain_ripples {
            u.wind[3] = 0.0;
        }
        (l, u)
    }

    /// The clear sky just above the horizon ([`horizon_radiance`], cached), or the plain
    /// background's colour.
    fn horizon_clear(&mut self, lighting: &Lighting) -> Vec3 {
        let Background::Sky(desc) = lighting.background else {
            return lighting.sky_color;
        };
        let sun = lighting.direction_to_sun.try_normalize().unwrap_or(Vec3::Y);
        match self.horizon_cache {
            Some((s, d, h)) if s == sun && d == desc => h,
            _ => {
                let h = horizon_radiance(sun, &desc);
                self.horizon_cache = Some((sun, desc, h));
                h
            }
        }
    }

    fn moon_sky(&mut self, moon: Vec3) -> Vec3 {
        let elevation = moon.y.clamp(-1.0, 1.0).asin().to_degrees();
        let key = (elevation * 4.0).round() as i32;
        if self.moon_cache.key != Some(key) {
            let dir = sky::sun_direction(0.0, key as f32 / 4.0);
            let unit = SkyDesc {
                sun_illuminance: Vec3::ONE,
                ..SkyDesc::default()
            };
            self.moon_cache = MoonSkyCache {
                key: Some(key),
                irradiance: sky::sky_irradiance(MIN_ALTITUDE, dir, &unit),
            };
        }
        self.moon_cache.irradiance
    }
}

/// How much brighter than the light it adds the deck looks in a flash (the flash lights
/// the deck from inside and below). *Our choice* (no observation of the original's
/// lightning; the data's light has no strength in these units).
pub(super) const FLASH_DECK_GAIN: f32 = 2.0;
