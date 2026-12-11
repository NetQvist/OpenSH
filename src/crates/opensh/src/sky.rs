//! Sun and sky from the mission's date, time and place (`opensh-core::astro`) as render
//! lighting (`Lighting::daylight`, one atmosphere model).
//!
//! The mission frame's origin stands in for the observer: across the few tens of
//! kilometres of a tactical scene the sun moves by a fraction of a degree. The lighting is
//! cached and recomputed when the sun has moved (every [`UPDATE_SECONDS`] of simulated
//! time), since `daylight` integrates the sky dome.

use opensh_core::astro::{Observer, Refraction, sky_state};
use opensh_render::Lighting;
use opensh_render::sky::SkyDesc;

use crate::session::MissionInfo;

/// Simulated seconds between lighting updates.
pub const UPDATE_SECONDS: f64 = 10.0;

/// Cached lighting for the mission's sun.
#[derive(Debug, Clone)]
pub struct SunClock {
    info: MissionInfo,
    bucket: Option<i64>,
    lighting: Lighting,
    elevation_deg: f64,
}

impl SunClock {
    /// For a mission.
    pub fn new(info: MissionInfo) -> Self {
        Self {
            info,
            bucket: None,
            lighting: Lighting::default(),
            elevation_deg: 0.0,
        }
    }

    /// Lighting `seconds` after the mission start.
    pub fn lighting(&mut self, seconds: f64) -> Lighting {
        let bucket = (seconds / UPDATE_SECONDS).floor() as i64;
        if self.bucket != Some(bucket) {
            self.bucket = Some(bucket);
            let (lat, lon) = self.info.origin_lat_lon;
            let sky = sky_state(
                self.info.julian_at(bucket as f64 * UPDATE_SECONDS),
                &Observer::sea_level(lat, lon),
                Refraction::Standard,
            );
            self.elevation_deg = sky.sun.elevation_deg;
            self.lighting = Lighting::daylight(sky.sun.direction(), SkyDesc::default());
        }
        self.lighting
    }

    /// Sun elevation in degrees at the last update.
    pub fn sun_elevation_deg(&self) -> f64 {
        self.elevation_deg
    }
}
