//! The engine notes of other ships and of the own boat.
//!
//! Every engine loop follows its shaft revolutions the same way: the note starts at about
//! two thirds of the recorded pitch with the shafts at rest, reaches the recording at a
//! reference revolution count and keeps climbing to 1.45 at twice it, where it holds
//! ([`shaft_note`]); the volume climbs only a little over the same range and the loop
//! cuts out when the shafts nearly stop. Volumes here are levels on the sound table's
//! scale (`opensh_audio::level_gain` turns them into gains).

use super::*;

/// The engine note's pitch with the shafts at rest, at the reference revolutions and at
/// twice them (playback-rate factors on the recorded pitch).
pub const ENGINE_PITCH: [f32; 3] = [0.66, 1.0, 1.45];
/// A ship's engine and screws volume level with the shafts at rest, at the reference
/// revolutions and at twice them.
pub const SHIP_ENGINE_LEVEL: [f32; 3] = [0.94, 0.98, 1.0];
/// The own boat's engine and screws volume level, as [`SHIP_ENGINE_LEVEL`].
pub const BOAT_ENGINE_LEVEL: [f32; 3] = [0.90, 0.98, 1.0];
/// A ship's engine and screws fall silent at or below this many shaft rpm.
pub const SHIP_CUTOUT_RPM: f32 = 2.0;
/// The own boat's engine and screws fall silent at or below this many shaft rpm.
pub const BOAT_CUTOUT_RPM: f32 = 4.0;
/// The share of a ship's rated revolutions its note is recorded at when its model gives
/// no `StdByMaxRpm`.
pub const DEFAULT_STANDBY_SHARE: f32 = 0.5;
/// Shaft rpm at which a boat's diesel recording plays at its own pitch (half a typical
/// boat diesel's rated revolutions).
pub const DIESEL_REFERENCE_RPM: f32 = 240.0;
/// Shaft rpm at which a boat's electric motor recording plays at its own pitch.
pub const MOTOR_REFERENCE_RPM: f32 = 150.0;
/// A ship's screws in the hydrophone: the beat's pitch at and below [`SCREW_BEAT_SLOW_RPM`]
/// and its highest.
pub const SCREW_BEAT_PITCH: (f32, f32) = (0.66, 1.5);
/// Shaft rpm (a tenth of it for a ship whose reference is 100 rpm or more) at which a
/// ship's screw beat is at its lowest pitch.
pub const SCREW_BEAT_SLOW_RPM: f32 = 12.0;
/// The screw beat's pitch rise per such rpm above [`SCREW_BEAT_SLOW_RPM`].
pub const SCREW_BEAT_PITCH_PER_RPM: f32 = 0.84 / 36.0;
/// An engine recorded at this many rpm or more turns fast: its screw beat counts
/// [`FAST_ENGINE_BEAT_SHARE`] of the revolutions.
pub const FAST_ENGINE_REFERENCE_RPM: f32 = 100.0;
/// See [`FAST_ENGINE_REFERENCE_RPM`].
pub const FAST_ENGINE_BEAT_SHARE: f32 = 0.1;

/// Another ship's loops heard from inside the boat's hull: at this share of their level.
pub const SHIP_HEARD_INSIDE: f32 = 0.99;
/// An aircraft's engine loop: (volume level, pitch factor). The simulation gives no
/// aircraft revolutions, so the engines sound at a steady cruise note (*our choice*).
pub const AIRCRAFT_ENGINE: (f32, f32) = (1.0, 1.15);
/// Aircraft heard inside the boat: at this share of their level per metre the boat lies
/// shallower than [`AIRCRAFT_INSIDE_GONE_DEPTH`] (up to the share at
/// [`AIRCRAFT_INSIDE_FULL_DEPTH`] and shallower) ...
pub const AIRCRAFT_INSIDE_PER_M: f32 = 0.088;
/// ... the depth (m, the boat's keel below its surfaced trim) above which the share holds ...
pub const AIRCRAFT_INSIDE_FULL_DEPTH: f64 = 5.0;
/// ... and the depth from which they are no longer heard inside.
pub const AIRCRAFT_INSIDE_GONE_DEPTH: f64 = 15.0;

