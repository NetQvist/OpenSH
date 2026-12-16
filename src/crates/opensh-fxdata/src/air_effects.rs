//! The aircraft's effects from the data (`documentation/rendering/effects/particles.md`,
//! "Aircraft"; notes: `notes/formats/controllers/dat-effects.md`, "Aircraft effects"):
//!
//! - **Damage**: the damage zones of `Zones.cfg` link the particle library's aircraft
//!   effects with the damage share at which each starts (`Effect<n>=#plane_damaged, 20`):
//!   the smoke trail (`#plane_damaged`, OAE's `#plane_smoke`), the burning trail
//!   (`#plane_on_fire`) and the splinter burst (`#Plane_splinter_explosion`). The aircraft's
//!   zones are those linking an effect whose name holds `plane` (*our reading*: the zones'
//!   names do not say which unit kind they belong to; the library names its aircraft effects
//!   so). The simulation keeps one health per aircraft, so each effect starts at the least
//!   damage any zone gives it (*our reading*).
//! - **Crash**: the aircraft models' `WaterInteraction` creates the library's
//!   `#Plane_splinter_explosion_on_water` when the fuselage meets the sea. Every stock
//!   aircraft model and all but a few of the packs' link the same one, so the first model
//!   with a link gives it (*our choice*: reading every aircraft model at load costs tens of
//!   megabytes in the packs).
//!
//! Read once at load with the weapons' other effects (`crate::data_effects`).

use opensh_assets::particle_gen;
use opensh_formats::container::ObjectId;
use opensh_formats::controllers::{self, Value};
use opensh_formats::ini::{Comments, Ini};
use opensh_formats::scene::Scene;
use opensh_render::DataEffectId;
use opensh_vfs::Vfs;

/// The damage zones' file (the zones' effect links).
pub const ZONES_CFG: &str = "data/Zones.cfg";
/// The aircraft's folder (their models carry the crash link).
const AIR: &str = "data/Air";

/// A trail an aircraft leaves from a damage on.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AircraftTrail {
    /// Damage share (0 … 1) from which it runs.
    pub damage: f32,
    pub effect: DataEffectId,
    /// It burns: the effect has added (flame) bitmaps.
    pub burning: bool,
}

/// The aircraft's data effects.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct AircraftEffects {
    /// The running trails, rising in damage.
    pub trails: Vec<AircraftTrail>,
    /// The one-off burst when the damage passes its share (`#Plane_splinter_explosion`;
    /// at 1: when shot down).
    pub splinter: Option<(f32, DataEffectId)>,
    /// Striking the sea.
    pub crash: Option<DataEffectId>,
}

impl AircraftEffects {
    /// The trail of an aircraft with `damage` (0 … 1): the one starting last at or below
    /// it; `None` below every trail's start.
    pub fn trail(&self, damage: f32) -> Option<AircraftTrail> {
        self.trails
            .iter()
            .filter(|t| t.damage <= damage)
            .max_by(|a, b| a.damage.total_cmp(&b.damage))
            .copied()
    }

    /// Whether a fall of health from `before` to `after` (0 … 1) passes the splinter
    /// burst's start: its effect if so.
    pub fn splinter_between(&self, before: f32, after: f32) -> Option<DataEffectId> {
        let (at, id) = self.splinter?;
        let (d0, d1) = (1.0 - before, 1.0 - after);
        (d0 < at && d1 >= at).then_some(id)
    }
}

/// The aircraft zones' links of `Zones.cfg`: each `#plane…` effect name (as written) with
/// the least damage share any zone gives it, in file order.
pub fn zone_links(ini: &Ini) -> Vec<(String, f32)> {
    let mut out: Vec<(String, f32)> = Vec::new();
    for s in &ini.sections {
        for e in &s.entries {
            if !e.key.to_ascii_lowercase().starts_with("effect") {
                continue;
            }
            let mut parts = e.value.split(',');
            let name = parts.next().unwrap_or("").trim();
            if !name.to_ascii_lowercase().contains("plane") {
                continue;
            }
            let Some(start) = parts.next().and_then(|v| v.trim().parse::<f32>().ok()) else {
                continue;
            };
            let share = (start / 100.0).clamp(0.0, 1.0);
            match out.iter_mut().find(|(n, _)| n.eq_ignore_ascii_case(name)) {
                Some(l) => l.1 = l.1.min(share),
                None => out.push((name.to_string(), share)),
            }
        }
    }
    out
}

