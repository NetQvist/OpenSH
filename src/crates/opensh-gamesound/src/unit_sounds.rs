//! The sounds a unit model carries: its `.dsd` file next to the `.dat`
//! (`notes/formats/dsd.md`). `SoundSource` controllers name a sound-table record and a local
//! channel `Identifier`; `AmbientVolume` gives each channel six gains by where the object and
//! the camera are (above/below water, inside the hull, at the sound station; meaning Likely).
//!
//! Units without a `.dsd` (or with no usable source) fall back to a sound-table class chosen
//! by category and length ([`fallback_class`], our choice).
//!
//! A `SoundSource` controller targets a node of the paired `.dat`; [`resolve_offsets`]
//! places every source at its node (model space, engine frame), so a sound plays from the
//! funnel or the stern rather than the unit's reference point.

use glam::{Mat4, Vec3};
use opensh_formats::container::ObjectId;
use opensh_formats::controllers::{self, Value};
use opensh_formats::scene::Scene;
use opensh_sim::ShipCategory;

/// Volume multipliers of one channel by situation (`AmbientVolume.Sounds[]`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ChannelGains {
    /// The object is above the water.
    pub object_above: f32,
    /// The object is below the water.
    pub object_below: f32,
    /// The camera is above the water (outside the hull).
    pub camera_above: f32,
    /// The camera is below the water.
    pub camera_below: f32,
    /// The camera is inside the hull.
    pub camera_interior: f32,
    /// The camera is at the sound station.
    pub camera_sonar: f32,
}

impl Default for ChannelGains {
    /// Audible everywhere (a channel without an `AmbientVolume` entry).
    fn default() -> Self {
        Self {
            object_above: 1.0,
            object_below: 1.0,
            camera_above: 1.0,
            camera_below: 1.0,
            camera_interior: 1.0,
            camera_sonar: 1.0,
        }
    }
}

/// Where the listener is, for the channel gains and the mixer environment.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Listening {
    /// Outside, above the water (external camera).
    AboveWater,
    /// On the boat's bridge (bridge, UZO); the channel gains treat it as above water.
    Deck,
    /// Outside, below the water (an external camera under the surface).
    BelowWater,
    /// Inside the hull (periscope, TDC, maps, crew screen).
    Interior,
}

impl ChannelGains {
    /// The gain for an object above or below the water heard from `at`.
    pub fn gain(&self, object_submerged: bool, at: Listening) -> f32 {
        let object = if object_submerged {
            self.object_below
        } else {
            self.object_above
        };
        let camera = match at {
            Listening::AboveWater | Listening::Deck => self.camera_above,
            Listening::BelowWater => self.camera_below,
            Listening::Interior => self.camera_interior,
        };
        object * camera
    }
}

/// One `SoundSource` of a model.
#[derive(Debug, Clone, PartialEq)]
pub struct SoundSource {
    /// Sound-table record name (`Ship.Cargo.Engine`).
    pub name: String,
    /// Local channel name (`Engine`, `hyd`, `Effect` ...).
    pub identifier: String,
    /// Its channel gains (default if the file has none for this channel).
    pub gains: ChannelGains,
    /// The node it is attached to (an id of the paired `.dat`).
    pub node: ObjectId,
    /// The node's position in model space (engine frame, metres; bow towards −Z), once
    /// [`resolve_offsets`] has found it.
    pub offset: Option<Vec3>,
}

/// The sound sources of one model.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct UnitSounds {
    /// Sources in file order (duplicates of a name removed).
    pub sources: Vec<SoundSource>,
    /// `ShipSound.StdByMaxRpm` (Likely the engine's idle share of full revolutions).
    pub standby_rpm: Option<f32>,
    /// `ShipSound.LodDistance` (metres; stock ships 30): nearer the ship's separate engine,
    /// propeller and wake sources play, farther its combined `_mix` source (the observer,
    /// 2026-12-14: ship engines switch from the close-up to the distant sound at about
    /// 30 m).
    pub lod_distance: Option<f32>,
}

fn f(v: Option<&Value>) -> Option<f32> {
    v.and_then(Value::as_f32)
}

