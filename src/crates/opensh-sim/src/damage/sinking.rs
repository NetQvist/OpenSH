//! The sinking wreck's motion: founder, plunge, capsize and break (part of [`super`]).

use super::*;
use opensh_core::math::smooth01_f64;

impl Sinking {
    /// The wreck's motion from its pose at the loss (`body`) and the loss mode: founder
    /// settles over 60 s + 0.02 s/t to deck awash, trimmed 8–20° by the heavier end and
    /// listed 5–20°; a plunge goes by its end in a third of that time, steepening to
    /// 35–60°; a capsize rolls her over to 150–175° in 30–70 s; a broken hull goes in
    /// 30–60 s, its heavier end first, 25–45°. *Guesses*; signs follow the pose, else a
    /// seeded coin. A broken hull whose model has sections (`sections`, the data's hull
    /// halves) stays level where it is for [`keel::SECTIONS_GONE`] while the sections roll
    /// over and go under on their own (drawn by the renderer), then goes down. The wreck comes to rest with its keel on the sea floor (`on_floor`: the
    /// reference point's height then, from `seabed`), else at [`WRECK_REST_DEPTH`]; in water
    /// shallower than the awash depth it settles onto the bottom with its upper works out
    /// of the water.
    pub(super) fn start(
        seed: u64,
        tick: Tick,
        id: UnitId,
        d: &HullProfile,
        body: &Body,
        (mode, sections): (LossMode, bool),
        on_floor: Option<f64>,
    ) -> Self {
        let r1 = unit_random(seed, tick, id, Stream::Loss.salt() + 1);
        let r2 = unit_random(seed, tick, id, Stream::Loss.salt() + 2);
        let r3 = unit_random(seed, tick, id, Stream::Loss.salt() + 3);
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
        let founder = (FOUNDER_BASE + FOUNDER_PER_TONNE * d.displacement).clamp(60.0, 600.0);
        let (seconds, trim, list) = match mode {
            LossMode::Founder => (
                founder,
                trim_sign * (8.0 + 12.0 * r1).to_radians(),
                list_sign * (5.0 + 15.0 * r2).to_radians(),
            ),
            LossMode::PlungeBow | LossMode::PlungeStern => (
                founder / 3.0,
                (if mode == LossMode::PlungeBow {
                    -1.0
                } else {
                    1.0
                }) * (35.0 + 25.0 * r1).to_radians(),
                list_sign * (3.0 + 12.0 * r2).to_radians(),
            ),
            LossMode::Capsize => (
                30.0 + 40.0 * r3,
                trim_sign * (3.0 + 7.0 * r1).to_radians(),
                list_sign * (150.0 + 25.0 * r2).to_radians(),
            ),
            LossMode::Break if sections => (keel::SECTIONS_GONE, 0.0, 0.0),
            LossMode::Break => (
                30.0 + 30.0 * r3,
                trim_sign * (25.0 + 20.0 * r1).to_radians(),
                list_sign * (5.0 + 15.0 * r2).to_radians(),
            ),
        };
        let y0 = body.position.y;
        let awash_y = if mode == LossMode::Break && sections {
            y0
        } else {
            -(d.freeboard() + 1.0)
        };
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
            trim,
            list,
            founder_seconds: seconds,
            awash_y: awash_y.max(rest_y),
            rest_y,
        }
    }
}

impl Sinking {
    /// A broken hull whose sections the renderer moves (it stays level, at its depth,
    /// for [`keel::SECTIONS_GONE`]): the only motion started so.
    #[expect(
        clippy::float_cmp,
        reason = "the exact values the break-up sets, untouched since"
    )]
    fn sections(&self) -> bool {
        self.founder_seconds == keel::SECTIONS_GONE
            && self.trim == 0.0
            && self.list == 0.0
            && self.awash_y == self.y0
    }
}

/// Drives a lost unit's body: founder (settles to deck awash, trims and lists), plunge
/// (accelerates down to a terminal speed, trim steepens), rest.
pub(super) fn sink_motion(state: &mut SimState, id: UnitId) {
    let i = id.index();
    let Some(mut s) = state.damage.rows[i].sinking else {
        return;
    };
    let body = &mut state.bodies[i];
    let t = state.tick.0.saturating_sub(s.since.0) as f64 * DT;
    // A hull broken in sections loses her way within seconds (the observed C2's
    // overturned part stayed by the fire on the water beside it).
    let decay = if s.sections() {
        keel::SECTIONS_SPEED_DECAY
    } else {
        WRECK_SPEED_DECAY
    };
    body.speed *= (-DT / decay).exp();
    body.turn_rate = 0.0;
    body.position += body.forward() * body.speed * DT;
    match s.phase {
        Phase::Founder => {
            // Already below the awash depth: straight down (a broken hull with sections
            // stays at its depth, awash = start).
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
    state.damage.rows[i].sinking = Some(s);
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
