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

use anyhow::{Context, Result, bail};
use opensh_assets::crew::{self, CrewKit, CrewSet};
use opensh_assets::interior::{self, HullAttitude, Interior, InteriorState, Room, RoomCollider};
use opensh_assets::{AssetCache, FEW_MODELS_CACHE_BYTES};
use opensh_render::{
    Camera, DrawInstance, InteriorCamera, InteriorInput, InteriorView, Lighting, Renderer,
    SceneDesc, SceneUpload, UploadedScene,
};
use opensh_sim::EngineOrder;
use opensh_sim::snapshot::{PlayerView, UnitView};
use opensh_vfs::Vfs;

use crate::session::MS_TO_KNOTS;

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
/// forward, and degrees turned to the left (fitted to the original's first Shift+F2 frame,
/// `notes/observed/presentation/interior-look.md`, "Free camera": the periscope column at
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
    ["2", "7", "9", "21"][crate::game_hud::boat_type(class).min(3)]
}

/// The room and eye point of a place in the rooms the boat has: `(room, eye camera)`.
fn room_for(place: Place, rooms: &[Room]) -> Vec<(Room, Option<i32>)> {
    match place {
        Place::CommandRoom => vec![(Room::Command, Some(CAMERA_FORE)), (Room::Command, None)],
        Place::CommandFree => vec![
            (Room::Command, Some(CAMERA_FREE_START)),
            (Room::ConningTower, Some(CAMERA_FREE_START)),
            (Room::ConningTower, Some(0)),
            (Room::ConningTower, None),
        ],
        // In type 2 and in the mods' types 7 and 9 the radio room's eyes are in the
        // command room model.
        Place::RadioRoom | Place::RadioFree => vec![
            (Room::Radio, Some(CAMERA_RADIO)),
            (Room::Command, Some(CAMERA_RADIO)),
            (Room::Radio, None),
        ],
        Place::TowerFree => vec![
            (
                Room::ConningTower,
                Some(crate::room_pick::CAMERA_CONNING_TOWER),
            ),
            (Room::ConningTower, None),
        ],
        Place::Camera(c) => vec![
            (Room::Command, Some(c)),
            (Room::ConningTower, Some(c)),
            (Room::Radio, Some(c)),
        ],
    }
    .into_iter()
    .filter(|(r, _)| rooms.contains(r))
    .collect()
}

/// The eye point `camera` (the room's default eye for `None`) of a room.
fn eye_of(view: &InteriorView, camera: Option<i32>) -> Option<usize> {
    match camera {
        Some(c) => view.interior().eye_by_camera(c),
        None => view.interior().default_eye(),
    }
}

/// A room read and built on the CPU, not on the GPU yet.
struct Built {
    boat: String,
    room: Room,
    view: InteriorView,
    scene: SceneDesc,
}

/// Room `room` of boat type `boat` read and built with its crew (the CPU half of a room
/// load; any thread).
fn build_room(
    vfs: &Vfs,
    cache: &mut AssetCache,
    kit: &mut CrewKit,
    boat: &str,
    room: Room,
) -> Result<Built> {
    let t = std::time::Instant::now();
    let data = Interior::load(vfs, cache, boat, room)
        .with_context(|| format!("loading the type {boat} {room:?} room"))?;
    let read = t.elapsed();
    let crew = crew_of(vfs, cache, kit, boat, &data);
    let manned = t.elapsed();
    let (view, scene) = InteriorView::with_crew(data, crew);
    tracing::info!(
        "interior: type {boat} {room:?} built in {:.2?} (room {read:.2?}, crew {:.2?}, view {:.2?})",
        t.elapsed(),
        manned - read,
        t.elapsed() - manned
    );
    Ok(Built {
        boat: boat.to_string(),
        room,
        view,
        scene,
    })
}

