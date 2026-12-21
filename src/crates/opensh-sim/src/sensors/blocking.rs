//! Hulls block the look along a line. Part of [`super`]; model in
//! `documentation/simulation/sensors.md`, "Hulls block sight" and "Hulls hide contacts".
//!
//! - The enemy's eyes ([`blocked`]): another hull standing between an enemy eye and the boat
//!   blanks that eye's look for the round when it screens the whole sight corridor across the
//!   line of sight and its top stands above the line from just over the observer's top to the
//!   boat's top. The enemy's radar, hydrophone and sonar are not blocked.
//! - The player's sensors ([`Screens`]): a ship or boat whose whole outline stands behind
//!   other, taller hulls is not caught by any of them.

use super::*;

/// The corridor is this much wider than the observer's own seen length at its end (m;
/// `documentation/simulation/tuning.md`): the default of the tunable `sensors.corridor_margin`
/// ([`crate::tunables::Tunable::CorridorMargin`]), which the running simulation reads.
pub const CORRIDOR_MARGIN: f64 = 50.0;
/// The line of sight starts this far above the observer's top (m; "about 2 m").
pub const SIGHT_ABOVE_TOP: f64 = 2.0;
/// A hull nearer the observer than this along the line does not count (m; "more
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
    /// `extra` before the breadth floor (`documentation/simulation/tuning.md`; settled: the
    /// observer's end adds [`CORRIDOR_MARGIN`] there).
    pub fn seen_length(&self, los: f64, extra: f64) -> f64 {
        (self.length * (self.heading - los).sin().abs() + extra).max(self.beam)
    }
}

/// Whether `blocker` blanks the look from `observer` to `target`
/// (`documentation/simulation/tuning.md`): it lies along the line more than [`BLOCK_NEAR`] out from
/// the observer and short of the target; across the line it covers the whole sight corridor where
/// it stands, the corridor running from the observer's seen length plus `margin`
/// ([`CORRIDOR_MARGIN`] by default) at its end evenly to the target's seen length at the target's
/// end, and the blocker's whole seen width covers it: half its seen length less its centre's offset
/// from the line at least the corridor's half-width (settled; an overlap of the line is not
/// enough), distances from the hulls' centres; and its top stands above the straight line from
/// [`SIGHT_ABOVE_TOP`] over the observer's top to the target's top at its distance.
pub fn blocks(observer: &BlockHull, target: &BlockHull, blocker: &BlockHull, margin: f64) -> bool {
    let Some(line) = Line::between(observer, target) else {
        return false;
    };
    let Some((k, offset)) = line.place(blocker) else {
        return false;
    };
    let near = observer.seen_length(line.los, margin);
    let corridor = near + (target.seen_length(line.los, 0.0) - near) * k;
    if 0.5 * blocker.seen_length(line.los, 0.0) - offset.abs() < 0.5 * corridor {
        return false;
    }
    let from = observer.top + SIGHT_ABOVE_TOP;
    blocker.top > from + (target.top - from) * k
}

/// The line of sight from one hull's centre to another's.
struct Line {
    from: (f64, f64),
    /// Its direction (unit vector) and length (m).
    along: (f64, f64),
    length: f64,
    /// Its compass bearing.
    los: f64,
}

impl Line {
    /// The line from `a` to `b` (`None`: no more than [`BLOCK_NEAR`] apart).
    fn between(a: &BlockHull, b: &BlockHull) -> Option<Self> {
        let (dx, dz) = (b.x - a.x, b.z - a.z);
        let length = dx.hypot(dz);
        (length > BLOCK_NEAR).then(|| Self {
            from: (a.x, a.z),
            along: (dx / length, dz / length),
            length,
            los: dx.atan2(-dz),
        })
    }

    /// Where `hull`'s centre stands beside the line: the share of the way to its end and the
    /// distance across it (m, signed by the side); `None` when it stands no more than
    /// [`BLOCK_NEAR`] out or not short of the end.
    fn place(&self, hull: &BlockHull) -> Option<(f64, f64)> {
        let (bx, bz) = (hull.x - self.from.0, hull.z - self.from.1);
        let (ux, uz) = self.along;
        let along = bx * ux + bz * uz;
        (along > BLOCK_NEAR && along < self.length)
            .then(|| (along / self.length, bx * uz - bz * ux))
    }
}

/// The hulls that hide ships and boats from the player's sensors this tick: every live ship
/// and submarine in play, in id order (an aircraft neither hides nor is hidden). Empty
/// without a player's boat and with `RealisticSensors` off, when nothing is hidden. Noted
/// once a tick before the passes; nothing saved.
#[derive(Debug, Default)]
pub(crate) struct Screens {
    hulls: Vec<(UnitId, BlockHull)>,
}

impl Screens {
    /// Notes the hulls of the units in play `play` (in id order).
    pub(super) fn note(&mut self, state: &SimState, play: &[UnitId]) {
        self.hulls.clear();
        let looks = |id: UnitId| state.units[id.index()].alive;
        if !state.realism.realistic_sensors || !state.players().any(looks) {
            return;
        }
        self.hulls.extend(play.iter().filter_map(|&id| {
            let info = &state.units[id.index()];
            let stands = info.alive
                && matches!(info.kind, UnitKind::Ship | UnitKind::Submarine)
                && is_contact(&state.class_of(id).params);
            stands
                .then(|| hull_of(state, id))
                .flatten()
                .map(|h| (id, h))
        }));
    }

