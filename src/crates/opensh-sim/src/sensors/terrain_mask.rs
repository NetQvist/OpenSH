//! Terrain hides contacts from the player's sensors (`documentation/simulation/sensors.md`,
//! "Terrain"). Part of [`super`].
//!
//! A player boat's sensor does not gain, and drops at once, a contact when the terrain rises
//! above the straight line from the sensor (its height on the boat) to a point at
//! [`TARGET_SHARE`] of the target's height above the sea at the target (*reference*; an
//! aircraft: the aircraft itself, at its altitude). Every
//! player sensor: the watch (bridge or periscope), the hydrophone, the active sonar and the
//! radar. The enemy's sensors have no terrain test.
//!
//! The test runs after the sensor passes ([`update`], from `pass::update`), as a filter on the
//! player boats' contacts of this tick: a contact gained this tick behind terrain is put back
//! as it stood before the tick (its gain report withdrawn); a contact held from before is
//! dropped (`ContactLost` for the watch). A contact gained this tick is tested at once; one
//! held from before every [`HELD_RECHECK_TICKS`] (staggered by observer and target, the same
//! ticks the watch re-evaluates it), so a contact passing behind terrain is lost within
//! 0.25 s. The terrain is read through the sea floor (`crate::seabed`, depth positive down,
//! land negative), sampled along the line every [`SAMPLE_STEP`] (the tunable
//! `sensors.terrain_sample_step`). Without a floor source nothing is hidden. Read-only on the
//! terrain, deterministic, nothing saved (the contacts are saved already).

use glam::DVec2;

use super::*;
use crate::seabed::SeabedState;
use crate::tunables::Tunable;

/// Share of the target's height above the sea at which the line of sight from a player
/// sensor ends at the target. *Reference.*
pub const TARGET_SHARE: f64 = 0.3;
/// Spacing of the terrain samples along the line (m). The floor source gives no cell size;
/// 100 m is half the coast mask's pixel, the finest step the terrain's land and sea
/// boundary resolves. *Ours.*
pub const SAMPLE_STEP: f64 = 100.0;

/// True when the terrain rises above the straight line from `from` to `to` (mission frame;
/// `y` the height above the sea, m) anywhere between them, sampled every [`SAMPLE_STEP`].
/// No floor source, or no floor known along the line: nothing blocks.
pub fn blocked(seabed: &SeabedState, from: DVec3, to: DVec3) -> bool {
    blocked_with(seabed, from, to, SAMPLE_STEP)
}

/// [`blocked`] with the sample spacing `step` (m).
pub fn blocked_with(seabed: &SeabedState, from: DVec3, to: DVec3, step: f64) -> bool {
    lines_blocked(seabed, flat(from), [Some(from.y)], to, step)[0]
}

/// The mission frame's (x, z) of `p`.
fn flat(p: DVec3) -> DVec2 {
    DVec2::new(p.x, p.z)
}

/// The fractions of a line `length` m long at which the terrain is sampled: evenly spaced, no
/// more than `step` apart, the ends left out (the sensor's and the target's own water). A line
/// no longer than one step has none.
pub fn samples(length: f64, step: f64) -> impl Iterator<Item = f64> {
    let n = if length.is_finite() && length > 0.0 && step.is_finite() && step > 0.0 {
        (length / step).ceil().min(u32::MAX as f64) as u32
    } else {
        0
    };
    (1..n).map(move |k| f64::from(k) / f64::from(n))
}

/// For each sensor height in `heights` (m above the sea; `None`: not asked), whether the
/// terrain rises above the line from that height at `from` (x, z) to `to`: one walk along the
/// line for all of them, ending as soon as every line asked is blocked.
fn lines_blocked<const N: usize>(
    seabed: &SeabedState,
    from: DVec2,
    heights: [Option<f64>; N],
    to: DVec3,
    step: f64,
) -> [bool; N] {
    let mut out = [false; N];
    if !seabed.has_source() || heights.iter().all(Option::is_none) {
        return out;
    }
    let d = flat(to) - from;
    for f in samples(d.length(), step) {
        let p = from + d * f;
        let Some(depth) = seabed.depth_at(p.x, p.y) else {
            continue;
        };
        let ground = -depth;
        let mut open = false;
        for (k, h) in heights.iter().enumerate() {
            let Some(h) = *h else { continue };
            if !out[k] {
                out[k] = ground > h + (to.y - h) * f;
                open |= !out[k];
            }
        }
        if !open {
            break;
        }
    }
    out
}