/// The crew figures of a room: every station manned, the men from the type's first
/// roster (`documentation/rendering/animation.md`, "Crew figures"; the simulation's crew has no
/// looks, so the roster's are used).
fn crew_of(
    vfs: &Vfs,
    cache: &mut AssetCache,
    kit: &mut CrewKit,
    boat: &str,
    room: &Interior,
) -> CrewSet {
    let roster = crew::roster_label(boat)
        .map(|l| crew::read_roster(vfs, &crew::roster_path(l, 1)))
        .unwrap_or_default();
    let set = kit.crew_for(vfs, cache, &room.model, &roster, |s| s.station.interior());
    tracing::info!(
        "interior crew: {} figures, crew assets {:.1} MB",
        set.figures.len(),
        kit.bytes() as f64 / 1e6
    );
    set
}

/// The boat's rooms built on a worker thread ([`Interiors::prepare`]), for
/// [`Interiors::add_prepared`]; each with the CPU half of its upload done there (mip
/// chains, vertices; `None`: that failed, the room uploads from its scene).
pub struct PreparedRooms {
    cache: AssetCache,
    kit: CrewKit,
    rooms: Vec<(Built, Option<SceneUpload>)>,
}

impl std::fmt::Debug for PreparedRooms {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PreparedRooms")
            .field(
                "rooms",
                &self.rooms.iter().map(|(b, _)| b.room).collect::<Vec<_>>(),
            )
            .finish_non_exhaustive()
    }
}

/// Builds every room the stations of boat type `boat` show (the first choice of each
/// place that has its eye point), reusing rooms built for an earlier place, then the
/// boat's other rooms (whose eye points a click in a room reaches). The rooms' models load side by side (a fork of `cache` each), the crews
/// then one room after another with the one kit (rooms share figures and clips), the
/// views and uploads side by side again; the result is what building them in turn gave.
/// Rooms built (and their uploads prepared) side by side at most (`build_station_rooms`):
/// each room's textures decode on all cores already, and all of a boat's rooms at once
/// held every room's textures, scenes and upload data at the same moment, beside the
/// unit models' build. *Our choice.*
const ROOM_THREADS: usize = 2;

