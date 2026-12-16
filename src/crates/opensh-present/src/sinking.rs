//! Damaged and sinking ships on screen (`documentation/game/rendering.md`, "Rendering"; renderer:
//! `documentation/rendering/sinking.md`, "Sinking ships"): every frame each ship that is damaged,
//! burning or sinking becomes a `ShipVisual` for `Renderer::set_ships` (waterline foam, boil,
//! bubbles, fires and their light, oil, wet hull, debris), and a broken ship's hull halves
//! are posed by the game's world (`opensh::world`).
//!
//! The pose is the simulation's (it carries the flooding trim and list and the sinking
//! motion); the times come from the events (`Damaged`, `Sunk`) or, for a ship already
//! damaged when first seen, from the first snapshot that shows it; the fires are the
//! simulation's (`UnitView::fires`).

use std::collections::HashMap;

use glam::{DVec3, Mat4, Vec3};
use opensh_core::angle::heading_vector;
use opensh_render::sinking::{
    DebrisPiece, DebrisSetup, FireSpot, HullBox, ShipLoss, ShipVisual, ShipsFrame,
};
use opensh_sim::damage::LossMode;
use opensh_sim::fire::FireKind;
use opensh_sim::snapshot::UnitView;
use opensh_sim::{SimEvent, SimEventKind, Snapshot, UnitId, UnitKind};

use crate::shape::{HullShape, pose_transform};
use opensh_sim::pose::UnitPose;

/// A sunk hull deeper than this with no fire left is no longer handed to the renderer
/// (metres; the renderer's suggestion) once its aftermath is over ([`AFTERMATH`]).
pub const DROP_DEPTH: f64 = 100.0;
/// Seconds after the loss for which a sunk ship stays with the renderer although its hull
/// is deep: its debris floats and its oil slick thins out on the sea where it went down
/// (`opensh_render::sinking::AFTERMATH`: the last debris piece is waterlogged and gone).
pub const AFTERMATH: f64 = opensh_render::sinking::AFTERMATH as f64;
/// Oil of a ship without burning oil aboard: its bunkers (0..1, the renderer's merchant
/// value).
pub const BUNKER_OIL: f32 = 0.3;
/// Oil of a ship whose cargo or bunkers burn (a tanker's slick).
pub const BURNING_OIL: f32 = 1.0;
/// Freeboard as a share of the hull length when the class gives none (*guess*: a C2
/// freighter's 8 m at 140 m, a small coaster's 3 m at 60 m).
pub const FREEBOARD_SHARE: f32 = 0.06;
/// Debris pieces per damaged or sinking ship (*our fit*: the observer's burning merchant
/// in the original trails many small pieces; was 24 larger ones).
pub const DEBRIS_PIECES: usize = 48;

/// The renderer's loss mode of the simulation's.
pub fn ship_loss(mode: LossMode) -> ShipLoss {
    match mode {
        LossMode::Founder => ShipLoss::Founder,
        LossMode::PlungeBow => ShipLoss::PlungeBow,
        LossMode::PlungeStern => ShipLoss::PlungeStern,
        LossMode::Capsize => ShipLoss::Capsize,
        LossMode::Break => ShipLoss::BreakInTwo,
    }
}

/// What the sinking needs of a ship's model.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SinkModel {
    /// Model z where the hull halves meet.
    pub break_z: f32,
    /// The model has hull halves.
    pub has_halves: bool,
}

/// The hull box of a unit's model (model space): waterplane centre, length and beam from
/// the class (else the model), draught from the model's keel, freeboard a share of the
/// length (*guess*, the data gives none to the game).
pub fn hull_box(unit: &UnitView, shape: &HullShape) -> HullBox {
    let length = if unit.length > 0.0 {
        unit.length as f32
    } else {
        shape.length
    };
    let beam = if unit.beam > 0.0 {
        unit.beam as f32
    } else {
        shape.beam
    };
    HullBox {
        centre: shape.centre,
        length,
        beam,
        draught: (-shape.bottom).max(0.5),
        freeboard: (FREEBOARD_SHARE * length).clamp(1.0, 12.0),
    }
}

