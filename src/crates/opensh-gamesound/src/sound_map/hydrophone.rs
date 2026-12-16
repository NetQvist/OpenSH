//! The hydrophone mix, the headphone layers and the ambient beds.

use super::*;

/// Half-width of the hydrophone's listening beam (degrees): a contact this far off the
/// dial's bearing is heard at 1/e of the full strength. *Our choice.*
pub const HYDROPHONE_BEAM_DEG: f64 = 12.0;
/// Share of the full strength heard from any other side (the array's side lobes). *Our
/// choice.*
pub const HYDROPHONE_SIDE_LOBE: f32 = 0.05;
/// Off the beam the sound is also muffled: occlusion 1 − e^−(offset / this)² (degrees).
/// *Our choice.*
pub const HYDROPHONE_MUFFLE_DEG: f64 = 25.0;
/// A contact at the edge of the model's range is heard at this share of one beside the
/// boat. *Our choice.*
pub const HYDROPHONE_FAINTEST: f32 = 0.15;
/// The station's own bed (`Ambient.Hydrophone`, the table's hydrophone background) at the
/// headphones' volume.
pub const HYDROPHONE_BED: &str = "Ambient.Hydrophone";

/// One contact's voice in the headphones.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HydrophoneMix {
    /// Gain on top of the table's.
    pub gain: f32,
    /// Occlusion 0..1 (the mixer's low-pass, `opensh_audio::spatial::cutoff`).
    pub occlusion: f32,
    /// Pitch factor (faster screws turn faster).
    pub pitch: f32,
}

/// A contact heard `offset` radians off the dial's bearing, `margin` inside the acoustic
/// model's range (`opensh_sim::sensors::acoustic::HydrophoneSignal::margin`: 1 beside the
/// boat, 0 at the edge), moving at `speed_share` of a fast ship (0..1), with the
/// headphones at `volume`: louder and clearer on the beam and the nearer inside the
/// range; muffled off the beam and far out; pitch 0.85 → 1.15 with speed.
pub fn hydrophone_mix(offset: f64, margin: f64, speed_share: f32, volume: f32) -> HydrophoneMix {
    let off = offset.abs().to_degrees();
    let beam = (-(off / HYDROPHONE_BEAM_DEG).powi(2)).exp() as f32;
    let beam = HYDROPHONE_SIDE_LOBE + (1.0 - HYDROPHONE_SIDE_LOBE) * beam;
    let m = margin.clamp(0.0, 1.0) as f32;
    let level = HYDROPHONE_FAINTEST + (1.0 - HYDROPHONE_FAINTEST) * m;
    let muffle = 1.0 - (-(off / HYDROPHONE_MUFFLE_DEG).powi(2)).exp() as f32;
    HydrophoneMix {
        gain: volume.clamp(0.0, 1.0) * level * beam,
        occlusion: (1.0 - (1.0 - muffle) * (1.0 - 0.5 * (1.0 - m))).clamp(0.0, 1.0),
        pitch: 0.85 + 0.3 * speed_share.clamp(0.0, 1.0),
    }
}

/// What sounds in the game's mix, by the headphones' rule ([`heard_on_headphones`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MixLayer {
    /// The own boat's loops: engines, screws, wake and wave lap on the hull.
    OwnBoat,
    /// Other ships', boats' and running torpedoes' 3D loops (engines, screws, wakes).
    UnitLoop,
    /// Aircraft engines.
    AircraftEngine,
    /// A contact's hydrophone sound in the headphones.
    HydrophoneContact,
    /// The background bed (one at a time: above water, under water, interior or the
    /// hydrophone's).
    Bed,
    /// Music.
    Music,
    /// The radio room's gramophone.
    Gramophone,
    /// The crew's voices.
    Speech,
    /// Sonar pings (the enemy's on the hull, the own echo).
    SonarPing,
    /// Other one-shots (explosions, the diving sounds), creaks and sinking ships.
    Other,
}

/// Whether a layer sounds while the player listens on the hydrophone (the observer,
/// 2026-12-15): the own boat's engines and hull splashes, other units' 3D engine noise
/// (their hydrophone sounds are heard instead), aircraft engines, music and the gramophone
/// are muted; the crew's speech goes on (played flat), sonar pings stay audible. What the
/// observer did not name (`Other`) stays as it is (*ours*).
pub fn heard_on_headphones(layer: MixLayer) -> bool {
    !matches!(
        layer,
        MixLayer::OwnBoat
            | MixLayer::UnitLoop
            | MixLayer::AircraftEngine
            | MixLayer::Music
            | MixLayer::Gramophone
    )
}

/// Effects and ambience bus factors at a time compression (*our choice*, like the
/// original's attention rules lowering compression for events: full at 1×, thinned up to
/// 8×, silent above; voice lines stay).
pub fn compression_mix(compression: u32) -> (f32, f32) {
    match compression {
        0 | 1 => (1.0, 1.0),
        2..=8 => (0.6, 0.5),
        _ => (0.0, 0.0),
    }
}

/// The ambience beds for a place and the weather: (table name, volume factor). Wind in m/s,
/// precipitation 0..2 (mission weather).
pub fn beds(l: Listening, wind: f64, precip: i64) -> Vec<(&'static str, f32)> {
    let wind_level = crate::ambience::wind_level(wind);
    let mut v = Vec::new();
    match l {
        Listening::AboveWater | Listening::Deck => {
            v.push(if wind >= 7.0 {
                ("Ambient.OceanSkyline", 1.0)
            } else {
                ("Ambient.OceanSkylineLight", 1.0)
            });
            // In steps from 5 m/s; the gusts move it (`crate::ambience`).
            if wind_level > 0.0 {
                v.push((crate::ambience::WIND_BED, wind_level));
            }
            if precip > 0 {
                let rain = if l == Listening::Deck {
                    "Ambient.RainLocal"
                } else {
                    "Ambient.Rain"
                };
                v.push((rain, (precip as f32 / 2.0).min(1.0)));
            }
        }
        Listening::BelowWater => v.push(("Ambient.Underwater", 1.0)),
        Listening::Interior => v.push(("Ambient.Interior", 1.0)),
    }
    v
}
