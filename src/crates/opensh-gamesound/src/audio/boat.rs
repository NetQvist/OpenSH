//! The own boat's diving and surfacing sounds and hull creaks by depth
//! (`opensh_audio::creaks`).

use super::*;

/// The own boat's state the diving sounds and creaks follow.
#[derive(Debug)]
pub(super) struct BoatSounds {
    pub(super) dive: Option<DiveState>,
    /// Simulation time the boat last left or reached the surface.
    pub(super) surface_change: Option<f64>,
    pub(super) creak_sounds: CreakSounds,
    pub(super) creaks: HullCreaks,
    /// Simulation time of the last creak update (`None`: a new mission; the schedule
    /// starts idle).
    pub(super) creak_last: Option<f64>,
}

impl GameAudio {
    /// Diving and surfacing sounds and hull creaks from the player's state.
    pub(super) fn update_boat_state(&mut self, frame: &AudioFrame) {
        let snap = frame.snapshot;
        let Some(p) = snap.player.as_ref() else {
            return;
        };
        let Some(boat) = snap.unit(p.id).filter(|u| u.alive) else {
            return;
        };
        let inside = frame.ears.listening == Listening::Interior;
        let aboard = inside || frame.ears.listening == Listening::Deck;
        let now = DiveState {
            surfaced: p.surfaced,
            ordered_depth: p.ordered_depth,
            surface_depth: p.depths.surface,
            crash: p.crash_diving,
            crash_allowed: opensh_sim::physics::vertical::crash_allowed(&p.depths, p.keel_depth),
        };
        if let Some(before) = self.boat.dive.replace(now) {
            let settled = self
                .boat
                .surface_change
                .is_none_or(|t| frame.time - t > SURFACE_SETTLE);
            if before.surfaced != now.surfaced {
                self.boat.surface_change = Some(frame.time);
            }
            for cue in sound_map::dive_cues(before, now, boat.position, aboard, settled) {
                self.play_cue(&cue.heard_from(frame.ears.listening), None);
            }
        }
        // Hull creaks: the schedule follows the depth at the reference point in every
        // listening place; a creak is heard only from inside the hull, at 1×.
        let dt = match self.boat.creak_last {
            Some(t) => (frame.time - t).max(0.0),
            None => {
                self.boat.creaks.reset();
                0.0
            }
        };
        self.boat.creak_last = Some(frame.time);
        let Some(c) = self.boat.creaks.update(dt as f32, creak_depth(p) as f32) else {
            return;
        };
        if creak_heard(inside, self.run.compression) {
            tracing::debug!(t = frame.time, level = c.level, "creak");
            self.boat.creak_sounds.play(&mut self.audio, &c);
        }
    }
}

/// The depth the creak schedule follows: the boat's reference point's, metres
/// (`Depths::reference_depth` of the gauge's keel depth).
pub(super) fn creak_depth(p: &opensh_sim::snapshot::PlayerView) -> f64 {
    p.depths.reference_depth(p.keel_depth)
}

/// Whether a creak that sounds is heard: only while listening from inside the hull and not
/// time compressed.
pub(super) fn creak_heard(inside: bool, compression: u32) -> bool {
    inside && compression <= 1
}
