//! The game's visual effects (`documentation/game.md`, "Effects"): what the simulation
//! reports becomes `opensh_render::effects` input every frame.
//!
//! - Wakes: ships, a surfaced boat (Kelvin waves, bow wave, foam trail), a boat at shallow
//!   depth (a fainter submerged wake, none below [`SUBMERGED_WAKE_DEPTH`]), the player's
//!   periscope while its head is above the water (a narrow feather), torpedoes (a bubble
//!   track: steam types visible, electric faint). Each unit's trail is its position sampled
//!   every [`TRAIL_INTERVAL`] seconds of simulation time.
//! - Bursts from events: a torpedo hit (water column plus explosion), a depth charge (water
//!   column when shallow, a low boil of white water when deep), a charge entering the water
//!   (a small splash); each kept with its start time until its effect is over.
//! - Smoke: funnel smoke from every ship under way (density from its speed), fire on ships
//!   badly damaged or sinking, while above the water.
//!
//! Everything is a function of simulation time (`time`), so a headless frame is
//! deterministic and a window frame shows the interpolated moment.

use std::collections::{HashMap, VecDeque};

use glam::{DVec2, DVec3, Vec2, Vec3};
use opensh_render::effects::{
    EffectsFrame, MAX_TRAIL_POINTS, PointEffect, PointEffectKind, SmokeEmitter, SmokeKind,
    TrailPoint, Wake, WakeKind,
};
use opensh_sim::snapshot::UnitView;
use opensh_sim::{SimEvent, SimEventKind, Snapshot, UnitId, UnitKind};

use crate::interp::UnitPose;
use crate::sea::SeaGrids;
use crate::world::{HullShape, TORPEDO_HALF, pose_point};

/// Seconds of simulation time between two trail samples of a unit.
pub const TRAIL_INTERVAL: f64 = 3.0;
/// Trail samples older than this are dropped (seconds; the renderer fades a trail over a
/// few minutes).
pub const TRAIL_LIFETIME: f64 = 600.0;
/// Reference-point depth (metres) to which a boat counts as surfaced for its wake.
pub const SURFACED_WAKE_DEPTH: f64 = 4.0;
/// Reference-point depth below which a submerged boat leaves no wake at all (metres; *our
/// choice*: the renderer's submerged wake has faded to nothing well before).
pub const SUBMERGED_WAKE_DEPTH: f64 = 25.0;
/// Bubble track strength of an electric torpedo (only its screw wash; the renderer's
/// suggested value, `notes/history/torpedoes.md`: "no wake").
pub const ELECTRIC_TRACK: f32 = 0.05;
/// Below this keel depth a depth charge makes a low boil instead of a column (metres).
/// *Guess* from period accounts of shallow and deep settings.
pub const COLUMN_DEPTH: f64 = 40.0;
/// Charges deeper than this show nothing on the surface (metres). *Guess.*
pub const SILENT_DEPTH: f64 = 200.0;
/// A depth charge's strength relative to a torpedo warhead: 290 lb (about 130 kg) of
/// amatol against about 280 kg (historical, `notes/history/convoy-escort-practice.md`,
/// `torpedoes.md`). The event's data strength is not compared with the torpedo's (other
/// units per weapon file).
pub const DEPTH_CHARGE_STRENGTH: f32 = 0.5;
/// Speed (m/s) at which funnel smoke is thickest (about 15 kn). *Guess.*
const FULL_SMOKE_SPEED: f64 = 7.7;
/// Hull integrity below which a ship burns. *Guess* (the renderer's suggestion).
pub const FIRE_INTEGRITY: f64 = 0.5;

/// A point effect with its start (simulation seconds, mission frame).
#[derive(Debug, Clone, Copy, PartialEq)]
struct Burst {
    kind: PointEffectKind,
    position: DVec3,
    /// True: `position.y` is replaced by the sea surface below it.
    on_surface: bool,
    start: f64,
    strength: f32,
    seed: u32,
}

impl Burst {
    fn over(&self, now: f64) -> bool {
        let scale = self.strength.max(1.0).cbrt();
        now - self.start > f64::from(self.kind.duration() * scale)
    }
}

/// Per-unit trails and the running bursts.
#[derive(Debug, Clone, Default)]
pub struct EffectsTracker {
    /// Samples, newest first: (simulation seconds, position).
    trails: HashMap<UnitId, VecDeque<(f64, DVec3)>>,
    bursts: Vec<Burst>,
    count: u32,
}