fn build_station_rooms(
    vfs: &Vfs,
    cache: &mut AssetCache,
    kit: &mut CrewKit,
    boat: &str,
) -> Vec<Built> {
    if !interior::boat_types(vfs).iter().any(|b| b == boat) {
        return Vec::new();
    }
    let rooms = interior::rooms_of(vfs, boat);
    let t = std::time::Instant::now();
    let seed: &AssetCache = cache;
    // A few rooms side by side (each decodes its textures on all cores already): every
    // room at once held all their textures and scenes at the same moment.
    let mut loaded: Vec<Option<Result<Interior>>> =
        opensh_core::parallel::map(rooms.len(), ROOM_THREADS, |i| {
            let room = rooms[i];
            let _tag = crate::memory::scope(crate::memory::Tag::MODELS);
            let mut cache = seed.fork();
            cache.set_capacity(FEW_MODELS_CACHE_BYTES, FEW_MODELS_CACHE_BYTES);
            let t = std::time::Instant::now();
            let data = Interior::load(vfs, &mut cache, boat, room)
                .with_context(|| format!("loading the type {boat} {room:?} room"));
            tracing::info!(
                "interior: type {boat} {room:?} room read in {:.2?}",
                t.elapsed()
            );
            Some(data)
        });
    let read = t.elapsed();
    // The rooms in the order of building them in turn: each place's first choice with
    // its eye point, then the others.
    let eye = |data: &Interior, camera: Option<i32>| match camera {
        Some(c) => data.eye_by_camera(c),
        None => data.default_eye(),
    };
    let mut order: Vec<usize> = Vec::new();
    let take = |i: usize, order: &mut Vec<usize>| -> bool {
        if order.contains(&i) {
            return true;
        }
        match &loaded[i] {
            Some(Ok(_)) => {
                order.push(i);
                true
            }
            _ => false,
        }
    };
    for place in PLACES {
        for (room, camera) in room_for(place, &rooms) {
            let Some(i) = rooms.iter().position(|&r| r == room) else {
                break;
            };
            if !take(i, &mut order) {
                break;
            }
            if loaded[i]
                .as_ref()
                .and_then(|d| d.as_ref().ok())
                .is_some_and(|d| eye(d, camera).is_some())
            {
                break;
            }
        }
    }
    for i in 0..rooms.len() {
        take(i, &mut order);
    }
    for slot in &loaded {
        if let Some(Err(e)) = slot {
            tracing::warn!("interior: {e:#}");
        }
    }
    // The crews in turn with the one kit.
    let t_crew = std::time::Instant::now();
    let manned: Vec<(Room, Interior, CrewSet)> = order
        .iter()
        .filter_map(|&i| {
            let data = loaded[i].take()?.ok()?;
            let crew = crew_of(vfs, cache, kit, boat, &data);
            Some((rooms[i], data, crew))
        })
        .collect();
    let crews = t_crew.elapsed();
    let t_view = std::time::Instant::now();
    let built: Vec<Built> = std::thread::scope(|s| {
        let jobs: Vec<_> = manned
            .into_iter()
            .map(|(room, data, crew)| {
                s.spawn(move || {
                    let _tag = crate::memory::scope(crate::memory::Tag::MODELS);
                    let (view, scene) = InteriorView::with_crew(data, crew);
                    Built {
                        boat: boat.to_string(),
                        room,
                        view,
                        scene,
                    }
                })
            })
            .collect();
        jobs.into_iter().filter_map(|j| j.join().ok()).collect()
    });
    tracing::info!(
        "interior: type {boat}: {} rooms built in {:.2?} (rooms {read:.2?}, crews {crews:.2?}, views {:.2?})",
        built.len(),
        t.elapsed(),
        t_view.elapsed()
    );
    built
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
            mut view,
            ..
        } = b;
        view.bind(&uploaded);
        let instances = uploaded.instances.clone();
        let clicks = crate::room_pick::room_clicks(view.interior());
        self.rooms.push(Loaded {
            boat,
            room,
            view,
            uploaded,
            instances,
            camera: InteriorCamera::new(0),
            collider: None,
            clicks,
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

    /// The room shown, if a place is.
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
        let camera = l.view.camera(&l.camera, self.hull);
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
    /// view at its `MoveSpeed` ([`FREE_SPEED_PER_UNIT`]), the fast keys by `MoveRun` and
    /// `RotationRun`, kept [`FREE_RADIUS`] clear of the room's triangles. Nothing at a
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
    pub fn record(&mut self, cues: &opensh_assets::crew::CrewCues, hull: HullAttitude, time: f64) {
        for l in &mut self.rooms {
            l.view.record(time, cues, hull);
        }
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
    /// the hanging items brought up to the game's time; sets the renderer's interior mode
    /// and writes the crew's bodies and faces. `None` when no interior is shown.
    pub fn frame(
        &mut self,
        renderer: &mut Renderer,
        state: &InteriorState,
        hull: HullAttitude,
        night: bool,
        time: f64,
    ) -> Option<(InteriorFrame, &[DrawInstance])> {
        self.hull = hull;
        let l = self.shown_mut()?;
        let p = l.view.prepare(
            &InteriorInput {
                state,
                hull,
                camera: &l.camera,
                night,
                time,
                light_level: 1.0,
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

/// The data's telegraph step (0..10) of an order. *Guess*: stop in the middle (5), the
/// ahead steps above, astern below (the data does not order the steps; the viewer's slow
/// ahead is 6).
pub fn telegraph_step(t: EngineOrder) -> f32 {
    match t {
        EngineOrder::EmergencyAstern => 1.0,
        EngineOrder::FullAstern => 2.0,
        EngineOrder::HalfAstern => 3.0,
        EngineOrder::SlowAstern => 4.0,
        EngineOrder::Stop => 5.0,
        EngineOrder::Slow => 6.0,
        EngineOrder::OneThird => 7.0,
        EngineOrder::Standard => 8.0,
        EngineOrder::Full => 9.0,
        EngineOrder::Flank => 10.0,
    }
}

fn astern(t: EngineOrder) -> bool {
    matches!(
        t,
        EngineOrder::SlowAstern
            | EngineOrder::HalfAstern
            | EngineOrder::FullAstern
            | EngineOrder::EmergencyAstern
    )
}

/// The gauges of the player's boat (`boat`: its unit view) at `clock_hours` local time.
pub fn gauges(p: &PlayerView, boat: Option<&UnitView>, clock_hours: f64) -> InteriorState {
    let speed_kn = boat.map_or(0.0, |b| (b.speed * MS_TO_KNOTS) as f32);
    let max = if p.surfaced {
        p.max_speed_surfaced
    } else {
        p.max_speed_submerged
    };
    let share = boat.map_or(0.0, |b| {
        if max > 0.0 {
            (b.speed.abs() / max).clamp(0.0, 1.0) as f32
        } else {
            0.0
        }
    });
    let sign = if astern(p.answered_telegraph) {
        -1.0
    } else {
        1.0
    };
    let rpm = if p.answered_telegraph == EngineOrder::Stop {
        0.0
    } else {
        sign * share * MAX_RPM
    };
    let step = telegraph_step(p.answered_telegraph);
    let mut switches = [0.0; 5];
    for (s, t) in switches.iter_mut().zip(&p.tubes) {
        *s = if t.loaded.is_some() { 1.0 } else { 0.0 };
    }
    InteriorState {
        depth_m: p.keel_depth.max(0.0) as f32,
        speed_kn,
        rpm: [rpm, rpm],
        rudder_deg: p.rudder.to_degrees() as f32,
        planes_deg: [0.0, 0.0],
        course_deg: boat.map_or(0.0, |b| b.heading.to_degrees().rem_euclid(360.0) as f32),
        telegraph: [step, step],
        battery: p.battery.clamp(0.0, 1.0) as f32,
        compressed_air: p.supplies.map_or(1.0, |s| s.compressed_air) as f32,
        co2: p.supplies.map_or(0.0, |s| s.air_gauge) as f32,
        fuel: p.supplies.map_or(1.0, |s| s.fuel) as f32,
        under_keel_m: p.depth_under_keel.map_or(500.0, |d| d.max(0.0) as f32),
        clock_hours: clock_hours.rem_euclid(24.0) as f32,
        tube_switches: switches,
        lamps: lamp_states(p),
        glass_cracked: glass_cracked(p),
        ..InteriorState::default()
    }
}

/// The indicator bulbs' states (`SelfColor`, `opensh_assets::statetex::lamp_variable`;
/// what drives each is our reading, `notes/formats/controllers/state-materials.md`):
/// - a tube's lamp: 0 (its first colour, white) empty, 1 (red) reloading, 2 (green)
///   loaded, as the attack panels' tube lamps show reloading red and loaded green;
/// - the pattern-torpedo lamp: 1 (green) when the selected tube holds a FaT or LuT;
/// - the telegraph lamps: 1 when that engine runs astern;
/// - the battery lamps: 1 while the electric motors draw on the battery;
/// - the torpedo computer's automatic update: 1 off, 2 on (0 without a computer).
pub fn lamp_states(p: &PlayerView) -> std::collections::HashMap<i32, usize> {
    use opensh_assets::statetex::lamp_variable as v;
    use opensh_sim::weapons::GuidanceKind;
    let mut lamps = std::collections::HashMap::new();
    for t in &p.tubes {
        let i = usize::from(t.index);
        if i >= v::TUBES {
            continue;
        }
        let state = if t.reload_seconds > 0.0 {
            1
        } else if t.loaded.is_some() {
            2
        } else {
            0
        };
        lamps.insert(v::TUBE_FIRST + i as i32, state);
    }
    let selected = p
        .tdc
        .as_ref()
        .and_then(|tdc| p.tubes.iter().find(|t| t.index == tdc.tdc.tube));
    let pattern =
        selected.is_some_and(|t| matches!(t.guidance, Some(GuidanceKind::Fat | GuidanceKind::Lut)));
    lamps.insert(v::PATTERN_TORPEDO, usize::from(pattern));
    let astern = usize::from(astern(p.answered_telegraph));
    lamps.insert(v::TELEGRAPH_PORT, astern);
    lamps.insert(v::TELEGRAPH_STARBOARD, astern);
    let drawing = usize::from(!p.on_diesels && p.shaft_share > 0.0);
    lamps.insert(v::BATTERY_FIRST, drawing);
    lamps.insert(v::BATTERY_FIRST + 1, drawing);
    let auto = p
        .tdc
        .as_ref()
        .map_or(0, |t| if t.tdc.auto_update { 2 } else { 1 });
    lamps.insert(v::AUTO_UPDATE, auto);
    lamps
}

/// The gauge glass of the rooms is cracked (`TextureChanger`) while the command room is
/// heavily damaged or worse (the damage page's level; our reading).
pub fn glass_cracked(p: &PlayerView) -> bool {
    use opensh_sim::crew::Compartment;
    use opensh_sim::damage::DamageLevel;
    p.damage.as_ref().is_some_and(|d| {
        d.locations
            .iter()
            .any(|l| l.location == Compartment::CommandRoom && l.level >= DamageLevel::Heavy)
    })
}

/// The rooms' hatches (the hatch order, `opensh_sim::fittings`): open, and the simulation
/// seconds since they last changed at `now` (s); `None` while they never did.
pub fn hatches_of(p: &PlayerView, now: f64) -> Option<(bool, f64)> {
    use opensh_sim::fittings::Fitting;
    let since = p.fittings.since(Fitting::Hatches, now);
    since
        .is_finite()
        .then_some((p.fittings.hatches_open, since))
}

/// The hull's roll and pitch for the room's sway.
pub fn hull_of(boat: Option<&UnitView>) -> HullAttitude {
    boat.map_or(
        HullAttitude {
            roll: 0.0,
            pitch: 0.0,
        },
        |b| HullAttitude {
            roll: b.roll as f32,
            pitch: b.pitch as f32,
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The rooms built one after another (before [`build_station_rooms`] built them side
    /// by side): each place's first choice with its eye point, then the others.
    fn build_station_rooms_in_turn(
        vfs: &Vfs,
        cache: &mut AssetCache,
        kit: &mut CrewKit,
        boat: &str,
    ) -> Vec<Built> {
        let mut built: Vec<Built> = Vec::new();
        let rooms = interior::rooms_of(vfs, boat);
        for place in PLACES {
            for (room, camera) in room_for(place, &rooms) {
                let i = match built.iter().position(|b| b.room == room) {
                    Some(i) => i,
                    None => match build_room(vfs, cache, kit, boat, room) {
                        Ok(b) => {
                            built.push(b);
                            built.len() - 1
                        }
                        Err(_) => break,
                    },
                };
                if eye_of(&built[i].view, camera).is_some() {
                    break;
                }
            }
        }
        for room in rooms {
            if built.iter().any(|b| b.room == room) {
                continue;
            }
            if let Ok(b) = build_room(vfs, cache, kit, boat, room) {
                built.push(b);
            }
        }
        built
    }

    /// The station rooms built side by side are the rooms built one after another: the
    /// same rooms in the same order with the same scenes (models, crews, textures).
    #[test]
    #[ignore = "needs OPENSH_DATA (and optionally OPENSH_DATA_OAE/_GWX)"]
    fn real_loading_station_rooms_match_building_in_turn() {
        opensh_testkit::par_sets(|set, vfs| {
            for boat in ["7", "9"] {
                if !interior::boat_types(vfs).iter().any(|b| b == boat) {
                    continue;
                }
                let new = |f: fn(&Vfs, &mut AssetCache, &mut CrewKit, &str) -> Vec<Built>| {
                    let mut cache = AssetCache::new();
                    cache.set_capacity(FEW_MODELS_CACHE_BYTES, FEW_MODELS_CACHE_BYTES);
                    f(vfs, &mut cache, &mut CrewKit::new(), boat)
                };
                let side = new(build_station_rooms);
                let turn = new(build_station_rooms_in_turn);
                let rooms = |b: &[Built]| b.iter().map(|b| b.room).collect::<Vec<_>>();
                assert_eq!(rooms(&side), rooms(&turn), "{set} type {boat}: rooms");
                for (a, b) in side.iter().zip(&turn) {
                    assert!(a.scene == b.scene, "{set} type {boat} {:?}: scene", a.room);
                }
                println!("{set} type {boat}: {:?} as built in turn", rooms(&side));
            }
        });
    }

    #[test]
    fn places_pick_their_rooms() {
        let all = [Room::Command, Room::ConningTower, Room::Radio];
        assert_eq!(
            room_for(Place::CommandRoom, &all)[0],
            (Room::Command, Some(3))
        );
        assert_eq!(
            room_for(Place::CommandFree, &all)[0],
            (Room::Command, Some(4))
        );
        assert_eq!(place_of_station("command-free"), Some(Place::CommandFree));
        assert_eq!(room_for(Place::RadioRoom, &all)[0], (Room::Radio, Some(8)));
        // Type 2: the radio room's eyes are in the command room.
        assert_eq!(
            room_for(Place::RadioRoom, &[Room::Command])[0],
            (Room::Command, Some(8))
        );
        // A clicked eye point: whichever room has it.
        assert_eq!(
            room_for(Place::Camera(15), &all)[1],
            (Room::ConningTower, Some(15))
        );
        assert_eq!(boat_folder("SSTypeVIIC"), "7");
        assert_eq!(boat_folder("SSTypeXXI"), "21");
    }

    #[test]
    fn gauges_follow_the_boat() {
        let p = PlayerView {
            keel_depth: 42.0,
            answered_telegraph: EngineOrder::Full,
            max_speed_submerged: 4.0,
            surfaced: false,
            battery: 0.5,
            ..PlayerView::default()
        };
        let g = gauges(&p, None, 25.5);
        assert_eq!(g.depth_m, 42.0);
        assert_eq!(g.telegraph, [9.0, 9.0]);
        assert!((g.clock_hours - 1.5).abs() < 1e-6);
        assert_eq!(telegraph_step(EngineOrder::Stop), 5.0);
    }

    /// The bulbs follow the tubes, the telegraph, the battery and the torpedo computer; the
    /// glass cracks with a heavily damaged command room.
    #[test]
    fn lamps_follow_the_boat() {
        use opensh_assets::statetex::lamp_variable as v;
        use opensh_sim::weapons::TubeView;
        let tube = |index, loaded: bool, reload_seconds| TubeView {
            index,
            loaded: loaded.then(|| "G7e".to_string()),
            reload_seconds,
            ..TubeView::default()
        };
        let p = PlayerView {
            tubes: vec![
                tube(0, true, 0.0),
                tube(1, false, 30.0),
                tube(2, false, 0.0),
            ],
            answered_telegraph: EngineOrder::HalfAstern,
            on_diesels: false,
            shaft_share: 0.4,
            ..PlayerView::default()
        };
        let lamps = lamp_states(&p);
        assert_eq!(lamps[&v::TUBE_FIRST], 2);
        assert_eq!(lamps[&(v::TUBE_FIRST + 1)], 1);
        assert_eq!(lamps[&(v::TUBE_FIRST + 2)], 0);
        assert!(!lamps.contains_key(&(v::TUBE_FIRST + 3)));
        assert_eq!(lamps[&v::TELEGRAPH_PORT], 1);
        assert_eq!(lamps[&v::BATTERY_FIRST], 1);
        assert_eq!(lamps[&v::AUTO_UPDATE], 0);
        assert_eq!(lamps[&v::PATTERN_TORPEDO], 0);
        assert!(!glass_cracked(&p));
        let ahead = PlayerView {
            answered_telegraph: EngineOrder::Full,
            on_diesels: true,
            ..p
        };
        let lamps = lamp_states(&ahead);
        assert_eq!(
            (lamps[&v::TELEGRAPH_STARBOARD], lamps[&v::BATTERY_FIRST]),
            (0, 0)
        );
    }
}