/// The player's sensors the terrain test covers, as indices into its height arrays.
const EYES: usize = 0;
const HYDROPHONE: usize = 1;
const SONAR: usize = 2;
const RADAR: usize = 3;

/// One sensor's tracks of a player boat, in target order.
type Tracks = Vec<(usize, Track)>;

/// The player boats' tracks before this tick's passes (`pass::update` notes them), so a
/// contact the terrain hides as it is gained can be put back as it stood. Reused every tick.
#[derive(Debug, Default)]
pub(super) struct Before {
    /// Per player boat: its watch's tracks, in target order.
    eyes: Vec<(usize, Tracks)>,
    /// Per player boat: its hydrophone's and its sonar's tracks, in target order.
    ears: Vec<(usize, [Tracks; 2])>,
}

impl Before {
    /// Notes the player boats' watch tracks (before the visual passes). Nothing without a
    /// floor source.
    pub(super) fn note_eyes(&mut self, state: &SimState) {
        let mut rows = std::mem::take(&mut self.eyes);
        let mut spare = rows.drain(..).map(|(_, v)| v).collect::<Vec<_>>();
        if state.seabed.has_source() {
            for o in players(state) {
                let mut v = spare.pop().unwrap_or_default();
                copy_row(state.sensors.tracks.row(o), &mut v);
                rows.push((o, v));
            }
        }
        self.eyes = rows;
    }

    /// Notes the player boats' hydrophone and sonar tracks (before the acoustic passes).
    pub(super) fn note_ears(&mut self, state: &SimState) {
        let mut rows = std::mem::take(&mut self.ears);
        let mut spare = rows.drain(..).map(|(_, v)| v).collect::<Vec<_>>();
        if state.seabed.has_source() {
            let tables = state.sensors.acoustic.tables();
            for o in players(state) {
                let mut v = spare.pop().unwrap_or_default();
                for (k, table) in tables.iter().enumerate() {
                    copy_row(table.row(o), &mut v[k]);
                }
                rows.push((o, v));
            }
        }
        self.ears = rows;
    }

    /// `o`'s watch track of `t` before the passes (a fresh one if it had none).
    fn eyes_of(&self, o: usize, t: usize) -> Track {
        self.eyes
            .iter()
            .find(|(b, _)| *b == o)
            .and_then(|(_, v)| find(v, t))
            .unwrap_or_default()
    }

    /// `o`'s hydrophone (`k` 0) or sonar (1) track of `t` before the passes.
    fn ears_of(&self, o: usize, k: usize, t: usize) -> Track {
        self.ears
            .iter()
            .find(|(b, _)| *b == o)
            .and_then(|(_, v)| find(&v[k], t))
            .unwrap_or_default()
    }
}

fn copy_row(row: Option<&TrackRow>, out: &mut Tracks) {
    out.clear();
    if let Some(row) = row {
        out.extend(row.iter().map(|(t, k)| (t, *k)));
    }
}

fn find(v: &[(usize, Track)], t: usize) -> Option<Track> {
    v.binary_search_by_key(&t, |(j, _)| *j).ok().map(|i| v[i].1)
}

/// The player boats that look (alive, not removed), by index.
fn players(state: &SimState) -> impl Iterator<Item = usize> + '_ {
    state.live_ids().map(UnitId::index).filter(|&o| {
        let u = &state.units[o];
        u.player && u.alive && !u.removed
    })
}

/// One contact of a player boat to test: which of its sensors hold it and whether each
/// gained it this tick.
#[derive(Debug, Clone, Copy, Default)]
struct Held {
    target: usize,
    /// Per sensor ([`EYES`] ..): held, and gained this tick.
    held: [bool; 4],
    gained: [bool; 4],
}

