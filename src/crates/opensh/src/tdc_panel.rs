//! The attack station's notepad and TDC panel (manual: `notes/manual/attack-stations.md`,
//! `notes/manual/torpedo-attacks.md`; simulation side: `documentation/simulation/tdc.md`, "TDC").
//!
//! - [`AttackUi`]: the client-side state of the attack stations: the notepad (identified
//!   ship and mast height, measured range, AOB and speed), the stadimeter, the speed clock and
//!   the recognition manual.
//! - [`AttackAction`]: everything the player does there (window buttons and keys, `tdc …`
//!   script orders); [`AttackUi::apply`] turns one into TDC commands for the simulation.
//! - [`draw_panel`]: the notepad, the TDC's dials (as text), per-tube solutions with gyro
//!   angle, run time and a valid flag, salvo and spread, LOCK and FIRE; it returns the
//!   clickable [`Button`]s. A plain readable stand-in for the art-styled panel of ADR 0008.

use std::f64::consts::PI;

use opensh_render::overlay::{GLYPH, OverlayCanvas};
use opensh_sim::snapshot::PlayerView;
use opensh_sim::tdc::{MAX_SPREAD, Pistol, Solution, TdcView, notepad, solve};
use opensh_sim::weapons::GuidanceKind;
use opensh_sim::weapons::run::wrap_angle;
use opensh_sim::{Command, Snapshot, TdcCommand, UnitId};

use crate::controls::{FireControl, Instruments, TORPEDO_DEPTH_RANGE, tdc_fire_commands};
use crate::periscope::{self, stadimeter_range};
use crate::recognition_ui::RecognitionBook;
use crate::session::{MS_TO_KNOTS, periscope_depth};

/// Speed settings the panel cycles through until the simulation publishes the torpedo's
/// table (steam torpedoes have three).
pub const SPEED_SETTINGS: usize = 3;
/// Shortest speed-clock interval in seconds.
const MIN_CLOCK_SECONDS: f64 = 5.0;
/// Panel width in characters.
const PANEL_COLUMNS: i32 = 36;

const PANEL: [u8; 4] = [10, 14, 20, 205];
const TEXT: [u8; 4] = [235, 235, 235, 255];
const DIM: [u8; 4] = [160, 170, 180, 255];
const TITLE: [u8; 4] = [130, 190, 255, 255];
const GOOD: [u8; 4] = [110, 230, 120, 255];
const WARN: [u8; 4] = [255, 170, 60, 255];
const BUTTON: [u8; 4] = [50, 62, 80, 235];
const BUTTON_EDGE: [u8; 4] = [150, 165, 185, 255];
const FIRE: [u8; 4] = [170, 30, 25, 240];

/// What the player does at the attack stations.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum AttackAction {
    /// Lock the TDC on the target under the crosshair (in the external view: the nearest).
    Lock,
    /// Unlock.
    Unlock,
    /// Lock, or unlock if locked.
    ToggleLock,
    /// Notepad range (metres).
    SetRange(f64),
    /// Change the notepad range (metres).
    StepRange(f64),
    /// Notepad AOB (radians, positive = starboard).
    SetAob(f64),
    /// Change the AOB's size (radians, keeps the side).
    StepAob(f64),
    /// Swap the AOB between port and starboard.
    FlipAobSide,
    /// Notepad target speed (m/s).
    SetSpeed(f64),
    /// Change the notepad speed (m/s).
    StepSpeed(f64),
    /// Notepad mast height (metres), as if read from the manual.
    SetMast(f64),
    /// Start the stadimeter (window: the line follows the mouse).
    StadimeterStart,
    /// Stop the stadimeter without a measurement.
    StadimeterCancel,
    /// Stadimeter measurement: the masthead angle (radians) above the waterline at the
    /// crosshair; `None` = a perfect measurement of the target (scripts).
    Stadimeter(Option<f64>),
    /// Speed clock: first press takes a sighting, the second gives speed and AOB.
    Clock,
    /// The card's tick: with assisted targeting the crew's estimate of the card's ship
    /// (locked, else under the crosshair) goes to the TDC (`TdcCommand::Estimate`); under
    /// manual targeting, or with no ship on the card, the notepad's range, AOB and speed
    /// (and the optic bearing).
    Send,
    /// Clear the notepad's data and reset the TDC (manual: the X).
    Reset,
    /// Fire along the TDC's solution.
    Fire,
    /// Select a tube (0-based).
    Tube(u8),
    /// Single shot (false) or salvo (true).
    Salvo(bool),
    /// Add a tube to the salvo or take it out.
    ToggleSalvoTube(u8),
    /// Salvo tubes as a mask (bit n = tube n); salvo mode on (off for an empty mask).
    SalvoTubes(u16),
    /// Salvo spread (radians).
    SetSpread(f64),
    /// Change the spread (radians).
    StepSpread(f64),
    /// Torpedo running depth (metres).
    SetDepth(f64),
    /// Change the running depth (metres).
    StepDepth(f64),
    /// Next torpedo speed setting.
    NextSpeedSetting,
    /// Swap the pistol between impact and magnetic.
    TogglePistol,
    /// Pattern torpedoes: change the straight run (metres; from automatic: from 1000 m).
    StepStraightRun(f64),
    /// Pattern torpedoes: automatic straight run (the solution's run distance).
    StraightRunAuto,
    /// Pattern torpedoes: change the leg (metres; FaT legs snap to the class's legs).
    StepLeg(f64),
    /// Pattern torpedoes: the class's leg.
    LegAuto,
    /// Pattern torpedoes: first turn / leg to port or starboard.
    TogglePatternSide,
    /// LuT: change the second gyro angle (radians, ±180°).
    StepSecondGyro(f64),
    /// LuT: change the pattern angle (radians, 0–180°).
    StepPatternAngle(f64),
    /// Open or close the recognition manual.
    BookOpen(bool),
    /// Open the manual if closed, else close it.
    BookToggle,
    /// Turn pages.
    BookTurn(i32),
    /// Open a page (0-based).
    BookPage(usize),
    /// Identify the target as the open page's class (mast height to the notepad).
    Identify,
    /// Open (true) or close the selected tube's door (`Q` / `W`): the weapons officer's
    /// report (observed: "Opening tube 1!"); the doors open by themselves on firing (the
    /// data's `auto_open`), so nothing else changes.
    TubeDoor(bool),
    /// Show (`Some(true)`), hide or toggle (`None`) the weapons screen (`I`).
    WeaponsScreen(Option<bool>),
    /// The weapons screen's torpedo card: a `[TORPEDO_TYPEn]` index, `None` closes it.
    TorpedoCard(Option<u8>),
}

