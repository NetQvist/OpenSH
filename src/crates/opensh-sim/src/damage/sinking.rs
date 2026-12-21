//! The lost unit's way down (part of [`super`]): a ship goes down on her own buoyant body
//! (`physics::ship_body`; the physics moves her, the damage keeps flooding her hulk and lays
//! her to rest), a ship broken in two on the bodies of her halves ([`keel::Halves`]); a boat,
//! and a ship broken in two without hull halves, settle and go down by the founder motion.

use super::*;
use opensh_core::math::smooth01_f64;

impl Sinking {
    /// A lost boat's motion from her pose at the loss (`body`): she settles over 60 s +
    /// 0.02 s/t to deck awash, trimmed 8–20° by the heavier end and listed 5–20°, then goes
    /// down. *Guesses*; signs follow the pose, else a seeded coin. The wreck comes to rest
    /// with its keel on the sea floor (`on_floor`: the reference point's height then, from
    /// `seabed`), else at [`WRECK_REST_DEPTH`]; in water shallower than the awash depth it
    /// settles onto the bottom with its upper works out of the water.
    pub(super) fn start(
        seed: u64,
        tick: Tick,
        id: UnitId,
        d: &HullProfile,
        body: &Body,
        on_floor: Option<f64>,
    ) -> Self {
        let r1 = unit_random(seed, tick, id, Stream::Loss.salt() + 1);
        let r2 = unit_random(seed, tick, id, Stream::Loss.salt() + 2);
        let coin = |r: f64| if r < 0.5 { -1.0 } else { 1.0 };
        let trim_sign = if body.pitch.abs() > 1e-4 {
            body.pitch.signum()
        } else {
            coin(r1)
        };
        let list_sign = if body.roll.abs() > 1e-4 {
            body.roll.signum()
        } else {
            coin(r2)
        };
        let seconds = (FOUNDER_BASE + FOUNDER_PER_TONNE * d.displacement).clamp(60.0, 600.0);
        let y0 = body.position.y;
        let rest_y = match on_floor {
            // Keel on the floor, never above where she is now.
            Some(y) if y.is_finite() => y.min(y0),
            _ => -(WRECK_REST_DEPTH.max(-y0 + 50.0)),
        };
        Sinking {
            phase: Phase::Founder,
            since: tick,
            y0,
            pitch0: body.pitch,
            roll0: body.roll,
            trim: trim_sign * (8.0 + 12.0 * r1).to_radians(),
            list: list_sign * (5.0 + 15.0 * r2).to_radians(),
            founder_seconds: seconds,
            awash_y: (-(d.freeboard() + 1.0)).max(rest_y),
            rest_y,
        }
    }

    /// A ship broken in two whose model has no hull halves (nothing for her parts to go down
    /// as, [`keel::Halves`]): she settles to deck awash in [`BREAK_BASE`] + [`BREAK_SPREAD`] ×
    /// a seeded share seconds, her heavier end first, trimmed [`BREAK_TRIM`] and listed
    /// 5–20°, then goes down as a lost boat does ([`boat_motion`]; *guesses*, history: small
    /// escorts and deep-laden ships broken by one torpedo were under within one to five
    /// minutes; her own body, open to the sea through a torpedo hole and a torn girder, would
    /// be under in seconds). Signs follow the pose, else a seeded coin; she rests as
    /// [`Sinking::start`] has it.
    pub(super) fn broken(
        seed: u64,
        tick: Tick,
        id: UnitId,
        d: &HullProfile,
        body: &Body,
        on_floor: Option<f64>,
    ) -> Self {
        let r1 = unit_random(seed, tick, id, Stream::Loss.salt() + 1);
        let r3 = unit_random(seed, tick, id, Stream::Loss.salt() + 3);
        let mut s = Self::start(seed, tick, id, d, body, on_floor);
        s.founder_seconds = BREAK_BASE + BREAK_SPREAD * r3;
        s.trim = s.trim.signum() * (BREAK_TRIM.0 + BREAK_TRIM.1 * r1).to_radians();
        s
    }

