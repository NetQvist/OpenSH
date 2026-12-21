//! Follow-on effects (`documentation/rendering/effects/follow-on-effects.md`):
//! the data effects' launchers (`opensh_fxdata::data_effects::EffectLauncher`).
//!
//! An effect the tracker starts (a burst, a zone effect, a follow-on), a fire starting on a
//! unit and a patch of burning oil appearing on the sea start the launchers of their data
//! effect: a plain list of pending launchers, each with its owner and when its delay is up.
//! From then on every effect update ([`EffectsTracker::observe`]) checks each one: with the
//! owner no more than [`LAUNCH_DROP`] below its height when the launcher started, the
//! linked effect starts under the owner (carried with it) and the launcher is done; with the
//! owner lower it waits and checks again. An owner that is gone takes its pending launchers
//! and its follow-ons with it. Everything is a function of the start times and the owners'
//! heights in the snapshots (simulation time).

use std::collections::BTreeMap;
use std::sync::Arc;

use opensh_fxdata::data_effects::EffectLauncher;
use opensh_render::{DataEffectId, ShipFireEffects};
use opensh_sim::fire::FireKind;

use super::*;

/// How far (m) an owner may lie below its height at the launcher's start for the launcher
/// to fire (*reference*: 0.2 of the data's length unit).
pub const LAUNCH_DROP: f64 = 2.0;
/// Most follow-on effects playing at once (*ours*: a guard against a ring of links without
/// delay; the data's launchers start a few per burning ship).
pub const MAX_FOLLOW_ONS: usize = 256;
/// Slack (s) on a launcher's due time against the snapshot's tick time.
const DUE_SLACK: f64 = 1e-6;

/// What carries a launcher or a follow-on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Owner {
    /// A burst, a zone effect or a follow-on, by its seed (unique: the tracker's counter
    /// times an odd constant).
    Effect(u32),
    /// The fire burning in a unit's burn zone.
    Fire(UnitId, u16),
    /// A patch of burning oil: its ship and spill tick.
    Oil(UnitId, u64),
}

/// Where an effect sits.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Anchor {
    /// A fixed point (mission frame).
    Fixed(DVec3),
    /// A point of a unit, in its own frame (engine frame, metres): carried with it.
    Unit { unit: UnitId, offset: Vec3 },
}

impl Anchor {
    /// The anchor moved by `offset` (in the unit's frame for a unit's point).
    fn shifted(self, offset: Vec3) -> Self {
        match self {
            Self::Fixed(p) => Self::Fixed(p + offset.as_dvec3()),
            Self::Unit { unit, offset: o } => Self::Unit {
                unit,
                offset: o + offset,
            },
        }
    }

    /// Where it is in `snap` (mission frame); `None` for a unit the snapshot lacks.
    fn point(self, snap: &Snapshot) -> Option<DVec3> {
        match self {
            Self::Fixed(p) => Some(p),
            Self::Unit { unit, offset } => {
                let u = snap.unit(unit)?;
                let rot = opensh_sim::pose::pose_rotation(u.heading, u.pitch, u.roll);
                Some(u.position + (rot * offset).as_dvec3())
            }
        }
    }
}

/// A launcher waiting for its delay and its owner's height.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Pending {
    owner: Owner,
    launcher: EffectLauncher,
    /// When its delay is up (simulation seconds).
    due: f64,
    /// Height (m) of its launch point when it started (taken at the first effect update
    /// that finds the owner).
    start_height: Option<f64>,
}

/// A follow-on effect playing under its owner.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct FollowOn {
    /// What plays (`EffectsTracker::start_kind`).
    pub(super) kind: PointEffectKind,
    pub(super) anchor: Anchor,
    pub(super) start: f64,
    pub(super) seed: u32,
    owner: Owner,
}

impl FollowOn {
    fn over(&self, now: f64) -> bool {
        now - self.start > f64::from(self.kind.duration())
    }
}

