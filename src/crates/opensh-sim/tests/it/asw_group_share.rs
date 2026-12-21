//! Escort groups share a held contact with other escort groups nearby (the extra
//! `escort_group_sharing`; `documentation/simulation/escorts/hunt-and-plans.md`, "Group
//! sharing"; synthetic scenarios, no data).

use glam::DVec3;

use crate::common::boat_class;
use opensh_sim::asw::{self, EscortMode};
use opensh_sim::fidelity::{EscortDoctrine, Switch};
use opensh_sim::physics::{HullDims, KNOT, Propulsion, ShipParams};
use opensh_sim::state::ClassParams;
use opensh_sim::tunables::Tunable;
use opensh_sim::{
    Body, Command, Order, Side, SimEvent, SimState, UnitClass, UnitId, UnitKind, convoy, step,
};

fn merchant_class() -> UnitClass {
    UnitClass {
        name: "merchant".into(),
        model: String::new(),
        params: ClassParams::Ship(ShipParams {
            hull: HullDims {
                length: 78.3,
                beam: 10.6,
                draught: 6.8,
            },
            mass: 2.325e6,
            propulsion: Propulsion {
                max_speed: 10.0 * KNOT,
                ..Propulsion::default()
            },
            unit_type: 102,
            ..ShipParams::default()
        }),
    }
}

/// Two convoys 15 km apart, each a merchant leading two escorts, and a boat 1.2 km north of
/// the first convoy's first escort at 60 m, running at 7 kt: group A finds her, group B
/// (far beyond its sensors' reach) only hears of her.
struct Scene {
    state: SimState,
    boat: UnitId,
    a: [UnitId; 2],
    b: [UnitId; 2],
    events: Vec<SimEvent>,
}

impl Scene {
    fn new(seed: u64, doctrine: EscortDoctrine, sharing: bool) -> Self {
        let mut state = SimState::new(seed);
        state.fidelity.escorts = doctrine;
        state.fidelity.set(Switch::EscortGroupSharing, sharing);
        state.detail.set_force_full(true);
        let boat_c = state.add_class(boat_class());
        let escort_c = state.add_class(asw::stand_in_escort_class());
        let merchant_c = state.add_class(merchant_class());
        let boat = state.spawn(
            "boat",
            UnitKind::Submarine,
            Side::Axis,
            boat_c,
            true,
            Body {
                position: DVec3::new(0.0, -60.0, -1200.0),
                heading: 90f64.to_radians(),
                speed: 7.0 * KNOT,
                ..Body::default()
            },
        );
        let ship = |state: &mut SimState, name: &str, class, x: f64| {
            state.spawn(
                name,
                UnitKind::Ship,
                Side::Allies,
                class,
                false,
                Body {
                    position: DVec3::new(x, 0.0, 0.0),
                    ..Body::default()
                },
            )
        };
        let a_lead = ship(&mut state, "a merchant", merchant_c, -800.0);
        let a = [
            ship(&mut state, "a escort 1", escort_c, 0.0),
            ship(&mut state, "a escort 2", escort_c, -1600.0),
        ];
        let b_lead = ship(&mut state, "b merchant", merchant_c, 15_000.0);
        let b = [
            ship(&mut state, "b escort 1", escort_c, 14_200.0),
            ship(&mut state, "b escort 2", escort_c, 15_800.0),
        ];
        convoy::form(&mut state, &[a_lead, a[0], a[1]], a_lead, 19_420_601).expect("group A");
        convoy::form(&mut state, &[b_lead, b[0], b[1]], b_lead, 19_420_601).expect("group B");
        let mut s = Scene {
            state,
            boat,
            a,
            b,
            events: Vec::new(),
        };
        let orders = [
            Order {
                unit: boat,
                command: Command::Speed(7.0 * KNOT),
            },
            Order {
                unit: boat,
                command: Command::Depth(64.8),
            },
        ];
        step(&mut s.state, &orders, &mut s.events);
        s
    }

    fn mode(&self, u: UnitId) -> EscortMode {
        self.state.asw.escort(u).expect("an escort").mode
    }

    fn hunting(&self, group: [UnitId; 2]) -> Vec<UnitId> {
        group
            .into_iter()
            .filter(|&u| self.mode(u) != EscortMode::Patrol || self.state.asw.alarmed(u))
            .collect()
    }

    /// Runs until `f` holds or `seconds` pass; returns the time taken.
    fn run_until(&mut self, seconds: f64, f: impl Fn(&Scene) -> bool) -> Option<f64> {
        let start = self.state.tick.seconds();
        for _ in 0..(seconds * 20.0).round() as u64 {
            step(&mut self.state, &[], &mut self.events);
            if f(self) {
                return Some(self.state.tick.seconds() - start);
            }
        }
        None
    }

    /// Runs until group A hunts the boat it found.
    fn found(&mut self) {
        self.run_until(120.0, |s| !s.hunting(s.a).is_empty())
            .expect("group A finds the boat");
    }
}

#[test]
fn a_held_contact_brings_one_escort_of_a_group_nearby_to_a_rough_fix() {
    for doctrine in EscortDoctrine::ALL {
        let mut s = Scene::new(21, doctrine, true);
        s.found();
        let t = s
            .run_until(60.0, |s| {
                s.b.iter().any(|&u| s.mode(u) == EscortMode::Investigate)
            })
            .expect("one escort of B runs to the reported fix within 60 s");
        let helpers = s.hunting(s.b);
        assert_eq!(helpers.len(), 1, "{doctrine}: one helper, {helpers:?}");
        let helper = helpers[0];
        // The fix carries the receiving group's own error: near the boat, never her place.
        let datum = s.state.asw.escort(helper).unwrap().datum;
        let truth = s.state.bodies[s.boat.index()].position.with_y(0.0);
        let off = (datum - truth).length();
        eprintln!("{doctrine}: helper {helper:?} after {t:.1} s, its fix {off:.0} m off");
        assert!(
            off > 1.0 && off <= s.state.tunables.get(Tunable::AswGroupShareError) + 50.0,
            "{doctrine}: {off:.0} m"
        );
        // She heads for it, and her group sends no second helper while she hunts.
        let before = (s.state.bodies[helper.index()].position - datum).length();
        s.run_until(60.0, |_| false);
        let body = s.state.bodies[helper.index()];
        let after = (body.position - datum).length();
        let to = opensh_core::angle::bearing_of((datum - body.position).with_y(0.0));
        let off_course = opensh_core::angle::angle_diff(to, body.heading).abs();
        eprintln!(
            "{doctrine}: {before:.0} m, then {after:.0} m at {:.1} kt, {:.0} deg off",
            body.speed / KNOT,
            off_course.to_degrees()
        );
        assert!(
            after < before - 100.0 && off_course < 20f64.to_radians(),
            "{doctrine}: {before:.0} m, then {after:.0} m, {off_course:.2} rad off"
        );
        assert_eq!(s.hunting(s.b), vec![helper], "{doctrine}");
    }
}

#[test]
fn without_the_extra_no_group_sends_help() {
    for doctrine in EscortDoctrine::ALL {
        let mut s = Scene::new(21, doctrine, false);
        s.found();
        let sent = s.run_until(60.0, |s| !s.hunting(s.b).is_empty());
        assert_eq!(sent, None, "{doctrine}: B stays with its convoy");
    }
}
