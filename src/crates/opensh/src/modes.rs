//! The game modes around the patrol that need the game: the Naval Academy's exam scoring
//! when an exam mission ends ([`record_exam`]) and the museum's 3D view ([`MuseumView`],
//! drawn under the museum page). The screens themselves are in `opensh_ui::screens`
//! (`academy`, `museum`); `documentation/game/front-end.md`, "Naval academy", "Museum".

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use glam::{DVec2, DVec3, Quat, Vec3};
use opensh_app::scene::{UnitScene, load_unit_scene};
use opensh_app::worker::{Done, LoadWorker};
use opensh_assets::model::AssetCache;
use opensh_assets::unit::UnitOptions;
use opensh_render::camera::{DEFAULT_FOV_Y, Orbit};
use opensh_render::{
    Background, Camera, DrawInstance, FrameDesc, Lighting, Renderer, SceneDesc, UploadedScene,
};
use opensh_sim::mission::debrief::Debriefing;
use opensh_sim::mission::script::{EndReason, MissionStatus};
use opensh_sim::state::UnitKind;
use opensh_ui::screens::academy::{AcademyRules, ExamOutcome, ExamResult, KillKind};
use opensh_ui::screens::museum::{self, Category};
use opensh_ui::settings::Settings;
use opensh_ui::tree::Rect;
use opensh_vfs::Vfs;

use crate::museum_world::{MuseumWorld, SceneStart};

/// What the game keeps for the modes between frames (owned by the window).
#[derive(Debug, Default)]
pub struct Modes {
    /// The academy course whose exam is running (menu order).
    pub exam: Option<usize>,
    /// The lesson the game being loaded offers with the teaching overlays on (an academy
    /// course, a new career's first patrol; `documentation/game/teaching.md`).
    pub lessons: Option<opensh_hud::teach::LessonSet>,
    /// The museum's 3D view, once shown.
    pub museum: Option<MuseumView>,
    /// The museum's scene loading ahead of the museum page ([`Modes::preload_museum`]).
    museum_preload: Option<ScenePreload>,
    /// The keys (as `Input::Chord` names them) bound to the data's `Museum_camera`.
    pub museum_keys: Vec<String>,
}

/// The museum mission's scene loading on a thread of its own ([`SceneStart`]; its units'
/// models build on worker threads it starts). Dropped, it cancels: the load stops after
/// its current step and the model builders not yet started build nothing.
pub struct ScenePreload {
    scene: Receiver<anyhow::Result<SceneStart>>,
    cancel: Arc<AtomicBool>,
    started: Instant,
}

impl std::fmt::Debug for ScenePreload {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ScenePreload")
            .field("started", &self.started)
            .finish_non_exhaustive()
    }
}

impl ScenePreload {
    /// Starts loading the museum's scene on the data roots of `vfs` (the thread opens its
    /// own file system); `None` (logged) if the thread cannot start.
    pub fn spawn(vfs: &Vfs) -> Option<Self> {
        let roots = vfs.roots().to_vec();
        let (out, scene) = std::sync::mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&cancel);
        let spawned = std::thread::Builder::new()
            .name("museum-scene".into())
            .spawn(move || {
                let start = Vfs::shared(roots)
                    .map_err(|e| anyhow::anyhow!("opening the data: {e}"))
                    .and_then(|vfs| SceneStart::load(&vfs, &flag));
                let _ = out.send(start);
            });
        match spawned {
            Ok(_) => Some(ScenePreload {
                scene,
                cancel,
                started: Instant::now(),
            }),
            Err(e) => {
                tracing::warn!("museum: scene thread: {e}");
                None
            }
        }
    }

    /// The loaded scene, waiting up to `wait` for it (`None`: not yet, or it failed:
    /// logged).
    pub fn take(&self, wait: Option<Duration>) -> Option<SceneStart> {
        let start = match wait {
            Some(w) => self.scene.recv_timeout(w).ok()?,
            None => self.scene.try_recv().ok()?,
        };
        match start {
            Ok(s) => Some(s),
            Err(e) => {
                tracing::warn!("museum: scene: {e:#}");
                None
            }
        }
    }
}