/// The terrain filter on the player boats' contacts after this tick's passes (module docs).
/// `before`: their tracks before the passes; `first_event`: the first event of this tick's
/// sensor step (only those can be withdrawn).
pub(super) fn update(
    state: &mut SimState,
    events: &mut Vec<SimEvent>,
    before: &Before,
    first_event: usize,
) {
    if !state.seabed.has_source() {
        return;
    }
    let tick = state.tick;
    let step = state.tunables.get(Tunable::TerrainSampleStep);
    let share = state.tunables.get(Tunable::TerrainTargetShare);
    let observers: Vec<usize> = players(state).collect();
    let mut held: Vec<Held> = Vec::new();
    for o in observers {
        gather(state, before, o, &mut held);
        let due = |t: usize| (tick.0 + o as u64 + t as u64).is_multiple_of(HELD_RECHECK_TICKS);
        held.retain(|h| (0..4).any(|k| h.gained[k] || (h.held[k] && due(h.target))));
        if held.is_empty() {
            continue;
        }
        let heights = sensor_heights(state, o);
        let from = flat(state.bodies[o].position);
        for h in &held {
            let Some(to) = target_point(state, h.target, share) else {
                continue;
            };
            let asked: [Option<f64>; 4] = std::array::from_fn(|k| {
                (h.gained[k] || (h.held[k] && due(h.target)))
                    .then_some(heights[k])
                    .flatten()
            });
            let hidden = lines_blocked(&state.seabed, from, asked, to, step);
            hide(state, events, before, first_event, (o, h), hidden);
        }
    }
}

/// The contacts of player boat `o` that any of its sensors holds after the passes, into
/// `out` (cleared), in target order.
fn gather(state: &SimState, before: &Before, o: usize, out: &mut Vec<Held>) {
    out.clear();
    let tick = state.tick;
    let mut note = |t: usize, k: usize, gained: bool| {
        let i = match out.binary_search_by_key(&t, |h| h.target) {
            Ok(i) => i,
            Err(i) => {
                out.insert(
                    i,
                    Held {
                        target: t,
                        ..Held::default()
                    },
                );
                i
            }
        };
        out[i].held[k] = true;
        out[i].gained[k] = gained;
    };
    if let Some(row) = state.sensors.tracks.row(o) {
        for (t, _) in row.iter().filter(|(_, k)| k.held) {
            note(t, EYES, !before.eyes_of(o, t).held);
        }
    }
    for (k, table) in state.sensors.acoustic.tables().iter().enumerate() {
        if let Some(row) = table.row(o) {
            for (t, _) in row.iter().filter(|(_, k)| k.held) {
                note(t, HYDROPHONE + k, !before.ears_of(o, k, t).held);
            }
        }
    }
    for k in state.sensors.radar.tracks(UnitId(o as u32)) {
        note(k.target.index(), RADAR, k.first == tick);
    }
}

/// The height above the sea of each of player boat `o`'s sensors (m; `None`: it has none
/// that looks now): the watch's eye (bridge or periscope head), the hydrophone and the sonar
/// at the keel, the radar's aerial.
fn sensor_heights(state: &SimState, o: usize) -> [Option<f64>; 4] {
    let id = UnitId(o as u32);
    let info = &state.units[o];
    let body = &state.bodies[o];
    let Some(dims) = state.damage.hull(id) else {
        return [None; 4];
    };
    let eye = super::sight::eye_height(
        info.kind,
        body,
        dims.height,
        state.on_surface(id),
        super::periscope::eye(state, id),
    );
    let keel = body.position.y - dims.draft;
    // The radar's own aerial height above the sea (`radar`'s look uses it whatever the depth).
    let aerial = super::radar::AERIAL_HEIGHT;
    let mut out = [None; 4];
    out[EYES] = eye;
    out[HYDROPHONE] = Some(keel);
    out[SONAR] = Some(keel);
    out[RADAR] = Some(aerial);
    out
}