    /// The motion is scripted ([`boat_motion`]): a boat's, or a ship broken without hull
    /// halves ([`Sinking::broken`]); a ship on her own body has no founder time.
    fn scripted(&self) -> bool {
        self.founder_seconds > 0.0
    }

    /// A lost ship: she goes down on her own buoyant body (phase `Plunge` until she comes
    /// to rest); the pose at the loss is kept. She comes to rest with her keel on the sea
    /// floor (`on_floor`, the reference point's height then; never above where she is), or
    /// is removed once below [`WRECK_REST_DEPTH`] (*reference*).
    pub(super) fn on_body(tick: Tick, body: &Body, on_floor: Option<f64>) -> Self {
        let y0 = body.position.y;
        let rest_y = match on_floor {
            Some(y) if y.is_finite() => y.min(y0).max(-WRECK_REST_DEPTH),
            _ => -WRECK_REST_DEPTH,
        };
        Sinking {
            phase: Phase::Plunge,
            since: tick,
            y0,
            pitch0: body.pitch,
            roll0: body.roll,
            trim: body.pitch,
            list: body.roll,
            founder_seconds: 0.0,
            awash_y: y0,
            rest_y,
        }
    }
}

impl DamageState {
    /// True while lost ship `id` goes down on her own buoyant body: the physics moves her
    /// (`physics::update`). Not once she rests, not while her halves carry her
    /// ([`keel::Halves`]), not on the break motion ([`Sinking::broken`]), never for boats.
    pub fn rides_body(&self, id: UnitId) -> bool {
        self.rows.get(id.index()).is_some_and(|r| {
            r.hull.is_some_and(|h| !h.submarine)
                && r.sinking
                    .is_some_and(|s| s.phase != Phase::Rest && !s.scripted())
        }) && self.keel.halves(id).is_none()
    }
}

/// Moves a lost unit on: a ship's hulk keeps flooding while the physics moves her body and
/// rests on the floor or is removed below the removal depth ([`hulk`]); a broken ship's
/// halves step ([`halves`]); a boat, and a ship broken without hull halves, follow the
/// scripted motion ([`boat_motion`]).
pub(super) fn sink_motion(state: &mut SimState, id: UnitId) {
    let i = id.index();
    let Some(mut s) = state.damage.rows[i].sinking else {
        return;
    };
    let ship = state.damage.rows[i].hull.is_some_and(|h| !h.submarine);
    if !ship || s.scripted() {
        boat_motion(state, id, &mut s);
    } else if s.phase != Phase::Rest {
        if state.damage.keel.halves(id).is_some() {
            halves(state, id, &mut s);
        } else {
            hulk(state, id, &mut s);
        }
    }
    state.damage.rows[i].sinking = Some(s);
}

/// A lost ship's hulk: open to the sea, she keeps flooding on her body's pose (her zones
/// and compartments, no pumps); her body is the physics'. With her reference point at or
/// below her rest height (keel on the floor, or the removal depth) she lies still: at rest,
/// and released once nothing burns on her (`SimState::release_spent`).
fn hulk(state: &mut SimState, id: UnitId, s: &mut Sinking) {
    let i = id.index();
    let pace = sinking_pace(state);
    let plan = state.damage.keel.plan(id);
    let body = state.bodies[i];
    let row = &mut state.damage.rows[i];
    if let (Some(m), Some(flood)) = (row.hull.and_then(|h| h.ship), row.flood.as_mut()) {
        flood.pose_from(&body);
        if let Some(p) = plan.as_deref().filter(|_| flood.zoned()) {
            flood_zones(p, flood, &m, &mut row.flooded, &body, pace);
        }
        flood.step_at(&m, &mut row.flooded, pace);
    }
    let body = &mut state.bodies[i];
    if body.position.y <= s.rest_y {
        body.position.y = s.rest_y;
        body.vertical_speed = 0.0;
        body.speed = 0.0;
        body.turn_rate = 0.0;
        s.phase = Phase::Rest;
    }
}

