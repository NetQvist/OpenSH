//! Patrol-save of the sky clock (ADR 0021; `crate::save`).
//!
//! Saved: the cloud cover (the weather changes it), the light at the last update, the
//! update bucket (so the next recompute falls on the same tick) and the debug panel's
//! clock shift.
//!
//! Left out: the start instant and the frame origin (set by the mission loader).

use opensh_save::persist::{join, load_option_with, save_option};
use opensh_save::{DocSection, Persist, SaveError, persist_struct};

use super::*;

persist_struct!(Light {
    sun_elevation_deg,
    moon_elevation_deg,
    moon_illuminated,
    lux,
    daylight,
});

impl Persist for SkyClock {
    fn save(&self, s: &mut DocSection, key: &str) {
        let k = |f: &str| join(key, f);
        self.cloud_cover.save(s, &k("cloud_cover"));
        save_option(s, &k("light"), &self.light);
        self.bucket.save(s, &k("bucket"));
        self.shift_s.save(s, &k("shift_s"));
    }

    fn load(&mut self, s: &DocSection, key: &str) -> Result<(), SaveError> {
        let k = |f: &str| join(key, f);
        self.cloud_cover.load(s, &k("cloud_cover"))?;
        load_option_with(s, &k("light"), &mut self.light, || Light {
            sun_elevation_deg: 0.0,
            moon_elevation_deg: 0.0,
            moon_illuminated: 0.0,
            lux: 0.0,
            daylight: 0.0,
        })?;
        self.bucket.load(s, &k("bucket"))?;
        // Saves from before the debug clock lack it (0).
        if s.get(&k("shift_s")).is_some() {
            self.shift_s.load(s, &k("shift_s"))?;
        }
        Ok(())
    }
}
