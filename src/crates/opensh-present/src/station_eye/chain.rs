//! One library camera chain as read: the node named and its single-child chain below, the
//! first of each controller along it.

use opensh_formats::controllers::{self, ControllerBody, PropertyTree, Value};
use opensh_formats::scene::Scene;

use super::{
    CameraEffects, CameraSway, FreeCaps, Pendulum, StationCamera, TurnLimits, spherical_turn_rate,
};

/// The main blur effect's file (`[BlurEffect] MaxBlurMipMap`).
pub(super) const BLUR_EFFECT_FILE: &str = "data/Cfg/Effects.cfg";

/// The main blur effect at full strength as a blur radius (pixels): 2^`MaxBlurMipMap` of
/// the file's `[BlurEffect]` (the texel size of that mip level); 0 without the record.
pub(super) fn blur_effect_px(bytes: &[u8]) -> f32 {
    let ini = opensh_formats::ini::Ini::parse(bytes, opensh_formats::ini::Comments::Inline);
    ini.section("BlurEffect")
        .and_then(|s| s.num("MaxBlurMipMap"))
        .filter(|m| m.is_finite() && *m >= 0.0)
        .map_or(0.0, |m| 2f64.powf(m.min(12.0)) as f32)
}

/// What a camera chain carries (each the first found from the named node down).
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct Chain {
    pub field: Option<f32>,
    pub zoom: Option<Vec<f32>>,
    pub pitch: Option<(f64, f64)>,
    pub near: Option<f32>,
    pub mech: Option<Pendulum>,
    pub shock: Option<Pendulum>,
    pub turn: Option<TurnLimits>,
    /// `FollowParent` `Rotation` flags.
    pub follow: Option<[u8; 3]>,
    pub effects: Option<CameraEffects>,
    pub free_caps: Option<FreeCaps>,
    pub turn_rate: Option<f64>,
}

impl Chain {
    /// The chain of the library node `name` (at most eight nodes deep); `None` without it.
    pub fn read(scene: &Scene, name: &str) -> Option<Self> {
        let mut node = scene.node_by_name(name)?;
        let mut chain = Self::default();
        for _ in 0..8 {
            for c in scene.controllers_of(node.id) {
                if let Ok(ControllerBody::Tree(t)) = controllers::decode(c) {
                    chain.take(&c.class, &t);
                }
            }
            let mut children = scene.children(node.id);
            match (children.next(), children.next()) {
                (Some(child), None) => node = child,
                _ => break,
            }
        }
        Some(chain)
    }

    /// Takes what controller `class` with tree `t` gives, where nothing came before.
    fn take(&mut self, class: &str, t: &PropertyTree) {
        match class {
            "CameraParams" => {
                self.field = self.field.or(f(t, "AngularAngle").filter(|a| *a > 1.0));
                self.near = self.near.or(f(t, "ClipDistance").filter(|n| *n > 0.0));
            }
            "Optical" => self.zoom = self.zoom.take().or_else(|| zoom_levels(t)),
            "RestrictedRotation" => {
                self.pitch = self.pitch.or(range(t, "Elevation"));
                self.turn = self.turn.or_else(|| TurnLimits::read(t));
            }
            "AxisRotation" if t.get("Axe").and_then(Value::as_i32) == Some(0) => {
                self.pitch = self.pitch.or(range(t, "Angles"));
            }
            "FollowParent" => {
                self.follow = self.follow.or(match t.get("Rotation") {
                    Some(Value::U8x3(r)) => Some(*r),
                    _ => None,
                });
            }
            "CameraEffects" => self.effects = self.effects.or(Some(CameraEffects::read(t))),
            "FreeMove" => self.free_caps = self.free_caps.or_else(|| FreeCaps::read(t, "")),
            "SphericalMove" => self.turn_rate = self.turn_rate.or(spherical_turn_rate(t)),
            "MechShocksPendulum" => {
                self.mech = self
                    .mech
                    .or_else(|| Pendulum::read(t, "CMechPendulum.CElasticPendulum"));
            }
            "ShocksCollision" => {
                self.shock = self.shock.or_else(|| Pendulum::read(t, "CElasticPendulum"));
            }
            _ => {}
        }
    }

