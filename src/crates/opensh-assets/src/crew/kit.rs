//! Shared crew assets of a data set: part files, graphs, figures and baked clips.

use super::*;

/// Shared crew assets of a data set: part files, state graphs, assembled figures and baked
/// clips (each built once and shared by every figure that uses it).
#[derive(Debug, Default)]
pub struct CrewKit {
    parts: Option<CrewParts>,
    figures: HashMap<(CrewLook, Gear), Arc<FigureModel>>,
    clips: HashMap<String, Option<Arc<BakedClip>>>,
    /// Per body file ([`CrewParts::bodies`]): its nodes and rest mesh, for baking.
    bodies: Option<Vec<KitBody>>,
    /// (file, node name) → mesh shared between figure models, with its submeshes'
    /// material indices and names (sharing needs the same materials at the same indices).
    meshes: HashMap<(String, String), (Arc<MeshAsset>, Vec<String>)>,
    /// Face rigs per head file.
    faces: face::FaceKit,
    /// Rank patch textures per (grade, qualification, atlas).
    ranks: HashMap<(u8, Option<u8>, usize), Arc<crate::TextureAsset>>,
    /// The rank tables per body folder.
    rank_tables: HashMap<String, Option<Arc<ranks::RankTable>>>,
}

/// A body file as the clips see it.
#[derive(Debug)]
struct KitBody {
    /// The names its nodes are bound by ([`binding_key`]).
    nodes: Vec<String>,
    /// The rest mesh (raw); `None` when the file has none.
    rest: Option<Arc<BodyRest>>,
}

impl KitBody {
    fn load(vfs: &Vfs, cache: &mut AssetCache, path: &str) -> Self {
        let Ok(scene) = cache.scene(vfs, path) else {
            return KitBody {
                nodes: Vec::new(),
                rest: None,
            };
        };
        let rest = scene.nodes.iter().find_map(|n| {
            let mesh = scene.mesh(n.mesh)?.clone();
            BodyRest::new(mesh, n.materials.len()).map(Arc::new)
        });
        KitBody {
            nodes: scene
                .nodes
                .iter()
                .filter_map(|n| scene.name(n.id))
                .map(|n| binding_key(n).to_owned())
                .collect(),
            rest,
        }
    }

    /// Whether a clip was made for this body: it moves one of its nodes.
    fn moved_by(&self, clip: &Clip) -> bool {
        let tracks = clip.tracks.iter().map(|t| t.node.as_str());
        let morphs = clip.morphs.iter().map(|m| m.node.as_str());
        tracks.chain(morphs).any(|n| {
            self.nodes
                .iter()
                .any(|own| own.eq_ignore_ascii_case(binding_key(n)))
        })
    }
}

impl CrewKit {
    /// An empty kit.
    pub fn new() -> Self {
        Self::default()
    }

    /// The part files.
    pub fn parts(&mut self, vfs: &Vfs) -> &CrewParts {
        self.parts.get_or_insert_with(|| CrewParts::find(vfs))
    }

    /// Bytes of the baked clips, figure meshes, face rigs and rank textures held
    /// (estimate; the other textures are counted by the texture cache).
    pub fn bytes(&self) -> usize {
        let clips: usize = self
            .clips
            .values()
            .flatten()
            .map(|c| c.bytes())
            .sum::<usize>()
            + self
                .bodies
                .iter()
                .flatten()
                .filter_map(|b| b.rest.as_ref())
                .map(|b| b.bytes())
                .sum::<usize>();
        let meshes: usize = self.meshes.values().map(|(m, _)| mesh_bytes(m)).sum();
        let ranks: usize = self.ranks.values().map(|t| t.rgba.len()).sum();
        clips + meshes + self.faces.bytes() + ranks
    }

    /// Number of baked clips held.
    pub fn clip_count(&self) -> usize {
        self.clips.values().flatten().count()
    }

    /// The state graph `name` (case-insensitive), if a library file holds it
    /// ([`AssetCache::state_graph`]).
    pub fn graph(
        &mut self,
        vfs: &Vfs,
        cache: &mut AssetCache,
        name: &str,
    ) -> Option<Arc<StateGraph>> {
        cache.state_graph(vfs, name)
    }

