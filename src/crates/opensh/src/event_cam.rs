//! The event camera (`documentation/game/event-camera.md`, "Event camera"): a picture-in-picture window
//! at the bottom left that follows the player's newest running torpedo, plus one torpedo
//! icon per torpedo in the water at the top left. Observed in the original
//! (`notes/observed/combat/torpedo-camera.md`): it opens on firing (periscope, UZO and the
//! external view alike), first watches the launch from a fixed point ahead of and below the
//! tube mouth looking back at the boat, then moves around the torpedo over its run (from
//! ahead and above looking back along it, then from the side), shows the hit (water column,
//! smoke) and closes; its "X" button closes it.
//!
//! This module is the logic (which torpedo, open or closed, the camera); the renderer's
//! secondary view draws the picture (`opensh_render::SecondaryView`) and the HUD shows it in
//! the layout's `Event cam` group (`crate::game_hud`).

use glam::{DVec3, Vec3};
use opensh_render::Camera;
use opensh_sim::snapshot::Snapshot;
use opensh_sim::{SimEvent, SimEventKind, UnitId, UnitKind};

use opensh_sim::pose::UnitPose;
use opensh_ui::Ui;
use opensh_ui::draw::{DrawCmd, DrawList};
use opensh_ui::placement::Viewport;
use opensh_ui::state::UiState;
use opensh_ui::tree::{NodeIndex, Rect};

/// The layout page of the window (`Page event camera`), its picture group and button.
pub const PAGE: &str = "event camera";
/// The group whose rectangle the picture fills.
pub const GROUP: &str = "Event cam";
/// The close button in the group.
pub const CLOSE: &str = "Close";
/// The window's frame in the group: the picture fills the area its art covers (stock:
/// the group's rectangle; the mods: a larger frame reaching above the group).
pub const BORDER: &str = "Border";
/// The HUD's page, whose canvas the window's page shares.
pub const HUD_PAGE: &str = "Page layout";
/// The torpedo icons: the weapon screen's torpedo sprite sheet (128x256, 13 rows of
/// 0.0742 of its height, nose left; the layout's torpedo items crop it by rows). *Likely*:
/// the observed icon of a steam torpedo is its first row (silvery body, blue-green
/// warhead; opaque part 119x9 texels at (6, 5) of the row).
pub const ICON: &str = "data/Menu/Gui/Layout/tmstor00.tga";
/// Height of one sprite row as a fraction of the sheet, for a layout without cropped
/// items on the sheet (stock's crops; [`icon_row`] reads the layout's).
pub const ICON_ROW: f32 = 0.074_218_8;

/// Height of one sprite row of [`ICON`] as a fraction of the sheet: the crop height of the
/// layout's first item material on the sheet that crops a row (`Crop n=0,<v>,-1,<h>`, `h`
/// below 1). Crops reaching to the sheet's foot are no row: the optics' `Torp1..6` list
/// `Crop 0=0,0.816406,1,1` first in all three sets; read as the row, every icon drew the
/// whole sheet, and the running torpedoes stacked it at the top left.
pub fn icon_row(layout: &opensh_formats::menu::MenuLayout) -> f32 {
    let sheet = |p: &str| {
        p.replace('\\', "/")
            .to_ascii_lowercase()
            .ends_with("gui/layout/tmstor00.tga")
    };
    layout
        .items
        .iter()
        .flat_map(|i| i.materials.iter().flatten())
        .filter(|m| sheet(&m.path))
        .filter_map(|m| m.crop.map(|c| c[3]))
        .find(|h| *h > 0.0 && *h < 1.0)
        .unwrap_or(ICON_ROW)
}
/// The row of a steam torpedo (observed) and of an electric one (*guess*: the yellowish
/// row, the weapons screen's colour for the electric type; its icon was not observed).
pub const ICON_ROWS: (u32, u32) = (0, 2);
/// Where the first icon's row goes on the 1024x768 screen (top-left corner, texels 1:1):
/// the observed icon spans x 60–175, y 10–20.
pub const ICON_AT: (f32, f32) = (54.0, 5.0);
/// Vertical step between icons (pixels at 768 lines). *Guess*: only one icon was observed
/// at a time.
pub const ICON_STEP: f32 = 12.0;

/// Seconds the window keeps showing a hit before it closes or moves to the next torpedo.
/// *Guess*: observed, the water column and smoke show "seconds" after the impact.
pub const HIT_LINGER_S: f64 = 5.0;
/// Vertical field of view of the event camera (degrees). *Guess* fitted to the observed
/// pictures (a 7 m torpedo about half the window wide from a few metres).
pub const FOV_Y_DEG: f32 = 55.0;
/// While the torpedo runs under water the camera stays at least this far below the local
/// surface (metres), as in every observed running shot (*our choice*: no surface crossing).
pub const UNDER_SURFACE_M: f64 = 1.0;

/// One camera shot of the run: from `start_s` seconds after the launch, the eye at
/// (ahead, starboard, up) metres from the torpedo in its own frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shot {
    /// Seconds after the launch from which the shot is used.
    pub start_s: f64,
    /// Eye offset: metres ahead, to starboard and up, in the torpedo's frame.
    pub eye: [f64; 3],
}

/// The launch shot, before the first of [`SHOTS`]: a camera fixed in the boat's frame,
/// ahead of and below the tube mouth (metres ahead along the torpedo's launch course, to
/// its starboard, up), looking back at a point behind the mouth. Observed (bow and stern
/// tubes alike): the hull end seen obliquely from ahead and below in the murk, a white
/// patch at the mouth (0 s), a puff (0.25 s), a burst of bubbles (0.5 s), the torpedo
/// coming out towards the camera and passing it (0.75-2 s), then the cut at 2.25 s. The
/// offsets are *guesses* fitted to those pictures.
pub const LAUNCH_EYE: [f64; 3] = [11.0, 3.0, -3.0];
/// The launch shot's look-at point from the tube mouth (metres: ahead, starboard, up).
pub const LAUNCH_LOOK: [f64; 3] = [-4.0, 0.0, 0.5];