/// The share of an aircraft's engine level heard from `at`, with the own boat `depth` m
/// below her surfaced trim: in full outside above the water, not at all under it, inside
/// the hull fading out as the boat goes down.
pub fn aircraft_heard(at: Listening, depth: f64) -> f32 {
    match at {
        Listening::AboveWater | Listening::Deck => 1.0,
        Listening::BelowWater => 0.0,
        Listening::Interior => {
            let d = depth.clamp(AIRCRAFT_INSIDE_FULL_DEPTH, AIRCRAFT_INSIDE_GONE_DEPTH);
            (AIRCRAFT_INSIDE_GONE_DEPTH - d) as f32 * AIRCRAFT_INSIDE_PER_M
        }
    }
}

/// Every own-boat loop heard from inside the hull: muffled, at this share of its level.
pub const INTERIOR_VOLUME: f32 = 0.86;
/// How muffled the own boat is from inside the hull: the voice's occlusion 0..1 (its
/// low-pass; *our choice*; the occlusion's own gain is made up, so the level is
/// [`INTERIOR_VOLUME`] alone).
pub const INTERIOR_OCCLUSION: f32 = 0.5;
/// Heard from outside above the water, the diesels or motors sound at this share of the
/// screws' level (the exhaust and hull muffle them a little).
pub const OUTSIDE_ENGINE_SHARE: f32 = 0.97;
/// Heard from outside above the water, the engine and screws lose this share of their
/// level per metre the boat lies deeper than [`SURFACE_DEPTH`] ...
pub const OUTSIDE_LOSS_PER_M: f32 = 0.0075;
/// ... down to this share.
pub const OUTSIDE_FLOOR: f32 = 0.97;
/// The boat's depth (m, the hull's reference point) surfaced in calm water, from which
/// the outside levels and the wake start to fall.
pub const SURFACE_DEPTH: f64 = 2.0;
/// The wake loses this share of its level per metre deeper than [`SURFACE_DEPTH`] ...
pub const WAKE_LOSS_PER_M: f64 = 0.1525;
/// ... and is gone once it would fall below this share (about 5.9 m deep).
pub const WAKE_LAST_SHARE: f64 = 0.4;
/// The wake heard from under the water: at this share of its level.
pub const WAKE_UNDERWATER: f32 = 0.97;
/// Wave lap: lying still (under this many shaft rpm) ...
pub const LAP_MAX_RPM: f32 = 5.0;
/// ... and shallower than this depth (m) ...
pub const LAP_MAX_DEPTH: f64 = 7.0;
/// ... the waves lap at full level on the surface, this much less per metre deeper ...
pub const LAP_LOSS_PER_M: f64 = 0.05;
/// ... and not at all once that would be below this level.
pub const LAP_LAST_LEVEL: f64 = 0.7;
/// The engine loops switch (diesels ↔ motors, or the camera crossing the surface) at once:
/// this fade in and out only avoids a click (s).
pub const ENGINE_SWITCH_FADE: f32 = 0.02;

/// A value that follows the shaft revolutions `rpm` through three points: `points[0]` at
/// rest, `points[1]` at `reference` rpm, `points[2]` at twice it; straight lines between
/// and held beyond (also for points that fall).
pub fn shaft_note(points: [f32; 3], reference: f32, rpm: f32) -> f32 {
    let [rest, at_ref, at_twice] = points;
    let rpm = rpm.abs();
    if reference <= 0.0 || rpm.is_nan() {
        return at_ref;
    }
    let v = if rpm < reference {
        rest + (at_ref - rest) * rpm / reference
    } else {
        at_ref + (at_twice - at_ref) * (rpm - reference) / reference
    };
    v.clamp(rest.min(at_twice), rest.max(at_twice))
}

/// The engine note's pitch at `rpm` for a recording made at `reference` rpm.
pub fn engine_pitch(reference: f32, rpm: f32) -> f32 {
    shaft_note(ENGINE_PITCH, reference, rpm)
}

/// The rpm a ship's engine recording plays at its own pitch: the model's standby share
/// (`StdByMaxRpm`) of its rated revolutions.
pub fn ship_reference_rpm(rated_rpm: f32, standby: f32) -> f32 {
    rated_rpm.max(0.0) * standby
}