    /// The baked clip `name` (any `.anm`), once per data set; `None` if there is no such
    /// clip.
    pub fn clip(
        &mut self,
        vfs: &Vfs,
        cache: &mut AssetCache,
        name: &str,
    ) -> Option<Arc<BakedClip>> {
        let key = name.to_ascii_lowercase();
        if let Some(c) = self.clips.get(&key) {
            return c.clone();
        }
        let baked = cache
            .anm_clip(vfs, name)
            .map(|clip| self.bake(vfs, cache, clip));
        self.clips.insert(key, baked.clone());
        baked
    }

    /// The walking clip ([`WALK_CLIP`]) with the upper body of [`WALK_UPPER_CLIP`]
    /// ([`walk::graft`]: arms down instead of the clip's T-pose arms), once per data set;
    /// the clip as it is when the standing pose is missing or does not fit.
    pub fn walk_clip(&mut self, vfs: &Vfs, cache: &mut AssetCache) -> Option<Arc<BakedClip>> {
        const KEY: &str = "<walk>";
        if let Some(c) = self.clips.get(KEY) {
            return c.clone();
        }
        let walk = self.clip(vfs, cache, WALK_CLIP);
        let grafted = walk.as_ref().map(|w| {
            let upper = self.clip(vfs, cache, WALK_UPPER_CLIP);
            let frames: Option<Vec<Vec<Vec3>>> =
                (0..w.bodies.len()).map(|i| w.positions(i)).collect();
            let stand = upper.as_ref().and_then(|u| u.positions(0));
            let rest: Option<Vec<Vec3>> = w.rest.as_ref().map(|r| {
                r.raw
                    .positions
                    .iter()
                    .map(|p| crate::frame::point(*p))
                    .collect()
            });
            match (frames, stand, rest) {
                (Some(f), Some(s), Some(r)) if !f.is_empty() => match walk::graft(&f, &s, &r) {
                    Some(g) => {
                        let (bodies, quant) = BakedClip::quantise(&g);
                        Arc::new(BakedClip {
                            clip: w.clip.clone(),
                            times: w.times.clone(),
                            bodies,
                            quant,
                            rest: w.rest.clone(),
                        })
                    }
                    None => w.clone(),
                },
                _ => w.clone(),
            }
        });
        self.clips.insert(KEY.to_owned(), grafted.clone());
        grafted
    }

    /// Bakes a clip's body morph (on the mesh of the body it was made for) at the morph's own key times
    /// ([`BodyMorph::bake_times`]: every stored frame the clip reaches, however long the
    /// clip), so blending neighbouring baked frames linearly gives the morph itself.
    fn bake(&mut self, vfs: &Vfs, cache: &mut AssetCache, clip: Arc<Clip>) -> Arc<BakedClip> {
        let duration = clip.duration();
        let i = self.body_of(vfs, cache, &clip, 0);
        let body = self.bodies(vfs, cache).get(i).and_then(|b| b.rest.clone());
        let morph = body.as_ref().and_then(|b| {
            let node = clip.morphs.first()?.node.clone();
            face::clip_morph(vfs, cache, &clip, &node, &b.raw.positions)
        });
        let (times, bodies, quant, rest) = match (body, morph) {
            (Some(b), Some(m)) => {
                let times = m.bake_times(duration);
                let poses: Vec<Vec<Vec3>> = times
                    .iter()
                    .map(|&t| m.sample(t).into_iter().map(crate::frame::point).collect())
                    .collect();
                let (frames, quant) = BakedClip::quantise(&poses);
                (times, frames, quant, Some(b))
            }
            _ => (
                vec![0.0, duration.max(0.0)],
                Vec::new(),
                (Vec3::ZERO, Vec3::ZERO),
                None,
            ),
        };
        Arc::new(BakedClip {
            clip,
            times,
            bodies,
            quant,
            rest,
        })
    }