    fn hull(&self, id: UnitId) -> Option<&BlockHull> {
        let i = self.hulls.binary_search_by_key(&id.0, |(u, _)| u.0).ok()?;
        Some(&self.hulls[i].1)
    }

    /// Whether other hulls hide `target` from a sensor of the player's unit `observer` that
    /// stands `height` m above the sea (below it: negative): seen from the sensor, hulls
    /// between the two whose tops stand above the line to the target's top cover its outline
    /// (its seen length, [`BlockHull::seen_length`]) from edge to edge. One hull may cover
    /// all of it or several a part each; the order they are taken in plays no part.
    pub(super) fn hide(&self, observer: UnitId, height: f64, target: UnitId) -> bool {
        let (Some(o), Some(t)) = (self.hull(observer), self.hull(target)) else {
            return false;
        };
        let Some(line) = Line::between(o, t) else {
            return false;
        };
        // What is left of the outline (m across the line at the target).
        let half = 0.5 * t.seen_length(line.los, 0.0);
        let (mut left, mut right) = (-half, half);
        loop {
            let mut covered = false;
            for (id, hull) in &self.hulls {
                if *id == observer || *id == target {
                    continue;
                }
                let Some((k, offset)) = line.place(hull) else {
                    continue;
                };
                // Too far aside at any heading, or too low.
                if offset.abs() > 0.5 * hull.length.max(hull.beam) + half * k
                    || hull.top <= height + (t.top - height) * k
                {
                    continue;
                }
                let reach = 0.5 * hull.seen_length(line.los, 0.0);
                let (from, to) = ((offset - reach) / k, (offset + reach) / k);
                // A hull over an edge takes the outline back to its own; over both, all of it.
                match (from <= left && to > left, to >= right && from < right) {
                    (true, true) => return true,
                    (true, false) => left = to,
                    (false, true) => right = from,
                    (false, false) => continue,
                }
                covered = true;
            }
            // Another round while an edge moved: a hull already passed may go on from there.
            if !covered {
                return false;
            }
        }
    }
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
/// top shows `target_top` m above the sea (`documentation/simulation/guns-limits.md`): the hulls
/// near the line from the broad phase's index.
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

    /// The player's boat (unit 0, 5 m eye at the origin) looking 4 km north at a 120 m ship
    /// beam-on (unit 1, 20 m tall) past `between`; whether they hide her.
    fn hides(between: &[BlockHull]) -> bool {
        let mut hulls = vec![
            (UnitId(0), hull(0.0, 0.0, 90.0, 67.0, 6.0, 5.0)),
            (UnitId(1), hull(0.0, -4000.0, 90.0, 120.0, 16.0, 20.0)),
        ];
        hulls.extend((2..).map(UnitId).zip(between.iter().copied()));
        Screens { hulls }.hide(UnitId(0), 5.0, UnitId(1))
    }

    #[test]
    fn a_ship_behind_another_hull_is_hidden_while_all_of_her_is_covered() {
        assert!(!hides(&[]), "nothing between");
        // Half way out she needs 60 m of hull, and more than 12.5 m of height.
        let mid = |x: f64, heading: f64, length: f64, top: f64| {
            hull(x, -2000.0, heading, length, 10.0, top)
        };
        assert!(hides(&[mid(0.0, 90.0, 70.0, 15.0)]));
        assert!(!hides(&[mid(0.0, 0.0, 70.0, 15.0)]), "end-on: 10 m wide");
        assert!(!hides(&[mid(20.0, 90.0, 70.0, 15.0)]), "one end shows");
        assert!(!hides(&[mid(0.0, 90.0, 70.0, 12.0)]), "seen over her");
        // Beyond her, or as near as the boat's own side, a hull hides nothing.
        assert!(!hides(&[hull(0.0, -4100.0, 90.0, 300.0, 20.0, 40.0)]));
        assert!(!hides(&[hull(0.0, -0.5, 90.0, 300.0, 20.0, 40.0)]));
    }

    #[test]
    fn several_hulls_hide_a_ship_together_in_any_order() {
        let part = |x: f64| hull(x, -2000.0, 90.0, 30.0, 10.0, 15.0);
        let (a, b, c) = (part(-22.0), part(0.0), part(22.0));
        for order in [[a, b, c], [b, a, c], [c, a, b], [b, c, a]] {
            assert!(hides(&order), "{order:?}");
        }
        assert!(
            !hides(&[a, c]),
            "a gap in the middle leaves her edges only covered"
        );
        assert!(!hides(&[a, b]));
    }

    #[test]
    fn aircraft_neither_hide_nor_are_hidden() {
        // A unit without a noted hull (an aircraft) is never hidden, nor is anything when no
        // hull was noted (no realistic sensors).
        let wall = hull(0.0, -2000.0, 90.0, 300.0, 20.0, 40.0);
        let screens = Screens {
            hulls: vec![
                (UnitId(0), hull(0.0, 0.0, 90.0, 67.0, 6.0, 5.0)),
                (UnitId(2), wall),
            ],
        };
        assert!(!screens.hide(UnitId(0), 5.0, UnitId(7)));
        assert!(!Screens::default().hide(UnitId(0), 5.0, UnitId(1)));
    }
}
