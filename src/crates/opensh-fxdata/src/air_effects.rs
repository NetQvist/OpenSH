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
//! - **Crash**: each aircraft model's `WaterInteraction` creates a library effect (usually
//!   `#Plane_splinter_explosion_on_water`) when the fuselage meets the sea. Every aircraft
//!   model's own link is read, so a pack's aircraft linking another effect gets that one; the
//!   first link found stays the fallback for a model not among them.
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
    /// Striking the sea: the first link any aircraft model has (the fallback of
    /// [`AircraftEffects::crash_for`]).
    pub crash: Option<DataEffectId>,
    /// Each aircraft model's own crash link (model path as the data set lists it; `None`:
    /// the model links none), in path order.
    pub crash_by_model: Vec<(String, Option<DataEffectId>)>,
}

impl AircraftEffects {
    /// The crash effect of the aircraft with model `model` (a path, case ignored): its own
    /// link; a model without one has none; a model not read falls back to [`Self::crash`].
    pub fn crash_for(&self, model: &str) -> Option<DataEffectId> {
        match self
            .crash_by_model
            .iter()
            .find(|(p, _)| p.eq_ignore_ascii_case(model))
        {
            Some((_, effect)) => *effect,
            None => self.crash,
        }
    }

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

/// Reads the aircraft's effects of the data set: the zones' links and the crash link of each
/// aircraft model, each registered through `register` (`library`: the particle library).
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
    let links = crash_links(vfs, library);
    out.crash_by_model = register_crashes(&links, |node| register(library, node));
    out.crash = out.crash_by_model.iter().find_map(|(_, e)| *e);
    tracing::info!(
        "aircraft effects: {} trails, splinter {:?}, crash {:?}, {} models",
        out.trails.len(),
        out.splinter,
        out.crash,
        out.crash_by_model.len()
    );
    out
}

/// Registers the effect of each distinct crash link once; every model keeps its own.
fn register_crashes(
    links: &[(String, Option<ObjectId>)],
    mut register: impl FnMut(ObjectId) -> Option<DataEffectId>,
) -> Vec<(String, Option<DataEffectId>)> {
    let mut done: Vec<(ObjectId, Option<DataEffectId>)> = Vec::new();
    links
        .iter()
        .map(|(path, node)| {
            let effect = node.and_then(|n| match done.iter().find(|(d, _)| *d == n) {
                Some((_, e)) => *e,
                None => {
                    let e = register(n);
                    done.push((n, e));
                    e
                }
            });
            (path.clone(), effect)
        })
        .collect()
}

/// The particle-library node each aircraft model (path order) creates when it meets the sea
/// (its `WaterInteraction.CreateObject`); `None`: it links none.
fn crash_links(vfs: &Vfs, library: &Scene) -> Vec<(String, Option<ObjectId>)> {
    let mut models: Vec<String> = vfs
        .files_in(AIR)
        .into_iter()
        .map(|e| e.path.clone())
        .filter(|p| p.to_ascii_lowercase().ends_with(".dat"))
        .collect();
    models.sort();
    models
        .into_iter()
        .filter_map(|path| {
            let dat = opensh_assets::shared::unit_scene(vfs, &path).ok()?;
            let node = dat
                .controllers
                .iter()
                .filter(|c| c.class == "WaterInteraction")
                .filter_map(|c| controllers::decode(c).ok())
                .filter_map(|b| b.tree()?.get("CreateObject").and_then(Value::as_id))
                .find(|id| !id.is_none() && library.node(*id).is_some());
            Some((path, node))
        })
        .collect()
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
            crash_by_model: Vec::new(),
        };
        assert_eq!(fx.trail(0.1), None);
        assert_eq!(fx.trail(0.25).map(|t| t.effect), Some(DataEffectId(1)));
        assert!(fx.trail(1.0).is_some_and(|t| t.burning));
        assert_eq!(fx.splinter_between(0.4, 0.25), Some(DataEffectId(3)));
        assert_eq!(fx.splinter_between(0.25, 0.1), None);
    }

    #[test]
    fn each_model_keeps_its_own_crash_link() {
        let (a, b) = (ObjectId(11), ObjectId(22));
        let links = vec![
            ("data/Air/A/A.dat".to_string(), Some(a)),
            ("data/Air/B/B.dat".to_string(), Some(b)),
            ("data/Air/C/C.dat".to_string(), None),
            ("data/Air/D/D.dat".to_string(), Some(a)),
        ];
        let mut calls = Vec::new();
        let by_model = register_crashes(&links, |n| {
            calls.push(n);
            Some(DataEffectId(if n == a { 5 } else { 6 }))
        });
        // Each distinct link registers once.
        assert_eq!(calls, vec![a, b]);
        let fx = AircraftEffects {
            crash: by_model.iter().find_map(|(_, e)| *e),
            crash_by_model: by_model,
            ..AircraftEffects::default()
        };
        assert_eq!(fx.crash, Some(DataEffectId(5)));
        assert_eq!(fx.crash_for("data/Air/A/A.dat"), Some(DataEffectId(5)));
        assert_eq!(fx.crash_for("DATA/air/b/B.dat"), Some(DataEffectId(6)));
        assert_eq!(fx.crash_for("data/Air/C/C.dat"), None);
        assert_eq!(fx.crash_for("data/Air/D/D.dat"), Some(DataEffectId(5)));
        // A model not read falls back to the first link.
        assert_eq!(fx.crash_for("data/Air/Z/Z.dat"), Some(DataEffectId(5)));
    }

    /// The aircraft models' crash links of the three data sets (`OPENSH_DATA`,
    /// `OPENSH_DATA_OAE`, `OPENSH_DATA_GWX`): counts per set.
    #[test]
    #[ignore = "reads the real data sets"]
    fn real_data_crash_links() {
        for var in ["OPENSH_DATA", "OPENSH_DATA_OAE", "OPENSH_DATA_GWX"] {
            let Some(root) = opensh_testkit::data_root(var) else {
                eprintln!("skipped: {var} not set");
                continue;
            };
            let vfs = Vfs::new([root]).expect("data root readable");
            let library = Scene::parse(
                &vfs.read(opensh_assets::particle_gen::PARTICLE_LIBRARY)
                    .unwrap(),
            )
            .expect("particle library");
            let links = crash_links(&vfs, &library);
            let mut names: Vec<String> = links
                .iter()
                .filter_map(|(_, n)| library.names.get(&(*n)?).cloned())
                .collect();
            names.sort();
            names.dedup();
            let linked = links.iter().filter(|(_, n)| n.is_some()).count();
            println!(
                "{var}: {} models, {linked} link a crash, distinct {names:?}",
                links.len()
            );
        }
    }
}
