//! Debug commands: testing aids from the game's debug panel
//! (`documentation/game/debug-panel.md`) and the debug mode's hot reload of the data
//! (`documentation/game/debug.md`). They go through the simulation like every other
//! order (applied with the tick's orders, effective from the next tick's weather and
//! daylight steps), so the snapshot, the sensors, the sound, the renderer and saves all
//! follow and a run stays deterministic.

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

use crate::command::{Command, Order};
use crate::data::DataReload;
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
    /// Apply the tables read again from changed data files (the debug mode's hot reload,
    /// `crate::data::DataReload`), staged with [`stage`] under this ticket. A ticket
    /// whose reload is not staged (already applied) does nothing.
    DataChanged(ReloadTicket),
}

/// The ticket of a staged hot reload ([`stage`], [`DebugCommand::DataChanged`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ReloadTicket(pub u32);

impl crate::order_text::Text for ReloadTicket {
    fn put(&self, out: &mut String) {
        self.0.put(out);
    }
    fn take(w: &mut crate::order_text::Words<'_>) -> Result<Self, String> {
        u32::take(w).map(ReloadTicket)
    }
}

/// Most reloads staged and not yet applied; past it the oldest is dropped (*ours*: a
/// reload is applied at the next tick, so more than one waits only while the game is
/// paused and the data changes again).
pub const STAGED_MAX: usize = 4;

/// Reloads staged for their order, by ticket.
static STAGED: Mutex<Vec<(u32, Arc<DataReload>)>> = Mutex::new(Vec::new());
/// The next ticket.
static NEXT_TICKET: AtomicU32 = AtomicU32::new(1);

/// Stages a hot reload for its order ([`DebugCommand::DataChanged`] with the ticket
/// returned): an order carries no tables, so the tables wait here until the order is
/// applied at a tick boundary.
pub fn stage(reload: DataReload) -> ReloadTicket {
    let ticket = NEXT_TICKET.fetch_add(1, Ordering::Relaxed);
    let mut staged = STAGED.lock().unwrap_or_else(|e| e.into_inner());
    if staged.len() >= STAGED_MAX {
        let (old, _) = staged.remove(0);
        tracing::warn!("hot reload {old} dropped: never applied");
    }
    staged.push((ticket, Arc::new(reload)));
    ReloadTicket(ticket)
}

/// Takes the reload staged under `ticket` (`None`: none, or already taken).
fn take_staged(ticket: ReloadTicket) -> Option<Arc<DataReload>> {
    let mut staged = STAGED.lock().unwrap_or_else(|e| e.into_inner());
    let at = staged.iter().position(|(t, _)| *t == ticket.0)?;
    Some(staged.remove(at).1)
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
        DebugCommand::DataChanged(ticket) => match take_staged(ticket) {
            Some(reload) => {
                reload.apply(state);
            }
            None => tracing::warn!("hot reload {}: nothing staged", ticket.0),
        },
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

    /// Two escorts 100 km apart (out of each other's sensors), each with the escorts'
    /// generic hydrophone.
    fn two_escorts() -> SimState {
        let mut st = SimState::new(11);
        let class = UnitClass {
            name: "TestEscort".into(),
            model: String::new(),
            params: ClassParams::Ship(ShipParams {
                unit_type: 2,
                ..ShipParams::default()
            }),
        };
        let (hydrophone, sonar) = crate::sensors::acoustic::default_sets(&class);
        let c = st.add_class(class);
        for (name, x) in [("A", 0.0), ("B", 100_000.0)] {
            let id = st.spawn(
                name,
                UnitKind::Ship,
                Side::Allies,
                c,
                false,
                Body {
                    position: DVec3::new(x, 0.0, 0.0),
                    ..Body::default()
                },
            );
            st.sensors
                .acoustic
                .set_sets(id, hydrophone.clone(), sonar.clone());
        }
        st
    }

    fn save_text(st: &SimState) -> String {
        let mut doc = SaveDoc::new();
        crate::save::save(st, &mut doc);
        doc.to_text()
    }

    #[test]
    fn a_data_change_reaches_one_units_sensor_range_at_the_next_tick_and_nothing_else() {
        let (mut a, mut b) = (two_escorts(), two_escorts());
        let (one, two) = (UnitId(0), UnitId(1));
        let before = a.sensors.acoustic.hydrophone(one).cloned().unwrap();
        let sonar = a.sensors.acoustic.sonar_set(one).cloned();
        let longer = crate::sensors::acoustic::AcousticSet {
            max_range: before.max_range + 1500.0,
            ..before.clone()
        };
        let fit = crate::asw::AswFit {
            hydrophone: Some(longer.clone()),
            sonar: sonar.clone(),
            launchers: Vec::new(),
            radar: a.asw.rows[0].radar.clone(),
            eye: a.asw.rows[0].eye.clone(),
        };
        let ticket = stage(DataReload {
            fits: vec![(one, fit)],
            ..DataReload::default()
        });
        // Staged, not applied: the state is as it was until the order's tick.
        assert_eq!(a.sensors.acoustic.hydrophone(one), Some(&before));
        run(&mut a, &[DebugCommand::DataChanged(ticket)], 1);
        run(&mut b, &[], 1);
        let range = |st: &SimState, id| st.sensors.acoustic.hydrophone(id).unwrap().max_range;
        assert_eq!(range(&a, one), longer.max_range);
        assert_eq!(range(&a, two), before.max_range);
        // Nothing else: with the old set back, the two states are the same.
        let before_range = before.max_range;
        a.sensors.acoustic.set_sets(one, Some(before), sonar);
        assert_eq!(save_text(&a), save_text(&b));
        assert_eq!(
            format!("{:?}", Snapshot::capture(&a)),
            format!("{:?}", Snapshot::capture(&b))
        );
        // The ticket was taken: given again it changes nothing.
        run(&mut a, &[DebugCommand::DataChanged(ticket)], 1);
        assert_eq!(range(&a, one), before_range);
        // The order reads and writes as order text (a ticket number).
        let order = Order {
            unit: one,
            command: Command::Debug(DebugCommand::DataChanged(ticket)),
        };
        let text = crate::order_text::write(&order);
        assert_eq!(crate::order_text::read(&text).unwrap(), order);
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
