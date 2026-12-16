//! Patrol-save of the sky clock and the light by place (ADR 0021; `crate::save`).
//!
//! Saved: the cloud cover (the weather changes it), the light at the last update, the
//! update bucket (so the next recompute falls on the same tick) and the debug panel's
//! clock shift; the light by place of that update (`place::PlaceLights`: its bucket and
//! cells, worked out where the units were at the update's first tick, so a restored state
//! cannot rebuild them).
//!
//! Left out: the start instant and the frame origin (set by the mission loader).

use opensh_save::persist::{join, load_option_with, save_option};
use opensh_save::{DocSection, Persist, SaveError, persist_struct};

use super::place::{PlaceLights, PlaceSky};
use super::*;

persist_struct!(Light {
    sun_elevation_deg,
    moon_elevation_deg,
    moon_illuminated,
    lux,
    daylight,
});
persist_struct!(PlaceSky {
    light,
    sun_azimuth_deg,
    moon_azimuth_deg,
    moon_zenith_lux,
    cover,
});
persist_struct!(PlaceLights {
    bucket,
    cells [vec ([0, 0], unlit_place())],
});

/// The value a saved light loads into.
fn unlit() -> Light {
    Light {
        sun_elevation_deg: 0.0,
        moon_elevation_deg: 0.0,
        moon_illuminated: 0.0,
        lux: 0.0,
        daylight: 0.0,
    }
}

/// The value a saved place's sky loads into.
fn unlit_place() -> PlaceSky {
    PlaceSky {
        light: unlit(),
        sun_azimuth_deg: 0.0,
        moon_azimuth_deg: 0.0,
        moon_zenith_lux: 0.0,
        cover: 0.0,
    }
}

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
        load_option_with(s, &k("light"), &mut self.light, unlit)?;
        self.bucket.load(s, &k("bucket"))?;
        // Saves from before the debug clock lack it (0).
        if s.get(&k("shift_s")).is_some() {
            self.shift_s.load(s, &k("shift_s"))?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use glam::DVec3;
    use opensh_core::coords::GeoPos;

    use super::*;
    use crate::physics::ShipParams;
    use crate::save::round_trip;
    use crate::state::{Body, ClassParams, Side, UnitClass, UnitKind};
    use crate::time::Tick;

    fn clock() -> SkyClock {
        let start = UtcDateTime::new(1941, 6, 1, 21, 0, 0.0)
            .unwrap()
            .julian_day();
        SkyClock::new(
            start,
            WorldPos::from_geo(GeoPos::new(-20.0, 50.0, 0.0)),
            0.3,
        )
    }

    #[test]
    fn the_light_by_place_round_trips_mid_update() {
        let mut st = SimState::new(3);
        let class = st.add_class(UnitClass {
            name: "TestShip".into(),
            model: String::new(),
            params: ClassParams::Ship(ShipParams::default()),
        });
        let ids: Vec<_> = [0.0, 12_000.0]
            .into_iter()
            .map(|x| {
                let body = Body {
                    position: DVec3::new(x, 0.0, -3_000.0),
                    ..Body::default()
                };
                st.spawn("Ship", UnitKind::Ship, Side::Allies, class, false, body)
            })
            .collect();
        st.sensors.sky = Some(clock());
        let step = UPDATE_SECONDS * u64::from(TICKS_PER_SECOND);
        st.tick = Tick(3 * step);
        update(&mut st);
        assert_eq!(st.sensors.places.cells.len(), 2);
        // Mid-update, one ship has moved on into a third cell: the cells stay those of the
        // update's first tick, which the restored state cannot work out again.
        st.tick = Tick(3 * step + step / 2);
        st.bodies[ids[1].index()].position.x = 30_000.0;
        // The rebuilt scenario's table: the rows and a sky clock, no light by place yet.
        let mut fresh = st.sensors.clone();
        fresh.sky = Some(clock());
        fresh.places = PlaceLights::default();
        assert_eq!(round_trip(&st.sensors, &mut fresh).unwrap(), None);
        assert_eq!(fresh.places.bucket, Some(3));
        assert_eq!(fresh.places.cells.len(), 2);
    }
}
