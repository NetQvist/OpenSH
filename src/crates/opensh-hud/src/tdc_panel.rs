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

use opensh_player::text_ids as tx;
use std::f64::consts::PI;

use opensh_core::angle::wrap_pi;
use opensh_sim::snapshot::PlayerView;
use opensh_sim::tdc::{MAX_SPREAD, Pistol, Solution, TdcView, notepad, solve};
use opensh_sim::weapons::GuidanceKind;
use opensh_sim::{Command, Snapshot, TdcCommand, UnitId};

use crate::periscope::{self, stadimeter_range};
use crate::recognition_ui::RecognitionBook;
use opensh_core::units::MS_TO_KNOTS;
use opensh_player::controls::{FireControl, Instruments, TORPEDO_DEPTH_RANGE, tdc_fire_commands};
use opensh_sim::orders::periscope_depth;

mod apply;
mod draw;

pub use draw::*;
pub use opensh_player::attack::{AttackAction, NoteField};

/// Speed settings the panel cycles through until the simulation publishes the torpedo's
/// table (steam torpedoes have three).
pub const SPEED_SETTINGS: usize = 3;
/// Shortest speed-clock interval in seconds.
const MIN_CLOCK_SECONDS: f64 = 5.0;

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

/// A lockable (held or in plain sight), live unit.
fn live_contact(snap: &Snapshot, id: UnitId) -> bool {
    periscope::lockable_view(snap, id).is_some()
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
    pub fn of_view(view: &dyn crate::camera::CameraView) -> TargetPick {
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
        let contact = periscope::lockable_view(snap, id)?;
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
