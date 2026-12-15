//! Hull damage marks on screen (`documentation/rendering/hull-marks.md`): every shell and
//! torpedo that strikes a ship or boat is noted where it struck the hull (its model frame)
//! with the share of the hull's integrity it took; every frame the hits become the
//! renderer's marks, sized and darkened by the damage where they are (the hits within a
//! mark's reach add to it, so it grows as hits land beside it) after the unit's data
//! (`opensh_app::visual_damage`). The hits are the record: they are saved (`[game marks]`,
//! [`MarkTracker::save`]) and the marks follow from them again on load.
//!
//! The hit points come from the simulation's events (`ShellHit`, `TorpedoHit`,
//! `HomingTorpedoHit`, `LandShellHit`, all with their mission-frame point) and the unit's
//! pose in the snapshot that follows them, set back along its course to the event's tick;
//! the damage from the `Damaged` event of the same tick (the integrity it fell by since
//! the last snapshot, shared among that tick's hits on the unit).

use std::collections::{BTreeMap, HashMap};

use glam::{DVec3, Mat4, Vec3};
use opensh_app::visual_damage::{self, VisualDamage};
use opensh_core::angle::heading_vector;
use opensh_render::{HullMark, HullMarkSet, HullMarksFrame, MarkStyle, Renderer};
use opensh_save::{DocSection, SaveError};
use opensh_sim::pose::UnitPose;
use opensh_sim::snapshot::UnitView;
use opensh_sim::{SimEvent, SimEventKind, Snapshot, UnitId, UnitKind};
use opensh_vfs::Vfs;

use crate::shape::{HullShape, pose_transform};
use crate::sinking::ShipsBuffers;

/// Most hits kept per unit; a further hit adds its damage to the nearest one on its side.
pub const MAX_HITS: usize = 48;
/// A hit nearer the centre line than this (m) is on neither side: under the keel, or
/// struck straight on at the stem or stern; its mark is laid from below.
pub const CENTRE_LINE: f32 = 0.1;
/// How far (m) a part's box reaches beyond the model's bounds (a mark on the hull's
/// outermost plating is inside it).
const BOX_MARGIN: f32 = 1.0;

/// One hit on a hull (model frame of the unit).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HullHit {
    /// Where it struck (model space: +x starboard, +y up, −z towards the bow).
    pub at: Vec3,
    /// +1 starboard, −1 port, 0 on the centre line ([`CENTRE_LINE`]).
    pub side: i8,
    /// The hull integrity it took (%; `Damaged`), 0 when none was reported.
    pub damage: f32,
}

/// A mark made of the hits within its reach (model frame).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MarkSpot {
    /// The first hit's point.
    pub at: Vec3,
    /// Its side.
    pub side: i8,
    /// The damage of its hits (%).
    pub damage: f32,
    /// Index of its first hit (varies the mask's turn).
    pub first: usize,
}

/// The hits on every hull, their units' looks and the textures they name.
#[derive(Debug, Clone, Default)]
pub struct MarkTracker {
    /// Hits by unit (in the order they landed).
    hits: BTreeMap<u32, Vec<HullHit>>,
    /// Each unit's integrity in the last snapshot (the `Damaged` events are measured
    /// against it).
    integrity: HashMap<UnitId, f64>,
    /// The data's look by model path (`None`: the class has no marks).
    looks: HashMap<String, Option<VisualDamage>>,
    /// The mask and dirt textures named so far (lower case), in layer order.
    masks: Vec<String>,
    dirt: Vec<String>,
    /// How many of each the renderer has.
    sent: (usize, usize),
}

/// Whether a unit kind carries hull marks.
fn marked(kind: UnitKind) -> bool {
    matches!(kind, UnitKind::Ship | UnitKind::Submarine)
}

