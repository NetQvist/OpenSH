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

use crate::text_ids as tx;
use std::f64::consts::PI;

use opensh_sim::snapshot::PlayerView;
use opensh_sim::tdc::{MAX_SPREAD, Pistol, Solution, TdcView, notepad, solve};
use opensh_sim::weapons::GuidanceKind;
use opensh_sim::weapons::run::wrap_angle;
use opensh_sim::{Command, Snapshot, TdcCommand, UnitId};

use crate::controls::{FireControl, Instruments, TORPEDO_DEPTH_RANGE, tdc_fire_commands};
use crate::periscope::{self, stadimeter_range};
use crate::recognition_ui::RecognitionBook;
use crate::session::MS_TO_KNOTS;
use opensh_sim::orders::periscope_depth;

mod draw;

pub use draw::*;

/// Speed settings the panel cycles through until the simulation publishes the torpedo's
/// table (steam torpedoes have three).
pub const SPEED_SETTINGS: usize = 3;
/// Shortest speed-clock interval in seconds.
const MIN_CLOCK_SECONDS: f64 = 5.0;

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
    /// Single shot (false) or salvo (true): the salvo switch. Salvo on with no salvo tubes
    /// set takes the boat's first salvo preset (the simulation's `TdcCommand::Salvo`).
    Salvo(bool),
    /// The salvo knob: the boat's salvo preset at this position (1-based, the unit `.cfg`
    /// `[Salvo]` rows) becomes the salvo tubes; salvo mode on.
    SalvoPreset(u8),
    /// Add a tube to the salvo or take it out.
    ToggleSalvoTube(u8),
    /// Salvo on if off, else off (the data's `Set_salvo_mode`, no key in any set).
    ToggleSalvo,
    /// The boat's next salvo preset (after the last: the first; the data's
    /// `Select_salvo_tube_index`).
    NextSalvoPreset,
    /// One value of the notepad to the TDC (the data's `Set_TDC_target_range`,
    /// `Set_TDC_angle_on_bow`, `Set_TDC_target_speed`), or the view's bearing
    /// (`Set_TDC_bearing`).
    SendNote(NoteField),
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
    /// The weapons officer identifies the card's ship (the lock, else the one under the
    /// crosshair): the manual opens on its class's page and it is identified as there
    /// (the data's `WP_Identify_target`).
    IdentifyTarget,
    /// Open (true) or close the selected tube's door (`Q` / `W`): the weapons officer's
    /// report (observed; string 4528). Only a loaded tube opens (the observer,
    /// 2026-12-13): an empty or reloading tube gets the weapons officer's tube state line
    /// instead (the data's strings 648 and 649, [`AttackUi::messages`]). A shot from a shut
    /// tube opens it first by itself (the data's `auto_open`).
    TubeDoor(bool),
    /// Show (`Some(true)`), hide or toggle (`None`) the weapons screen (`I`).
    WeaponsScreen(Option<bool>),
    /// The weapons screen's torpedo card: a `[TORPEDO_TYPEn]` index, `None` closes it.
    TorpedoCard(Option<u8>),
}

/// One value of the notepad ([`AttackAction::SendNote`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoteField {
    /// The view's bearing (not the notepad's).
    Bearing,
    /// The range.
    Range,
    /// The angle on the bow.
    AngleOnBow,
    /// The target's speed.
    Speed,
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

// The notepad's figures and its running speed clock (the clock's first sighting; saves
// from before it lack it and load with the clock stopped).
opensh_save::persist_struct!(Notepad {
    ship,
    mast,
    range,
    aob,
    speed,
    clock[if_saved],
});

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
    /// The data's message text, for the weapons officer's tube lines.
    pub messages: opensh_gamesound::messages::Messages,
}

fn aob_text(aob: f64) -> String {
    let side = if aob >= 0.0 { "S" } else { "P" };
    format!("{:.0} {side}", aob.abs().to_degrees())
}

fn range_text(m: f64) -> String {
    format!("{m:.0} m ({:.1} hm)", m / 100.0)
}

impl AttackUi {
    /// With a recognition manual and the set's message lines.
    pub fn new(book: RecognitionBook, messages: opensh_gamesound::messages::Messages) -> Self {
        Self {
            book,
            messages,
            ..Self::default()
        }
    }