    /// The body files as the clips see them, in the order of [`CrewParts::bodies`].
    fn bodies(&mut self, vfs: &Vfs, cache: &mut AssetCache) -> &[KitBody] {
        if self.bodies.is_none() {
            let paths = self.parts(vfs).bodies.clone();
            let bodies = paths.iter().map(|p| KitBody::load(vfs, cache, p)).collect();
            self.bodies = Some(bodies);
        }
        self.bodies.as_deref().unwrap_or_default()
    }

    /// The body (index into [`CrewParts::bodies`]) a clip was made for: `own` if the clip
    /// moves it, else the first body it moves; `own` for a clip that moves none.
    fn body_of(&mut self, vfs: &Vfs, cache: &mut AssetCache, clip: &Clip, own: usize) -> usize {
        let bodies = self.bodies(vfs, cache);
        if bodies.get(own).is_some_and(|b| b.moved_by(clip)) {
            return own;
        }
        bodies.iter().position(|b| b.moved_by(clip)).unwrap_or(own)
    }

    /// The body a man wears at a post: his own (`look`), or the one the post's clips were
    /// made for. The bridge's storm set has its own body with its own clips; without this
    /// none of them would move him.
    fn body_at_post(
        &mut self,
        vfs: &Vfs,
        cache: &mut AssetCache,
        look: &CrewLook,
        graph: &Option<Arc<StateGraph>>,
        clips: &[Arc<BakedClip>],
    ) -> usize {
        let count = self.bodies(vfs, cache).len().max(1);
        let own = look.body as usize % count;
        // A graph's idle clips decide: the storm graphs also name clips of the first body.
        let idle = graph.as_ref().and_then(|g| {
            let names = g.idle_clips();
            clips
                .iter()
                .find(|c| names.iter().any(|n| c.clip.name.eq_ignore_ascii_case(n)))
        });
        match idle.or(clips.first()) {
            Some(c) => self.body_of(vfs, cache, &c.clip, own),
            None => own,
        }
    }

    /// The assembled figure of a look with its gear, once per data set.
    pub fn figure(
        &mut self,
        vfs: &Vfs,
        cache: &mut AssetCache,
        look: CrewLook,
        gear: Gear,
    ) -> Result<Arc<FigureModel>, AssetError> {
        if let Some(f) = self.figures.get(&(look, gear)) {
            return Ok(f.clone());
        }
        let parts = self.parts(vfs).clone();
        let mut figure = build_figure(vfs, cache, &parts, look, gear)?;
        self.share_meshes(&mut figure.0, &figure.1);
        if let Some(head) = parts.head(&look) {
            figure.0.face = self.faces.rig(vfs, cache, head);
        }
        if let Some(face) = &figure.0.face {
            let nodes = &figure.0.model.nodes;
            figure.0.eyes = face
                .eyes
                .iter()
                .filter_map(|e| {
                    let n = nodes
                        .iter()
                        .position(|n| binding_key(&n.name).eq_ignore_ascii_case(&e.node))?;
                    Some((n, e.clone()))
                })
                .collect();
        }
        self.rank_patches(vfs, &parts, &mut figure.0, &look);
        let f = Arc::new(figure.0);
        self.figures.insert((look, gear), f.clone());
        Ok(f)
    }

    /// Gives the body's rank-patch material the look's patches cut from the rank atlas
    /// ([`ranks`]).
    fn rank_patches(
        &mut self,
        vfs: &Vfs,
        parts: &CrewParts,
        figure: &mut FigureModel,
        look: &CrewLook,
    ) {
        let Some(body) = figure.body else { return };
        let Some(dir) = parts
            .body(look)
            .and_then(|p| p.rsplit_once('/'))
            .map(|(d, _)| d.to_string())
        else {
            return;
        };
        let table = self
            .rank_tables
            .entry(dir.to_ascii_lowercase())
            .or_insert_with(|| {
                ranks::RankTable::load(vfs, &format!("{dir}/Ranks.ini")).map(Arc::new)
            })
            .clone();
        let Some(table) = table else { return };
        let mats: Vec<usize> = figure.model.parts[body]
            .mesh
            .submeshes
            .iter()
            .map(|s| s.material)
            .collect();
        for m in mats {
            let Some(mat) = figure.model.materials.get(m) else {
                continue;
            };
            if !mat.name.to_ascii_lowercase().contains("rank") {
                continue;
            }
            let Some(atlas) = mat.base_texture.clone() else {
                continue;
            };
            let key = (look.grade, look.qualification, Arc::as_ptr(&atlas) as usize);
            let tex = self
                .ranks
                .entry(key)
                .or_insert_with(|| Arc::new(table.compose(&atlas, look)))
                .clone();
            if let Some(mat) = figure.model.materials.get_mut(m) {
                mat.base_texture = Some(tex);
                mat.alpha = crate::AlphaMode::Mask(0.5);
            }
        }
    }