/// A ship as handed to the renderer (owned).
#[derive(Debug, Clone, PartialEq)]
pub struct ShipEntry {
    /// The unit.
    pub id: UnitId,
    /// Model → render.
    pub pose: Mat4,
    /// Hull box (model space).
    pub hull: HullBox,
    /// Velocity (render frame).
    pub velocity: Vec3,
    /// How it goes down.
    pub loss: Option<ShipLoss>,
    /// Seconds since the loss began.
    pub since_loss: f32,
    /// Seconds since the first damage.
    pub damaged_for: f32,
    /// Where the halves meet (model z).
    pub break_z: f32,
    /// The model has hull halves (else a break is drawn as one hull).
    pub has_halves: bool,
    /// Fires (model space).
    pub fires: Vec<FireSpot>,
    /// Oil 0..1.
    pub oil: f32,
    /// Random variation.
    pub seed: u32,
    /// Model → render at the first damage (where the thrown debris left it).
    pub hit_pose: Option<Mat4>,
    /// Model → render when the loss began (where the rest of the debris surfaces).
    pub loss_pose: Option<Mat4>,
}

impl ShipEntry {
    /// The renderer's view.
    pub fn visual(&self) -> ShipVisual<'_> {
        ShipVisual {
            pose: self.pose,
            hull: self.hull,
            velocity: self.velocity,
            loss: self.loss,
            since_loss: self.since_loss,
            damaged_for: self.damaged_for,
            break_z: self.break_z,
            fires: &self.fires,
            oil: self.oil,
            seed: self.seed,
        }
    }

    /// Broken in two with halves to show.
    pub fn broken(&self) -> bool {
        self.has_halves && self.visual().is_broken()
    }
}

/// One frame's ships.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ShipsBuffers {
    /// Simulation time.
    pub time: f64,
    /// Wind (render frame).
    pub wind: Vec3,
    /// Mean sea level in the render frame (−origin height: the origin may be a camera's
    /// eye high above the sea).
    pub sea_level: f32,
    /// The damaged and sinking ships.
    pub ships: Vec<ShipEntry>,
}

impl ShipsBuffers {
    /// Calls `f` with the renderer's frame view.
    pub fn with_frame<R>(&self, f: impl FnOnce(&ShipsFrame<'_>) -> R) -> R {
        let ships: Vec<ShipVisual<'_>> = self.ships.iter().map(ShipEntry::visual).collect();
        f(&ShipsFrame {
            time: self.time,
            wind: self.wind,
            ships: &ships,
        })
    }

    /// The entry of a unit.
    pub fn get(&self, id: UnitId) -> Option<&ShipEntry> {
        self.ships.iter().find(|s| s.id == id)
    }

    /// The debris pieces of the damaged and lost ships (render frame), `kinds` debris
    /// models: afloat at mean sea level (the world lifts them onto the waves) or in flight.
    pub fn debris(&self, kinds: usize) -> Vec<DebrisPiece> {
        if kinds == 0 {
            return Vec::new();
        }
        self.ships
            .iter()
            .flat_map(|s| {
                s.visual().debris(&DebrisSetup {
                    hit_pose: s.hit_pose,
                    loss_pose: s.loss_pose,
                    ..DebrisSetup::new(kinds, DEBRIS_PIECES, self.wind, self.time, self.sea_level)
                })
            })
            .collect()
    }
}

/// When each ship was first damaged and when its loss began (simulation seconds).
#[derive(Debug, Clone, Default)]
pub struct SinkTracker {
    damaged: HashMap<UnitId, f64>,
    lost: HashMap<UnitId, f64>,
    /// The ship's pose at its first damage, then when its loss began (noted from the
    /// first snapshot after: the debris is released there).
    anchors: HashMap<UnitId, (Option<UnitPose>, Option<UnitPose>)>,
}

fn hurt(u: &UnitView) -> bool {
    u.integrity < 0.999 || !u.fires.is_empty() || u.loss.is_some() || !u.alive
}

/// Everything [`SinkTracker::build`] needs of a frame.
#[derive(Clone, Copy)]
pub struct ShipsInput<'a> {
    /// Simulation time of the frame.
    pub time: f64,
    /// Units of the newest snapshot.
    pub units: &'a [UnitView],
    /// Their poses at `time`.
    pub poses: &'a [UnitPose],
    /// Render origin (mission frame).
    pub origin: DVec3,
    /// Wind (render frame).
    pub wind: Vec3,
    /// A unit's model shape and sinking setup (`None`: not drawn with a model).
    pub model: &'a dyn Fn(&UnitView) -> Option<(HullShape, SinkModel)>,
}

