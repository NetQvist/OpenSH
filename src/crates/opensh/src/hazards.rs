//! Minefields, nets and survivors in the game (`documentation/game/sea-floor-and-hazards.md`, "Hazards"; the
//! simulation's side: `opensh_sim::hazards`): the campaign's fields put into a patrol, and
//! the data's models drawn where the snapshot lists them: mines near the boat, net panels,
//! lifeboats with their crews and men in the water riding the waves.
//!
//! Models (`data/Library`): the mine (`NavalMine`, with its mooring chain) and the net
//! panel (`Col_AntiSubNet`) in every data set; the lifeboats (`Dmy_Raft01`/`02` and `Dummy_Rowboat`, the rafts with the
//! seated crews of the lifeboat crew files) and men in the water
//! (`Dummy_Survivor`/`Survivor2`) in the mod packs only. A model that does not load is not
//! drawn (logged once). The men in the water come with the debris: [`DebrisMen`] (drawn by
//! the world beside the debris pieces that put them out, drifting with them). The crews'
//! waving and weeping figures play their file's own morph loop on game time
//! ([`HazardModels::pose_morphs`]).

use std::f64::consts::FRAC_PI_2;

use anyhow::{Context, Result};
use glam::{DVec2, DVec3, Mat4, Quat, Vec3};
use opensh_assets::{AssetCache, Model, ModelBuilder};
use opensh_campaign::{Campaign, CampaignTime};
use opensh_fxdata::sinking::DebrisSwimmer;
use opensh_render::import::SceneImporter;
use opensh_render::{DrawInstance, Renderer, SceneDesc, UploadedScene};
use opensh_sim::hazards::{self, HazardView, Ordnance, SurvivorKind};
use opensh_sim::{Side, SimState};
use opensh_vfs::Vfs;

use crate::sea::SeaGrids;

/// Library node of the mine.
pub const MINE_NODE: &str = "NavalMine";
/// Library root of a net panel.
pub const NET_NODE: &str = "Col_AntiSubNet";
/// Library roots of the lifeboats: the two rafts and the rowing boat (a group's boats are
/// two of the three; `opensh_sim::hazards::data`).
pub const LIFEBOAT_NODES: [&str; 3] = ["Dmy_Raft01", "Dmy_Raft02", "Dummy_Rowboat"];
/// The lifeboat crews' files (the second only in GWX; the first stands in).
pub const LIFEBOAT_CREWS: [&str; 2] = [
    "data/Library/LifeBoat1_crew.dat",
    "data/Library/LifeBoat2_crew.dat",
];
/// Library roots of the two men in the water.
pub const SWIMMER_NODES: [&str; 2] = ["Dummy_Survivor", "Dummy_Survivor2"];
/// A man in the water floats with the middle of his model this far above the surface
/// (m). *Guess* (half under water).
pub const SWIMMER_FLOAT: f32 = 0.0;