    /// Replaces the figure's meshes by the kit's copies of the same file node when the
    /// materials match, so figures share their head, headgear and prop meshes.
    fn share_meshes(&mut self, figure: &mut FigureModel, sources: &[String]) {
        for (i, part) in figure.model.parts.iter_mut().enumerate() {
            let Some(file) = sources.get(i) else { continue };
            let names: Vec<String> = part
                .mesh
                .submeshes
                .iter()
                .map(|s| {
                    figure
                        .model
                        .materials
                        .get(s.material)
                        .map_or(String::new(), |m| {
                            // The index too: a shared mesh's submeshes index the material
                            // list of the figure that built it.
                            format!("{}:{}#{:p}", s.material, m.name, texture_ptr(m))
                        })
                })
                .collect();
            let key = (file.clone(), part.name.clone());
            match self.meshes.get(&key) {
                Some((mesh, n)) if *n == names => part.mesh = mesh.clone(),
                Some(_) => {}
                None => {
                    self.meshes.insert(key, (part.mesh.clone(), names));
                }
            }
        }
    }

    /// Places figures on the crew sockets of `host` (a room or a unit model): the men of
    /// `roster` on their stations ([`assign`]), defaults where `fill` says so. Sockets whose
    /// figure fails to build are left empty (logged).
    pub fn crew_for(
        &mut self,
        vfs: &Vfs,
        cache: &mut AssetCache,
        host: &Model,
        roster: &[RosterMan],
        fill: impl Fn(&CrewSocket) -> bool,
    ) -> CrewSet {
        let mut set = self.crew_on(vfs, cache, &host.crew_sockets, roster, fill);
        set.face_watch(&socket_transforms(host));
        set
    }

    /// [`CrewKit::crew_for`] on a model's sockets ([`Model::crew_sockets`]).
    pub fn crew_on(
        &mut self,
        vfs: &Vfs,
        cache: &mut AssetCache,
        sockets: &[CrewSocket],
        roster: &[RosterMan],
        fill: impl Fn(&CrewSocket) -> bool,
    ) -> CrewSet {
        let mut set = CrewSet::default();
        for (i, look) in assign(sockets, roster, fill) {
            let socket = &sockets[i];
            match self.place(vfs, cache, socket, i, look) {
                Ok(f) => set.figures.push(f),
                Err(e) => tracing::warn!("crew socket {}: {e}", socket.name),
            }
        }
        set
    }

    /// The state graph of a socket without a driven clip, and every clip it can use.
    fn socket_clips(
        &mut self,
        vfs: &Vfs,
        cache: &mut AssetCache,
        socket: &CrewSocket,
    ) -> (Option<Arc<StateGraph>>, Vec<Arc<BakedClip>>) {
        let graph = match (&socket.clip, &socket.graph) {
            (None, Some(g)) => self.graph(vfs, cache, g),
            _ => None,
        };
        let names: Vec<String> = match (&socket.clip, &graph) {
            (Some((clip, _)), _) => vec![clip.clone()],
            (None, Some(g)) => g.reachable_clips(),
            (None, None) => Vec::new(),
        };
        let clips: Vec<Arc<BakedClip>> = names
            .iter()
            .filter_map(|n| {
                let c = self.clip(vfs, cache, n);
                if c.is_none() {
                    tracing::debug!("crew socket {}: clip {n} not found", socket.name);
                }
                c
            })
            .collect();
        (graph, clips)
    }