    /// The weapons officer's door line for tube `n` (from 1): the set's opening or
    /// closing line, empty where the set has none (stock has no closing line).
    fn tube_door_line(&self, open: bool, n: u8) -> String {
        use opensh_gamesound::messages::id;
        let line = self.messages.line(
            if open {
                id::OPENING_TUBE
            } else {
                id::CLOSING_TUBE
            },
            &[&n.to_string()],
        );
        if line.is_empty() {
            line
        } else {
            format!("WE: {line}")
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
            class: snap.units.get(target.index()).map(|u| u.class.to_string()),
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
                    None => out.message = Some(self.messages.text(tx::NO_TARGET_SELECTED).into()),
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
                let m = &self.messages;
                out.message = Some(match (note.mast, alpha) {
                    (None, _) => m.text(tx::IDENTIFY_IN_MANUAL).into(),
                    (_, None) => m.text(tx::NO_STADIMETER_TARGET).into(),
                    (Some(mast), Some(alpha)) => match stadimeter_range(mast, alpha) {
                        Some(r) => {
                            note.range = Some(r);
                            m.line(tx::STADIMETER_DONE, &[&range_text(r)])
                        }
                        None => m.text(tx::STADIMETER_BELOW).into(),
                    },
                });
            }
            AttackAction::Clock => {
                out.message = Some(self.clock(snap, ctx.view_bearing));
            }
            AttackAction::Send => {
                if tdc.is_none() {
                    out.message = Some(self.messages.text(tx::NO_TDC).into());
                } else if let Some(target) = estimate_of {
                    out.commands.push(tdc_cmd(TdcCommand::Estimate(target)));
                    out.message = Some(self.messages.text(tx::SENT_TO_TDC).into());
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
                    out.message = Some(self.messages.text(tx::SENT_TO_TDC).into());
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
                    // A shut tube is opened first and the shot waits for it
                    // (`weapons::Door`): the weapons officer reports the opening.
                    let limit = player.depths.torpedo_launch;
                    let too_deep = limit > 0.0 && player.keel_depth > limit;
                    let tubes =
                        door_tubes(tdc.map(|t| (t.tdc.salvo, t.tdc.salvo_tubes)), fire.tube);
                    let mut lines: Vec<String> = tubes
                        .into_iter()
                        .filter(|&t| {
                            player.tubes.get(usize::from(t)).is_some_and(|v| {
                                v.loaded.is_some() && v.reload_seconds <= 0.0 && v.door < 1.0
                            })
                        })
                        .map(|t| self.tube_door_line(true, t + 1))
                        .filter(|l| !l.is_empty())
                        .collect();
                    if !too_deep && !lines.is_empty() && !out.commands.is_empty() {
                        out.message = Some(lines.remove(0));
                        out.more = lines;
                    }
                }
            }
            AttackAction::TubeDoor(open) => {
                // Every tube of the salvo selection at once, each with its line (the observer,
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
                    let n = tube + 1;
                    // Only a loaded tube opens (the simulation ignores the order otherwise).
                    let view = player.tubes.get(usize::from(tube));
                    let refusal = view.filter(|_| open).and_then(|v| {
                        use opensh_gamesound::speech::{Report, TubeState};
                        let state = if v.reload_seconds > 0.0 {
                            TubeState::Loading
                        } else if v.loaded.is_none() {
                            TubeState::Empty
                        } else {
                            return None;
                        };
                        Some(Report::TubeStatus { tube, state }.text(&self.messages))
                    });
                    if let Some(line) = refusal {
                        lines.push(line);
                        continue;
                    }
                    out.commands.push(Command::Weapons(
                        opensh_sim::weapons::WeaponsCommand::TubeDoor { tube, open },
                    ));
                    let line = self.tube_door_line(open, n);
                    if !line.is_empty() {
                        lines.push(line);
                    }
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
            AttackAction::Salvo(on) => out.commands.push(tdc_cmd(TdcCommand::Salvo(on))),
            AttackAction::SalvoPreset(n) => {
                let mask = tdc
                    .and_then(|t| t.salvo_presets.get(usize::from(n).checked_sub(1)?).copied())
                    .map_or(0, |p| p.mask());
                if mask != 0 {
                    out.commands.push(tdc_cmd(TdcCommand::SalvoTubes(mask)));
                    out.commands.push(tdc_cmd(TdcCommand::Salvo(true)));
                }
            }
            AttackAction::ToggleSalvo => {
                let on = tdc.is_some_and(|t| t.tdc.salvo);
                out.commands.push(tdc_cmd(TdcCommand::Salvo(!on)));
            }
            AttackAction::NextSalvoPreset => {
                if let Some(t) = tdc.filter(|t| !t.salvo_presets.is_empty()) {
                    let n = t.salvo_presets.len();
                    let at = t
                        .salvo_presets
                        .iter()
                        .position(|p| t.tdc.salvo && p.mask() == t.tdc.salvo_tubes);
                    let next = at.map_or(0, |i| (i + 1) % n);
                    let mask = t.salvo_presets[next].mask();
                    if mask != 0 {
                        out.commands.push(tdc_cmd(TdcCommand::SalvoTubes(mask)));
                        out.commands.push(tdc_cmd(TdcCommand::Salvo(true)));
                    }
                }
            }
            AttackAction::SendNote(field) => {
                let cmd = match field {
                    NoteField::Bearing => Some(TdcCommand::Bearing(ctx.view_bearing)),
                    NoteField::Range => note.range.map(TdcCommand::Range),
                    NoteField::AngleOnBow => note.aob.map(TdcCommand::AngleOnBow),
                    NoteField::Speed => note.speed.map(TdcCommand::TargetSpeed),
                };
                match (tdc, cmd) {
                    (None, _) => out.message = Some(self.messages.text(tx::NO_TDC).into()),
                    (_, None) => out.message = Some(self.messages.text(tx::NOTHING_TO_SEND).into()),
                    (Some(_), Some(c)) => {
                        if field == NoteField::Bearing {
                            out.commands.push(tdc_cmd(TdcCommand::OpticInput(false)));
                        }
                        out.commands.push(tdc_cmd(c));
                    }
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
            AttackAction::Identify => out.message = Some(self.identify()),
            AttackAction::IdentifyTarget => {
                let class = self
                    .card_target(ctx)
                    .and_then(|t| snap.units.get(t.index()))
                    .map(|u| u.class.clone());
                out.message = Some(match class {
                    None => self.messages.text(tx::NO_TARGET_TO_IDENTIFY).into(),
                    Some(c) => match self.book.find(&c) {
                        Some(page) => {
                            self.book.page = page;
                            self.book.open = true;
                            self.identify()
                        }
                        None => self.messages.line(tx::NOT_IN_MANUAL, &[&c]),
                    },
                });
            }
        }
        out
    }

    /// Identifies the target as the open page's class: its mast height to the notepad.
    fn identify(&mut self) -> String {
        match self.book.current() {
            Some(page) => {
                let note = &mut self.notepad;
                note.ship = Some(self.book.page);
                note.mast = Some(page.mast);
                self.messages.line(
                    tx::IDENTIFIED_AS,
                    &[
                        &page.class,
                        &format!("{:.1}", page.mast),
                        &format!("{:.1}", page.draught),
                    ],
                )
            }
            None => self.messages.text(tx::MANUAL_EMPTY).into(),
        }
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
            return self.messages.text(tx::NO_BOAT).into();
        };
        let Some(range) = self.notepad.range else {
            return self.messages.text(tx::CLOCK_NEEDS_RANGE).into();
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
            return self.messages.text(tx::CLOCK_STARTED).into();
        };
        let dt = now.time - first.time;
        let Some((speed, course)) = notepad::track_from_fixes(&first, &now, MIN_CLOCK_SECONDS)
        else {
            self.notepad.clock = Some(first);
            return self.messages.text(tx::CLOCK_TOO_SOON).into();
        };
        let aob = notepad::aob(bearing, course);
        self.notepad.speed = Some(speed);
        self.notepad.aob = Some(aob);
        self.messages.line(
            tx::CLOCK_RESULT,
            &[
                &format!("{:.1}", speed * MS_TO_KNOTS),
                &aob_text(aob),
                &format!("{dt:.0}"),
            ],
        )
    }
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
mod tests;
