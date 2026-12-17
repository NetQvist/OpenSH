use super::*;

/// The room and eye point of a place in the rooms the boat has: `(room, eye camera)`.
pub(super) fn room_for(place: Place, rooms: &[Room]) -> Vec<(Room, Option<i32>)> {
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
pub(super) fn eye_of(view: &InteriorView, camera: Option<i32>) -> Option<usize> {
    match camera {
        Some(c) => view.interior().eye_by_camera(c),
        None => view.interior().default_eye(),
    }
}

/// The sound sources of a room (its `.dsd`, through the data layers; none when it has no
/// such file or it is broken) placed at their nodes of the room's `.dat`, by sound-table
/// name, in the frame of the interior camera (the room model is shifted by `origin`). A
/// source whose node the `.dat` lacks has no place and is left out.
pub(super) fn room_sources(
    vfs: &Vfs,
    cache: &mut AssetCache,
    boat: &str,
    room: Room,
    origin: glam::Vec3,
) -> Vec<(String, glam::Vec3)> {
    let dsd = interior::room_path(boat, room, "dsd");
    let Ok(bytes) = vfs.read(&dsd) else {
        return Vec::new();
    };
    let mut sounds = match opensh_assets::dsd::parse_dsd(&bytes) {
        Ok(s) => s,
        Err(e) => {
            tracing::debug!("{dsd}: sound sources not read: {e}");
            return Vec::new();
        }
    };
    let Ok(scene) = cache.scene(vfs, &interior::room_path(boat, room, "dat")) else {
        return Vec::new();
    };
    opensh_assets::dsd::resolve_offsets(&mut sounds, &scene);
    sounds
        .sources
        .into_iter()
        .filter_map(|s| Some((s.name, s.offset? - origin)))
        .collect()
}

/// A room read, with its crew and sound sources.
type Manned = (Room, Interior, CrewSet, Vec<(String, glam::Vec3)>);

/// A room read and built on the CPU, not on the GPU yet.
pub(super) struct Built {
    pub(super) boat: String,
    pub(super) room: Room,
    /// Its sound sources ([`room_sources`]).
    pub(super) sounds: Vec<(String, glam::Vec3)>,
    pub(super) view: InteriorView,
    pub(super) scene: SceneDesc,
}

/// Room `room` of boat type `boat` read and built with its crew (the CPU half of a room
/// load; any thread).
pub(super) fn build_room(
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
    let sounds = room_sources(vfs, cache, boat, room, data.origin);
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
        sounds,
        view,
        scene,
    })
}

/// The crew figures of a room: every station manned, the men from the type's first
/// roster (`documentation/rendering/animation-crew.md`, "Crew figures"; the simulation's crew has no
/// looks, so the roster's are used).
pub(super) fn crew_of(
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
    pub(super) cache: AssetCache,
    pub(super) kit: CrewKit,
    pub(super) rooms: Vec<(Built, Option<SceneUpload>)>,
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
pub(super) const ROOM_THREADS: usize = 2;

pub(super) fn build_station_rooms(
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
    let manned: Vec<Manned> = order
        .iter()
        .filter_map(|&i| {
            let data = loaded[i].take()?.ok()?;
            let crew = crew_of(vfs, cache, kit, boat, &data);
            let sounds = room_sources(vfs, cache, boat, rooms[i], data.origin);
            Some((rooms[i], data, crew, sounds))
        })
        .collect();
    let crews = t_crew.elapsed();
    let t_view = std::time::Instant::now();
    let built: Vec<Built> = std::thread::scope(|s| {
        let jobs: Vec<_> = manned
            .into_iter()
            .map(|(room, data, crew, sounds)| {
                s.spawn(move || {
                    let _tag = crate::memory::scope(crate::memory::Tag::MODELS);
                    let (view, scene) = InteriorView::with_crew(data, crew);
                    Built {
                        boat: boat.to_string(),
                        room,
                        sounds,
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