impl MarkTracker {
    /// Notes the hits of `events` on ships and boats, placed with the units of `snap` (the
    /// snapshot published with them, taken after them).
    pub fn on_events(&mut self, events: &[SimEvent], snap: &Snapshot) {
        let mut pending: Vec<(UnitId, u64, HullHit)> = Vec::new();
        for e in events {
            let (target, position, shooter, vents) = match e.kind {
                SimEventKind::ShellHit {
                    target,
                    position,
                    shooter,
                } => (target, position, Some(shooter), false),
                SimEventKind::TorpedoHit {
                    target, position, ..
                }
                | SimEventKind::HomingTorpedoHit { target, position }
                | SimEventKind::AirTorpedoHit {
                    target, position, ..
                } => (target, position, None, true),
                SimEventKind::LandShellHit {
                    target, position, ..
                } => (target, position, None, false),
                _ => continue,
            };
            let Some(u) = unit(snap, target).filter(|u| marked(u.kind)) else {
                continue;
            };
            let dt = (snap.tick.seconds() - e.tick.seconds()).max(0.0);
            let to_model = model_frame(u, dt);
            let mut at = to_model.transform_point3(position.as_vec3());
            // A shell shows on the side facing the gun that fired it (the simulation's
            // shell points lie anywhere across the hull); a torpedo on the side it struck.
            let from_shooter = shooter
                .and_then(|s| unit(snap, s))
                .map(|s| to_model.transform_point3(s.position.as_vec3()).x)
                .filter(|x| x.abs() >= CENTRE_LINE);
            let side = match from_shooter {
                Some(x) => x.signum() as i8,
                None if at.x.abs() >= CENTRE_LINE => at.x.signum() as i8,
                None => 0,
            };
            // A torpedo struck on a side below the waterline vents there: its scorch is
            // laid round the waterline above the hit (*our choice*), not under the sea.
            if vents && side != 0 {
                at.y = at.y.max(0.0);
            }
            pending.push((
                target,
                e.tick.0,
                HullHit {
                    at,
                    side,
                    damage: 0.0,
                },
            ));
        }
        for e in events {
            let SimEventKind::Damaged {
                unit: id,
                integrity,
            } = e.kind
            else {
                continue;
            };
            let before = self.integrity.insert(id, integrity).unwrap_or(1.0);
            let lost = (100.0 * (before - integrity)).max(0.0) as f32;
            let mine: Vec<usize> = (0..pending.len())
                .filter(|&k| pending[k].0 == id && pending[k].1 == e.tick.0)
                .collect();
            for &k in &mine {
                pending[k].2.damage += lost / mine.len() as f32;
            }
        }
        for (id, _, hit) in pending {
            self.add(id, hit);
        }
    }

    /// Adds a hit to a unit's record (the nearest one on its side takes it once the record
    /// is full).
    pub fn add(&mut self, id: UnitId, hit: HullHit) {
        let list = self.hits.entry(id.0).or_default();
        if list.len() < MAX_HITS {
            list.push(hit);
        } else if let Some(near) = list
            .iter_mut()
            .filter(|h| h.side == hit.side)
            .min_by(|a, b| a.at.distance(hit.at).total_cmp(&b.at.distance(hit.at)))
        {
            near.damage += hit.damage;
        }
    }

    /// Notes the units' integrity (the base for the next `Damaged` events) and forgets the
    /// units gone from the mission.
    pub fn observe(&mut self, snap: &Snapshot) {
        for u in &snap.units {
            if marked(u.kind) && !u.removed {
                self.integrity.insert(u.id, u.integrity);
            }
        }
        self.hits.retain(|&id, _| {
            snap.units
                .get(id as usize)
                .is_some_and(|u| u.id.0 == id && !u.removed)
        });
    }

    /// The hits on a unit.
    pub fn hits(&self, id: UnitId) -> &[HullHit] {
        self.hits.get(&id.0).map_or(&[], Vec::as_slice)
    }

