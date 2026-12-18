//! Save of the physics table (`sim.physics`): per unit the helm, rudder, throttle,
//! battery, ballast and trim state, HP air, snorkel and wave motion (`WaveRow`), the
//! player's pending crew orders and the crew-orders switch (all derived; this file holds
//! what a derive cannot say).
//!
//! Left out: the hull's wave response (`WaveRow::response`), set from the class when the
//! unit spawns. Pending orders other than physics commands never occur (`Station::of` is
//! `None` for them) and are refused on load.

use super::orders::{PendingOrder, Shown, Station};
use crate::command::{Command, EngineOrder};
use crate::state::UnitId;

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

/// A pending order's command as saved: the physics commands only.
pub(super) mod command {
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    use super::{Command, EngineOrder};

    #[derive(Serialize, Deserialize)]
    #[serde(rename_all = "snake_case")]
    enum Saved {
        Telegraph(EngineOrder),
        Speed(f64),
        Course(f64),
        Rudder(f64),
        Depth(f64),
        CrashDive,
        BlowBallast,
        Snorkel(bool),
        Other,
    }

    pub(crate) fn serialize<S: Serializer>(c: &Command, s: S) -> Result<S::Ok, S::Error> {
        match *c {
            Command::Telegraph(o) => Saved::Telegraph(o),
            Command::Speed(v) => Saved::Speed(v),
            Command::Course(v) => Saved::Course(v),
            Command::Rudder(v) => Saved::Rudder(v),
            Command::Depth(v) => Saved::Depth(v),
            Command::CrashDive => Saved::CrashDive,
            Command::BlowBallast => Saved::BlowBallast,
            Command::Snorkel(on) => Saved::Snorkel(on),
            _ => Saved::Other,
        }
        .serialize(s)
    }

    pub(crate) fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Command, D::Error> {
        Ok(match Saved::deserialize(d)? {
            Saved::Telegraph(o) => Command::Telegraph(o),
            Saved::Speed(v) => Command::Speed(v),
            Saved::Course(v) => Command::Course(v),
            Saved::Rudder(v) => Command::Rudder(v),
            Saved::Depth(v) => Command::Depth(v),
            Saved::CrashDive => Command::CrashDive,
            Saved::BlowBallast => Command::BlowBallast,
            Saved::Snorkel(on) => Command::Snorkel(on),
            Saved::Other => {
                return Err(serde::de::Error::custom(
                    "a pending order other than a physics command",
                ));
            }
        })
    }
}

#[cfg(test)]
#[allow(clippy::field_reassign_with_default)]
mod tests {
    use super::super::*;
    #[allow(unused_imports)]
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
