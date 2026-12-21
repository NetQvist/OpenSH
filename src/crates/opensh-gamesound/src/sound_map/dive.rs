//! Cues of the dive orders and the diving state.

use super::*;

/// The player's diving state at one look.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DiveState {
    /// On the surface.
    pub surfaced: bool,
    /// Ordered keel depth.
    pub ordered_depth: f64,
    /// The class's surfaced keel depth (an order at or above it + 1 m is "surface").
    pub surface_depth: f64,
    /// Crash dive in progress.
    pub crash: bool,
    /// A crash dive ordered now is taken: the keel above the class's `CrashDepth`
    /// ([`opensh_sim::physics::vertical::crash_allowed`], the test the boat's helm uses).
    pub crash_allowed: bool,
}

impl DiveState {
    pub(super) fn dive_ordered(&self) -> bool {
        self.ordered_depth > self.surface_depth + 1.0
    }

    /// The tanks take water: a dive ordered on the surface, or a crash dive carried out.
    pub(super) fn flooding(&self) -> bool {
        (self.surfaced && self.dive_ordered()) || self.crash
    }
}

/// The dive sounds for the crew's answer to the player's order `command`
/// (`SimEventKind::OrderAcknowledged`, given in the tick of the key; nothing holds a dive,
/// so the vents open [`opensh_sim::physics::orders::ACK_CRASH`] later). The data's
/// `Submarine.DiveSiren` is the bell (`Submarine Bell.wav`); there is no klaxon. A crash
/// dive (the alarm), surfaced or not: the dive sequence (`Submarine.DiveSequence`) once
/// from the top and the bell together, the bell rung on for [`BELL_RING`] and then cut, the
/// sequence ending by itself. A crash dive the boat does not take (ordered at or below the
/// class's `CrashDepth`, [`DiveState::crash_allowed`] false) is ignored and plays nothing:
/// no bell, no sequence. A dive ordered on the surface: the sequence alone (the
/// observer, 2026-12-14, estimated; the normal dive less sure). Each starts after the
/// table's `Delay` (bell 2 s, sequence 3.2 s). `before`: the player's diving state (its
/// surface depth and whether she is surfaced); `at` and `aboard` as for [`dive_cues`].
pub fn order_cues(command: &Command, before: &DiveState, at: DVec3, aboard: bool) -> Vec<Cue> {
    let sound = |name| {
        if aboard {
            Cue::inside(name, None)
        } else {
            Cue::at(name, at)
        }
    };
    match *command {
        Command::CrashDive if !before.crash_allowed => Vec::new(),
        Command::CrashDive => vec![
            sound("Submarine.DiveSequence"),
            sound("Submarine.DiveSiren").ringing(BELL_RING),
        ],
        Command::Depth(d) if before.surfaced && d > before.surface_depth + 1.0 => {
            vec![sound("Submarine.DiveSequence")]
        }
        _ => Vec::new(),
    }
}

/// How long the dive alarm's bell rings on a crash dive before it is cut (s; the observer,
/// 2026-12-14, estimated: about 10 s, the 11 s dive sequence running about 1 s longer). The
/// table does not loop the bell (`Loop` 0; one ring of 2.9 s in stock and GWX, 0.7 s in
/// OAE): it is looped for this long.
pub const BELL_RING: f32 = 10.0;

/// The diving and surfacing sounds for a change of state (`before` → `now`) of the boat at
/// `at`: the flooding tanks when the tanks start to take water (a dive ordered on the
/// surface, a crash dive carried out; the dive sequence and the bell before them come with
/// the crew's answer, [`order_cues`]), the dive itself when the boat leaves the surface, blowing tanks
/// when surfacing is ordered submerged, the breaking surface when it arrives. `aboard`: the
/// listener is in the boat or on its bridge (the tank sounds play there; outside they come
/// from the boat). `settled`: the last leaving/reaching of the surface was long enough ago
/// (the boat at the surface line would repeat them).
pub fn dive_cues(
    before: DiveState,
    now: DiveState,
    at: DVec3,
    aboard: bool,
    settled: bool,
) -> Vec<Cue> {
    let mut cues = Vec::new();
    let on_board = |sound| Cue {
        interior: aboard,
        ..Cue::at(sound, at)
    };
    let alarm = |sound| {
        if aboard {
            Cue::inside(sound, None)
        } else {
            Cue::at(sound, at)
        }
    };
    if now.flooding() && !before.flooding() {
        cues.push(alarm("Submarine.TanksFlood").after(TANKS_AFTER_ALARM));
    }
    if before.surfaced && !now.surfaced && settled {
        cues.push(on_board("Submarine.DiveIn"));
    }
    if !now.dive_ordered() && before.dive_ordered() && !now.surfaced {
        cues.push(alarm("Submarine.TanksBlow"));
    }
    if !before.surfaced && now.surfaced && settled {
        cues.push(on_board("Submarine.ToSurface"));
    }
    cues
}

/// The flooding tanks are heard this long after the tanks start to take water (s; *ours*,
/// the bell first).
pub(super) const TANKS_AFTER_ALARM: f32 = 1.5;