/// The shots of a run after the launch shot, cut from one to the next. Observed (steam and
/// electric, bow and stern): from 2.25 s the camera follows the torpedo from ahead and
/// above, looking back along it (warhead nearest, the bubble stream and the boat behind
/// it); at 9.0 s from the side. The offsets and the last cut are *guesses* fitted to those
/// pictures.
pub const SHOTS: [Shot; 2] = [
    Shot {
        start_s: 2.25,
        eye: [6.0, -2.5, 2.0],
    },
    Shot {
        start_s: 7.0,
        eye: [-1.0, -11.0, 0.5],
    },
];

/// The hit shot: from the torpedo's approach side, above the sea, looking at the impact.
/// Eye (behind along the track, to starboard, height above the sea) and the look-at height
/// above the impact (metres). *Guess* fitted to the observed hit picture.
pub const HIT_EYE: [f64; 3] = [-28.0, -14.0, 5.0];
/// Look-at height above the impact point (metres).
pub const HIT_LOOK_UP: f64 = 6.0;

/// Where a followed torpedo ended in a hit.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Hit {
    /// Simulation time of the hit.
    at: f64,
    /// Impact point (mission frame).
    position: DVec3,
    /// The torpedo's heading at the hit (compass radians).
    heading: f64,
}

/// The shake and blur of the hit shot, from the data (`data/Cfg/EventCamera.cfg`
/// `[TorpedoImpact]`; `notes/content/rules/sim.md`): the same in every set.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ImpactShake {
    /// `ShakeMagnitude`: the look's swing, read as radians (*Likely*: 0.02 is about a
    /// degree, a visible tremble, not a jolt).
    pub magnitude: f64,
    /// `ShakeFrequency` (Hz).
    pub frequency: f64,
    /// `ShakeDuration` (s): the swing fades to nothing over it.
    pub duration: f64,
    /// `BlurIntensity`: the blur radius as a share of the picture's width (*Likely*: 0.01
    /// is a few pixels in the window).
    pub blur: f64,
    /// `BlurDuration` (s): the blur fades to nothing over it.
    pub blur_duration: f64,
}

impl ImpactShake {
    /// The data's file.
    pub const FILE: &'static str = "data/Cfg/EventCamera.cfg";

    /// The `[TorpedoImpact]` section of the file's bytes (`None` without it; a missing key
    /// is 0: no shake or no blur).
    pub fn parse(bytes: &[u8]) -> Option<ImpactShake> {
        let ini = opensh_formats::ini::Ini::parse(bytes, opensh_formats::ini::Comments::Inline);
        let s = ini.section("TorpedoImpact")?;
        let num = |k: &str| {
            s.num(k)
                .filter(|v| v.is_finite() && *v >= 0.0)
                .unwrap_or(0.0)
        };
        Some(ImpactShake {
            magnitude: num("ShakeMagnitude"),
            frequency: num("ShakeFrequency"),
            duration: num("ShakeDuration"),
            blur: num("BlurIntensity"),
            blur_duration: num("BlurDuration"),
        })
    }

    /// The data set's (through its mod layers; `None` without the file).
    pub fn load(vfs: &opensh_vfs::Vfs) -> Option<ImpactShake> {
        Self::parse(&vfs.read(Self::FILE).ok()?)
    }

    /// The look's swing `t` s after the hit: (yaw, pitch) in radians, two out-of-step
    /// sines fading linearly over the duration (*our shape*; the data gives size, rate and
    /// length only).
    pub fn swing(&self, t: f64) -> (f64, f64) {
        if !(0.0..self.duration).contains(&t) {
            return (0.0, 0.0);
        }
        let a = self.magnitude * (1.0 - t / self.duration);
        let w = std::f64::consts::TAU * self.frequency * t;
        (a * w.sin(), a * (1.37 * w + 1.0).sin())
    }

    /// The blur radius `t` s after the hit in a picture `width` pixels wide.
    pub fn blur_px(&self, t: f64, width: u32) -> f32 {
        if !(0.0..self.blur_duration).contains(&t) {
            return 0.0;
        }
        (self.blur * f64::from(width) * (1.0 - t / self.blur_duration)) as f32
    }
}

/// Where a torpedo left its boat, in the boat's frame.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Mouth {
    boat: UnitId,
    /// The tube mouth: metres ahead, to starboard and up from the boat's reference point.
    offset: DVec3,
    /// The launch course relative to the boat's heading (radians; a stern tube's about π).
    course: f64,
}

/// The torpedo the window follows.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Follow {
    torpedo: UnitId,
    /// Simulation time of its launch.
    launched: f64,
    hit: Option<Hit>,
    /// The tube mouth for the launch shot (`None`: the boat or torpedo was not seen).
    mouth: Option<Mouth>,
}

/// The event camera's state.
#[derive(Debug, Clone, Default)]
pub struct EventCam {
    enabled: bool,
    /// The player's torpedoes in the water with their launch times, oldest first.
    running: Vec<(UnitId, f64)>,
    /// Steam torpedoes among them (for their icons).
    steam: Vec<UnitId>,
    follow: Option<Follow>,
    /// The followed torpedo's last pose (mission frame position, heading).
    last: Option<(DVec3, f64)>,
    /// The window's layout nodes, found when the window opened on the torpedo (`None`
    /// inside: the layout has no window).
    nodes: Option<(UnitId, Option<WindowNodes>)>,
    /// The window fills the screen (the data's `Focus_on_event_cam`, V; the packs'
    /// documents: "Maximise/minimise event camera view"); cleared when it closes.
    focused: bool,
    /// The hit shot's shake and blur from the data ([`EventCam::set_impact`]).
    impact: Option<ImpactShake>,
}

