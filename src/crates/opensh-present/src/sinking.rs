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
    DEBRIS_MAX_PER_SHIP, DEBRIS_SPACING, DebrisPiece, DebrisRelease, DebrisSetup, FireSpot,
    HullBox, ShipLoss, ShipVisual, ShipsFrame,
};
use opensh_sim::damage::LossMode;
use opensh_sim::fire::FireKind;
use opensh_sim::snapshot::UnitView;
use opensh_sim::{SimEvent, SimEventKind, Snapshot, UnitId, UnitKind};

use crate::shape::{HullShape, pose_transform};
use opensh_sim::pose::UnitPose;

/// A sunk hull deeper than this with no fire left is no longer handed to the renderer
/// (metres) once its aftermath is over ([`AFTERMATH`]): the depth where the simulation's
/// wreck comes to rest without a known sea floor (`opensh_sim::damage::WRECK_REST_DEPTH`,
/// twoteam/behaviour_spec_two_team.md 7.6 (A)), so a wreck is drawn all the way down.
pub const DROP_DEPTH: f64 = 500.0;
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
/// Deck line of a ship as seen by the debris: its height above the waterline (m), as the
/// hull box has it.
fn deck_height(length: f32) -> f32 {
    (FREEBOARD_SHARE * length).clamp(1.0, 12.0)
}

/// Points the deck line is watched at (the waterline's crossing times are kept per point;
/// a ship's debris slots read the nearest point).
const DECK_SAMPLES: usize = 160;

/// The watched deck points, as shares of the ship's length from the centre.
fn deck_samples() -> impl Iterator<Item = f32> {
    (0..DECK_SAMPLES).map(|k| (k as f32 + 0.5) / DECK_SAMPLES as f32 - 0.5)
}

/// The debris slots of a box of `length`: one per [`DEBRIS_SPACING`] of its length (at most
/// [`DEBRIS_MAX_PER_SHIP`]) as shares of it from the centre (twoteam/
/// behaviour_spec_two_team.md 7.1 (A): the box of the piece with the sinking-effects entry).
fn deck_points(length: f32) -> impl Iterator<Item = f32> {
    let n = ((length / DEBRIS_SPACING).floor() as usize).clamp(0, DEBRIS_MAX_PER_SHIP);
    (0..n).map(move |j| (j as f32 + 0.5) / n as f32 - 0.5)
}

/// The watched point nearest to the share `f` of the length from the centre.
fn sample_of(f: f32) -> usize {
    (((f + 0.5) * DECK_SAMPLES as f32) as usize).min(DECK_SAMPLES - 1)
}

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
    /// The class has a sinking-effects entry in its data (`.zon`
    /// `SinkingEffects`): only such ships shed debris as they go down.
    pub sinking_entry: bool,
    /// The bounding box of the model piece that carries the sinking-effects entry
    /// ([`debris_box`]): its length sets the debris spacing and its extent where the pieces
    /// start (twoteam/behaviour_spec_two_team.md 7.1 (A)); `None`: the ship's hull box.
    pub debris_box: Option<HullBox>,
}

/// The debris box of a model piece with bounds `min`..`max` (model space): its length along
/// the ship, its width across, and from its bottom to its top (the pieces start at half that
/// height).
pub fn debris_box(min: Vec3, max: Vec3) -> HullBox {
    HullBox {
        centre: Vec3::new(0.5 * (min.x + max.x), 0.0, 0.5 * (min.z + max.z)),
        length: max.z - min.z,
        beam: max.x - min.x,
        draught: -min.y,
        freeboard: max.y,
    }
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
        freeboard: deck_height(length),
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
    /// The debris let go where the waterline crossed the deck line (empty for a class
    /// without a sinking entry).
    pub releases: Vec<DebrisRelease>,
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
                    releases: &s.releases,
                    ..DebrisSetup::new(
                        kinds,
                        DEBRIS_MAX_PER_SHIP,
                        self.wind,
                        self.time,
                        self.sea_level,
                    )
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
    /// Where the waterline has crossed each damaged ship's deck line.
    decks: HashMap<UnitId, Vec<DeckPoint>>,
}

