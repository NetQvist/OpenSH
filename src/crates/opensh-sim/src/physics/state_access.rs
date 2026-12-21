//! The physics state's queries and orders by unit (helm, planes, battery, air, engines, pumps).

use super::*;

impl PhysicsState {
    /// The number of per-unit rows (`crate::save` checks a load kept it).
    pub(crate) fn row_count(&self) -> usize {
        self.rows.len()
    }

    /// A hull's sideways speed through the water (m/s, + starboard): a submarine's, or a
    /// ship's drift in her turns (`step::ship_turn`), both also from a torpedo hit's shove
    /// ([`super::impulse`]); 0 for other units.
    pub fn sway(&self, id: UnitId) -> f64 {
        self.rows.get(id.index()).map_or(0.0, |r| r.sway)
    }

    /// Adds `dv` (m/s, + starboard) to a submarine's sideways speed through the water: a
    /// collision's push across her heading (twoteam/behaviour_spec_two_team.md 6.18 (A): the
    /// sideways part is kept). Only a submarine keeps a collision's sway (a ship's is not
    /// built); false for any other unit.
    pub(crate) fn add_sway(&mut self, id: UnitId, dv: f64, submarine: bool) -> bool {
        match self.rows.get_mut(id.index()) {
            Some(r) if submarine && dv.is_finite() => {
                r.sway += dv;
                true
            }
            _ => false,
        }
    }

    /// Adds the row of a new unit.
    pub fn on_spawn(&mut self, _id: UnitId, class: &UnitClass) {
        let mut row = Row::default();
        row.waves.response = match &class.params {
            ClassParams::Ship(p) => Some(HullResponse::for_ship(p, false)),
            ClassParams::Submarine(p) => Some(HullResponse::for_ship(&p.ship, true)),
            ClassParams::Torpedo(_) | ClassParams::Aircraft(_) => None,
        };
        self.rows.push(row);
    }

    /// A unit's wave motion and the water around it this tick (all zero in a calm or
    /// unmodelled sea, for torpedoes and for units whose pose damage owns).
    pub fn waves(&self, id: UnitId) -> WaveView {
        self.rows
            .get(id.index())
            .map_or_else(WaveView::default, |r| r.waves.view())
    }

    /// Whether the player's orders wait for the crew to acknowledge them ([`orders`];
    /// on by default). Off, every order acts at once (tests, tools).
    pub fn set_crew_orders(&mut self, on: bool) {
        self.crew_orders = on;
        if !on {
            self.pending.clear();
        }
    }

    /// Orders of unit `id` given to the crew and not yet acknowledged (oldest first; the
    /// order indicators already show them, [`Self::helm`]; the machinery does not follow
    /// them yet, [`Self::answered`]).
    pub fn pending_orders(&self, id: UnitId) -> impl Iterator<Item = &orders::PendingOrder> {
        self.pending.iter().filter(move |p| p.unit == id)
    }

    /// The helm of a unit as ordered: the order indicators (ordered telegraph, speed,
    /// course and depth) show the player's newest orders at once, even while the crew has
    /// not yet answered them; `rudder` is the rudder's actual angle.
    pub fn helm(&self, id: UnitId) -> Helm {
        let row = &self.rows[id.index()];
        let mut helm = row.helm;
        for p in self.pending_orders(id) {
            indicate(&mut helm, &p.shown, &p.command);
        }
        helm
    }

    /// The helm as the crew has answered it (the answering telegraph needle and what the
    /// machinery follows; equal to [`Self::helm`] when no order waits).
    pub fn answered(&self, id: UnitId) -> Helm {
        self.rows[id.index()].helm
    }

    /// The rudder angle ordered (radians, + = starboard), shown at once; `None` while a
    /// course is ordered (the helmsman sets the rudder).
    pub fn ordered_rudder(&self, id: UnitId) -> Option<f64> {
        let row = self.rows.get(id.index())?;
        let mut ordered = row
            .helm
            .ordered_course
            .is_none()
            .then_some(row.rudder_order);
        for p in self.pending_orders(id) {
            match p.command {
                Command::Rudder(r) => ordered = Some(r),
                Command::Course(_) => ordered = None,
                _ => {}
            }
        }
        ordered
    }

    /// The diving planes' angles `[bow, stern]` (radians, + = set to rise: the bow planes'
    /// leading edge up, the stern planes' trailing edge up; 0 for units without planes).
    /// The planes set the path the boat holds ([`dive`]): the stern planes turn at
    /// [`dive::STERN_PLANE_RATE`], the bow planes only once rigged out.
    pub fn planes(&self, id: UnitId) -> [f64; 2] {
        self.rows.get(id.index()).map_or([0.0; 2], |r| r.planes)
    }

