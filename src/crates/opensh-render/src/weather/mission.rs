use super::*;

impl Weather {
    /// A named weather (wind along the engine's −Z, "north").
    pub fn preset(p: WeatherPreset) -> Self {
        let base = Self {
            cloud_cover: 0.0,
            cloud_kind: CloudKind::Broken,
            cloud_mix: 0.0,
            cloud_base_m: CloudKind::Broken.base_m(),
            visibility_m: FOG_LEVEL_VISIBILITY_M[0],
            fog_height_m: HAZE_HEIGHT_M,
            precipitation: PrecipitationKind::None,
            precipitation_intensity: 0.0,
            wetness: 0.0,
            wind: Vec3::new(0.0, 0.0, -5.0),
            time_s: 0.0,
            origin: DVec2::ZERO,
            rain_drops: None,
        };
        let deck = |kind: CloudKind, cover: f32, w: Self| Self {
            cloud_cover: cover,
            cloud_kind: kind,
            cloud_base_m: kind.base_m(),
            ..w
        };
        match p {
            WeatherPreset::Clear => base,
            WeatherPreset::Partly => deck(CloudKind::Broken, 0.5, base),
            WeatherPreset::Overcast => deck(CloudKind::Overcast, 1.0, base),
            WeatherPreset::Fog => Self {
                visibility_m: FOG_LEVEL_VISIBILITY_M[3],
                fog_height_m: SEA_FOG_HEIGHT_M,
                wind: Vec3::new(0.0, 0.0, -2.0),
                ..deck(CloudKind::Overcast, 0.6, base)
            },
            WeatherPreset::Rain => Self {
                precipitation: PrecipitationKind::Rain,
                precipitation_intensity: 0.5,
                wetness: 0.8,
                wind: Vec3::new(0.0, 0.0, -8.0),
                ..deck(CloudKind::Overcast, 1.0, base)
            },
            WeatherPreset::Storm => Self {
                visibility_m: FOG_LEVEL_VISIBILITY_M[1],
                fog_height_m: SEA_FOG_HEIGHT_M,
                precipitation: PrecipitationKind::Rain,
                precipitation_intensity: 1.0,
                wetness: 1.0,
                wind: Vec3::new(0.0, 0.0, -15.0),
                ..deck(CloudKind::Storm, 1.0, base)
            },
            WeatherPreset::Snow => Self {
                precipitation: PrecipitationKind::Snow,
                precipitation_intensity: 0.5,
                wind: Vec3::new(0.0, 0.0, -6.0),
                ..deck(CloudKind::Overcast, 1.0, base)
            },
        }
    }

    /// The weather a mission starts with (`notes/formats/mis/README.md`; mapping and confidence in
    /// `documentation/rendering/weather.md`, "Weather and night"). Out-of-range levels are clamped.
    /// Precipitation always comes from a deck: with `Precip` > 0 the cover is at least 0.85,
    /// overcast for medium and a storm deck for heavy. Rain in every sea and month, the Arctic
    /// included (no snow in any set).
    pub fn from_mission(m: &MissionWeather) -> Self {
        let level = |v: i64, n: usize| v.clamp(0, n as i64 - 1) as usize;
        let fog = level(m.fog, FOG_LEVEL_VISIBILITY_M.len());
        let clouds = level(m.clouds, CLOUD_LEVEL_COVER.len());
        let precip = level(m.precip, PRECIP_LEVEL_INTENSITY.len());
        let mut cover = CLOUD_LEVEL_COVER[clouds];
        let mut kind = if clouds >= 2 {
            CloudKind::Overcast
        } else {
            CloudKind::Broken
        };
        let intensity = PRECIP_LEVEL_INTENSITY[precip];
        let mut precipitation = PrecipitationKind::None;
        if precip > 0 {
            cover = cover.max(0.85);
            kind = if precip >= 2 {
                CloudKind::Storm
            } else {
                CloudKind::Overcast
            };
            // Rain in every sea and month (no snow in any set).
            precipitation = PrecipitationKind::Rain;
        }
        let speed = if m.wind_speed.is_finite() {
            m.wind_speed.max(0.0) as f32
        } else {
            0.0
        };
        // The heading is where the wind comes from.
        let heading = if m.wind_heading_deg.is_finite() {
            (m.wind_heading_deg + 180.0).to_radians() as f32
        } else {
            std::f32::consts::PI
        };
        Self {
            cloud_cover: cover,
            cloud_kind: kind,
            cloud_mix: 0.0,
            cloud_base_m: kind.base_m(),
            visibility_m: FOG_LEVEL_VISIBILITY_M[fog],
            fog_height_m: if fog == 0 {
                HAZE_HEIGHT_M
            } else {
                SEA_FOG_HEIGHT_M
            },
            precipitation,
            precipitation_intensity: intensity,
            wetness: if precipitation == PrecipitationKind::Rain {
                0.5 + 0.5 * intensity
            } else {
                0.0
            },
            wind: Vec3::new(heading.sin(), 0.0, -heading.cos()) * speed,
            time_s: 0.0,
            origin: DVec2::ZERO,
            rain_drops: None,
        }
    }