/// The campaign's minefields and nets in place at `time` or at any later time (the whole
/// map: the mines are drawn only where a boat is) into the patrol's state, each with its
/// layer window turned into simulation time from the state's clock now (`time`): a field
/// laid during the patrol appears on its `GameEntryDate`, one cleared goes on its
/// `GameExitDate`. A field's side is its `Side`, else its country's side on the date
/// (`DefSide.cfg`). Returns how many were added.
pub fn add_campaign_fields(state: &mut SimState, campaign: &Campaign, time: CampaignTime) -> usize {
    let date = time.date_code();
    let now = state.tick.seconds();
    // A window bound in simulation seconds; `None` when it is already past (or open).
    let at = |t: CampaignTime| {
        (t > time && t.0 < i64::MAX / 2).then(|| now + t.minutes_since(time) as f64 * 60.0)
    };
    let roster = campaign.roster();
    let side_of = |country: &str| match roster.side_of(country, date) {
        Some(1) => Some(Side::Allies),
        Some(2) => Some(Side::Axis),
        Some(_) => Some(Side::Neutral),
        None => None,
    };
    let (mut n, mut later) = (0, 0);
    let fields = campaign.ordnance().iter().filter(|f| f.window.exit > time);
    for f in fields {
        let o = Ordnance {
            name: f.name.clone(),
            class: f.class.clone(),
            type_code: f.type_code,
            origin: f.origin.clone(),
            side: f.side,
            entry_date: 0,
            exit_date: 0,
            long: f.long,
            lat: f.lat,
            height: f.height,
            density: f.density,
            depth_min: f.depth_min,
            depth_max: f.depth_max,
            waypoints: f
                .waypoints
                .iter()
                .map(|w| (w.long, w.lat, w.radius))
                .collect(),
        };
        let window = (at(f.window.entry), at(f.window.exit));
        if hazards::add_field_window(state, &o, window, side_of) {
            n += 1;
            later += usize::from(window.0.is_some());
        }
    }
    tracing::info!(
        "campaign minefields and nets: {n} ({later} laid later in the patrol) of {}",
        campaign.ordnance().len()
    );
    n
}

/// An uploaded hazard model and where its origin sits relative to the point it is drawn
/// at (`lift`, metres up).
#[derive(Debug)]
struct Piece {
    scene: UploadedScene,
    lift: f32,
    /// Drawn when under water (the data's `VisibleUnderWater` `Under`; true without it).
    under: bool,
}

/// The hazard models, loaded on first need.
#[derive(Debug, Default)]
pub struct HazardModels {
    loaded: bool,
    mine: Option<Piece>,
    net: Option<Piece>,
    lifeboats: Vec<Piece>,
    crews: Vec<Piece>,
    /// The crews' morphing figures (per crew file, as `crews`).
    crew_morphs: Vec<crate::world::morphs::MorphRigs>,
    /// The last view listed a lifeboat (its crews are posed).
    lifeboats_listed: bool,
    swimmers: Vec<Piece>,
}

/// How far up a man in the water's model goes so that its middle is at [`SWIMMER_FLOAT`].
fn swimmer_lift(m: &Model) -> f32 {
    m.bounds()
        .map_or(0.0, |(lo, hi)| SWIMMER_FLOAT - 0.5 * (lo.y + hi.y))
}

/// The men in the water the debris pieces put out where they land
/// (`opensh_fxdata::sinking::debris_swimmers`, `documentation/simulation/hazards.md`,
/// "Hazards and aftermath"): per debris kind, and the men's models ([`SWIMMER_NODES`]
/// order) as scenes with their lifts. Empty in stock (no piece puts out anyone).
#[derive(Debug, Default)]
pub struct DebrisMen {
    /// Per debris kind (the debris models' order).
    pub per_kind: Vec<Vec<DebrisSwimmer>>,
    /// Each man's model and lift (`None`: it did not load).
    pub models: Vec<Option<(SceneDesc, f32)>>,
}

impl DebrisMen {
    /// Builds the men's models when any piece puts out a man: `per_kind` are the links
    /// (`opensh_fxdata::sinking::debris_kinds`' swimmers for [`SWIMMER_NODES`]).
    pub fn with_links(
        vfs: &Vfs,
        cache: &mut AssetCache,
        per_kind: Vec<Vec<DebrisSwimmer>>,
    ) -> Self {
        if per_kind.iter().all(Vec::is_empty) {
            return Self::default();
        }
        let models = SWIMMER_NODES
            .iter()
            .map(
                |n| match crate::world::weapons::library_model(vfs, cache, n) {
                    Ok(m) => {
                        let mut importer = SceneImporter::new();
                        importer.add_model(&m, Mat4::IDENTITY);
                        Some((importer.finish(), swimmer_lift(&m)))
                    }
                    Err(e) => {
                        tracing::info!("debris: no {n} model: {e:#}");
                        None
                    }
                },
            )
            .collect();
        Self { per_kind, models }
    }