impl AttackAction {
    /// The coarse version of a step (Shift + click).
    pub fn coarse(self) -> Self {
        match self {
            Self::StepRange(d) => Self::StepRange(d * 10.0),
            Self::StepAob(d) => Self::StepAob(d * 3.0),
            Self::StepSpeed(d) => Self::StepSpeed(d * 4.0),
            Self::StepSpread(d) => Self::StepSpread(d * 5.0),
            Self::StepDepth(d) => Self::StepDepth(d * 5.0),
            Self::StepStraightRun(d) => Self::StepStraightRun(d * 10.0),
            Self::StepLeg(d) => Self::StepLeg(d * 10.0),
            Self::StepSecondGyro(d) => Self::StepSecondGyro(d * 6.0),
            Self::StepPatternAngle(d) => Self::StepPatternAngle(d * 6.0),
            other => other,
        }
    }
}

/// A clickable panel button (pixels, top-left origin).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Button {
    /// Left.
    pub x: i32,
    /// Top.
    pub y: i32,
    /// Width.
    pub w: i32,
    /// Height.
    pub h: i32,
    /// What it does.
    pub action: AttackAction,
}

/// The button under (`x`, `y`), the last drawn on top.
pub fn hit(buttons: &[Button], x: f64, y: f64) -> Option<AttackAction> {
    buttons
        .iter()
        .rev()
        .find(|b| {
            x >= f64::from(b.x)
                && y >= f64::from(b.y)
                && x < f64::from(b.x + b.w)
                && y < f64::from(b.y + b.h)
        })
        .map(|b| b.action)
}

/// A timed sighting for the speed clock (`opensh_sim::tdc::notepad::Fix`).
type Sighting = notepad::Fix;

/// The notepad: what the player has measured.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Notepad {
    /// Identified class (recognition manual page).
    pub ship: Option<usize>,
    /// Mast height (metres).
    pub mast: Option<f64>,
    /// Range (metres).
    pub range: Option<f64>,
    /// Angle on bow (radians, positive = starboard).
    pub aob: Option<f64>,
    /// Target speed (m/s).
    pub speed: Option<f64>,
    clock: Option<Sighting>,
}

impl Notepad {
    /// The speed clock is running.
    pub fn clock_running(&self) -> bool {
        self.clock.is_some()
    }
}

/// The target card's figures ([`AttackUi::card`]); `None` shows a dash.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Card {
    /// The ship on the card.
    pub target: Option<UnitId>,
    /// Its class (the recognition manual's key), if known.
    pub class: Option<String>,
    /// Range (metres).
    pub range: Option<f64>,
    /// Angle on bow (radians, positive = starboard).
    pub aob: Option<f64>,
    /// Speed (m/s).
    pub speed: Option<f64>,
}

/// A held, live contact (not a torpedo).
fn live_contact(snap: &Snapshot, id: UnitId) -> bool {
    snap.contacts.iter().any(|c| c.target == id)
        && snap
            .units
            .get(id.index())
            .is_some_and(|u| u.alive && !u.removed)
}

/// The contact the lock would pick in this context.
fn pick<'a>(ctx: &AttackContext<'a>) -> Option<&'a opensh_sim::sensors::ContactView> {
    match ctx.pick {
        TargetPick::Crosshair(half) => {
            periscope::target_under_crosshair(ctx.snap, ctx.view_bearing, half)
        }
        TargetPick::Nearest => periscope::nearest_contact(ctx.snap),
    }
}

/// The crew's estimate of a contact from the boat (range m, AOB radians, speed m/s): the
/// snapshot's true values, as `TdcCommand::Estimate` takes them in the simulation.
pub fn estimate(snap: &Snapshot, target: UnitId) -> Option<(f64, f64, f64)> {
    let p = snap.player.as_ref()?;
    let own = snap.units.get(p.id.index())?;
    let t = snap.units.get(target.index())?;
    let rel =
        opensh_sim::tdc::solve::plane(t.position) - opensh_sim::tdc::solve::plane(own.position);
    let bearing = opensh_sim::tdc::solve::compass(rel);
    // Sternway reverses the true course.
    let course = t.heading + if t.speed < 0.0 { PI } else { 0.0 };
    Some((rel.length(), notepad::aob(bearing, course), t.speed.abs()))
}

/// How the lock picks its target.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TargetPick {
    /// Closest to the crosshair, within this half field (radians; any bearing if `None`).
    Crosshair(Option<f64>),
    /// Nearest by range.
    Nearest,
}

impl TargetPick {
    /// The pick of a view: in an optic the crosshair within half its field, else the
    /// nearest contact.
    pub fn of_view(view: &crate::view::View) -> TargetPick {
        match view.optic() {
            Some(o) => TargetPick::Crosshair(Some(o.field(view.magnification()) / 2.0)),
            None => TargetPick::Nearest,
        }
    }
}

/// What an action is relative to.
#[derive(Debug, Clone, Copy)]
pub struct AttackContext<'a> {
    /// Newest snapshot.
    pub snap: &'a Snapshot,
    /// Compass bearing of the aim (radians).
    pub view_bearing: f64,
    /// How the lock picks.
    pub pick: TargetPick,
}

/// The result of an action.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct AttackOutcome {
    /// Commands for the player's boat, in order.
    pub commands: Vec<Command>,
    /// A line for the event log.
    pub message: Option<String>,
    /// More lines for the event log after `message`, in order.
    pub more: Vec<String>,
    /// The contact a lock was requested on.
    pub locked: Option<UnitId>,
}

/// Client-side state of the attack stations.
#[derive(Debug, Default)]
pub struct AttackUi {
    /// The notepad.
    pub notepad: Notepad,
    /// The recognition manual.
    pub book: RecognitionBook,
    /// Stadimeter line elevation (radians above the aim) while measuring.
    pub stadimeter: Option<f64>,
    /// The weapons screen (`Page torpedo`) is shown.
    pub weapons_screen: bool,
    /// The torpedo type whose card the weapons screen shows.
    pub torpedo_card: Option<u8>,
    /// The last lock request (used until the snapshot shows the lock).
    target: Option<UnitId>,
}

fn aob_text(aob: f64) -> String {
    let side = if aob >= 0.0 { "S" } else { "P" };
    format!("{:.0} {side}", aob.abs().to_degrees())
}

