//! A library camera chain's turning rules, lens effects and free-movement caps
//! (`documentation/game/controls.md`, "Cameras"; `rendering/storm.md`, "Lens droplets"):
//!
//! - **Turning** ([`TurnLimits`]): the chain's `RestrictedRotation` (azimuth and elevation
//!   limits, `Tight`, `Targetable`); a chain without it is free all round, and its `Tight`
//!   comes from what its `FollowParent` follows of the parent's turn.
//! - **Lens** ([`CameraEffects`]): the chain's `CameraEffects` (drops and dip blur).
//! - **Free movement** ([`FreeCaps`]): a `FreeMove` node's pitch and height caps, and the
//!   turn rate of a `SphericalMove` orbit.

use std::f64::consts::{PI, TAU};

use opensh_formats::controllers::{PropertyTree, Value};

/// Metres per model unit of the camera library's lengths (`CameraEffects.Radius`,
/// `FreeMove.MaxHeight`): the model unit is 10 m.
pub const MODEL_UNIT_M: f64 = 10.0;

/// How a camera turns relative to the unit it rides (`RestrictedRotation`, *data*).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TurnLimits {
    /// `Azimunth` `Min` / `Max` (degrees from the bow, positive to starboard).
    pub azimuth_deg: (f64, f64),
    /// `Tight`: the view is built on the true vertical (a level horizon); off, on the ridden
    /// unit's tilted up (the horizon rolls and pitches with her). The azimuth is counted from
    /// the bow either way.
    pub tight: bool,
    /// `Targetable`: with a look target set, the azimuth locks onto the target's bearing.
    pub targetable: bool,
}

impl TurnLimits {
    /// All round, level, no lock: a chain without a `RestrictedRotation`.
    pub const FREE: Self = Self {
        azimuth_deg: (-180.0, 180.0),
        tight: true,
        targetable: false,
    };

    /// The limits of a `RestrictedRotation` controller; `None` without its fields.
    pub fn read(t: &PropertyTree) -> Option<Self> {
        let az = |k: &str| t.number(&format!("Azimunth.{k}"));
        let (lo, hi) = (az("Min")?, az("Max")?);
        Some(Self {
            azimuth_deg: (lo.min(hi), lo.max(hi)),
            tight: t.get("Tight").and_then(Value::as_bool).unwrap_or(false),
            targetable: t
                .get("Targetable")
                .and_then(Value::as_bool)
                .unwrap_or(false),
        })
    }

    /// The limits of a chain without a `RestrictedRotation` whose `FollowParent` follows the
    /// parent's turn about the axes `rotation` (x, y, z flags; `None`: no `FollowParent`):
    /// level (`tight`) unless it follows the parent's pitch or roll (*our reading* of the
    /// flags: the ship camera's `0, 1, 0` follows the heading only).
    pub fn following(rotation: Option<[u8; 3]>) -> Self {
        let tilts = rotation.is_some_and(|r| r[0] != 0 || r[2] != 0);
        Self {
            tight: !tilts,
            ..Self::FREE
        }
    }

    /// The camera's azimuth from the bow (radians, compass sense) for a wanted azimuth
    /// `look`: the target's bearing from the bow instead when the camera is `Targetable` and a
    /// `target` is set, wrapped to ±180° and held inside the azimuth limits (a full circle is
    /// not held).
    pub fn azimuth(&self, look: f64, target: Option<f64>) -> f64 {
        let a = match target {
            Some(t) if self.targetable && t.is_finite() => t,
            _ => look,
        };
        let a = opensh_core::angle::wrap_pi(a);
        let (lo, hi) = (
            self.azimuth_deg.0.to_radians(),
            self.azimuth_deg.1.to_radians(),
        );
        if hi - lo >= TAU - 1e-9 {
            a
        } else {
            a.clamp(lo.max(-PI), hi.min(PI))
        }
    }
}

/// A camera chain's lens effects (`CameraEffects`, *data*): water drops on the lens after it
/// comes out of the sea or near it, a blur after it goes under or near it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CameraEffects {
    /// `DropsDuration`: the drops at full strength fade out over this (seconds).
    pub drops_s: f32,
    /// `BlurDuration`: the dip blur at full strength fades out over this (seconds).
    pub blur_s: f32,
    /// `Radius` in metres (the data's model units × [`MODEL_UNIT_M`]): how near the surface
    /// the lens takes some water or blur without crossing it.
    pub radius_m: f32,
}

impl CameraEffects {
    /// The effects of a `CameraEffects` controller (a missing value 0).
    pub fn read(t: &PropertyTree) -> Self {
        let n = |k: &str| {
            t.number(k)
                .filter(|v| v.is_finite())
                .unwrap_or(0.0)
                .max(0.0)
        };
        Self {
            drops_s: n("DropsDuration") as f32,
            blur_s: n("BlurDuration") as f32,
            radius_m: (n("Radius") * MODEL_UNIT_M) as f32,
        }
    }
}

/// A free camera's caps from its `FreeMove` node (*data*).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FreeCaps {
    /// `MaxAngle`: the pitch is held within ± this (degrees).
    pub max_angle_deg: f64,
    /// `MaxHeight` in metres (the data's model units × [`MODEL_UNIT_M`]): the highest the
    /// camera goes above the sea.
    pub max_height_m: f64,
}