/// A ship's engine (and screws, and distant mix) at `rpm`: (volume level, pitch).
pub fn ship_engine(reference: f32, rpm: f32) -> (f32, f32) {
    let rpm = rpm.abs();
    let level = if rpm > SHIP_CUTOUT_RPM {
        shaft_note(SHIP_ENGINE_LEVEL, reference, rpm)
    } else {
        0.0
    };
    (level, engine_pitch(reference, rpm))
}

/// The pitch of a ship's screw beat (its screws and their hydrophone sound) at `rpm`, for
/// an engine recorded at `reference` rpm: lowest up to [`SCREW_BEAT_SLOW_RPM`], rising
/// steadily to its highest; a fast-turning engine ([`FAST_ENGINE_REFERENCE_RPM`]) counts
/// only a share of its revolutions.
pub fn screw_beat_pitch(reference: f32, rpm: f32) -> f32 {
    let counted = if reference >= FAST_ENGINE_REFERENCE_RPM {
        rpm.abs() * FAST_ENGINE_BEAT_SHARE
    } else {
        rpm.abs()
    };
    let (low, high) = SCREW_BEAT_PITCH;
    let above_slow = counted - SCREW_BEAT_SLOW_RPM;
    (low + above_slow * SCREW_BEAT_PITCH_PER_RPM).clamp(low, high)
}

/// The own boat's looping sounds (by the sound-table name's last part).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OwnLoop {
    /// The diesels heard outside above water or on the bridge (`…DieselEx`).
    DieselEx,
    /// The diesels heard from a camera under water (`…DieselUw`).
    DieselUw,
    /// The electric motors (`…ElectricEx`).
    ElectricEx,
    /// An engine loop that is neither (a ship as the player's unit): always the plant.
    Engine,
    /// The screws (`…Propeller`).
    Propeller,
    /// Bow wave and wake (`…Shipwake`).
    Wake,
    /// Waves slapping the hull (`…WaveLap`).
    WaveLap,
    /// Anything else: silent as a loop.
    Other,
}

impl OwnLoop {
    /// From a sound-table record name.
    pub fn of(name: &str) -> Self {
        let last = name.rsplit('.').next().unwrap_or(name).to_ascii_lowercase();
        if last.starts_with("dieseluw") {
            Self::DieselUw
        } else if last.starts_with("diesel") {
            Self::DieselEx
        } else if last.starts_with("electric") {
            Self::ElectricEx
        } else if last.contains("engine") {
            Self::Engine
        } else if last.contains("propeller") {
            Self::Propeller
        } else if last.contains("wake") {
            Self::Wake
        } else if last.contains("wavelap") {
            Self::WaveLap
        } else {
            Self::Other
        }
    }

    /// An engine loop (they switch at once: [`ENGINE_SWITCH_FADE`]).
    pub fn is_engine(self) -> bool {
        matches!(
            self,
            Self::DieselEx | Self::DieselUw | Self::ElectricEx | Self::Engine
        )
    }
}

/// What the own boat's loops follow at one look.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OwnBoat {
    /// A submarine (diesels and motors); false: a ship, whose engine loop is its plant.
    pub submarine: bool,
    /// The diesels drive (the simulation's engine state); false: the electric motors.
    pub on_diesels: bool,
    /// Shaft revolutions per minute now (ahead and astern alike).
    pub shaft_rpm: f32,
    /// The rpm at which the engine recording plays at its own pitch.
    pub reference_rpm: f32,
    /// The boat's depth (m, the hull's reference point; about 0 surfaced, more when
    /// deeper).
    pub depth: f64,
    /// The whole hull, tower included, is under the water.
    pub hull_under: bool,
}