    /// How far the bow planes are rigged out, 0 (folded against the hull) ..= 1 (out).
    /// Folded flat against the hull surfaced, rigged out in [`dive::BOW_UNFOLD_TIME`] when
    /// a dive is ordered ([`dive::rig_bow_planes`]).
    pub fn bow_planes_out(&self, id: UnitId) -> f64 {
        self.rows.get(id.index()).map_or(0.0, |r| r.bow_out)
    }

    /// The hull's pitch rate from its moments (rad/s, + = bow up; 0 for units without one).
    pub fn pitch_rate(&self, id: UnitId) -> f64 {
        self.rows.get(id.index()).map_or(0.0, |r| r.pitch_rate)
    }

    /// Battery charge 0..1 (1 for units without a battery).
    pub fn battery(&self, id: UnitId) -> f64 {
        self.rows[id.index()].battery
    }

    /// Sets ship `id`'s throttle law for this tick ([`SpeedLaw`]; the AI sets it every tick
    /// it applies, the step uses it up). Ignored for units without a row.
    pub fn set_speed_law(&mut self, id: UnitId, law: SpeedLaw) {
        if let Some(row) = self.rows.get_mut(id.index()) {
            row.law = law;
        }
    }

    /// Sets the battery charge 0..1 (scenario scripts and tests).
    pub fn set_battery(&mut self, id: UnitId, charge: f64) {
        if let Some(r) = self.rows.get_mut(id.index()) {
            r.battery = charge.clamp(0.0, 1.0);
        }
    }

    /// HP air left as a share of the capacity (1 for units without tanks; `supplies`).
    pub fn air(&self, id: UnitId) -> f64 {
        self.rows.get(id.index()).map_or(1.0, |r| r.air)
    }

    /// Sets the HP air left, 0..1 (`supplies`: torpedo launches, diesel starts, resupply).
    pub fn set_air(&mut self, id: UnitId, share: f64) {
        if let Some(r) = self.rows.get_mut(id.index()) {
            r.air = share.clamp(0.0, 1.0);
        }
    }

    /// Main ballast tanks flooded, 0 (surfaced trim) ..1 (diving trim; 0 for ships).
    pub fn main_flooded(&self, id: UnitId) -> f64 {
        self.rows.get(id.index()).map_or(0.0, |r| r.flood)
    }

    /// Sets the main ballast flooded, 0..1 (tests and scenarios: a boat that surfaced with
    /// water still in her tanks). Takes effect after the unit's first tick, which sets the
    /// tanks from the spawn depth.
    pub fn set_main_flooded(&mut self, id: UnitId, share: f64) {
        if let Some(r) = self.rows.get_mut(id.index()) {
            r.flood = share.clamp(0.0, 1.0);
        }
    }

    /// The dive (negative) tank flooded, 0..1; [`dive::DIVE_TANK_TRIM`] is neutral (ships
    /// keep it there).
    pub fn dive_tank(&self, id: UnitId) -> f64 {
        self.rows
            .get(id.index())
            .map_or(dive::DIVE_TANK_TRIM, |r| r.negative)
    }

    /// True while a crash dive is in progress.
    pub fn crash_diving(&self, id: UnitId) -> bool {
        self.rows[id.index()].crash
    }

    /// Engine output as a signed fraction of flank speed (follows the telegraph).
    pub fn throttle(&self, id: UnitId) -> f64 {
        self.rows[id.index()].throttle
    }

    /// The snorkel is ordered up (it may not be working: too deep, too fast, valve shut).
    pub fn snorkel_ordered(&self, id: UnitId) -> bool {
        self.rows.get(id.index()).is_some_and(|r| r.snorkel_ordered)
    }

    /// The diesels run on the snorkel (submerged, head valve open).
    pub fn snorkelling(&self, id: UnitId) -> bool {
        self.rows.get(id.index()).is_some_and(|r| r.snorkelling)
    }

    /// The diesels run (surfaced on diesels, or on the snorkel; submarines only).
    pub fn diesels_running(&self, id: UnitId) -> bool {
        self.rows.get(id.index()).is_some_and(|r| r.diesels)
    }

