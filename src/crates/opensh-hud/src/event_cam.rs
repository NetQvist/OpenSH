//! The event camera (`documentation/game/event-camera.md`, "Event camera"): a picture-in-picture window
//! at the bottom left that follows the player's newest running torpedo, plus one torpedo
//! icon per torpedo in the water at the top left. It opens on firing (periscope, UZO and the
//! external view alike), first watches the launch from a fixed point ahead of and below the
//! tube mouth looking back at the boat, then moves around the torpedo over its run (from
//! ahead and above looking back along it, then from the side), shows the hit (water column,
//! smoke) and closes; its "X" button closes it.
//!
//! This module is the logic and the layout (which torpedo, open or closed, the camera, where
//! the window and icons go), pure functions of snapshots, events and the interface; the
//! game crate renders the picture into the renderer's secondary view
//! (`opensh_render::SecondaryView`, wired in its scene) and the HUD shows it in the
//! layout's `Event cam` group ([`crate::game_hud::GameHud`]).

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

mod play;
pub mod script;
mod shake;
mod shots;
mod window;
pub use play::{
    CHARGE_NEAR_M, CHARGE_SAME_M, CRUISE_AFTER_S, DIVED_BELOW_M, EVENT_RANGE_M,
    EVENT_RANGE_MARGIN_M, GAMEPLAY_RANGE_DEFAULT_M, IMPACT_VIEW_M, PLANE_END_AFTER_SEA_S,
    PLANE_FIRING_CONE_DEG, SINK_SHOT_DEPTH_M, TARGET_PASS_M, event_range, impact_view,
    near_charges, out_of_range, plane_firing, shot_look, shot_look_mirrored, sink_shot_due,
    store_reach, target_pass,
};
pub use script::EventScript;
pub use shake::*;
pub use shots::*;
pub use window::*;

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
    /// The data's event shots (`EventCamera.dat`); without them the torpedo-only fallback
    /// shots above run.
    script: Option<std::sync::Arc<EventScript>>,
    /// The running scripted shot.
    active: Option<play::Active>,
    /// The player's torpedo whose run shot starts at the time.
    cruise_due: Option<(UnitId, f64)>,
    /// Ships lost near the player whose sinking shot waits for the hull to go deep
    /// enough ([`play::sink_shot_due`]).
    sinking_due: Vec<UnitId>,
    /// The player's running torpedoes with the ship each was aimed at: the TDC's locked
    /// target in the snapshot published with the launch.
    aimed: Vec<(UnitId, UnitId)>,
    /// Torpedoes whose target-pass shot was raised.
    passed: Vec<UnitId>,
    /// Depth charges whose shot was raised, where they were in the last snapshot.
    charges_near: Vec<DVec3>,
    /// Aircraft attacking, with their targets (`AircraftAttacking`).
    attacks: Vec<(UnitId, UnitId)>,
    /// Aircraft whose plane-firing shot was raised in their present attack.
    plane_fired: Vec<UnitId>,
    /// The launch shake: when it started and its per-axis weights.
    launch_shake: Option<(f64, [f64; 2])>,
    /// The player's boat in the snapshot taken last: a shot out of the event range from it
    /// does not start ([`play::out_of_range`]).
    boat: Option<DVec3>,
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
            self.active = None;
        }
    }

    /// Whether the camera is switched on.
    pub fn enabled(&self) -> bool {
        self.enabled
    }

    /// The window is open.
    pub fn is_open(&self) -> bool {
        self.enabled && (self.follow.is_some() || self.active.is_some())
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
        self.active = None;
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
        if self.scripted() {
            let mut newest_first = self.running.clone();
            newest_first.sort_by(|a, b| b.1.total_cmp(&a.1));
            let n = newest_first.len();
            let i = self
                .active
                .and_then(|a| a.torpedo)
                .and_then(|t| newest_first.iter().position(|r| r.0 == t))
                .map_or(0, |i| (i + 1) % n);
            self.active = None;
            self.cruise_due = Some((newest_first[i].0, 0.0));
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
        self.boat = player.and_then(|id| snapshot.unit(id)).map(|u| u.position);
        for e in events {
            match &e.kind {
                SimEventKind::TorpedoFired {
                    shooter, torpedo, ..
                } if Some(*shooter) == player => {
                    let at = e.tick.seconds();
                    self.running.push((*torpedo, at));
                    if let Some(ship) = snapshot
                        .player
                        .as_ref()
                        .and_then(|p| p.tdc.as_ref())
                        .and_then(|t| t.tdc.lock)
                    {
                        self.aimed.push((*torpedo, ship));
                    }
                    if snapshot
                        .unit(*torpedo)
                        .is_some_and(|u| opensh_present::effects::steam_torpedo(&u.class))
                    {
                        self.steam.push(*torpedo);
                    }
                    if self.enabled && self.scripted() {
                        self.scripted_launch(*shooter, *torpedo, at, snapshot);
                    } else if self.enabled {
                        let unit = |id: UnitId| snapshot.unit(id);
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
                        self.launch_shake = None;
                    }
                }
                SimEventKind::TorpedoHit {
                    torpedo, position, ..
                } if self.scripted() => {
                    if self.running.iter().any(|r| r.0 == *torpedo) {
                        self.scripted_impact(*torpedo, *position, e.tick.seconds(), snapshot);
                    }
                    self.ended(*torpedo, None);
                }
                // An early detonation ends the torpedo with a blast too.
                SimEventKind::TorpedoPremature { torpedo, position } if self.scripted() => {
                    if self.running.iter().any(|r| r.0 == *torpedo) {
                        self.scripted_impact(*torpedo, *position, e.tick.seconds(), snapshot);
                    }
                    self.ended(*torpedo, None);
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
                other => {
                    if self.scripted() && self.enabled {
                        self.scripted_event(other, e.tick.seconds(), snapshot);
                    }
                }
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
        self.boat = snapshot
            .player
            .as_ref()
            .and_then(|p| snapshot.unit(p.id))
            .map(|u| u.position);
        let alive = |id: UnitId| {
            snapshot
                .unit(id)
                .is_some_and(|u| u.alive && u.kind == UnitKind::Torpedo)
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
        if self.scripted() {
            self.scripted_observe(snapshot, now);
            return;
        }
        if let Some(f) = self.follow {
            if let Some(h) = f.hit
                && now - h.at >= HIT_LINGER_S
            {
                self.next();
            } else if f.hit.is_none()
                && let Some(u) = snapshot.unit(f.torpedo)
                && u.id == f.torpedo
            {
                self.last = Some((u.position, u.heading));
                // The launch shot: a torpedo passing close to the camera shakes it (the
                // camera's height on a calm sea).
                if now - f.launched < SHOTS[0].start_s
                    && self.launch_shake.is_none()
                    && let Some(m) = f.mouth
                    && let Some(boat) = snapshot.unit(m.boat)
                {
                    let (eye, _) = launch_shot(boat.position, boat.heading, m, &|_, _| 0.0);
                    if launch_shake_due(eye, u.position) {
                        let weights = Shake::weights(shake_seed(now, Some(f.torpedo)));
                        self.launch_shake = Some((now, weights));
                    }
                }
            }
        }
    }

    /// `torpedo` left the water (with a hit to show, or not).
    fn ended(&mut self, torpedo: UnitId, hit: Option<Hit>) {
        self.running.retain(|r| r.0 != torpedo);
        self.steam.retain(|&t| t != torpedo);
        self.aimed.retain(|a| a.0 != torpedo);
        self.passed.retain(|&t| t != torpedo);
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
        let torpedo = match self.follow.filter(|_| self.enabled) {
            Some(f) => f.torpedo,
            None if self.enabled && self.active.is_some() => UnitId(u32::MAX),
            None => return None,
        };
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

    /// The picture's blur radius (pixels) at simulation time `time`: the data's impact
    /// blur after a hit ([`ImpactShake::blur_px`]), else 0. The main blur's strength is a
    /// size in pixels, so the picture's `_width` does not scale it.
    pub fn blur(&self, time: f64, _width: u32) -> f32 {
        let hit_at = self
            .follow
            .and_then(|f| f.hit)
            .map(|h| h.at)
            .or_else(|| self.scripted_impact_start());
        match (hit_at, self.impact) {
            (Some(at), Some(s)) => s.blur_px(time - at),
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
        if self.active.is_some() && self.enabled {
            return self.scripted_camera(time, poses, origin, sea);
        }
        let f = self.follow.filter(|_| self.enabled)?;
        let fov = FOV_Y_DEG.to_radians();
        let local = |p: DVec3| -> Vec3 { (p - origin).as_vec3() };
        if let Some(h) = f.hit {
            let (eye, mut target) = hit_shot(h.position, h.heading, sea);
            if let Some(shake) = self.impact {
                let weights = Shake::weights(shake_seed(h.at, Some(f.torpedo)));
                target = shaken(eye, target, shake.swing(time - h.at, weights));
            }
            return Some(Camera::look_at(
                local(eye),
                local(target),
                fov,
                0.2,
                20_000.0,
            ));
        }
        let pose_of = |id: UnitId| opensh_sim::pose::pose_in(poses, id);
        let elapsed = time - f.launched;
        if elapsed < SHOTS[0].start_s
            && let Some(m) = f.mouth
            && let Some(boat) = pose_of(m.boat)
        {
            let (eye, target) = launch_shot(boat.position, boat.heading, m, sea);
            let target = self.launch_shaken(eye, target, time);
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
        let target = self.launch_shaken(eye, target, time);
        Some(Camera::look_at(
            local(eye),
            local(target),
            fov,
            0.1,
            20_000.0,
        ))
    }

    /// `target` swung by the launch shake at `time` while it lasts ([`LAUNCH_SHAKE`]).
    fn launch_shaken(&self, eye: DVec3, target: DVec3, time: f64) -> DVec3 {
        match self.launch_shake {
            Some((at, weights)) => shaken(eye, target, LAUNCH_SHAKE.swing(time - at, weights)),
            None => target,
        }
    }

    /// The launch shake's start, when one was raised for the present launch.
    pub fn launch_shake_start(&self) -> Option<f64> {
        self.launch_shake.map(|s| s.0)
    }
}

/// The look from `eye` at `target` turned by `yaw` about the vertical and `pitch` about
/// the look's side axis (radians): the shaken look-at point.
fn shaken(eye: DVec3, target: DVec3, (yaw, pitch): (f64, f64)) -> DVec3 {
    if yaw == 0.0 && pitch == 0.0 {
        return target;
    }
    let look = target - eye;
    let side = look.cross(DVec3::Y).normalize_or_zero();
    eye + glam::DQuat::from_axis_angle(DVec3::Y, yaw)
        * (glam::DQuat::from_axis_angle(side, pitch) * look)
}

/// The seed of a shake's per-axis weights: the time it started (in milliseconds of
/// simulation time) and the torpedo it belongs to.
fn shake_seed(at: f64, torpedo: Option<UnitId>) -> u64 {
    let ms = (at.max(0.0) * 1000.0).round() as u64;
    ms ^ torpedo.map_or(0, |t| u64::from(t.0) << 40)
}

#[cfg(test)]
mod tests;