/// The tracker's launchers and the follow-ons they started.
#[derive(Debug, Clone, Default)]
pub(super) struct Launchers {
    /// The data's launchers by effect ([`EffectsTracker::set_effect_launchers`]).
    by_effect: Arc<BTreeMap<DataEffectId, Vec<EffectLauncher>>>,
    /// The ships' fire effects (a fire's launchers are its effect's).
    fires: ShipFireEffects,
    /// The burning oil's effect.
    oil: Option<DataEffectId>,
    pending: Vec<Pending>,
    pub(super) follow_ons: Vec<FollowOn>,
    /// Oil patches whose launchers have started.
    oil_seen: HashSet<(UnitId, u64)>,
    /// Whether [`MAX_FOLLOW_ONS`] was reported.
    full_logged: bool,
}

impl EffectsTracker {
    /// Takes the data effects' launchers (`DataEffectSet::launchers`), the ships' fire
    /// effects (`DataEffectSet::ship_fire`) and the burning oil's effect
    /// (`DataEffectSet::burning_oil`).
    pub fn set_effect_launchers(
        &mut self,
        by_effect: BTreeMap<DataEffectId, Vec<EffectLauncher>>,
        fires: ShipFireEffects,
        oil: Option<DataEffectId>,
    ) {
        self.launch.by_effect = Arc::new(by_effect);
        self.launch.fires = fires;
        self.launch.oil = oil;
    }

    /// Launchers waiting (for tests and the HUD).
    pub fn pending_launcher_count(&self) -> usize {
        self.launch.pending.len()
    }

    /// Follow-on effects playing (for tests and the HUD).
    pub fn follow_on_count(&self) -> usize {
        self.launch.follow_ons.len()
    }

    /// Starts the launchers of `effect` for `owner`, the effect started at `start`.
    pub(super) fn start_launchers(&mut self, effect: DataEffectId, owner: Owner, start: f64) {
        let Some(list) = self.launch.by_effect.get(&effect) else {
            return;
        };
        for l in list {
            self.launch.pending.push(Pending {
                owner,
                launcher: *l,
                due: start + f64::from(l.delay),
                start_height: None,
            });
        }
    }

    /// A fire starting in a unit's burn zone: its effect's launchers (a fire starting again
    /// in the zone replaces the earlier one's).
    pub(super) fn start_fire_launchers(&mut self, unit: UnitId, zone: u16, kind: FireKind, t: f64) {
        let owner = Owner::Fire(unit, zone);
        self.launch.pending.retain(|p| p.owner != owner);
        if let Some(effect) = self.launch.fires.pick(kind != FireKind::Small) {
            self.start_launchers(effect, owner, t);
        }
    }

    /// Where `owner` is now (`None`: gone).
    fn owner_anchor(&self, owner: Owner, snap: &Snapshot, now: f64) -> Option<Anchor> {
        match owner {
            Owner::Effect(seed) => {
                if let Some(b) = self.bursts.iter().find(|b| b.seed == seed) {
                    return (!b.over(now)).then_some(Anchor::Fixed(b.position));
                }
                if let Some(z) = self.zone_fx.iter().find(|z| z.seed == seed) {
                    if z.over(now) || snap.unit(z.unit).is_none() {
                        return None;
                    }
                    return Some(match z.offset {
                        Some(offset) => Anchor::Unit {
                            unit: z.unit,
                            offset,
                        },
                        None => Anchor::Fixed(z.position),
                    });
                }
                self.launch
                    .follow_ons
                    .iter()
                    .find(|f| f.seed == seed)
                    .map(|f| f.anchor)
            }
            Owner::Fire(unit, zone) => {
                let spot = snap.unit(unit)?.fires.iter().find(|f| f.zone == zone)?;
                Some(Anchor::Unit {
                    unit,
                    offset: spot.position.as_vec3(),
                })
            }
            Owner::Oil(source, since) => snap
                .burning_oil()
                .find(|(_, o)| o.source == source && o.since.0 == since)
                .map(|(_, o)| Anchor::Fixed(o.position)),
        }
    }