    /// Men put out in all.
    pub fn links(&self) -> usize {
        self.per_kind.iter().map(Vec::len).sum()
    }
}

/// Model `variant` of `v`, else the first.
fn pick(v: &[Piece], variant: u8) -> Option<&Piece> {
    v.get(usize::from(variant)).or_else(|| v.first())
}

/// Uploads `model` as a scene.
pub(crate) fn upload(renderer: &mut Renderer, model: &Model) -> Result<UploadedScene> {
    let mut importer = SceneImporter::new();
    importer.add_model(model, Mat4::IDENTITY);
    Ok(renderer.upload_scene(&importer.finish())?)
}

/// Uploads `model` as a scene with its morphing meshes (their file's own loops) bound.
fn upload_morphing(
    renderer: &mut Renderer,
    model: &Model,
) -> Result<(UploadedScene, crate::world::morphs::MorphRigs)> {
    let mut importer = SceneImporter::new();
    let placed = importer.add_model(model, Mat4::IDENTITY);
    let mut rigs =
        crate::world::morphs::MorphRigs::of(model, &[], Vec::new(), &importer, &placed.parts);
    let scene = renderer.upload_scene(&importer.finish())?;
    rigs.upload(renderer, &scene);
    Ok((scene, rigs))
}

/// A whole library file as one model (the lifeboat crews).
pub fn file_model(vfs: &Vfs, cache: &mut AssetCache, path: &str) -> Result<Model> {
    let mut b = ModelBuilder::new(vfs, cache);
    b.add_file(path, Mat4::IDENTITY)
        .with_context(|| format!("loading {path}"))?;
    let m = b.finish();
    anyhow::ensure!(!m.parts.is_empty(), "{path} has no geometry");
    Ok(m)
}

impl HazardModels {
    /// Loads the models the view needs (all at once, the first time anything is listed).
    pub fn prepare(
        &mut self,
        renderer: &mut Renderer,
        vfs: &Vfs,
        cache: &mut AssetCache,
        view: &HazardView,
    ) {
        self.lifeboats_listed = view
            .survivors
            .iter()
            .any(|s| s.kind == SurvivorKind::Lifeboat);
        if self.loaded
            || (view.mines.is_empty() && view.nets.is_empty() && view.survivors.is_empty())
        {
            return;
        }
        self.loaded = true;
        // The data's `VisibleUnderWater` flag of a library node (true without one).
        let under =
            |file: &str, node: &str| hazards::visible_under_water(vfs, file, node).unwrap_or(true);
        let mut piece =
            |label: &str, model: Result<Model>, lift: &dyn Fn(&Model) -> f32, under: bool| {
                match model.and_then(|m| Ok((lift(&m), upload(renderer, &m)?))) {
                    Ok((lift, scene)) => Some(Piece { scene, lift, under }),
                    Err(e) => {
                        tracing::info!("hazards: no {label} model: {e:#}");
                        None
                    }
                }
            };
        let lib =
            |cache: &mut AssetCache, n: &str| crate::world::weapons::library_model(vfs, cache, n);
        let zero = |_: &Model| 0.0;
        let swim = swimmer_lift;
        let (mine_file, net_file) = (hazards::MINE_MODEL.0, hazards::NET_MODEL.0);
        let boat_file = hazards::LIFEBOAT_MODEL.0;
        self.mine = piece(
            "mine",
            lib(cache, MINE_NODE),
            &zero,
            under(mine_file, MINE_NODE),
        );
        self.net = piece(
            "net",
            lib(cache, NET_NODE),
            &zero,
            under(net_file, NET_NODE),
        );
        self.lifeboats = LIFEBOAT_NODES
            .iter()
            .filter_map(|n| piece(n, lib(cache, n), &zero, under(boat_file, n)))
            .collect();
        self.swimmers = SWIMMER_NODES
            .iter()
            .filter_map(|n| piece(n, lib(cache, n), &swim, under(boat_file, n)))
            .collect();
        for path in LIFEBOAT_CREWS.iter().filter(|p| vfs.exists(p)) {
            match file_model(vfs, cache, path).and_then(|m| upload_morphing(renderer, &m)) {
                Ok((scene, rigs)) => {
                    self.crews.push(Piece {
                        scene,
                        lift: 0.0,
                        under: true,
                    });
                    self.crew_morphs.push(rigs);
                }
                Err(e) => tracing::info!("hazards: no {path} model: {e:#}"),
            }
        }
        tracing::info!(
            "hazard models: mine {}, net {}, {} lifeboats, {} crews, {} men in the water",
            self.mine.is_some(),
            self.net.is_some(),
            self.lifeboats.len(),
            self.crews.len(),
            self.swimmers.len()
        );
    }