impl EventCam {
    /// A camera that opens on launches when `enabled` (the `EventCamera` video option and
    /// not the `NoEventCamera` realism setting).
    pub fn new(enabled: bool) -> EventCam {
        EventCam {
            enabled,
            ..EventCam::default()
        }
    }

    /// Switches the camera on or off (off closes the window; icons need it on).
    pub fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
        if !enabled {
            self.follow = None;
        }
    }

    /// Whether the camera is switched on.
    pub fn enabled(&self) -> bool {
        self.enabled
    }

    /// The window is open.
    pub fn is_open(&self) -> bool {
        self.enabled && self.follow.is_some()
    }

    /// The followed torpedo.
    pub fn followed(&self) -> Option<UnitId> {
        self.follow.map(|f| f.torpedo)
    }

    /// The window shows a hit (the torpedo is gone).
    pub fn showing_hit(&self) -> bool {
        self.follow.is_some_and(|f| f.hit.is_some())
    }

    /// Torpedo icons to show at the top left: one per torpedo of the player in the water
    /// (none with the camera off).
    pub fn icons(&self) -> usize {
        if self.enabled { self.running.len() } else { 0 }
    }

    /// The icons' kinds in launch order: true for a steam torpedo.
    pub fn icon_kinds(&self) -> Vec<bool> {
        if !self.enabled {
            return Vec::new();
        }
        self.running
            .iter()
            .map(|r| self.steam.contains(&r.0))
            .collect()
    }

    /// Closes the window (its "X" button or the close key); the next launch opens it.
    pub fn close(&mut self) {
        self.follow = None;
        self.focused = false;
    }

    /// The window to the whole screen and back (`Focus_on_event_cam`); nothing while it
    /// is closed.
    pub fn toggle_focus(&mut self) {
        self.focused = self.is_open() && !self.focused;
    }

    /// The data's `Activate_event_cam` (no key in any set; the remapping page binds it):
    /// opens the window on the newest torpedo still running, or while it follows one moves
    /// it to the next older one, wrapping (*ours*: the original's command was not
    /// observed). Nothing with the camera off or no torpedo running.
    pub fn activate(&mut self) {
        if !self.enabled || self.running.is_empty() {
            return;
        }
        let mut newest_first = self.running.clone();
        newest_first.sort_by(|a, b| b.1.total_cmp(&a.1));
        let n = newest_first.len();
        let i = self
            .follow
            .filter(|f| f.hit.is_none())
            .and_then(|f| newest_first.iter().position(|r| r.0 == f.torpedo))
            .map_or(0, |i| (i + 1) % n);
        let (torpedo, launched) = newest_first[i];
        if self
            .follow
            .is_some_and(|f| f.torpedo == torpedo && f.hit.is_none())
        {
            return;
        }
        self.last = None;
        self.follow = Some(Follow {
            torpedo,
            launched,
            hit: None,
            mouth: None,
        });
    }

    /// The window fills the screen ([`Self::toggle_focus`]).
    pub fn focused(&self) -> bool {
        self.focused && self.is_open()
    }

    /// Takes a published batch of events: launches by the player open the window on the
    /// new torpedo; the end of the followed torpedo shows the hit or moves on.
    pub fn on_events(&mut self, events: &[SimEvent], snapshot: &Snapshot) {
        let player = snapshot.player.as_ref().map(|p| p.id);
        let now = snapshot.tick.seconds();
        for e in events {
            match &e.kind {
                SimEventKind::TorpedoFired {
                    shooter, torpedo, ..
                } if Some(*shooter) == player => {
                    let at = e.tick.seconds();
                    self.running.push((*torpedo, at));
                    if snapshot
                        .units
                        .get(torpedo.index())
                        .is_some_and(|u| crate::effects::steam_torpedo(&u.class))
                    {
                        self.steam.push(*torpedo);
                    }
                    if self.enabled {
                        let unit = |id: UnitId| {
                            snapshot
                                .units
                                .get(id.index())
                                .filter(|u| u.id == id)
                                .or_else(|| snapshot.units.iter().find(|u| u.id == id))
                        };
                        let mouth = unit(*shooter).zip(unit(*torpedo)).map(|(b, t)| {
                            let (ahead, right) = axes(b.heading);
                            let d = t.position - b.position;
                            Mouth {
                                boat: *shooter,
                                offset: DVec3::new(d.dot(ahead), d.dot(right), d.y),
                                course: t.heading - b.heading,
                            }
                        });
                        self.follow = Some(Follow {
                            torpedo: *torpedo,
                            launched: at,
                            hit: None,
                            mouth,
                        });
                        self.last = None;
                    }
                }
                SimEventKind::TorpedoHit {
                    torpedo, position, ..
                } => {
                    let heading = self.last.map_or(0.0, |l| l.1);
                    self.ended(
                        *torpedo,
                        Some(Hit {
                            at: e.tick.seconds(),
                            position: *position,
                            heading,
                        }),
                    );
                }
                SimEventKind::TorpedoDud { torpedo, .. }
                | SimEventKind::TorpedoRanOut { torpedo }
                | SimEventKind::TorpedoPremature { torpedo, .. } => self.ended(*torpedo, None),
                _ => {}
            }
        }
        self.observe_at(snapshot, now);
    }

    /// Follows the published state: torpedoes gone without an event end too, and a hit
    /// shown long enough gives way.
    pub fn observe(&mut self, snapshot: &Snapshot) {
        self.observe_at(snapshot, snapshot.tick.seconds());
    }

    fn observe_at(&mut self, snapshot: &Snapshot, now: f64) {
        let alive = |id: UnitId| {
            snapshot
                .units
                .get(id.index())
                .is_some_and(|u| u.id == id && u.alive && !u.removed && u.kind == UnitKind::Torpedo)
        };
        let gone: Vec<UnitId> = self
            .running
            .iter()
            .map(|r| r.0)
            .filter(|&id| !alive(id))
            .collect();
        for id in gone {
            self.ended(id, None);
        }
        if let Some(f) = self.follow {
            if let Some(h) = f.hit
                && now - h.at >= HIT_LINGER_S
            {
                self.next();
            } else if f.hit.is_none()
                && let Some(u) = snapshot.units.get(f.torpedo.index())
                && u.id == f.torpedo
            {
                self.last = Some((u.position, u.heading));
            }
        }
    }

    /// `torpedo` left the water (with a hit to show, or not).
    fn ended(&mut self, torpedo: UnitId, hit: Option<Hit>) {
        self.running.retain(|r| r.0 != torpedo);
        self.steam.retain(|&t| t != torpedo);
        let Some(f) = self.follow.as_mut().filter(|f| f.torpedo == torpedo) else {
            return;
        };
        if f.hit.is_some() {
            return;
        }
        match hit {
            Some(h) => f.hit = Some(h),
            None => self.next(),
        }
    }

    /// Follows the newest torpedo still running, or closes.
    fn next(&mut self) {
        self.last = None;
        self.follow =
            self.running
                .iter()
                .max_by(|a, b| a.1.total_cmp(&b.1))
                .map(|&(torpedo, launched)| Follow {
                    torpedo,
                    launched,
                    hit: None,
                    mouth: None,
                });
        if !self.enabled {
            self.follow = None;
        }
        if self.follow.is_none() {
            self.focused = false;
        }
    }

    /// The window drawn from `ui`'s layout for a `width`×`height` screen, its layout nodes
    /// found once per followed torpedo. `None` while closed or without the page.
    pub fn window(&mut self, ui: &mut Ui, width: u32, height: u32) -> Option<WindowLayout> {
        let torpedo = self.follow.filter(|_| self.enabled)?.torpedo;
        // Focused: the picture over the whole screen, without the frame and its button
        // (V again or `/` gives the window back or closes it; *ours*: the original's
        // enlarged view was not observed).
        if self.focused {
            return Some(WindowLayout::full_screen(width, height));
        }
        let nodes = match self.nodes {
            Some((t, nodes)) if t == torpedo => nodes,
            _ => {
                let nodes = WindowNodes::find(ui);
                self.nodes = Some((torpedo, nodes));
                nodes
            }
        };
        nodes?.draw(ui, width, height)
    }

    /// Takes the data's shake and blur of the hit shot (`None`: a steady, sharp shot).
    pub fn set_impact(&mut self, impact: Option<ImpactShake>) {
        self.impact = impact;
    }

    /// The picture's blur radius (pixels) at simulation time `time` in a picture `width`
    /// pixels wide: the data's impact blur after a hit, else 0.
    pub fn blur(&self, time: f64, width: u32) -> f32 {
        match (self.follow.and_then(|f| f.hit), self.impact) {
            (Some(h), Some(s)) => s.blur_px(time - h.at, width),
            _ => 0.0,
        }
    }

    /// The camera for the frame at simulation time `time`: `poses` are the frame's unit
    /// poses, `origin` the render origin, `sea` the sea surface height at (x, z) of the
    /// mission frame. `None` while closed or when the torpedo has no pose.
    pub fn camera(
        &self,
        time: f64,
        poses: &[UnitPose],
        origin: DVec3,
        sea: &dyn Fn(f64, f64) -> f64,
    ) -> Option<Camera> {
        let f = self.follow.filter(|_| self.enabled)?;
        let fov = FOV_Y_DEG.to_radians();
        let local = |p: DVec3| -> Vec3 { (p - origin).as_vec3() };
        if let Some(h) = f.hit {
            let (eye, mut target) = hit_shot(h.position, h.heading, sea);
            if let Some(shake) = self.impact {
                let (yaw, pitch) = shake.swing(time - h.at);
                let look = target - eye;
                let side = look.cross(DVec3::Y).normalize_or_zero();
                target = eye
                    + glam::DQuat::from_axis_angle(DVec3::Y, yaw)
                        * (glam::DQuat::from_axis_angle(side, pitch) * look);
            }
            return Some(Camera::look_at(
                local(eye),
                local(target),
                fov,
                0.2,
                20_000.0,
            ));
        }
        let pose_of = |id: UnitId| {
            poses
                .get(id.index())
                .filter(|p| p.id == id)
                .or_else(|| poses.iter().find(|p| p.id == id))
        };
        let elapsed = time - f.launched;
        if elapsed < SHOTS[0].start_s
            && let Some(m) = f.mouth
            && let Some(boat) = pose_of(m.boat)
        {
            let (eye, target) = launch_shot(boat.position, boat.heading, m, sea);
            return Some(Camera::look_at(
                local(eye),
                local(target),
                fov,
                0.1,
                20_000.0,
            ));
        }
        let pose = pose_of(f.torpedo)?;
        let (eye, target) = run_shot(pose.position, pose.heading, elapsed, sea);
        Some(Camera::look_at(
            local(eye),
            local(target),
            fov,
            0.1,
            20_000.0,
        ))
    }
}