/// Reads the sound sources of a `.dsd` file. Controllers that do not decode are skipped.
pub fn parse_dsd(bytes: &[u8]) -> Result<UnitSounds, opensh_formats::FormatError> {
    let scene = Scene::parse(bytes)?;
    let mut sources: Vec<(String, String, ObjectId)> = Vec::new();
    let mut gains: Vec<(String, ChannelGains)> = Vec::new();
    let mut standby_rpm = None;
    let mut lod_distance = None;
    for c in &scene.controllers {
        let Ok(body) = controllers::decode(c) else {
            continue;
        };
        let Some(tree) = body.tree() else {
            continue;
        };
        match c.class.as_str() {
            "SoundSource" => {
                let name = tree.get("Name").and_then(Value::as_str);
                let ident = tree.get("Identifier").and_then(Value::as_str);
                if let Some(name) = name.filter(|n| !n.is_empty())
                    && !sources.iter().any(|(n, ..)| n.eq_ignore_ascii_case(name))
                {
                    sources.push((name.to_string(), ident.unwrap_or("").to_string(), c.target));
                }
            }
            "AmbientVolume" => {
                for s in tree.get("Sounds").and_then(Value::as_array).unwrap_or(&[]) {
                    let Some(ident) = s.get("Identifier").and_then(Value::as_str) else {
                        continue;
                    };
                    let d = ChannelGains::default();
                    gains.push((
                        ident.to_string(),
                        ChannelGains {
                            object_above: f(s.get("ObjectAboveWater")).unwrap_or(d.object_above),
                            object_below: f(s.get("ObjectBelowWater")).unwrap_or(d.object_below),
                            camera_above: f(s.get("CameraAboveWater")).unwrap_or(d.camera_above),
                            camera_below: f(s.get("CameraBelowWater")).unwrap_or(d.camera_below),
                            camera_interior: f(s.get("CameraInterior"))
                                .unwrap_or(d.camera_interior),
                            camera_sonar: f(s.get("CameraSonar")).unwrap_or(d.camera_sonar),
                        },
                    ));
                }
            }
            "ShipSound" => {
                standby_rpm = f(tree.get("StdByMaxRpm")).filter(|v| *v > 0.0);
                lod_distance = f(tree.get("LodDistance")).filter(|v| *v > 0.0);
            }
            _ => {}
        }
    }
    let sources = sources
        .into_iter()
        .map(|(name, identifier, node)| {
            let gains = gains
                .iter()
                .find(|(i, _)| i.eq_ignore_ascii_case(&identifier))
                .map_or_else(ChannelGains::default, |(_, g)| *g);
            SoundSource {
                name,
                identifier,
                gains,
                node,
                offset: None,
            }
        })
        .collect();
    Ok(UnitSounds {
        sources,
        standby_rpm,
        lod_distance,
    })
}

/// Places every source at its node of the model's `.dat` scene: the node's translation
/// through its parent chain (model space, engine frame, metres). Sources whose node is not
/// in `dat` keep `None` (they play at the unit's reference point). Returns how many were
/// placed.
pub fn resolve_offsets(sounds: &mut UnitSounds, dat: &Scene) -> usize {
    let mut placed = 0;
    for s in &mut sounds.sources {
        s.offset = node_position(dat, s.node);
        placed += usize::from(s.offset.is_some());
    }
    placed
}

/// A node's origin in model space: its local transforms composed up to the root (at most
/// 64 levels, so a malformed parent loop cannot hang).
fn node_position(scene: &Scene, id: ObjectId) -> Option<Vec3> {
    let mut node = scene.node(id)?;
    let mut m = Mat4::IDENTITY;
    for _ in 0..64 {
        m = opensh_assets::frame::local_transform(node.translation, node.rotation) * m;
        if node.parent.is_none() {
            break;
        }
        match scene.node(node.parent) {
            Some(p) => node = p,
            None => break,
        }
    }
    let p = m.transform_point3(Vec3::ZERO);
    p.is_finite().then_some(p)
}

/// The `.dsd` path of a model (`data/Sea/X/X.dat` → `data/Sea/X/X.dsd`).
pub fn dsd_path(model: &str) -> Option<String> {
    let stem = model
        .strip_suffix(".dat")
        .or_else(|| model.strip_suffix(".DAT"))?;
    Some(format!("{stem}.dsd"))
}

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
    }

    #[test]
    fn bad_bytes_are_an_error() {
        assert!(parse_dsd(b"not a container").is_err());
    }
}