    /// Extinction coefficients at sea level (1/m) of the fog/haze, the precipitation and
    /// the wind's spray, each over the clear air's own.
    /// (`opensh_core::visibility::extinctions`, the simulation's too.)
    pub(super) fn extinctions(&self) -> (f32, f32, f32) {
        let (f, p, s) = visibility::extinctions(
            f64::from(self.visibility_m),
            self.core_precipitation(),
            f64::from(self.precipitation_intensity),
            f64::from(self.wind.x.hypot(self.wind.z)),
        );
        (f as f32, p as f32, s as f32)
    }

    fn core_precipitation(&self) -> visibility::Precipitation {
        match self.precipitation {
            PrecipitationKind::None => visibility::Precipitation::None,
            PrecipitationKind::Rain => visibility::Precipitation::Rain,
            PrecipitationKind::Snow => visibility::Precipitation::Snow,
        }
    }

    /// The visibility at sea level from everything together (m): what the simulation's
    /// visual sensors use (`opensh_core::visibility::effective_visibility_m`), so the
    /// picture and detection agree.
    pub fn effective_visibility_m(&self) -> f32 {
        visibility::effective_visibility_m(
            f64::from(self.visibility_m),
            self.core_precipitation(),
            f64::from(self.precipitation_intensity),
            f64::from(self.wind.x.hypot(self.wind.z)),
        ) as f32
    }

    /// Mean transmittance of the deck for direct light (0 under a full thick deck).
    pub fn mean_cloud_transmittance(&self) -> f32 {
        let cover = self.cloud_cover.clamp(0.0, 1.0);
        1.0 - cover * (1.0 - (-self.cloud_optical_depth()).exp())
    }

    /// The deck's optical depth, blended by [`Weather::cloud_mix`].
    pub fn cloud_optical_depth(&self) -> f32 {
        let (a, b) = (self.cloud_kind, self.cloud_kind.heavier());
        let t = self.cloud_mix.clamp(0.0, 1.0);
        a.optical_depth() + (b.optical_depth() - a.optical_depth()) * t
    }

    /// The overcast texture's share of the deck (0 broken texture, 1 overcast), blended
    /// by [`Weather::cloud_mix`].
    pub fn overcast_blend(&self) -> f32 {
        let of = |k: CloudKind| if k == CloudKind::Broken { 0.0 } else { 1.0 };
        let (a, b) = (of(self.cloud_kind), of(self.cloud_kind.heavier()));
        a + (b - a) * self.cloud_mix.clamp(0.0, 1.0)
    }

    /// The storm deck's share of the deck (0 broken or overcast, 1 storm), blended by
    /// [`Weather::cloud_mix`]: the volumetric layer's towers.
    pub fn storm_blend(&self) -> f32 {
        let of = |k: CloudKind| if k == CloudKind::Storm { 1.0 } else { 0.0 };
        let (a, b) = (of(self.cloud_kind), of(self.cloud_kind.heavier()));
        a + (b - a) * self.cloud_mix.clamp(0.0, 1.0)
    }

    /// The deck of a continuous `deck` value (0 broken, 1 overcast, 2 storm): the kind and
    /// the blend towards the next ([`Weather::cloud_mix`]).
    pub fn deck_of(deck: f32) -> (CloudKind, f32) {
        let d = if deck.is_finite() {
            deck.clamp(0.0, 2.0)
        } else {
            0.0
        };
        if d >= 2.0 {
            (CloudKind::Storm, 0.0)
        } else if d >= 1.0 {
            (CloudKind::Overcast, d - 1.0)
        } else {
            (CloudKind::Broken, d)
        }
    }
}

/// Depth of the spray layer (m; its visibility is `opensh_core::visibility`'s
/// `SPRAY_VISIBILITY_M`). *Guess.*
pub(super) const SPRAY_HEIGHT_M: f32 = 25.0;
