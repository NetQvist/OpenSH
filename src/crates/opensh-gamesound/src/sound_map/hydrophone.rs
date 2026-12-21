//! The hydrophone mix, the headphone layers and the ambient beds.

use super::*;

/// Half-width of the hydrophone's listening cone (degrees): a contact further off the
/// dial's bearing is not heard (unless it is right beside the boat).
pub const HYDROPHONE_CONE_DEG: f64 = 10.0;
/// On the cone's edge a contact is heard at this share of its level on the bearing.
pub const HYDROPHONE_CONE_EDGE: f32 = 0.7;
/// Within this distance (m) a contact is heard from any bearing ...
pub const HYDROPHONE_NEAR_M: f64 = 100.0;
/// ... at this level beside the boat, falling to [`HYDROPHONE_NEAR_EDGE`] at that distance.
pub const HYDROPHONE_NEAR_FULL: f32 = 0.97;
/// See [`HYDROPHONE_NEAR_FULL`].
pub const HYDROPHONE_NEAR_EDGE: f32 = 0.70;
/// On the bearing the level falls from 1 beside the boat to [`HYDROPHONE_FAR_LEVEL`] at
/// this distance (m) and holds there.
pub const HYDROPHONE_FAR_M: f64 = 40_000.0;
/// See [`HYDROPHONE_FAR_M`].
pub const HYDROPHONE_FAR_LEVEL: f32 = 0.6;
/// Nearer than this (m) a contact fills more of the dial: the cone opens by the angle its
/// size takes up at that distance ([`cone_half_width`]).
pub const HYDROPHONE_WIDE_M: f64 = 1000.0;
/// The volume knob turns the contacts between these level shares (knob 0 and 1).
pub const HYDROPHONE_KNOB: (f32, f32) = (0.8, 1.0);
/// Off the bearing the sound is also muffled: occlusion 1 − e^−(offset / this)² (degrees).
/// *Our choice.*
pub const HYDROPHONE_MUFFLE_DEG: f64 = 25.0;
/// The station's own bed (`Ambient.Hydrophone`, the table's hydrophone background).
pub const HYDROPHONE_BED: &str = "Ambient.Hydrophone";
/// The hydrophone bed's level falls by this much per metre of the boat's depth ...
pub const HYDROPHONE_BED_LOSS_PER_M: f32 = 0.001;
/// ... down to this depth (m).
pub const HYDROPHONE_BED_DEEPEST: f64 = 60.0;

/// One contact's voice in the headphones.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HydrophoneMix {
    /// Volume level on top of the table's (0..1; the knob, the bearing, the distance and
    /// the contact's own engine level).
    pub level: f32,
    /// Occlusion 0..1 (the mixer's low-pass, `opensh_audio::spatial::cutoff`).
    pub occlusion: f32,
    /// Pitch factor: the contact's engine note or screw beat.
    pub pitch: f32,
}

/// What the headphones hear of one contact.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HydrophoneContact {
    /// Radians off the dial's bearing.
    pub offset: f64,
    /// Distance from the boat (m).
    pub distance: f64,
    /// How deep inside the acoustic model's range it is
    /// (`opensh_sim::sensors::acoustic::HydrophoneSignal::margin`: 1 beside the boat, 0 at
    /// the edge): far out it is more muffled.
    pub margin: f64,
    /// The contact's own engine level (0 with its shafts stopped; [`ship_engine`]).
    pub engine_level: f32,
    /// The pitch of its sound (its engine note or screw beat).
    pub pitch: f32,
    /// How big it sounds (m): its hydrophone sound's minimum radius in the table.
    pub size: f64,
}

/// Half-width (radians) of the listening cone for a contact of `size` m at `distance` m:
/// [`HYDROPHONE_CONE_DEG`], opened inside [`HYDROPHONE_WIDE_M`] by the angle the contact
/// takes up there (a big ship close by is heard over a wider turn of the dial).
pub fn cone_half_width(distance: f64, size: f64) -> f64 {
    let half = HYDROPHONE_CONE_DEG.to_radians();
    if distance >= HYDROPHONE_WIDE_M || size <= 0.0 || distance.is_nan() {
        return half;
    }
    half + size.atan2(distance.max(0.0))
}

