//! The boat's interior rooms in the game (`documentation/game/interiors.md`, "Interiors";
//! renderer side `documentation/rendering/interiors.md`, "Interiors"; data
//! `notes/formats/interior.md`): which room and eye point a station shows, the boat's rooms
//! loaded and uploaded behind the loading screen and kept, mouse look inside the eye's limits, and the gauges from the
//! player's boat.
//!
//! - F2: the command room from camera 3 (forward past the periscope column), F9: the radio
//!   room from camera 8, Shift+F2: the command room's free camera (the keyboard file's
//!   `Command_room_free_camera`, library camera 0), starting on camera 4's dummy and looking
//!   along it as the library's free camera does (forward along the boat, the periscope
//!   column at the left: as the original's Shift+F2 first shows it; observed in the
//!   original, `notes/formats/interior.md`, "Cameras"), else on the conning tower's first
//!   eye. The free camera flies through the room with the data's
//!   free-camera movement keys at the library free camera's speeds ([`Interiors::fly`]),
//!   kept inside the room by its triangles ([`RoomCollider`]).
//! - The gauges ([`gauges`]) follow the snapshot: depth, speed, shaft revolutions, rudder,
//!   course, telegraphs (the answering needle), battery, water under the keel, the clock.
//!   The simulation has no fuel, air or CO₂ yet: full tanks and air, no CO₂.
//! - Night lighting (the room's night colour, red in stock) when the sun is below the
//!   game's night elevation.
//! - Damage reactions (`opensh_present::room_effects`): every loaded room runs its effect
//!   graphs over the boat's damage from each publish ([`Interiors::on_events`]), shown or
//!   not; the shown room's light follows the flicker they play.

use anyhow::{Context, Result, bail};
use opensh_assets::crew::{self, CrewKit, CrewSet};
use opensh_assets::interior::{self, HullAttitude, Interior, InteriorState, Room, RoomCollider};
use opensh_assets::{AssetCache, FEW_MODELS_CACHE_BYTES};
use opensh_present::room_effects::{ReactionLog, RoomEffects};
use opensh_present::station_eye::{self, CameraSway, Mount, SwayState};
use opensh_render::{
    Camera, DrawInstance, InteriorCamera, InteriorInput, InteriorView, Lighting, Renderer,
    SceneDesc, SceneUpload, UploadedScene,
};
use opensh_sim::EngineOrder;
use opensh_sim::snapshot::{PlayerView, UnitView};
use opensh_vfs::Vfs;

use crate::session::MS_TO_KNOTS;

mod build;
mod gauges;
pub use build::*;
pub use gauges::*;

/// The interior places of the stations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Place {
    /// F2: the command room, forward view (camera 3).
    CommandRoom,
    /// Shift+F2: the command room's free camera, starting at camera 4 at the periscope
    /// column.
    CommandFree,
    /// F9: the radio room (camera 8).
    RadioRoom,
    /// The radio room's free camera (the data's `Radio_room_free_camera`), starting at the
    /// radio room's eye (camera 8).
    RadioFree,
    /// The conning tower's free camera (the data's `Conning_tower_free_camera`), starting
    /// at the conning tower's eye (camera 15).
    TowerFree,
    /// A fixed eye point of the boat's rooms by its library camera index, reached by
    /// clicking an object of a room (`crate::room_pick`): the command room's aft spot (4),
    /// the conning tower (15) and its attack periscope (16), the captain's bunk (24).
    Camera(i32),
}

