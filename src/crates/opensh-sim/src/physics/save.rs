//! Save of the physics table (`[sim physics]`): per unit the helm, rudder, throttle,
//! battery, ballast and trim state, HP air, snorkel and wave motion (`waves/save.rs`), the
//! player's pending crew orders and the crew-orders switch.
//!
//! Left out: the hull's wave response (`WaveRow::response`), set from the class when the
//! unit spawns. Pending orders other than physics commands never occur (`Station::of` is
//! `None` for them) and are refused on load.

use opensh_save::persist::{join, load_slice, raw, save_slice};
use opensh_save::{DocSection, Persist, SaveError, persist_enum, persist_struct};

use super::orders::{PendingOrder, Shown, Station};
use super::{Helm, PhysicsState, Row};
use crate::command::{Command, EngineOrder};
use crate::state::UnitId;

persist_enum!(EngineOrder {
    EmergencyAstern,
    FullAstern,
    HalfAstern,
    SlowAstern,
    Stop,
    Slow,
    OneThird,
    Standard,
    Full,
    Flank,
});
persist_enum!(Station {
    Engines,
    Helm,
    Diving,
    Snorkel,
});
persist_struct!(Helm {
    telegraph,
    ordered_speed,
    ordered_course,
    ordered_depth,
    rudder,
});
persist_struct!(Shown {
    telegraph,
    course,
    depth,
});
persist_struct!(Row {
    helm,
    rudder_order,
    throttle,
    crash,
    crash_vents[if_saved],
    battery,
    flood,
    path,
    planes_target,
    planes_wait,
    blow_wait,
    blowing,
    crash_hold,
    ready,
    telegraph_ordered,
    depth_ordered,
    depth_pending,
    waves,
    engine_dir,
    negative,
    air,
    pumped,
    trimmed,
    reversing,
    snorkel_ordered,
    snorkelling,
    diesels,
    valve_shut,
    pumping,
    pumps_anyway,
    pumped_out,
    planes,
    bow_out,
    diesel_dive,
    under_clock[if_saved],
    motors[if_saved],
    motor_wait[if_saved],
    shaft_rpm[if_saved],
    surface_dive,
    gauge_held,
    standard_propulsion[if_saved],
    storm_cap[if_saved],
    sea_scale[if_saved],
    snorkel_time[if_saved],
    tank_wanted[if_saved],
    fast_tank[if_saved],
    maintain[if_saved],
    fast_blow[if_saved],
});

impl Default for PendingOrder {
    fn default() -> Self {
        Self {
            unit: UnitId(0),
            command: Command::CrashDive,
            station: Station::Diving,
            remaining: 0.0,
            shown: Shown::default(),
            logged: false,
        }
    }
}

impl Persist for PendingOrder {
    fn save(&self, s: &mut DocSection, key: &str) {
        self.unit.save(s, &join(key, "unit"));
        let c = join(key, "command");
        let value = join(&c, "value");
        match self.command {
            Command::Telegraph(o) => {
                s.set(&c, "telegraph");
                o.save(s, &value);
            }
            Command::Speed(v) => {
                s.set(&c, "speed");
                v.save(s, &value);
            }
            Command::Course(v) => {
                s.set(&c, "course");
                v.save(s, &value);
            }
            Command::Rudder(v) => {
                s.set(&c, "rudder");
                v.save(s, &value);
            }
            Command::Depth(v) => {
                s.set(&c, "depth");
                v.save(s, &value);
            }
            Command::CrashDive => {
                s.set(&c, "crash_dive");
            }
            Command::BlowBallast => {
                s.set(&c, "blow_ballast");
            }
            Command::Snorkel(on) => {
                s.set(&c, "snorkel");
                on.save(s, &value);
            }
            _ => {
                s.set(&c, "other");
            }
        }
        self.station.save(s, &join(key, "station"));
        self.remaining.save(s, &join(key, "remaining"));
        self.shown.save(s, &join(key, "shown"));
        self.logged.save(s, &join(key, "logged"));
    }

    fn load(&mut self, s: &DocSection, key: &str) -> Result<(), SaveError> {
        self.unit.load(s, &join(key, "unit"))?;
        let c = join(key, "command");
        let value = join(&c, "value");
        let kind = raw(s, &c)?;
        self.command = match kind {
            "telegraph" => {
                let mut o = EngineOrder::Stop;
                o.load(s, &value)?;
                Command::Telegraph(o)
            }
            "speed" | "course" | "rudder" | "depth" => {
                let mut v = 0.0f64;
                v.load(s, &value)?;
                match kind {
                    "speed" => Command::Speed(v),
                    "course" => Command::Course(v),
                    "rudder" => Command::Rudder(v),
                    _ => Command::Depth(v),
                }
            }
            "crash_dive" => Command::CrashDive,
            "blow_ballast" => Command::BlowBallast,
            "snorkel" => {
                let mut on = false;
                on.load(s, &value)?;
                Command::Snorkel(on)
            }
            other => return Err(s.bad(&c, other)),
        };
        self.station.load(s, &join(key, "station"))?;
        self.remaining.load(s, &join(key, "remaining"))?;
        self.shown.load(s, &join(key, "shown"))?;
        self.logged.load(s, &join(key, "logged"))
    }
}

impl Persist for PhysicsState {
    fn save(&self, s: &mut DocSection, key: &str) {
        save_slice(s, &join(key, "rows"), &self.rows);
        self.pending.save(s, &join(key, "pending"));
        self.crew_orders.save(s, &join(key, "crew_orders"));
    }

    fn load(&mut self, s: &DocSection, key: &str) -> Result<(), SaveError> {
        load_slice(s, &join(key, "rows"), &mut self.rows)?;
        self.pending.load(s, &join(key, "pending"))?;
        self.crew_orders.load(s, &join(key, "crew_orders"))
    }
}

#[cfg(test)]
#[allow(clippy::field_reassign_with_default)]
mod tests {
    use super::*;

    #[test]
    fn rows_and_pending_orders_round_trip() {
        let class_less = |n: usize| {
            let mut p = PhysicsState::default();
            p.rows = vec![Row::default(); n];
            p
        };
        let mut a = class_less(2);
        a.rows[1].battery = 0.123_456_789_012_345_67;
        a.rows[1].helm.ordered_course = Some(1.25);
        a.rows[1].helm.telegraph = EngineOrder::HalfAstern;
        a.rows[0].snorkel_ordered = true;
        a.rows[1].planes = [0.25, -0.5];
        a.rows[1].bow_out = 0.375;
        a.rows[1].diesel_dive = true;
        a.rows[1].under_clock = 2.5;
        a.rows[1].motors = true;
        a.rows[1].motor_wait = 1.25;
        a.rows[1].shaft_rpm = -123.5;
        a.crew_orders = false;
        a.pending.push(PendingOrder {
            unit: UnitId(1),
            command: Command::Depth(42.5),
            station: Station::Diving,
            remaining: 3.5,
            shown: Shown {
                telegraph: None,
                course: Some(2.0),
                depth: Some(42.5),
            },
            logged: true,
        });
        a.pending.push(PendingOrder {
            command: Command::Telegraph(EngineOrder::Flank),
            station: Station::Engines,
            ..PendingOrder::default()
        });
        let mut b = class_less(2);
        assert_eq!(crate::save::round_trip(&a, &mut b).unwrap(), None);
        assert_eq!(a.pending, b.pending);
        assert_eq!(a.rows, b.rows);
    }
}
