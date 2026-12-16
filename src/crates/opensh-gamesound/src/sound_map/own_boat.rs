//! The engine notes of other ships and of the own boat.

use super::*;

/// Another ship's engine loop pitch and volume factors for a revolutions share 0..1 (*our
/// choice*: pitch 0.7 → 1.15, volume 0.55 → 1; the own boat: [`OwnBoat::mix`]).
pub fn engine_curve(rpm: f32) -> (f32, f32) {
    let r = rpm.clamp(0.0, 1.0);
    (0.7 + 0.45 * r, 0.55 + 0.45 * r)
}

/// Propeller and wake volume for a speed share 0..1 (silent when stopped).
pub fn speed_volume(share: f32) -> f32 {
    share.clamp(0.0, 1.0).sqrt()
}

// The own boat's engine, screws, wake and wave lap (the observer, 2026-12-13;
// `notes/observed/presentation/engine-sounds.md`).

/// Relative engine pitch at the slowest ahead step (Ahead Slow, the telegraph's 0.40 of
/// full revolutions): about 2/3 of the recorded pitch (the observer, 2026-12-13).
pub const DEAD_SLOW_PITCH: f32 = 0.67;
/// Engine and screws volume at a crawl and at full revolutions (the observer, 2026-12-13:
/// about 90 % and 98 %).
pub const ENGINE_VOLUME_CRAWL: f32 = 0.90;
/// See [`ENGINE_VOLUME_CRAWL`].
pub const ENGINE_VOLUME_FULL: f32 = 0.98;
/// Below this many shaft revolutions per minute the engine and screws cut out (the observer:
/// "a few rpm"; 3 is *our choice*).
pub const ENGINE_CUTOUT_RPM: f32 = 3.0;
/// Rated revolutions assumed for a plant whose `.sim` gives none, only for the cut-out
/// and the lap (*our choice*).
pub const FALLBACK_RATED_RPM: f32 = 300.0;
/// Every own-boat loop heard from inside the hull: muffled, at this volume (the observer).
pub const INTERIOR_VOLUME: f32 = 0.86;
/// How muffled the own boat is from inside the hull: the voice's occlusion 0..1 (its
/// low-pass; *our choice*; the occlusion's own gain is made up so the net is
/// [`INTERIOR_VOLUME`]).
pub const INTERIOR_OCCLUSION: f32 = 0.5;
/// The underwater diesel loop is "slightly softer" (the observer); 0.9 is *our choice*.
pub const DIESEL_UNDERWATER_VOLUME: f32 = 0.9;
/// The wake is gone at this keel depth (gauge, m; the observer: "gone by ~6 m").
pub const WAKE_GONE_DEPTH: f64 = 6.0;
/// Wave lap: lying still (under this many shaft rpm) ...
pub const LAP_MAX_RPM: f32 = 5.0;
/// ... and shallower than this keel depth (gauge, m) (the observer: ~5 rpm, ~7 m).
pub const LAP_MAX_DEPTH: f64 = 7.0;
/// The engine loops switch (diesels ↔ motors, or the camera crossing the surface) at once:
/// this fade in and out only avoids a click (s).
pub const ENGINE_SWITCH_FADE: f32 = 0.02;

/// Relative engine pitch at twice the rated revolutions (the observer, 2026-12-13: about
/// 1.45; a boat seldom runs much past her rating, so it is rarely heard).
pub const DOUBLE_RATED_PITCH: f32 = 1.45;
/// Highest revolutions share the pitch follows (twice rated; beyond it the pitch holds).
pub const PITCH_MAX_SHARE: f32 = 2.0;

/// Relative engine pitch for revolutions as a share of the engine's rated revolutions
/// (ahead and astern alike): [`DEAD_SLOW_PITCH`] at Ahead Slow (0.40) and below (the idle
/// floor: winding down the note falls to about 2/3 and holds there until the engine cuts
/// out, the observer, 2026-12-14), exactly 1 at full rated revolutions,
/// [`DOUBLE_RATED_PITCH`] at twice them. The shape is *our choice*: straight lines through
/// those points (0.45 + 0.55 × share up to the rating, then 0.45 more per rating), held past
/// twice rated.
pub fn engine_pitch(share: f32) -> f32 {
    let slow = opensh_sim::physics::Telegraph::STOCK.fraction(EngineOrder::Slow) as f32;
    let share = share.abs().min(PITCH_MAX_SHARE);
    if share > 1.0 {
        return 1.0 + (DOUBLE_RATED_PITCH - 1.0) * (share - 1.0);
    }
    let slope = (1.0 - DEAD_SLOW_PITCH) / (1.0 - slow);
    (1.0 - slope * (1.0 - share)).max(DEAD_SLOW_PITCH)
}

/// Engine (and screws) volume factor for revolutions `share` of rated, `rpm` per minute
/// now: [`ENGINE_VOLUME_CRAWL`] → [`ENGINE_VOLUME_FULL`] with the share, 0 below
/// [`ENGINE_CUTOUT_RPM`].
pub fn engine_volume(share: f32, rpm: f32) -> f32 {
    if rpm < ENGINE_CUTOUT_RPM {
        return 0.0;
    }
    let s = share.clamp(0.0, 1.0);
    ENGINE_VOLUME_CRAWL + (ENGINE_VOLUME_FULL - ENGINE_VOLUME_CRAWL) * s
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
    /// Shaft revolutions as a share of the driving plant's rated revolutions, 0 and up.
    pub shaft_share: f32,
    /// Shaft revolutions per minute now.
    pub shaft_rpm: f32,
    /// Keel depth (the gauge, m).
    pub keel_depth: f64,
    /// Keel depth surfaced in calm water (the draught; the gauge's zero).
    pub surfaced_keel: f64,
    /// Keel depth at which the whole hull, tower included, is under.
    pub hull_under: f64,
    /// Speed through the water as a share of the plant's flank speed (wake volume).
    pub speed_share: f32,
}

