//! The sounds a unit model carries (its `.dsd`, read by `opensh_assets::dsd`) as the game
//! plays them: units without a `.dsd` (or with no usable source) fall back to a sound-table
//! class chosen by category and length ([`fallback_class`], our choice); a ship's separate
//! sources and its combined one by distance ([`Lod`]).

pub use opensh_assets::dsd::{
    ChannelGains, Listening, SoundSource, UnitSounds, dsd_path, parse_dsd, resolve_offsets,
};
use opensh_sim::ShipCategory;

/// A sound-table ship class for a unit without its own sounds, by category and hull length
/// (our choice among the stock classes).
pub fn fallback_class(category: ShipCategory, length: f64) -> &'static str {
    match category {
        ShipCategory::Warship if length < 75.0 => "Corvette",
        ShipCategory::Warship if length < 140.0 => "Destroyer",
        ShipCategory::Warship => "NCL_Dido",
        _ if length < 40.0 => "NF_boat",
        _ if length < 120.0 => "Cargo",
        _ if length < 150.0 => "Liberty",
        _ => "OilTanker",
    }
}

/// Which distance band a ship's loop sounds in ([`UnitSounds::lod_distance`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lod {
    /// At any distance (no band: the own boat, torpedoes, a model without `_mix` or
    /// `LodDistance`).
    Any,
    /// Nearer than the distance: the separate sources.
    Near,
    /// At the distance and farther: the combined `_mix` source.
    Far,
}

/// Metres per unit of a model's `LodDistance`: it is given in the scene's units of 10 m
/// (30, the usual value, hands over at 300 m).
pub const LOD_UNIT_M: f32 = 10.0;

/// Share of the LOD distance by which a sounding loop may stray into the other band before
/// it hands over (*ours*: no flapping at the line).
pub const LOD_HYSTERESIS: f32 = 0.1;

impl Lod {
    /// The band of a source `name` of a model with LOD distance `lod` and a `_mix` source
    /// (`has_mix`).
    pub fn of(name: &str, lod: Option<f32>, has_mix: bool) -> Self {
        match (lod, has_mix) {
            (Some(_), true) if LoopKind::of(name) == LoopKind::Mix => Self::Far,
            (Some(_), true) => Self::Near,
            _ => Self::Any,
        }
    }

    /// Whether a loop of this band sounds at `distance` from a model with LOD distance
    /// `lod`; `sounding`: it sounds now (it keeps sounding a little past the line).
    pub fn sounds(self, distance: f32, lod: f32, sounding: bool) -> bool {
        let slack = if sounding { LOD_HYSTERESIS * lod } else { 0.0 };
        match self {
            Self::Any => true,
            Self::Near => distance < lod + slack,
            Self::Far => distance >= lod - slack,
        }
    }
}

/// What a looping unit channel follows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoopKind {
    /// Engine: pitch and volume follow the shaft revolutions.
    Engine,
    /// Propeller: volume follows the speed.
    Propeller,
    /// Wake: volume follows the speed (surface only).
    Wake,
    /// A ship's combined distant sound (`_mix`): pitch and volume follow the revolutions
    /// like the engine's.
    Mix,
    /// Anything else: constant.
    Other,
}

impl LoopKind {
    /// From a sound-table record name.
    pub fn of(name: &str) -> Self {
        let last = name.rsplit('.').next().unwrap_or(name).to_ascii_lowercase();
        if last.contains("_mix") {
            Self::Mix
        } else if last.contains("engine")
            || last.starts_with("diesel")
            || last.starts_with("electric")
        {
            Self::Engine
        } else if last.contains("propeller") {
            Self::Propeller
        } else if last.contains("wake") {
            Self::Wake
        } else {
            Self::Other
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn channel_gains_by_situation() {
        let g = ChannelGains {
            object_above: 1.0,
            object_below: 0.5,
            camera_above: 1.0,
            camera_below: 0.2,
            camera_interior: 0.0,
            camera_sonar: 1.0,
        };
        assert_eq!(g.gain(false, Listening::AboveWater), 1.0);
        assert_eq!(g.gain(true, Listening::BelowWater), 0.1);
        assert_eq!(g.gain(false, Listening::Interior), 0.0);
    }

    #[test]
    fn paths_classes_and_kinds() {
        assert_eq!(
            dsd_path("data/Sea/NKLS_/NKLS_.dat").as_deref(),
            Some("data/Sea/NKLS_/NKLS_.dsd")
        );
        assert_eq!(dsd_path("x.obj"), None);
        assert_eq!(fallback_class(ShipCategory::Warship, 62.0), "Corvette");
        assert_eq!(fallback_class(ShipCategory::Merchant, 135.0), "Liberty");
        assert_eq!(LoopKind::of("Ship.Cargo.Engine"), LoopKind::Engine);
        assert_eq!(
            LoopKind::of("Submarine.UB9.Engine.DieselEx"),
            LoopKind::Engine
        );
        assert_eq!(LoopKind::of("Ship.Cargo.Propeller"), LoopKind::Propeller);
        assert_eq!(LoopKind::of("Submarine.Shipwake"), LoopKind::Wake);
        assert_eq!(LoopKind::of("Submarine.WaveLap"), LoopKind::Other);
        assert_eq!(LoopKind::of("Ship.Cargo._mix"), LoopKind::Mix);
    }

    #[test]
    fn near_sources_inside_the_lod_distance_the_mix_beyond() {
        let lod = Some(30.0);
        assert_eq!(Lod::of("Ship.Cargo._mix", lod, true), Lod::Far);
        assert_eq!(Lod::of("Ship.Cargo.Engine", lod, true), Lod::Near);
        assert_eq!(Lod::of("Ship.Cargo.Engine", None, true), Lod::Any);
        assert_eq!(Lod::of("Ship.Cargo.Engine", lod, false), Lod::Any);
        assert!(Lod::Near.sounds(29.0, 30.0, false) && !Lod::Near.sounds(31.0, 30.0, false));
        assert!(!Lod::Far.sounds(29.0, 30.0, false) && Lod::Far.sounds(30.0, 30.0, false));
        // A sounding loop keeps going a little past the line.
        assert!(Lod::Near.sounds(32.0, 30.0, true) && !Lod::Near.sounds(34.0, 30.0, true));
        assert!(Lod::Far.sounds(28.0, 30.0, true) && !Lod::Far.sounds(26.0, 30.0, true));
        assert!(Lod::Any.sounds(1.0e4, 30.0, false));
        // A model's 30 is in scene units: the close-up sources hand over at 300 m.
        let metres = 30.0 * LOD_UNIT_M;
        assert_eq!(metres, 300.0);
        assert!(Lod::Near.sounds(290.0, metres, false) && !Lod::Far.sounds(290.0, metres, false));
        assert!(!Lod::Near.sounds(310.0, metres, false) && Lod::Far.sounds(310.0, metres, false));
    }

    #[test]
    fn bad_bytes_are_an_error() {
        assert!(parse_dsd(b"not a container").is_err());
    }
}
