//! Synthetic boats shared by the tests of this binary (`instructions/testing.md`, "Fixtures").
//! Tests that need a different boat build on these with struct update (`..viic()`), so the
//! differences stay visible in the test.

use glam::DVec3;

use opensh_sim::physics::params::LONG_TON;
use opensh_sim::physics::{
    Depths, Endurance, HullDims, HydroDrag, KNOT, NAUTICAL_MILE, Propulsion, ShipParams,
    SubmarineParams,
};
use opensh_sim::state::ClassParams;
use opensh_sim::{Body, Side, SimState, UnitClass, UnitId, UnitKind};

/// Horsepower in watts.
pub const HP: f64 = 745.7;
/// The Type VIIC's surfaced draught: the `surface` depth of its [`Depths`].
pub const SURFACE: f64 = 5.8;

/// A Type VIIC-like boat without depths and endurance: 67.4 x 5.3 x 4.8 m, 761 long tons
/// surfaced (the `.sim`'s `mass` 0), 865 submerged, 17.0 kt on diesel and 7.6 kt on electric.
pub fn viic_hull() -> SubmarineParams {
    SubmarineParams {
        ship: ShipParams {
            hull: HullDims {
                length: 67.4,
                beam: 5.3,
                draught: 4.8,
            },
            mass: 761.0 * LONG_TON,
            propulsion: Propulsion {
                max_speed: 17.0 * KNOT,
                power: 3200.0 * HP,
                rpm: 480.0,
            },
            // The stock VIIC `.sim`'s resistance lines and centre of gravity.
            drag_surfaced: HydroDrag {
                lr: 0.3,
                ud: 0.1,
                fr: 0.0,
            },
            drag_submerged: HydroDrag {
                lr: 0.2,
                ud: 0.15,
                fr: 0.0,
            },
            gc_height: 2.4,
            ..ShipParams::default()
        },
        electric: Propulsion {
            max_speed: 7.6 * KNOT,
            power: 750.0 * HP,
            rpm: 290.0,
        },
        submerged_mass: 865.0 * LONG_TON,
        surfaced_mass: 761.0 * LONG_TON,
        // The stock VIIC `.sim`'s draughts (the engines' line at 7.9 m), forward share,
        // planes and screws.
        sim_surfaced_draught: 4.8,
        submerged_draught: 6.4,
        fr_ratio: 0.5,
        dive_plane_drag: [0.025, 0.025],
        // The stock VIIC model's plane nodes (m forward of the origin, m above it).
        plane_places: [Some([24.5, -2.52]), Some([-28.9, -2.23])],
        dive_plane_prop_fact: [0.0, 0.05],
        screw_count: 2,
        ..SubmarineParams::default()
    }
}

/// [`viic_hull`] with the stock depths (`surface`, `keel` as given) and endurance of 6500 nm
/// at 12 kt surfaced, 80 nm at 4 kt submerged.
pub fn viic_at(surface: f64, keel: f64) -> SubmarineParams {
    SubmarineParams {
        depths: Depths {
            surface,
            keel,
            periscope: 12.0,
            snorkel: 10.0,
            crash: 70.0,
            max: 300.0,
            torpedo_launch: 20.0,
        },
        range_surfaced: Endurance {
            range: 6500.0 * NAUTICAL_MILE,
            speed: 12.0 * KNOT,
        },
        range_submerged: Endurance {
            range: 80.0 * NAUTICAL_MILE,
            speed: 4.0 * KNOT,
        },
        ..viic_hull()
    }
}

/// A plain test boat class named `boat`: 67.1 x 6.2 x 4.8 m, 17.0 / 7.6 kt, default depths,
/// the stock VIIC's plane places.
pub fn boat_class() -> UnitClass {
    UnitClass {
        name: "boat".into(),
        model: String::new(),
        params: ClassParams::Submarine(SubmarineParams {
            ship: ShipParams {
                hull: HullDims {
                    length: 67.1,
                    beam: 6.2,
                    draught: 4.8,
                },
                mass: 761.0 * LONG_TON,
                propulsion: Propulsion {
                    max_speed: 17.0 * KNOT,
                    ..Propulsion::default()
                },
                ..ShipParams::default()
            },
            electric: Propulsion {
                max_speed: 7.6 * KNOT,
                ..Propulsion::default()
            },
            submerged_mass: 865.0e3,
            // The planes push at their model nodes' places (none: at the centre of gravity,
            // no moment); the stock VIIC's.
            plane_places: [Some([24.5, -2.52]), Some([-28.9, -2.23])],
            ..SubmarineParams::default()
        }),
    }
}

/// A seed-7 world with one Axis [`viic_at`] submarine (class `viic`, unit `u`) whose keel is
/// at depth `keel` (0 = surfaced) and which moves at `kt` knots, crew orders off. The caller
/// sets the realism it tests.
pub fn viic_boat(keel: f64, kt: f64) -> (SimState, UnitId) {
    let mut s = SimState::new(7);
    let class = s.add_class(UnitClass {
        name: "viic".into(),
        model: String::new(),
        params: ClassParams::Submarine(viic_at(SURFACE, SURFACE)),
    });
    let y = if keel > 0.0 { -(keel - SURFACE) } else { 0.0 };
    let id = s.spawn(
        "u",
        UnitKind::Submarine,
        Side::Axis,
        class,
        true,
        Body {
            position: DVec3::new(0.0, y, 0.0),
            speed: kt * KNOT,
            ..Body::default()
        },
    );
    s.physics.set_crew_orders(false);
    (s, id)
}

/// A seed-`seed` world with a default Axis submarine `boat` 3000 m along +z and an Allied ship of
/// `class` (`target`, heading east, not the player) at the origin; returns it with the target.
pub fn target_scenario(seed: u64, class: UnitClass) -> (SimState, UnitId) {
    let mut state = SimState::new(seed);
    let sub = state.add_class(UnitClass {
        name: "boat".into(),
        model: String::new(),
        params: ClassParams::Submarine(SubmarineParams::default()),
    });
    let ship = state.add_class(class);
    state.spawn(
        "boat",
        UnitKind::Submarine,
        Side::Axis,
        sub,
        true,
        Body {
            position: DVec3::new(0.0, 0.0, 3000.0),
            ..Body::default()
        },
    );
    let target = state.spawn(
        "target",
        UnitKind::Ship,
        Side::Allies,
        ship,
        false,
        Body {
            heading: std::f64::consts::FRAC_PI_2,
            ..Body::default()
        },
    );
    (state, target)
}