fn range_text(m: f64) -> String {
    format!("{m:.0} m ({:.1} hm)", m / 100.0)
}

impl AttackUi {
    /// With a recognition manual.
    pub fn new(book: RecognitionBook) -> Self {
        Self {
            book,
            ..Self::default()
        }
    }

    /// The contact the TDC is (or was just asked to be) locked on.
    pub fn target(&self, snap: &Snapshot) -> Option<UnitId> {
        snap.player
            .as_ref()
            .and_then(|p| p.tdc)
            .and_then(|t| t.tdc.lock)
            .or(self.target)
    }

    /// The ship the target card is about: the lock (or the lock just asked for) while it
    /// is a live contact, else the one the lock would pick (under the crosshair). Observed
    /// by an agent playing the original stock game (2026-12-12): the card is filled as soon
    /// as the crosshair rests on a ship, before any lock.
    pub fn card_target(&self, ctx: &AttackContext<'_>) -> Option<UnitId> {
        let snap = ctx.snap;
        self.target(snap)
            .filter(|&t| live_contact(snap, t))
            .or_else(|| pick(ctx).map(|c| c.target))
    }

    /// The target card as the crew fills it (assisted targeting: the estimate of
    /// [`AttackUi::card_target`]) or as the player measured it (manual targeting: the
    /// notepad).
    pub fn card(&self, ctx: &AttackContext<'_>) -> Card {
        let snap = ctx.snap;
        let manual = snap
            .player
            .as_ref()
            .is_some_and(|p| p.realism.manual_targeting);
        if manual {
            return Card {
                target: self.target(snap),
                class: self
                    .notepad
                    .ship
                    .and_then(|i| self.book.get(i))
                    .map(|p| p.class.clone()),
                range: self.notepad.range,
                aob: self.notepad.aob,
                speed: self.notepad.speed,
            };
        }
        let Some(target) = self.card_target(ctx) else {
            return Card::default();
        };
        let Some((range, aob, speed)) = estimate(snap, target) else {
            return Card::default();
        };
        Card {
            target: Some(target),
            class: snap.units.get(target.index()).map(|u| u.class.clone()),
            range: Some(range),
            aob: Some(aob),
            speed: Some(speed),
        }
    }

