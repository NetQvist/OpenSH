use super::*;

/// Screw load at a steady speed (0..1, the renderer's wash scale).
pub const SCREW_LOAD_STEADY: f32 = 0.3;
/// Acceleration (m/s²) that drives the screw load to 1. *Our choice*.
pub(super) const SCREW_LOAD_ACCEL: f64 = 0.15;
/// Seconds over which a raised load falls back. *Our choice*.
pub(super) const SCREW_LOAD_DECAY: f64 = 4.0;
/// Screws farther than this from the camera get no wash (m). *Our choice*.
pub(super) const SCREW_WASH_RANGE: f64 = 1500.0;
/// Unit models load when a unit comes within this horizontal distance of the focus (the
/// camera), m. *Our choice*: beyond the clearest weather's visibility (20 km) with a margin a
/// ship at 20 kn needs over 15 game minutes to cross (`documentation/game/memory.md`,
/// "Rules").
pub const MODEL_LOAD_RANGE: f64 = 30_000.0;
/// A model is released when no unit using it is within this distance of the focus, m
/// (hysteresis over [`MODEL_LOAD_RANGE`]). *Our choice*.
pub const MODEL_KEEP_RANGE: f64 = 40_000.0;
/// The most a ship's or boat's screws turn in one 20 Hz step of the shown time (radians,
/// *reference*): the drawn turning rate is capped at this, so no shaft is drawn faster than
/// about 143 rpm (the turning stays smooth).
pub const BLADE_STEP_CAP: f64 = 0.75;

/// Shaft angles of every unit's propellers and the clock of its looping aerials, advanced
/// with simulation time, and how hard
/// each unit's screws work (from its acceleration).
#[derive(Debug, Clone, Default)]
pub struct PropellerPhases {
    pub(super) angles: HashMap<UnitId, f64>,
    /// Seconds each afloat unit's looping aerials have turned ([`aerials`]).
    pub(super) aerials: HashMap<UnitId, f64>,
    /// Last speed (m/s) and the screw load.
    pub(super) loads: HashMap<UnitId, (f64, f32)>,
}

impl PropellerPhases {
    /// Shaft speed in turns per second for a unit (negative = astern). Ships and
    /// submarines: the simulation's shaft revolutions ([`UnitView::shaft_rpm`]: the engine
    /// throttle through the driving plant's rated rpm, a second behind), so the screws spin
    /// up and down with the engines, reverse astern and stand at all stop whatever the
    /// hull's speed; a lost ship's run down. Torpedoes: from the speed through the water;
    /// aircraft: a fixed rate. 0 for a lost unit other than a ship.
    pub fn turns_per_second(unit: &UnitView) -> f64 {
        if !unit.alive && unit.kind != UnitKind::Ship {
            return 0.0;
        }
        match unit.kind {
            UnitKind::Submarine | UnitKind::Ship => unit.shaft_rpm / 60.0,
            UnitKind::Torpedo => {
                unit.speed * crate::session::MS_TO_KNOTS * TORPEDO_RPM_PER_KNOT / 60.0
            }
            UnitKind::Aircraft => AIRCRAFT_PROP_TURNS,
        }
    }

    /// The angle (radians, signed) a unit's shafts turn through in `seconds` of simulation
    /// time: [`Self::turns_per_second`], for ships and submarines at most
    /// [`BLADE_STEP_CAP`] per 20 Hz step of that time (the cap on the rate).
    pub fn shaft_turn(unit: &UnitView, seconds: f64) -> f64 {
        let rate = Self::turns_per_second(unit) * std::f64::consts::TAU;
        let rate = match unit.kind {
            UnitKind::Submarine | UnitKind::Ship => {
                let most = BLADE_STEP_CAP / opensh_sim::time::DT;
                rate.clamp(-most, most)
            }
            UnitKind::Torpedo | UnitKind::Aircraft => rate,
        };
        rate * seconds
    }