/// The library camera of the forward command room view.
const CAMERA_FORE: i32 = 3;
/// The library camera on whose dummy the command room's free camera starts (no room places
/// camera 0; from this dummy, looking along it, the view matches the original's Shift+F2).
const CAMERA_FREE_START: i32 = 4;
/// The library camera of the radio room view.
const CAMERA_RADIO: i32 = 8;
/// Mouse look: radians per pixel of drag (the external view's feel; our choice).
const LOOK_PER_PIXEL: f32 = 0.004;
/// Wheel: zoom factor per notch (our choice).
const ZOOM_PER_NOTCH: f32 = 1.1;
/// Free camera: metres per second per unit of the library's `FreeMove.MoveSpeed` (*guess*:
/// the unit is unknown; stock 0.1 gives 1.5 m/s, a brisk walk through the room, GWX's 0.05
/// half that).
const FREE_SPEED_PER_UNIT: f32 = 15.0;
/// Free camera: radius of the sphere kept clear of the room's triangles (metres; *our
/// choice*, the stock data gives the interior free cameras no collider).
const FREE_RADIUS: f32 = 0.15;
/// Free camera start on camera 4's dummy, in the dummy's frame: metres to the right and
/// forward, and degrees turned to the left (fitted so that the periscope column is at
/// the left, the ladder in the middle, the battery ammeters at the right edge).
const FREE_START: (f32, f32, f32) = (0.7, 0.35, 14.0);
/// Free camera movement when the library has no `FreeMove` for the room's free camera: the
/// stock command room's values.
const STOCK_FREE_MOVE: interior::FreeCamera = interior::FreeCamera {
    camera: 0,
    chain: glam::Mat4::IDENTITY,
    fov_deg: 75.0,
    move_speed: 0.1,
    move_run: 2.0,
    rotation_speed_deg: 120.0,
    rotation_run: 2.0,
    max_angle_deg: 90.0,
};
/// Highest shaft revolutions (per minute) at flank speed. *Historical* (the Type VII's
/// diesels ran at about 470 rpm).
const MAX_RPM: f32 = 470.0;

/// The place a `--station` name shows (`command-room`, `command-aft`, `radio-room`).
pub fn place_of_station(name: &str) -> Option<Place> {
    match name.to_ascii_lowercase().replace('_', "-").as_str() {
        "command-room" | "command" => Some(Place::CommandRoom),
        "command-free" | "command-aft" | "command-room-aft" => Some(Place::CommandFree),
        "radio-room" => Some(Place::RadioRoom),
        _ => None,
    }
}

/// The interior data folder's type of a boat class (`game_hud::boat_type` order).
pub fn boat_folder(class: &str) -> &'static str {
    ["2", "7", "9", "21"][opensh_hud::game_hud::boat_type(class).min(3)]
}

/// A loaded room.
struct Loaded {
    boat: String,
    room: Room,
    view: InteriorView,
    uploaded: UploadedScene,
    instances: Vec<DrawInstance>,
    camera: InteriorCamera,
    /// The room's triangles for the free camera (built the first time it moves).
    collider: Option<RoomCollider>,
    /// The clickable objects that lead somewhere or have a tooltip (`crate::room_pick`).
    clicks: Vec<crate::room_pick::RoomClick>,
    /// The room's sound sources by sound-table name, in the camera's frame.
    sounds: Vec<(String, glam::Vec3)>,
    /// The room's damage reactions, kept up with the boat's [`ReactionLog`].
    effects: RoomEffects,
}

/// The interior shown. The boat's rooms load behind the loading screen
/// ([`Interiors::prepare`]) and stay on the GPU until [`Interiors::unload`], so a switch
/// between them loads nothing.
#[derive(Default)]
pub struct Interiors {
    cache: AssetCache,
    /// Crew parts, figures and baked clips (kept between rooms).
    kit: CrewKit,
    /// The rooms loaded.
    rooms: Vec<Loaded>,
    /// The room shown (index into `rooms`).
    shown: Option<usize>,
    place: Option<Place>,
    /// The hull's attitude of the last frame shown: the mouse picks in the room as drawn.
    hull: HullAttitude,
    /// Rooms built behind the loading screen, waiting for their upload (last first;
    /// [`Interiors::upload_step`]).
    pending: Vec<(Built, Option<SceneUpload>)>,
    /// The graphics option "Flood water" is off: the rooms stay dry and their lamps steady
    /// ([`Self::set_flood_water`]).
    dry: bool,
    /// The view setting "crew look at you" is off ([`Self::set_crew_attention`]).
    crew_attention_off: bool,
    /// The boat's damage over game time for the rooms' reactions ([`Self::on_events`]).
    reaction_log: ReactionLog,
    /// A jolt (collision, hard grounding) was counted since the last [`Self::record`].
    jolt_pending: bool,
    /// The shown camera's pendulums (`station_eye::room_sway`; a free camera keeps only
    /// the shock pendulum, *ours*: it flies, it does not hang).
    room_sway: CameraSway,
    /// The shown camera's pendulums in motion, stepped on the snapshots' hull poses
    /// ([`Self::record_motion`]) and pushed by the camera jolts ([`Self::on_events`]).
    sway: SwayState,
}