/// The level share of a contact of `size` m by bearing and distance: inside the cone
/// ([`cone_half_width`]) 1 on the bearing falling to [`HYDROPHONE_CONE_EDGE`] at its edge,
/// times the distance's share (1 beside the boat, [`HYDROPHONE_FAR_LEVEL`] from
/// [`HYDROPHONE_FAR_M`]); right beside the boat at least the near level from any bearing.
pub fn hydrophone_level(offset: f64, distance: f64, size: f64) -> f32 {
    let distance = distance.max(0.0);
    let near = if distance < HYDROPHONE_NEAR_M {
        let s = (1.0 - distance / HYDROPHONE_NEAR_M) as f32;
        HYDROPHONE_NEAR_EDGE + (HYDROPHONE_NEAR_FULL - HYDROPHONE_NEAR_EDGE) * s
    } else {
        0.0
    };
    // Measured on the cosine, as the dial's pointer and the contact's direction meet.
    let cos_edge = cone_half_width(distance, size)
        .min(std::f64::consts::FRAC_PI_2)
        .cos();
    let along = offset.cos();
    if along <= cos_edge || along.is_nan() {
        return near;
    }
    let on = ((along - cos_edge) / (1.0 - cos_edge)) as f32;
    let cone = HYDROPHONE_CONE_EDGE + (1.0 - HYDROPHONE_CONE_EDGE) * on;
    let far = (distance / HYDROPHONE_FAR_M).min(1.0) as f32;
    let range = 1.0 - (1.0 - HYDROPHONE_FAR_LEVEL) * far;
    near.max(range * cone)
}

/// A contact `c` with the volume knob at `knob` (0..1): its level by bearing and distance
/// ([`hydrophone_level`]) times the knob's share and its own engine level; muffled off the
/// bearing and far out in the acoustic model's range.
pub fn hydrophone_mix(c: &HydrophoneContact, knob: f32) -> HydrophoneMix {
    let off = c.offset.abs().to_degrees();
    let m = c.margin.clamp(0.0, 1.0) as f32;
    let muffle = 1.0 - (-(off / HYDROPHONE_MUFFLE_DEG).powi(2)).exp() as f32;
    let (lo, hi) = HYDROPHONE_KNOB;
    let knob = lo + (hi - lo) * knob.clamp(0.0, 1.0);
    let level =
        knob * c.engine_level.clamp(0.0, 1.0) * hydrophone_level(c.offset, c.distance, c.size);
    HydrophoneMix {
        level: level.clamp(0.0, 1.0),
        occlusion: (1.0 - (1.0 - muffle) * (1.0 - 0.5 * (1.0 - m))).clamp(0.0, 1.0),
        pitch: c.pitch,
    }
}

/// What a sinking ship sounds like in the headphones (the table's sinking hull): once her
/// sinking sound has started ([`sink_starts`]) her one hydrophone sound, in place of her
/// engines and screws.
pub const SINKING_HULL_SOUND: &str = "Ship.Sink_hyd";
/// The sinking hull's level at depth `u` (in units of 10 m, negative down) is
/// `clamp(60 + 40 × (u + 20) / 18, 60, 100)` on the table's 0..100 scale (*reference*):
/// full down to 20 m, falling evenly to [`SINKING_HULL_DEEP_LEVEL`] at 200 m ...
pub const SINKING_HULL_FULL_M: f64 = 20.0;
/// ... and holding there from this depth (m).
pub const SINKING_HULL_DEEP_M: f64 = 200.0;
/// See [`SINKING_HULL_FULL_M`]: level 60 (about −37.6 dB by the decibel law).
pub const SINKING_HULL_DEEP_LEVEL: f32 = 0.6;

/// A sinking ship's volume level factor (0..1) with her `depth` m down:
/// `clamp(60 + 40 × (u + 20) / 18, 60, 100) / 100` with `u = −depth / 10` (*reference*), so
/// 1 down to [`SINKING_HULL_FULL_M`], falling evenly to [`SINKING_HULL_DEEP_LEVEL`] at
/// [`SINKING_HULL_DEEP_M`] and below; heard through the decibel law
/// (`opensh_audio::level_gain`).
pub fn sinking_hull_level(depth: f64) -> f32 {
    if depth.is_nan() {
        return 1.0;
    }
    let u = -depth / 10.0;
    ((60.0 + 40.0 * (u + 20.0) / 18.0).clamp(60.0, 100.0) / 100.0) as f32
}

/// A sinking ship `depth` m down as a contact in the headphones: `offset` radians off the
/// dial's bearing, `distance` m away, its sound `size` m big. Her hull sound replaces her
/// engine, at the level of [`sinking_hull_level`] and its own pitch. The acoustic model no
/// longer tracks a lost ship, so she is heard out to [`HYDROPHONE_FAR_M`], more muffled the
/// farther (*our choice*).
pub fn sinking_hull_contact(
    offset: f64,
    distance: f64,
    depth: f64,
    size: f64,
) -> HydrophoneContact {
    HydrophoneContact {
        offset,
        distance,
        margin: (1.0 - distance / HYDROPHONE_FAR_M).clamp(0.0, 1.0),
        engine_level: sinking_hull_level(depth),
        pitch: 1.0,
        size,
    }
}

