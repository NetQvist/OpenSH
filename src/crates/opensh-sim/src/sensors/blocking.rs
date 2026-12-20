//! Hulls block the enemy's eyes (twoteam/ai_escorts_spec_two_team.md 2.7 (A; its A? settled
//! by answers_round9_sensors confA1 AI 2.7 (A))): another hull standing between an enemy eye and the boat blanks that eye's look
//! for the round when it screens the whole sight corridor across the line of sight and its
//! top stands above the line from just over the observer's top to the boat's top. Radar,
//! hydrophone and sonar are not blocked. Part of [`super`]; model in
//! `documentation/simulation/sensors.md`, "Hulls block sight".

use super::*;

/// The corridor is this much wider than the observer's own seen length at its end (m;
/// 2.7 (A)): the default of the tunable `sensors.corridor_margin`
/// ([`crate::tunables::Tunable::CorridorMargin`]), which the running simulation reads.
pub const CORRIDOR_MARGIN: f64 = 50.0;
/// The line of sight starts this far above the observer's top (m; 2.7 (A): "about 2 m").
pub const SIGHT_ABOVE_TOP: f64 = 2.0;
/// A hull nearer the observer than this along the line does not count (m; 2.7 (A): "more
/// than about 1 m out").
pub const BLOCK_NEAR: f64 = 1.0;

/// One hull for the blocking test: where it is (horizontal), its heading, length, breadth
/// and the height of its top above the sea (m).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BlockHull {
    pub x: f64,
    pub z: f64,
    pub heading: f64,
    pub length: f64,
    pub beam: f64,
    pub top: f64,
}

impl BlockHull {
    /// The hull's length seen across a line of sight on compass bearing `los`: length ×
    /// |sine of the angle between its heading and the line|, at least its breadth, plus
    /// `extra` before the breadth floor (2.7 (A), settled: the observer's end adds
    /// [`CORRIDOR_MARGIN`] there).
    pub fn seen_length(&self, los: f64, extra: f64) -> f64 {
        (self.length * (self.heading - los).sin().abs() + extra).max(self.beam)
    }
}

/// Whether `blocker` blanks the look from `observer` to `target` (2.7 (A)): it lies along
/// the line more than [`BLOCK_NEAR`] out from the observer and short of the target; across
/// the line it covers the whole sight corridor where it stands, the corridor running from
/// the observer's seen length plus `margin` ([`CORRIDOR_MARGIN`] by default) at its end evenly to the target's
/// seen length at the target's end, and the blocker's whole seen width covers it: half its
/// seen length less its centre's offset from the line at least the corridor's half-width
/// (2.7 (A), settled; an overlap of the line is not enough), distances from the hulls'
/// centres; and its top stands above the straight line from [`SIGHT_ABOVE_TOP`] over
/// the observer's top to the target's top at its distance.
pub fn blocks(observer: &BlockHull, target: &BlockHull, blocker: &BlockHull, margin: f64) -> bool {
    let (dx, dz) = (target.x - observer.x, target.z - observer.z);
    let distance = dx.hypot(dz);
    if distance <= BLOCK_NEAR {
        return false;
    }
    let (ux, uz) = (dx / distance, dz / distance);
    let (bx, bz) = (blocker.x - observer.x, blocker.z - observer.z);
    let along = bx * ux + bz * uz;
    if along <= BLOCK_NEAR || along >= distance {
        return false;
    }
    let offset = (bx * uz - bz * ux).abs();
    let los = dx.atan2(-dz);
    let k = along / distance;
    let near = observer.seen_length(los, margin);
    let corridor = near + (target.seen_length(los, 0.0) - near) * k;
    if 0.5 * blocker.seen_length(los, 0.0) - offset < 0.5 * corridor {
        return false;
    }
    let from = observer.top + SIGHT_ABOVE_TOP;
    blocker.top > from + (target.top - from) * k
}