impl OwnBoat {
    /// From the player's view and the boat's speed (m/s).
    pub fn of(p: &opensh_sim::snapshot::PlayerView, speed: f64) -> Self {
        let rated = if p.rated_rpm > 0.0 {
            p.rated_rpm
        } else {
            f64::from(FALLBACK_RATED_RPM)
        };
        let max = if p.surfaced {
            p.max_speed_surfaced
        } else {
            p.max_speed_submerged
        };
        let submarine = p.hull_under_depth > 0.0;
        Self {
            submarine,
            on_diesels: p.on_diesels,
            shaft_share: p.shaft_share.abs() as f32,
            shaft_rpm: (p.shaft_share.abs() * rated) as f32,
            keel_depth: if submarine { p.keel_depth } else { 0.0 },
            surfaced_keel: p.depths.keel,
            hull_under: p.hull_under_depth,
            speed_share: (speed.abs() / max.max(1.0)) as f32,
        }
    }

    /// Share of the hull still above the water, 1 surfaced → 0 once the tower is under
    /// (linear in the keel depth; ships 1).
    pub fn above_water(&self) -> f32 {
        if !self.submarine || self.hull_under <= self.surfaced_keel {
            return 1.0;
        }
        ((self.hull_under - self.keel_depth) / (self.hull_under - self.surfaced_keel))
            .clamp(0.0, 1.0) as f32
    }

    /// The wake's depth factor: 1 surfaced → 0 at [`WAKE_GONE_DEPTH`] (at least 1 m below
    /// the surfaced keel, for a boat of deeper draught; *our choice*).
    pub fn wake_depth(&self) -> f32 {
        if !self.submarine {
            return 1.0;
        }
        let gone = WAKE_GONE_DEPTH.max(self.surfaced_keel + 1.0);
        ((gone - self.keel_depth) / (gone - self.surfaced_keel).max(0.1)).clamp(0.0, 1.0) as f32
    }

    /// The wave lap's volume: lying still (under [`LAP_MAX_RPM`]) and shallower than
    /// [`LAP_MAX_DEPTH`] (at least 2 m below the surfaced keel), louder the shallower (1
    /// surfaced → 0 at that depth; *our choice* of shape); 0 otherwise.
    pub fn lap(&self) -> f32 {
        let limit = LAP_MAX_DEPTH.max(self.surfaced_keel + 2.0);
        if self.shaft_rpm >= LAP_MAX_RPM || self.keel_depth >= limit {
            return 0.0;
        }
        ((limit - self.keel_depth) / (limit - self.surfaced_keel).max(0.1)).clamp(0.0, 1.0) as f32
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

    /// The engine loop's place factor: inside [`INTERIOR_VOLUME`]; outside above water
    /// fading with the hull going under ([`Self::above_water`]); outside under water the
    /// diesels [`DIESEL_UNDERWATER_VOLUME`], the motors in full.
    fn engine_place(&self, at: Listening) -> f32 {
        match (at, self.engine_loop(at)) {
            (Listening::Interior, _) => INTERIOR_VOLUME,
            (Listening::AboveWater | Listening::Deck, _) => self.above_water(),
            (Listening::BelowWater, OwnLoop::DieselUw) => DIESEL_UNDERWATER_VOLUME,
            (Listening::BelowWater, _) => 1.0,
        }
    }

    /// Volume and pitch factors (on the table's) of one own-boat loop heard from `at`.
    /// The engine loop chosen by [`Self::engine_loop`] and the screws share the pitch and
    /// volume of the revolutions; the other engine loops are silent.
    pub fn mix(&self, which: OwnLoop, at: Listening) -> (f32, f32) {
        let pitch = engine_pitch(self.shaft_share);
        let engine = engine_volume(self.shaft_share, self.shaft_rpm) * self.engine_place(at);
        let inside = if at == Listening::Interior {
            INTERIOR_VOLUME
        } else {
            1.0
        };
        match which {
            OwnLoop::DieselEx | OwnLoop::DieselUw | OwnLoop::ElectricEx | OwnLoop::Engine => {
                if which == self.engine_loop(at) {
                    (engine, pitch)
                } else {
                    (0.0, 1.0)
                }
            }
            OwnLoop::Propeller => (engine, pitch),
            OwnLoop::Wake => (
                speed_volume(self.speed_share) * self.wake_depth() * inside,
                1.0,
            ),
            OwnLoop::WaveLap => (self.lap() * inside, 1.0),
            OwnLoop::Other => (0.0, 1.0),
        }
    }
}

// The sound station's headphones (`documentation/game/sound.md`, "Hydrophone station").
// The data gives the sounds (`_hyd` channels, `Ambient.Hydrophone`); how they are mixed
// by bearing is *our choice* (the original's mix is not observed).