/// The window drawn from the layout for a `width`×`height` screen: its draw list (border
/// and close button, without the picture), the picture's rectangle and the close
/// button's. `None` when the layout has no such page.
#[derive(Debug, Clone)]
pub struct WindowLayout {
    /// Border and close button.
    pub list: DrawList,
    /// Where the picture goes (the frame's rectangle, [`BORDER`]; the group's without one).
    pub picture: Rect,
    /// The close button.
    pub close: Option<Rect>,
}

/// The layout nodes of the window ([`PAGE`], [`GROUP`] and its items), found by name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WindowNodes {
    page: NodeIndex,
    hud: Option<NodeIndex>,
    group: NodeIndex,
    close: Option<NodeIndex>,
    border: Option<NodeIndex>,
}

impl WindowNodes {
    /// The window's nodes in `ui`'s layout (`None` without the page or its group).
    pub fn find(ui: &Ui) -> Option<WindowNodes> {
        let page = ui.tree.find_page(PAGE)?;
        let group = opensh_ui::hud::find::node(&ui.tree, page, GROUP)?;
        Some(WindowNodes {
            page,
            hud: ui.tree.find_page(HUD_PAGE),
            group,
            close: opensh_ui::hud::find::node(&ui.tree, group, CLOSE),
            border: opensh_ui::hud::find::node(&ui.tree, group, BORDER),
        })
    }

