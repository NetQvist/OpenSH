//! A boat's stream set from the data (`documentation/rendering/hulls-in-water.md`, "Streams
//! from the hull"; format: `notes/formats/controllers/dat-water.md`, "Stream sets"): the
//! nodes of the boat's model whose `WaterInteraction` creates a particle generator of the
//! library (the drain holes along the casing, the bow's waterline, the deck), each started
//! by its own `WaterSurfaceTransition` when its node crosses the sea surface: coming out
//! (the water pouring out of the holes) or, `Diving`, going under. The packs' boats carry
//! them (OAE and GWX); stock's have none and show none.
//!
//! [`read`] takes a class's set from its model and registers its generators with the hull
//! sprays; [`StreamMemory`] times each node's crossings on the game's clock (the one state
//! the streams need: when its node last came out or went under) and [`StreamMemory::step`]
//! hands the renderer the nodes whose generators may still have water in the air.

use std::collections::HashMap;
use std::sync::Arc;

use glam::{DVec2, DVec3, Mat3, Mat4, Quat, Vec3};
use opensh_assets::frame::{self, UNIT_METRES};
use opensh_formats::container::ObjectId;
use opensh_formats::controllers;
use opensh_formats::scene::Scene;
use opensh_sim::UnitId;
use opensh_sim::pose::{UnitPose, pose_rotation};
use opensh_sim::snapshot::UnitView;

/// One node of a stream set.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StreamNode {
    /// The node's place and turn in the model (engine frame, the waterline lift taken off).
    pub position: Vec3,
    pub rotation: Quat,
    /// Its generator in the set.
    pub emitter: u16,
    /// Height (m) above the sea at which its node crosses (`WaterInteraction.Depth` × 10 m).
    pub level: f32,
    /// The generator starts as the node goes under (`WaterSurfaceTransition.Diving`), else as
    /// it comes out.
    pub diving: bool,
    /// The crossing is of the waves' surface at the node (`UsePreciseWaterHeight`), else of
    /// the calm sea level (the boat diving or surfacing, not the waves).
    pub precise: bool,
    /// The generator stays with the node (no `WorldLink`: the drains), else it is left in
    /// the water where it started (the floating foam).
    pub attached: bool,
}

/// A class's stream set: its generators as a registered hull spray and its nodes.
#[derive(Debug, Clone, PartialEq)]
pub struct StreamSet {
    pub spray: opensh_render::HullSprayId,
    pub nodes: Vec<StreamNode>,
    /// The longest a generator runs (s, `LifeTime`) plus its particles' longest life: a
    /// start older than this has nothing left in the air.
    pub reach: f32,
}

/// A generator read from the library: its emitter and its start rule.
struct Generator {
    emitter: opensh_render::HullEmitter,
    diving: bool,
    precise: bool,
}

/// The rest transform of node `id` of `scene` through its parents.
fn node_world(scene: &Scene, id: ObjectId) -> Option<Mat4> {
    let mut node = scene.node(id)?;
    let mut m = frame::local_transform(node.translation, node.rotation);
    for _ in 0..64 {
        let Some(parent) = scene.node(node.parent) else {
            return Some(m);
        };
        m = frame::local_transform(parent.translation, parent.rotation) * m;
        node = parent;
    }
    Some(m)
}

fn tree_of(c: &opensh_formats::scene::Controller) -> Option<controllers::PropertyTree> {
    controllers::decode(c).ok()?.tree().cloned()
}

