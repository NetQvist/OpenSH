//! The data's event shots (`data/Library/EventCamera.dat`, `notes/formats/dat/event-camera.md`):
//! one waypoint scene whose event nodes (`EventProps` controller: event number, priority,
//! life time, first camera and target waypoints) each hold a `Camera_*` and a `Target_*`
//! node with a chain of `BezierWP` waypoints. The waypoints are positions in the subject's
//! frame (x starboard, y up, z ahead, original length units of [`UNIT_METRES`] metres); the
//! camera moves along its chain looking at the point moving along the target chain.

use std::collections::{HashMap, HashSet};

use glam::DVec3;
use opensh_assets::frame::UNIT_METRES;
use opensh_formats::container::ObjectId;
use opensh_formats::controllers::{ControllerBody, decode};
use opensh_formats::scene::Scene;

/// The data's file.
pub const FILE: &str = "data/Library/EventCamera.dat";

/// The event numbers of the data's `EventProps.Event` (names from the event nodes; 0 and 1
/// are unused in every set).
pub mod event {
    /// Torpedo leaves a tube on the boat's left.
    pub const TORPEDO_LAUNCH_LEFT: i32 = 2;
    /// Torpedo leaves a tube on the boat's right.
    pub const TORPEDO_LAUNCH_RIGHT: i32 = 3;
    /// The camera orbits a running torpedo.
    pub const TORPEDO_CRUISE: i32 = 4;
    /// A torpedo comes near the ship it was aimed at (`Torpedo_Target_Left`; mirrored for
    /// the right).
    pub const TORPEDO_TARGET_LEFT: i32 = 5;
    /// A torpedo hits the front left of a ship.
    pub const IMPACT_FRONT_LEFT: i32 = 6;
    /// A torpedo hits the front right of a ship.
    pub const IMPACT_FRONT_RIGHT: i32 = 7;
    /// A torpedo hits the back left of a ship.
    pub const IMPACT_BACK_LEFT: i32 = 8;
    /// A torpedo hits the back right of a ship.
    pub const IMPACT_BACK_RIGHT: i32 = 9;
    /// A depth charge comes near the boat.
    pub const DEPTH_CHARGE: i32 = 10;
    /// A ship sinks.
    pub const SHIP_SINK: i32 = 11;
    /// An aircraft drops a bomb.
    pub const PLANE_FIRE_BOMB: i32 = 12;
    /// An aircraft is followed.
    pub const PLANE_CRUISE: i32 = 13;
    /// An aircraft explodes (shot down above the water).
    pub const PLANE_DAMAGED: i32 = 14;
    /// The mission ends with the boat under water.
    pub const END_MISSION_UNDERWATER: i32 = 15;
    /// The mission ends with the boat on the surface.
    pub const END_MISSION_SURFACE: i32 = 16;
    /// An escort launches depth charges.
    pub const DEPTH_CHARGES_LAUNCH: i32 = 17;

    /// Whether the event is a torpedo impact (the data's `TorpedoImpact` shake and blur
    /// belong to these shots).
    pub fn is_impact(e: i32) -> bool {
        (IMPACT_FRONT_LEFT..=IMPACT_BACK_RIGHT).contains(&e)
    }
}

/// One waypoint: a position in the subject's frame (metres), the Hermite tangent through
/// it (metres per path parameter) and the speed (m/s) at which the path leaves it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Waypoint {
    /// Position: x starboard, y up, z ahead.
    pub pos: DVec3,
    /// `BezierWP.Tangent`, scaled like the position.
    pub tangent: DVec3,
    /// `BezierWP.Speed` towards the next waypoint; 0 holds here.
    pub speed: f64,
}

/// A chain of waypoints followed at their speeds.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Path {
    points: Vec<Waypoint>,
    /// The last waypoint links back to the first.
    looped: bool,
    /// Seconds to leave each point towards the next (infinite: held there for good).
    durations: Vec<f64>,
}

fn hermite(a: &Waypoint, b: &Waypoint, u: f64) -> DVec3 {
    let (u2, u3) = (u * u, u * u * u);
    a.pos * (2.0 * u3 - 3.0 * u2 + 1.0)
        + a.tangent * (u3 - 2.0 * u2 + u)
        + b.pos * (-2.0 * u3 + 3.0 * u2)
        + b.tangent * (u3 - u2)
}

impl Path {
    /// A path through `points`; `looped` joins the last back to the first.
    pub fn new(points: Vec<Waypoint>, looped: bool) -> Path {
        let n = points.len();
        let segments = if looped { n } else { n.saturating_sub(1) };
        let durations = (0..segments)
            .map(|i| {
                let (a, b) = (&points[i], &points[(i + 1) % n]);
                if a.speed <= 0.0 {
                    return f64::INFINITY;
                }
                let mut length = 0.0;
                let mut last = a.pos;
                for k in 1..=16 {
                    let p = hermite(a, b, f64::from(k) / 16.0);
                    length += (p - last).length();
                    last = p;
                }
                length / a.speed
            })
            .collect();
        Path {
            points,
            looped,
            durations,
        }
    }