    /// One figure on a socket: its graph and every clip the graph can reach
    /// ([`StateGraph::reachable_clips`]), or the socket's driven clip.
    pub fn place(
        &mut self,
        vfs: &Vfs,
        cache: &mut AssetCache,
        socket: &CrewSocket,
        index: usize,
        look: CrewLook,
    ) -> Result<CrewFigure, AssetError> {
        let (graph, clips) = self.socket_clips(vfs, cache, socket);
        let body = self.body_at_post(vfs, cache, &look, &graph, &clips);
        let worn = CrewLook {
            body: body as u32,
            ..look
        };
        let drives = |key: &str| {
            clips.iter().any(|c| {
                c.clip
                    .tracks
                    .iter()
                    .any(|t| socket_key(&t.node).eq_ignore_ascii_case(key))
            })
        };
        let gear = Gear {
            headset: socket.station.headset(),
            binoculars: drives(BINOCULAR_SOCKET),
            hanging_binoculars: drives(HANGING_BINOCULAR_SOCKET),
        };
        let figure = self.figure(vfs, cache, worn, gear)?;
        let clips = bind_clips(&figure, clips);
        let idle = idle_clips(&graph, &clips);
        // Men at stations walk with the walking clip (gun crews turn with their gun), if it
        // was made for the body they wear.
        let mut clips = clips;
        let walk = match socket.clip {
            None => self.walk_clip(vfs, cache),
            Some(_) => None,
        }
        .filter(|c| self.body_of(vfs, cache, &c.clip, body) == body);
        let stride = Stride {
            clip: walk.map(|c| {
                // A body morph only (no node tracks): the head keeps its stored place
                // on the standing body.
                let b = ClipBinding::new(&figure.model, c.clip.clone(), 0, None)
                    .map(|mut b| {
                        b.adjust.fill(Mat4::IDENTITY);
                        b
                    })
                    .unwrap_or_else(|| ClipBinding {
                        clip: c.clip.clone(),
                        root: 0,
                        targets: vec![None; c.clip.tracks.len()],
                        adjust: vec![Mat4::IDENTITY; c.clip.tracks.len()],
                        driver: None,
                    });
                clips.push((c, b));
                clips.len() - 1
            }),
            ..Stride::default()
        };
        let fire = socket
            .clip
            .as_ref()
            .is_some_and(|(c, _)| c.to_ascii_lowercase().ends_with("_fire"));
        let pose = Pose::new(&figure.model);
        let mut runner = GraphRunner::new(index as u64 + 1);
        runner.watch = socket.watch();
        Ok(CrewFigure {
            socket: index,
            node: socket.node,
            station: socket.station,
            look,
            figure,
            clips,
            driver: socket.clip.as_ref().map(|(_, d)| *d),
            fire,
            phase: index as f64 * 1.7,
            graph,
            runner,
            idle,
            playing: None,
            clip_time: 0.0,
            queue: VecDeque::new(),
            clock: None,
            fade: None,
            yaw: 0.0,
            sweep_dir: 0.0,
            face_state: None,
            pose,
            current: None,
            between: None,
            said: Vec::new(),
            walk: Walk::Unset,
            before: None,
            last_walk: Walk::Unset,
            frac: 0.0,
            fade_w: 1.0,
            stride,
        })
    }
}

/// Binds each clip to the figure; no rest correction (see below).
fn bind_clips(
    figure: &FigureModel,
    clips: Vec<Arc<BakedClip>>,
) -> Vec<(Arc<BakedClip>, ClipBinding)> {
    clips
        .into_iter()
        .filter_map(|c| {
            let mut b = ClipBinding::new(&figure.model, c.clip.clone(), 0, None)?;
            // A crew clip's transform tracks store the clip's first pose as their rest
            // values, not the body's stored (T-pose) sockets: no rest correction, or the
            // head would stay where the T-pose has it (`notes/formats/anm.md`).
            b.adjust.fill(Mat4::IDENTITY);
            Some((c, b))
        })
        .collect()
}