impl Drop for ScenePreload {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

/// An exam's outcome from the mission's debriefing: the completed objectives' renown, the
/// player's kills with their class renown and kind, and whether the boat was lost.
pub fn exam_outcome(d: &Debriefing) -> ExamOutcome {
    let kind = |k: UnitKind| match k {
        UnitKind::Ship | UnitKind::Submarine => KillKind::Ship,
        UnitKind::Aircraft => KillKind::Aircraft,
        UnitKind::Torpedo => KillKind::Other,
    };
    ExamOutcome {
        objective_renown: d.renown,
        kills: d
            .kills
            .iter()
            .zip(d.kill_awards.iter().chain(std::iter::repeat(&0.0)))
            .map(|(k, &award)| (award, kind(k.kind)))
            .collect(),
        boat_lost: d.status == MissionStatus::BoatLost || d.end == Some(EndReason::BoatLost),
    }
}

/// Scores the exam of `course` that ended with `d` by the data's rules and keeps it on the
/// current profile's certificate when it is the course's best; returns the result.
pub fn record_exam(
    vfs: &Vfs,
    settings: &mut Settings,
    course: usize,
    d: &Debriefing,
) -> ExamResult {
    let rules = AcademyRules::load(vfs);
    let result = rules.result(course, &exam_outcome(d));
    let profile = settings.profile.name.clone();
    let best = settings.academy.record(&profile, course, result);
    tracing::info!(
        course,
        score = result.score,
        grade = ?result.grade,
        best,
        "academy: exam scored"
    );
    result
}

/// Turntable speed of the museum model when not dragged, radians per second (*ours*).
const TURN_SPEED: f32 = 0.15;
/// Radians per pixel of a drag.
const DRAG_SPEED: f32 = 0.008;
/// Seconds after a drag before the turntable resumes.
const IDLE_RESUME_S: f32 = 3.0;
/// Height of an aircraft's still model over the sea in the scene (shown while the unit under
/// way has no model yet), metres above its own size (*ours*).
const AIR_CLEARANCE_M: f64 = 20.0;
/// Frames a headless still of the museum runs before the one it keeps, and their step in
/// seconds (a steady 60 frames per second; *ours*).
const STILL_FRAMES: u32 = 60;
const STILL_STEP_S: f32 = 1.0 / 60.0;

/// A model request to the loader thread: the model path and equipment date.
type ModelRequest = (String, u32);
/// The loader's answer: the request and its scene (or why it failed).
type ModelReply = (ModelRequest, anyhow::Result<SceneDesc>);

/// The emblem the museum's boats carry on their towers: the first flotilla's badge
/// (`Flotilla.cfg` `Emblem0`; *ours*, `documentation/open-values.md`: the museum has no
/// career), else the first personal emblem.
fn museum_emblem(vfs: &Vfs) -> Option<String> {
    let all = opensh_campaign::emblems::load(vfs);
    all.iter()
        .find(|e| e.flotilla == Some(0))
        .or_else(|| all.first())
        .map(|e| e.path.clone())
}

/// Loads the museum's scene ([`SceneStart`]: a mod pack's unit catalogue takes seconds)
/// on a thread of its own ([`ScenePreload`], usually started with the main menu) and the
/// models (a large one about a second) on a [`LoadWorker`]; the newest model request
/// wins, older ones not started yet are skipped.
struct ModelLoader {
    models: LoadWorker<ModelRequest>,
    replies: Receiver<ModelReply>,
    /// The scene (`None`: its thread could not start).
    scene: Option<ScenePreload>,
}

impl ModelLoader {
    /// Starts the threads on the data roots of `vfs` (each opens its own file system); the
    /// scene's is `preload` if given (the first model does not wait for it).
    fn spawn(vfs: &Vfs, preload: Option<ScenePreload>) -> Option<Self> {
        let roots = vfs.roots().to_vec();
        let (outbox, replies) = std::sync::mpsc::channel();
        let scene = preload.or_else(|| ScenePreload::spawn(vfs));
        // The file system and cache open on the thread, at the first request.
        let mut state: Option<(Vfs, AssetCache)> = None;
        let models = LoadWorker::spawn(
            "museum-models",
            move |request: &ModelRequest| {
                if state.is_none() {
                    let vfs = Vfs::shared(roots.clone())
                        .map_err(|e| anyhow::anyhow!("opening the data: {e}"))?;
                    state = Some((vfs, AssetCache::new()));
                }
                let (vfs, cache) = state.as_mut().expect("opened above");
                let options = UnitOptions {
                    date: Some(request.1),
                    emblem: museum_emblem(vfs),
                    ..UnitOptions::default()
                };
                load_unit_scene(vfs, cache, &request.0, &options)
                    .map(|UnitScene { scene, .. }| scene)
            },
            move |done: Done<SceneDesc, ModelRequest>| {
                let _ = outbox.send((done.key, done.result));
            },
        );
        match models {
            Ok(models) => Some(ModelLoader {
                models,
                replies,
                scene,
            }),
            Err(e) => {
                tracing::warn!("museum: model thread: {e:#}");
                None
            }
        }
    }
}

/// The museum's 3D view: the chosen unit's model (equipment of the chosen year) in the
/// museum mission's live scene ([`MuseumWorld`]: its sea, sky and moving units), on an
/// orbit camera that turns slowly, dragged with the mouse and zoomed with the wheel,
/// framed in the page's open area.
pub struct MuseumView {
    shown: museum::MuseumView,
    /// When the page opened (the scene's wait is logged from it).
    opened: Instant,
    /// The model drawn and what it shows (it stays until the next one arrives).
    scene: Option<(museum::MuseumView, UploadedScene)>,
    /// The model asked of the loader and when.
    pending: Option<(museum::MuseumView, Instant)>,
    loader: Option<ModelLoader>,
    /// The museum mission's scene (`None`: loading, or it failed; a plain background).
    world: Option<MuseumWorld>,
    orbit: Orbit,
    /// The framed three-quarter view the model came in with (`Museum_camera` returns to it).
    home: Orbit,
    /// Orbit distance that frames the model (zoom limits).
    home_distance: f32,
    radius: f32,
    aspect: f32,
    drag: Option<(f32, f32)>,
    idle: f32,
    instances: Vec<DrawInstance>,
}

impl std::fmt::Debug for MuseumView {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MuseumView")
            .field("shown", &self.shown)
            .field("loaded", &self.scene.is_some())
            .field("world", &self.world)
            .field("orbit", &self.orbit)
            .finish_non_exhaustive()
    }
}