/// Everything the tracker needs of a frame.
#[derive(Clone, Copy)]
pub struct EffectsInput<'a> {
    /// Simulation time of the frame (seconds).
    pub time: f64,
    /// Units of the newest snapshot.
    pub units: &'a [UnitView],
    /// Their poses at `time`.
    pub poses: &'a [UnitPose],
    /// Render origin (mission frame).
    pub origin: DVec3,
    /// The sea for surface heights (flat sea level without).
    pub sea: Option<&'a SeaGrids>,
    /// Wind (m/s, mission frame `(x, z)`).
    pub wind: DVec2,
    /// The player's boat and the height of its periscope head above its reference point
    /// (the periscope leaves a feather while the head is above the water).
    pub periscope: Option<(UnitId, f64)>,
    /// The hull shape of a unit's model.
    pub shape: &'a dyn Fn(&UnitView) -> HullShape,
}

impl std::fmt::Debug for EffectsInput<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EffectsInput")
            .field("time", &self.time)
            .field("units", &self.units.len())
            .field("origin", &self.origin)
            .field("wind", &self.wind)
            .field("periscope", &self.periscope)
            .finish_non_exhaustive()
    }
}

/// One frame's effects, owned (the renderer's frame borrows from it).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct EffectsBuffers {
    /// Simulation time.
    pub time: f64,
    /// Wind (render frame).
    pub wind: Vec3,
    /// Wakes with the index of their trail in `trails`.
    pub wakes: Vec<(WakeSpec, usize)>,
    /// Trails (render frame).
    pub trails: Vec<Vec<TrailPoint>>,
    /// Point effects.
    pub points: Vec<PointEffect>,
    /// Smoke sources.
    pub smoke: Vec<SmokeEmitter>,
}

/// A wake without its trail.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WakeSpec {
    /// Hull centre (render frame).
    pub position: Vec3,
    /// Compass heading (radians).
    pub heading: f32,
    /// Speed (m/s).
    pub speed: f32,
    /// Beam (m).
    pub beam: f32,
    /// Length (m).
    pub length: f32,
    /// Kind.
    pub kind: WakeKind,
}

impl EffectsBuffers {
    /// Calls `f` with the renderer's frame view of these buffers.
    pub fn with_frame<R>(&self, f: impl FnOnce(&EffectsFrame<'_>) -> R) -> R {
        let wakes: Vec<Wake<'_>> = self
            .wakes
            .iter()
            .map(|(w, trail)| Wake {
                position: w.position,
                heading: w.heading,
                speed: w.speed,
                beam: w.beam,
                length: w.length,
                kind: w.kind,
                trail: self.trails.get(*trail).map_or(&[], Vec::as_slice),
            })
            .collect();
        f(&EffectsFrame {
            time: self.time,
            wind: self.wind,
            wakes: &wakes,
            points: &self.points,
            smoke: &self.smoke,
        })
    }
}

/// A torpedo class whose track shows: the steam types (class names with `G7a`, the T I
/// family; `notes/content/rules-boats.md`, `[TORPEDO_TYPE…]`).
pub fn steam_torpedo(class: &str) -> bool {
    class.to_ascii_lowercase().contains("g7a")
}

/// Compass heading → horizontal unit vector (mission frame `x` east, `z` south).
fn forward(heading: f64) -> DVec3 {
    DVec3::new(heading.sin(), 0.0, -heading.cos())
}

fn surface(sea: Option<&SeaGrids>, p: DVec3) -> f64 {
    sea.map_or(0.0, |s| s.height(DVec2::new(p.x, p.z)))
}

impl EffectsTracker {
    /// Samples the trails from a snapshot (call with every published snapshot, or at least
    /// every [`TRAIL_INTERVAL`]); forgets units that are gone and old samples.
    pub fn observe(&mut self, snap: &Snapshot) {
        let now = snap.tick.seconds();
        for u in &snap.units {
            let moving = u.alive && u.speed.abs() > 0.1;
            let trail = self.trails.entry(u.id).or_default();
            if !moving {
                trail.clear();
                continue;
            }
            if trail.front().is_none_or(|(t, _)| now - t >= TRAIL_INTERVAL) {
                trail.push_front((now, u.position));
            }
            while trail.back().is_some_and(|(t, _)| now - t > TRAIL_LIFETIME)
                || trail.len() > MAX_TRAIL_POINTS
            {
                trail.pop_back();
            }
        }
        self.bursts.retain(|b| !b.over(now));
    }