impl FreeCaps {
    /// The caps of a `FreeMove` controller (or a `SphericalMove`'s embedded one under `at`,
    /// `"FreeMove."`); `None` without them or with a zero cap.
    pub fn read(t: &PropertyTree, at: &str) -> Option<Self> {
        let n = |k: &str| t.number(&format!("{at}{k}")).filter(|v| v.is_finite());
        let caps = Self {
            max_angle_deg: n("MaxAngle")?,
            max_height_m: n("MaxHeight")? * MODEL_UNIT_M,
        };
        (caps.max_angle_deg > 0.0 && caps.max_height_m > 0.0).then_some(caps)
    }

    /// The pitch limit (radians), short of straight up or down.
    pub fn max_pitch(&self) -> f64 {
        self.max_angle_deg.to_radians().clamp(0.0, 1.56)
    }
}

/// A `SphericalMove` orbit's turn rate at full key input (radians per second): its embedded
/// `FreeMove.RotationSpeed` (degrees per second, *data*); `None` without it.
pub fn spherical_turn_rate(t: &PropertyTree) -> Option<f64> {
    t.number("FreeMove.RotationSpeed")
        .filter(|v| v.is_finite() && *v > 0.0)
        .map(f64::to_radians)
}

#[cfg(test)]
mod tests {
    use super::*;
    use opensh_formats::controllers::Property;

    fn prop(name: &str, value: Value) -> Property {
        Property {
            name: name.into(),
            value,
        }
    }

    fn tree(properties: Vec<Property>) -> PropertyTree {
        PropertyTree {
            class: String::new(),
            properties,
            diagnostics: Vec::new(),
        }
    }

    fn range(lo: f32, hi: f32) -> Value {
        Value::Struct(vec![
            prop("Min", Value::Float(lo)),
            prop("Max", Value::Float(hi)),
        ])
    }

    #[test]
    fn restricted_rotation_reads_limits_tight_and_targetable() {
        let t = tree(vec![
            prop("Azimunth", range(30.0, -30.0)),
            prop("Elevation", range(-10.0, 20.0)),
            prop("Tight", Value::Bool(true)),
            prop("Targetable", Value::Bool(true)),
        ]);
        let r = TurnLimits::read(&t).unwrap();
        assert_eq!(r.azimuth_deg, (-30.0, 30.0));
        assert!(r.tight && r.targetable);
        assert_eq!(TurnLimits::read(&tree(Vec::new())), None);
    }

    #[test]
    fn a_follower_of_the_heading_only_is_level() {
        assert!(TurnLimits::following(Some([0, 1, 0])).tight);
        assert!(TurnLimits::following(None).tight);
        assert!(!TurnLimits::following(Some([1, 1, 1])).tight);
    }

    #[test]
    fn the_azimuth_wraps_holds_its_limits_and_locks_on_a_target() {
        let all = TurnLimits::FREE;
        // Wrapped to ±180°, a full circle not held.
        assert!((all.azimuth(1.5 * PI, None) + 0.5 * PI).abs() < 1e-12);
        let narrow = TurnLimits {
            azimuth_deg: (-30.0, 30.0),
            ..TurnLimits::FREE
        };
        assert!((narrow.azimuth(1.0, None) - 30f64.to_radians()).abs() < 1e-12);
        assert!((narrow.azimuth(-1.0, None) + 30f64.to_radians()).abs() < 1e-12);
        // A target is followed only by a targetable camera.
        assert!((all.azimuth(0.2, Some(2.0)) - 0.2).abs() < 1e-12);
        let locks = TurnLimits {
            targetable: true,
            ..TurnLimits::FREE
        };
        assert!((locks.azimuth(0.2, Some(2.0)) - 2.0).abs() < 1e-12);
        assert!((locks.azimuth(0.2, Some(-4.0)) - (TAU - 4.0)).abs() < 1e-12);
        assert!((locks.azimuth(0.2, None) - 0.2).abs() < 1e-12);
    }

    #[test]
    fn effects_and_caps_in_metres() {
        let fx = CameraEffects::read(&tree(vec![
            prop("DropsDuration", Value::Float(4.0)),
            prop("BlurDuration", Value::Float(3.0)),
            prop("Radius", Value::Float(0.03)),
        ]));
        assert_eq!((fx.drops_s, fx.blur_s), (4.0, 3.0));
        assert!((fx.radius_m - 0.3).abs() < 1e-6);
        let free = tree(vec![
            prop("MaxAngle", Value::Float(89.0)),
            prop("MaxHeight", Value::Float(70.0)),
            prop("RotationSpeed", Value::Float(60.0)),
        ]);
        let caps = FreeCaps::read(&free, "").unwrap();
        assert_eq!(caps.max_angle_deg, 89.0);
        assert_eq!(caps.max_height_m, 700.0);
        assert!((caps.max_pitch() - 89f64.to_radians()).abs() < 1e-12);
        let spherical = tree(vec![prop(
            "FreeMove",
            Value::Struct(vec![prop("RotationSpeed", Value::Float(120.0))]),
        )]);
        assert!((spherical_turn_rate(&spherical).unwrap() - 120f64.to_radians()).abs() < 1e-12);
        assert_eq!(FreeCaps::read(&spherical, "FreeMove."), None);
    }
}