impl MuseumView {
    fn new(shown: museum::MuseumView, vfs: &Vfs, preload: Option<ScenePreload>) -> Self {
        MuseumView {
            shown,
            opened: Instant::now(),
            scene: None,
            pending: None,
            loader: ModelLoader::spawn(vfs, preload),
            world: None,
            orbit: Orbit::frame(opensh_render::Aabb::EMPTY, 0.0, 0.0, DEFAULT_FOV_Y, 1.0),
            home: Orbit::frame(opensh_render::Aabb::EMPTY, 0.0, 0.0, DEFAULT_FOV_Y, 1.0),
            home_distance: 1.0,
            radius: 1.0,
            aspect: 1.0,
            drag: None,
            idle: IDLE_RESUME_S,
            instances: Vec::new(),
        }
    }

    /// Asks for the model of `shown` (the loader thread; else at once).
    fn request(&mut self, renderer: &mut Renderer, vfs: &Vfs) {
        if self.pending.as_ref().is_some_and(|(p, _)| *p == self.shown)
            || self.scene.as_ref().is_some_and(|(s, _)| *s == self.shown)
        {
            return;
        }
        let request = (self.shown.model.clone(), self.shown.date);
        if let Some(l) = &mut self.loader {
            l.models.request(request);
            self.pending = Some((self.shown.clone(), Instant::now()));
            return;
        }
        // No loader thread: blocking.
        let options = UnitOptions {
            date: Some(request.1),
            emblem: museum_emblem(vfs),
            ..UnitOptions::default()
        };
        let scene = load_unit_scene(vfs, &mut AssetCache::new(), &request.0, &options)
            .map(|UnitScene { scene, .. }| scene);
        self.pending = Some((self.shown.clone(), Instant::now()));
        self.arrived(renderer, (request, scene));
    }

