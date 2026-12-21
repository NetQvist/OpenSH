//! The gull flock drawn (`documentation/rendering/animation.md`, "Gulls"): the world scene's
//! flock controller ([`FLOCK_CONTROLLER`] in [`WORLD_SCENE`], one in every set) brings out
//! the flock of `opensh_present::gulls` near land; each bird is the library's gull model
//! ([`GULL_FILE`]) with its wings flapping by its own morph loop.
//!
//! The flock steps every frame, drawn or not ([`World::update_gulls`]), from the player's
//! path and the units of the shown time (each lattice time between two frames interpolated)
//! and the land of the terrain's land mask ([`LandCells`]): so it is the same whether watched
//! or not, and the camera never feeds it. Only the drawing ([`World::draw_gulls`],
//! [`World::pose_gulls`]) waits for a view of the world. The gulls' calls come from the same
//! state ([`World::gulls_heard`], `opensh_gamesound`'s ambience).

use std::collections::HashMap;
use std::sync::Arc;

use anyhow::Result;
use std::f32::consts::FRAC_1_SQRT_2;

use glam::{DVec2, DVec3, Mat4, Quat};
use opensh_app::harbour::{Ground, TerrainGround};
use opensh_assets::AssetCache;
use opensh_core::coords::{GeoPos, WorldPos};
use opensh_formats::bfd::{self, CellId, MASK_SIDE};
use opensh_present::gulls::{Flock, FlockUnit, FlockWorld};
use opensh_render::import::SceneImporter;
use opensh_render::{DrawInstance, Renderer, UploadedScene};
use opensh_sim::UnitKind;
use opensh_sim::pose::{UnitPose, pose_rotation};
use opensh_sim::snapshot::{Snapshot, unit_in};
use opensh_vfs::Vfs;
use opensh_world::TerrainDatabase;

use super::World;
use super::morphs::MorphRigs;

/// The world scene (*data*).
pub const WORLD_SCENE: &str = "data/scene.dat";
/// The flock's controller class in it (*data*: one, without properties, in every set).
pub const FLOCK_CONTROLLER: &str = "BirdCtrl";
/// The gull model: the library's gull file, with its wing morph (*data*; the controller
/// names no file).
pub const GULL_FILE: &str = "data/Library/Pescarus.dat";
/// Units farther than this from the boat are not handed to the flock (m, *ours*: well
/// beyond the follow range of 1.6 km).
pub const UNIT_RANGE: f64 = 3_000.0;
/// Birds farther than this from the render origin are not drawn (m, *ours*).
pub const DRAW_RANGE: f64 = 3_000.0;
/// The gull model's turn into a bird's frame (bow −Z, back +Y, starboard wing +X): the
/// library file holds the gull on its side, head +Z and back −X (*our reading*, from the
/// model rendered from each side: the feet and the belly face +X).
pub const GULL_TURN: Quat = Quat::from_xyzw(FRAC_1_SQRT_2, -FRAC_1_SQRT_2, 0.0, 0.0);
/// Each bird flaps this much later in its loop than the one before (s, *ours*).
pub const FLAP_PHASE_S: f64 = 0.37;
/// Mixed into the run's seed for the flock's draws.
const SEED_SALT: u64 = 0x6011_F10C_C5EE_D5A1;
/// Mask pixels per degree of a terrain cell (the last row and column are the neighbour's).
const MASK_PER_DEGREE: usize = MASK_SIDE - 1;

/// Whether the world scene carries the flock controller.
pub fn world_has_flock(vfs: &Vfs, cache: &mut AssetCache) -> bool {
    cache
        .scene(vfs, WORLD_SCENE)
        .is_ok_and(|s| s.controllers.iter().any(|c| c.class == FLOCK_CONTROLLER))
}