    /// Reads the looks of the hit units' classes not read yet and hands the renderer the
    /// textures they name when new ones appeared.
    pub fn prepare(&mut self, renderer: &mut Renderer, vfs: &Vfs, units: &[UnitView]) {
        for &id in self.hits.keys() {
            let Some(u) = units.get(id as usize).filter(|u| u.id.0 == id) else {
                continue;
            };
            if self.looks.contains_key(&*u.model) {
                continue;
            }
            let look = visual_damage::read(vfs, &u.model);
            tracing::debug!("hull marks of {}: {look:?}", u.class);
            if let Some(v) = &look {
                for (list, name) in [(&mut self.masks, &v.mask), (&mut self.dirt, &v.dirt)] {
                    let name = name.to_ascii_lowercase();
                    if !list.contains(&name) {
                        list.push(name);
                    }
                }
            }
            self.looks.insert(u.model.to_string(), look);
        }
        if self.sent != (self.masks.len(), self.dirt.len()) {
            self.sent = (self.masks.len(), self.dirt.len());
            let load = |names: &[String]| -> Vec<_> {
                names
                    .iter()
                    .map(|n| visual_damage::load_texture(vfs, n).unwrap_or_else(|| blank(n)))
                    .collect()
            };
            let (masks, dirt) = (load(&self.masks), load(&self.dirt));
            if let Err(e) = renderer.set_hull_mark_textures(&masks, &dirt) {
                tracing::warn!("hull mark textures: {e}");
            }
        }
    }

    /// The look of a unit's class, if read and in the data.
    pub fn look(&self, u: &UnitView) -> Option<&VisualDamage> {
        self.looks.get(&*u.model).and_then(Option::as_ref)
    }

    /// The renderer's style of a look (its textures' layers).
    fn style(&self, v: &VisualDamage) -> MarkStyle {
        let layer = |list: &[String], name: &str| {
            let name = name.to_ascii_lowercase();
            list.iter().position(|n| *n == name).unwrap_or(0) as u32
        };
        MarkStyle {
            mask: layer(&self.masks, &v.mask),
            dirt: layer(&self.dirt, &v.dirt),
            dirt_tile: v.dirt_tile,
            dirt_turn: v.dirt_angle.to_radians(),
        }
    }

    /// The frame's marked hull parts (render frame): one per hull, a broken ship's two
    /// halves each with its pose.
    pub fn build(&self, input: &MarksInput<'_>) -> MarksBuffers {
        let mut out = MarksBuffers::default();
        for pose in input.poses {
            let Some(hits) = self.hits.get(&pose.id.0) else {
                continue;
            };
            let Some(u) = unit_in(input.units, pose.id).filter(|u| !u.removed) else {
                continue;
            };
            let (Some(look), Some(shape)) = (self.look(u), (input.shape)(u)) else {
                continue;
            };
            let marks: Vec<HullMark> = spots(hits, look)
                .iter()
                .map(|s| {
                    let l = look.look(s.damage);
                    HullMark {
                        centre: s.at,
                        side: f32::from(s.side),
                        radius: l.radius,
                        alpha: l.alpha,
                        turn: turn(u.id, s.first),
                    }
                })
                .filter(|m| m.radius > 0.0)
                .collect();
            if marks.is_empty() {
                continue;
            }
            let half = Vec3::new(
                0.5 * shape.beam + BOX_MARGIN,
                0.0,
                0.5 * shape.length + BOX_MARGIN,
            );
            let min = Vec3::new(-half.x, shape.bottom - BOX_MARGIN, shape.centre.z - half.z);
            let max = Vec3::new(half.x, shape.top + BOX_MARGIN, shape.centre.z + half.z);
            let style = self.style(look);
            let whole = pose_transform(pose, input.origin);
            match input.ships.and_then(|s| s.get(u.id)).filter(|s| s.broken()) {
                Some(ship) => {
                    let halves = ship.visual().half_poses();
                    let cut = ship.break_z;
                    out.sets.push(OwnedSet {
                        pose: halves.fore,
                        min,
                        max: Vec3::new(max.x, max.y, cut),
                        style,
                        marks: marks.clone(),
                    });
                    out.sets.push(OwnedSet {
                        pose: halves.aft,
                        min: Vec3::new(min.x, min.y, cut),
                        max,
                        style,
                        marks,
                    });
                }
                None => out.sets.push(OwnedSet {
                    pose: whole,
                    min,
                    max,
                    style,
                    marks,
                }),
            }
        }
        out
    }

