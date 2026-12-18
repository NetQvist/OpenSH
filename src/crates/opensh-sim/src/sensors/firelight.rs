//! The light a fire casts on the targets of the enemy's eyes (twoteam/ai_escorts_spec_two_team.md
//! 2.4, "The light on the target", "Which effects carry a light" (A); answers_round9_sensors
//! gfxflood r7 AI 2.4 (A)): a fire lights only where its effect in the data set's particle
//! library (`data/Library/particles.dat`) carries a light object, and the light stands where
//! the fire burns, its own height above the effect. As read by the analysis team, stock's and
//! GWX's fire effects carry none (a burning ship there lights nothing) and OAE's carry some;
//! this module reads that from the data. Part of [`super`].

use glam::DVec3;
use opensh_formats::container::ObjectId;
use opensh_formats::scene::{NodeKind, Scene};
use opensh_vfs::Vfs;

use crate::fire::FireKind;
use crate::state::{SimState, UnitId};

/// The particle library's effects of each fire kind: the zones' small and big fires
/// (`Zones.cfg` `#Fire_small`, `#Fire_big`) and burning oil (its flames and its patch).
const SMALL: &[&str] = &["#Fire_small"];
/// See [`SMALL`].
const BIG: &[&str] = &["#Fire_big"];
/// See [`SMALL`].
const OIL: &[&str] = &["#Burnning_oil_fire", "#Burnning_oil"];

/// A light object under a fire effect: its height above the effect (m) and its range (m;
/// `None` when the light record gives none).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FireLight {
    pub height: f64,
    pub range: Option<f64>,
}

/// The data set's fire lights by fire kind (`None`: the kind's effect carries no light).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct FireLights {
    pub small: Option<FireLight>,
    pub big: Option<FireLight>,
    pub oil: Option<FireLight>,
}

impl FireLights {
    /// Reads the fire effects' lights from the data set's particle library (none without
    /// the file).
    pub fn load(vfs: &Vfs) -> Self {
        vfs.read("data/Library/particles.dat")
            .ok()
            .and_then(|b| Scene::parse(&b).ok())
            .map_or_else(Self::default, |scene| Self::of_scene(&scene))
    }

    /// [`Self::load`] from a parsed library.
    pub fn of_scene(scene: &Scene) -> Self {
        Self {
            small: light_under(scene, SMALL),
            big: light_under(scene, BIG),
            oil: light_under(scene, OIL),
        }
    }

    /// The light of a fire of `kind`.
    pub fn of(&self, kind: FireKind) -> Option<FireLight> {
        match kind {
            FireKind::Small => self.small,
            FireKind::Big => self.big,
            FireKind::Oil => self.oil,
        }
    }
}

/// The first light object found under the effect named by one of `names` (with or without
/// its leading `#`), depth first: its height above the effect's root (the nodes'
/// translations summed; their rotations left out, *ours*) and range, in metres.
fn light_under(scene: &Scene, names: &[&str]) -> Option<FireLight> {
    let root = names.iter().find_map(|n| {
        scene
            .node_by_name(n)
            .or_else(|| scene.node_by_name(n.trim_start_matches('#')))
    })?;
    let mut todo: Vec<(ObjectId, glam::Vec3)> = vec![(root.id, glam::Vec3::ZERO)];
    while let Some((id, offset)) = todo.pop() {
        for n in scene.children(id) {
            let at = offset + opensh_assets::frame::point(n.translation);
            if let NodeKind::Light(l) = &n.kind {
                return Some(FireLight {
                    height: f64::from(at.y),
                    range: l
                        .range
                        .filter(|r| r.is_finite() && *r > 0.0)
                        .map(|r| f64::from(r * opensh_assets::frame::UNIT_METRES)),
                });
            }
            todo.push((n.id, at));
        }
    }
    None
}

/// One fire's light this tick: where it stands, whose fire it is, how strongly the fire
/// burns (0..1) and the light's range.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct LightPoint {
    owner: UnitId,
    position: DVec3,
    intensity: f64,
    range: Option<f64>,
}

/// Every fire light burning now: each burning zone of a ship whose fire kind's effect
/// carries a light, at the zone's fire, and each patch of burning oil.
pub(super) fn points(state: &SimState) -> Vec<LightPoint> {
    let lights = state.sensors.fire_lights;
    let mut out = Vec::new();
    if lights == FireLights::default() {
        return out;
    }
    for id in state.live_ids() {
        let Some(body) = state.bodies.get(id.index()) else {
            continue;
        };
        let (fwd, right) = (
            body.forward(),
            DVec3::new(body.heading.cos(), 0.0, body.heading.sin()),
        );
        for s in state.fire.spots(id) {
            let Some(l) = lights.of(s.kind) else {
                continue;
            };
            // Model space: +X starboard, +Y up, −Z bow.
            let p = s.position;
            out.push(LightPoint {
                owner: id,
                position: body.position + right * p.x + DVec3::Y * (p.y + l.height) - fwd * p.z,
                intensity: s.intensity * if s.kind == FireKind::Small { 0.5 } else { 1.0 },
                range: l.range,
            });
        }
    }
    if let Some(l) = lights.oil {
        for o in state.fire.oil() {
            out.push(LightPoint {
                owner: o.source,
                position: o.position + DVec3::Y * l.height,
                intensity: o.intensity,
                range: l.range,
            });
        }
    }
    out
}

/// The fire light on unit `t` at `at` (luminance × intensity, before the night factor):
/// [`crate::fire::FIRE_NIGHT_LIGHT`] × each fire's intensity × the distance term
/// ([`super::light_by_distance`]) from where its light stands to the target, a ship's own
/// fires always, any other fire light only within its range (2.4 (A)).
pub(super) fn lamp(points: &[LightPoint], t: UnitId, at: DVec3) -> f64 {
    points
        .iter()
        .filter_map(|p| {
            let d = (p.position - at).length();
            (p.owner == t || p.range.is_some_and(|r| d < r)).then(|| {
                crate::fire::FIRE_NIGHT_LIGHT
                    * p.intensity.clamp(0.0, 1.0)
                    * super::light_by_distance(d)
            })
        })
        .sum()
}

/// [`lamp`] on unit `t` where it is now, from every fire light burning (none read: 0).
pub(super) fn lamp_on(state: &SimState, t: UnitId) -> f64 {
    if state.sensors.fire_lights == FireLights::default() {
        return 0.0;
    }
    lamp(&points(state), t, state.bodies[t.index()].position)
}