/// The land of a one-degree cell's mask: its land pixels and their centre (world `x`, `z`,
/// m); `None` without land. A mask is `MASK_SIDE²` bytes, north row first, any non-zero
/// byte land; the shared last row and column are left to the neighbours.
pub fn cell_land(id: CellId, mask: &[u8]) -> Option<(f64, DVec2)> {
    let (mut n, mut sx, mut sy) = (0u64, 0u64, 0u64);
    for y in 0..MASK_PER_DEGREE {
        let row = mask.get(y * MASK_SIDE..y * MASK_SIDE + MASK_PER_DEGREE)?;
        for (x, &v) in row.iter().enumerate() {
            if v != 0 {
                n += 1;
                sx += x as u64;
                sy += y as u64;
            }
        }
    }
    (n > 0).then(|| {
        let per = MASK_PER_DEGREE as f64;
        // Mask samples lie on the grid's points (`x / 600` of a degree east of the west edge).
        let lon = f64::from(id.west) + sx as f64 / n as f64 / per;
        let lat = f64::from(id.north) - sy as f64 / n as f64 / per;
        let w = WorldPos::from_geo(GeoPos::new(lon, lat, 0.0)).0;
        (n as f64, DVec2::new(w.x, w.z))
    })
}

/// The centre of the land of several cells, each weighted by its land pixels.
pub fn land_centre(cells: impl IntoIterator<Item = (f64, DVec2)>) -> Option<DVec2> {
    let (n, sum) = cells
        .into_iter()
        .fold((0.0, DVec2::ZERO), |(n, s), (k, c)| (n + k, s + c * k));
    (n > 0.0).then(|| sum / n)
}

/// The land near the boat from the terrain's land mask, one-degree cell by cell (each
/// cell's land read once), and the ground's height.
pub struct LandCells {
    db: Arc<TerrainDatabase>,
    /// World position of the mission frame's origin.
    origin: DVec3,
    cells: HashMap<CellId, Option<(f64, DVec2)>>,
    ground: TerrainGround,
}

impl std::fmt::Debug for LandCells {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LandCells")
            .field("origin", &self.origin)
            .field("cells", &self.cells.len())
            .finish_non_exhaustive()
    }
}

impl LandCells {
    /// The land of `db` for a mission whose frame starts at world position `origin`.
    pub fn new(db: Arc<TerrainDatabase>, origin: DVec3) -> Self {
        Self {
            ground: TerrainGround::new(db.clone()),
            db,
            origin,
            cells: HashMap::new(),
        }
    }

    /// A cell's land (read on first use; a cell that does not read counts as sea).
    fn cell(&mut self, id: CellId) -> Option<(f64, DVec2)> {
        let db = &self.db;
        *self.cells.entry(id).or_insert_with(|| {
            let entries = db.index().cell(id)?;
            let bytes = db.read_entry(entries.mask).ok()?;
            let mask = bfd::decode_mask(&bytes).ok()?;
            cell_land(id, &mask)
        })
    }

    /// The centre of the land in the cell of `at` and the eight around it (mission frame);
    /// `None` without land.
    pub fn centre_near(&mut self, at: DVec3) -> Option<DVec3> {
        let g = WorldPos(self.origin + at).to_geo();
        let mut found = Vec::with_capacity(9);
        for dy in -1..=1 {
            for dx in -1..=1 {
                let id = CellId::containing(g.lon + f64::from(dx), g.lat + f64::from(dy));
                found.extend(self.cell(id));
            }
        }
        let c = land_centre(found)?;
        Some(DVec3::new(c.x - self.origin.x, 0.0, c.y - self.origin.z))
    }

    /// The ground's height or sea level, whichever is higher, under a mission-frame point
    /// (m).
    pub fn ground(&mut self, x: f64, z: f64) -> f64 {
        let h = self.ground.height(self.origin.x + x, self.origin.z + z);
        if h.is_finite() { h.max(0.0) } else { 0.0 }
    }
}

/// The boat and the units near it at one frame.
#[derive(Debug, Clone, Default)]
struct FrameUnits {
    time: f64,
    boat: Option<DVec3>,
    units: Vec<FlockUnit>,
}