    /// Draws the window for a `width`×`height` screen.
    pub fn draw(self, ui: &mut Ui, width: u32, height: u32) -> Option<WindowLayout> {
        let WindowNodes {
            page,
            hud,
            group,
            close,
            border,
        } = self;
        // The window is a piece of the HUD: its page is authored on the HUD's canvas. The
        // mods rebuilt it next to their 1920x1080 HUD without a wide item, so the per-page
        // rule leaves it on the stock canvas, where OAE's frame and button run off the top
        // (y-up tops 883 and 872 on a 768-high canvas).
        if let Some(hud) = hud {
            let canvas = ui.tree.canvas(hud);
            ui.tree.set_canvas(page, canvas);
        }
        let list = ui.draw(
            &[page],
            Viewport::new(width, height),
            &UiState::default(),
            &Default::default(),
        );
        let rect_of = |n| {
            list.placed
                .iter()
                .rev()
                .find(|p| p.node == n)
                .map(|p| p.rect)
        };
        let group_rect = rect_of(group)?;
        let picture = border
            .and_then(|b| frame_rect(ui, b, rect_of(b)?, group_rect, group))
            .unwrap_or(group_rect);
        let close = close.and_then(rect_of);
        Some(WindowLayout {
            list,
            picture,
            close,
        })
    }
}

impl WindowLayout {
    /// The focused window: the picture over the whole `width`×`height` screen, no frame
    /// and no button.
    pub fn full_screen(width: u32, height: u32) -> WindowLayout {
        WindowLayout {
            list: DrawList::default(),
            picture: Rect {
                x: 0.0,
                y: 0.0,
                w: width as f32,
                h: height as f32,
            },
            close: None,
        }
    }

    /// Draws the layout's event camera page for a `width`×`height` screen (finding its
    /// nodes by name; [`EventCam::window`] finds them once per torpedo).
    pub fn draw(ui: &mut Ui, width: u32, height: u32) -> Option<WindowLayout> {
        WindowNodes::find(ui)?.draw(ui, width, height)
    }

    /// The picture's size in whole pixels (at least 1×1).
    pub fn picture_size(&self) -> (u32, u32) {
        (
            self.picture.w.round().max(1.0) as u32,
            self.picture.h.round().max(1.0) as u32,
        )
    }
}

/// Where the frame art of the `Border` item (`node`, placed at `placed`) is drawn: the
/// picture fills it and the frame's opaque edge covers the picture's rim. Stock stretches
/// its 240×180-texel crop over the item (= the group, 228×150); the mods draw a larger
/// frame 1:1 (`No stretch`) from the crop origin: OAE's crop is 340×255 texels in a
/// 363×258 item (the rest of the item is transparent), GWX's 356×265 fills its item.
/// The frame's transparent opening lies 8–9 texels inside the crop on every side in all
/// three sets (read from the texture's alpha). `None` without a usable item.
fn frame_rect(
    ui: &mut Ui,
    node: opensh_ui::tree::NodeIndex,
    placed: Rect,
    group_placed: Rect,
    group: opensh_ui::tree::NodeIndex,
) -> Option<Rect> {
    let item = &ui.tree.layout.items[node];
    if placed.w <= 0.0 || placed.h <= 0.0 {
        return None;
    }
    if opensh_ui::widgets::Display::of(item) != opensh_ui::widgets::Display::NoStretch {
        return Some(placed);
    }
    let mat = item.materials.first()?.as_ref()?;
    let crop = mat.crop.unwrap_or([0.0, 0.0, 1.0, 1.0]);
    let path = mat.path.clone();
    let texture = ui.textures.load(&ui.vfs, &path)?;
    let (tw, th) = ui
        .textures
        .get(texture)
        .map(|t| (t.width() as f32, t.height() as f32))?;
    // Canvas pixels to screen pixels for this page.
    let canvas_w = ui.tree.nodes[group].rect?.w;
    let s = if canvas_w > 0.0 {
        group_placed.w / canvas_w
    } else {
        1.0
    };
    let w = placed.w.min(crop[2] * tw * s);
    let h = placed.h.min(crop[3] * th * s);
    Some(Rect::new(placed.x, placed.y, w, h))
}

