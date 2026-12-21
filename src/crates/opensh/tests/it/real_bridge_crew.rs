//! The bridge crew stays out of the bridge's optics and out of the bridge view's middle
//! (`#[ignore]`, `OPENSH_DATA`, `OPENSH_DATA_OAE`, `OPENSH_DATA_GWX`; each set skipped if
//! unset; `documentation/rendering/animation-crew.md`, "Bridge watch").
//!
//! Every German boat's model (1941) with a bridge eye: its outdoor crew is built as the game
//! builds it (every socket manned) and run as the game runs it, scanning for a minute, then
//! turned to a ship and to an aircraft on eight bearings. Every vertex of every figure the
//! station draws (parts and the posed body; `world::crew::in_the_eyes_way` keeps the men
//! in the eye's way out) is put through the game's own views of the boat:
//! - the UZO (`U`) and the binoculars (the bridge zoomed): no crew within
//!   [`BRIDGE_NEAR`] of the eye, ever;
//! - the bridge view (F4) while the watch scans: no lookout's or officer's head or cap in
//!   the middle 30 % of the screen; on the stock boats none of them in front of the UZO's
//!   head either (the original's stock bridge view has the watch officer at the left edge
//!   and the UZO clear in the middle: observed in the original stock game,
//!   `notes/content/presentation/interior-and-crew.md`, "Bridge watch"; the mods' bow
//!   lookouts and officers sweep their binoculars past theirs). A turn to a contact may
//!   bring a man into the plain bridge view, as in the original.
//!
//! Per boat it prints the nearest head to the middle of the bridge view and the men kept
//! out.

use glam::{DVec3, Mat4, Vec3};
use opensh::view::{View, ViewMode};
use opensh::world::crew::{BRIDGE_NEAR, in_the_eyes_way};
use opensh_assets::crew::{self, CrewCues, CrewSet, Sighting, Station};
use opensh_assets::{AssetCache, Model, UnitOptions, load_unit};
use opensh_sim::UnitId;
use opensh_sim::pose::UnitPose;
use opensh_testkit::par_sets;
use opensh_vfs::Vfs;

/// The share of the bridge view's half-width from the middle that stays clear of heads
/// while the watch scans (the middle 30 % of the screen; the original's watch officer's
/// cap reaches in to about half of it on the stock type VIIC; the nearest in the three
/// sets: GWX's type VIIC officer at 0.32, at the end of his sweep, beside the UZO).
const BRIDGE_CLEAR: f32 = 0.3;
/// The height of the UZO's head (its binoculars on the mount, m) that stays clear in the
/// bridge view.
const UZO_HEAD: f32 = 0.4;
/// The original's screen shape (4:3) for the side edges of the views.
const ASPECT: f32 = 4.0 / 3.0;

fn boats(vfs: &Vfs) -> Vec<String> {
    vfs.files_with_extension("dat")
        .into_iter()
        .map(|e| e.path.clone())
        .filter(|p| {
            let l = p.to_ascii_lowercase();
            l.starts_with("data/submarine/nss_uboat") && l.matches('/').count() == 3
        })
        .collect()
}

/// A figure vertex in boat model space: the figure's index and whether it is of the head
/// (the face or the headgear).
struct Point {
    figure: usize,
    head: bool,
    at: Vec3,
}

/// Every vertex of every figure standing his post (parts, the posed body), in boat model
/// space: a figure not shown or off duty (the storm set, built but unmanned in fair weather)
/// is skipped, as the world draws it.
fn crew_points(set: &CrewSet, rest: &[Mat4]) -> Vec<Point> {
    let mut out = Vec::new();
    for (k, f) in set.figures.iter().enumerate() {
        if !f.walk.shown() || !f.runner.on_duty() {
            continue;
        }
        let Some(&r) = rest.get(f.socket) else {
            continue;
        };
        let p = r.w_axis.truncate();
        let socket = Mat4::from_translation(f.position(p) - p) * r;
        let parts: Vec<Mat4> = f.part_transforms().collect();
        let body = f.body_pose().and_then(|b| b.posed()).map(|(p, _)| p);
        for (i, part) in f.figure.model.parts.iter().enumerate() {
            let m = socket * parts[i];
            let head =
                f.figure.head == Some(i) || part.name.to_ascii_lowercase().contains("helmet");
            let points: &[Vec3] = match &body {
                Some(b) if f.figure.body == Some(i) => b,
                _ => &part.mesh.positions,
            };
            out.extend(points.iter().map(|v| Point {
                figure: k,
                head,
                at: m.transform_point3(*v),
            }));
        }
    }
    out
}