/// The generator library node `id` of `lib` (its file `lib_path`) carries, with its sprites
/// registered in `book`; `None` without a `FastParticleGenerator` or a
/// `WaterSurfaceTransition` on it.
fn generator(
    vfs: &opensh_vfs::Vfs,
    lib: &Scene,
    lib_path: &str,
    id: ObjectId,
    book: &mut opensh_fxdata::ship_spray::HullSprayBook,
) -> Option<Generator> {
    use opensh_render::{HullEmitter, HullPart, SprayScales};
    let on = |class: &str| lib.controllers_of(id).find(|c| c.class == class);
    let fpg = on("FastParticleGenerator")?;
    let transition = tree_of(on("WaterSurfaceTransition")?)?;
    let p = opensh_assets::particle_gen::ParticleGen::of_controller(fpg)?;
    let tree = tree_of(fpg)?;
    let items = tree
        .get("BitmapParticles")
        .and_then(|v| v.as_array())
        .unwrap_or(&[]);
    let local = items
        .iter()
        .any(|b| b.path("LocalMovement").and_then(|v| v.as_bool()) == Some(true));
    let bitmaps = p
        .bitmaps
        .iter()
        .zip(items)
        .map(|(b, item)| {
            let mode = opensh_fxdata::data_effects::sprite_mode(b);
            let sprite = b
                .material
                .and_then(|m| book.sprite(vfs, lib, lib_path, m, mode));
            let mut out = opensh_fxdata::data_effects::data_bitmap(b, &p.global, sprite);
            // In the node's frame, as long as the data gives it (as the hull sprays').
            let [x, y, z] = vec3(item.path("Velocity.SpeedDirection"));
            out.direction = Vec3::new(x, y, -z);
            out
        })
        .collect();
    // Windows: the fast generators' or the plain ones' (`GenSpeedControl`, `GenHeightControl`).
    let window = |a: &str, b: &str| on(a).or_else(|| on(b)).and_then(tree_of);
    let speed = window("FastGenSpeedControl", "GenSpeedControl");
    let num = |k: &str| {
        speed
            .as_ref()
            .and_then(|t| t.get(k))
            .and_then(|v| v.as_f32())
    };
    let low = |k: &str| num(&format!("MinParameters.{k}")).unwrap_or(1.0);
    let height = window("FastGenHeightControl", "GenHeightControl")
        .and_then(|t| Some([t.get("Min")?.as_f32()?, t.get("Max")?.as_f32()?]));
    let wind = |v: Option<&controllers::Value>| {
        let [x, y, z] = vec3(v);
        Vec3::new(x, y, -z)
    };
    let drift = wind(tree.get("Wind.LocalWind"));
    let flag = |k: &str| transition.get(k).and_then(|v| v.as_bool()).unwrap_or(false);
    Some(Generator {
        emitter: HullEmitter {
            part: HullPart::Stern,
            position: Vec3::ZERO,
            radius: p.emission_area[0] * UNIT_METRES,
            cone: p.emission_area[1].to_radians(),
            drift,
            drift_low: match &speed {
                Some(t) => wind(t.get("MinParameters.LocalWind")),
                None => drift,
            },
            life: if p.life_time > 0.0 { p.life_time } else { 1.0 },
            speeds: num("Min")
                .zip(num("Max"))
                .map(|(a, b)| [a, b].map(|v| v * opensh_core::units::WAKE_DATA_UNIT_F32)),
            low: SprayScales {
                velocity: low("VelocityScale"),
                weight: low("WeightScale"),
                size: low("SizeScale"),
                opacity: low("OpacityScale"),
                life: low("LifeScale"),
                density: low("DensityScale"),
            },
            heights: height.map(|h| h.map(|v| v * UNIT_METRES)),
            bitmaps,
            local,
        },
        diving: flag("Diving"),
        precise: flag("UsePreciseWaterHeight"),
    })
}

fn vec3(v: Option<&controllers::Value>) -> [f32; 3] {
    v.and_then(|v| v.as_vec3()).unwrap_or([0.0; 3])
}