    /// Writes the hits (`[game marks]`): per unit `<id>=x y z side damage;…`.
    pub fn save(&self, s: &mut DocSection) {
        for (id, hits) in &self.hits {
            let line: Vec<String> = hits
                .iter()
                .map(|h| format!("{} {} {} {} {}", h.at.x, h.at.y, h.at.z, h.side, h.damage))
                .collect();
            s.set(&format!("unit.{id}"), line.join(";"));
        }
    }

    /// Reads what [`Self::save`] wrote (replacing the hits; the looks are read again).
    pub fn load(&mut self, s: &DocSection) -> Result<(), SaveError> {
        let mut hits = BTreeMap::new();
        for (key, value) in s.entries() {
            let Some(id) = key.strip_prefix("unit.") else {
                continue;
            };
            let id: u32 = id.parse().map_err(|_| s.bad(key, id))?;
            let mut list = Vec::new();
            for item in value.split(';').filter(|i| !i.trim().is_empty()) {
                let v: Vec<f32> = item
                    .split_whitespace()
                    .map(str::parse)
                    .collect::<Result<_, _>>()
                    .map_err(|_| s.bad(key, item))?;
                let [x, y, z, side, damage] = v[..] else {
                    return Err(s.bad(key, item));
                };
                list.push(HullHit {
                    at: Vec3::new(x, y, z),
                    side: side.clamp(-1.0, 1.0) as i8,
                    damage,
                });
            }
            hits.insert(id, list);
        }
        self.hits = hits;
        self.integrity.clear();
        Ok(())
    }
}

/// A unit by id in a snapshot.
fn unit(snap: &Snapshot, id: UnitId) -> Option<&UnitView> {
    unit_in(&snap.units, id)
}

fn unit_in(units: &[UnitView], id: UnitId) -> Option<&UnitView> {
    units.get(id.index()).filter(|u| u.id == id)
}

/// Mission frame → the unit's model frame `dt` seconds before the snapshot (its pose set
/// back along its course by its speed).
fn model_frame(u: &UnitView, dt: f64) -> Mat4 {
    let mut pose = UnitPose::of(u);
    pose.position -= heading_vector(u.heading) * u.speed * dt;
    pose_transform(&pose, DVec3::ZERO).inverse()
}

/// The marks a unit's hits make: in landing order each hit joins the first mark on its
/// side whose reach (its radius at its damage so far) holds it in the projection's plane,
/// else starts one.
pub fn spots(hits: &[HullHit], look: &VisualDamage) -> Vec<MarkSpot> {
    let mut out: Vec<MarkSpot> = Vec::new();
    for (k, h) in hits.iter().enumerate() {
        let plane = |p: Vec3, side: i8| {
            if side == 0 {
                glam::Vec2::new(p.x, p.z)
            } else {
                glam::Vec2::new(p.z, p.y)
            }
        };
        let near = out.iter_mut().find(|m| {
            m.side == h.side
                && plane(m.at, m.side).distance(plane(h.at, h.side)) < look.look(m.damage).radius
        });
        match near {
            Some(m) => m.damage += h.damage,
            None => out.push(MarkSpot {
                at: h.at,
                side: h.side,
                damage: h.damage,
                first: k,
            }),
        }
    }
    out
}

/// The mask's turn for a mark (radians), fixed by the unit and its first hit.
fn turn(id: UnitId, first: usize) -> f32 {
    let mut x = (u64::from(id.0) << 32 | first as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    x ^= x >> 29;
    (x % 3600) as f32 / 3600.0 * std::f32::consts::TAU
}

/// A transparent stand-in for a texture the data lacks (the layers keep their places).
fn blank(name: &str) -> opensh_render::scene::TextureData {
    tracing::debug!("hull mark texture {name} not in the data: no marks of it");
    opensh_render::scene::TextureData {
        label: name.into(),
        width: 1,
        height: 1,
        pixels: vec![0, 0, 0, 0],
        color_space: opensh_render::scene::ColorSpace::Srgb,
    }
}

/// Everything [`MarkTracker::build`] needs of a frame.
#[derive(Clone, Copy)]
pub struct MarksInput<'a> {
    /// Units of the newest snapshot.
    pub units: &'a [UnitView],
    /// Their poses at the frame's time.
    pub poses: &'a [UnitPose],
    /// Render origin (mission frame).
    pub origin: DVec3,
    /// The frame's damaged ships (a broken one's halves are posed apart).
    pub ships: Option<&'a ShipsBuffers>,
    /// A unit's model shape (`None`: not drawn with a model yet).
    pub shape: &'a dyn Fn(&UnitView) -> Option<HullShape>,
}