/// The clips a figure plays while idle: all without a graph, else the graph's idle clips.
fn idle_clips(
    graph: &Option<Arc<StateGraph>>,
    clips: &[(Arc<BakedClip>, ClipBinding)],
) -> Vec<usize> {
    match graph {
        None => (0..clips.len()).collect(),
        Some(g) => g
            .idle_clips()
            .iter()
            .filter_map(|n| {
                clips
                    .iter()
                    .position(|(c, _)| c.clip.name.eq_ignore_ascii_case(n))
            })
            .collect(),
    }
}

fn texture_ptr(m: &crate::MaterialAsset) -> *const crate::TextureAsset {
    m.base_texture
        .as_ref()
        .map_or(std::ptr::null(), Arc::as_ptr)
}

/// Builds a figure model; also returns per part the file it came from (mesh sharing).
fn build_figure(
    vfs: &Vfs,
    cache: &mut AssetCache,
    parts: &CrewParts,
    look: CrewLook,
    gear: Gear,
) -> Result<(FigureModel, Vec<String>), AssetError> {
    let body_path = parts
        .body(&look)
        .ok_or_else(|| missing("crew body"))?
        .to_string();
    let skin = parts.skin(vfs, &look);
    let mut b = ModelBuilder::new(vfs, cache);
    b.add_file(&body_path, Mat4::IDENTITY)?;
    let mut sources = vec![body_path.clone(); b.model().parts.len()];
    let body_parts = b.model().parts.len();
    let mount = |b: &mut ModelBuilder<'_>, socket: &str, file: &str, sources: &mut Vec<String>| {
        let at = b
            .mount_points()
            .iter()
            .position(|m| socket_key(&m.name).eq_ignore_ascii_case(socket));
        match at {
            Some(at) => {
                if let Err(e) = b.mount_file(file, at) {
                    tracing::warn!("{file}: {e}");
                }
            }
            None => tracing::debug!("{body_path}: no socket {socket} for {file}"),
        }
        let n = b.model().parts.len();
        sources.resize(n, file.to_string());
    };
    let mut head_part = None;
    if let Some(head) = parts.head(&look) {
        let first = b.model().parts.len();
        mount(&mut b, HEAD_SOCKET, head, &mut sources);
        head_part = (b.model().parts.len() > first).then_some(first);
    }
    let headgear = if gear.headset {
        parts.headset.as_deref()
    } else if look.helmet {
        parts.helmets[look.set as usize].as_deref()
    } else {
        None
    };
    if let Some(h) = headgear {
        mount(&mut b, HELMET_SOCKET, h, &mut sources);
    }
    if gear.binoculars {
        mount(&mut b, BINOCULAR_SOCKET, BINOCULAR_FILES[0], &mut sources);
    }
    if gear.hanging_binoculars {
        mount(
            &mut b,
            HANGING_BINOCULAR_SOCKET,
            BINOCULAR_FILES[1],
            &mut sources,
        );
    }
    let mut model = b.finish();
    // Crew materials name their bump maps as `selfillu` maps (`_B` files): no light maps.
    // Untextured materials take the look's skin (the body) or the `_D` texture next to
    // their file (the side cap).
    let mut fixed = vec![false; model.materials.len()];
    let mut normal_maps = vec![None; model.materials.len()];
    for (i, part) in model.parts.iter().enumerate() {
        for s in &part.mesh.submeshes {
            let Some(m) = model.materials.get_mut(s.material) else {
                continue;
            };
            if std::mem::replace(&mut fixed[s.material], true) {
                continue;
            }
            let stored = m
                .light_map
                .take()
                .filter(|t| t.name.to_ascii_lowercase().ends_with("_b.tga"));
            // The body skins in a set share one relief map (even when its
            // number and set prefix differ). Keep patches and props separate.
            let folder = if i < body_parts && !m.name.to_ascii_lowercase().contains("rank") {
                if m.name.eq_ignore_ascii_case("gat") {
                    parts.head(&look)
                } else {
                    skin.as_deref()
                }
            } else if Some(i) == head_part || headgear == Some(sources[i].as_str()) {
                Some(sources[i].as_str())
            } else {
                None
            };
            if let Some(dir) = folder.and_then(|path| path.rsplit_once('/').map(|x| x.0)) {
                normal_maps[s.material] = vfs
                    .files_in(dir)
                    .into_iter()
                    .find(|e| {
                        e.path.matches('/').count() == dir.matches('/').count() + 1
                            && e.path.to_ascii_lowercase().ends_with("_b.tga")
                    })
                    .and_then(|e| {
                        cache
                            .textures
                            .resolve(vfs, file_name(&e.path), &e.path, None)
                    })
                    .or(stored);
            }
            if m.base_texture.is_some() {
                // A mesh without the map's UVs got a variant tinted by the map's mean level
                // (`ModelBuilder`); for a bump map that tint is meaningless.
                m.base_color = glam::Vec4::ONE;
                continue;
            }
            let file = if i < body_parts {
                body_texture(vfs, &m.name, &body_path, &skin, parts.head(&look))
            } else {
                // Only the crew folders keep one part per folder (`data/Library` does not).
                sources
                    .get(i)
                    .filter(|src| {
                        src.to_ascii_lowercase()
                            .starts_with(&CREW_DIR.to_ascii_lowercase())
                    })
                    .and_then(|src| folder_diffuse(vfs, src))
            };
            if let Some(file) = file {
                let name = file_name(&file).to_string();
                m.base_texture = cache.textures.resolve(vfs, &name, &file, None);
                if m.base_texture.is_some() {
                    m.base_color = glam::Vec4::ONE;
                }
            }
        }
    }
    let body = (body_parts > 0).then_some(0);
    let base = model
        .nodes
        .first()
        .filter(|n| n.parent.is_none())
        .map_or(Mat4::IDENTITY, |n| n.local.inverse());
    Ok((
        FigureModel {
            model,
            normal_maps,
            body,
            head: head_part,
            face: None,
            eyes: Vec::new(),
            base,
        },
        sources,
    ))
}