    /// Overwrites `cam` with what the chain gives. The chain was read: a pendulum, a lens or
    /// an orbit it lacks is absent, and without a `RestrictedRotation` it turns as its
    /// `FollowParent` follows ([`TurnLimits::following`]).
    pub fn apply(self, cam: &mut StationCamera) {
        if let Some(a) = self.field {
            cam.field_deg = f64::from(a);
        }
        if let Some(z) = self.zoom {
            cam.zoom_levels = z.into();
        }
        if let Some(p) = self.pitch {
            cam.pitch_deg = p;
        }
        if let Some(n) = self.near {
            cam.near = n;
        }
        cam.sway = CameraSway {
            mech: self.mech,
            shock: self.shock,
        };
        cam.turn = self
            .turn
            .unwrap_or_else(|| TurnLimits::following(self.follow));
        cam.effects = self.effects;
        cam.turn_rate = self.turn_rate;
    }
}

fn f(t: &PropertyTree, key: &str) -> Option<f32> {
    t.get(key).and_then(Value::as_f32)
}

/// `Optical.ZoomLevels` (levels of at least 1); `None` without any.
fn zoom_levels(t: &PropertyTree) -> Option<Vec<f32>> {
    let v = match t.get("ZoomLevels")? {
        Value::Floats(f) => f.clone(),
        Value::Array(a) => a.iter().filter_map(Value::as_f32).collect(),
        _ => return None,
    };
    let v: Vec<f32> = v.into_iter().filter(|z| *z >= 1.0).collect();
    (!v.is_empty()).then_some(v)
}

/// `Min`/`Max` of a struct property in degrees; `None` when both are 0 (no limit).
fn range(t: &PropertyTree, key: &str) -> Option<(f64, f64)> {
    let v = t.get(key)?;
    let g = |k: &str| v.get(k).and_then(Value::as_f32).map(f64::from);
    let (lo, hi) = (g("Min")?, g("Max")?);
    (lo != 0.0 || hi != 0.0).then_some((lo.min(hi), lo.max(hi)))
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

    #[test]
    fn a_chain_takes_the_first_of_each_and_lacks_what_it_lacks() {
        let mut c = Chain::default();
        c.take(
            "FollowParent",
            &tree(vec![prop("Rotation", Value::U8x3([0, 1, 0]))]),
        );
        c.take(
            "SphericalMove",
            &tree(vec![prop(
                "FreeMove",
                Value::Struct(vec![prop("RotationSpeed", Value::Float(120.0))]),
            )]),
        );
        let lens = |d: f32| {
            tree(vec![
                prop("DropsDuration", Value::Float(d)),
                prop("BlurDuration", Value::Float(1.0)),
                prop("Radius", Value::Float(0.03)),
            ])
        };
        c.take("CameraEffects", &lens(1.6));
        c.take("CameraEffects", &lens(9.0));
        let mut cam = super::super::STOCK_CAMERAS.deck_gun.clone();
        c.apply(&mut cam);
        // A follower of the heading only: level, all round.
        assert_eq!(cam.turn, TurnLimits::FREE);
        assert_eq!(cam.effects.map(|e| e.drops_s), Some(1.6));
        assert!((cam.turn_rate.unwrap() - 120f64.to_radians()).abs() < 1e-12);
        // No pendulum in the chain: none.
        assert_eq!(cam.sway, CameraSway::NONE);
        // An empty chain: no lens, no orbit.
        let mut bare = super::super::STOCK_CAMERAS.ship.clone();
        Chain::default().apply(&mut bare);
        assert_eq!((bare.effects, bare.turn_rate), (None, None));
    }

    #[test]
    fn the_blur_effect_reaches_two_to_its_mip_level() {
        assert_eq!(blur_effect_px(b"[BlurEffect]\nMaxBlurMipMap=4\n"), 16.0);
        assert_eq!(blur_effect_px(b"[Other]\nX=1\n"), 0.0);
    }
}