impl FrameUnits {
    /// The player's boat and the units within [`UNIT_RANGE`] of it at the shown time.
    fn of(snap: &Snapshot, poses: &[UnitPose], time: f64) -> Self {
        let player = snap.player.as_ref().map(|p| p.id);
        let boat = poses
            .iter()
            .find(|p| Some(p.id) == player)
            .map(|p| p.position);
        let units = boat.map_or_else(Vec::new, |boat| {
            poses
                .iter()
                .filter(|p| Some(p.id) != player)
                .filter(|p| p.position.distance(boat) < UNIT_RANGE)
                .filter_map(|p| {
                    let u = unit_in(&snap.units, p.id)?;
                    let kind = matches!(u.kind, UnitKind::Ship | UnitKind::Submarine);
                    (kind && u.alive).then(|| FlockUnit {
                        id: u64::from(u.id.0),
                        position: p.position,
                        radius: 0.5 * u.length,
                        ship: u.kind == UnitKind::Ship,
                    })
                })
                .collect()
        });
        Self { time, boat, units }
    }
}

/// The world as the flock sees it between two frames: each lattice time's boat and units
/// interpolated between the last frame's and this one's.
struct Between<'a> {
    last: &'a FrameUnits,
    now: &'a FrameUnits,
    land: Option<&'a mut LandCells>,
}

impl Between<'_> {
    /// The share of the way from the last frame to this one at `t`.
    fn share(&self, t: f64) -> f64 {
        let span = self.now.time - self.last.time;
        if span > 0.0 {
            ((t - self.last.time) / span).clamp(0.0, 1.0)
        } else {
            1.0
        }
    }
}

impl FlockWorld for Between<'_> {
    fn boat(&self, t: f64) -> Option<DVec3> {
        let now = self.now.boat?;
        Some(match self.last.boat {
            Some(last) => last.lerp(now, self.share(t)),
            None => now,
        })
    }

    fn units(&self, t: f64, out: &mut Vec<FlockUnit>) {
        out.clear();
        let s = self.share(t);
        out.extend(self.now.units.iter().map(|u| {
            let last = self.last.units.iter().find(|l| l.id == u.id);
            FlockUnit {
                position: last.map_or(u.position, |l| l.position.lerp(u.position, s)),
                ..*u
            }
        }));
    }

    fn land_near(&mut self, at: DVec3) -> Option<DVec3> {
        self.land.as_mut()?.centre_near(at)
    }

    fn ground(&mut self, x: f64, z: f64) -> f64 {
        self.land.as_mut().map_or(0.0, |l| l.ground(x, z))
    }
}

/// One drawn bird: its model's scene and its wing morph.
#[derive(Debug)]
struct GullRig {
    scene: UploadedScene,
    rigs: MorphRigs,
}

/// The gull model's state.
#[derive(Debug, Default)]
enum GullModel {
    /// Not asked for yet.
    #[default]
    Unloaded,
    /// One scene per bird, so each flaps on its own phase, and the model's fit into a
    /// bird's frame ([`gull_fit`]).
    Ready(Vec<GullRig>, Mat4),
    /// The file did not load (logged once).
    Missing,
}

/// The gull flock of a mission.
#[derive(Debug, Default)]
pub struct Gulls {
    /// The world scene carries the flock controller (`None`: not looked yet).
    controller: Option<bool>,
    flock: Option<Flock>,
    land: Option<LandCells>,
    last: FrameUnits,
    model: GullModel,
}

/// What a frame hands the flock.
#[derive(Debug, Clone, Copy)]
pub struct GullsInput<'a> {
    /// The newest snapshot (the units' kinds and lengths, the player, the run's seed).
    pub snap: &'a Snapshot,
    /// The poses of the shown time.
    pub poses: &'a [UnitPose],
    /// The shown simulation time (s).
    pub time: f64,
    /// The terrain database and the world position of the mission frame's origin (`None`:
    /// no land data: no gulls).
    pub land: Option<(&'a Arc<TerrainDatabase>, DVec3)>,
}

