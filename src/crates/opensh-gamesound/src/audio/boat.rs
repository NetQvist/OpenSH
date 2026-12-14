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
    /// Simulation time and keel depth of the last creak update (dive rate).
    pub(super) creak_last: Option<(f64, f64)>,
}

impl GameAudio {
    /// Diving and surfacing sounds and hull creaks from the player's state.
    pub(super) fn update_boat_state(&mut self, frame: &AudioFrame) {
        let snap = frame.snapshot;
        let Some(p) = snap.player.as_ref() else {
            return;
        };
        let Some(boat) = snap.units.get(p.id.index()).filter(|u| u.alive) else {
            return;
        };
        let inside = frame.ears.listening == Listening::Interior;
        let aboard = inside || frame.ears.listening == Listening::Deck;
        let now = DiveState {
            surfaced: p.surfaced,
            ordered_depth: p.ordered_depth,
            surface_depth: p.depths.surface,
            crash: p.crash_diving,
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
                self.play_cue(&cue, None);
            }
        }
        // Hull creaks: inside the hull, submerged, at 1× only (the observer, 2026-12-12: heard
        // only from inside); the stress is the keel depth's share of the class's
        // `MaxDepth`, shrunk with the hull as the crush depth shrinks (crush depth /
        // `CRUSH_ONSET`; the scheduler's reference depth is 1).
        let dt = self
            .boat
            .creak_last
            .map_or(0.0, |(t, _)| (frame.time - t).max(0.0));
        let depth_rate = match self.boat.creak_last {
            Some((t, d)) if frame.time > t => (p.keel_depth - d) / (frame.time - t),
            _ => 0.0,
        };
        self.boat.creak_last = Some((frame.time, p.keel_depth));
        let Some(state) = creak_state(p, boat.integrity, depth_rate, inside, self.run.compression)
        else {
            return;
        };
        if let Some(c) = self.boat.creaks.update(dt as f32, &state) {
            tracing::debug!(t = frame.time, level = c.level, "creak");
            self.boat.creak_sounds.play(&mut self.audio, &c);
        }
    }
}

/// What the creak scheduler hears of the player's boat, or `None` when no creak can sound:
/// surfaced, not listening from inside the hull, time compressed, or no crush depth. The
/// depth is the keel depth's share of the class's `MaxDepth` shrunk with the hull (crush
/// depth / `CRUSH_ONSET`), for a scheduler whose reference depth is 1.
pub(super) fn creak_state(
    p: &opensh_sim::snapshot::PlayerView,
    integrity: f64,
    depth_rate: f64,
    inside: bool,
    compression: u32,
) -> Option<HullState> {
    let crush = p.crush_depth.filter(|c| *c > 1.0)?;
    if p.surfaced || !inside || compression > 1 {
        return None;
    }
    Some(HullState {
        depth: (p.keel_depth * opensh_sim::damage::CRUSH_ONSET / crush) as f32,
        depth_rate: depth_rate as f32,
        damage: (1.0 - integrity).clamp(0.0, 1.0) as f32,
    })
}