    /// Applies an action: updates the notepad, the fire control and the book, and returns
    /// the TDC commands to send.
    pub fn apply(
        &mut self,
        action: AttackAction,
        ctx: &AttackContext<'_>,
        fire: &mut FireControl,
    ) -> AttackOutcome {
        let mut out = AttackOutcome::default();
        let snap = ctx.snap;
        let Some(player) = snap.player.as_ref() else {
            return out;
        };
        let tdc = player.tdc;
        let tdc_cmd = |c: TdcCommand| Command::Tdc(c);
        let estimate_of = (!player.realism.manual_targeting)
            .then(|| self.card_target(ctx))
            .flatten();
        let note = &mut self.notepad;
        match action {
            AttackAction::Lock | AttackAction::ToggleLock
                if action == AttackAction::Lock || tdc.and_then(|t| t.tdc.lock).is_none() =>
            {
                match pick(ctx) {
                    Some(c) => {
                        out.commands.push(tdc_cmd(TdcCommand::Lock(Some(c.target))));
                        out.locked = Some(c.target);
                        self.target = Some(c.target);
                    }
                    None => out.message = Some("No target in the crosshair".into()),
                }
            }
            AttackAction::Lock => {}
            AttackAction::Unlock | AttackAction::ToggleLock => {
                out.commands.push(tdc_cmd(TdcCommand::Lock(None)));
                self.target = None;
            }
            AttackAction::SetRange(r) => note.range = Some(r.max(0.0)),
            AttackAction::StepRange(d) => {
                note.range = Some((note.range.unwrap_or(0.0) + d).max(0.0))
            }
            AttackAction::SetAob(a) => note.aob = Some(wrap_angle(a)),
            AttackAction::StepAob(d) => {
                let a = note.aob.unwrap_or(0.0);
                let side = if a < 0.0 { -1.0 } else { 1.0 };
                note.aob = Some(side * (a.abs() + d).clamp(0.0, PI));
            }
            AttackAction::FlipAobSide => note.aob = note.aob.map(|a| -a),
            AttackAction::SetSpeed(s) => note.speed = Some(s.max(0.0)),
            AttackAction::StepSpeed(d) => {
                note.speed = Some((note.speed.unwrap_or(0.0) + d).max(0.0))
            }
            AttackAction::SetMast(m) => note.mast = (m > 0.0).then_some(m),
            AttackAction::StadimeterStart => self.stadimeter = Some(0.0),
            AttackAction::StadimeterCancel => self.stadimeter = None,
            AttackAction::Stadimeter(angle) => {
                self.stadimeter = None;
                let alpha = match angle {
                    Some(a) => Some(a),
                    None => self.perfect_masthead_angle(snap, ctx.view_bearing),
                };
                let note = &mut self.notepad;
                out.message = Some(match (note.mast, alpha) {
                    (None, _) => "Identify the target first (recognition manual)".into(),
                    (_, None) => "No target for the stadimeter".into(),
                    (Some(mast), Some(alpha)) => match stadimeter_range(mast, alpha) {
                        Some(r) => {
                            note.range = Some(r);
                            format!("Stadimeter: range {}", range_text(r))
                        }
                        None => "Stadimeter: put the line above the waterline".into(),
                    },
                });
            }
            AttackAction::Clock => {
                out.message = Some(self.clock(snap, ctx.view_bearing));
            }
            AttackAction::Send => {
                if tdc.is_none() {
                    out.message = Some("No TDC on this boat".into());
                } else if let Some(target) = estimate_of {
                    out.commands.push(tdc_cmd(TdcCommand::Estimate(target)));
                    out.message = Some("Target data sent to the TDC".into());
                } else {
                    if tdc.is_some_and(|t| t.tdc.lock.is_none()) {
                        out.commands
                            .push(tdc_cmd(TdcCommand::Bearing(ctx.view_bearing)));
                    }
                    if let Some(r) = note.range {
                        out.commands.push(tdc_cmd(TdcCommand::Range(r)));
                    }
                    if let Some(a) = note.aob {
                        out.commands.push(tdc_cmd(TdcCommand::AngleOnBow(a)));
                    }
                    if let Some(s) = note.speed {
                        out.commands.push(tdc_cmd(TdcCommand::TargetSpeed(s)));
                    }
                    out.message = Some("Target data sent to the TDC".into());
                }
            }
            AttackAction::Reset => {
                *note = Notepad {
                    ship: note.ship,
                    mast: note.mast,
                    ..Notepad::default()
                };
                self.target = None;
                out.commands.push(tdc_cmd(TdcCommand::Reset));
            }
            AttackAction::Fire => {
                if let Some(boat) = snap.units.get(player.id.index()) {
                    let at = Instruments {
                        player,
                        heading: boat.heading,
                        depth: player.keel_depth,
                        periscope_depth: periscope_depth(player),
                        view_bearing: ctx.view_bearing,
                    };
                    out.commands = tdc_fire_commands(&at, fire);
                }
            }
            AttackAction::TubeDoor(open) => {
                // Every tube of the salvo selection at once, each with its line (the owner,
                // 2026-12-13, screenshots); the doors move in the simulation
                // (`weapons::DOOR_SECONDS`) and the model's doors follow them. Below the
                // launch depth the simulation refuses an opening and says so itself.
                let selected = tdc.map_or(fire.tube, |t| t.tdc.tube);
                let tubes = door_tubes(tdc.map(|t| (t.tdc.salvo, t.tdc.salvo_tubes)), selected);
                let limit = player.depths.torpedo_launch;
                let refused = open && limit > 0.0 && player.keel_depth > limit;
                let mut lines = Vec::new();
                for tube in tubes
                    .into_iter()
                    .filter(|&t| player.tubes.is_empty() || usize::from(t) < player.tubes.len())
                {
                    out.commands.push(Command::Weapons(
                        opensh_sim::weapons::WeaponsCommand::TubeDoor { tube, open },
                    ));
                    let n = tube + 1;
                    lines.push(if open {
                        format!("WE: Opening tube {n}!")
                    } else {
                        format!("WE: Closing tube {n}!")
                    });
                }
                if !refused && !lines.is_empty() {
                    out.message = Some(lines.remove(0));
                    out.more = lines;
                }
            }
            AttackAction::WeaponsScreen(show) => {
                self.weapons_screen = show.unwrap_or(!self.weapons_screen);
                if !self.weapons_screen {
                    self.torpedo_card = None;
                }
            }
            AttackAction::TorpedoCard(t) => self.torpedo_card = t,
            AttackAction::Tube(t) => {
                fire.tube = t;
                out.commands.push(tdc_cmd(TdcCommand::Tube(t)));
            }
            AttackAction::Salvo(on) => {
                out.commands.push(tdc_cmd(TdcCommand::Salvo(on)));
                if on && tdc.is_some_and(|t| t.tdc.salvo_tubes == 0) {
                    out.commands
                        .push(tdc_cmd(TdcCommand::SalvoTubes(1 << fire.tube.min(15))));
                }
            }
            AttackAction::ToggleSalvoTube(t) => {
                let mask = tdc.map_or(0, |t| t.tdc.salvo_tubes) ^ (1 << t.min(15));
                out.commands.push(tdc_cmd(TdcCommand::SalvoTubes(mask)));
            }
            AttackAction::SalvoTubes(mask) => {
                out.commands.push(tdc_cmd(TdcCommand::SalvoTubes(mask)));
                out.commands.push(tdc_cmd(TdcCommand::Salvo(mask != 0)));
            }
            AttackAction::SetSpread(s) => {
                out.commands
                    .push(tdc_cmd(TdcCommand::Spread(s.clamp(0.0, MAX_SPREAD))));
            }
            AttackAction::StepSpread(d) => {
                let s = tdc.map_or(0.0, |t| t.tdc.spread) + d;
                out.commands
                    .push(tdc_cmd(TdcCommand::Spread(s.clamp(0.0, MAX_SPREAD))));
            }
            AttackAction::SetDepth(d) => {
                fire.depth = d.clamp(TORPEDO_DEPTH_RANGE.0, TORPEDO_DEPTH_RANGE.1);
                out.commands.push(tdc_cmd(TdcCommand::Depth(fire.depth)));
            }
            AttackAction::StepDepth(d) => {
                fire.change_depth(d);
                out.commands.push(tdc_cmd(TdcCommand::Depth(fire.depth)));
            }
            AttackAction::NextSpeedSetting => {
                fire.next_speed(SPEED_SETTINGS);
                out.commands
                    .push(tdc_cmd(TdcCommand::SpeedSetting(fire.speed)));
            }
            AttackAction::StepStraightRun(d) => {
                let run = tdc
                    .and_then(|t| t.tdc.pattern.straight_run)
                    .unwrap_or(1000.0 - d);
                out.commands
                    .push(tdc_cmd(TdcCommand::StraightRun(Some((run + d).max(0.0)))));
            }
            AttackAction::StraightRunAuto => {
                out.commands.push(tdc_cmd(TdcCommand::StraightRun(None)));
            }
            AttackAction::StepLeg(d) => {
                let leg = tdc.and_then(|t| t.tdc.pattern.leg).unwrap_or(800.0 - d);
                out.commands
                    .push(tdc_cmd(TdcCommand::PatternLeg(Some((leg + d).max(1.0)))));
            }
            AttackAction::LegAuto => out.commands.push(tdc_cmd(TdcCommand::PatternLeg(None))),
            AttackAction::TogglePatternSide => {
                let starboard = tdc.is_none_or(|t| t.tdc.pattern.starboard);
                out.commands
                    .push(tdc_cmd(TdcCommand::PatternStarboard(!starboard)));
            }
            AttackAction::StepSecondGyro(d) => {
                let g = tdc.map_or(0.0, |t| t.tdc.pattern.second_gyro) + d;
                out.commands
                    .push(tdc_cmd(TdcCommand::SecondGyro(wrap_angle(g))));
            }
            AttackAction::StepPatternAngle(d) => {
                let a = tdc.map_or(0.0, |t| t.tdc.pattern.angle) + d;
                out.commands
                    .push(tdc_cmd(TdcCommand::PatternAngle(a.clamp(0.0, PI))));
            }
            AttackAction::TogglePistol => {
                let next = match tdc.map(|t| t.tdc.pistol) {
                    Some(Pistol::Impact) => Pistol::Magnetic,
                    _ => Pistol::Impact,
                };
                out.commands.push(tdc_cmd(TdcCommand::Pistol(next)));
            }
            AttackAction::BookOpen(open) => self.book.open = open,
            AttackAction::BookToggle => self.book.open = !self.book.open,
            AttackAction::BookTurn(d) => self.book.turn(d),
            AttackAction::BookPage(p) => {
                if p < self.book.len() {
                    self.book.page = p;
                }
            }
            AttackAction::Identify => {
                out.message = Some(match self.book.current() {
                    Some(page) => {
                        let note = &mut self.notepad;
                        note.ship = Some(self.book.page);
                        note.mast = Some(page.mast);
                        format!(
                            "Identified as {}: mast {:.1} m, draught {:.1} m",
                            page.class, page.mast, page.draught
                        )
                    }
                    None => "The recognition manual is empty".into(),
                });
            }
        }
        out
    }