/// The gull model's fit into a bird's frame: centred on its bounds (the file places it
/// off its origin) and turned by [`GULL_TURN`].
pub fn gull_fit(model: &opensh_assets::Model) -> Mat4 {
    let centre = model
        .bounds()
        .map_or(glam::Vec3::ZERO, |b| 0.5 * (b.min + b.max));
    Mat4::from_quat(GULL_TURN) * Mat4::from_translation(-centre)
}

/// Uploads the gull model once per bird with its morph bound.
fn upload_gulls(renderer: &mut Renderer, vfs: &Vfs, cache: &mut AssetCache) -> Result<GullModel> {
    let model = crate::hazards::file_model(vfs, cache, GULL_FILE)?;
    let fit = gull_fit(&model);
    let mut out = Vec::with_capacity(opensh_present::gulls::BIRDS);
    for _ in 0..opensh_present::gulls::BIRDS {
        let mut importer = SceneImporter::new();
        let placed = importer.add_model(&model, Mat4::IDENTITY);
        let mut rigs = MorphRigs::of(&model, &[], Vec::new(), &importer, &placed.parts);
        let scene = renderer.upload_scene(&importer.finish())?;
        rigs.upload(renderer, &scene);
        out.push(GullRig { scene, rigs });
    }
    Ok(GullModel::Ready(out, fit))
}

impl World {
    /// Steps the gull flock to the frame's time (every frame, whether the world is seen or
    /// not) and loads the gull model the first time the flock is out.
    pub fn update_gulls(&mut self, renderer: &mut Renderer, vfs: &Vfs, input: GullsInput<'_>) {
        let g = &mut self.gulls;
        let has = *g
            .controller
            .get_or_insert_with(|| world_has_flock(vfs, &mut self.cache));
        if !has {
            return;
        }
        let Some(seed) = input.snap.player.as_ref().map(|p| p.seed) else {
            return;
        };
        if g.land.is_none()
            && let Some((db, origin)) = input.land
        {
            g.land = Some(LandCells::new(db.clone(), origin));
        }
        let flock = g.flock.get_or_insert_with(|| {
            let mut f = Flock::new(seed ^ SEED_SALT);
            f.reset(input.time);
            f
        });
        let now = FrameUnits::of(input.snap, input.poses, input.time);
        let mut world = Between {
            last: &g.last,
            now: &now,
            land: g.land.as_mut(),
        };
        flock.advance(input.time, &mut world);
        g.last = now;
        if flock.is_out() && matches!(g.model, GullModel::Unloaded) {
            g.model = upload_gulls(renderer, vfs, &mut self.cache).unwrap_or_else(|e| {
                tracing::info!("gulls: no gull model: {e:#}");
                GullModel::Missing
            });
        }
    }

    /// The gulls' draw instances for a frame with `origin` at game time `now` (s; each bird
    /// between its last two lattice steps, `Flock::drawn_position`), none while the flock
    /// is in.
    pub fn draw_gulls(&self, origin: DVec3, now: f64, out: &mut Vec<DrawInstance>) {
        let (Some(flock), GullModel::Ready(rigs, fit)) = (&self.gulls.flock, &self.gulls.model)
        else {
            return;
        };
        for (i, (bird, rig)) in flock.birds().iter().zip(rigs).enumerate() {
            let at = flock.drawn_position(i, now).unwrap_or(bird.position) - origin;
            if at.length() > DRAW_RANGE {
                continue;
            }
            let t = Mat4::from_rotation_translation(
                pose_rotation(bird.heading, bird.pitch, bird.bank),
                at.as_vec3(),
            ) * *fit;
            out.extend(rig.scene.instances.iter().map(|i| DrawInstance {
                transform: t * i.transform,
                ..*i
            }));
        }
    }

