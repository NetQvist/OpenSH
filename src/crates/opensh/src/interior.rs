//! The boat's interior rooms in the game (`documentation/game.md`, "Interiors";
//! renderer side `documentation/rendering.md`, "Interiors"; data
//! `notes/formats/interior.md`): which room and eye point a station shows, the room loaded
//! and uploaded once per visit, mouse look inside the eye's limits, and the gauges from the
//! player's boat.
//!
//! - F2: the command room from camera 3 (forward past the periscope column), F9: the radio
//!   room from camera 8, Shift+F2: the command room's second spot, camera 4 (the periscope
//!   column close in front; both observed in the original, `notes/formats/interior.md`,
//!   "Cameras"), else the conning tower's first eye.
//! - The gauges ([`gauges`]) follow the snapshot: depth, speed, shaft revolutions, rudder,
//!   course, telegraphs (the answering needle), battery, water under the keel, the clock.
//!   The simulation has no fuel, air or CO₂ yet: full tanks and air, no CO₂.
//! - Night lighting (the room's night colour, red in stock) when the sun is below the
//!   game's night elevation.

use anyhow::{Context, Result, bail};
use opensh_assets::AssetCache;
use opensh_assets::crew::{self, CrewKit, CrewSet};
use opensh_assets::interior::{self, HullAttitude, Interior, InteriorState, Room};
use opensh_render::{
    Camera, DrawInstance, InteriorCamera, InteriorInput, InteriorView, Lighting, Renderer,
    UploadedScene,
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
    /// Shift+F2: the command room's second spot (camera 4), at the periscope column.
    CommandAft,
    /// F9: the radio room (camera 8).
    RadioRoom,
}

/// The library camera of the forward command room view.
const CAMERA_FORE: i32 = 3;
/// The library camera of the second command room spot.
const CAMERA_AFT: i32 = 4;
/// The library camera of the radio room view.
const CAMERA_RADIO: i32 = 8;
/// Mouse look: radians per pixel of drag (the external view's feel; our choice).
const LOOK_PER_PIXEL: f32 = 0.004;
/// Wheel: zoom factor per notch (our choice).
const ZOOM_PER_NOTCH: f32 = 1.1;
/// Highest shaft revolutions (per minute) at flank speed. *Historical* (the Type VII's
/// diesels ran at about 470 rpm).
const MAX_RPM: f32 = 470.0;
/// Full HP air on the command room's compressed-air dial (kg/cm²; the type-7 room's dial
/// `RealVal` 0–200, `notes/formats/interior.md`).
const INTERIOR_AIR_SCALE: f32 = 200.0;

/// The place a `--station` name shows (`command-room`, `command-aft`, `radio-room`).
pub fn place_of_station(name: &str) -> Option<Place> {
    match name.to_ascii_lowercase().replace('_', "-").as_str() {
        "command-room" | "command" => Some(Place::CommandRoom),
        "command-aft" | "command-room-aft" => Some(Place::CommandAft),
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
        Place::CommandAft => vec![
            (Room::Command, Some(CAMERA_AFT)),
            (Room::ConningTower, Some(CAMERA_AFT)),
            (Room::ConningTower, Some(0)),
            (Room::ConningTower, None),
        ],
        // In type 2 and in the mods' types 7 and 9 the radio room's eyes are in the
        // command room model.
        Place::RadioRoom => vec![
            (Room::Radio, Some(CAMERA_RADIO)),
            (Room::Command, Some(CAMERA_RADIO)),
            (Room::Radio, None),
        ],
    }
    .into_iter()
    .filter(|(r, _)| rooms.contains(r))
    .collect()
}

/// A room on screen.
struct Loaded {
    boat: String,
    room: Room,
    view: InteriorView,
    uploaded: UploadedScene,
    instances: Vec<DrawInstance>,
    camera: InteriorCamera,
}

/// The interior shown (at most one room loaded at a time).
#[derive(Default)]
pub struct Interiors {
    cache: AssetCache,
    /// Crew parts, figures and baked clips (kept between rooms).
    kit: CrewKit,
    loaded: Option<Loaded>,
    place: Option<Place>,
}