/// The layout's own launched-torpedo icons (the optics pages' `Launched torp` group) are
/// among the drawn items of `list`: the event camera's icons then stay off. On stock the
/// group's first icon is where the original showed the icon (canvas 52,7; observed x
/// 60–175, y 10–20), and the mods move it (OAE to canvas 285,18), so drawing both shows
/// two icons per torpedo.
pub fn layout_shows_icons(ui: &Ui, list: &DrawList) -> bool {
    list.placed.iter().any(|p| {
        ui.tree
            .layout
            .items
            .get(p.node)
            .and_then(|i| i.name.as_deref())
            .is_some_and(|n| n.trim().eq_ignore_ascii_case(LAYOUT_ICONS))
    })
}

/// The optics pages' group of launched-torpedo icons (`Torp1`..`Torp6`).
pub const LAYOUT_ICONS: &str = "Launched torp";

/// Torpedo icons at the top left of a screen `height` lines high, one per entry of
/// `steam` (true: a steam torpedo's row, false: an electric one's).
pub fn icons(ui: &mut Ui, steam: &[bool], height: u32) -> Vec<DrawCmd> {
    if steam.is_empty() {
        return Vec::new();
    }
    let Some(texture) = ui.textures.load(&ui.vfs, ICON) else {
        return Vec::new();
    };
    let Some((tw, th)) = ui
        .textures
        .get(texture)
        .map(|t| (t.width() as f32, t.height() as f32))
    else {
        return Vec::new();
    };
    let s = height as f32 / 768.0;
    let icon_row = icon_row(&ui.tree.layout);
    let row_h = (icon_row * th).round();
    steam
        .iter()
        .enumerate()
        .map(|(i, &steam)| {
            let row = if steam { ICON_ROWS.0 } else { ICON_ROWS.1 };
            DrawCmd::Image {
                texture,
                src: Rect::new(0.0, (icon_row * th * row as f32).round(), tw, row_h),
                dst: Rect::new(
                    ICON_AT.0 * s,
                    (ICON_AT.1 + ICON_STEP * i as f32) * s,
                    tw * s,
                    row_h * s,
                ),
                tint: [255; 4],
                clip: None,
            }
        })
        .collect()
}

/// Ahead and starboard unit vectors of a compass heading (engine frame: north −Z, east +X).
fn axes(heading: f64) -> (DVec3, DVec3) {
    let (s, c) = heading.sin_cos();
    (DVec3::new(s, 0.0, -c), DVec3::new(c, 0.0, s))
}

/// The running shot `elapsed` seconds after the launch: (eye, look-at), mission frame.
pub fn run_shot(
    position: DVec3,
    heading: f64,
    elapsed: f64,
    sea: &dyn Fn(f64, f64) -> f64,
) -> (DVec3, DVec3) {
    let shot = SHOTS
        .iter()
        .rev()
        .find(|s| elapsed >= s.start_s)
        .unwrap_or(&SHOTS[0]);
    let (ahead, right) = axes(heading);
    let [a, r, u] = shot.eye;
    let mut eye = position + ahead * a + right * r + DVec3::Y * u;
    let surface = sea(position.x, position.z);
    // Under water while the torpedo is: below the waves over the eye.
    if position.y < surface - 0.3 {
        eye.y = eye.y.min(sea(eye.x, eye.z) - UNDER_SURFACE_M);
    }
    (eye, position)
}

/// The launch shot from a boat at `boat` on `heading` for the tube mouth `m`: (eye,
/// look-at), mission frame; the eye stays under the waves.
fn launch_shot(
    boat: DVec3,
    heading: f64,
    m: Mouth,
    sea: &dyn Fn(f64, f64) -> f64,
) -> (DVec3, DVec3) {
    let (b_ahead, b_right) = axes(heading);
    let mouth = boat + b_ahead * m.offset.x + b_right * m.offset.y + DVec3::Y * m.offset.z;
    let (ahead, right) = axes(heading + m.course);
    let at = |o: [f64; 3]| mouth + ahead * o[0] + right * o[1] + DVec3::Y * o[2];
    let mut eye = at(LAUNCH_EYE);
    eye.y = eye.y.min(sea(eye.x, eye.z) - UNDER_SURFACE_M);
    (eye, at(LAUNCH_LOOK))
}

/// The hit shot at `impact` for a torpedo on `heading`: (eye, look-at), mission frame.
pub fn hit_shot(impact: DVec3, heading: f64, sea: &dyn Fn(f64, f64) -> f64) -> (DVec3, DVec3) {
    let (ahead, right) = axes(heading);
    let [a, r, up] = HIT_EYE;
    let mut eye = impact + ahead * a + right * r;
    eye.y = sea(eye.x, eye.z) + up;
    let target = DVec3::new(impact.x, sea(impact.x, impact.z) + HIT_LOOK_UP, impact.z);
    (eye, target)
}

#[cfg(test)]
mod tests {
    use super::*;
    use opensh_sim::Tick;
    use opensh_sim::snapshot::{PlayerView, UnitView};

    const BOAT: UnitId = UnitId(0);

    #[test]
    fn the_impact_shake_reads_and_fades() {
        let s = ImpactShake::parse(
            b"[TorpedoImpact]\r\nShakeMagnitude=0.02\r\nShakeFrequency=30\r\nShakeDuration=2\r\nBlurIntensity=0.01\r\nBlurDuration=1\r\n",
        )
        .expect("section");
        assert_eq!((s.magnitude, s.frequency, s.duration), (0.02, 30.0, 2.0));
        let (yaw, pitch) = s.swing(0.013);
        assert!(yaw.abs() <= 0.02 && pitch.abs() <= 0.02 && yaw != 0.0);
        assert_eq!(s.swing(2.5), (0.0, 0.0));
        assert!((s.blur_px(0.0, 400) - 4.0).abs() < 1e-4);
        assert!((s.blur_px(0.5, 400) - 2.0).abs() < 1e-4);
        assert_eq!(s.blur_px(1.0, 400), 0.0);
        assert!(ImpactShake::parse(b"[Other]\r\nA=1\r\n").is_none());
    }