/// Reads the stream set of the boat whose model is `dat_path`: every `WaterInteraction` of
/// the model whose `CreateObject` names a library generator that a `WaterSurfaceTransition`
/// starts. Its generators are added to `book` (one per library node). `None` without any
/// (stock's boats).
pub fn read(
    vfs: &opensh_vfs::Vfs,
    dat_path: &str,
    book: &mut opensh_fxdata::ship_spray::HullSprayBook,
) -> Option<StreamSet> {
    let dat = opensh_assets::shared::unit_scene(vfs, dat_path).ok()?;
    let links: Vec<_> = dat
        .controllers
        .iter()
        .filter(|c| c.class == "WaterInteraction")
        .collect();
    if links.is_empty() {
        return None;
    }
    let lift = opensh_assets::unit::waterline_lift(&dat);
    let index = opensh_assets::unit::library_index(vfs, &mut opensh_assets::AssetCache::default());
    // Library node → (its emitter in the set, start rule); `None`: not a started generator.
    let mut made: HashMap<ObjectId, Option<(u16, bool, bool)>> = HashMap::new();
    let mut emitters = Vec::new();
    let mut nodes = Vec::new();
    let mut reach = 0.0f32;
    let (mut unresolved, mut other) = (0u32, 0u32);
    for c in links {
        let Some(t) = tree_of(c) else { continue };
        let Some(created) = t.get("CreateObject").and_then(|v| v.as_id()) else {
            continue;
        };
        let entry = made.entry(created).or_insert_with(|| {
            let file = index.file_of(created)?;
            let lib = opensh_assets::shared::scene(vfs, file).ok()?;
            let g = generator(vfs, &lib, file, created, book)?;
            let longest = g
                .emitter
                .bitmaps
                .iter()
                .map(|b| b.life + b.life_variation.abs())
                .fold(0.0f32, f32::max);
            reach = reach.max(g.emitter.life + longest);
            emitters.push(g.emitter);
            Some(((emitters.len() - 1) as u16, g.diving, g.precise))
        });
        let Some((emitter, diving, precise)) = *entry else {
            if index.file_of(created).is_none() {
                unresolved += 1;
            } else {
                other += 1;
            }
            continue;
        };
        let Some(world) = node_world(&dat, c.target) else {
            continue;
        };
        let (_, rotation, translation) = world.to_scale_rotation_translation();
        nodes.push(StreamNode {
            position: translation - Vec3::Y * lift,
            rotation,
            emitter,
            level: t.get("Depth").and_then(|v| v.as_f32()).unwrap_or(0.0) * UNIT_METRES,
            diving,
            precise,
            attached: t.get("WorldLink").and_then(|v| v.as_bool()) != Some(true),
        });
    }
    tracing::debug!(
        "stream set of {dat_path}: {} nodes, {} generators ({unresolved} links to no library \
         node, {other} to nodes without a started generator)",
        nodes.len(),
        emitters.len()
    );
    for (k, e) in emitters.iter().enumerate() {
        let of: Vec<&StreamNode> = nodes
            .iter()
            .filter(|n| usize::from(n.emitter) == k)
            .collect();
        let span = |f: &dyn Fn(&StreamNode) -> f32| {
            of.iter()
                .map(|n| f(n))
                .fold((f32::MAX, f32::MIN), |a, v| (a.0.min(v), a.1.max(v)))
        };
        tracing::debug!(
            "  generator {k}: {} nodes, y {:?}, z {:?}, run {} s, {} bitmaps",
            of.len(),
            span(&|n| n.position.y),
            span(&|n| n.position.z),
            e.life,
            e.bitmaps.len()
        );
    }
    if nodes.is_empty() {
        return None;
    }
    let spray = book.add_set(opensh_render::HullSpray { emitters })?;
    Some(StreamSet {
        spray,
        nodes,
        reach,
    })
}

/// One node's crossings: when its generator last started (simulation seconds, newest
/// first), and what the two sources last saw of it.
#[derive(Debug, Clone, Copy, PartialEq)]
struct NodeState {
    starts: [f64; 2],
    /// The node's height above its level by the calm sea (the boat's own depth), at the
    /// last observed snapshot.
    calm: f64,
    /// Above its level by the waves' surface at the last drawn frame (`None`: not seen).
    wave: Option<bool>,
}

impl NodeState {
    /// Records a start at `t` (the two newest are kept).
    fn start(&mut self, t: f64) {
        if t > self.starts[0] {
            self.starts = [t, self.starts[0]];
        } else if t > self.starts[1] && t < self.starts[0] {
            self.starts[1] = t;
        }
    }
}