    /// The effect update of the launchers and follow-ons (with every snapshot, after the
    /// bursts and zone effects are brought up to date).
    pub(super) fn observe_launchers(&mut self, snap: &Snapshot, now: f64) {
        self.observe_oil_launchers(snap);
        // Follow-ons end with their time, their unit or their owner (a follow-on owning
        // another: until none changes).
        loop {
            let before = self.launch.follow_ons.len();
            let keep: Vec<bool> = self
                .launch
                .follow_ons
                .iter()
                .map(|f| {
                    !f.over(now)
                        && f.anchor.point(snap).is_some()
                        && self.owner_anchor(f.owner, snap, now).is_some()
                })
                .collect();
            let mut k = keep.into_iter();
            self.launch.follow_ons.retain(|_| k.next().unwrap_or(false));
            if self.launch.follow_ons.len() == before {
                break;
            }
        }
        // The launchers pending now (those a follow-on starts wait for the next update).
        let pending = std::mem::take(&mut self.launch.pending);
        let mut waiting = Vec::with_capacity(pending.len());
        for mut p in pending {
            let Some(at) = self
                .owner_anchor(p.owner, snap, now)
                .map(|a| a.shifted(p.launcher.offset))
            else {
                continue;
            };
            let Some(height) = at.point(snap).map(|q| q.y) else {
                continue;
            };
            let start = *p.start_height.get_or_insert(height);
            if now + DUE_SLACK < p.due || height < start - LAUNCH_DROP {
                waiting.push(p);
                continue;
            }
            self.launch_follow_on(p, at, height, now);
        }
        waiting.append(&mut self.launch.pending);
        self.launch.pending = waiting;
    }

    /// Starts the follow-on of launcher `p` at `at`, `height` m above the sea (its root
    /// chosen there); its own launchers start with it.
    fn launch_follow_on(&mut self, p: Pending, at: Anchor, height: f64, now: f64) {
        let Some(kind) = self.start_kind(p.launcher.effect, height) else {
            return;
        };
        let (PointEffectKind::Data(effect) | PointEffectKind::DataChosen(effect)) = kind else {
            return;
        };
        if self.launch.follow_ons.len() >= MAX_FOLLOW_ONS {
            if !self.launch.full_logged {
                self.launch.full_logged = true;
                tracing::warn!("follow-on effects: {MAX_FOLLOW_ONS} playing; more are dropped");
            }
            return;
        }
        self.count = self.count.wrapping_add(1);
        let seed = self.count.wrapping_mul(0x9E37_79B9);
        self.launch.follow_ons.push(FollowOn {
            kind,
            anchor: at,
            start: now,
            seed,
            owner: p.owner,
        });
        self.start_launchers(effect, Owner::Effect(seed), now);
    }

    /// Patches of burning oil new on the sea start the burning oil's launchers at their
    /// spill time; patches gone are forgotten.
    fn observe_oil_launchers(&mut self, snap: &Snapshot) {
        let Some(oil) = self.launch.oil else {
            return;
        };
        let patches: Vec<(UnitId, u64)> = snap
            .burning_oil()
            .map(|(_, o)| (o.source, o.since.0))
            .collect();
        self.launch.oil_seen.retain(|key| patches.contains(key));
        for (source, since) in patches {
            if self.launch.oil_seen.insert((source, since)) {
                let start = opensh_sim::Tick(since).seconds();
                self.start_launchers(oil, Owner::Oil(source, since), start);
            }
        }
    }
}