/// The texture of a body material: the rank patches take the rank atlas next to the body
/// (`Rank_Deco_ND.tga`), the neck (`Gat`) the head's skin, the rest the look's uniform skin.
/// *Our reading*: the material names, and the uniform skin putting hands where the neck's
/// UVs fall (`notes/content/presentation/interior-and-crew.md`, "Crew figures").
fn body_texture(
    vfs: &Vfs,
    material: &str,
    body: &str,
    skin: &Option<String>,
    head: Option<&str>,
) -> Option<String> {
    let name = material.to_ascii_lowercase();
    if name.contains("rank") {
        let dir = body.rsplit_once('/')?.0;
        return vfs
            .files_in(dir)
            .into_iter()
            .find(|e| file_name(&e.path).eq_ignore_ascii_case("Rank_Deco_ND.tga"))
            .map(|e| e.path.clone())
            .or_else(|| skin.clone());
    }
    if name == "gat" {
        return head
            .and_then(|h| folder_diffuse(vfs, h))
            .or_else(|| skin.clone());
    }
    skin.clone()
}

/// The first `_D.tga` in the folder of `file`.
fn folder_diffuse(vfs: &Vfs, file: &str) -> Option<String> {
    let dir = file.rsplit_once('/')?.0;
    vfs.files_in(dir)
        .into_iter()
        .filter(|e| e.path.matches('/').count() == file.matches('/').count())
        .find(|e| e.path.to_ascii_lowercase().ends_with("_d.tga"))
        .map(|e| e.path.clone())
}

fn missing(what: &str) -> AssetError {
    AssetError::Vfs(opensh_vfs::VfsError::NotFound(what.to_string()))
}

/// Rest transform of the crew sockets of `model` (model space).
pub fn socket_transforms(model: &Model) -> Vec<Mat4> {
    let pose = Pose::new(model);
    model
        .crew_sockets
        .iter()
        .map(|s| pose.world().get(s.node).copied().unwrap_or(Mat4::IDENTITY))
        .collect()
}