    /// The optics' launched-torpedo item comes first in the data with a crop to the sheet's
    /// foot (`h` 1): the row is the weapons screen's cell crop, not the whole sheet.
    #[test]
    fn the_icon_row_skips_crops_to_the_sheet_foot() {
        let ini = "[G1 I1]\r\nName=Torp6\r\nType=1031\r\nItemID=0x1\r\nParentID=0x0\r\n\
                   Pos=0,-93,130,18\r\nMaterials=2\r\n\
                   Mat 0=data/menu/gui/layout/tmstor00.tga\r\nCrop 0=0,0.816406,1,1\r\n\
                   Mat 1=data/menu/gui/layout/tmstor00.tga\r\n\r\n\
                   [G2 I1]\r\nName=Torpedo4_1\r\nType=1031\r\nItemID=0x2\r\nParentID=0x0\r\n\
                   Pos=283,9,128,17\r\nMaterials=2\r\n\
                   Mat 0=data/menu/gui/layout/tmstor00.tga\r\nCrop 0=0,0,-1,0.0742188\r\n\
                   Mat 1=data/menu/gui/layout/tmstor00.tga\r\nCrop 1=0,0.0742188,-1,0.0742188\r\n";
        let layout = opensh_formats::menu::MenuLayout::parse(ini.as_bytes());
        assert!((icon_row(&layout) - 0.074_218_8).abs() < 1e-6);
        // Only whole-sheet crops: the built-in row.
        let only =
            opensh_formats::menu::MenuLayout::parse(ini.split("[G2").next().unwrap().as_bytes());
        assert_eq!(icon_row(&only), ICON_ROW);
    }

    fn snapshot(t: u64, torpedoes: &[(u32, bool)]) -> Snapshot {
        let mut units = vec![UnitView {
            id: BOAT,
            kind: UnitKind::Submarine,
            ..UnitView::default()
        }];
        for &(id, alive) in torpedoes {
            while units.len() < id as usize {
                let n = units.len() as u32;
                units.push(UnitView {
                    id: UnitId(n),
                    ..UnitView::default()
                });
            }
            units.push(UnitView {
                id: UnitId(id),
                kind: UnitKind::Torpedo,
                alive,
                position: DVec3::new(0.0, -3.0, -100.0),
                launcher: Some(BOAT),
                ..UnitView::default()
            });
        }
        Snapshot {
            tick: Tick(t),
            units,
            player: Some(PlayerView {
                id: BOAT,
                ..PlayerView::default()
            }),
            contacts: Vec::new(),
            depth_charges: Vec::new(),
            weather: None,
            sea_scale: Default::default(),
            hazards: Default::default(),
            land: Vec::new(),
            clock_shift_s: 0,
        }
    }

    fn event(t: u64, kind: SimEventKind) -> SimEvent {
        SimEvent {
            tick: Tick(t),
            kind,
        }
    }

    fn fired(t: u64, torpedo: u32) -> SimEvent {
        event(
            t,
            SimEventKind::TorpedoFired {
                shooter: BOAT,
                torpedo: UnitId(torpedo),
                tube: 0,
            },
        )
    }

    #[test]
    fn opens_on_launch_and_closes_at_the_end_of_the_run() {
        let mut cam = EventCam::new(true);
        assert!(!cam.is_open());
        cam.on_events(&[fired(10, 1)], &snapshot(10, &[(1, true)]));
        assert!(cam.is_open());
        assert_eq!(cam.followed(), Some(UnitId(1)));
        assert_eq!(cam.icons(), 1);
        let end = event(500, SimEventKind::TorpedoRanOut { torpedo: UnitId(1) });
        cam.on_events(&[end], &snapshot(500, &[(1, false)]));
        assert!(!cam.is_open());
        assert_eq!(cam.icons(), 0);
    }

    #[test]
    fn a_hit_shows_for_a_while_then_closes() {
        let mut cam = EventCam::new(true);
        cam.on_events(&[fired(10, 1)], &snapshot(10, &[(1, true)]));
        let hit = event(
            300,
            SimEventKind::TorpedoHit {
                torpedo: UnitId(1),
                target: UnitId(0),
                position: DVec3::new(0.0, -3.0, -400.0),
            },
        );
        let s = snapshot(300, &[(1, false)]);
        cam.on_events(&[hit], &s);
        assert!(cam.is_open() && cam.showing_hit());
        assert_eq!(cam.icons(), 0);
        let sea = |_: f64, _: f64| 0.0;
        let c = cam
            .camera(15.0, &[], DVec3::ZERO, &sea)
            .expect("hit camera");
        assert!(c.position.y > 0.0, "the hit is watched from above the sea");
        let ticks_per_s = (1.0 / Tick(1).seconds()).round() as u64;
        let later = 300 + (HIT_LINGER_S as u64 + 1) * ticks_per_s;
        cam.observe(&snapshot(later, &[(1, false)]));
        assert!(!cam.is_open());
    }

    #[test]
    fn follows_the_newest_and_falls_back_to_the_others() {
        let mut cam = EventCam::new(true);
        cam.on_events(&[fired(10, 1)], &snapshot(10, &[(1, true)]));
        cam.on_events(&[fired(20, 2)], &snapshot(20, &[(1, true), (2, true)]));
        assert_eq!(cam.followed(), Some(UnitId(2)));
        assert_eq!(cam.icons(), 2);
        // The followed one goes (a dud): back to the other one still running.
        let dud = event(
            200,
            SimEventKind::TorpedoDud {
                torpedo: UnitId(2),
                target: UnitId(0),
            },
        );
        cam.on_events(&[dud], &snapshot(200, &[(1, true), (2, false)]));
        assert_eq!(cam.followed(), Some(UnitId(1)));
        // A torpedo vanishing without an event ends too.
        cam.observe(&snapshot(210, &[(1, false), (2, false)]));
        assert!(!cam.is_open());
    }