/// The end of the line of sight at target `t`: a hull's point at [`TARGET_SHARE`] (`share`)
/// of its top's height above the sea (nothing below the sea) over its position; an aircraft
/// itself, at its altitude (the share is of a hull's height, not of the air under an
/// aircraft). `None` for a unit that is no hull or aircraft or has left the scenario.
fn target_point(state: &SimState, t: usize, share: f64) -> Option<DVec3> {
    let info = state.units.get(t)?;
    if info.removed {
        return None;
    }
    let body = &state.bodies[t];
    let y = match info.kind {
        UnitKind::Aircraft => body.position.y.max(0.0),
        UnitKind::Ship | UnitKind::Submarine => {
            let top = state.damage.hull(UnitId(t as u32))?.height + body.position.y;
            share * top.max(0.0)
        }
        _ => return None,
    };
    Some(DVec3::new(body.position.x, y, body.position.z))
}

/// Hides contact `h` of player boat `o` from the sensors `hidden` marks: a contact gained
/// this tick is put back as it stood before the passes and its report withdrawn; one held
/// from before is dropped now.
fn hide(
    state: &mut SimState,
    events: &mut Vec<SimEvent>,
    before: &Before,
    first_event: usize,
    (o, h): (usize, &Held),
    hidden: [bool; 4],
) {
    let tick = state.tick;
    let (observer, target, t) = (UnitId(o as u32), UnitId(h.target as u32), h.target);
    if hidden[EYES] {
        let track = state.sensors.tracks.track_mut(o, t);
        if h.gained[EYES] {
            *track = before.eyes_of(o, t);
            withdraw(events, first_event, |k| {
                matches!(*k, SimEventKind::ContactGained { observer: a, target: b }
                    if a == observer && b == target)
            });
        } else {
            track.held = false;
            track.lost_at = Some(tick);
            events.push(SimEvent {
                tick,
                kind: SimEventKind::ContactLost { observer, target },
            });
        }
        track.in_view = false;
        track.eta = None;
    }
    let tables = state.sensors.acoustic.tables_mut();
    for (k, table) in tables.into_iter().enumerate() {
        if !hidden[HYDROPHONE + k] {
            continue;
        }
        let track = table.track_mut(o, t);
        if h.gained[HYDROPHONE + k] {
            *track = before.ears_of(o, k, t);
            // A ping heard from behind the terrain is not heard: it does not wait to make
            // the contact once the line clears.
            track.progress = 0.0;
        } else {
            track.held = false;
            track.lost_at = Some(tick);
        }
        track.eta = None;
    }
    if hidden[HYDROPHONE] {
        // The sound man reports nothing of it this tick (gained or described anew).
        withdraw(events, first_event, |k| {
            matches!(k, SimEventKind::SoundContact { observer: a, contact }
                if *a == observer && contact.target == target)
        });
    }
    if hidden[RADAR] {
        if let Some(tracks) = state.sensors.radar.tracks_mut(observer) {
            tracks.retain(|k| k.target != target);
        }
        if h.gained[RADAR] {
            withdraw(events, first_event, |k| {
                matches!(k, SimEventKind::RadarContact { observer: a, contact }
                    if *a == observer && contact.target == target)
            });
        }
    }
}