/// A boat's nodes: the snapshot time of the calm heights, the frame time of the waves'.
#[derive(Debug, Clone, Default)]
struct UnitStreams {
    calm_t: Option<f64>,
    wave_t: Option<f64>,
    nodes: Vec<NodeState>,
}

/// The boats' nodes' crossings, by unit. Two sources start a node's generator: the boat's
/// own rise and fall through the calm sea (diving, surfacing; [`Self::observe`], on the
/// simulation's snapshots, each crossing timed between two of them, so a still after a
/// headless run shows the same) and the waves washing over a surfaced boat's node
/// ([`Self::step`], on the drawn frames, for the generators that follow the waves'
/// surface, `UsePreciseWaterHeight`).
#[derive(Debug, Clone, Default)]
pub struct StreamMemory {
    units: HashMap<UnitId, UnitStreams>,
    /// The wave field's seed (the scenario's, as the renderer's): the look-back samples the
    /// waves as they were.
    seed: Option<u64>,
    /// The simulation's point sampler of the drawn waves' field (built for the grids' sea
    /// state on the first look-back).
    waves: Option<opensh_sim::sea::Sea>,
}

/// Farthest boat (m from the render origin) whose streams are drawn (*our choice*: the
/// renderer draws streams to 800 m).
const RANGE: f64 = 1500.0;
/// Longest gap (s) between two looks at a boat that still times a crossing between them.
const GAP: f64 = 10.0;
/// A waves' crossing this close (s) after a start is the same crossing (*our choice*: a
/// node on the crest's edge flickering between two frames).
const SAME_CROSSING: f64 = 0.2;
/// Most the boat's own water stands over or below the calm sea round a node (m; bounds
/// the look-back to nodes that can cross; the surfacing bulge is about 0.6 m).
const HULL_WATER_REACH: f64 = 1.5;

impl StreamMemory {
    /// Forgets the units not in `keep`.
    pub fn retain(&mut self, keep: impl Fn(UnitId) -> bool) {
        self.units.retain(|id, _| keep(*id));
    }

    /// Uses the simulation's sea (its samplers already built) for the look-back while its
    /// sea state is the drawn one's.
    pub fn set_waves(&mut self, sea: &opensh_sim::sea::Sea) {
        if sea.is_modelled() && self.waves.as_ref().and_then(|w| w.sea_state()) != sea.sea_state() {
            self.waves = Some(sea.clone());
        }
    }

    /// Sets the wave field's seed (the scenario's).
    pub fn set_seed(&mut self, seed: u64) {
        if self.seed != Some(seed) {
            self.seed = Some(seed);
            self.waves = None;
        }
    }

    fn unit(&mut self, id: UnitId, n: usize) -> &mut UnitStreams {
        unit_of(&mut self.units, id, n)
    }

    /// Times the crossings of the calm sea by boat `u`'s nodes (stream set `set`) at the
    /// snapshot of `time`: each node's height is the boat's calm-water height (its depth,
    /// the waves' heave left out) plus the node's in the model; a crossing of its level
    /// between this snapshot and the last, in its generator's direction, starts it at the
    /// time interpolated between the two.
    pub fn observe(&mut self, time: f64, u: &UnitView, set: &StreamSet) {
        let calm_y = u.position.y - u.heave;
        let e = self.unit(u.id, set.nodes.len());
        let last = e.calm_t.filter(|t| time > *t && time - *t <= GAP);
        for (s, n) in e.nodes.iter_mut().zip(&set.nodes) {
            if n.precise {
                // (Timed against the waves' surface as drawn, `Self::step`.)
                continue;
            }
            let h = calm_y + f64::from(n.position.y) - f64::from(n.level);
            if let Some(t0) = last {
                let rose = s.calm <= 0.0 && h > 0.0;
                let fell = s.calm > 0.0 && h <= 0.0;
                if (rose && !n.diving) || (fell && n.diving) {
                    let f = (-s.calm / (h - s.calm)).clamp(0.0, 1.0);
                    s.start(t0 + f * (time - t0));
                }
            }
            s.calm = h;
        }
        e.calm_t = Some(time);
    }

