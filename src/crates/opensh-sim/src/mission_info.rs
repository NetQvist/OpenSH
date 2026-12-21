//! What the game and its presentation crates (the maps, the HUD clock, the sky) need to know
//! about the mission besides the simulation state: its start by the mission clock and the
//! frame's origin on the globe.

use opensh_core::astro::{JulianDay, UtcDateTime};

use crate::mission::{Scenario, shift_hours};

/// What the game needs to know about the mission besides the simulation state.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MissionInfo {
    /// Mission start by the mission clock (the log's and the rules'; the HUD shows it moved by
    /// the boat's zone): UTC + [`Self::clock_offset_h`].
    pub start: UtcDateTime,
    /// Latitude and longitude (degrees) of the mission frame's origin.
    pub origin_lat_lon: (f64, f64),
    /// Hours the mission clock runs ahead of UTC (a mission file's nautical time zone,
    /// `crate::mission::clock_zone_hours`; 0 for built-in scenarios and patrols).
    pub clock_offset_h: i32,
}

/// A scenario whose start is no calendar time.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
#[error("invalid mission start {0:?}")]
pub struct InvalidStart(pub (i32, u32, u32, u32, u32, u32));

impl MissionInfo {
    /// From a loaded scenario.
    pub fn of(scenario: &Scenario) -> Result<Self, InvalidStart> {
        let (y, mo, d, h, mi, s) = shift_hours(scenario.start_utc, scenario.clock_offset_h);
        let narrow = |v: u32| u8::try_from(v).unwrap_or(u8::MAX);
        let start = UtcDateTime::new(y, narrow(mo), narrow(d), narrow(h), narrow(mi), s as f64)
            .ok_or(InvalidStart(scenario.start_utc))?;
        Ok(Self {
            start,
            origin_lat_lon: scenario.origin_lat_lon,
            clock_offset_h: scenario.clock_offset_h,
        })
    }

    /// The mission clock (the log's and the rules'; the HUD shows it moved by the boat's
    /// zone) `seconds` after the start.
    pub fn time_at(&self, seconds: f64) -> UtcDateTime {
        self.start
            .julian_day()
            .add_seconds(seconds.floor() as i64)
            .to_utc()
    }

    /// The Julian Day (UT, for the sun and moon) `seconds` after the start.
    pub fn julian_at(&self, seconds: f64) -> JulianDay {
        self.start
            .julian_day()
            .add_seconds(seconds.floor() as i64 - i64::from(self.clock_offset_h) * 3600)
    }

    /// The clock's label in the state dump: `UTC`, or `UTC-1` for a zone's local time.
    pub fn clock_label(&self) -> String {
        match self.clock_offset_h {
            0 => "UTC".to_string(),
            h => format!("UTC{h:+}"),
        }
    }

    /// The start date as `YYYYMMDD` (for unit equipment dates).
    pub fn date_yyyymmdd(&self) -> u32 {
        let s = self.start;
        (s.year.max(0) as u32) * 10_000 + u32::from(s.month) * 100 + u32::from(s.day)
    }
}