    /// The masthead angle of the target as a perfect stadimeter reading: the target's true
    /// mast height (from its class's manual page) at its true range.
    fn perfect_masthead_angle(&self, snap: &Snapshot, view_bearing: f64) -> Option<f64> {
        let id = self.target(snap).or_else(|| {
            periscope::target_under_crosshair(snap, view_bearing, None).map(|c| c.target)
        })?;
        let contact = snap.contacts.iter().find(|c| c.target == id)?;
        let unit = snap.units.get(id.index())?;
        let page = self.book.get(self.book.find(&unit.class)?)?;
        Some(periscope::masthead_angle(page.mast, contact.range))
    }

    /// One press of the speed clock.
    fn clock(&mut self, snap: &Snapshot, view_bearing: f64) -> String {
        let Some(boat) = snap
            .player
            .as_ref()
            .and_then(|p| snap.units.get(p.id.index()))
        else {
            return "No boat".into();
        };
        let Some(range) = self.notepad.range else {
            return "Speed clock: measure the range first".into();
        };
        let bearing = snap
            .player
            .as_ref()
            .and_then(|p| p.tdc)
            .filter(|t| t.tdc.lock.is_some())
            .map_or(view_bearing, |t| t.tdc.bearing);
        let now = Sighting {
            time: snap.tick.seconds(),
            bearing,
            range,
            own: solve::plane(boat.position),
        };
        let Some(first) = self.notepad.clock.take() else {
            self.notepad.clock = Some(now);
            return "Speed clock started".into();
        };
        let dt = now.time - first.time;
        let Some((speed, course)) = notepad::track_from_fixes(&first, &now, MIN_CLOCK_SECONDS)
        else {
            self.notepad.clock = Some(first);
            return "Speed clock: wait longer before stopping".into();
        };
        let aob = notepad::aob(bearing, course);
        self.notepad.speed = Some(speed);
        self.notepad.aob = Some(aob);
        format!(
            "Speed clock: {:.1} kn, AOB {} over {dt:.0} s",
            speed * MS_TO_KNOTS,
            aob_text(aob)
        )
    }
}

/// Draws one button with a frame; returns it.
pub fn draw_button(
    c: &mut OverlayCanvas,
    x: i32,
    y: i32,
    label: &str,
    action: AttackAction,
    scale: u32,
) -> Button {
    let g = (GLYPH * scale) as i32;
    let w = OverlayCanvas::text_width(label, scale) as i32 + g;
    let h = g + 6 * scale as i32;
    let fill = if action == AttackAction::Fire {
        FIRE
    } else {
        BUTTON
    };
    c.fill_rect(x, y, w as u32, h as u32, BUTTON_EDGE);
    c.fill_rect(x + 1, y + 1, (w - 2) as u32, (h - 2) as u32, fill);
    c.text(x + g / 2, y + 3 * scale as i32, label, TEXT, scale);
    Button { x, y, w, h, action }
}

/// What the panel shows.
#[derive(Debug, Clone, Copy)]
pub struct PanelInput<'a> {
    /// Newest snapshot.
    pub snap: &'a Snapshot,
    /// Attack station state.
    pub attack: &'a AttackUi,
    /// Torpedo settings.
    pub fire: &'a FireControl,
}

/// Width of the panel in pixels at a glyph scale.
pub fn panel_width(scale: u32) -> i32 {
    PANEL_COLUMNS * (GLYPH * scale) as i32 + 12 * scale as i32
}

/// Writes rows into the panel.
struct Writer<'c> {
    c: &'c mut OverlayCanvas,
    x: i32,
    y: i32,
    w: i32,
    scale: u32,
    buttons: Vec<Button>,
}

impl Writer<'_> {
    fn line_h(&self) -> i32 {
        (GLYPH * self.scale) as i32 + 9 * self.scale as i32
    }

    fn text(&mut self, text: &str, color: [u8; 4]) {
        let pad = 6 * self.scale as i32;
        self.c.text(self.x + pad, self.y, text, color, self.scale);
    }

    /// Buttons right-aligned on the current row.
    fn buttons_right(&mut self, list: &[(&str, AttackAction)]) {
        let pad = 6 * self.scale as i32;
        let g = (GLYPH * self.scale) as i32;
        let total: i32 = list
            .iter()
            .map(|(l, _)| OverlayCanvas::text_width(l, self.scale) as i32 + g + 2)
            .sum();
        let mut bx = self.x + self.w - pad - total;
        for (label, action) in list {
            let b = draw_button(
                self.c,
                bx,
                self.y - 3 * self.scale as i32,
                label,
                *action,
                self.scale,
            );
            bx += b.w + 2;
            self.buttons.push(b);
        }
    }

    /// A row of buttons from the left.
    fn buttons_left(&mut self, list: &[(&str, AttackAction)]) {
        let pad = 6 * self.scale as i32;
        let mut bx = self.x + pad;
        for (label, action) in list {
            let b = draw_button(
                self.c,
                bx,
                self.y - 3 * self.scale as i32,
                label,
                *action,
                self.scale,
            );
            bx += b.w + 3 * self.scale as i32;
            self.buttons.push(b);
        }
    }

    fn next(&mut self) {
        self.y += self.line_h();
    }
}

fn roman(n: u8) -> &'static str {
    const R: [&str; 10] = ["I", "II", "III", "IV", "V", "VI", "VII", "VIII", "IX", "X"];
    R.get(n as usize).copied().unwrap_or("?")
}

/// The validity word of a solution.
pub fn solution_flag(s: &Solution) -> (&'static str, bool) {
    match (s.gyro_ok, s.range_ok) {
        (true, true) => ("VALID", true),
        (false, _) => ("GYRO LIMIT", false),
        (true, false) => ("OUT OF RANGE", false),
    }
}

