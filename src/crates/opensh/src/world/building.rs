use super::*;

/// A man in the water's uploaded model and its lift (m).
pub(super) type ManModel = (UploadedScene, f32);

pub(super) fn placeholder(label: &str, half: Vec3, color: Vec4) -> SceneDesc {
    let mut scene = SceneDesc::default();
    let mut mesh = cuboid(half);
    mesh.label = label.into();
    let mesh = scene.add_mesh(mesh);
    let material = scene.add_material(MaterialDesc {
        label: label.into(),
        base_color_factor: color,
        roughness: 0.4,
        metallic: 0.3,
        ..MaterialDesc::default()
    });
    scene.add_instance(mesh, material, Mat4::IDENTITY);
    scene
}

/// Builds a unit model (equipment mounted per `options`) as a render scene, with its hull
/// shape, propellers and, for a model with hull halves, the halves appended to the scene
/// and every instance's role in a break.
pub(super) fn load_model(
    vfs: &Vfs,
    cache: &mut AssetCache,
    path: &str,
    options: &UnitOptions,
) -> Result<BuiltModel> {
    let start = Instant::now();
    let mut model =
        load_unit(vfs, cache, path, options).with_context(|| format!("loading {path}"))?;
    if model.parts.is_empty() {
        bail!("{path} has no visible geometry");
    }
    // The tube doors, their shutters shaded like the hull round them.
    let system = opensh_assets::torpedo_system(vfs, cache, path);
    let tube_doors = opensh_assets::tube_doors(vfs, cache, path, &model, &system);
    opensh_assets::shade_shutters_as_hull(&mut model, &tube_doors);
    // The ship guns' crew figures (each body on a mesh of its own, before the import).
    let gun_crews = opensh_assets::morph::gun_crews(vfs, cache, &mut model);
    // Equal meshes (a hull's repeated fittings, equipment other classes mount too) are
    // converted and uploaded once; the meshes the morph pass writes stay the model's own.
    let mut importer = SceneImporter::sharing_geometry();
    for m in &model.morphs {
        importer.keep_own(&m.mesh);
    }
    let placed = importer.add_model(&model, Mat4::IDENTITY);
    let shape = HullShape::of(&model);
    let props = propellers(&model, &placed.parts, false);
    let gun_rigs = guns::GunRig::of(&model, &placed.parts);
    let mast_rigs = masts::MastRig::of(&model, &placed.parts);
    let names = opensh_assets::surface_names(vfs, cache, path);
    let surface_rigs = surfaces::SurfaceRig::of(&model, &names, &placed.parts);
    let door_rigs = doors::DoorRig::of(&model, tube_doors, &placed.parts);
    let found = opensh_assets::aerials::radar_aerials(vfs, cache, path, &model);
    let aerial_rigs = aerials::AerialRig::of(&model, found, &placed.parts);
    let fitting_rigs = opensh_assets::fittings::fitting_rigs(vfs, cache, &model);
    let fitting_rigs = fittings::FittingRigs::of(&model, fitting_rigs, &placed.parts);
    let deck = opensh_assets::deck_crew::deck_figures(vfs, cache, &model);
    let mut morph_rigs =
        morphs::MorphRigs::of(&model, fitting_rigs.rigs(), deck, &importer, &placed.parts);
    let towers = opensh_assets::tower_crew::tower_crews(vfs, cache, &model);
    morph_rigs.add_tower_crews(&model, towers, &importer);
    morph_rigs.add_gun_crews(&model, gun_crews, &importer, &placed.parts);
    let pennant_points = opensh_assets::pennants::pennant_points(&model);
    let mut roles = Vec::new();
    let sinking_entry = opensh_fxdata::sinking::has_sinking_effects(vfs, path);
    let debris_box = model
        .sinking_piece
        .and_then(|n| model.subtree_bounds(n))
        .map(|b| opensh_present::sinking::debris_box(b.min, b.max));
    let mut sink = SinkModel {
        break_z: shape.centre.z,
        has_halves: false,
        sinking_entry,
        debris_box,
    };
    if let Some((whole, halves)) = load_halves(vfs, cache, path, &model) {
        let world = node_transforms(&model);
        let half_node = |h: HullHalf| halves.iter().find(|(k, _)| *k == h).map(|(_, p)| p.node);
        for (part, range) in model.parts.iter().zip(&placed.parts) {
            let role = if part.node == whole {
                Role::WholeHull
            } else {
                let half = [HullHalf::Fore, HullHalf::Aft]
                    .into_iter()
                    .find(|&h| half_node(h).is_some_and(|n| model.is_descendant(part.node, n)));
                Role::Body {
                    half,
                    z: world[part.node].w_axis.z,
                }
            };
            roles.extend(std::iter::repeat_n(role, range.len()));
        }
        let halves_model = Model {
            parts: halves.iter().map(|(_, p)| p.clone()).collect(),
            materials: model.materials.clone(),
            ..Model::default()
        };
        let placed = importer.add_model(&halves_model, Mat4::IDENTITY);
        for ((h, _), range) in halves.iter().zip(&placed.parts) {
            roles.extend(std::iter::repeat_n(Role::Half(*h), range.len()));
        }
        sink = SinkModel {
            break_z: break_z(&halves).unwrap_or(shape.centre.z),
            has_halves: true,
            sinking_entry,
            debris_box,
        };
    }
    let scene = importer.finish();
    let texture_bytes: usize = scene.textures.iter().map(|t| t.pixels.len()).sum();
    tracing::info!(
        "loaded {path}: {} parts, {} triangles, {} textures ({:.1} MB), {} propeller part(s), {} funnel(s), UZO {:?}, watch {:?}, hull halves {} in {:.2?}",
        model.parts.len(),
        model.triangle_count(),
        scene.textures.len(),
        texture_bytes as f64 / 1e6,
        props.len(),
        shape.funnels.len(),
        shape.uzo,
        shape.watch,
        if sink.has_halves { "yes" } else { "no" },
        start.elapsed()
    );
    Ok(BuiltModel {
        scene,
        shape,
        propellers: props,
        guns: gun_rigs,
        masts: mast_rigs,
        surfaces: surface_rigs,
        doors: door_rigs,
        aerials: aerial_rigs,
        fittings: fitting_rigs,
        morphs: morph_rigs,
        pennant_points,
        roles,
        sink,
        crew: Arc::new(crew::CrewSockets::of(&model)),
    })
}