/// The places of the stations, for [`Interiors::prepare`].
const PLACES: [Place; 3] = [Place::CommandRoom, Place::CommandFree, Place::RadioRoom];

impl std::fmt::Debug for Interiors {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Interiors")
            .field("place", &self.place)
            .field(
                "rooms",
                &self
                    .rooms
                    .iter()
                    .map(|l| (l.boat.as_str(), l.room))
                    .collect::<Vec<_>>(),
            )
            .field("shown", &self.shown)
            .finish_non_exhaustive()
    }
}

/// One frame of the interior.
#[derive(Debug, Clone)]
pub struct InteriorFrame {
    /// The eye's camera.
    pub camera: Camera,
    /// The room's light.
    pub lighting: Lighting,
    /// The suggested exposure compensation indoors (EV).
    pub exposure_compensation_ev: f32,
}

impl Interiors {
    /// The graphics option "Flood water" (on by default): the rooms show their
    /// compartments' flooding (`opensh_present::room_flood`); off, they stay dry.
    pub fn set_flood_water(&mut self, on: bool) {
        self.dry = !on;
    }

    /// The view setting "crew look at you" (on by default): the rooms' men turn their eyes
    /// to the eye's view and take their graphs' `Camera` branches while it looks at them
    /// (`opensh_render::InteriorInput::crew_attention`; presentation only).
    pub fn set_crew_attention(&mut self, on: bool) {
        self.crew_attention_off = !on;
    }

    /// The place shown, if any.
    pub fn place(&self) -> Option<Place> {
        self.place
    }

    /// Shows `place` of the boat of class `class` (loads and uploads the room when it is
    /// not loaded yet). An error (no interior for the boat, a broken file) leaves the
    /// interior closed.
    pub fn enter(
        &mut self,
        renderer: &mut Renderer,
        vfs: &Vfs,
        class: &str,
        place: Place,
    ) -> Result<()> {
        let boat = boat_folder(class);
        if !interior::boat_types(vfs).iter().any(|b| b == boat) {
            self.leave(renderer);
            bail!("no interior for boat type {boat}");
        }
        let rooms = interior::rooms_of(vfs, boat);
        let choices = room_for(place, &rooms);
        if choices.is_empty() {
            self.leave(renderer);
            bail!("type {boat} has no room for {place:?} (rooms: {rooms:?})");
        }
        for (room, camera) in choices {
            let i = self.load_room(renderer, vfs, boat, room)?;
            let l = &mut self.rooms[i];
            if let Some(eye) = eye_of(&l.view, camera) {
                if self.shown != Some(i) || l.camera.eye != eye || self.place != Some(place) {
                    // Another camera: its own pendulums, starting at rest.
                    let name = &l.view.interior().eyes[eye].name;
                    let sway = station_eye::room_sway(vfs, name);
                    let free = matches!(
                        place,
                        Place::RadioFree | Place::TowerFree | Place::CommandFree
                    );
                    self.room_sway = CameraSway {
                        mech: sway.mech.filter(|_| !free),
                        shock: sway.shock,
                    };
                    self.sway.restart();
                    l.camera = if matches!(place, Place::RadioFree | Place::TowerFree) {
                        // From the room's eye point, looking along it.
                        let room = l.view.interior();
                        let start = room
                            .free_camera
                            .as_ref()
                            .unwrap_or(&STOCK_FREE_MOVE)
                            .start(&room.eyes[eye]);
                        let (_, r, t) = start.to_scale_rotation_translation();
                        InteriorCamera::free(eye, t, r * glam::Vec3::NEG_Z)
                    } else if place == Place::CommandFree {
                        let room = l.view.interior();
                        let start = room
                            .free_camera
                            .as_ref()
                            .unwrap_or(&STOCK_FREE_MOVE)
                            .start(&room.eyes[eye]);
                        let (right, ahead, left) = FREE_START;
                        let start = start
                            * glam::Mat4::from_translation(glam::Vec3::new(right, 0.0, -ahead))
                            * glam::Mat4::from_rotation_y(left.to_radians());
                        let (_, r, t) = start.to_scale_rotation_translation();
                        InteriorCamera::free(eye, t, r * glam::Vec3::NEG_Z)
                    } else {
                        InteriorCamera::new(eye)
                    };
                }
                self.shown = Some(i);
                self.place = Some(place);
                return Ok(());
            }
        }
        self.leave(renderer);
        bail!("type {boat}: no eye point for {place:?}")
    }

