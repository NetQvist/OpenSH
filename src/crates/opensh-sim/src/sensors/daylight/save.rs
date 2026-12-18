//! Patrol-save of the sky clock and the light by place (ADR 0021; `crate::save`).
//!
//! Saved: the cloud cover (the weather changes it), the light at the last update, the
//! update bucket (so the next recompute falls on the same tick) and the debug panel's
//! clock shift; the light by place of that update (`place::PlaceLights`: its bucket and
//! cells, worked out where the units were at the update's first tick, so a restored state
//! cannot rebuild them).
//!
//! Left out: the start instant and the frame origin (set by the mission loader).
//! `PlaceLights` and its parts derive their save.

use serde::{Deserialize, Serialize};

use super::*;

/// The sky clock's changing part as saved (the start instant and the frame origin are the
/// mission loader's).
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SavedSky {
    cloud_cover: f64,
    light: Option<Light>,
    bucket: Option<u64>,
    shift_s: i64,
}

impl SkyClock {
    /// The changing part to save.
    pub(crate) fn saved(&self) -> SavedSky {
        SavedSky {
            cloud_cover: self.cloud_cover,
            light: self.light,
            bucket: self.bucket,
            shift_s: self.shift_s,
        }
    }

    /// Writes a saved changing part into the clock the scenario rebuilt.
    pub(crate) fn load_saved(&mut self, s: SavedSky) {
        self.cloud_cover = s.cloud_cover;
        self.light = s.light;
        self.bucket = s.bucket;
        self.shift_s = s.shift_s;
    }
}

#[cfg(test)]
mod tests {
    use glam::DVec3;
    use opensh_core::coords::GeoPos;

    #[allow(unused_imports)]
    use super::super::place::PlaceLights;
    use super::super::*;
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