    /// Takes the loader's finished scene and models (`wait`: blocks up to that long for
    /// each of the scene and the model asked for).
    fn poll(&mut self, renderer: &mut Renderer, wait: Option<Duration>) {
        let Some(loader) = &self.loader else {
            return;
        };
        if self.world.is_none()
            && let Some(start) = loader.scene.as_ref().and_then(|p| p.take(wait))
        {
            match MuseumWorld::new(renderer, start) {
                Ok(w) => {
                    tracing::info!(
                        "museum: scene shown {:.2?} after the page opened",
                        self.opened.elapsed()
                    );
                    self.world = Some(w);
                }
                Err(e) => tracing::warn!("museum: scene: {e:#}"),
            }
        }
        let mut replies: Vec<ModelReply> = loader.replies.try_iter().collect();
        if replies.is_empty()
            && self.pending.is_some()
            && let Some(wait) = wait
            && let Ok(r) = loader.replies.recv_timeout(wait)
        {
            replies.push(r);
        }
        for reply in replies {
            self.arrived(renderer, reply);
        }
    }

    /// Uploads a loaded model if it is the one asked for last and frames it.
    fn arrived(&mut self, renderer: &mut Renderer, ((model, date), scene): ModelReply) {
        let Some((shown, asked)) = self
            .pending
            .take_if(|(p, _)| p.model == model && p.date == date)
        else {
            return;
        };
        match scene.and_then(|s| Ok(renderer.upload_scene(&s)?)) {
            Ok(scene) => {
                if let Some((_, old)) = self.scene.take() {
                    renderer.release_scene(old);
                }
                // Three-quarter view from the bow, a little above (observed views vary).
                let pitch = if shown.category == Category::Aircraft {
                    0.35
                } else {
                    0.2
                };
                self.orbit = Orbit::frame(scene.bounds, 0.8, pitch, DEFAULT_FOV_Y, self.aspect);
                self.home = self.orbit;
                self.home_distance = self.orbit.distance;
                self.radius = scene.bounds.radius();
                tracing::info!(
                    model = shown.model,
                    date = shown.date,
                    "museum: model shown in {:.2?}",
                    asked.elapsed()
                );
                self.scene = Some((shown, scene));
            }
            Err(e) => tracing::warn!(model = shown.model, "museum: {e:#}"),
        }
    }

    /// The data's `Museum_camera`: the camera back to the framed view of the model with the
    /// turntable turning again (*ours*: the data names the command only).
    pub fn reset_camera(&mut self) {
        self.orbit = self.home;
        self.drag = None;
        self.idle = IDLE_RESUME_S;
    }

    /// A key press: true (and the camera reset) if `keys` (the keys of `Museum_camera`)
    /// has the chord.
    pub fn camera_key(&mut self, input: &opensh_ui::screens::Input, keys: &[String]) -> bool {
        use opensh_ui::screens::Input;
        match input {
            Input::Chord(name) if keys.contains(name) => {
                self.reset_camera();
                true
            }
            _ => false,
        }
    }

    /// Mouse input over the view `rect` (screen pixels): a press inside starts a drag, a
    /// move drags, the wheel zooms. True if the input was used.
    pub fn input(&mut self, input: &opensh_ui::screens::Input, rect: Rect) -> bool {
        use opensh_ui::screens::Input;
        let inside = |x: f32, y: f32| {
            x >= rect.x && y >= rect.y && x <= rect.x + rect.w && y <= rect.y + rect.h
        };
        match *input {
            Input::PointerDown { x, y } if inside(x, y) => {
                self.drag = Some((x, y));
                self.idle = 0.0;
                true
            }
            Input::PointerMoved { x, y } => match self.drag {
                Some((px, py)) => {
                    self.orbit.drag(x - px, y - py, DRAG_SPEED);
                    self.drag = Some((x, y));
                    self.idle = 0.0;
                    true
                }
                None => false,
            },
            Input::PointerUp { .. } => self.drag.take().is_some(),
            Input::Wheel { x, y, lines } if inside(x, y) => {
                let d = (self.orbit.distance * 1.1f32.powi(lines))
                    .clamp(self.home_distance * 0.3, self.home_distance * 3.0);
                self.orbit.distance = d;
                self.idle = 0.0;
                true
            }
            _ => false,
        }
    }