    /// The CPU half of loading every room the stations of the boat of class `class` show,
    /// as a job for a worker thread (behind the loading screen; `documentation/ui/gpu-backend.md`,
    /// "Preloading"): it reads the data under `roots` and builds the rooms with their
    /// crews. The asset caches go with the job: hand its result to
    /// [`Self::add_prepared`] before loading anything else here.
    pub fn prepare(
        &mut self,
        roots: Vec<std::path::PathBuf>,
        class: &str,
    ) -> impl FnOnce() -> PreparedRooms + Send + 'static {
        let mut cache = std::mem::take(&mut self.cache);
        cache.set_capacity(FEW_MODELS_CACHE_BYTES, FEW_MODELS_CACHE_BYTES);
        let mut kit = std::mem::take(&mut self.kit);
        let boat = boat_folder(class);
        move || {
            let rooms = match Vfs::shared(roots) {
                Ok(vfs) => build_station_rooms(&vfs, &mut cache, &mut kit, boat),
                Err(e) => {
                    tracing::warn!("interior: opening the data: {e}");
                    Vec::new()
                }
            };
            // The uploads' CPU half (mip chains, vertices), the rooms side by side.
            let t = std::time::Instant::now();
            let mut prepared: Vec<Option<(Built, Option<SceneUpload>)>> =
                rooms.iter().map(|_| None).collect();
            opensh_core::parallel::for_each(
                ROOM_THREADS,
                rooms.into_iter().zip(prepared.iter_mut()),
                |_, (mut b, slot)| {
                    let _tag = crate::memory::scope(crate::memory::Tag::MODELS);
                    *slot = Some(match SceneUpload::prepare(std::mem::take(&mut b.scene)) {
                        Ok(up) => (b, Some(up)),
                        Err(e) => {
                            tracing::warn!("interior: preparing the upload: {e}");
                            (b, None)
                        }
                    });
                },
            );
            let rooms: Vec<_> = prepared.into_iter().flatten().collect();
            tracing::info!("interior: uploads prepared in {:.2?}", t.elapsed());
            PreparedRooms { cache, kit, rooms }
        }
    }

    /// Puts the rooms a [`Self::prepare`] job built on the GPU (shows nothing) and takes
    /// the asset caches back; the first switch to one of them then loads nothing. Returns
    /// the number of rooms loaded.
    pub fn add_prepared(&mut self, renderer: &mut Renderer, prepared: PreparedRooms) -> usize {
        self.begin_prepared(prepared);
        while !self.upload_step(renderer, std::time::Duration::MAX) {}
        self.rooms.len()
    }

    /// The first half of [`Self::add_prepared`]: takes the asset caches back and keeps
    /// the rooms for [`Self::upload_step`].
    pub fn begin_prepared(&mut self, prepared: PreparedRooms) {
        // The parsed files and decoded textures go (the rooms are built; a later room
        // load reads what it needs again); the indexes stay.
        self.cache = prepared.cache.fork();
        self.cache
            .set_capacity(FEW_MODELS_CACHE_BYTES, FEW_MODELS_CACHE_BYTES);
        self.kit = prepared.kit;
        self.pending.extend(prepared.rooms);
        self.pending.reverse();
    }

    /// Uploads the rooms of [`Self::begin_prepared`] for about `budget` (at least one
    /// step), so the loading screen keeps drawing. True once all are in; the number of
    /// rooms loaded is then [`Self::room_count`].
    pub fn upload_step(&mut self, renderer: &mut Renderer, budget: std::time::Duration) -> bool {
        let start = std::time::Instant::now();
        while let Some((b, up)) = self.pending.pop() {
            let done = match up {
                Some(mut up) if self.index_of(&b.boat, b.room).is_none() => {
                    match renderer
                        .step_scene_upload(&mut up, budget.saturating_sub(start.elapsed()))
                    {
                        Ok((Some(uploaded), _)) => {
                            self.push_room(b, uploaded);
                            Ok(())
                        }
                        Ok((None, _)) => {
                            // Not finished: the rest in the next step.
                            self.pending.push((b, Some(up)));
                            return false;
                        }
                        Err(e) => Err(anyhow::Error::from(e)),
                    }
                }
                Some(_) => Ok(()),
                None => self.upload(renderer, b).map(|_| ()),
            };
            if let Err(e) = done {
                tracing::warn!("interior: {e:#}");
            }
            if start.elapsed() >= budget {
                break;
            }
        }
        self.pending.is_empty()
    }

    /// The number of rooms loaded.
    pub fn room_count(&self) -> usize {
        self.rooms.len()
    }

    /// The index of `room` of boat type `boat` in the loaded rooms, loading and uploading
    /// it if it is not there.
    fn load_room(
        &mut self,
        renderer: &mut Renderer,
        vfs: &Vfs,
        boat: &str,
        room: Room,
    ) -> Result<usize> {
        if let Some(i) = self.index_of(boat, room) {
            return Ok(i);
        }
        let start = std::time::Instant::now();
        let built = build_room(vfs, &mut self.cache, &mut self.kit, boat, room)?;
        let i = self.upload(renderer, built)?;
        tracing::info!(
            "interior: type {boat} {room:?} loaded in {:.2?}",
            start.elapsed()
        );
        Ok(i)
    }

    fn index_of(&self, boat: &str, room: Room) -> Option<usize> {
        self.rooms
            .iter()
            .position(|l| l.boat == boat && l.room == room)
    }

    /// Uploads a built room (once); its index in the loaded rooms.
    fn upload(&mut self, renderer: &mut Renderer, b: Built) -> Result<usize> {
        if let Some(i) = self.index_of(&b.boat, b.room) {
            return Ok(i);
        }
        let uploaded = renderer.upload_scene(&b.scene)?;
        Ok(self.push_room(b, uploaded))
    }

    /// Adds a room whose scene is on the GPU; its index.
    fn push_room(&mut self, b: Built, uploaded: UploadedScene) -> usize {
        let Built {
            boat,
            room,
            sounds,
            mut view,
            ..
        } = b;
        view.bind(&uploaded);
        let instances = uploaded.instances.clone();
        let clicks = crate::room_pick::room_clicks(view.interior());
        // A room loaded late replays the boat's damage so far.
        let mut effects = RoomEffects::of(view.interior());
        effects.catch_up(&self.reaction_log);
        self.rooms.push(Loaded {
            boat,
            room,
            view,
            uploaded,
            instances,
            camera: InteriorCamera::new(0),
            collider: None,
            clicks,
            sounds,
            effects,
        });
        self.rooms.len() - 1
    }

    /// The rooms loaded: `(boat type, room)`.
    pub fn loaded_rooms(&self) -> Vec<(&str, Room)> {
        self.rooms
            .iter()
            .map(|l| (l.boat.as_str(), l.room))
            .collect()
    }

    /// Where the shown room's sound source of sound-table record `name` is, in the frame of
    /// [`InteriorFrame::camera`]; `None` when no room is shown or its model has no such
    /// source (or its node).
    pub fn room_sound(&self, name: &str) -> Option<glam::Vec3> {
        self.place?;
        let l = self.rooms.get(self.shown?)?;
        l.sounds
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, p)| *p)
    }

    /// The eye's position in the shown room, in the frame of [`Self::room_sound`] (the
    /// camera as last drawn); `None` when no room is shown.
    pub fn eye_position(&self) -> Option<glam::Vec3> {
        self.place?;
        let l = self.rooms.get(self.shown?)?;
        Some(l.view.camera(&self.drawn_camera(l), self.hull).position)
    }

    /// A room is shown (its frame replaces the world's, [`Self::frame`]).
    pub fn is_shown(&self) -> bool {
        self.place.is_some() && self.shown.is_some_and(|i| self.rooms.get(i).is_some())
    }

    fn shown_mut(&mut self) -> Option<&mut Loaded> {
        self.place?;
        self.rooms.get_mut(self.shown?)
    }

    /// Leaves the interior (the room stays loaded for a quick return).
    pub fn leave(&mut self, renderer: &mut Renderer) {
        if self.place.take().is_some() {
            renderer.set_interior(None);
        }
    }

    /// Frees the loaded rooms' GPU resources.
    pub fn unload(&mut self, renderer: &mut Renderer) {
        self.shown = None;
        for l in self.rooms.drain(..) {
            renderer.release_scene(l.uploaded);
        }
    }

    /// What the mouse at `cursor` (window pixels, a window of `size`) is over in the room
    /// shown: what a click would do and the tooltip of the nearest clickable object active
    /// at the eye (all at the free camera), in the room as last drawn (`crate::room_pick`).
    /// Reads the camera only.
    pub fn pick(&self, cursor: (f64, f64), size: (u32, u32)) -> Option<crate::room_pick::Hover> {
        self.place?;
        let l = self.rooms.get(self.shown?)?;
        let camera = l.view.camera(&self.drawn_camera(l), self.hull);
        let eye = (!l.camera.is_free())
            .then(|| l.view.interior().eyes.get(l.camera.eye).map(|e| e.camera))
            .flatten();
        crate::room_pick::pick(&l.clicks, &camera, self.hull, eye, cursor, size)
    }

    /// Mouse look by a drag of `dx`, `dy` pixels (inside the eye's limits).
    pub fn drag(&mut self, dx: f32, dy: f32) {
        if let Some(l) = self.shown_mut() {
            let eye = &l.view.interior().eyes[l.camera.eye];
            // Never inverted: the camera's yaw is + left, so left turns left, up looks up.
            l.camera
                .look(-dx * LOOK_PER_PIXEL, -dy * LOOK_PER_PIXEL, eye);
        }
    }

    /// Whether the room shown is seen from its free camera (Shift+F2).
    pub fn is_free(&self) -> bool {
        self.place.is_some()
            && self
                .shown
                .and_then(|i| self.rooms.get(i))
                .is_some_and(|l| l.camera.is_free())
    }

    /// Moves the free camera by the keys held (`m`, the data's free-camera movement
    /// commands) over `dt` seconds: turns at the library's `RotationSpeed`, flies along the
    /// view at its `MoveSpeed` (`FREE_SPEED_PER_UNIT`), the fast keys by `MoveRun` and
    /// `RotationRun`, kept `FREE_RADIUS` clear of the room's triangles. Nothing at a
    /// fixed eye point.
    pub fn fly(&mut self, m: crate::view::FreeMove, dt: f32) {
        let Some(l) = self.shown_mut() else { return };
        if !(l.camera.is_free() && dt.is_finite() && dt > 0.0) {
            return;
        }
        let dt = dt.min(0.1);
        let room = l.view.interior();
        let f = room.free_camera.clone().unwrap_or(STOCK_FREE_MOVE);
        let fast = m.speed > 1.0;
        let turn = f.rotation_speed_deg.to_radians() * if fast { f.rotation_run } else { 1.0 };
        if m.turn != 0.0 || m.tilt != 0.0 {
            let eye = &room.eyes[l.camera.eye.min(room.eyes.len().saturating_sub(1))];
            l.camera.look(
                -(m.turn as f32) * turn * dt,
                (m.tilt as f32) * turn * dt,
                eye,
            );
        }
        let (Some(at), Some((forward, right, up))) = (l.camera.position, l.camera.free_axes())
        else {
            return;
        };
        let way = forward * m.forward as f32 + right * m.strafe as f32 + up * m.rise as f32;
        if way == glam::Vec3::ZERO {
            return;
        }
        let speed = f.move_speed * FREE_SPEED_PER_UNIT * if fast { f.move_run } else { 1.0 };
        let collider = l.collider.get_or_insert_with(|| {
            let start = std::time::Instant::now();
            let c = RoomCollider::of(room);
            tracing::info!(
                "interior: free camera collider, {} triangles in {:.2?}",
                c.len(),
                start.elapsed()
            );
            c
        });
        let to = at + way.normalize() * speed * dt;
        l.camera.position = Some(collider.slide(at, to, FREE_RADIUS));
    }

    /// The next fixed zoom step (`Cam_zoom_cycle`, Tab).
    pub fn cycle_zoom(&mut self) {
        if let Some(l) = self.shown_mut() {
            l.camera.cycle_zoom();
        }
    }

    /// One of the fixed zoom steps in (`step` > 0) or out, held at the ends (the data's
    /// `Cam_zoom_in` / `Cam_zoom_out`).
    pub fn step_zoom(&mut self, step: i32) {
        if let Some(l) = self.shown_mut() {
            l.camera.step_zoom(step);
        }
    }

    /// Zoom by wheel notches (positive: in).
    pub fn wheel(&mut self, notches: f32) {
        if let Some(l) = self.shown_mut() {
            l.camera.zoom_by(ZOOM_PER_NOTCH.powf(notches));
        }
    }

    /// Records this frame's game for every loaded room, shown or not: the crew's cues
    /// (`crate::world::crew::Crews::frame_cues`) and the hull's attitude at game time
    /// `time`. Cheap (no animation): a room is brought up to the game's time when it is
    /// shown ([`Self::frame`]), so its men and hanging items are where the game has them
    /// whatever the player looked at before.
    /// A shock near the boat (`CrewCues::shock`) also pushes the rooms' hanging items
    /// ([`blast_push`]).
    /// While the rooms follow the boat's damage ([`Self::on_events`]), the crew's
    /// collision cue in the rooms is the reactions' jolt: a collision or a hard grounding,
    /// at most once per `room_effects::JOLT_REPEAT_S`.
    pub fn record(&mut self, cues: &opensh_assets::crew::CrewCues, hull: HullAttitude, time: f64) {
        let jolt = std::mem::take(&mut self.jolt_pending);
        let jolted;
        let cues = if self.reaction_log.active() && cues.collision != jolt {
            jolted = opensh_assets::crew::CrewCues {
                collision: jolt,
                ..cues.clone()
            };
            &jolted
        } else {
            cues
        };
        let push = cues.shock.map(|s| blast_push(s, time));
        for l in &mut self.rooms {
            l.view.record(time, cues, hull);
            if let Some(p) = push {
                l.view.record_blast(time, p);
            }
        }
    }

    /// Takes in a publish: the player's boat's damage from the snapshot and the events
    /// since the previous publish (its collisions and damaging groundings) for the rooms'
    /// damage reactions; every loaded room, shown or not, runs its rules up to the
    /// snapshot's time (`opensh_present::room_effects`).
    pub fn on_events(&mut self, events: &[opensh_sim::SimEvent], snap: &opensh_sim::Snapshot) {
        let Some(p) = snap.player.as_ref() else {
            return;
        };
        for (jolt, _) in crate::view::camera_jolts(events, snap) {
            self.sway.jolt(jolt);
        }
        let r = self.reaction_log.record(snap.tick.seconds(), p, events);
        self.jolt_pending |= r.jolt;
        for l in &mut self.rooms {
            if r.reset {
                l.effects.reset();
            }
            l.effects.catch_up(&self.reaction_log);
        }
    }

    /// The shown room's damage reactions (the generators running, the flicker); `None`
    /// when no room is shown.
    pub fn room_effects(&self) -> Option<&RoomEffects> {
        self.place?;
        self.rooms.get(self.shown?).map(|l| &l.effects)
    }

    /// Records the player's boat's place from the simulation snapshot of game time `time`
    /// (every frame, shown or not; a repeated snapshot is ignored): the rooms' hanging
    /// items swing with the hull's acceleration (surge, turns, heave), and the shown
    /// camera's pendulums with the hull's pose (`station_eye::SwayState::advance`; out of
    /// the rooms they wait at rest).
    pub fn record_motion(&mut self, boat: Option<&UnitView>, time: f64) {
        let Some(b) = boat else { return };
        for l in &mut self.rooms {
            l.view.record_motion(time, b.position, b.heading);
        }
        if self.place.is_some() {
            let mount = Mount {
                at: time,
                position: b.position,
                hull: opensh_sim::pose::pose_rotation(b.heading, b.pitch, b.roll).as_dquat(),
            };
            self.sway.advance(&self.room_sway, &mount);
        } else {
            self.sway.restart();
        }
    }

    /// The shown room's camera as drawn: the player's look with the pendulums' swing. A
    /// camera with a mechanical pendulum rides the hull rigidly and hangs from it (its
    /// swing holds it against the tilt); the others keep their share of the hull's tilt
    /// (`InteriorCamera::hull_follow`). The jolts' kicks reach every camera.
    fn drawn_camera(&self, l: &Loaded) -> InteriorCamera {
        let mut camera = l.camera;
        let kick = self.sway.kick_swing();
        let hull = if self.room_sway.mech.is_some() {
            camera.hull_follow = 1.0;
            self.sway.hull_swing()
        } else {
            [0.0; 2]
        };
        camera.swing = [(hull[0] + kick[0]) as f32, (hull[1] + kick[1]) as f32];
        camera
    }

    /// Takes the voice lines the shown room's crew said (`PlayPhrase`), with their stations
    /// (the other rooms' lines are dropped: heard only where the player is).
    pub fn take_crew_phrases(&mut self) -> Vec<(opensh_assets::crew::Station, String)> {
        let mut said = Vec::new();
        for (i, l) in self.rooms.iter_mut().enumerate() {
            let lines = l.view.take_crew_phrases();
            if self.shown == Some(i) {
                said = lines;
            }
        }
        said
    }

    /// Prepares the frame at game time `time`: gauges, hull attitude, night, the crew and
    /// the hanging items brought up to the game's time, the flood water from the boat's
    /// `compartments` (the damage screen's rows); sets the renderer's interior mode and
    /// writes the crew's bodies and faces. `None` when no interior is shown.
    pub fn frame(
        &mut self,
        renderer: &mut Renderer,
        state: &InteriorState,
        hull: HullAttitude,
        night: bool,
        time: f64,
        compartments: &[opensh_sim::damage::CompartmentView],
    ) -> Option<(InteriorFrame, &[DrawInstance])> {
        self.hull = hull;
        let dry = self.dry;
        let crew_attention = !self.crew_attention_off;
        let camera = self.drawn_camera(self.rooms.get(self.shown?)?);
        let l = self.shown_mut()?;
        let flood = if dry {
            opensh_render::RoomFlood::default()
        } else {
            opensh_present::room_flood::room_flood(l.room, compartments)
        };
        let p = l.view.prepare(
            &InteriorInput {
                state,
                hull,
                camera: &camera,
                night,
                time,
                // The lamp flicker the room's graphs play (1 without).
                light_level: l.effects.light_level(time),
                flood,
                crew_attention,
            },
            &mut l.instances,
        );
        renderer.set_interior(Some(&p.frame()));
        l.view.flush_crew(renderer);
        Some((
            InteriorFrame {
                camera: p.camera,
                lighting: p.lighting,
                exposure_compensation_ev: p.exposure_compensation_ev,
            },
            &l.instances,
        ))
    }
}