/// Per-tube solution rows: (tube, text, valid). Each tube shows its own solution from the
/// snapshot (`TubeView::solution`: its own mouth, facing and torpedo); without one, tubes
/// that fire the same way with the same torpedo as the TDC's reference tube share its
/// solution. A salvo adds its fan offset.
pub fn tube_rows(player: &PlayerView, t: &TdcView, fire: &FireControl) -> Vec<(u8, String, bool)> {
    let salvo_tubes: Vec<u8> = if t.tdc.salvo {
        t.tdc.firing_tubes(player.tubes.len())
    } else {
        Vec::new()
    };
    let reference = if t.tdc.salvo {
        salvo_tubes.first().copied()
    } else {
        Some(t.tdc.tube)
    };
    let reference = reference.and_then(|r| player.tubes.get(r as usize));
    player
        .tubes
        .iter()
        .map(|tube| {
            let mark = if !t.tdc.salvo && tube.index == fire.tube {
                ">"
            } else if salvo_tubes.contains(&tube.index) {
                "*"
            } else {
                " "
            };
            let name = tube
                .loaded
                .as_deref()
                .map_or("-".to_string(), |n| n.chars().take(7).collect());
            let head = format!(
                "{mark}{:<4}{}",
                roman(tube.index),
                if tube.stern { "S" } else { "B" }
            );
            if tube.reload_stopped {
                return (
                    tube.index,
                    format!("{head} reload stopped ({:.0} s)", tube.reload_seconds),
                    false,
                );
            }
            if tube.reload_seconds > 0.0 {
                return (
                    tube.index,
                    format!("{head} reload {:.0} s", tube.reload_seconds),
                    false,
                );
            }
            if tube.loaded.is_none() {
                return (tube.index, format!("{head} empty"), false);
            }
            let same = reference.is_some_and(|r| r.stern == tube.stern && r.loaded == tube.loaded);
            let solution = tube.solution.or(t.solution.filter(|_| same));
            match solution {
                Some(s) => {
                    let offset = salvo_offset(t, &salvo_tubes, tube.index);
                    let (flag, ok) = solution_flag(&s);
                    (
                        tube.index,
                        format!(
                            "{head} {name:<7} {:+6.1} {:>4.0}s {flag}",
                            wrap_angle(s.gyro + offset).to_degrees(),
                            s.run_time
                        ),
                        ok,
                    )
                }
                None if same || tube.torpedo_speed.is_some() => {
                    (tube.index, format!("{head} {name:<7} no solution"), false)
                }
                None => (
                    tube.index,
                    format!("{head} {name:<7} select to solve"),
                    false,
                ),
            }
        })
        .collect()
}

/// The fan offset of a salvo tube (as the simulation fires it).
fn salvo_offset(t: &TdcView, salvo: &[u8], tube: u8) -> f64 {
    let n = salvo.len();
    match salvo.iter().position(|&s| s == tube) {
        Some(i) if n > 1 => t.tdc.spread * (i as f64 / (n - 1) as f64 - 0.5),
        _ => 0.0,
    }
}