    /// The frame for a `width`×`height` output with the view in `rect`: the scene run by
    /// `dt` seconds, the model turned by as much turntable, the camera aimed so the model
    /// sits in the middle of `rect` and fills it as the orbit frames it.
    pub fn frame(
        &mut self,
        renderer: &mut Renderer,
        vfs: &Vfs,
        rect: Rect,
        (width, height): (u32, u32),
        dt: f32,
    ) -> FrameDesc<'_> {
        if self.drag.is_none() {
            self.idle += dt;
            if self.idle >= IDLE_RESUME_S {
                self.orbit.rotate(TURN_SPEED * dt, 0.0);
            }
        }
        let mut camera = view_camera(&self.orbit, self.radius, rect, (width, height));
        clear_game_views(renderer);
        self.instances.clear();
        let shown = self.scene.as_ref().map(|(s, _)| s.category);
        // The page's own model is drawn (no scene, or the shown unit not drawn yet).
        let mut standing = true;
        let lighting = match self.world.as_mut() {
            Some(world) => {
                world.advance(f64::from(dt));
                if let Some((view, _)) = &self.scene {
                    world.show(vfs, view);
                }
                // A ship or aircraft is the scene's own unit under way, the camera follows
                // it; until its model has arrived, and for a boat, the page's model stays
                // at the scene's origin, a ship or boat riding the waves, an aircraft over
                // them.
                let origin = world.shown_origin();
                standing = origin.is_none();
                let origin = origin.unwrap_or_else(|| {
                    let y = match shown {
                        Some(Category::Aircraft) => f64::from(self.radius) + AIR_CLEARANCE_M,
                        _ => world.water_height(DVec2::ZERO),
                    };
                    DVec3::new(0.0, y, 0.0)
                });
                camera.far = crate::view::FAR;
                let frame = MuseumWorld::frame(camera, origin);
                // The camera follows the unit: the motion vectors take the moving origin
                // as a move of everything drawn (`documentation/rendering/temporal.md`).
                renderer.set_view_origin(origin);
                world.draw(renderer, vfs, &frame, &mut self.instances)
            }
            None => Lighting {
                background: Background::Color(Vec3::new(0.38, 0.45, 0.52)),
                ..Lighting::default()
            },
        };
        if standing && let Some((_, s)) = &self.scene {
            self.instances.extend_from_slice(&s.instances);
        }
        FrameDesc {
            camera,
            lighting,
            instances: &self.instances,
            delta_time: Some(dt),
        }
    }

    /// Frees the model's and the scene's GPU resources.
    pub fn release(mut self, renderer: &mut Renderer) {
        if let Some((_, s)) = self.scene.take() {
            renderer.release_scene(s);
        }
        if let Some(w) = self.world.take() {
            w.release(renderer);
        }
    }
}

/// The camera of the museum's view drawn into `rect` of a `width`×`height` output (the
/// 3D image covers the whole output, the page lies over it with the area open): the
/// orbit's view of the model centred in `rect` and spanning about its height (a symmetric
/// frustum turned towards the area, not shifted: the orbit's top ray lands up to a seventh
/// of the area above its edge), its pixels the output's own (no scaling).
pub(crate) fn view_camera(
    orbit: &Orbit,
    radius: f32,
    rect: Rect,
    (width, height): (u32, u32),
) -> Camera {
    let (w, h) = (width.max(1) as f32, height.max(1) as f32);
    let rect_h = rect.h.clamp(1.0, h);
    // The whole screen's field of view so that the view area spans the orbit's.
    let tan_view = (orbit.fov_y * 0.5).tan();
    let tan_full = tan_view * h / rect_h;
    let fov_full = 2.0 * tan_full.atan();
    // Where the area's centre is in normalised device coordinates.
    let ndc_x = 2.0 * (rect.x + rect.w * 0.5) / w - 1.0;
    let ndc_y = 1.0 - 2.0 * (rect.y + rect.h * 0.5) / h;
    let tan_x = tan_full * w / h;
    let mut camera = orbit.camera(radius);
    let base = Camera::look_at(orbit.eye(), orbit.target, fov_full, camera.near, camera.far);
    camera.rotation = base.rotation
        * Quat::from_rotation_y((ndc_x * tan_x).atan())
        * Quat::from_rotation_x(-(ndc_y * tan_full).atan());
    camera.fov_y = fov_full;
    camera
}