/// Registers an effect: the node of a scene, as `crate::data_effects` does for the particle
/// library's.
pub(crate) type Register<'a> = dyn FnMut(&Scene, ObjectId) -> Option<DataEffectId> + 'a;

/// Reads the aircraft's effects of the data set: the zones' links and the crash link of the
/// first aircraft model carrying one, each registered through `register` (`library`: the
/// particle library).
pub(crate) fn read(vfs: &Vfs, library: &Scene, register: &mut Register<'_>) -> AircraftEffects {
    let mut out = AircraftEffects::default();
    let ini = vfs
        .read(ZONES_CFG)
        .map(|b| Ini::parse(&b, Comments::Inline))
        .unwrap_or_default();
    for (name, damage) in zone_links(&ini) {
        let Some(node) = library.node_by_name(&name).map(|n| n.id) else {
            tracing::debug!("aircraft effect {name} not in the particle library");
            continue;
        };
        let gens = particle_gen::effect(library, node);
        let Some(effect) = register(library, node) else {
            continue;
        };
        // A generator that keeps running (`RunMode` 1 or 2) makes a trail; all of them
        // running once, a burst.
        if gens.iter().any(|g| g.generator.run_mode != 0) {
            let burning = gens.iter().any(|g| {
                g.generator
                    .bitmaps
                    .iter()
                    .any(|b| b.blending == particle_gen::Blending::Additive)
            });
            out.trails.push(AircraftTrail {
                damage,
                effect,
                burning,
            });
        } else if out.splinter.is_none_or(|(d, _)| damage < d) {
            out.splinter = Some((damage, effect));
        }
    }
    out.trails.sort_by(|a, b| a.damage.total_cmp(&b.damage));
    out.crash = crash_link(vfs, library).and_then(|node| register(library, node));
    tracing::info!(
        "aircraft effects: {} trails, splinter {:?}, crash {:?}",
        out.trails.len(),
        out.splinter,
        out.crash
    );
    out
}

/// The particle-library node the first aircraft model (in path order) creates when it meets
/// the sea (its `WaterInteraction.CreateObject`).
fn crash_link(vfs: &Vfs, library: &Scene) -> Option<ObjectId> {
    let mut models: Vec<String> = vfs
        .files_in(AIR)
        .into_iter()
        .map(|e| e.path.clone())
        .filter(|p| p.to_ascii_lowercase().ends_with(".dat"))
        .collect();
    models.sort();
    models.into_iter().find_map(|path| {
        let dat = opensh_assets::shared::unit_scene(vfs, &path).ok()?;
        dat.controllers
            .iter()
            .filter(|c| c.class == "WaterInteraction")
            .filter_map(|c| controllers::decode(c).ok())
            .filter_map(|b| b.tree()?.get("CreateObject").and_then(Value::as_id))
            .find(|id| !id.is_none() && library.node(*id).is_some())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zone_links_take_the_least_damage_of_each_aircraft_effect() {
        let ini = Ini::parse_str(
            "[F_PlaneEngine]\nEffect1=#plane_damaged, 20\nEffect2=#plane_on_fire, 60\n\
             [F_PlaneFuelBunker]\nEffect1=#plane_on_fire, 30\n\
             [HB_WingsFront]\n;Effect1=#Plane_splinter_explosion, 100\n\
             [LB_WingsFront]\nEffect2=#Plane_splinter_explosion, 70\n\
             [Hold]\nEffect1=#Fire_small, 40\n",
            Comments::Inline,
        );
        assert_eq!(
            zone_links(&ini),
            vec![
                ("#plane_damaged".to_string(), 0.2),
                ("#plane_on_fire".to_string(), 0.3),
                ("#Plane_splinter_explosion".to_string(), 0.7),
            ]
        );
        let fx = AircraftEffects {
            trails: vec![
                AircraftTrail {
                    damage: 0.2,
                    effect: DataEffectId(1),
                    burning: false,
                },
                AircraftTrail {
                    damage: 0.3,
                    effect: DataEffectId(2),
                    burning: true,
                },
            ],
            splinter: Some((0.7, DataEffectId(3))),
            crash: None,
        };
        assert_eq!(fx.trail(0.1), None);
        assert_eq!(fx.trail(0.25).map(|t| t.effect), Some(DataEffectId(1)));
        assert!(fx.trail(1.0).is_some_and(|t| t.burning));
        assert_eq!(fx.splinter_between(0.4, 0.25), Some(DataEffectId(3)));
        assert_eq!(fx.splinter_between(0.25, 0.1), None);
    }
}