/// Draws the notepad and TDC panel with its right edge at `right`, top at `top`; returns
/// its buttons.
pub fn draw_panel(
    c: &mut OverlayCanvas,
    input: &PanelInput<'_>,
    right: i32,
    top: i32,
    scale: u32,
) -> Vec<Button> {
    let w = panel_width(scale);
    let x = right - w;
    let snap = input.snap;
    let note = &input.attack.notepad;
    let Some(player) = snap.player.as_ref() else {
        return Vec::new();
    };
    // Height is known after writing; draw the background first with a generous estimate.
    let rows = 23 + player.tubes.len() as i32;
    let line = (GLYPH * scale) as i32 + 9 * scale as i32;
    let h = rows * line + 12 * scale as i32;
    c.fill_rect(x, top, w as u32, h as u32, PANEL);
    let mut wr = Writer {
        c,
        x,
        y: top + 8 * scale as i32,
        w,
        scale,
        buttons: Vec::new(),
    };

    // Notepad.
    wr.text("NOTEPAD", TITLE);
    wr.buttons_right(&[("Manual", AttackAction::BookToggle)]);
    wr.next();
    let ship = match (note.ship.and_then(|i| input.attack.book.get(i)), note.mast) {
        (Some(p), Some(m)) => format!("Ship  {} (mast {m:.1} m)", p.class),
        (None, Some(m)) => format!("Ship  ? (mast {m:.1} m)"),
        _ => "Ship  -".to_string(),
    };
    wr.text(&ship, TEXT);
    wr.next();
    let r = note.range.map_or("-".into(), range_text);
    wr.text(&format!("Range {r}"), TEXT);
    wr.buttons_right(&[
        ("-", AttackAction::StepRange(-100.0)),
        ("+", AttackAction::StepRange(100.0)),
    ]);
    wr.next();
    let a = note.aob.map_or("-".into(), aob_text);
    wr.text(&format!("AOB   {a}"), TEXT);
    wr.buttons_right(&[
        ("-", AttackAction::StepAob(-5f64.to_radians())),
        ("+", AttackAction::StepAob(5f64.to_radians())),
        ("P/S", AttackAction::FlipAobSide),
    ]);
    wr.next();
    let s = note
        .speed
        .map_or("-".into(), |s| format!("{:.1} kn", s * MS_TO_KNOTS));
    wr.text(&format!("Speed {s}"), TEXT);
    wr.buttons_right(&[
        ("-", AttackAction::StepSpeed(-0.5 / MS_TO_KNOTS)),
        ("+", AttackAction::StepSpeed(0.5 / MS_TO_KNOTS)),
    ]);
    wr.next();
    let clock = if note.clock_running() {
        "Stop"
    } else {
        "Clock"
    };
    wr.buttons_left(&[
        ("Stadi", AttackAction::StadimeterStart),
        (clock, AttackAction::Clock),
        ("Send", AttackAction::Send),
        ("X", AttackAction::Reset),
    ]);
    wr.next();
    wr.next();

    // TDC.
    let Some(t) = player.tdc else {
        wr.text("No TDC on this boat", DIM);
        return wr.buttons;
    };
    let lock = t
        .tdc
        .lock
        .and_then(|id| snap.units.get(id.index()))
        .map_or("no lock".to_string(), |u| format!("lock {}", u.name));
    wr.text(&format!("TDC  {lock}"), TITLE);
    wr.next();
    wr.text(
        &format!(
            "Brg {:05.1}  Rng {:.1} hm",
            t.tdc.bearing.to_degrees().rem_euclid(360.0),
            t.tdc.range / 100.0
        ),
        TEXT,
    );
    wr.next();
    wr.text(
        &format!(
            "AOB {}  Spd {:.1} kn",
            aob_text(t.aob),
            t.tdc.target_speed * MS_TO_KNOTS
        ),
        TEXT,
    );
    wr.next();
    let torpedo = t
        .torpedo_speed
        .map_or("-".to_string(), |v| format!("{:.0} kn", v * MS_TO_KNOTS));
    wr.text(
        &format!(
            "Torp {torpedo} set {}  Dp {:.0} m",
            input.fire.speed + 1,
            t.tdc.depth
        ),
        TEXT,
    );
    wr.next();
    wr.buttons_left(&[
        ("Spd", AttackAction::NextSpeedSetting),
        ("Dp-", AttackAction::StepDepth(-1.0)),
        ("Dp+", AttackAction::StepDepth(1.0)),
        (
            if t.tdc.pistol == Pistol::Impact {
                "Pistol I"
            } else {
                "Pistol M"
            },
            AttackAction::TogglePistol,
        ),
    ]);
    wr.next();
    wr.text(
        &format!(
            "{}  spread {:.0} deg",
            if t.tdc.salvo { "SALVO" } else { "SINGLE" },
            t.tdc.spread.to_degrees()
        ),
        TEXT,
    );
    wr.buttons_right(&[
        ("S/S", AttackAction::Salvo(!t.tdc.salvo)),
        ("-", AttackAction::StepSpread(-1f64.to_radians())),
        ("+", AttackAction::StepSpread(1f64.to_radians())),
    ]);
    wr.next();

    // Pattern dials: only while a FaT or LuT torpedo is loaded (the LuT row for LuT only).
    let guidance = |g: GuidanceKind| player.tubes.iter().any(|t| t.guidance == Some(g));
    let (fat, lut) = (guidance(GuidanceKind::Fat), guidance(GuidanceKind::Lut));
    let p = t.tdc.pattern;
    if fat || lut {
        let run = p
            .straight_run
            .map_or("auto".to_string(), |r| format!("{r:.0} m"));
        let leg = p.leg.map_or("auto".to_string(), |l| format!("{l:.0} m"));
        wr.text(
            &format!(
                "FaT/LuT run {run} leg {leg} {}",
                if p.starboard { "S" } else { "P" }
            ),
            DIM,
        );
        wr.next();
        wr.buttons_left(&[
            ("R-", AttackAction::StepStraightRun(-100.0)),
            ("R+", AttackAction::StepStraightRun(100.0)),
            ("RA", AttackAction::StraightRunAuto),
            ("L-", AttackAction::StepLeg(-100.0)),
            ("L+", AttackAction::StepLeg(100.0)),
            ("LA", AttackAction::LegAuto),
            ("P/S", AttackAction::TogglePatternSide),
        ]);
        wr.next();
    }
    if lut {
        wr.text(
            &format!(
                "LuT gyro2 {:+.0}  angle {:.0}",
                p.second_gyro.to_degrees(),
                p.angle.to_degrees()
            ),
            DIM,
        );
        wr.buttons_right(&[
            ("G-", AttackAction::StepSecondGyro(-5f64.to_radians())),
            ("G+", AttackAction::StepSecondGyro(5f64.to_radians())),
            ("A-", AttackAction::StepPatternAngle(-5f64.to_radians())),
            ("A+", AttackAction::StepPatternAngle(5f64.to_radians())),
        ]);
        wr.next();
    }
    // Tubes: click selects (single) or adds/removes (salvo).
    wr.text("TUBE     TORPEDO  GYRO  TIME", DIM);
    wr.next();
    for (index, text, ok) in tube_rows(player, &t, input.fire) {
        let color = if ok { GOOD } else { TEXT };
        let row_y = wr.y - 3 * scale as i32;
        wr.text(&text, color);
        wr.buttons.push(Button {
            x,
            y: row_y,
            w,
            h: line,
            action: if t.tdc.salvo {
                AttackAction::ToggleSalvoTube(index)
            } else {
                AttackAction::Tube(index)
            },
        });
        wr.next();
    }
    // Solution summary of the reference tube (the gyro angle indicator).
    let summary = match t.solution {
        Some(s) => {
            let (flag, ok) = solution_flag(&s);
            (
                format!(
                    "GYRO {:+06.1}  T {:.0} s  {flag}",
                    s.gyro.to_degrees(),
                    s.run_time
                ),
                if ok { GOOD } else { WARN },
            )
        }
        None if t.torpedo_speed.is_none() => ("GYRO ---  tube not ready".into(), WARN),
        None => ("GYRO ---  no solution".into(), WARN),
    };
    wr.text(&summary.0, summary.1);
    wr.next();
    if player.salvo_pending > 0 {
        wr.text(
            &format!("SALVO IN PROGRESS ({} to go)", player.salvo_pending),
            WARN,
        );
        wr.next();
    }
    let locked = t.tdc.lock.is_some();
    wr.buttons_left(&[
        (
            if locked { "UNLOCK" } else { "LOCK" },
            AttackAction::ToggleLock,
        ),
        ("FIRE", AttackAction::Fire),
    ]);
    wr.next();
    wr.buttons
}