impl std::fmt::Debug for Interiors {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Interiors")
            .field("place", &self.place)
            .field(
                "room",
                &self.loaded.as_ref().map(|l| (l.boat.clone(), l.room)),
            )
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
    /// not the one loaded). An error (no interior for the boat, a broken file) leaves the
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
            let same = self
                .loaded
                .as_ref()
                .is_some_and(|l| l.boat == boat && l.room == room);
            if !same {
                self.unload(renderer);
                let start = std::time::Instant::now();
                let data = Interior::load(vfs, &mut self.cache, boat, room)
                    .with_context(|| format!("loading the type {boat} {room:?} room"))?;
                let crew = self.crew(vfs, boat, &data);
                let (mut view, scene) = InteriorView::with_crew(data, crew);
                let uploaded = renderer.upload_scene(&scene)?;
                view.bind_crew(&uploaded);
                let instances = uploaded.instances.clone();
                tracing::info!(
                    "interior: type {boat} {room:?} loaded in {:.2?}",
                    start.elapsed()
                );
                self.loaded = Some(Loaded {
                    boat: boat.to_string(),
                    room,
                    view,
                    uploaded,
                    instances,
                    camera: InteriorCamera::new(0),
                });
            }
            let Some(l) = self.loaded.as_mut() else {
                continue;
            };
            let eye = match camera {
                Some(c) => l.view.interior().eye_by_camera(c),
                None => l.view.interior().default_eye(),
            };
            if let Some(eye) = eye {
                if l.camera.eye != eye || self.place != Some(place) {
                    l.camera = InteriorCamera::new(eye);
                }
                self.place = Some(place);
                return Ok(());
            }
        }
        self.leave(renderer);
        bail!("type {boat}: no eye point for {place:?}")
    }

    /// The crew figures of a room: every station manned, the men from the type's first
    /// roster (`documentation/animation.md`, "Crew figures"; the simulation's crew has no
    /// looks, so the roster's are used).
    fn crew(&mut self, vfs: &Vfs, boat: &str, room: &Interior) -> CrewSet {
        let roster = crew::roster_label(boat)
            .map(|l| crew::read_roster(vfs, &crew::roster_path(l, 1)))
            .unwrap_or_default();
        let set = self
            .kit
            .crew_for(vfs, &mut self.cache, &room.model, &roster, |s| {
                s.station.interior()
            });
        tracing::info!(
            "interior crew: {} figures, crew assets {:.1} MB",
            set.figures.len(),
            self.kit.bytes() as f64 / 1e6
        );
        set
    }

    /// Leaves the interior (the room stays loaded for a quick return).
    pub fn leave(&mut self, renderer: &mut Renderer) {
        if self.place.take().is_some() {
            renderer.set_interior(None);
        }
    }

    /// Frees the loaded room's GPU resources.
    pub fn unload(&mut self, renderer: &mut Renderer) {
        if let Some(l) = self.loaded.take() {
            renderer.release_scene(l.uploaded);
        }
    }

    /// Mouse look by a drag of `dx`, `dy` pixels (inside the eye's limits).
    pub fn drag(&mut self, dx: f32, dy: f32) {
        if let Some(l) = self.loaded.as_mut().filter(|_| self.place.is_some()) {
            let eye = &l.view.interior().eyes[l.camera.eye];
            l.camera
                .look(-dx * LOOK_PER_PIXEL, -dy * LOOK_PER_PIXEL, eye);
        }
    }

    /// Zoom by wheel notches (positive: in).
    pub fn wheel(&mut self, notches: f32) {
        if let Some(l) = self.loaded.as_mut().filter(|_| self.place.is_some()) {
            l.camera.zoom_by(ZOOM_PER_NOTCH.powf(notches));
        }
    }

    /// What the room's crew reacts to from the next frame on
    /// (`crate::world::crew::Crews::frame_cues`).
    pub fn set_crew_cues(&mut self, cues: opensh_assets::crew::CrewCues) {
        if let Some(l) = self.loaded.as_mut() {
            l.view.set_crew_cues(cues);
        }
    }

    /// Prepares the frame: gauges, hull attitude, night; sets the renderer's interior mode
    /// and writes the crew's bodies and faces. `None` when no interior is shown.
    pub fn frame(
        &mut self,
        renderer: &mut Renderer,
        state: &InteriorState,
        hull: HullAttitude,
        night: bool,
        dt: f32,
    ) -> Option<(InteriorFrame, &[DrawInstance])> {
        self.place?;
        let l = self.loaded.as_mut()?;
        let p = l.view.prepare(
            &InteriorInput {
                state,
                hull,
                camera: &l.camera,
                night,
                dt: dt.clamp(0.0, 0.1),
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
        EngineOrder::SlowAstern | EngineOrder::HalfAstern | EngineOrder::FullAstern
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
        compressed_air: p.supplies.map_or(1.0, |s| s.compressed_air) as f32 * INTERIOR_AIR_SCALE,
        co2: p.supplies.map_or(0.0, |s| s.air_gauge) as f32,
        fuel: p.supplies.map_or(1.0, |s| s.fuel) as f32,
        under_keel_m: p.depth_under_keel.map_or(500.0, |d| d.max(0.0) as f32),
        clock_hours: clock_hours.rem_euclid(24.0) as f32,
        tube_switches: switches,
        ..InteriorState::default()
    }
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

    #[test]
    fn places_pick_their_rooms() {
        let all = [Room::Command, Room::ConningTower, Room::Radio];
        assert_eq!(
            room_for(Place::CommandRoom, &all)[0],
            (Room::Command, Some(3))
        );
        assert_eq!(
            room_for(Place::CommandAft, &all)[0],
            (Room::Command, Some(4))
        );
        assert_eq!(room_for(Place::RadioRoom, &all)[0], (Room::Radio, Some(8)));
        // Type 2: the radio room's eyes are in the command room.
        assert_eq!(
            room_for(Place::RadioRoom, &[Room::Command])[0],
            (Room::Command, Some(8))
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
}