/// One point of a ship's deck line and what the waterline did to it.
#[derive(Debug, Clone, Copy, PartialEq)]
enum DeckPoint {
    /// Above the water.
    Dry,
    /// Went under with the whole deck line (a level ship) or was under when first seen:
    /// lets no debris go.
    Silent,
    /// The waterline crossed it at this time (s), the ship in this pose.
    Crossed(f64, UnitPose),
}

/// Model y of the deck line's points relative to the sea (render and mission frames agree
/// on the waterline): the deck point at model `z` in `pose` is awash when this is `<= 0`.
fn deck_level(pose: &UnitPose, deck: f32, z: f32) -> f32 {
    pose_transform(pose, DVec3::ZERO)
        .transform_point3(Vec3::new(0.0, deck, z))
        .y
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
            self.damaged.retain(|id, _| snap.unit(*id).is_some());
            self.lost.retain(|id, _| snap.unit(*id).is_some());
        }
        for u in snap.units.iter().filter(|u| u.kind == UnitKind::Ship) {
            if hurt(u) {
                self.damaged.entry(u.id).or_insert(now);
            }
            if u.loss.is_some() || !u.alive {
                self.lost.entry(u.id).or_insert(now);
            }
            if self.damaged.contains_key(&u.id) {
                self.track_deck(u, now);
            }
        }
        self.decks.retain(|id, _| snap.unit(*id).is_some());
    }

    /// Notes where the waterline crosses a damaged ship's deck line: a point that goes
    /// under while another is still dry is where debris is let go; a ship whose whole deck
    /// line goes under at once (sinking level) lets none go, nor does a point that was
    /// under already when the ship was first seen.
    fn track_deck(&mut self, u: &UnitView, now: f64) {
        let length = u.length as f32;
        if length <= 0.0 {
            return;
        }
        let pose = UnitPose::of(u);
        let deck = deck_height(length);
        let points: Vec<f32> = deck_samples().collect();
        let track = self.decks.entry(u.id).or_insert_with(|| {
            points
                .iter()
                .map(|f| {
                    if deck_level(&pose, deck, f * length) <= 0.0 {
                        DeckPoint::Silent
                    } else {
                        DeckPoint::Dry
                    }
                })
                .collect()
        });
        if track.len() != points.len() {
            return;
        }
        let under: Vec<bool> = points
            .iter()
            .map(|f| deck_level(&pose, deck, f * length) <= 0.0)
            .collect();
        let any_dry = under.iter().any(|u| !u);
        for (point, under) in track.iter_mut().zip(under) {
            if *point == DeckPoint::Dry && under {
                *point = if any_dry {
                    DeckPoint::Crossed(now, pose)
                } else {
                    DeckPoint::Silent
                };
            }
        }
    }

    /// The debris of a ship let go so far (render frame).
    fn releases(&self, id: UnitId, hull: &HullBox, time: f64, origin: DVec3) -> Vec<DebrisRelease> {
        let Some(track) = self.decks.get(&id) else {
            return Vec::new();
        };
        deck_points(hull.length)
            .enumerate()
            .filter_map(|(slot, f)| match track[sample_of(f)] {
                DeckPoint::Crossed(t, pose) => Some(DebrisRelease {
                    slot: slot as u32,
                    z: hull.centre.z + f * hull.length,
                    age: (time - t).max(0.0) as f32,
                    pose: pose_transform(&pose, origin),
                }),
                _ => None,
            })
            .collect()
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
            let Some(u) = opensh_sim::snapshot::unit_in(input.units, pose.id)
                .filter(|u| u.kind == UnitKind::Ship)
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
            if pose.position.y <= -DROP_DEPTH && u.fires.is_empty() && over {
                continue;
            }
            let Some((shape, sink)) = (input.model)(u) else {
                continue;
            };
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
                releases: if sink.sinking_entry {
                    let debris = sink.debris_box.unwrap_or(hull);
                    self.releases(u.id, &debris, input.time, input.origin)
                } else {
                    Vec::new()
                },
            });
        }
        out
    }
}

#[cfg(test)]
mod tests;