/// One of the game's views of the boat (at the origin, heading north, so boat space).
struct Eye {
    mode: ViewMode,
    optic: bool,
    rotation: glam::Quat,
    origin: Vec3,
    tan_x: f32,
    tan_y: f32,
}

impl Eye {
    fn of(view: &View) -> Eye {
        let boat = UnitPose {
            id: UnitId(0),
            position: DVec3::ZERO,
            heading: 0.0,
            pitch: 0.0,
            roll: 0.0,
        };
        let f = view.frame(&[boat], Some(UnitId(0)));
        let tan_y = (f.camera.fov_y * 0.5).tan();
        Eye {
            mode: f.mode,
            optic: f.optic,
            rotation: f.camera.rotation,
            origin: f.origin.as_vec3(),
            tan_x: tan_y * ASPECT,
            tan_y,
        }
    }

    /// A point's distance from the eye and where it falls on the screen (x, y in −1..1
    /// when inside); `None` behind the eye.
    fn project(&self, p: Vec3) -> Option<(f32, f32, f32)> {
        let c = self.rotation.inverse() * (p - self.origin);
        let depth = -c.z;
        (depth > 0.0).then(|| {
            (
                c.length(),
                c.x / (depth * self.tan_x),
                c.y / (depth * self.tan_y),
            )
        })
    }

    /// Whether the station draws the man at `post`.
    fn draws(&self, post: Vec3) -> bool {
        !in_the_eyes_way(self.mode, self.optic, self.origin, post)
    }
}