    /// Share of the diesels' power available while they run (0..1): full surfaced and on the
    /// snorkel, fading as she passes her engines' line ([`dive::diesel_power`]); 0 when
    /// they do not run.
    pub fn diesel_power(&self, id: UnitId) -> f64 {
        self.rows.get(id.index()).map_or(0.0, |r| {
            if !r.diesels {
                0.0
            } else if r.snorkelling || r.under_clock <= 0.0 {
                1.0
            } else {
                dive::diesel_power(r.under_clock)
            }
        })
    }

    /// The changeover counts the boat fully submerged: [`dive::SUBMERGE_TIME`] after she
    /// left her surfaced trim ([`SubmarineParams::surfaced`]) and stayed off it.
    pub fn counts_submerged(&self, id: UnitId) -> bool {
        self.rows
            .get(id.index())
            .is_some_and(|r| r.under_clock >= dive::SUBMERGE_TIME)
    }

    /// The motors are engaged (a submarine; the battery drains with them).
    pub fn motors_engaged(&self, id: UnitId) -> bool {
        self.rows.get(id.index()).is_some_and(|r| r.motors)
    }

    /// A submarine's shaft revolutions per minute now (signed, negative = astern): the
    /// plant's power at the throttle, [`dive::SHAFT_TAU`] behind (0 for other units).
    pub fn shaft_rpm(&self, id: UnitId) -> f64 {
        self.rows.get(id.index()).map_or(0.0, |r| r.shaft_rpm)
    }

    /// The boat is on standard propulsion ([`Command::Propulsion`]; false: recharge mode).
    pub fn standard_propulsion(&self, id: UnitId) -> bool {
        self.rows
            .get(id.index())
            .is_some_and(|r| r.standard_propulsion)
    }

    /// The wind's cut of the unit's ordered speed (the share kept; [`heavy_weather`], GWX),
    /// if any.
    pub fn storm_cap(&self, id: UnitId) -> Option<f64> {
        self.rows.get(id.index()).and_then(|r| r.storm_cap)
    }

    /// The wave field's height scale where the unit is (`weather::local_sea`; 1: one sea).
    pub fn sea_scale(&self, id: UnitId) -> f64 {
        self.rows.get(id.index()).map_or(1.0, |r| r.sea_scale)
    }

    /// A diesel charges the battery this tick: the diesels run in recharge mode.
    pub fn charging(&self, id: UnitId) -> bool {
        self.rows
            .get(id.index())
            .is_some_and(|r| r.diesels && !r.standard_propulsion)
    }

    /// What the diesels do besides driving this tick, as the last step ran it: a declutched
    /// charge with both whole, a shared one with one damaged, or none ([`ChargeMode`]).
    pub fn charge_mode(&self, id: UnitId) -> ChargeMode {
        match self.rows.get(id.index()) {
            Some(r) if r.declutched => ChargeMode::Declutched,
            Some(Row {
                shared_charge: Some(x),
                ..
            }) => ChargeMode::Shared { x: *x },
            _ => ChargeMode::None,
        }
    }

    /// Rigged for silent running, the crew pumps its trim water anyway: the boat sank more
    /// than [`vertical::CrewTrim::silent_slip`] past the ordered depth or lost
    /// [`crate::damage::SILENT_PUMP_LIMIT`] of its reserve (until back within a quarter of
    /// the slip and under half the limit). Only with the extra `crew_trim_compensation`
    /// ([`vertical::crew_trim`]); always false without it: silent running never stops the
    /// pumps.
    pub fn pumps_anyway(&self, id: UnitId) -> bool {
        self.rows.get(id.index()).is_some_and(|r| r.pumps_anyway)
    }

    /// Water the crew holds in the trim tanks beyond their half fill (kg, + = taken in, − =
    /// pumped out), trimming against damage water with the extra `crew_trim_compensation`;
    /// 0 without it (the trim tanks stay half full).
    pub fn trim_water(&self, id: UnitId) -> f64 {
        self.rows.get(id.index()).map_or(0.0, |r| r.pumped)
    }

    /// The crew's trim pumps are discharging water overboard (the extra
    /// `crew_trim_compensation`; false without it).
    pub fn pumping(&self, id: UnitId) -> bool {
        self.rows.get(id.index()).is_some_and(|r| r.pumping)
    }

    /// Takes the damage water pumped overboard since the last call, as a share of the
    /// boat's reserve buoyancy (`damage` empties the compartments by it).
    pub(crate) fn take_pumped_out(&mut self, id: UnitId) -> f64 {
        self.rows
            .get_mut(id.index())
            .map_or(0.0, |r| std::mem::take(&mut r.pumped_out))
    }
}