impl std::fmt::Debug for ShipsInput<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ShipsInput")
            .field("time", &self.time)
            .field("units", &self.units.len())
            .finish_non_exhaustive()
    }
}

impl SinkTracker {
    /// Notes damage and losses of `events`.
    pub fn on_events(&mut self, events: &[SimEvent]) {
        for e in events {
            let t = e.tick.seconds();
            match e.kind {
                SimEventKind::Damaged { unit, .. } => {
                    self.damaged.entry(unit).or_insert(t);
                }
                SimEventKind::Sunk { unit, .. } => {
                    self.damaged.entry(unit).or_insert(t);
                    self.lost.entry(unit).or_insert(t);
                }
                _ => {}
            }
        }
    }

    /// Notes ships a snapshot shows damaged or lost that no event announced (a scenario
    /// that starts so, a missed batch).
    pub fn observe(&mut self, snap: &Snapshot) {
        let now = snap.tick.seconds();
        // Units gone from the mission (removed, no longer reported) are forgotten.
        if !self.damaged.is_empty() || !self.lost.is_empty() {
            let present: std::collections::HashSet<UnitId> = snap
                .units
                .iter()
                .filter(|u| !u.removed)
                .map(|u| u.id)
                .collect();
            self.damaged.retain(|id, _| present.contains(id));
            self.lost.retain(|id, _| present.contains(id));
        }
        for u in snap.units.iter().filter(|u| u.kind == UnitKind::Ship) {
            if hurt(u) {
                self.damaged.entry(u.id).or_insert(now);
            }
            if u.loss.is_some() || !u.alive {
                self.lost.entry(u.id).or_insert(now);
            }
            let (hit, loss) = self.anchors.entry(u.id).or_default();
            if hit.is_none() && self.damaged.contains_key(&u.id) {
                *hit = Some(UnitPose::of(u));
            }
            if loss.is_none() && self.lost.contains_key(&u.id) {
                *loss = Some(UnitPose::of(u));
            }
        }
    }