impl std::fmt::Debug for MarksInput<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MarksInput")
            .field("units", &self.units.len())
            .finish_non_exhaustive()
    }
}

/// One marked hull part (owned).
#[derive(Debug, Clone, PartialEq)]
pub struct OwnedSet {
    /// Model → render.
    pub pose: Mat4,
    /// Model-space box.
    pub min: Vec3,
    /// Upper corner.
    pub max: Vec3,
    /// The data's look.
    pub style: MarkStyle,
    /// The marks.
    pub marks: Vec<HullMark>,
}

/// One frame's marked hull parts.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MarksBuffers {
    /// The parts.
    pub sets: Vec<OwnedSet>,
}

impl MarksBuffers {
    /// Hands them to the renderer (cleared when empty).
    pub fn apply(&self, renderer: &mut Renderer) {
        let sets: Vec<HullMarkSet<'_>> = self
            .sets
            .iter()
            .map(|s| HullMarkSet {
                pose: s.pose,
                min: s.min,
                max: s.max,
                style: s.style,
                marks: &s.marks,
            })
            .collect();
        renderer.set_hull_marks((!sets.is_empty()).then_some(&HullMarksFrame { sets: &sets }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use opensh_sim::Tick;

    fn stock() -> VisualDamage {
        VisualDamage {
            min_damage: 10.0,
            max_damage: 90.0,
            min_range: 0.3,
            max_range: 1.0,
            min_alpha: 0.5,
            mask: "Expl_mask01_a.tga".into(),
            dirt: "Damage_metal_a.tga".into(),
            dirt_tile: 1.0,
            dirt_angle: 45.0,
        }
    }

    fn merchant(heading: f64, speed: f64) -> UnitView {
        UnitView {
            id: UnitId(0),
            kind: UnitKind::Ship,
            alive: true,
            integrity: 1.0,
            position: DVec3::new(1000.0, 0.0, -2000.0),
            heading,
            speed,
            length: 120.0,
            beam: 16.0,
            model: "data/Sea/M/M.dat".into(),
            ..UnitView::default()
        }
    }

    fn snapshot(tick: u64, units: Vec<UnitView>) -> Snapshot {
        Snapshot {
            tick: Tick(tick),
            units,
            player: None,
            contacts: Vec::new(),
            depth_charges: Vec::new(),
            weather: None,
            sea_scale: Default::default(),
            hazards: Default::default(),
            land: Vec::new(),
            clock_shift_s: 0,
        }
    }

    fn hit_events(tick: u64, at: DVec3, integrity: f64, torpedo: bool) -> Vec<SimEvent> {
        let kind = if torpedo {
            SimEventKind::TorpedoHit {
                torpedo: UnitId(5),
                target: UnitId(0),
                position: at,
            }
        } else {
            SimEventKind::ShellHit {
                shooter: UnitId(1),
                target: UnitId(0),
                position: at,
            }
        };
        vec![
            SimEvent {
                tick: Tick(tick),
                kind,
            },
            SimEvent {
                tick: Tick(tick),
                kind: SimEventKind::Damaged {
                    unit: UnitId(0),
                    integrity,
                },
            },
        ]
    }

    #[test]
    fn hits_are_placed_on_the_hull_where_they_struck() {
        // Heading east (90°): the bow towards +x, starboard towards +z (south).
        let ship = merchant(90f64.to_radians(), 5.0);
        let mut t = MarkTracker::default();
        // A torpedo 20 m ahead of amidships on the starboard side, 4 m down, half a second
        // before the snapshot (the ship has since moved on 2.5 m).
        let at = DVec3::new(1000.0 + 20.0, -4.0, -2000.0 + 8.0);
        let snap = snapshot(10, vec![ship.clone()]);
        let events = hit_events(0, at, 0.55, true);
        t.on_events(&events, &snap);
        let h = t.hits(UnitId(0));
        assert_eq!(h.len(), 1);
        // Model: bow −z, starboard +x; the ship was 2.5 m further back at the hit; the
        // torpedo's mark is raised to the waterline.
        assert!(
            (h[0].at - Vec3::new(8.0, 0.0, -22.5)).length() < 0.05,
            "{:?}",
            h[0]
        );
        assert_eq!(h[0].side, 1);
        assert!((h[0].damage - 45.0).abs() < 1e-3);
        // A shell on the port side measured from the last snapshot's integrity.
        t.observe(&snapshot(
            10,
            vec![UnitView {
                integrity: 0.5,
                ..ship.clone()
            }],
        ));
        let shell = DVec3::new(1000.0 - 30.0, 6.0, -2000.0 - 8.0);
        t.on_events(
            &hit_events(10, shell, 0.47, false),
            &snapshot(10, vec![ship]),
        );
        let h = t.hits(UnitId(0));
        assert_eq!(h[1].side, -1);
        assert!(
            (h[1].at - Vec3::new(-8.0, 6.0, 30.0)).length() < 0.05,
            "{:?}",
            h[1]
        );
        assert!((h[1].damage - 3.0).abs() < 1e-3, "{}", h[1].damage);
    }

    #[test]
    fn marks_grow_as_hits_land_beside_them() {
        let look = stock();
        let hit = |z: f32, damage: f32| HullHit {
            at: Vec3::new(8.0, 2.0, z),
            side: 1,
            damage,
        };
        // One shell: the least mark (3 m, half opaque).
        let one = spots(&[hit(0.0, 4.0)], &look);
        assert_eq!(one.len(), 1);
        assert_eq!(look.look(one[0].damage).radius, 3.0);
        // Shells beside it add to it: it grows and darkens; one 20 m away is a mark of
        // its own; one on the other side too.
        let mut hits = vec![
            hit(0.0, 4.0),
            hit(2.0, 10.0),
            hit(1.0, 16.0),
            hit(20.0, 4.0),
        ];
        hits.push(HullHit {
            side: -1,
            ..hit(0.0, 4.0)
        });
        let marks = spots(&hits, &look);
        assert_eq!(marks.len(), 3);
        assert!((marks[0].damage - 30.0).abs() < 1e-4);
        let grown = look.look(marks[0].damage);
        assert!(grown.radius > 4.5 && grown.alpha > 0.6, "{grown:?}");
        // A full record passes further hits to the nearest.
        let mut t = MarkTracker::default();
        for k in 0..MAX_HITS + 3 {
            t.add(UnitId(2), hit(k as f32 * 30.0, 1.0));
        }
        assert_eq!(t.hits(UnitId(2)).len(), MAX_HITS);
        let total: f32 = t.hits(UnitId(2)).iter().map(|h| h.damage).sum();
        assert!((total - (MAX_HITS + 3) as f32).abs() < 1e-4);
    }

    #[test]
    fn hits_survive_a_save_round_trip() {
        let mut t = MarkTracker::default();
        t.add(
            UnitId(3),
            HullHit {
                at: Vec3::new(7.25, -3.5, -21.125),
                side: 1,
                damage: 45.5,
            },
        );
        t.add(
            UnitId(3),
            HullHit {
                at: Vec3::new(0.0, -9.0, 4.0),
                side: 0,
                damage: 0.0,
            },
        );
        t.add(
            UnitId(7),
            HullHit {
                at: Vec3::new(-2.0, 1.0, 3.0),
                side: -1,
                damage: 2.75,
            },
        );
        let mut s = DocSection::new("game marks");
        t.save(&mut s);
        let mut back = MarkTracker::default();
        back.load(&s).unwrap();
        assert_eq!(back.hits, t.hits);
        let look = stock();
        assert_eq!(
            spots(back.hits(UnitId(3)), &look),
            spots(t.hits(UnitId(3)), &look)
        );
        let mut bad = DocSection::new("game marks");
        bad.set("unit.3", "1 2 x 1 0");
        assert!(MarkTracker::default().load(&bad).is_err());
    }
}