    fn burst(
        &mut self,
        kind: PointEffectKind,
        position: DVec3,
        on_surface: bool,
        start: f64,
        strength: f32,
    ) {
        self.count = self.count.wrapping_add(1);
        self.bursts.push(Burst {
            kind,
            position,
            on_surface,
            start,
            strength,
            seed: self.count.wrapping_mul(0x9E37_79B9),
        });
    }

    /// Starts the bursts of `events`.
    pub fn on_events(&mut self, events: &[SimEvent]) {
        for e in events {
            let t = e.tick.seconds();
            match e.kind {
                SimEventKind::TorpedoHit { position, .. } => {
                    self.burst(PointEffectKind::WaterColumn, position, true, t, 1.0);
                    // The fireball a few metres above the waterline at the hull.
                    let up = DVec3::new(position.x, position.y.max(0.0) + 3.0, position.z);
                    self.burst(PointEffectKind::Explosion, up, false, t, 1.0);
                }
                SimEventKind::DepthChargeDetonated { position, .. } => {
                    if let Some((kind, strength)) = depth_charge_burst(-position.y) {
                        self.burst(kind, position, true, t, strength);
                    }
                }
                SimEventKind::DepthChargeLaunched { position, .. } => {
                    self.burst(PointEffectKind::ShellSplash, position, true, t, 0.02);
                }
                _ => {}
            }
        }
    }

    /// The effects of a frame.
    pub fn build(&self, input: &EffectsInput<'_>) -> EffectsBuffers {
        let mut out = EffectsBuffers {
            time: input.time,
            wind: Vec3::new(input.wind.x as f32, 0.0, input.wind.y as f32),
            ..EffectsBuffers::default()
        };
        let rel = |p: DVec3| (p - input.origin).as_vec3();
        for pose in input.poses {
            let Some(u) = input
                .units
                .get(pose.id.index())
                .filter(|u| u.id == pose.id && !u.removed)
            else {
                continue;
            };
            let shape = (input.shape)(u);
            let length = if u.length > 0.0 {
                u.length as f32
            } else {
                shape.length
            };
            let beam = if u.beam > 0.0 {
                u.beam as f32
            } else {
                shape.beam
            };
            let depth = -pose.position.y;
            let speed = u.speed.max(0.0);
            let trail = |pose: &UnitPose| -> Vec<TrailPoint> {
                self.trails.get(&pose.id).map_or_else(Vec::new, |t| {
                    t.iter()
                        .filter(|(at, _)| input.time - at > 0.0)
                        .map(|(at, p)| TrailPoint {
                            position: Vec2::new(
                                (p.x - input.origin.x) as f32,
                                (p.z - input.origin.z) as f32,
                            ),
                            age: (input.time - at) as f32,
                        })
                        .collect()
                })
            };
            let wake =
                |kind: WakeKind, at: DVec3, beam: f32, length: f32, out: &mut EffectsBuffers| {
                    out.trails.push(trail(pose));
                    out.wakes.push((
                        WakeSpec {
                            position: rel(at),
                            heading: pose.heading as f32,
                            speed: speed as f32,
                            beam,
                            length,
                            kind,
                        },
                        out.trails.len() - 1,
                    ));
                };
            let centre = pose_point(pose, shape.centre);
            match u.kind {
                UnitKind::Torpedo if u.alive => {
                    let visibility = if steam_torpedo(&u.class) {
                        1.0
                    } else {
                        ELECTRIC_TRACK
                    };
                    wake(
                        WakeKind::Bubbles { visibility },
                        pose.position,
                        2.0 * TORPEDO_HALF.x,
                        2.0 * TORPEDO_HALF.z,
                        &mut out,
                    );
                }
                UnitKind::Torpedo => {}
                UnitKind::Ship if u.alive && speed > 0.1 => {
                    wake(WakeKind::Hull, centre, beam, length, &mut out);
                }
                UnitKind::Submarine if u.alive && speed > 0.1 => {
                    if depth <= SURFACED_WAKE_DEPTH {
                        wake(WakeKind::Hull, centre, beam, length, &mut out);
                    } else if depth <= SUBMERGED_WAKE_DEPTH {
                        wake(
                            WakeKind::Submerged {
                                depth: depth as f32,
                            },
                            centre,
                            beam,
                            length,
                            &mut out,
                        );
                    }
                    if let Some((id, height)) = input.periscope
                        && id == u.id
                        && depth > SURFACED_WAKE_DEPTH
                        && pose.position.y + height > surface(input.sea, pose.position)
                    {
                        // The periscope's feather: a narrow hull at the periscope standard.
                        let at = shape.watch.map_or(pose.position, |w| {
                            pose_point(pose, Vec3::new(w.x, 0.0, w.z))
                        });
                        wake(WakeKind::Hull, at, 0.4, 2.0, &mut out);
                    }
                }
                _ => {}
            }
            // Smoke and fire.
            if u.kind == UnitKind::Torpedo {
                continue;
            }
            let top = shape.top.max(2.0);
            let above_water = depth < 0.3 * f64::from(top);
            let velocity = (forward(pose.heading) * u.speed).as_vec3();
            let seed = u.id.0.wrapping_mul(7919);
            if u.kind == UnitKind::Ship && u.alive && speed > 0.3 {
                let density = (0.25 + 0.75 * speed / FULL_SMOKE_SPEED).clamp(0.2, 1.0) as f32;
                let size = (0.22 * beam).clamp(1.5, 6.0);
                let outlets = if shape.funnels.is_empty() {
                    vec![Vec3::new(shape.centre.x, 0.7 * top, shape.centre.z)]
                } else {
                    shape.funnels.clone()
                };
                for (i, o) in outlets.iter().enumerate() {
                    out.smoke.push(SmokeEmitter {
                        position: rel(pose_point(pose, *o)),
                        velocity,
                        size,
                        density,
                        kind: SmokeKind::Funnel,
                        seed: seed.wrapping_add(i as u32),
                    });
                }
            }
            let burning = !u.alive || u.integrity < FIRE_INTEGRITY;
            if burning && above_water && u.kind == UnitKind::Ship {
                // On deck a fifth of the length forward of the centre.
                let deck = Vec3::new(shape.centre.x, 0.3 * top, shape.centre.z - 0.2 * length);
                out.smoke.push(SmokeEmitter {
                    position: rel(pose_point(pose, deck)),
                    velocity,
                    size: (0.5 * beam).clamp(3.0, 12.0),
                    density: (1.0 - u.integrity).clamp(0.5, 1.0) as f32,
                    kind: SmokeKind::Fire,
                    seed: seed.wrapping_add(101),
                });
            }
        }
        for b in &self.bursts {
            let age = input.time - b.start;
            if age < 0.0 || b.over(input.time) {
                continue;
            }
            let mut p = b.position;
            if b.on_surface {
                p.y = surface(input.sea, p);
            }
            out.points.push(PointEffect {
                kind: b.kind,
                position: rel(p),
                age: age as f32,
                strength: b.strength,
                seed: b.seed,
            });
        }
        out
    }