impl EffectsTracker {
    /// The follow-on effects, carried with their units.
    pub(super) fn build_follow_ons(&self, input: &EffectsInput<'_>, out: &mut EffectsBuffers) {
        for f in &self.launch.follow_ons {
            let age = input.time - f.start;
            if age < 0.0 || f.over(input.time) {
                continue;
            }
            let p = match f.anchor {
                Anchor::Fixed(p) => p,
                Anchor::Unit { unit, offset } => {
                    match opensh_sim::pose::pose_in(input.poses, unit) {
                        Some(pose) => pose_point(pose, offset),
                        None => continue,
                    }
                }
            };
            out.points.push(PointEffect {
                kind: f.kind,
                position: (p - input.origin).as_vec3(),
                age: age as f32,
                strength: 1.0,
                seed: f.seed,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use opensh_sim::Tick;
    use opensh_sim::fire::FireSpot;

    const FIRE: DataEffectId = DataEffectId(1);
    const SMOKE: DataEffectId = DataEffectId(2);

    fn ship(y: f64, fires: Vec<FireSpot>) -> UnitView {
        UnitView {
            id: UnitId(3),
            kind: UnitKind::Ship,
            class: "Freighter".into(),
            position: DVec3::new(100.0, y, 50.0),
            alive: true,
            length: 100.0,
            beam: 14.0,
            fires,
            ..UnitView::default()
        }
    }

    fn spot() -> FireSpot {
        FireSpot {
            zone: 4,
            position: DVec3::new(0.0, 6.0, -10.0),
            size: 2.0,
            intensity: 1.0,
            kind: FireKind::Big,
        }
    }

    /// A snapshot at tick `k` (20 a second).
    fn snap(k: u64, units: Vec<UnitView>) -> Snapshot {
        Snapshot {
            tick: Tick(k),
            units,
            ..Snapshot::default()
        }
    }

    /// A tracker whose big fire launches the smoke after `delay` seconds.
    fn tracker(delay: f32) -> EffectsTracker {
        let mut t = EffectsTracker::default();
        let launcher = EffectLauncher {
            delay,
            offset: Vec3::ZERO,
            direction: opensh_fxdata::data_effects::LAUNCH_FORWARD,
            effect: SMOKE,
        };
        t.set_effect_launchers(
            BTreeMap::from([(FIRE, vec![launcher])]),
            ShipFireEffects {
                small: None,
                big: Some(FIRE),
            },
            None,
        );
        t
    }

    /// The fire starts at tick `k`.
    fn fire_started(t: &mut EffectsTracker, k: u64) {
        t.on_events(&[SimEvent {
            tick: Tick(k),
            kind: SimEventKind::FireStarted {
                unit: UnitId(3),
                zone: 4,
                position: DVec3::new(100.0, 6.0, 40.0),
                kind: FireKind::Big,
            },
        }]);
    }

    /// Steps the tracker every tick from tick `from` to tick `to` with the ship at `y(t)`
    /// (t in seconds); the first second a follow-on plays.
    fn run(t: &mut EffectsTracker, from: u64, to: u64, y: impl Fn(f64) -> f64) -> Option<f64> {
        let mut first = None;
        for k in from..=to {
            let now = Tick(k).seconds();
            t.observe(&snap(k, vec![ship(y(now), vec![spot()])]));
            if first.is_none() && t.follow_on_count() > 0 {
                first = Some(now);
            }
        }
        first
    }

    fn near(a: Option<f64>, b: f64) -> bool {
        a.is_some_and(|a| (a - b).abs() < 1e-9)
    }

    #[test]
    fn a_launcher_fires_after_its_delay() {
        let mut t = tracker(15.0);
        fire_started(&mut t, 200);
        assert_eq!(t.pending_launcher_count(), 1);
        let fired = run(&mut t, 200, 600, |_| 0.0);
        assert!(near(fired, 25.0), "{fired:?}");
        assert_eq!(t.pending_launcher_count(), 0, "removed once it fired");
        // The follow-on plays at the fire, carried with the ship.
        let f = t.launch.follow_ons[0];
        assert_eq!(f.kind, PointEffectKind::Data(SMOKE));
        assert_eq!(
            f.anchor,
            Anchor::Unit {
                unit: UnitId(3),
                offset: Vec3::new(0.0, 6.0, -10.0)
            }
        );
        assert!(near(Some(f.start), 25.0));
    }

    #[test]
    fn an_owner_more_than_two_metres_down_holds_its_launcher() {
        let mut t = tracker(15.0);
        fire_started(&mut t, 0);
        // 3 m down from 10 s to 40 s, then back up to 1.5 m down.
        let y = |s: f64| {
            if (10.0..40.0).contains(&s) {
                -3.0
            } else if s >= 40.0 {
                -1.5
            } else {
                0.0
            }
        };
        assert_eq!(run(&mut t, 0, 799, y), None);
        assert_eq!(t.pending_launcher_count(), 1, "still waiting");
        let fired = run(&mut t, 800, 900, y);
        assert!(near(fired, 40.0), "{fired:?}");
        // Exactly 2 m down still fires.
        let mut t = tracker(5.0);
        fire_started(&mut t, 0);
        let fired = run(&mut t, 0, 200, |s| if s > 1.0 { -2.0 } else { 0.0 });
        assert!(near(fired, 5.0), "{fired:?}");
    }

    #[test]
    fn an_owner_gone_takes_its_launchers_and_follow_ons() {
        // The fire goes out before the delay: its launcher goes with it.
        let mut t = tracker(15.0);
        fire_started(&mut t, 0);
        run(&mut t, 0, 100, |_| 0.0);
        t.observe(&snap(101, vec![ship(0.0, Vec::new())]));
        assert_eq!(t.pending_launcher_count(), 0);
        // A follow-on ends with its fire.
        let mut t = tracker(0.0);
        fire_started(&mut t, 0);
        run(&mut t, 0, 20, |_| 0.0);
        assert_eq!(t.follow_on_count(), 1);
        t.observe(&snap(21, vec![ship(0.0, Vec::new())]));
        assert_eq!(t.follow_on_count(), 0);
    }

    #[test]
    fn follow_ons_launch_their_own_and_a_ring_is_bounded() {
        // The smoke launches the fire again without delay: one link per update, never more
        // than the cap.
        let mut t = tracker(0.0);
        let back = EffectLauncher {
            delay: 0.0,
            offset: Vec3::ZERO,
            direction: opensh_fxdata::data_effects::LAUNCH_FORWARD,
            effect: FIRE,
        };
        let mut by_effect = (*t.launch.by_effect).clone();
        by_effect.insert(SMOKE, vec![back]);
        t.set_effect_launchers(by_effect, t.launch.fires, None);
        fire_started(&mut t, 0);
        run(&mut t, 0, 4, |_| 0.0);
        assert_eq!(t.follow_on_count(), 5, "one more each update");
        run(&mut t, 5, 600, |_| 0.0);
        assert_eq!(t.follow_on_count(), MAX_FOLLOW_ONS);
    }

    #[test]
    fn follow_ons_are_drawn_where_their_owner_is() {
        let mut t = tracker(1.0);
        fire_started(&mut t, 0);
        run(&mut t, 0, 40, |_| 0.0);
        let u = ship(0.0, vec![spot()]);
        let pose = UnitPose {
            id: u.id,
            position: u.position,
            heading: 0.0,
            pitch: 0.0,
            roll: 0.0,
        };
        let shape = HullShape::from_half_extents(Vec3::new(7.0, 10.0, 50.0));
        let shape_of = |_: &UnitView| &shape;
        let units = [u];
        let poses = [pose];
        let out = t.build(&EffectsInput {
            time: 3.0,
            units: &units,
            removed_oil: &[],
            poses: &poses,
            origin: DVec3::ZERO,
            sea: None,
            wind: DVec2::ZERO,
            periscope: None,
            shape: &shape_of,
        });
        let p = out
            .points
            .iter()
            .find(|p| p.kind == PointEffectKind::Data(SMOKE))
            .expect("the follow-on");
        assert!((p.position - Vec3::new(100.0, 6.0, 40.0)).length() < 1e-4);
        assert!((p.age - 2.0).abs() < 1e-4);
    }
}
