//! Save of the physics table (`sim.physics`): per unit the helm, rudder, throttle,
//! battery, ballast and trim state, HP air, snorkel and wave motion (`WaveRow`), the
//! player's pending crew orders, the crew-orders switch, each ship's shaft revolutions
//! (`PhysicsState::ship_shafts`) and the pushes of torpedo hits still to come
//! (`PhysicsState::shoves`, [`super::impulse`]: a save between a hit and its second shove
//! keeps it); all derived; this file holds what a derive cannot say. A save without the
//! ships' shafts loads with none, so every ship's start at their target on her first step
//! (`shafts::update`); one without the pushes loads with none to come.
//!
//! Left out: the hull's wave response (`WaveRow::response`), set from the class when the
//! unit spawns. Pending orders other than physics commands never occur (`Station::of` is
//! `None` for them) and are refused on load.

use super::impulse::Shove;
use super::orders::{PendingOrder, Shown, Station};
use crate::command::{Command, EngineOrder};
use crate::state::UnitId;
use crate::time::Tick;

impl Default for Shove {
    fn default() -> Self {
        Self {
            at: Tick(0),
            unit: UnitId(0),
            point: [0.0; 3],
            impulse: [0.0; 3],
        }
    }
}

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
        a.ship_shafts = vec![None, Some(-61.25)];
        a.shoves.push(Shove {
            at: Tick(27),
            unit: UnitId(1),
            point: [12.5, -9.75, -4.0],
            impulse: [0.1, 0.2, -2.032_1e6],
        });
        let mut b = class_less(2);
        assert_eq!(crate::save::round_trip(&a, &mut b).unwrap(), None);
        assert_eq!(a.pending, b.pending);
        assert_eq!(a.rows, b.rows);
        assert_eq!(a.ship_shafts, b.ship_shafts);
        assert_eq!(a.shoves, b.shoves);
    }

    /// A save written before the ships' shafts were kept loads with none, and each ship's
    /// shafts start at their target rather than at rest.
    #[test]
    fn a_save_without_the_ships_shafts_loads_them_at_their_target() {
        use opensh_save::json;
        let mut st = SimState::new(1);
        let class = st.add_class(UnitClass {
            name: "C".into(),
            model: "m".into(),
            params: ClassParams::Ship(ShipParams {
                mass: 5.0e6,
                propulsion: Propulsion {
                    max_speed: 10.0 * KNOT,
                    power: 1.5e6,
                    rpm: 100.0,
                },
                ..Default::default()
            }),
        });
        let id = st.spawn(
            "a",
            UnitKind::Ship,
            crate::state::Side::Allies,
            class,
            true,
            Body::default(),
        );
        st.physics.set_crew_orders(false);
        let mut events = Vec::new();
        let order = Order {
            unit: id,
            command: Command::Telegraph(EngineOrder::OneThird),
        };
        crate::step::step(&mut st, &[order], &mut events);
        for _ in 0..600 {
            crate::step::step(&mut st, &[], &mut events);
        }
        let settled = shafts::ship_shaft_rpm(&st, id);
        assert!(settled > 30.0, "under way: {settled}");
        let mut value = json::to_value(&st.physics);
        if let opensh_save::Value::Object(map) = &mut value {
            assert!(map.remove("ship_shafts").is_some());
        }
        let parsed = opensh_save::parse_value(&json::to_text(&value)).unwrap();
        json::load_into(&mut st.physics, &parsed).unwrap();
        assert!(st.physics.ship_shafts.is_empty());
        assert_eq!(shafts::ship_shaft_rpm(&st, id), settled, "at the target");
        crate::step::step(&mut st, &[], &mut events);
        assert_eq!(shafts::ship_shaft_rpm(&st, id), settled, "and kept there");
    }
}