/// A broken ship's halves step on their own bodies ([`keel::Halves::step`]); her reference
/// point, which no hull holds now, keeps their way and stays level where she broke while
/// any part of them is above the sea, then follows the higher half's centre down. Once both
/// have gone she lies at the depth they reached: at rest.
fn halves(state: &mut SimState, id: UnitId, s: &mut Sinking) {
    let i = id.index();
    let Some(m) = state.damage.rows[i].hull.and_then(|h| h.ship) else {
        return;
    };
    let ud = match &state.class_of(id).params {
        ClassParams::Ship(p) => crate::physics::ship_body::ud_lines(p),
        _ => crate::physics::ship_body::UD_FALLBACK,
    };
    let opening = state.tunables.get(crate::tunables::Tunable::HalfOpening);
    let Some(Some(h)) = state.damage.keel.halves_mut(id) else {
        return;
    };
    h.step(&m, ud, opening, s.rest_y, DT);
    let (speed, gone, lowest) = (h.speed(), h.gone(), h.lowest());
    let under = h.top(&m) < 0.0;
    let highest = h.highest();
    let body = &mut state.bodies[i];
    body.speed = speed;
    body.turn_rate = 0.0;
    body.position += body.forward() * body.speed * DT;
    let y = if under {
        highest.min(body.position.y)
    } else {
        body.position.y
    };
    body.vertical_speed = (y - body.position.y) / DT;
    body.position.y = y;
    if gone {
        body.position.y = lowest.max(s.rest_y);
        body.speed = 0.0;
        s.phase = Phase::Rest;
    }
}

/// Drives a lost boat's body: founder (settles to deck awash, trims and lists), plunge
/// (accelerates down to a terminal speed, trim steepens), rest.
fn boat_motion(state: &mut SimState, id: UnitId, s: &mut Sinking) {
    let body = &mut state.bodies[id.index()];
    let t = state.tick.0.saturating_sub(s.since.0) as f64 * DT;
    body.speed *= (-DT / WRECK_SPEED_DECAY).exp();
    body.turn_rate = 0.0;
    body.position += body.forward() * body.speed * DT;
    match s.phase {
        Phase::Founder => {
            // Already below the awash depth: straight down.
            if s.y0 < s.awash_y {
                s.phase = Phase::Plunge;
            } else {
                let k = smooth01_f64(t / s.founder_seconds);
                body.position.y = s.y0 + (s.awash_y - s.y0) * k;
                body.pitch = s.pitch0 + (s.trim - s.pitch0) * k;
                body.roll = s.roll0 + (s.list - s.roll0) * k;
                body.vertical_speed = 0.0;
                if t >= s.founder_seconds {
                    s.phase = Phase::Plunge;
                }
            }
        }
        Phase::Plunge => {
            body.vertical_speed =
                (body.vertical_speed - PLUNGE_ACCELERATION * DT).max(-PLUNGE_SPEED);
            body.position.y += body.vertical_speed * DT;
            let steep = if s.trim.abs() > 30f64.to_radians() {
                s.trim
            } else {
                (s.trim * 1.8).clamp(-40f64.to_radians(), 40f64.to_radians())
            };
            body.pitch += (steep - body.pitch) * (DT / 20.0);
            body.roll += (s.list - body.roll) * (DT / 20.0);
            if body.position.y <= s.rest_y {
                body.position.y = s.rest_y;
                body.vertical_speed = 0.0;
                s.phase = Phase::Rest;
            }
        }
        Phase::Rest => {
            body.vertical_speed = 0.0;
            body.speed = 0.0;
        }
    }
}

/// Distance (m) from the hull of `unit` to `point` (`None` without a hull).
pub(crate) fn distance_to_hull(state: &SimState, unit: UnitId, point: DVec3) -> Option<f64> {
    let hull = state.damage.rows.get(unit.index())?.hull?;
    Some(hull_relation(&state.bodies[unit.index()], &hull.dims, point).0)
}