    /// Steps boat `u` at `pose` (its set `set`) to the frame at `time` and adds its nodes
    /// whose generators may still pour to `out` (render frame round `origin`). A generator
    /// that follows the waves (`UsePreciseWaterHeight`) starts when the sea as drawn (the
    /// waves, `sea`, and the boat's own water, `hull`: [`opensh_render::hull_water_height`])
    /// crosses its node's level between two frames in its direction. Without a recent frame
    /// (first seen, a still after a headless run) its last starts are looked for over the
    /// last seconds instead: the boat as it rose or sank at its vertical speed through the
    /// sea as it is now, passed at its speed (`lookback`).
    #[allow(clippy::too_many_arguments)]
    pub fn step(
        &mut self,
        time: f64,
        u: &UnitView,
        pose: &UnitPose,
        set: &Arc<StreamSet>,
        origin: DVec3,
        sea: &dyn Fn(DVec3) -> f64,
        grids: Option<&opensh_app::sea::SeaGrids>,
        hull: Option<&opensh_render::HullWater>,
        out: &mut Vec<opensh_render::HullStream>,
    ) {
        if (pose.position - origin).length() > RANGE {
            return;
        }
        let turn = pose_rotation(pose.heading, pose.pitch, pose.roll);
        let follows = self.units.get(&u.id).is_some_and(|e| {
            e.nodes.len() == set.nodes.len()
                && e.wave_t.is_some_and(|t| time > t && time - t <= GAP)
        });
        // The waves' field for the look-back: the simulation's (`Self::set_waves`), else
        // one built from the seed for the drawn sea state (about 20 ms, once per state).
        if !follows
            && let (Some(seed), Some(g)) = (self.seed, grids)
            && self.waves.as_ref().and_then(|w| w.sea_state()) != Some(g.sea)
        {
            self.waves = Some(opensh_sim::sea::Sea::new(
                g.sea,
                seed,
                opensh_sim::sea::WaveConfig::default(),
            ));
        }
        let waves = self.waves.as_ref().filter(|_| !follows);
        let e = unit_of(&mut self.units, u.id, set.nodes.len());
        if e.wave_t.is_none_or(|t| time >= t) {
            e.wave_t = Some(time);
        }
        let heading = opensh_core::angle::heading_vector(pose.heading);
        let velocity = (heading * u.speed).as_vec3();
        let own = |at: DVec3, h: Option<&opensh_render::HullWater>| {
            let rel = (at - origin).as_vec3();
            h.map_or(0.0, |h| {
                f64::from(opensh_render::hull_water_height(h, rel.x, rel.z))
            })
        };
        let drawn = |at: DVec3, h: Option<&opensh_render::HullWater>| sea(at) + own(at, h);
        let places: Vec<DVec3> = set
            .nodes
            .iter()
            .map(|n| pose.position + (turn * n.position).as_dvec3())
            .collect();
        let heights: Vec<f64> = places.iter().map(|&at| at.y - drawn(at, hull)).collect();
        let past = if follows {
            Vec::new()
        } else {
            lookback(&Lookback {
                time,
                nodes: &set.nodes,
                places: &places,
                heights: &heights,
                velocity: velocity.as_dvec3(),
                hull,
                reach: set.reach,
                sea,
                own: &own,
                waves,
            })
        };
        for (k, (s, n)) in e.nodes.iter_mut().zip(&set.nodes).enumerate() {
            let at = places[k];
            let wave = heights[k];
            if n.precise {
                let above = wave > f64::from(n.level);
                if follows {
                    if s.wave.is_some_and(|w| w != above)
                        && above != n.diving
                        && time - s.starts[0] > SAME_CROSSING
                    {
                        s.start(time);
                    }
                } else {
                    for &t in past.get(k).map_or(&[][..], |v| v.as_slice()) {
                        s.start(time - f64::from(t));
                    }
                }
                s.wave = Some(above);
            }
            let age = |t: f64| (time - t).max(0.0) as f32;
            if age(s.starts[0]) > set.reach {
                continue;
            }
            out.push(opensh_render::HullStream {
                spray: set.spray,
                emitter: n.emitter,
                position: (at - origin).as_vec3(),
                basis: Mat3::from_quat(turn * n.rotation),
                velocity,
                speed: u.speed.max(0.0) as f32,
                height: wave as f32,
                runs: s
                    .starts
                    .map(|t| if t.is_finite() { age(t) } else { f32::INFINITY }),
                attached: n.attached,
                seed: u.id.0.wrapping_mul(0x9e37_79b1) ^ (k as u32).wrapping_mul(0x85eb_ca77),
                strength: match hull {
                    Some(h) if !n.diving => {
                        // The node's place along the hull, behind its stem.
                        let f = heading.as_vec3();
                        let fwd = glam::Vec2::new(f.x, f.z);
                        let rel = (at - origin).as_vec3();
                        let bow =
                            glam::Vec2::new(h.position.x, h.position.z) + fwd * (0.5 * h.length);
                        let x = -(glam::Vec2::new(rel.x, rel.z) - bow).dot(fwd);
                        opensh_render::hullwater::stream_strength(h, x)
                    }
                    _ => 1.0,
                },
            });
        }
    }
}

