//! Debug commands: testing aids from the game's debug panel
//! (`documentation/game/debug-panel.md`). They go through the simulation like every other
//! order (applied with the tick's orders, effective from the next tick's weather and
//! daylight steps), so the snapshot, the sensors, the sound, the renderer and saves all
//! follow and a run stays deterministic.

use crate::command::{Command, Order};
use crate::state::SimState;
use crate::weather::HeldWeather;

/// A debug order (sent as [`Command::Debug`] for the player's boat).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum DebugCommand {
    /// Hold the weather at these values until released (`None` releases it and the
    /// natural weather returns at its rates; `weather::held`). Nothing without weather.
    HoldWeather(Option<HeldWeather>),
    /// Move the clock (sun, moon, light, date) by this many seconds. Nothing without a
    /// sky clock.
    ShiftClock(i64),
}

/// Applies a debug order of the tick.
pub fn apply_order(state: &mut SimState, order: Order) {
    let Command::Debug(command) = order.command else {
        return;
    };
    match command {
        DebugCommand::HoldWeather(held) => {
            if let Some(w) = state.weather.as_mut() {
                w.hold(held);
            }
        }
        DebugCommand::ShiftClock(seconds) => shift_clock(state, seconds),
    }
}

/// Moves the sky clock by `seconds`; the weather's month (snow, a patrol's climate)
/// follows the new date.
fn shift_clock(state: &mut SimState, seconds: i64) {
    let Some(sky) = state.sensors.sky.as_mut() else {
        return;
    };
    sky.shift_by(seconds);
    let month = u32::from(sky.time_at(state.tick.seconds() as u64).to_utc().month);
    if let Some(w) = state.weather.as_mut() {
        let (sea_type, old) = w.region();
        if old.is_some() {
            w.set_region(sea_type, Some(month));
        }
    }
}

/// The clock shift (s) of the state's sky clock (0 without one).
pub fn clock_shift_s(state: &SimState) -> i64 {
    state.sensors.sky.map_or(0, |c| c.shift_s)
}

#[cfg(test)]
mod tests {
    use glam::DVec3;
    use opensh_core::astro::UtcDateTime;
    use opensh_core::coords::{GeoPos, WorldPos};
    use opensh_core::visibility::Precipitation;
    use opensh_save::SaveDoc;

    use super::*;
    use crate::physics::ShipParams;
    use crate::sensors::daylight::SkyClock;
    use crate::state::{Body, ClassParams, Side, UnitClass, UnitId, UnitKind};
    use crate::weather::{DynamicWeather, WeatherRules};
    use crate::{Snapshot, step};

    /// One ship, a sky clock at 50 N 20 W on 1941-06-01 12:00 and a calm mission weather.
    fn scenario() -> SimState {
        let mut st = SimState::new(7);
        let class = st.add_class(UnitClass {
            name: "TestShip".into(),
            model: String::new(),
            params: ClassParams::Ship(ShipParams::default()),
        });
        st.spawn(
            "Ship",
            UnitKind::Ship,
            Side::Allies,
            class,
            false,
            Body {
                position: DVec3::ZERO,
                ..Body::default()
            },
        );
        let start = UtcDateTime::new(1941, 6, 1, 12, 0, 0.0)
            .unwrap()
            .julian_day();
        let origin = WorldPos::from_geo(GeoPos::new(-20.0, 50.0, 0.0));
        st.sensors.sky = Some(SkyClock::new(start, origin, 0.0));
        let calm = crate::mission::Weather {
            wind_speed: 3.0,
            ..Default::default()
        };
        st.weather =
            Some(DynamicWeather::new(calm, WeatherRules::default()).with_region(Some(0), Some(6)));
        st
    }

    fn run(st: &mut SimState, orders: &[DebugCommand], ticks: u64) {
        let orders: Vec<Order> = orders
            .iter()
            .map(|&c| Order {
                unit: UnitId(0),
                command: Command::Debug(c),
            })
            .collect();
        let mut events = Vec::new();
        step(st, &orders, &mut events);
        for _ in 1..ticks {
            step(st, &[], &mut events);
        }
    }

    #[test]
    fn debug_weather_and_clock_reach_the_snapshot_and_survive_a_save() {
        let held = HeldWeather {
            fog: 2,
            clouds: 2,
            precip: 2,
            snow: true,
            wind_speed: 18.0,
            wind_heading_deg: 90.0,
        };
        let mut a = scenario();
        run(&mut a, &[], 20);
        let light_before = a.sensors.sky.unwrap().light.unwrap();
        run(
            &mut a,
            &[
                DebugCommand::HoldWeather(Some(held)),
                DebugCommand::ShiftClock(12 * 3600),
            ],
            40,
        );
        let snap = Snapshot::capture(&a);
        let w = snap.weather.unwrap();
        assert_eq!(w.held, Some(held));
        assert_eq!(w.conditions.wind_speed, 18.0);
        assert_eq!(w.conditions.wind_heading_deg, 90.0);
        assert_eq!(w.precipitation, Precipitation::Snow);
        assert!(w.visibility_m < 2000.0, "{}", w.visibility_m);
        assert_eq!(snap.clock_shift_s, 12 * 3600);
        // Midnight now: the sun is down, the sensors' daylight follows.
        let light = a.sensors.sky.unwrap().light.unwrap();
        assert!(light_before.sun_elevation_deg > 30.0);
        assert!(light.sun_elevation_deg < 0.0, "{light:?}");
        assert!(a.sensors.environment.daylight < 0.5);

        // Saved and restored into a fresh build: the same, and both run on alike.
        let mut doc = SaveDoc::new();
        crate::save::save(&a, &mut doc);
        let doc = SaveDoc::parse(&doc.to_text()).unwrap();
        let mut b = scenario();
        crate::save::restore(&mut b, &doc, None).unwrap();
        run(&mut a, &[], 100);
        run(&mut b, &[], 100);
        assert_eq!(a.weather, b.weather);
        assert_eq!(
            format!("{:?}", Snapshot::capture(&a)),
            format!("{:?}", Snapshot::capture(&b))
        );

        // Released: the conditions head back to the natural weather at their rates.
        run(&mut a, &[DebugCommand::HoldWeather(None)], 200);
        let w = Snapshot::capture(&a).weather.unwrap();
        assert_eq!(w.held, None);
        assert!(w.conditions.wind_speed < 18.0 && w.conditions.wind_speed > 3.0);
    }
}