/// The push of a shock on the hanging items (m/s², the hull's level frame): `shock` on the
/// crew's 0..100 scale (100 = a hit on the boat) as a share of 1 g, sideways in a direction
/// drawn from the time of the shock (*ours*: the shock cue carries no direction; the push
/// is capped at 1 g with the hull's own acceleration).
pub fn blast_push(shock: f32, time: f64) -> glam::Vec3 {
    let strength = (shock / 100.0).clamp(0.0, 1.0) * 9.81;
    let bits = opensh_core::rng::splitmix64(time.to_bits());
    let angle = opensh_core::rng::unit_f32(bits) * std::f32::consts::TAU;
    glam::Vec3::new(angle.cos(), 0.0, angle.sin()) * strength
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod blast_tests {
    use super::blast_push;

    #[test]
    fn shocks_push_sideways_up_to_one_g() {
        let hit = blast_push(100.0, 12.5);
        assert!((hit.length() - 9.81).abs() < 1e-4);
        assert_eq!(hit.y, 0.0);
        assert!((blast_push(250.0, 12.5).length() - 9.81).abs() < 1e-4);
        assert!((blast_push(30.0, 12.5).length() - 0.3 * 9.81).abs() < 1e-4);
        // The same shock at the same time pushes the same way.
        assert_eq!(blast_push(50.0, 3.0), blast_push(50.0, 3.0));
    }
}