    #[test]
    fn focus_fills_the_screen_until_toggled_or_closed() {
        let mut cam = EventCam::new(true);
        cam.toggle_focus();
        assert!(!cam.focused(), "nothing to focus while closed");
        cam.on_events(&[fired(10, 1)], &snapshot(10, &[(1, true)]));
        cam.toggle_focus();
        assert!(cam.focused());
        let w = WindowLayout::full_screen(1600, 900);
        assert_eq!((w.picture.w, w.picture.h, w.close), (1600.0, 900.0, None));
        cam.toggle_focus();
        assert!(!cam.focused());
        cam.toggle_focus();
        // The torpedo's run ends: the window closes and the focus with it.
        let end = event(500, SimEventKind::TorpedoRanOut { torpedo: UnitId(1) });
        cam.on_events(&[end], &snapshot(500, &[(1, false)]));
        assert!(!cam.focused());
        cam.on_events(&[fired(600, 2)], &snapshot(600, &[(2, true)]));
        assert!(!cam.focused(), "a new launch opens the small window");
    }

    #[test]
    fn close_button_and_option() {
        let mut cam = EventCam::new(true);
        cam.on_events(&[fired(10, 1)], &snapshot(10, &[(1, true)]));
        cam.close();
        assert!(!cam.is_open());
        assert_eq!(cam.icons(), 1, "the icon stays while the torpedo runs");
        // The next launch opens it again.
        cam.on_events(&[fired(20, 2)], &snapshot(20, &[(1, true), (2, true)]));
        assert!(cam.is_open());
        // Option off: nothing opens, no icons.
        let mut off = EventCam::new(false);
        off.on_events(&[fired(10, 1)], &snapshot(10, &[(1, true)]));
        assert!(!off.is_open());
        assert_eq!(off.icons(), 0);
        assert!(off.icon_kinds().is_empty());
        assert!(off.camera(1.0, &[], DVec3::ZERO, &|_, _| 0.0).is_none());
        cam.set_enabled(false);
        assert!(!cam.is_open());
    }

    #[test]
    fn activate_opens_on_the_newest_and_steps_to_older_ones() {
        let mut cam = EventCam::new(true);
        cam.activate();
        assert!(!cam.is_open(), "nothing running: nothing opens");
        let snap = snapshot(20, &[(1, true), (2, true)]);
        cam.on_events(&[fired(10, 1), fired(20, 2)], &snap);
        cam.close();
        cam.activate();
        assert_eq!(cam.followed(), Some(UnitId(2)));
        cam.activate();
        assert_eq!(cam.followed(), Some(UnitId(1)));
        cam.activate();
        assert_eq!(cam.followed(), Some(UnitId(2)), "wraps to the newest");
        cam.set_enabled(false);
        cam.activate();
        assert!(!cam.is_open());
    }

    #[test]
    fn launches_by_others_are_ignored() {
        let mut cam = EventCam::new(true);
        let other = event(
            10,
            SimEventKind::TorpedoFired {
                shooter: UnitId(7),
                torpedo: UnitId(1),
                tube: 0,
            },
        );
        cam.on_events(&[other], &snapshot(10, &[(1, true)]));
        assert!(!cam.is_open());
        assert_eq!(cam.icons(), 0);
    }

    #[test]
    fn the_camera_moves_around_the_torpedo_and_stays_under_water() {
        let sea = |_: f64, _: f64| 0.0;
        let p = DVec3::new(100.0, -3.0, -200.0);
        // Heading north (−Z).
        let (ahead, _) = run_shot(p, 0.0, 2.8, &sea);
        let (side, _) = run_shot(p, 0.0, 9.0, &sea);
        assert!(ahead.z < p.z && ahead.y > p.y, "ahead and above");
        assert!((side.x - p.x).abs() > 8.0, "from the side");
        for e in [ahead, side] {
            assert!(e.y <= -UNDER_SURFACE_M + 1e-9, "under water: {e}");
        }
        // A camera from the follow: relative to the render origin, looking at the torpedo.
        let mut cam = EventCam::new(true);
        cam.on_events(&[fired(0, 1)], &snapshot(0, &[(1, true)]));
        let pose = UnitPose {
            id: UnitId(1),
            position: p,
            heading: 0.0,
            pitch: 0.0,
            roll: 0.0,
        };
        let poses = [
            UnitPose {
                id: BOAT,
                position: DVec3::ZERO,
                heading: 0.0,
                pitch: 0.0,
                roll: 0.0,
            },
            pose,
        ];
        let origin = DVec3::new(90.0, 0.0, -190.0);
        let c = cam.camera(4.9, &poses, origin, &sea).unwrap();
        let to = (p - origin).as_vec3() - c.position;
        assert!(c.forward().dot(to.normalize()) > 0.99);
        // The launch shot: fixed ahead of and below the tube mouth (the torpedo seen first
        // 100 m ahead of the boat), looking back towards the boat.
        let c = cam.camera(1.0, &poses, origin, &sea).unwrap();
        let eye = c.position.as_dvec3() + origin;
        assert!(
            eye.z < -100.0 && eye.y < -3.0,
            "ahead of and below the mouth: {eye}"
        );
        assert!(c.forward().z > 0.5, "looking back at the boat");
    }
}