/// Builds a weapon model cut out of its library ([`weapons`]) as a render scene with its
/// shape and propellers (a torpedo's two screws turn against each other).
pub(super) fn build_weapon(model: &Model, label: &str, start: Instant) -> BuiltModel {
    let mut importer = SceneImporter::new();
    let placed = importer.add_model(model, Mat4::IDENTITY);
    let shape = HullShape::of(model);
    let props = propellers(model, &placed.parts, true);
    tracing::info!(
        "loaded {label}: {} parts, {} triangles, {} propeller part(s), length {:.2} m in {:.2?}",
        model.parts.len(),
        model.triangle_count(),
        props.len(),
        shape.length,
        start.elapsed()
    );
    BuiltModel {
        scene: importer.finish(),
        sink: SinkModel {
            break_z: shape.centre.z,
            has_halves: false,
            sinking_entry: false,
            debris_box: None,
        },
        shape,
        propellers: props,
        guns: Vec::new(),
        masts: Vec::new(),
        surfaces: Vec::new(),
        doors: Vec::new(),
        aerials: Vec::new(),
        fittings: fittings::FittingRigs::default(),
        morphs: morphs::MorphRigs::default(),
        pennant_points: Vec::new(),
        roles: Vec::new(),
        crew: Arc::default(),
    }
}

impl<S> BuiltModel<S> {
    /// The model with `scene` in place of its own.
    pub(super) fn with_scene<T>(self, scene: T) -> BuiltModel<T> {
        BuiltModel {
            scene,
            shape: self.shape,
            propellers: self.propellers,
            guns: self.guns,
            masts: self.masts,
            surfaces: self.surfaces,
            doors: self.doors,
            aerials: self.aerials,
            fittings: self.fittings,
            morphs: self.morphs,
            pennant_points: self.pennant_points,
            roles: self.roles,
            sink: self.sink,
            crew: self.crew,
        }
    }

    /// The model with its uploaded scene.
    pub(super) fn into_loaded(self, scene: UploadedScene) -> LoadedModel {
        LoadedModel {
            scene,
            shape: self.shape,
            propellers: self.propellers,
            guns: self.guns,
            masts: self.masts,
            surfaces: self.surfaces,
            doors: self.doors,
            aerials: self.aerials,
            fittings: self.fittings,
            morphs: self.morphs,
            pennant_points: self.pennant_points,
            roles: self.roles,
            sink: self.sink,
            crew: self.crew,
        }
    }
}

impl BuiltModel {
    /// Does the CPU half of the upload (mip chains, vertex interleaving) here, so a worker
    /// thread can take it off the frame; [`upload_prepared`] does the GPU half.
    pub(super) fn prepared(mut self) -> Result<BuiltModel<SceneUpload>> {
        let scene = std::mem::take(&mut self.scene);
        Ok(self.with_scene(SceneUpload::prepare(scene)?))
    }
}

/// Uploads a model prepared on a worker ([`BuiltModel::prepared`]) in one go.
pub(super) fn upload_prepared(
    renderer: &mut Renderer,
    mut m: BuiltModel<SceneUpload>,
) -> Result<LoadedModel> {
    let (scene, _) = renderer.step_scene_upload(&mut m.scene, Duration::MAX)?;
    let scene = scene.context("the scene upload did not finish")?;
    let mut loaded = m.into_loaded(scene);
    loaded.morphs.upload(renderer, &loaded.scene);
    Ok(loaded)
}

/// Uploads a built model.
pub(super) fn upload(renderer: &mut Renderer, m: BuiltModel) -> Result<LoadedModel> {
    let scene = renderer.upload_scene(&m.scene)?;
    let mut loaded = m.into_loaded(scene);
    loaded.morphs.upload(renderer, &loaded.scene);
    Ok(loaded)
}

/// A unit model built on a worker thread, waiting for its upload ([`World::add_prepared`]).
pub struct PreparedModel {
    pub(super) path: String,
    pub(super) built: Result<BuiltModel>,
}

impl std::fmt::Debug for PreparedModel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PreparedModel")
            .field("path", &self.path)
            .field("ok", &self.built.is_ok())
            .finish()
    }
}

impl PreparedModel {
    /// The model stored under `key` ([`World::model_key`]) instead of its path.
    pub fn with_key(mut self, key: String) -> Self {
        self.path = key;
        self
    }

    /// Builds the unit model at `path` with the equipment of `date` (`YYYYMMDD`) without
    /// the GPU: the CPU half of [`World::prepare`], for a worker thread.
    pub fn build(vfs: &Vfs, cache: &mut AssetCache, path: &str, date: u32) -> Self {
        let options = UnitOptions {
            date: Some(date),
            wrecks: true,
            ..UnitOptions::default()
        };
        PreparedModel {
            path: path.to_string(),
            built: load_model(vfs, cache, path, &options),
        }
    }
}