/// Clears what a game's view leaves on the renderer and the museum has none of: the
/// periscope blur, underwater visibility aid, hidden world, event camera inset, the
/// interior, the launches and the storm's lightning and lens drops. A game paused under
/// the menu sets its own again with its next frame; one that ended left them as they were.
fn clear_game_views(renderer: &mut Renderer) {
    renderer.set_scene_blur(0.0);
    renderer.set_underwater_visibility(false);
    renderer.set_world_hidden(false);
    if let Err(e) = renderer.set_secondary_view(None) {
        tracing::warn!("museum: event camera: {e}");
    }
    renderer.set_interior(None);
    renderer.set_launches(None);
    renderer.set_lightning(None);
    renderer.set_lens_droplets(None);
}

impl Modes {
    /// The museum's view for `shown`, what the museum screen shows now
    /// (`opensh_ui::screens::FrontEndData::museum_view`; `None`: nothing to draw):
    /// the scene loaded at the first frame, the model asked for when the choice changed
    /// (`wait`: blocks up to that long for it, headless stills); `aspect` of the view area
    /// frames it.
    pub fn museum_view(
        &mut self,
        renderer: &mut Renderer,
        vfs: &Vfs,
        shown: Option<museum::MuseumView>,
        aspect: f32,
        wait: Option<Duration>,
    ) -> Option<&mut MuseumView> {
        let Some(shown) = shown else {
            if let Some(v) = self.museum.take() {
                v.release(renderer);
            }
            return None;
        };
        let preload = &mut self.museum_preload;
        let v = self
            .museum
            .get_or_insert_with(|| MuseumView::new(shown.clone(), vfs, preload.take()));
        v.shown = shown;
        v.aspect = aspect;
        v.request(renderer, vfs);
        v.poll(renderer, wait);
        Some(v)
    }

    /// The front end as an image (headless `shot:` steps): the menus over a black frame,
    /// or on the museum page over the museum's scene and model.
    pub fn front_image(
        &mut self,
        renderer: &mut Renderer,
        gpu: &mut opensh_ui::gpu::GpuUi,
        front: &mut crate::menu::FrontEnd,
        (w, h): (u32, u32),
    ) -> anyhow::Result<opensh_render::RgbaImage> {
        let mut list = front.draw(w, h);
        let rect = (front.stack.current() == "museum" && front.loading.is_none())
            .then(|| front.stack.item_rect(museum::view_item(), &front.ui))
            .flatten();
        let Some(rect) = rect else {
            self.close_museum(renderer);
            return Ok(opensh_ui::gpu::render_image(
                renderer,
                gpu,
                &list,
                &front.ui.textures,
                (w, h),
                [0, 0, 0],
            )?);
        };
        museum::cut_hole(&mut list, rect);
        gpu.set_over(renderer, &list, &front.ui.textures, w, h, None)?;
        let aspect = rect.w / rect.h.max(1.0);
        let vfs = &front.ui.vfs;
        let shown = front.stack.data.museum_view.clone();
        let image =
            match self.museum_view(renderer, vfs, shown, aspect, Some(Duration::from_secs(30))) {
                Some(v) => {
                    // A still as the live page shows it: the scene, the turntable and the
                    // temporal history run for a while at a steady frame rate (the
                    // exposure settles meanwhile).
                    for _ in 0..STILL_FRAMES {
                        let frame = v.frame(renderer, vfs, rect, (w, h), STILL_STEP_S);
                        renderer.render_image(&frame, w, h)?;
                    }
                    let frame = v.frame(renderer, vfs, rect, (w, h), STILL_STEP_S);
                    renderer.render_image(&frame, w, h)?
                }
                None => renderer.render_image(&opensh_render::ui2d::blank_frame(), w, h)?,
            };
        Ok(image)
    }