    /// The draw instances of the view's mines, nets and survivors for a frame with
    /// `origin`; survivors ride the waves of `sea` (sea level without).
    pub fn draw(
        &self,
        view: &HazardView,
        origin: DVec3,
        sea: Option<&SeaGrids>,
        out: &mut Vec<DrawInstance>,
    ) {
        let push = |out: &mut Vec<DrawInstance>, p: &Piece, at: DVec3, rot: Quat| {
            // A model the data does not show under water is left out below the surface.
            if !p.under && at.y + f64::from(p.lift) < -1.0 {
                return;
            }
            let t =
                Mat4::from_rotation_translation(rot, (at - origin).as_vec3() + Vec3::Y * p.lift);
            out.extend(p.scene.instances.iter().map(|i| DrawInstance {
                transform: t * i.transform,
                ..*i
            }));
        };
        if let Some(m) = &self.mine {
            for mine in &view.mines {
                push(out, m, mine.position, Quat::IDENTITY);
            }
        }
        if let Some(n) = &self.net {
            for panel in &view.nets {
                // The model's +X along the line.
                let rot = Quat::from_rotation_y(-(panel.heading - FRAC_PI_2) as f32);
                push(out, n, panel.position, rot);
            }
        }
        for s in &view.survivors {
            let wave = sea.map_or(0.0, |g| g.height(DVec2::new(s.position.x, s.position.z)));
            let at = DVec3::new(s.position.x, wave, s.position.z);
            let rot = Quat::from_rotation_y(-s.heading as f32);
            match s.kind {
                SurvivorKind::Lifeboat => {
                    if let Some(b) = pick(&self.lifeboats, s.variant) {
                        push(out, b, at, rot);
                        // The crew files seat men on the rafts, not in the rowing boat.
                        if s.variant < 2
                            && let Some(c) = pick(&self.crews, s.variant)
                        {
                            push(out, c, at, rot);
                        }
                    }
                }
                SurvivorKind::Swimmer => {
                    if let Some(m) = pick(&self.swimmers, s.variant) {
                        push(out, m, at, rot);
                    }
                }
            }
        }
    }

    /// Poses the lifeboat crews' figures at game time `now` (s; their file's own morph
    /// loops) while the view lists a lifeboat. The renderer blends them with the units'
    /// (`World::pose_morphs`).
    pub fn pose_morphs(&self, renderer: &mut Renderer, now: f64) {
        if self.lifeboats_listed {
            for rigs in &self.crew_morphs {
                rigs.pose_loops(renderer, now);
            }
        }
    }

    /// Frees the uploaded models.
    pub fn release(mut self, renderer: &mut Renderer) {
        for rigs in &mut self.crew_morphs {
            rigs.release(renderer);
        }
        let all = self
            .mine
            .into_iter()
            .chain(self.net)
            .chain(self.lifeboats)
            .chain(self.crews)
            .chain(self.swimmers);
        for p in all {
            renderer.release_scene(p.scene);
        }
    }
}