/// What a boat's crew showed in its views.
#[derive(Default)]
struct Seen {
    /// Crew in the UZO or the binoculars: (distance, who, view).
    optics: Vec<(f32, String, &'static str)>,
    /// While scanning: the head nearest the middle of the bridge view (share of the
    /// half-width) and whose.
    head: Option<(f32, String)>,
    /// While scanning: crew in front of the UZO in the bridge view.
    uzo: Vec<String>,
}

/// A box on the screen (x and y ranges) and its nearest distance from the eye.
struct ScreenBox {
    x: (f32, f32),
    y: (f32, f32),
    near: f32,
}

/// The bridge, the binoculars, the UZO, and the UZO's head as a box in the bridge view.
struct Eyes {
    bridge: Eye,
    binoculars: Eye,
    uzo: Option<Eye>,
    uzo_box: Option<ScreenBox>,
}

impl Seen {
    fn check(&mut self, model: &Model, crew: &CrewSet, rest: &[Mat4], eyes: &Eyes, what: &str) {
        let post = |k: usize| {
            rest.get(crew.figures[k].socket)
                .map_or(Vec3::ZERO, |m| m.w_axis.truncate())
        };
        let who = |k: usize| {
            format!(
                "{} ({what})",
                model.crew_sockets[crew.figures[k].socket].name
            )
        };
        for p in crew_points(crew, rest) {
            for (name, eye) in [
                ("binoculars", Some(&eyes.binoculars)),
                ("UZO", eyes.uzo.as_ref()),
            ] {
                let Some(eye) = eye.filter(|e| e.draws(post(p.figure))) else {
                    continue;
                };
                if let Some((d, x, y)) = eye.project(p.at)
                    && d < BRIDGE_NEAR
                    && x.abs() <= 1.0
                    && y.abs() <= 1.0
                {
                    self.optics.push((d, who(p.figure), name));
                }
            }
            // The bridge view: the watch only (a manned gun's crew on the deck ahead is in
            // the original's view too).
            let watch = matches!(
                crew.figures[p.figure].station,
                Station::Lookout | Station::WatchOfficer
            );
            if what != "scanning" || !watch || !eyes.bridge.draws(post(p.figure)) {
                continue;
            }
            let Some((d, x, y)) = eyes.bridge.project(p.at) else {
                continue;
            };
            if p.head
                && d < BRIDGE_NEAR
                && y.abs() <= 1.0
                && self.head.as_ref().is_none_or(|h| x.abs() < h.0)
            {
                self.head = Some((x.abs(), who(p.figure)));
            }
            if let Some(b) = &eyes.uzo_box
                && (b.x.0..=b.x.1).contains(&x)
                && (b.y.0..=b.y.1).contains(&y)
                && d < b.near
                && self.uzo.len() < 3
            {
                self.uzo.push(who(p.figure));
            }
        }
    }
}

#[test]
#[ignore = "needs OPENSH_DATA / OPENSH_DATA_OAE / OPENSH_DATA_GWX"]
fn real_no_crew_in_the_bridge_optics() {
    par_sets(|set, vfs| {
        let rules = opensh::profile::SetRules::detect(vfs);
        let mut cache = AssetCache::new();
        let mut kit = crew::CrewKit::new();
        let mut checked = 0;
        let mut problems = Vec::new();
        for path in boats(vfs) {
            let options = UnitOptions {
                date: Some(19410601),
                ..UnitOptions::default()
            };
            let Ok(m) = load_unit(vfs, &mut cache, &path, &options) else {
                continue;
            };
            let shape = opensh::world::HullShape::of(&m);
            if shape.stations.bridge.is_none() || m.crew_sockets.is_empty() {
                continue;
            }
            let mut view = View {
                optics: std::sync::Arc::clone(&rules.optics),
                cameras: std::sync::Arc::clone(&rules.cameras),
                ..View::default()
            };
            view.set_eyes(&shape);
            view.mode = ViewMode::Bridge;
            let bridge = Eye::of(&view);
            view.zoomed = true;
            let binoculars = Eye::of(&view);
            view.zoomed = false;
            view.mode = ViewMode::Uzo;
            let uzo = shape.uzo.is_some().then(|| Eye::of(&view));
            // The UZO's head (its top [`UZO_HEAD`]; the mods' UZO nodes take in the pillar)
            // as a box on the bridge view's screen.
            let uzo_box = opensh::world::uzo_bounds(&m).and_then(
                |opensh_core::bounds::Aabb {
                     min: mut lo,
                     max: hi,
                 }| {
                    lo.y = lo.y.max(hi.y - UZO_HEAD);
                    let mut b = ScreenBox {
                        x: (f32::MAX, f32::MIN),
                        y: (f32::MAX, f32::MIN),
                        near: f32::MAX,
                    };
                    for i in 0..8 {
                        let c = Vec3::new(
                            if i & 1 == 0 { lo.x } else { hi.x },
                            if i & 2 == 0 { lo.y } else { hi.y },
                            if i & 4 == 0 { lo.z } else { hi.z },
                        );
                        let (d, x, y) = bridge.project(c)?;
                        b.x = (b.x.0.min(x), b.x.1.max(x));
                        b.y = (b.y.0.min(y), b.y.1.max(y));
                        b.near = b.near.min(d);
                    }
                    Some(b)
                },
            );
            let eyes = Eyes {
                bridge,
                binoculars,
                uzo,
                uzo_box,
            };
            let rest = crew::socket_transforms(&m);
            let kept_out: Vec<&str> = m
                .crew_sockets
                .iter()
                .zip(&rest)
                .filter(|(_, r)| !eyes.bridge.draws(r.w_axis.truncate()))
                .map(|(s, _)| s.name.as_str())
                .collect();
            let mut crew = kit.crew_for(vfs, &mut cache, &m, &[], |_| true);
            let mut seen = Seen::default();
            let calm = CrewCues::default();
            let mut t = 0.0;
            while t < 60.0 {
                crew.update(t, &calm, |_| None);
                seen.check(&m, &crew, &rest, &eyes, "scanning");
                t += 0.5;
            }
            for air in [false, true] {
                for k in 0..8u8 {
                    let cues = CrewCues {
                        watched: Some(Sighting {
                            bearing: (f32::from(k) * 45.0).to_radians(),
                            air,
                        }),
                        ..CrewCues::default()
                    };
                    let end = t + 8.0;
                    while t < end {
                        crew.update(t, &cues, |_| None);
                        seen.check(&m, &crew, &rest, &eyes, "contact");
                        t += 0.5;
                    }
                }
            }
            seen.optics.sort_by(|a, b| a.0.total_cmp(&b.0));
            println!(
                "{set} {path}: head nearest the bridge view's middle {:?}; kept out of the bridge view {kept_out:?}",
                seen.head
            );
            if !seen.optics.is_empty() {
                problems.push(format!(
                    "{set} {path}: crew in the optics: {:?}",
                    &seen.optics[..seen.optics.len().min(3)]
                ));
            }
            if let Some((x, who)) = seen.head.as_ref().filter(|h| h.0 < BRIDGE_CLEAR) {
                problems.push(format!(
                    "{set} {path}: {who}'s head in the middle of the bridge view ({x:.2})"
                ));
            }
            if set == "stock" && !seen.uzo.is_empty() {
                problems.push(format!("{set} {path}: in front of the UZO: {:?}", seen.uzo));
            }
            checked += 1;
        }
        assert!(checked > 0, "{set}: no boat with a bridge crew");
        assert!(problems.is_empty(), "{}", problems.join("\n"));
    });
}
