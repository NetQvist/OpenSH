//! Debug-held weather (`documentation/game/debug-panel.md`): values set from the debug
//! panel through [`crate::debug::DebugCommand::HoldWeather`] that the weather keeps until
//! released. While held, the conditions are pinned to them at once (no bounded rates, no
//! fronts by position), so the renderer, the sensors and the sound can be checked at any
//! value; the natural weather keeps drawing its targets underneath (silently), and on
//! release the conditions move from the held values back to them at the usual rates.

use opensh_core::visibility::{self, Precipitation};

use super::{Conditions, deck_of};
use crate::mission::Weather as Levels;
use crate::sensors::daylight;

/// Strongest wind the debug panel may hold (m/s): above the data's 15 m/s
/// ([`super::MAX_WIND`]), to test the sea and the sound past the natural range.
pub const DEBUG_MAX_WIND: f64 = 20.0;

/// Weather values held by the debug panel.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct HeldWeather {
    /// Fog level 0..3 (the mission's `Fog`).
    pub fog: i64,
    /// Cloud level 0..2 (clear, partly, overcast).
    pub clouds: i64,
    /// Precipitation level 0..2 (none, light, heavy).
    pub precip: i64,
    /// Snow instead of rain (anywhere, any month).
    pub snow: bool,
    /// Wind speed (m/s, 0..[`DEBUG_MAX_WIND`]).
    pub wind_speed: f64,
    /// Wind heading (compass degrees, the mission's convention).
    pub wind_heading_deg: f64,
}

impl HeldWeather {
    /// The values in range (levels clamped, wind 0..[`DEBUG_MAX_WIND`], heading 0..360).
    pub fn clean(self) -> Self {
        let wind = if self.wind_speed.is_finite() {
            self.wind_speed.clamp(0.0, DEBUG_MAX_WIND)
        } else {
            0.0
        };
        let heading = if self.wind_heading_deg.is_finite() {
            self.wind_heading_deg.rem_euclid(360.0)
        } else {
            0.0
        };
        Self {
            fog: self.fog.clamp(0, 3),
            clouds: self.clouds.clamp(0, 2),
            precip: self.precip.clamp(0, 2),
            snow: self.snow,
            wind_speed: wind,
            wind_heading_deg: heading,
        }
    }

    /// The nearest held values of the conditions `c` (the panel's start from the natural
    /// weather), with snow as `precipitation` says.
    pub fn of_conditions(c: &Conditions, precipitation: Precipitation) -> Self {
        let l = super::levels_of(c);
        Self {
            fog: l.fog,
            clouds: l.clouds,
            precip: l.precip,
            snow: precipitation == Precipitation::Snow,
            wind_speed: c.wind_speed.round(),
            wind_heading_deg: c.wind_heading_deg.round(),
        }
        .clean()
    }

    /// The conditions settled at these values (the sea fully grown to the wind).
    pub fn conditions(&self) -> Conditions {
        let h = self.clean();
        Conditions {
            fog_visibility_m: visibility::fog_level_visibility(h.fog),
            cloud_cover: daylight::cloud_cover(h.clouds, h.precip),
            deck: deck_of(h.clouds, h.precip),
            precip_intensity: visibility::precip_level_intensity(h.precip),
            wind_speed: h.wind_speed,
            wind_heading_deg: h.wind_heading_deg,
            sea_wind_speed: h.wind_speed,
            sea_wind_heading_deg: h.wind_heading_deg,
        }
    }

    /// What falls at these values.
    pub fn precipitation(&self) -> Precipitation {
        match (self.precip > 0, self.snow) {
            (false, _) => Precipitation::None,
            (true, true) => Precipitation::Snow,
            (true, false) => Precipitation::Rain,
        }
    }

    /// The mission levels nearest these values (the wind capped at the data's range).
    pub fn levels(&self) -> Levels {
        let h = self.clean();
        Levels {
            fog: h.fog,
            clouds: h.clouds,
            precip: h.precip,
            wind_speed: h.wind_speed,
            wind_heading_deg: h.wind_heading_deg,
        }
    }
}

opensh_save::persist_struct!(HeldWeather {
    fog,
    clouds,
    precip,
    snow,
    wind_speed,
    wind_heading_deg,
});