/// Removes the events from `first` on that `which` picks.
fn withdraw(events: &mut Vec<SimEvent>, first: usize, which: impl Fn(&SimEventKind) -> bool) {
    let mut i = first.min(events.len());
    while i < events.len() {
        if which(&events[i].kind) {
            events.remove(i);
        } else {
            i += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::seabed::SeabedSource;

    /// Open sea 100 m deep with a block of land `height` m high over x in `x` and z in `z`.
    #[derive(Debug)]
    struct Island {
        x: (f64, f64),
        z: (f64, f64),
        height: f64,
    }

    impl SeabedSource for Island {
        fn depth_at(&self, x: f64, z: f64) -> Option<f64> {
            let inside = (self.x.0..=self.x.1).contains(&x) && (self.z.0..=self.z.1).contains(&z);
            Some(if inside { -self.height } else { 100.0 })
        }
    }

    fn floor(source: impl SeabedSource + 'static) -> SeabedState {
        let mut s = SeabedState::default();
        s.set_source(Some(Arc::new(source)));
        s
    }

    #[test]
    fn an_island_hides_what_lies_behind_it() {
        // A 50 m island 2 km north, 200 m deep along the line; a ship's 30 % point 4 km on.
        let seabed = floor(Island {
            x: (-500.0, 500.0),
            z: (-2100.0, -1900.0),
            height: 50.0,
        });
        let eye = DVec3::new(0.0, 5.0, 0.0);
        let behind = DVec3::new(0.0, 0.3 * 30.0, -4000.0);
        assert!(blocked(&seabed, eye, behind));
        // Past its end the line runs clear (the line crosses z = -2 km at x / 2).
        assert!(!blocked(&seabed, eye, DVec3::new(1200.0, 9.0, -4000.0)));
        // Short of the island nothing is in the way.
        assert!(!blocked(&seabed, eye, DVec3::new(0.0, 9.0, -1500.0)));
        // An aircraft high above it is seen over it (the line ends at the aircraft).
        assert!(!blocked(&seabed, eye, DVec3::new(0.0, 800.0, -4000.0)));
    }

    #[test]
    fn the_line_ends_at_a_share_of_the_targets_height_not_its_masts() {
        // A 15 m ridge halfway to a ship with 60 m masts: the masts stand clear of it, the
        // 30 % point (18 m) does not.
        let seabed = floor(Island {
            x: (-1000.0, 1000.0),
            z: (-2050.0, -1950.0),
            height: 15.0,
        });
        let eye = DVec3::new(0.0, 5.0, 0.0);
        let mast_top = DVec3::new(0.0, 60.0, -4000.0);
        assert!(!blocked(&seabed, eye, mast_top));
        assert!(blocked(
            &seabed,
            eye,
            DVec3::new(0.0, TARGET_SHARE * 60.0, -4000.0)
        ));
    }

    #[test]
    fn no_floor_source_hides_nothing() {
        let seabed = SeabedState::default();
        assert!(!blocked(
            &seabed,
            DVec3::new(0.0, 5.0, 0.0),
            DVec3::new(0.0, 0.0, -9000.0)
        ));
        // A floor with no land along the line hides nothing either.
        let sea = floor(crate::seabed::FlatSeabed(40.0));
        assert!(!blocked(
            &sea,
            DVec3::new(0.0, -5.0, 0.0),
            DVec3::new(0.0, 0.0, -9000.0)
        ));
    }

    #[test]
    fn sampling_never_steps_over_a_cell() {
        for length in [
            0.0, 50.0, 100.0, 101.0, 250.0, 999.9, 1000.0, 4321.0, 17_000.0,
        ] {
            let f: Vec<f64> = samples(length, SAMPLE_STEP).collect();
            let mut at = vec![0.0];
            at.extend(f.iter().map(|f| f * length));
            at.push(length);
            for w in at.windows(2) {
                assert!(w[1] - w[0] <= SAMPLE_STEP + 1e-9, "{length}: {w:?}");
                assert!(w[1] > w[0] || length == 0.0, "{length}: {w:?}");
            }
        }
        // A ridge one step wide anywhere between the ends is found, whatever its offset.
        let eye = DVec3::new(0.0, 5.0, 0.0);
        let target = DVec3::new(0.0, 5.0, -3333.0);
        for k in 1..300 {
            let start = -3200.0 + f64::from(k) * 10.0;
            let seabed = floor(Island {
                x: (-10.0, 10.0),
                z: (start - SAMPLE_STEP, start),
                height: 6.0,
            });
            assert!(blocked(&seabed, eye, target), "ridge at {start}");
        }
    }

    #[test]
    fn one_walk_answers_every_sensor_height() {
        // A 2 m reef halfway: the line from a 6 m aerial to the sea at the target runs about
        // 3 m over it, the line from a keel 5 m down below it; a sensor not asked is not
        // tested.
        let seabed = floor(Island {
            x: (-100.0, 100.0),
            z: (-1050.0, -950.0),
            height: 2.0,
        });
        let to = DVec3::new(0.0, 0.0, -2000.0);
        let r = lines_blocked(
            &seabed,
            DVec2::ZERO,
            [Some(6.0), Some(-5.0), None, Some(20.0)],
            to,
            SAMPLE_STEP,
        );
        assert_eq!(r, [false, true, false, false]);
    }
}