    /// Bursts still running (for tests and the HUD).
    pub fn burst_count(&self) -> usize {
        self.bursts.len()
    }
}

/// What a depth charge exploding at `depth` metres shows on the surface: a column when
/// shallow (lower the deeper), a low boil when deep, nothing when very deep.
pub fn depth_charge_burst(depth: f64) -> Option<(PointEffectKind, f32)> {
    let d = depth.max(0.0);
    if d <= COLUMN_DEPTH {
        let s = DEPTH_CHARGE_STRENGTH * (1.0 - 0.6 * (d / COLUMN_DEPTH)) as f32;
        Some((PointEffectKind::WaterColumn, s))
    } else if d <= SILENT_DEPTH {
        let fade = ((SILENT_DEPTH - d) / (SILENT_DEPTH - COLUMN_DEPTH)) as f32;
        Some((PointEffectKind::ShellSplash, (0.6 * fade).max(0.05)))
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use opensh_sim::Tick;

    fn unit(id: u32, kind: UnitKind, speed: f64, y: f64) -> UnitView {
        UnitView {
            id: UnitId(id),
            kind,
            class: "G7e_TII".into(),
            position: DVec3::new(0.0, y, 0.0),
            speed,
            length: 60.0,
            beam: 8.0,
            ..UnitView::default()
        }
    }

    fn snap(t: u64, units: Vec<UnitView>) -> Snapshot {
        Snapshot {
            tick: Tick(t),
            units,
            player: None,
            contacts: Vec::new(),
            depth_charges: Vec::new(),
        }
    }

    fn build(tracker: &EffectsTracker, units: &[UnitView], time: f64) -> EffectsBuffers {
        let poses: Vec<UnitPose> = units.iter().map(UnitPose::of).collect();
        let shape = |_: &UnitView| HullShape::from_half_extents(Vec3::new(4.0, 10.0, 30.0));
        tracker.build(&EffectsInput {
            time,
            units,
            poses: &poses,
            origin: DVec3::ZERO,
            sea: None,
            wind: DVec2::new(3.0, 0.0),
            periscope: Some((UnitId(1), 9.0)),
            shape: &shape,
        })
    }

    #[test]
    fn wakes_by_kind_and_depth() {
        let units = vec![
            unit(0, UnitKind::Ship, 5.0, 0.0),
            unit(1, UnitKind::Submarine, 2.0, -8.0),
            unit(2, UnitKind::Submarine, 2.0, -60.0),
            unit(3, UnitKind::Torpedo, 15.0, -3.0),
        ];
        let b = build(&EffectsTracker::default(), &units, 0.0);
        let kinds: Vec<WakeKind> = b.wakes.iter().map(|(w, _)| w.kind).collect();
        assert_eq!(kinds.len(), 4, "{kinds:?}");
        assert_eq!(kinds[0], WakeKind::Hull);
        assert_eq!(kinds[1], WakeKind::Submerged { depth: 8.0 });
        // The player's periscope head 1 m above the surface: a feather.
        assert_eq!(b.wakes[2].0.beam, 0.4);
        assert_eq!(
            kinds[3],
            WakeKind::Bubbles {
                visibility: ELECTRIC_TRACK
            }
        );
        // The ship smokes; nothing burns.
        assert_eq!(b.smoke.len(), 1);
        assert_eq!(b.smoke[0].kind, SmokeKind::Funnel);
        assert!(steam_torpedo("G7a_TI"));
    }

    #[test]
    fn trails_sample_and_age() {
        let mut t = EffectsTracker::default();
        let mut u = unit(0, UnitKind::Ship, 5.0, 0.0);
        for s in 0..10u64 {
            u.position.z = -5.0 * s as f64;
            t.observe(&snap(s * 20, vec![u.clone()]));
        }
        let b = build(&t, std::slice::from_ref(&u), 10.0);
        let trail = &b.trails[b.wakes[0].1];
        // Samples at 0, 3, 6, 9 s, newest first.
        let ages: Vec<f32> = trail.iter().map(|p| p.age).collect();
        assert_eq!(ages, [1.0, 4.0, 7.0, 10.0]);
    }

    #[test]
    fn bursts_from_events_end() {
        let mut t = EffectsTracker::default();
        t.on_events(&[
            SimEvent {
                tick: Tick(0),
                kind: SimEventKind::TorpedoHit {
                    torpedo: UnitId(3),
                    target: UnitId(0),
                    position: DVec3::new(0.0, -3.0, 0.0),
                },
            },
            SimEvent {
                tick: Tick(0),
                kind: SimEventKind::DepthChargeDetonated {
                    position: DVec3::new(0.0, -100.0, 0.0),
                    strength: 1.0,
                    range: 10.0,
                },
            },
        ]);
        let b = build(&t, &[], 1.0);
        let kinds: Vec<_> = b.points.iter().map(|p| p.kind).collect();
        assert_eq!(
            kinds,
            [
                PointEffectKind::WaterColumn,
                PointEffectKind::Explosion,
                PointEffectKind::ShellSplash
            ]
        );
        assert_eq!(b.points[0].position.y, 0.0, "on the surface");
        t.observe(&snap(20 * 100, vec![]));
        assert_eq!(t.burst_count(), 0);
        assert_eq!(depth_charge_burst(500.0), None);
        let shallow = depth_charge_burst(10.0).unwrap();
        assert_eq!(shallow.0, PointEffectKind::WaterColumn);
    }

    #[test]
    fn damaged_ships_burn_until_under() {
        let mut u = unit(0, UnitKind::Ship, 0.0, 0.0);
        u.integrity = 0.2;
        let b = build(&EffectsTracker::default(), std::slice::from_ref(&u), 0.0);
        assert_eq!(b.smoke.len(), 1);
        assert_eq!(b.smoke[0].kind, SmokeKind::Fire);
        u.alive = false;
        u.position.y = -40.0;
        let b = build(&EffectsTracker::default(), std::slice::from_ref(&u), 0.0);
        assert!(b.smoke.is_empty());
    }
}