    /// Turns every unit's shafts by `seconds` of simulation time at its current speed
    /// ([`Self::shaft_turn`]).
    pub fn advance(&mut self, units: &[UnitView], seconds: f64) {
        if !(seconds.is_finite() && seconds > 0.0) {
            return;
        }
        for u in units {
            if u.alive {
                *self.aerials.entry(u.id).or_insert(0.0) += seconds;
            }
            let turn = Self::shaft_turn(u, seconds);
            if turn != 0.0 {
                let a = self.angles.entry(u.id).or_insert(0.0);
                *a = (*a + turn).rem_euclid(std::f64::consts::TAU);
            }
            // Load: steady 0.3, raised at once by acceleration or deceleration, falling
            // back over a few seconds (an order change works the screws hard).
            let (last, load) = self
                .loads
                .entry(u.id)
                .or_insert((u.speed, SCREW_LOAD_STEADY));
            let accel = ((u.speed - *last) / seconds).abs();
            let target = SCREW_LOAD_STEADY
                + (1.0 - SCREW_LOAD_STEADY) * (accel / SCREW_LOAD_ACCEL).min(1.0) as f32;
            let fall = (-(seconds / SCREW_LOAD_DECAY)).exp() as f32;
            *load = target.max(SCREW_LOAD_STEADY + (*load - SCREW_LOAD_STEADY) * fall);
            *last = u.speed;
        }
    }

    /// How hard a unit's screws work (0..1; [`SCREW_LOAD_STEADY`] when unknown).
    pub fn load(&self, id: UnitId) -> f32 {
        self.loads.get(&id).map_or(SCREW_LOAD_STEADY, |l| l.1)
    }

    /// The clock of a unit's looping aerials (s): it runs while the unit is afloat.
    pub fn aerial_time(&self, id: UnitId) -> f64 {
        self.aerials.get(&id).copied().unwrap_or(0.0)
    }

    /// The shaft angle of a unit (radians).
    pub fn angle(&self, id: UnitId) -> f32 {
        self.angles.get(&id).copied().unwrap_or(0.0) as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unit(kind: UnitKind, alive: bool, rpm: f64) -> UnitView {
        UnitView {
            kind,
            alive,
            shaft_rpm: rpm,
            ..UnitView::default()
        }
    }

    #[test]
    fn fast_screws_step_by_the_blade_cap() {
        let dt = opensh_sim::time::DT;
        // 60 rpm: 2π rad/s, 0.31 rad a step, under the cap.
        let slow = unit(UnitKind::Ship, true, 60.0);
        let turn = PropellerPhases::shaft_turn(&slow, dt);
        assert!((turn - std::f64::consts::TAU * dt).abs() < 1e-12);
        // 400 rpm astern on a boat: 2.1 rad a step, held to the cap.
        let fast = unit(UnitKind::Submarine, true, -400.0);
        assert!((PropellerPhases::shaft_turn(&fast, dt) + BLADE_STEP_CAP).abs() < 1e-12);
        // Per step of the shown time: a second is twenty capped steps.
        assert!((PropellerPhases::shaft_turn(&fast, 1.0) + 20.0 * BLADE_STEP_CAP).abs() < 1e-9);
        // The aircraft's fixed rate is not capped.
        let plane = unit(UnitKind::Aircraft, true, 0.0);
        let turn = PropellerPhases::shaft_turn(&plane, dt);
        assert!((turn - AIRCRAFT_PROP_TURNS * std::f64::consts::TAU * dt).abs() < 1e-12);
    }

    #[test]
    fn a_lost_ships_screws_run_down_with_her_shafts() {
        let lost = unit(UnitKind::Ship, false, 30.0);
        assert_eq!(PropellerPhases::turns_per_second(&lost), 0.5);
        let mut phases = PropellerPhases::default();
        phases.advance(std::slice::from_ref(&lost), 0.1);
        assert!(phases.angle(lost.id) > 0.0);
        // A lost boat's stand.
        let boat = unit(UnitKind::Submarine, false, 30.0);
        assert_eq!(PropellerPhases::turns_per_second(&boat), 0.0);
    }
}