fn unit_of(units: &mut HashMap<UnitId, UnitStreams>, id: UnitId, n: usize) -> &mut UnitStreams {
    let e = units.entry(id).or_default();
    if e.nodes.len() != n {
        *e = UnitStreams {
            nodes: vec![
                NodeState {
                    starts: [f64::NEG_INFINITY; 2],
                    calm: 0.0,
                    wave: None,
                };
                n
            ],
            ..UnitStreams::default()
        };
    }
    e
}

/// Steps (s) of [`lookback`] (*our choice*: a crossing timed within a quarter second).
const LOOKBACK_STEP: f32 = 0.5;
/// Cells (m) within which [`lookback`] samples the waves once (*our choice*: the waves
/// that lap a casing are tens of metres long; the nodes sit in rows of slots under a
/// metre apart).
const LOOKBACK_CELL: f64 = 2.0;

/// What [`lookback`] looks at: a boat's nodes now (`places`, their heights above the sea
/// as drawn `heights`), its speed and its own water (`hull`; `own`: its height at a point),
/// the waves as drawn now (`sea`) and their field (`waves`: `None`, the waves as they are
/// now).
struct Lookback<'a> {
    time: f64,
    nodes: &'a [StreamNode],
    places: &'a [DVec3],
    heights: &'a [f64],
    velocity: DVec3,
    hull: Option<&'a opensh_render::HullWater>,
    reach: f32,
    sea: &'a dyn Fn(DVec3) -> f64,
    own: &'a dyn Fn(DVec3, Option<&opensh_render::HullWater>) -> f64,
    waves: Option<&'a opensh_sim::sea::Sea>,
}