    /// The renderer's ships of a frame.
    pub fn build(&self, input: &ShipsInput<'_>) -> ShipsBuffers {
        let mut out = ShipsBuffers {
            time: input.time,
            wind: input.wind,
            sea_level: -input.origin.y as f32,
            ships: Vec::new(),
        };
        for pose in input.poses {
            let Some(u) = input
                .units
                .get(pose.id.index())
                .filter(|u| u.id == pose.id && u.kind == UnitKind::Ship && !u.removed)
            else {
                continue;
            };
            let Some(&since_damage) = self.damaged.get(&u.id) else {
                continue;
            };
            if !hurt(u) && u.alive {
                continue;
            }
            let lost = self.lost.get(&u.id).copied();
            let over = lost.is_none_or(|t| input.time - t > AFTERMATH);
            if pose.position.y < -DROP_DEPTH && u.fires.is_empty() && over {
                continue;
            }
            let Some((shape, sink)) = (input.model)(u) else {
                continue;
            };
            let anchor = self.anchors.get(&u.id).copied().unwrap_or_default();
            let loss = u
                .loss
                .map(ship_loss)
                .or_else(|| (!u.alive).then_some(ShipLoss::Founder));
            // The fiercest first: the renderer draws the first few. A fire in a space under
            // the deck (a hold, a bunker; the zone's centre) burns out through the deck.
            let hull = hull_box(u, &shape);
            let mut fires: Vec<FireSpot> = u
                .fires
                .iter()
                .map(|f| {
                    let mut position = f.position.as_vec3();
                    position.y = position.y.max(hull.freeboard);
                    FireSpot {
                        position,
                        size: f.size as f32,
                        intensity: f.intensity as f32,
                        big: f.kind != FireKind::Small,
                    }
                })
                .collect();
            fires.sort_by(|a, b| (b.intensity * b.size).total_cmp(&(a.intensity * a.size)));
            let oil = if u.fires.iter().any(|f| f.kind == FireKind::Oil) {
                BURNING_OIL
            } else {
                BUNKER_OIL
            };
            let heading = pose.heading;
            let velocity = heading_vector(heading) * u.speed;
            out.ships.push(ShipEntry {
                id: u.id,
                pose: pose_transform(pose, input.origin),
                hull,
                velocity: velocity.as_vec3(),
                loss,
                since_loss: lost.map_or(0.0, |t| (input.time - t).max(0.0) as f32),
                damaged_for: (input.time - since_damage).max(0.0) as f32,
                break_z: sink.break_z,
                has_halves: sink.has_halves,
                fires,
                oil,
                seed: u.id.0.wrapping_mul(0x9E37_79B9),
                hit_pose: anchor.0.map(|p| pose_transform(&p, input.origin)),
                loss_pose: anchor.1.map(|p| pose_transform(&p, input.origin)),
            });
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use opensh_sim::Tick;

    fn ship(alive: bool, integrity: f64, loss: Option<LossMode>) -> UnitView {
        UnitView {
            id: UnitId(0),
            kind: UnitKind::Ship,
            alive,
            integrity,
            loss,
            length: 140.0,
            beam: 19.0,
            ..UnitView::default()
        }
    }

    fn build(t: &SinkTracker, units: &[UnitView], time: f64) -> ShipsBuffers {
        build_from(t, units, time, DVec3::ZERO)
    }

    fn build_from(t: &SinkTracker, units: &[UnitView], time: f64, origin: DVec3) -> ShipsBuffers {
        let poses: Vec<UnitPose> = units.iter().map(UnitPose::of).collect();
        let model = |_: &UnitView| {
            Some((
                HullShape::from_half_extents(Vec3::new(9.5, 10.0, 70.0)),
                SinkModel {
                    break_z: 1.0,
                    has_halves: true,
                },
            ))
        };
        t.build(&ShipsInput {
            time,
            units,
            poses: &poses,
            origin,
            wind: Vec3::ZERO,
            model: &model,
        })
    }

    #[test]
    fn damaged_ships_and_losses_are_timed() {
        let mut t = SinkTracker::default();
        let intact = [ship(true, 1.0, None)];
        assert!(build(&t, &intact, 0.0).ships.is_empty());
        t.on_events(&[SimEvent {
            tick: Tick(200),
            kind: SimEventKind::Damaged {
                unit: UnitId(0),
                integrity: 0.4,
            },
        }]);
        let hit = [ship(true, 0.4, None)];
        let b = build(&t, &hit, 30.0);
        assert_eq!(b.ships.len(), 1);
        assert!((b.ships[0].damaged_for - 20.0).abs() < 1e-3);
        assert_eq!(b.ships[0].loss, None);
        let snap = Snapshot {
            tick: Tick(1000),
            units: vec![ship(false, 0.0, Some(LossMode::Break))],
            player: None,
            contacts: Vec::new(),
            depth_charges: Vec::new(),
            weather: None,
            sea_scale: Default::default(),
            hazards: Default::default(),
            land: Vec::new(),
            clock_shift_s: 0,
        };
        t.observe(&snap);
        let b = build(&t, &snap.units, 80.0);
        assert_eq!(b.ships[0].loss, Some(ShipLoss::BreakInTwo));
        assert!((b.ships[0].since_loss - 30.0).abs() < 1e-3);
        assert!((b.ships[0].hull.freeboard - 8.4).abs() < 1e-3);
    }

    #[test]
    fn deep_wrecks_stay_for_their_aftermath_then_are_dropped() {
        let mut t = SinkTracker::default();
        let mut wreck = ship(false, 0.0, Some(LossMode::Founder));
        wreck.position.y = -150.0;
        t.observe(&Snapshot {
            tick: Tick(0),
            units: vec![wreck.clone()],
            player: None,
            contacts: Vec::new(),
            depth_charges: Vec::new(),
            weather: None,
            sea_scale: Default::default(),
            hazards: Default::default(),
            land: Vec::new(),
            clock_shift_s: 0,
        });
        // Two minutes after the loss her debris and oil are still on the sea.
        let b = build(&t, std::slice::from_ref(&wreck), 120.0);
        assert_eq!(b.ships.len(), 1);
        assert!(!b.debris(12).is_empty());
        assert!(build(&t, &[wreck], AFTERMATH + 1.0).ships.is_empty());
    }

    #[test]
    fn debris_stays_on_the_sea_whatever_the_camera_height() {
        let mut t = SinkTracker::default();
        let mut hit = ship(true, 0.4, Some(LossMode::Break));
        hit.position = DVec3::new(1000.0, 0.0, -500.0);
        t.on_events(&[SimEvent {
            tick: Tick(0),
            kind: SimEventKind::Damaged {
                unit: UnitId(0),
                integrity: 0.4,
            },
        }]);
        t.on_events(&[SimEvent {
            tick: Tick(100),
            kind: SimEventKind::Sunk { unit: UnitId(0) },
        }]);
        t.observe(&Snapshot {
            tick: Tick(100),
            units: vec![hit.clone()],
            player: None,
            contacts: Vec::new(),
            depth_charges: Vec::new(),
            weather: None,
            sea_scale: Default::default(),
            hazards: Default::default(),
            land: Vec::new(),
            clock_shift_s: 0,
        });
        let world = |time: f64, origin: DVec3| -> Vec<DVec3> {
            build_from(&t, std::slice::from_ref(&hit), time, origin)
                .debris(12)
                .iter()
                .map(|p| origin + p.transform.w_axis.truncate().as_dvec3())
                .collect()
        };
        // The camera moves (and climbs) between two frames: the debris stays put.
        let low = world(90.0, DVec3::new(900.0, 3.0, -450.0));
        let high = world(90.0, DVec3::new(1200.0, 450.0, -700.0));
        assert!(low.len() >= 6, "{}", low.len());
        assert_eq!(low.len(), high.len());
        for (a, b) in low.iter().zip(&high) {
            assert!((*a - *b).length() < 0.05, "{a} {b}");
        }
        // Landed: every piece floats low at sea level (world y 0), none at the camera's
        // height.
        for p in &high {
            let float = f64::from(opensh_render::sinking::DEBRIS_FLOAT);
            assert!(p.y > -float - 0.05 && p.y < 0.05, "{p}");
        }
        // Right after the hit: on ballistic arcs from the ship, within reach of a throw.
        for p in world(1.5, DVec3::new(0.0, 300.0, 0.0)) {
            assert!(p.y > -0.05 && p.y < 40.0, "{p}");
            let off = DVec3::new(p.x - 1000.0, 0.0, p.z + 500.0).length();
            assert!(off < 100.0, "{off}");
        }
    }
}