/// A unit's hull for [`blocks`] (`None` without a hull profile): its top the model's
/// highest point above the waterline (`HullProfile::height`) where its body now floats.
pub(super) fn hull_of(state: &SimState, id: UnitId) -> Option<BlockHull> {
    let dims = state.damage.hull(id)?;
    let b = &state.bodies[id.index()];
    Some(BlockHull {
        x: b.position.x,
        z: b.position.z,
        heading: b.heading,
        length: dims.length,
        beam: dims.beam,
        top: dims.height + b.position.y,
    })
}

/// Whether any other shown hull blocks enemy eye `observer`'s look at boat `target` whose
/// top shows `target_top` m above the sea (2.7 (A)): the hulls near the line from the
/// broad phase's index.
pub(super) fn blocked(
    state: &SimState,
    index: &SweepIndex,
    observer: UnitId,
    target: UnitId,
    target_top: f64,
) -> bool {
    let (Some(o), Some(mut t)) = (hull_of(state, observer), hull_of(state, target)) else {
        return false;
    };
    t.top = target_top;
    let margin = state.tunables.get(crate::tunables::Tunable::CorridorMargin);
    let (mx, mz) = (0.5 * (o.x + t.x), 0.5 * (o.z + t.z));
    let half = 0.5 * (t.x - o.x).hypot(t.z - o.z);
    let mut hit = false;
    index.query(mx, mz, half, |b| {
        let b = UnitId(b);
        if hit || b == observer || b == target {
            return;
        }
        let info = &state.units[b.index()];
        if !info.alive || info.removed || !matches!(info.kind, UnitKind::Ship | UnitKind::Submarine)
        {
            return;
        }
        if let Some(h) = hull_of(state, b) {
            hit = blocks(&o, &t, &h, margin);
        }
    });
    hit
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hull(x: f64, z: f64, heading_deg: f64, length: f64, beam: f64, top: f64) -> BlockHull {
        BlockHull {
            x,
            z,
            heading: heading_deg.to_radians(),
            length,
            beam,
            top,
        }
    }

    #[test]
    fn a_broadside_merchant_near_the_boat_blocks_and_an_end_on_one_does_not() {
        // An escort 2 km south of a bow-on boat looking north (the line runs north, -z);
        // a 140 m merchant 100 m short of the boat, beam-on to the line, 20 m tall.
        let observer = hull(0.0, 0.0, 0.0, 90.0, 10.0, 15.0);
        let boat = hull(0.0, -2000.0, 0.0, 67.0, 6.0, 5.0);
        let merchant = hull(0.0, -1900.0, 90.0, 140.0, 18.0, 20.0);
        assert!(blocks(&observer, &boat, &merchant, CORRIDOR_MARGIN));
        // Near the escort the corridor is her seen length plus 50 m wide (50 m here, end-on
        // to the line; her breadth floors only the sum): beam-on
        // the merchant still covers it, end-on (18 m) it does not.
        let near_beam = hull(0.0, -200.0, 90.0, 140.0, 18.0, 20.0);
        assert!(blocks(&observer, &boat, &near_beam, CORRIDOR_MARGIN));
        let near_end = hull(0.0, -200.0, 0.0, 140.0, 18.0, 20.0);
        assert!(!blocks(&observer, &boat, &near_end, CORRIDOR_MARGIN));
        // Well to the side it does not screen the corridor.
        let aside = hull(70.0, -1900.0, 90.0, 140.0, 18.0, 20.0);
        assert!(!blocks(&observer, &boat, &aside, CORRIDOR_MARGIN));
        // Too low: under the line from 2 m over the escort's top to the boat's top.
        let low = hull(0.0, -1900.0, 90.0, 140.0, 18.0, 5.0);
        assert!(!blocks(&observer, &boat, &low, CORRIDOR_MARGIN));
        // Beyond the boat it hides nothing.
        let beyond = hull(0.0, -2100.0, 90.0, 140.0, 18.0, 20.0);
        assert!(!blocks(&observer, &boat, &beyond, CORRIDOR_MARGIN));
        // A narrower corridor (the tunable lowered): end-on near the escort now covers it.
        assert!(blocks(&observer, &boat, &near_end, 0.0));
    }
}