/// Seconds ago (oldest first, at most two) each node following the waves crossed its level
/// in its generator's direction within the last `reach` seconds, as far as the frame tells:
/// the boat `τ` seconds ago lower by its vertical speed × `τ` (`hull.rise_rate`), its own
/// water as it was then (`hull` at that crossing age and deck), the waves as they were then
/// where the node was (`at − velocity · τ`; the simulation's sampler of the same field, its
/// difference from the drawn sea at the node now carried back). Only nodes that can cross
/// in that time are looked at (their height above their level within the boat's rise over
/// the reach, the waves' twice significant height and its own water's reach); the others
/// get none (empty lists).
fn lookback(l: &Lookback<'_>) -> Vec<Vec<f32>> {
    let rate = l.hull.map_or(0.0, |h| h.rise_rate);
    let steps = (l.reach / LOOKBACK_STEP).ceil() as usize;
    let swing = 2.0 * l.waves.map_or(0.0, |w| w.significant_height()) + HULL_WATER_REACH;
    let can = |k: usize| {
        let n = &l.nodes[k];
        n.precise
            && (l.heights[k] - f64::from(n.level)).abs() <= f64::from(rate.abs() * l.reach) + swing
    };
    let near: Vec<usize> = (0..l.nodes.len()).filter(|&k| can(k)).collect();
    let mut found = vec![Vec::new(); l.nodes.len()];
    if near.is_empty() {
        return found;
    }
    // The sampler's heights at `points` at `time − tau`, once per cell (the drawn surface
    // over the cell's centre, one fixed-point step).
    let sampled = |tau: f32, points: &[DVec3]| -> Option<Vec<f64>> {
        let at = l.waves?.surface_at(l.time - f64::from(tau))?;
        let cell = |p: &DVec3| {
            (
                (p.x / LOOKBACK_CELL).round() as i64,
                (p.z / LOOKBACK_CELL).round() as i64,
            )
        };
        let mut cells: Vec<(i64, i64)> = points.iter().map(cell).collect();
        cells.sort_unstable();
        cells.dedup();
        let mut heights = Vec::with_capacity(cells.len());
        for c in cells.chunks(4) {
            let mut lanes = [DVec2::ZERO; 4];
            for (lane, (x, z)) in lanes.iter_mut().zip(c) {
                *lane = DVec2::new(*x as f64, *z as f64) * LOOKBACK_CELL;
            }
            let r = at.height_slope4_drawn(lanes, 1);
            heights.extend(r.iter().take(c.len()).map(|(y, _)| f64::from(*y)));
        }
        Some(
            points
                .iter()
                .map(|p| cells.binary_search(&cell(p)).map_or(0.0, |i| heights[i]))
                .collect(),
        )
    };
    let now: Vec<DVec3> = near.iter().map(|&k| l.places[k]).collect();
    // The drawn sea's height now less the sampler's: carried back with the node.
    let base: Vec<f64> = near.iter().map(|&k| (l.sea)(l.places[k])).collect();
    let offset: Option<Vec<f64>> =
        sampled(0.0, &now).map(|s| base.iter().zip(s).map(|(b, s)| b - s).collect());
    let mut later: Vec<bool> = near
        .iter()
        .map(|&k| l.heights[k] > f64::from(l.nodes[k].level))
        .collect();
    for i in 1..=steps {
        let tau = i as f32 * LOOKBACK_STEP;
        // (Its stations too, each by its own deck's motion and crossing.)
        let past = l.hull.map(|h| h.earlier(tau));
        let then: Vec<DVec3> = now
            .iter()
            .map(|&p| p - l.velocity * f64::from(tau))
            .collect();
        let waves_then: Option<Vec<f64>> = offset.as_ref().and_then(|o| {
            Some(
                sampled(tau, &then)?
                    .iter()
                    .zip(o)
                    .map(|(s, o)| s + o)
                    .collect(),
            )
        });
        for (j, &k) in near.iter().enumerate() {
            let n = &l.nodes[k];
            let p = then[j];
            let waves = waves_then.as_ref().map_or_else(|| (l.sea)(p), |w| w[j]);
            let sea = waves + (l.own)(p, past.as_ref());
            let y = now[j].y - f64::from(rate * tau);
            let before = y - sea > f64::from(n.level);
            // From `before` (τ ago) to `later` (a step after): a crossing in the
            // generator's direction.
            if before != later[j] && later[j] != n.diving && found[k].len() < 2 {
                found[k].push(tau - 0.5 * LOOKBACK_STEP);
            }
            later[j] = before;
        }
    }
    for f in &mut found {
        f.reverse();
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set() -> Arc<StreamSet> {
        let node = |diving: bool, precise: bool| StreamNode {
            position: Vec3::new(-2.5, 1.5, -10.0),
            rotation: Quat::IDENTITY,
            emitter: 0,
            level: 0.0,
            diving,
            precise,
            attached: true,
        };
        Arc::new(StreamSet {
            spray: opensh_render::HullSprayId(0),
            // Out of the calm sea, out of the waves, under the calm sea.
            nodes: vec![node(false, false), node(false, true), node(true, false)],
            reach: 5.0,
        })
    }

    fn boat(y: f64) -> (UnitView, UnitPose) {
        let u = UnitView {
            kind: opensh_sim::UnitKind::Submarine,
            position: DVec3::new(0.0, y, 0.0),
            ..UnitView::default()
        };
        let pose = UnitPose {
            id: u.id,
            position: DVec3::new(0.0, y, 0.0),
            heading: 0.0,
            pitch: 0.0,
            roll: 0.0,
        };
        (u, pose)
    }

    fn runs(out: &[opensh_render::HullStream], k: usize) -> Option<[f32; 2]> {
        // (The nodes all sit at the same place; their seeds tell them apart.)
        let seed = (k as u32).wrapping_mul(0x85eb_ca77);
        out.iter().find(|s| s.seed == seed).map(|s| s.runs)
    }

    #[test]
    fn a_node_starts_its_generator_as_it_crosses() {
        let set = set();
        let mut m = StreamMemory::default();
        let flat = |_: DVec3| 0.0;
        let mut out = Vec::new();
        // Rising through the calm sea, seen once a second: the calm node starts when it
        // crossed (between two snapshots), the diving one does not.
        for (t, y) in [(0.0, -5.0), (1.0, -3.0), (2.0, -1.0), (3.0, 0.0)] {
            m.observe(t, &boat(y).0, &set);
        }
        // The first frame (a still): the waves' node looks back over the boat's rise.
        let (u, pose) = boat(0.0);
        let hull = opensh_render::HullWater {
            position: Vec3::new(0.0, 0.0, -100.0),
            heading: 0.0,
            speed: 0.0,
            length: 10.0,
            beam: 2.0,
            deck: 1.0,
            rise_rate: 1.0,
            crossing_age: 10.0,
            tower: 0.0,
            tower_height: 0.0,
            seed: 0,
            wash: 0.0,
            pitch: 0.0,
            roll: 0.0,
            cut: None,
        };
        m.step(
            3.0,
            &u,
            &pose,
            &set,
            DVec3::ZERO,
            &flat,
            None,
            Some(&hull),
            &mut out,
        );
        let calm = runs(&out, 0).expect("the calm node");
        assert!((calm[0] - 1.25).abs() < 1e-5, "{calm:?}");
        let waves = runs(&out, 1).expect("the waves' node");
        assert!((waves[0] - 1.375).abs() < 0.2, "{waves:?}");
        assert!(runs(&out, 2).is_none());
        // A wave over the node of the surfaced boat, frame by frame: it starts again as the
        // wave falls away.
        let wave = |h: f64| move |_: DVec3| h;
        for (t, h) in [(4.0, 0.0), (4.5, 2.0), (5.0, 0.0)] {
            out.clear();
            m.step(
                t,
                &u,
                &pose,
                &set,
                DVec3::ZERO,
                &wave(h),
                None,
                None,
                &mut out,
            );
        }
        assert_eq!(runs(&out, 1).unwrap()[0], 0.0);
        // Going under: the diving node starts.
        m.observe(5.9, &boat(0.0).0, &set);
        let (u, pose) = boat(-5.0);
        m.observe(6.0, &u, &set);
        out.clear();
        m.step(
            6.0,
            &u,
            &pose,
            &set,
            DVec3::ZERO,
            &flat,
            None,
            None,
            &mut out,
        );
        assert!(runs(&out, 2).unwrap()[0] < 0.1, "{out:?}");
        // Long after: nothing left.
        out.clear();
        m.step(
            16.0,
            &u,
            &pose,
            &set,
            DVec3::ZERO,
            &flat,
            None,
            None,
            &mut out,
        );
        assert!(out.is_empty());
    }
}