/// The point of a unit's hull box nearest to `point` (mission frame; `point` itself inside
/// it), as [`distance_to_hull`] measures; `None` for a unit without a hull.
pub(crate) fn nearest_on_hull(state: &SimState, unit: UnitId, point: DVec3) -> Option<DVec3> {
    let dims = state.damage.rows.get(unit.index())?.hull?.dims;
    let body = &state.bodies[unit.index()];
    let fwd = body.forward();
    let right = DVec3::new(body.heading.cos(), 0.0, body.heading.sin());
    let rel = point - body.position;
    let x = rel.dot(fwd).clamp(-dims.length / 2.0, dims.length / 2.0);
    let y = rel.y.clamp(-dims.draft, dims.freeboard());
    let z = rel.dot(right).clamp(-dims.beam / 2.0, dims.beam / 2.0);
    Some(body.position + fwd * x + DVec3::Y * y + right * z)
}

#[cfg(test)]
mod tests {
    use crate::physics::{HullDims, ShipParams};
    use crate::state::ClassParams;
    use crate::{Body, Side, SimState, UnitClass, UnitId, UnitKind};

    /// A stopped small merchant without a zone plan (her compartments from her hull's
    /// dimensions), in water whose floor is unknown.
    fn merchant() -> (SimState, UnitId) {
        ship_of(-1)
    }

    /// A stopped 78 m ship of the cfg `UnitType` `unit_type` without a zone plan.
    fn ship_of(unit_type: i32) -> (SimState, UnitId) {
        let mut state = SimState::new(1);
        state.realism.realistic_ship_sinking_time = false;
        let class = state.add_class(UnitClass {
            name: "small merchant".into(),
            model: String::new(),
            params: ClassParams::Ship(ShipParams {
                hull: HullDims {
                    length: 78.3,
                    beam: 10.6,
                    draught: 6.8,
                },
                mass: 2.325e6,
                unit_type,
                ..ShipParams::default()
            }),
        });
        let id = state.spawn(
            "ship",
            UnitKind::Ship,
            Side::Allies,
            class,
            false,
            Body::default(),
        );
        (state, id)
    }

    fn run(state: &mut SimState, seconds: f64) {
        let mut events = Vec::new();
        for _ in 0..(seconds / crate::time::DT).round() as usize {
            events.clear();
            crate::step::step(state, &[], &mut events);
        }
    }

    /// Her hit points spent, she is lost, opens to the sea and goes down on her own body:
    /// deck under within minutes, below the removal depth (500 m) she lies at rest and is
    /// removed. No script moves her: the physics carries her down.
    #[test]
    fn a_lost_hulk_goes_down_on_her_body_and_is_removed() {
        let (mut state, id) = merchant();
        run(&mut state, 5.0);
        assert!(
            state.bodies[id.index()].position.y.abs() < 1e-9,
            "she floats"
        );
        let hp = state.damage.rows[id.index()].hull.unwrap().hit_points;
        state.damage.rows[id.index()].damage = hp;
        run(&mut state, 1.0);
        assert!(!state.units[id.index()].alive);
        assert!(state.damage.rides_body(id));
        let mut under = None;
        let mut t = 0.0;
        while t < 1800.0 && !state.units[id.index()].released {
            run(&mut state, 1.0);
            t += 1.0;
            let y = state.bodies[id.index()].position.y;
            if under.is_none() && y < -10.0 {
                under = Some(t);
            }
        }
        eprintln!("ten metres down at {under:?} s, released at {t} s");
        assert!(under.is_some_and(|u| u < 900.0), "{under:?}");
        assert!(state.units[id.index()].released, "removed below 500 m");
        assert!(!state.damage.rides_body(id));
    }

    /// A lost tanker without a zone plan goes down too: her open tanks' water weighs as sea
    /// water once she is lost (the oil runs out), so she never hangs in the water for ever.
    #[test]
    fn a_lost_tanker_goes_down_too() {
        let (mut state, id) = ship_of(101);
        run(&mut state, 5.0);
        let hp = state.damage.rows[id.index()].hull.unwrap().hit_points;
        state.damage.rows[id.index()].damage = hp;
        let mut t = 0.0;
        while t < 1800.0 && !state.units[id.index()].released {
            run(&mut state, 1.0);
            t += 1.0;
        }
        assert!(
            state.units[id.index()].released,
            "removed below 500 m: {t} s"
        );
    }
}