    /// Poses the gulls' wings at game time `now` (s; each bird on its own phase of its
    /// model's loop) while the flock is out. Call before [`World::pose_morphs`], which
    /// blends them.
    pub fn pose_gulls(&self, renderer: &mut Renderer, now: f64) {
        let (Some(flock), GullModel::Ready(rigs, _)) = (&self.gulls.flock, &self.gulls.model)
        else {
            return;
        };
        if !flock.is_out() {
            return;
        }
        for (i, rig) in rigs.iter().enumerate() {
            rig.rigs.pose_loops(renderer, now + i as f64 * FLAP_PHASE_S);
        }
    }

    /// Where the gulls are heard from (the flock's centre, mission frame) while the flock
    /// is out.
    pub fn gulls_heard(&self) -> Option<DVec3> {
        self.gulls.flock.as_ref().and_then(Flock::centre)
    }

    /// The flock (tests and logs).
    pub fn gull_flock(&self) -> Option<&Flock> {
        self.gulls.flock.as_ref()
    }
}

impl Gulls {
    /// Frees the gull model's GPU side.
    pub fn release(self, renderer: &mut Renderer) {
        if let GullModel::Ready(rigs, _) = self.model {
            for mut r in rigs {
                r.rigs.release(renderer);
                renderer.release_scene(r.scene);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cells_land_centre_is_its_land_pixels_mean() {
        let id = CellId::new(-5, 48).unwrap();
        let mut mask = vec![0u8; MASK_SIDE * MASK_SIDE];
        assert!(cell_land(id, &mask).is_none(), "all sea");
        // Land in the cell's north-east quarter.
        for y in 0..300 {
            for x in 300..600 {
                mask[y * MASK_SIDE + x] = 1;
            }
        }
        // The shared last column is the neighbour's.
        mask[10 * MASK_SIDE + 600] = 1;
        let (n, c) = cell_land(id, &mask).unwrap();
        assert_eq!(n, 90_000.0);
        let g = WorldPos::new(c.x, 0.0, c.y).to_geo();
        // Samples 300..599 across and 0..299 down: their mean 449.5 and 149.5 of 600.
        let (lon, lat) = (-5.0 + 449.5 / 600.0, 48.0 - 149.5 / 600.0);
        assert!(
            (g.lon - lon).abs() < 1e-6 && (g.lat - lat).abs() < 1e-6,
            "{g:?}"
        );
        // Cells weigh by their land.
        let a = (3.0, DVec2::new(0.0, 0.0));
        let b = (1.0, DVec2::new(4.0, 8.0));
        assert_eq!(land_centre([a, b]), Some(DVec2::new(1.0, 2.0)));
        assert_eq!(land_centre([]), None);
    }

    #[test]
    fn the_gull_turns_head_first_back_up() {
        let close = |a: glam::Vec3, b: glam::Vec3| (a - b).length() < 1e-6;
        assert!(
            close(GULL_TURN * glam::Vec3::Z, glam::Vec3::NEG_Z),
            "head to the bow"
        );
        assert!(
            close(GULL_TURN * glam::Vec3::NEG_X, glam::Vec3::Y),
            "back up"
        );
        assert!((GULL_TURN.length() - 1.0).abs() < 1e-6);
    }

    #[test]
    fn lattice_times_between_frames_are_interpolated() {
        let unit = |x: f64| FlockUnit {
            id: 3,
            position: DVec3::new(x, 0.0, 0.0),
            radius: 30.0,
            ship: true,
        };
        let last = FrameUnits {
            time: 10.0,
            boat: Some(DVec3::ZERO),
            units: vec![unit(100.0)],
        };
        let now = FrameUnits {
            time: 12.0,
            boat: Some(DVec3::new(20.0, 0.0, 0.0)),
            units: vec![unit(300.0)],
        };
        let mut w = Between {
            last: &last,
            now: &now,
            land: None,
        };
        assert_eq!(w.boat(11.0), Some(DVec3::new(10.0, 0.0, 0.0)));
        let mut out = Vec::new();
        w.units(11.5, &mut out);
        assert_eq!(out[0].position.x, 250.0);
        assert_eq!(w.land_near(DVec3::ZERO), None);
        assert_eq!(w.ground(0.0, 0.0), 0.0);
    }
}