/// The hydrophone bed's level with the boat `depth` m down: a little lower the deeper.
pub fn hydrophone_bed_level(depth: f64) -> f32 {
    let d = depth.clamp(0.0, HYDROPHONE_BED_DEEPEST) as f32;
    1.0 - HYDROPHONE_BED_LOSS_PER_M * d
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
    /// A sinking ship's 3D sound (`Ship.Sink`; her hull is heard on the hydrophone as a
    /// contact instead).
    SinkingShip,
    /// Other one-shots (explosions, the diving sounds) and creaks.
    Other,
}

/// Whether a layer sounds while the player listens on the hydrophone (the observer,
/// 2026-12-15): the own boat's engines and hull splashes, other units' 3D engine noise
/// (their hydrophone sounds are heard instead), aircraft engines, music and the gramophone
/// are muted; the crew's speech goes on (played flat), sonar pings stay audible. A sinking
/// ship's 3D sound is muted too (*reference*: her `Ship.Sink_hyd` contact is heard
/// instead). What the observer did not name (`Other`) stays as it is (*ours*).
pub fn heard_on_headphones(layer: MixLayer) -> bool {
    !matches!(
        layer,
        MixLayer::OwnBoat
            | MixLayer::UnitLoop
            | MixLayer::AircraftEngine
            | MixLayer::SinkingShip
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

/// Whether the rain loop is heard: the sky's rain is on (its `intensity`, 0..1, above 0;
/// how loud is [`crate::ambience::rain_gain`]) and the camera is inside the rain
/// (`in_rain`: OpenSH draws its rain in a box around the camera wherever it is, so a camera
/// is always inside it while it rains).
pub fn rain_heard(intensity: f64, in_rain: bool) -> bool {
    intensity > 0.0 && in_rain
}

/// The ambience beds for a place and the weather: (table name, volume level factor). Wind
/// in m/s; `rain`: the rain is heard ([`rain_heard`]). One background loop per place
/// (above water the sea, with the rain while it is heard; under water; inside the hull);
/// the wind is not a bed, its gusts play on their own (`crate::ambience::WindGusts`), and
/// the radio room's bed and the hydrophone's replace these (`GameAudio`).
pub fn beds(l: Listening, wind: f64, rain: bool) -> Vec<(&'static str, f32)> {
    let mut v = Vec::new();
    match l {
        Listening::AboveWater | Listening::Deck => {
            // The sea swells with the wind. Below `ROUGH_SEA_WIND` the calm sea's own
            // recording plays, held no louder than the rough sea at the change of loop
            // (`GameAudio`'s weather trims).
            v.push(if wind >= crate::ambience::ROUGH_SEA_WIND {
                ("Ambient.OceanSkyline", crate::ambience::sea_level(wind))
            } else {
                ("Ambient.OceanSkylineLight", 1.0)
            });
            // The rain at its table level, only above the water (the local rain on deck).
            if rain {
                let rain = if l == Listening::Deck {
                    "Ambient.RainLocal"
                } else {
                    "Ambient.Rain"
                };
                v.push((rain, 1.0));
            }
        }
        Listening::BelowWater => v.push(("Ambient.Underwater", 1.0)),
        Listening::Interior => v.push((crate::ambience::INTERIOR_BED, 1.0)),
    }
    v
}

#[cfg(test)]
mod bed_tests {
    use super::*;

    #[test]
    fn no_steady_wind_bed_and_rain_only_above_water() {
        let places = [
            Listening::AboveWater,
            Listening::Deck,
            Listening::BelowWater,
            Listening::Interior,
        ];
        for l in places {
            for wind in [0.0, 6.0, 20.0] {
                let b = beds(l, wind, true);
                assert!(
                    !b.iter().any(|(n, _)| *n == crate::ambience::WIND_BED),
                    "{l:?} {wind}: {b:?}"
                );
                assert_eq!(b.iter().filter(|(n, _)| n.contains("Ocean")).count(), {
                    usize::from(matches!(l, Listening::AboveWater | Listening::Deck))
                });
            }
        }
        let names = |l, rain| -> Vec<&str> { beds(l, 20.0, rain).iter().map(|b| b.0).collect() };
        assert_eq!(
            names(Listening::AboveWater, true),
            ["Ambient.OceanSkyline", "Ambient.Rain"]
        );
        assert_eq!(
            names(Listening::Deck, true),
            ["Ambient.OceanSkyline", "Ambient.RainLocal"]
        );
        assert_eq!(names(Listening::Deck, false), ["Ambient.OceanSkyline"]);
        assert_eq!(names(Listening::BelowWater, true), ["Ambient.Underwater"]);
        assert_eq!(names(Listening::Interior, true), ["Ambient.Interior"]);
        // Rain is heard while the sky's rain is on and the camera is inside it.
        assert!(rain_heard(0.01, true) && rain_heard(1.0, true));
        assert!(!rain_heard(0.0, true));
        assert!(!rain_heard(1.0, false));
    }
}