    /// The waypoints in order.
    pub fn points(&self) -> &[Waypoint] {
        &self.points
    }

    /// Whether the path repeats.
    pub fn looped(&self) -> bool {
        self.looped
    }

    /// Seconds from the first waypoint to the last (infinite when a looped path or a
    /// zero-speed waypoint never ends).
    pub fn run_time(&self) -> f64 {
        if self.looped {
            return f64::INFINITY;
        }
        self.durations.iter().sum()
    }

    /// The position `t` seconds after the start (`None`: no waypoints).
    pub fn at(&self, t: f64) -> Option<DVec3> {
        let n = self.points.len();
        let first = self.points.first()?;
        if n == 1 || self.durations.is_empty() {
            return Some(first.pos);
        }
        let mut t = t.max(0.0);
        if self.looped {
            let total: f64 = self.durations.iter().sum();
            if total.is_finite() && total > 0.0 {
                t %= total;
            }
        }
        for (i, d) in self.durations.iter().enumerate() {
            let a = &self.points[i];
            if t < *d {
                let b = &self.points[(i + 1) % n];
                return Some(hermite(a, b, t / d));
            }
            if !d.is_finite() {
                return Some(a.pos);
            }
            t -= d;
        }
        self.points.last().map(|p| p.pos)
    }
}

/// How a path's node follows its subject (`FollowParent`): per axis whether the subject's
/// position is followed (else the axis keeps the default height or offset), and whether
/// the subject's heading turns the frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Follow {
    /// Translation flags (x, y, z).
    pub translate: [bool; 3],
    /// The frame turns with the subject's heading (`Rotation` flag of the vertical axis).
    pub yaw: bool,
    /// Where an unfollowed axis sits (metres).
    pub default: DVec3,
}

impl Default for Follow {
    /// A node without a `FollowParent` controller is carried along whole.
    fn default() -> Follow {
        Follow {
            translate: [true; 3],
            yaw: true,
            default: DVec3::ZERO,
        }
    }
}

/// One event's shot.
#[derive(Debug, Clone, PartialEq)]
pub struct EventShot {
    /// The event number (`EventProps.Event`, see [`event`]).
    pub event: i32,
    /// The event node's name.
    pub name: String,
    /// `Priority`: a higher one cuts a running lower one.
    pub priority: i32,
    /// `IntrSamePrio`: this event cuts a running one of its own priority.
    pub interrupt_same: bool,
    /// `LifeTime`: seconds the shot may run.
    pub life: f64,
    /// The camera's path.
    pub camera: Path,
    /// What the camera looks at.
    pub target: Path,
    /// The camera node's `FollowParent`.
    pub camera_follow: Follow,
    /// The target node's `FollowParent` (carried whole without one).
    pub target_follow: Follow,
}

/// The data's event shots.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct EventScript {
    /// The shots in file order.
    pub shots: Vec<EventShot>,
}

impl EventScript {
    /// The shot of an event number.
    pub fn shot(&self, event: i32) -> Option<&EventShot> {
        self.shots.iter().find(|s| s.event == event)
    }

    /// The set's script (through its mod layers; `None` without the file or when it holds
    /// no shot).
    pub fn load(vfs: &opensh_vfs::Vfs) -> Option<EventScript> {
        let script = Self::parse(&vfs.read(FILE).ok()?)?;
        (!script.shots.is_empty()).then_some(script)
    }