/// The tubes a door order (`Q` / `W`) works: every tube of the salvo selection in tube
/// order when salvo mode is on with tubes picked (`salvo`: the TDC's switch and mask), else
/// the selected tube.
fn door_tubes(salvo: Option<(bool, u16)>, selected: u8) -> Vec<u8> {
    match salvo {
        Some((true, mask)) if mask != 0 => (0..16).filter(|t| mask & (1 << t) != 0).collect(),
        _ => vec![selected],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::DVec2;
    use opensh_sim::tdc::Tdc;
    use opensh_sim::weapons::TubeView;

    fn snapshot(tdc: Option<TdcView>) -> Snapshot {
        Snapshot {
            player: Some(PlayerView {
                tdc,
                tubes: (0..5)
                    .map(|i| TubeView {
                        index: i,
                        stern: i == 4,
                        loaded: Some("G7a".into()),
                        reload_seconds: 0.0,
                        ..TubeView::default()
                    })
                    .collect(),
                ..PlayerView::default()
            }),
            ..Snapshot::capture(&opensh_sim::SimState::new(0))
        }
    }

    fn view() -> TdcView {
        TdcView {
            tdc: Tdc::default(),
            aob: 0.0,
            solution: Some(Solution {
                course: 0.2,
                gyro: 0.2,
                run_distance: 1000.0,
                run_time: 50.0,
                hit: DVec2::ZERO,
                gyro_ok: true,
                range_ok: true,
            }),
            torpedo_speed: Some(20.0),
        }
    }

    #[test]
    fn a_door_order_works_every_tube_of_the_salvo() {
        use opensh_sim::weapons::WeaponsCommand;
        let doors = |out: &AttackOutcome| -> Vec<(u8, bool)> {
            out.commands
                .iter()
                .filter_map(|c| match c {
                    Command::Weapons(WeaponsCommand::TubeDoor { tube, open }) => {
                        Some((*tube, *open))
                    }
                    _ => None,
                })
                .collect()
        };
        let mut v = view();
        v.tdc.tube = 2;
        // One tube: the selected one.
        let snap = snapshot(Some(v));
        let ctx = AttackContext {
            snap: &snap,
            view_bearing: 0.0,
            pick: TargetPick::Crosshair(None),
        };
        let mut fire = FireControl::default();
        let out = AttackUi::default().apply(AttackAction::TubeDoor(true), &ctx, &mut fire);
        assert_eq!(doors(&out), [(2, true)]);
        assert_eq!(out.message.as_deref(), Some("WE: Opening tube 3!"));
        // The 4-tube salvo I–IV: all four at once, a line each in tube order.
        v.tdc.salvo = true;
        v.tdc.salvo_tubes = 0b1111;
        let snap = snapshot(Some(v));
        let ctx = AttackContext { snap: &snap, ..ctx };
        let out = AttackUi::default().apply(AttackAction::TubeDoor(true), &ctx, &mut fire);
        assert_eq!(doors(&out), [(0, true), (1, true), (2, true), (3, true)]);
        assert_eq!(out.message.as_deref(), Some("WE: Opening tube 1!"));
        assert_eq!(
            out.more,
            [
                "WE: Opening tube 2!",
                "WE: Opening tube 3!",
                "WE: Opening tube 4!"
            ]
        );
        let out = AttackUi::default().apply(AttackAction::TubeDoor(false), &ctx, &mut fire);
        assert_eq!(doors(&out).len(), 4);
        assert_eq!(out.message.as_deref(), Some("WE: Closing tube 1!"));
        // Below the launch depth: the orders go (the simulation refuses and reports), no
        // "Opening" lines.
        let mut deep = snap.clone();
        let p = deep.player.as_mut().unwrap();
        p.depths.torpedo_launch = 20.0;
        p.keel_depth = 21.0;
        let ctx = AttackContext { snap: &deep, ..ctx };
        let out = AttackUi::default().apply(AttackAction::TubeDoor(true), &ctx, &mut fire);
        assert_eq!(doors(&out).len(), 4);
        assert!(out.message.is_none() && out.more.is_empty());
    }

    #[test]
    fn send_puts_bearing_then_notepad_data() {
        let snap = snapshot(Some(view()));
        let mut ui = AttackUi::default();
        let mut fire = FireControl::default();
        let ctx = AttackContext {
            snap: &snap,
            view_bearing: 1.0,
            pick: TargetPick::Crosshair(None),
        };
        ui.apply(AttackAction::SetRange(1200.0), &ctx, &mut fire);
        ui.apply(AttackAction::SetAob(-0.5), &ctx, &mut fire);
        ui.apply(AttackAction::StepAob(0.1), &ctx, &mut fire);
        let out = ui.apply(AttackAction::Send, &ctx, &mut fire);
        assert_eq!(
            out.commands,
            vec![
                Command::Tdc(TdcCommand::Bearing(1.0)),
                Command::Tdc(TdcCommand::Range(1200.0)),
                Command::Tdc(TdcCommand::AngleOnBow(-0.6)),
            ]
        );
        let out = ui.apply(AttackAction::Lock, &ctx, &mut fire);
        assert!(
            out.commands.is_empty() && out.message.is_some(),
            "no contacts"
        );
        let out = ui.apply(AttackAction::Stadimeter(Some(0.01)), &ctx, &mut fire);
        assert!(out.message.unwrap().contains("Identify"));
        ui.apply(AttackAction::SetMast(20.0), &ctx, &mut fire);
        ui.apply(AttackAction::Stadimeter(Some(0.01)), &ctx, &mut fire);
        assert!((ui.notepad.range.unwrap() - 20.0 / 0.01f64.tan()).abs() < 1e-9);
    }

    #[test]
    fn clock_derives_speed_and_course() {
        let fix = |time, east: f64| Sighting {
            time,
            bearing: std::f64::consts::FRAC_PI_2,
            range: east,
            own: DVec2::ZERO,
        };
        let (v, c) = notepad::track_from_fixes(&fix(0.0, 100.0), &fix(10.0, 40.0), 5.0).unwrap();
        assert!((v - 6.0).abs() < 1e-9);
        assert!((c.to_degrees() - 270.0).abs() < 1e-9);
    }

    #[test]
    fn tube_rows_share_and_fan() {
        let mut t = view();
        let snap = snapshot(Some(t));
        let p = snap.player.as_ref().unwrap();
        let fire = FireControl::default();
        let rows = tube_rows(p, &t, &fire);
        assert_eq!(rows.len(), 5);
        assert!(rows[0].2 && rows[1].2, "{rows:?}");
        assert!(rows[4].1.contains("select"), "stern tube: {}", rows[4].1);
        t.tdc.salvo = true;
        t.tdc.salvo_tubes = 0b11;
        t.tdc.spread = 0.1;
        let rows = tube_rows(p, &t, &fire);
        assert!(rows[0].1.contains("+8.6"), "{}", rows[0].1);
        assert!(rows[1].1.contains("+14.3"), "{}", rows[1].1);
        let mut c = OverlayCanvas::new(600, 700);
        let ui = AttackUi::default();
        let buttons = draw_panel(
            &mut c,
            &PanelInput {
                snap: &snap,
                attack: &ui,
                fire: &fire,
            },
            600,
            0,
            1,
        );
        assert!(buttons.iter().any(|b| b.action == AttackAction::Fire));
        let fire_button = buttons
            .iter()
            .find(|b| b.action == AttackAction::Fire)
            .unwrap();
        assert_eq!(
            hit(
                &buttons,
                f64::from(fire_button.x + 2),
                f64::from(fire_button.y + 2)
            ),
            Some(AttackAction::Fire)
        );
    }
}