impl OwnBoat {
    /// From the player's view and the boat's depth (m, positive down).
    pub fn of(p: &opensh_sim::snapshot::PlayerView, depth: f64) -> Self {
        let submarine = p.hull_under_depth > 0.0;
        let rpm = (p.shaft_share.abs() * p.rated_rpm.max(0.0)) as f32;
        let reference_rpm = match (submarine, p.on_diesels) {
            (true, true) => DIESEL_REFERENCE_RPM,
            (true, false) => MOTOR_REFERENCE_RPM,
            (false, _) => ship_reference_rpm(p.rated_rpm as f32, DEFAULT_STANDBY_SHARE),
        };
        Self {
            submarine,
            on_diesels: p.on_diesels,
            shaft_rpm: rpm,
            reference_rpm,
            depth: if submarine { depth } else { 0.0 },
            hull_under: submarine && p.keel_depth >= p.hull_under_depth,
        }
    }

    /// The engine and screws level from the revolutions alone (before the listening
    /// place).
    pub fn engine_level(&self) -> f32 {
        if !self.submarine {
            return ship_engine(self.reference_rpm, self.shaft_rpm).0;
        }
        if self.shaft_rpm > BOAT_CUTOUT_RPM {
            shaft_note(BOAT_ENGINE_LEVEL, self.reference_rpm, self.shaft_rpm)
        } else {
            0.0
        }
    }

    /// The engine note's pitch.
    pub fn pitch(&self) -> f32 {
        engine_pitch(self.reference_rpm, self.shaft_rpm)
    }

    /// The share of the outside level left above the water as the boat goes deeper
    /// (1 down to [`OUTSIDE_FLOOR`]).
    fn outside_share(&self) -> f32 {
        let deeper = (self.depth - SURFACE_DEPTH) as f32;
        (1.0 - OUTSIDE_LOSS_PER_M * deeper).clamp(OUTSIDE_FLOOR, 1.0)
    }

    /// The wake's depth share: 1 surfaced, falling with depth, gone past about 5.9 m.
    pub fn wake_depth(&self) -> f32 {
        if !self.submarine {
            return 1.0;
        }
        let g = 1.0 - (self.depth - SURFACE_DEPTH) * WAKE_LOSS_PER_M;
        if g < WAKE_LAST_SHARE || g.is_nan() {
            0.0
        } else {
            g.min(1.0) as f32
        }
    }

    /// The wave lap's level heard from outside above the water: lying still (under
    /// [`LAP_MAX_RPM`]) and shallower than [`LAP_MAX_DEPTH`], full on the surface and
    /// [`LAP_LOSS_PER_M`] less per metre, silent below [`LAP_LAST_LEVEL`]; 0 otherwise.
    pub fn lap(&self) -> f32 {
        if self.shaft_rpm >= LAP_MAX_RPM || self.depth >= LAP_MAX_DEPTH {
            return 0.0;
        }
        let level = 1.0 - LAP_LOSS_PER_M * self.depth;
        if level < LAP_LAST_LEVEL || level.is_nan() {
            0.0
        } else {
            level.min(1.0) as f32
        }
    }

    /// The engine loop that sounds for a listening place: one at a time.
    pub fn engine_loop(&self, at: Listening) -> OwnLoop {
        match (self.submarine, self.on_diesels, at) {
            (false, ..) => OwnLoop::Engine,
            (true, true, Listening::BelowWater) => OwnLoop::DieselUw,
            (true, true, _) => OwnLoop::DieselEx,
            (true, false, _) => OwnLoop::ElectricEx,
        }
    }

    /// Volume level and pitch factors (on the table's) of one own-boat loop heard from
    /// `at`. The engine loop chosen by [`Self::engine_loop`] and the screws share the
    /// pitch and the level of the revolutions: inside the hull both at
    /// [`INTERIOR_VOLUME`]; outside above the water a little lower as the boat goes deeper
    /// and silent once the whole hull is under, the engine there at
    /// [`OUTSIDE_ENGINE_SHARE`] of the screws. The wake rides on the screws' level and the
    /// depth; the waves lap only for an ear above the water.
    pub fn mix(&self, which: OwnLoop, at: Listening) -> (f32, f32) {
        let pitch = self.pitch();
        let above = matches!(at, Listening::AboveWater | Listening::Deck);
        let mut screws = self.engine_level();
        let mut engine_share = 1.0;
        match at {
            Listening::Interior => screws *= INTERIOR_VOLUME,
            Listening::BelowWater => {}
            Listening::AboveWater | Listening::Deck => {
                screws *= self.outside_share();
                if self.hull_under {
                    screws = 0.0;
                }
                engine_share = OUTSIDE_ENGINE_SHARE;
            }
        }
        match which {
            OwnLoop::DieselEx | OwnLoop::DieselUw | OwnLoop::ElectricEx | OwnLoop::Engine => {
                if which == self.engine_loop(at) {
                    (engine_share * screws, pitch)
                } else {
                    (0.0, 1.0)
                }
            }
            OwnLoop::Propeller => (screws, pitch),
            OwnLoop::Wake => {
                let under = if at == Listening::BelowWater {
                    WAKE_UNDERWATER
                } else {
                    1.0
                };
                (self.wake_depth() * under * screws, 1.0)
            }
            OwnLoop::WaveLap if above => (self.lap(), 1.0),
            OwnLoop::WaveLap | OwnLoop::Other => (0.0, 1.0),
        }
    }
}