    /// Ends the museum view (the museum left): frees the model and the scene.
    pub fn close_museum(&mut self, renderer: &mut Renderer) {
        if let Some(v) = self.museum.take() {
            v.release(renderer);
        }
    }

    /// Starts loading the museum's scene in the background (the main menu shown, no game
    /// running), so the museum page opens on it at once; nothing if it is loading or
    /// shown already.
    pub fn preload_museum(&mut self, vfs: &Vfs) {
        if self.museum.is_none() && self.museum_preload.is_none() {
            self.museum_preload = ScenePreload::spawn(vfs);
        }
    }

    /// Stops the background load of the museum's scene (a mission starts loading): its
    /// thread stops after its current step, the model builders not started do nothing.
    pub fn cancel_museum_preload(&mut self) {
        self.museum_preload = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use opensh_sim::mission::debrief::SideTotals;
    use opensh_sim::mission::script::{CrewCount, KillRecord};
    use opensh_sim::state::{ShipCategory, Side, UnitId, UnitKind};
    use opensh_sim::time::Tick;
    use opensh_ui::screens::academy::Grade;

    #[test]
    fn the_museum_camera_key_returns_to_the_framed_view() {
        use opensh_ui::screens::Input;
        let vfs = Vfs::new(Vec::<std::path::PathBuf>::new()).expect("empty vfs");
        let shown = museum::MuseumView {
            model: "x".into(),
            date: 19400101,
            category: Category::Aircraft,
            class: "x".into(),
            nation: "x".into(),
        };
        let mut view = MuseumView::new(shown, &vfs, None);
        let home = Orbit::frame(
            opensh_render::Aabb {
                min: glam::Vec3::splat(-5.0),
                max: glam::Vec3::splat(5.0),
            },
            0.8,
            0.2,
            DEFAULT_FOV_Y,
            1.5,
        );
        view.home = home;
        view.orbit = home;
        view.orbit.drag(40.0, -25.0, DRAG_SPEED);
        view.orbit.distance *= 2.0;
        view.drag = Some((1.0, 1.0));
        view.idle = 0.0;
        let keys = vec!["F9".to_string()];
        // Another key, or a key of no command, leaves the camera.
        assert!(!view.camera_key(&Input::Chord("F8".into()), &keys));
        assert!(!view.camera_key(&Input::Chord("F9".into()), &[]));
        assert_ne!(view.orbit, home);
        assert!(view.camera_key(&Input::Chord("F9".into()), &keys));
        assert_eq!(view.orbit, home);
        assert!(view.drag.is_none());
        assert!(view.idle >= IDLE_RESUME_S, "the turntable runs again");
    }

    fn debriefing(renown: f64, kills: &[(f64, Side)], status: MissionStatus) -> Debriefing {
        Debriefing {
            title: "Course".into(),
            status,
            end: None,
            elapsed: 60.0,
            objectives: Vec::new(),
            kills: kills
                .iter()
                .enumerate()
                .map(|(i, &(_, side))| KillRecord {
                    unit: UnitId(i as u32),
                    name: format!("Ship {i}"),
                    class: "Freighter".into(),
                    kind: UnitKind::Ship,
                    category: ShipCategory::Merchant,
                    side,
                    tonnage: 3000.0,
                    tick: Tick(0),
                    by_player: true,
                })
                .collect(),
            kill_awards: kills.iter().map(|k| k.0).collect(),
            tonnage_sunk: SideTotals::default(),
            units_lost: SideTotals::default(),
            crew_start: CrewCount::default(),
            crew_end: CrewCount::default(),
            renown,
        }
    }

    #[test]
    fn exam_outcome_from_debriefing() {
        let d = debriefing(
            300.0,
            &[(190.0, Side::Allies), (20.0, Side::Axis)],
            MissionStatus::Accomplished,
        );
        let o = exam_outcome(&d);
        assert_eq!(o.objective_renown, 300.0);
        assert_eq!(
            o.kills,
            vec![(190.0, KillKind::Ship), (20.0, KillKind::Ship)]
        );
        assert!(!o.boat_lost);
        // Stock rules, no side factor: 300 + 190 + 20 = 510: convoy course level 0 (200),
        // below level 1 (550), a pass.
        let r = AcademyRules::default().result(4, &o);
        assert_eq!(r.score, 510.0);
        assert_eq!(r.grade, Grade::Satisfactory);
        let lost = exam_outcome(&debriefing(500.0, &[], MissionStatus::BoatLost));
        assert!(lost.boat_lost);
    }

    #[test]
    fn record_exam_keeps_the_best() {
        let vfs = Vfs::new(Vec::<std::path::PathBuf>::new()).unwrap();
        let mut s = Settings::default();
        s.profile.name = "Cadet".into();
        let first = record_exam(
            &vfs,
            &mut s,
            0,
            &debriefing(350.0, &[], MissionStatus::InProgress),
        );
        assert_eq!(first.grade, Grade::Excellent);
        let worse = record_exam(
            &vfs,
            &mut s,
            0,
            &debriefing(99.0, &[], MissionStatus::InProgress),
        );
        assert_eq!(worse.grade, Grade::NotSatisfactory);
        assert_eq!(s.academy.of("Cadet").0[0], Some(first));
        assert!(!s.academy.of("Cadet").graduated());
    }

    /// The museum's view is drawn at the output's own pixels into its on-screen area: the
    /// orbit's target lands on the area's centre and the orbit's field of view spans the
    /// area's height in pixels, at 16:9, 21:9 and a very wide screen.
    #[test]
    fn the_museum_view_fills_its_area_in_screen_pixels() {
        let bounds = opensh_render::Aabb {
            min: glam::Vec3::new(-8.0, -4.0, -70.0),
            max: glam::Vec3::new(8.0, 20.0, 70.0),
        };
        for ((w, h), rect) in [
            (
                (1920, 1080),
                Rect {
                    x: 257.0,
                    y: 12.0,
                    w: 1406.0,
                    h: 645.0,
                },
            ),
            (
                (2560, 1080),
                Rect {
                    x: 577.0,
                    y: 12.0,
                    w: 1406.0,
                    h: 645.0,
                },
            ),
            (
                (2000, 700),
                Rect {
                    x: 392.0,
                    y: 8.0,
                    w: 1216.0,
                    h: 417.0,
                },
            ),
        ] {
            let orbit = Orbit::frame(bounds, 0.8, 0.2, DEFAULT_FOV_Y, rect.w / rect.h);
            let camera = view_camera(&orbit, bounds.radius(), rect, (w, h));
            let vp = camera.view_projection(w as f32 / h as f32);
            let pixel = |p: Vec3| {
                let c = vp * p.extend(1.0);
                let ndc = c.truncate() / c.w;
                (
                    (ndc.x * 0.5 + 0.5) * w as f32,
                    (0.5 - ndc.y * 0.5) * h as f32,
                )
            };
            let (cx, cy) = pixel(orbit.target);
            assert!(
                (cx - (rect.x + rect.w * 0.5)).abs() < 1.0
                    && (cy - (rect.y + rect.h * 0.5)).abs() < 1.0,
                "{w}x{h}: target at ({cx}, {cy}) for {rect:?}"
            );
            // The orbit's own field of view spans the area's height on the screen's own
            // pixels: its top and bottom rays meet the area's edges, within the shift the
            // camera's turn towards an off-centre area gives (a symmetric frustum turned,
            // not shifted: under a seventh of the area's height for these layouts).
            let own = orbit.camera(bounds.radius());
            let eye = orbit.eye();
            let tan = (orbit.fov_y * 0.5).tan();
            let (_, top) = pixel(eye + own.rotation * Vec3::new(0.0, tan, -1.0) * orbit.distance);
            let (_, bottom) =
                pixel(eye + own.rotation * Vec3::new(0.0, -tan, -1.0) * orbit.distance);
            assert!(
                (top - rect.y).abs() < rect.h / 7.0
                    && (bottom - (rect.y + rect.h)).abs() < rect.h / 7.0
                    && ((bottom - top) / rect.h - 1.0).abs() < 0.15,
                "{w}x{h}: the orbit's view spans {top}..{bottom}, the area {rect:?}"
            );
        }
    }
}