    /// The shots of the file's bytes (`None`: not a scene).
    pub fn parse(bytes: &[u8]) -> Option<EventScript> {
        let scene = match Scene::parse(bytes) {
            Ok(s) => s,
            Err(e) => {
                tracing::warn!("event camera script: {e}");
                return None;
            }
        };
        let name_of = |id: ObjectId| scene.names.get(&id).map(String::as_str).unwrap_or("");
        let by_name: HashMap<&str, usize> = scene
            .nodes
            .iter()
            .enumerate()
            .map(|(i, n)| (name_of(n.id), i))
            .collect();
        let node_of: HashMap<ObjectId, usize> = scene
            .nodes
            .iter()
            .enumerate()
            .map(|(i, n)| (n.id, i))
            .collect();
        // Controller trees by (class, node).
        let mut trees = HashMap::new();
        for c in &scene.controllers {
            if let Ok(ControllerBody::Tree(t)) = decode(c) {
                trees.insert((c.class.as_str(), c.target), t);
            }
        }
        // Position of a waypoint in the event node's frame: its chain of parents up to
        // (not including) the event node.
        let local = |mut i: usize, event: ObjectId| {
            let mut p = DVec3::ZERO;
            while scene.nodes[i].id != event {
                let n = &scene.nodes[i];
                p += DVec3::from(n.translation.map(f64::from));
                match node_of.get(&n.parent) {
                    Some(&up) => i = up,
                    None => break,
                }
            }
            p * f64::from(UNIT_METRES)
        };
        let waypoint = |i: usize, event: ObjectId| -> Option<(Waypoint, ObjectId)> {
            let n = &scene.nodes[i];
            let t = trees.get(&("BezierWP", n.id))?;
            let tan = t
                .get("Tangent")
                .and_then(|v| v.as_vec3())
                .unwrap_or([0.0; 3]);
            let speed = t.number("Speed").unwrap_or(0.0);
            let link = t.get("Link").and_then(|v| v.as_id()).unwrap_or_default();
            Some((
                Waypoint {
                    pos: local(i, event),
                    tangent: DVec3::from(tan.map(f64::from)) * f64::from(UNIT_METRES),
                    speed: if speed.is_finite() { speed } else { 0.0 },
                },
                link,
            ))
        };
        let chain = |start: &str, event: ObjectId| -> Option<Path> {
            let mut i = *by_name.get(start)?;
            let first = scene.nodes[i].id;
            let mut seen = HashSet::new();
            let mut points = Vec::new();
            let mut looped = false;
            loop {
                if !seen.insert(scene.nodes[i].id) {
                    break;
                }
                let (w, link) = waypoint(i, event)?;
                points.push(w);
                if link == ObjectId::NONE {
                    break;
                }
                if link == first {
                    looped = true;
                    break;
                }
                match node_of.get(&link) {
                    Some(&next) => i = next,
                    None => break,
                }
            }
            Some(Path::new(points, looped))
        };
        let follow = |start: &str| -> Follow {
            let Some(&i) = by_name.get(start) else {
                return Follow::default();
            };
            let Some(&p) = node_of.get(&scene.nodes[i].parent) else {
                return Follow::default();
            };
            let Some(t) = trees.get(&("FollowParent", scene.nodes[p].id)) else {
                return Follow::default();
            };
            follow_of(t)
        };
        let mut shots = Vec::new();
        for n in &scene.nodes {
            let Some(t) = trees.get(&("EventProps", n.id)) else {
                continue;
            };
            let (Some(cam), Some(tgt)) = (
                t.get("WpCameraStart").and_then(|v| v.as_str()),
                t.get("WpTargetStart").and_then(|v| v.as_str()),
            ) else {
                continue;
            };
            let (Some(camera), Some(target)) = (chain(cam, n.id), chain(tgt, n.id)) else {
                tracing::warn!(
                    event = name_of(n.id),
                    "event camera script: broken waypoint chain"
                );
                continue;
            };
            let Some(event) = t.get("Event").and_then(|v| v.as_i32()) else {
                continue;
            };
            let life = t.number("LifeTime").unwrap_or(0.0);
            shots.push(EventShot {
                event,
                name: name_of(n.id).to_string(),
                priority: t.get("Priority").and_then(|v| v.as_i32()).unwrap_or(0),
                interrupt_same: t.number("IntrSamePrio").unwrap_or(0.0) != 0.0,
                life: life_of(life),
                camera,
                target,
                camera_follow: follow(cam),
                target_follow: follow(tgt),
            });
        }
        Some(EventScript { shots })
    }
}

/// A `FollowParent` tree: translation and rotation flags and the default values
/// (translation x, y, z in length units, then three rotation angles).
fn follow_of(t: &opensh_formats::controllers::PropertyTree) -> Follow {
    let flags = |k: &str| match t.get(k) {
        Some(opensh_formats::controllers::Value::U8x3(f)) => f.map(|b| b != 0),
        _ => [true; 3],
    };
    let d = t
        .get("Default")
        .and_then(|v| v.as_floats())
        .unwrap_or_default();
    let d = |i: usize| f64::from(d.get(i).copied().unwrap_or(0.0)) * f64::from(UNIT_METRES);
    Follow {
        translate: flags("Translation"),
        yaw: flags("Rotation")[1],
        default: DVec3::new(d(0), d(1), d(2)),
    }
}

/// A shot's `LifeTime` as seconds: a positive value as it stands; 0 (or a missing or
/// unreadable value) is no time limit, the shot ending only by its own gate or the event
/// range (*ours*: the data's evident intent for a 0).
pub fn life_of(life: f64) -> f64 {
    if life.is_finite() && life > 0.0 {
        life
    } else {
        f64::INFINITY
    }
}