// The sound station's headphones (`documentation/game/sound.md`, "Hydrophone station").

#[cfg(test)]
mod level_guard {
    use super::*;

    /// A boat on her diesels at the reference revolutions `depth` m down.
    fn boat(depth: f64, hull_under: bool) -> OwnBoat {
        OwnBoat {
            submarine: true,
            on_diesels: true,
            shaft_rpm: DIESEL_REFERENCE_RPM,
            reference_rpm: DIESEL_REFERENCE_RPM,
            depth,
            hull_under,
        }
    }

    fn near(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-5
    }

    /// The own boat's levels by listening place (*reference*): inside × 0.86; outside above
    /// the water × clamp(1 − (depth − 2) × 0.0075, 0.97, 1), 0 once the hull is under;
    /// the wake 1 − (depth − 2) × 0.1525, × 0.97 for a camera under the water; the waves
    /// lap only for an ear outside above the water.
    #[test]
    fn own_boat_levels_by_place_are_pinned() {
        let screws = |b: &OwnBoat, at| b.mix(OwnLoop::Propeller, at).0;
        for depth in [0.0, 2.0, 4.0, 10.0] {
            let b = boat(depth, false);
            let full = b.engine_level();
            assert!(full > 0.0);
            // Inside the hull.
            assert!(
                near(screws(&b, Listening::Interior), 0.86 * full),
                "{depth}"
            );
            // Outside above the water.
            let share = (1.0 - (depth as f32 - 2.0) * 0.0075).clamp(0.97, 1.0);
            for at in [Listening::AboveWater, Listening::Deck] {
                assert!(near(screws(&b, at), share * full), "{depth} {at:?}");
            }
        }
        assert!(near(
            screws(&boat(4.0, false), Listening::AboveWater),
            0.985 * 0.98
        ));
        assert!(near(
            screws(&boat(10.0, false), Listening::AboveWater),
            0.97 * 0.98
        ));
        // Silent outside once the whole hull is under; still heard inside.
        let under = boat(12.0, true);
        assert_eq!(screws(&under, Listening::AboveWater), 0.0);
        assert!(screws(&under, Listening::Interior) > 0.0);
        // The wake by depth, × 0.97 with the camera under the water.
        for depth in [2.0, 3.0, 4.0, 5.5] {
            let b = boat(depth, false);
            let g = (1.0 - (depth - 2.0) * 0.1525) as f32;
            assert!(near(b.wake_depth(), g), "{depth}");
            let s = screws(&b, Listening::BelowWater);
            assert!(near(
                b.mix(OwnLoop::Wake, Listening::BelowWater).0,
                g * 0.97 * s
            ));
        }
        // The waves lap only outside above the water (lying still on the surface).
        let still = OwnBoat {
            shaft_rpm: 0.0,
            ..boat(0.0, false)
        };
        assert!(still.mix(OwnLoop::WaveLap, Listening::AboveWater).0 > 0.0);
        assert!(still.mix(OwnLoop::WaveLap, Listening::Deck).0 > 0.0);
        assert_eq!(still.mix(OwnLoop::WaveLap, Listening::Interior).0, 0.0);
        assert_eq!(still.mix(OwnLoop::WaveLap, Listening::BelowWater).0, 0.0);
    }
}
