//! Torpedo classes and submarine torpedo fits from the original data.
//!
//! - Torpedo classes: the `amun_Torpedo` controllers (and the wrappers `amun_FaTorpedo`,
//!   `amun_LuTorpedo`, `amun_AcousticTorpedo`) of the torpedo library `.sim`
//!   (`notes/formats/sim/README.md`); names from the target nodes of the paired `.dat`.
//! - Submarine fits: the unit `.cfg` (`ClassName`), the unit `.sim` (`wpn_SubTorpedoSys`: tubes, `load_time`, `xfer_time`) and `Basic.cfg`
//!   (`[SUBMARINEn]` version names, `[SUBMARINE_AMMOn]` tubes and default load per year;
//!   `notes/content/rules/boats.md`).

use std::collections::BTreeMap;

use opensh_core::units::WAKE_DATA_UNIT;
use opensh_formats::controllers::{self, PropertyTree, Value};
use opensh_formats::ini::{Comments, Ini, Section};
use opensh_formats::scene::Scene;
use opensh_vfs::Vfs;

use super::{Guidance, KNOT, SurfaceWake, TorpedoParams};
use crate::data::DataError;
use crate::state::{ClassParams, UnitClass};

/// Virtual path of the torpedo library controllers.
pub const TORPEDO_SIM: &str = "data/Library/Torpedo.sim";
/// Virtual path of the torpedo library models (one root node per torpedo).
pub const TORPEDO_DAT: &str = "data/Library/Torpedo.dat";
/// Virtual path of the boat rules (`[SUBMARINE_AMMOn]`, crew rules, equipment tables).
pub const BASIC_CFG: &str = "data/Cfg/Basic.cfg";

/// Reads and parses [`BASIC_CFG`] (the one reader; callers decide what a missing file means).
pub(crate) fn read_basic(vfs: &Vfs) -> Result<Ini, DataError> {
    vfs.read(BASIC_CFG)
        .map(|b| Ini::parse(&b, Comments::Inline))
        .map_err(|e| DataError::NotFound(format!("{BASIC_CFG}: {e}")))
}

/// Seconds per unit of `wpn_SubTorpedoSys` `load_time` / `xfer_time` with a fresh (High)
/// crew and `RealisticReload` off: the stock medium boat's tube reload (1.32) is 79 s, the
/// large late boat's (0.35) 21 s, the deck transfer (6.6) 6.6 min. With the switch on the
/// times are [`super::REALISTIC_RELOAD_FACTOR`] times as long (8 min, 2 min of 3.5, 40 min).
/// Fitted to the observer's figures from play (2026-12-12) and the observed 120 s of the
/// default (Normal) crew; the unit of the data field itself is still Unknown (ADR 0012).
pub const RELOAD_SECONDS_PER_UNIT: f64 = 60.0;

/// The torpedo system of a submarine class with its default load for one year.
#[derive(Debug, Clone)]
pub struct SubmarineFit {
    /// Unit folder name.
    pub unit: String,
    /// `ClassName` of the unit `.cfg`.
    pub class_name: String,
    /// Bow tubes (tube indices `0..fore_tubes`).
    pub fore_tubes: u8,
    /// Stern tubes (after the bow tubes).
    pub aft_tubes: u8,
    /// Torpedo classes carried (indexed by the slots below).
    pub kinds: Vec<UnitClass>,
    /// Load of each tube, bow tubes first.
    pub tubes: Vec<Option<usize>>,
    /// Internal reserve of the bow room (`ForeResIntern` and `ForeResExtra`).
    pub fore_reserve: Vec<usize>,
    /// Internal reserve of the stern room (`AftResIntern`).
    pub aft_reserve: Vec<usize>,
    /// External (deck) containers, bow group (`ForeResExtern`); not used yet.
    pub fore_external: Vec<usize>,
    /// External containers, stern group (`AftResExtern`); not used yet.
    pub aft_external: Vec<usize>,
    /// Seconds to reload a bow tube (`Rooms.Fore.load_time` × [`RELOAD_SECONDS_PER_UNIT`]).
    pub fore_reload_seconds: f64,
    /// Seconds to reload a stern tube.
    pub aft_reload_seconds: f64,
    /// Seconds to move one torpedo from an external container (`External.Fore.xfer_time`).
    pub transfer_seconds: f64,
    /// The eject time (s): the torpedo slides out of the tube and starts its run at its end,
    /// and the door then closes (`eject_time`, [`eject_seconds`]).
    pub eject_seconds: f64,
    /// Places of the stores (`Basic.cfg` counts); zero = as many as loaded.
    pub slots: StoreSlots,
    /// The salvo presets of the unit `.cfg` `[Salvo]` (`1=1,3,2,4` …), in key order: the
    /// TDC's salvo knob positions (`crate::tdc::SALVO_PRESETS` at most).
    pub salvos: Vec<SalvoPreset>,
}

impl SubmarineFit {
    /// Splits the tubes of a fit that came from the unit `.sim` alone (no
    /// `[SUBMARINE_AMMOn]`: every tube a bow tube, no load) into bow and stern tubes by the
    /// boat's model: `mouths` are the tube mouths numbered by side
    /// ([`crate::physics::SubmarineParams::tube_mouths`]), a stern mouth lies aft of
    /// midships (z > 0). The OAE and GWX VIIF list five tubes and the model's fifth door
    /// opens aft, so it has four bow tubes and one stern tube. A fit from `Basic.cfg` is
    /// kept as the data gives it.
    pub fn split_by_model(&mut self, mouths: &[Option<[f64; 3]>]) {
        let from_sim = self.aft_tubes == 0
            && self.kinds.is_empty()
            && self.tubes.iter().all(Option::is_none)
            && self.slots == StoreSlots::default();
        let stern = mouths.iter().flatten().filter(|m| m[2] > 0.0).count();
        let tubes = usize::from(self.fore_tubes);
        if !from_sim || stern == 0 || stern > tubes || mouths.len() != tubes {
            return;
        }
        self.fore_tubes = (tubes - stern) as u8;
        self.aft_tubes = stern as u8;
    }
}

/// Places of a boat's torpedo stores: the `[SUBMARINE_AMMOn]` counts `ForeResIntern`,
/// `ForeResExtra` (the bow room's extra reserves under the floor plates, part of the bow
/// room's store), `AftResIntern`, `ForeResExtern`, `AftResExtern` *(data)*.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct StoreSlots {
    /// Bow room reserve places (`ForeResIntern`).
    pub fore_intern: usize,
    /// Bow room extra places (`ForeResExtra`), after the reserve places.
    pub fore_extra: usize,
    /// Stern room reserve places (`AftResIntern`).
    pub aft_intern: usize,
    /// Deck containers, bow group (`ForeResExtern`).
    pub fore_external: usize,
    /// Deck containers, stern group (`AftResExtern`).
    pub aft_external: usize,
}

/// All torpedo classes of the data, sorted by type index.
pub fn load_torpedo_classes(vfs: &Vfs) -> Result<Vec<UnitClass>, DataError> {
    let sim = read_scene(vfs, TORPEDO_SIM)?;
    let dat = read_scene(vfs, TORPEDO_DAT).ok();
    let wakes = dat.as_ref().map(surface_wakes).unwrap_or_default();
    let lengths = model_lengths(vfs, dat.is_some());
    let mut out = Vec::new();
    for c in &sim.controllers {
        let wrapped = match c.class.as_str() {
            "amun_Torpedo" => false,
            "amun_FaTorpedo" | "amun_LuTorpedo" | "amun_AcousticTorpedo" => true,
            _ => continue,
        };
        let body = controllers::decode(c).map_err(|e| invalid(TORPEDO_SIM, e))?;
        let Some(tree) = body.tree() else {
            return Err(invalid(
                TORPEDO_SIM,
                format!("{}: no property tree", c.class),
            ));
        };
        let mut params = torpedo_params(tree, &c.class, wrapped)
            .ok_or_else(|| invalid(TORPEDO_SIM, format!("{}: missing values", c.class)))?;
        let name = dat
            .as_ref()
            .and_then(|d| d.name(c.target))
            .map(torpedo_designation)
            .unwrap_or_else(|| format!("type{}", params.type_index));
        params.propulsion = super::Propulsion::of_designation(&name);
        params.surface_wake = wakes.get(&name.to_ascii_lowercase()).copied();
        if let Some(&length) = lengths.get(&c.target) {
            params.length = length;
        }
        out.push(UnitClass {
            name,
            model: TORPEDO_DAT.to_string(),
            params: ClassParams::Torpedo(params),
        });
    }
    if out.is_empty() {
        return Err(invalid(TORPEDO_SIM, "no torpedo controllers"));
    }
    out.sort_by_key(|c| match &c.params {
        ClassParams::Torpedo(p) => p.type_index,
        _ => i32::MAX,
    });
    Ok(out)
}

/// The class of `classes` ([`load_torpedo_classes`]) with designation `name`
/// (case-insensitive) or type index `name` as decimal text.
pub fn find_torpedo_class<'a>(classes: &'a [UnitClass], name: &str) -> Option<&'a UnitClass> {
    let by_type = name.trim().parse::<i32>().ok();
    classes.iter().find(|c| {
        c.name.eq_ignore_ascii_case(name)
            || matches!((&c.params, by_type), (ClassParams::Torpedo(p), Some(t)) if p.type_index == t)
    })
}

/// The surface wake strips of the torpedo library (`ShipWake` controllers), by the
/// lower-case designation of the node they sit on (`notes/content/units/weapon-models.md`: the
/// steam models carry one, the electric ones none).
fn surface_wakes(dat: &Scene) -> BTreeMap<String, SurfaceWake> {
    let mut out = BTreeMap::new();
    for c in dat.controllers.iter().filter(|c| c.class == "ShipWake") {
        let Some(name) = dat.name(c.target) else {
            continue;
        };
        let Ok(body) = controllers::decode(c) else {
            continue;
        };
        let Some(tree) = body.tree() else { continue };
        let time = tree.number("TotalWakeTime");
        let half = tree
            .get("StartParameters.RightVertex.StartPosition")
            .and_then(Value::as_vec2)
            .map(|v| v[0]);
        let pair = |a: &str, b: &str| {
            Some([
                tree.number(a)? * WAKE_DATA_UNIT,
                tree.number(b)? * WAKE_DATA_UNIT,
            ])
        };
        if let (Some(time), Some(half)) = (time, half)
            && time > 0.0
            && half > 0.0
        {
            out.insert(
                torpedo_designation(name).to_ascii_lowercase(),
                SurfaceWake {
                    half_width: f64::from(half) * WAKE_DATA_UNIT,
                    time,
                    opacity: pair(
                        "GlobalTransparency.MinOpacitySpeed",
                        "GlobalTransparency.FullOpacitySpeed",
                    ),
                    depths: pair("Height.MinHeight", "Height.MaxHeight"),
                },
            );
        }
    }
    out
}

/// The length (m) of each torpedo model of the library by its root node: the model's
/// bounding box along its axis (Z; body, screws and pistol), measured on the geometry
/// (`notes/content/units/weapon-models.md`: 7.1-7.5 m). Empty without the library model.
fn model_lengths(
    vfs: &Vfs,
    has_dat: bool,
) -> std::collections::HashMap<opensh_formats::container::ObjectId, f64> {
    let mut out = std::collections::HashMap::new();
    if !has_dat {
        return out;
    }
    let mut cache = opensh_assets::AssetCache::new();
    let mut b = opensh_assets::ModelBuilder::new(vfs, &mut cache);
    b.set_geometry_only(true);
    if b.add_file(TORPEDO_DAT, glam::Mat4::IDENTITY).is_err() {
        return out;
    }
    let Ok(scene) = b.scene(TORPEDO_DAT) else {
        return out;
    };
    for root in scene.roots() {
        let Some(node) = b.node_from(TORPEDO_DAT, root.id) else {
            continue;
        };
        if let Some(bounds) = b.model().subtree_bounds(node) {
            let length = f64::from(bounds.max.z - bounds.min.z);
            if length > 0.0 {
                out.insert(root.id, length);
            }
        }
    }
    out
}

/// The designation part of a torpedo library node name: the text after `_Torpedo_`
/// (e.g. `G7a_TI`), or the whole name.
pub fn torpedo_designation(node_name: &str) -> String {
    let lower = node_name.to_ascii_lowercase();
    match lower.find("_torpedo_") {
        Some(i) => node_name[i + "_torpedo_".len()..].to_string(),
        None => node_name.to_string(),
    }
}

/// Reads the `amun_Torpedo` values of a body (top level, or wrapped in a struct of that
/// name) and the wrapper's extras.
fn torpedo_params(tree: &PropertyTree, class: &str, wrapped: bool) -> Option<TorpedoParams> {
    let base = |key: &str| {
        if wrapped {
            tree.get(&format!("amun_Torpedo.{key}"))
        } else {
            tree.get(key)
        }
    };
    let f = |key: &str| base(key).and_then(Value::as_number);
    let speeds = base("Speeds")?
        .as_array()?
        .iter()
        .filter_map(|s| {
            let speed = s.get("speed")?.as_number()?;
            let range = s.get("range")?.as_number()?;
            Some((speed * KNOT, range))
        })
        .collect::<Vec<_>>();
    if speeds.is_empty() {
        return None;
    }
    let straight_run = || tree.number("straight_run").unwrap_or(0.0);
    let guidance = match class {
        "amun_FaTorpedo" => Guidance::Pattern {
            legs: tree
                .get("Ladder")
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(|l| l.get("leg_length")?.as_number())
                        .collect()
                })
                .unwrap_or_default(),
        },
        "amun_LuTorpedo" => Guidance::Programmed {
            straight_run: straight_run(),
        },
        "amun_AcousticTorpedo" => Guidance::Acoustic {
            straight_run: straight_run(),
        },
        _ => Guidance::Straight,
    };
    let defaults = TorpedoParams::default();
    Some(TorpedoParams {
        speeds,
        type_index: base("type").and_then(Value::as_i32)?,
        guidance,
        default_depth: f("depth").unwrap_or(defaults.default_depth),
        max_dive_angle: f("max_dive_angle").map_or(defaults.max_dive_angle, f64::to_radians),
        max_gyro_angle: f("max_turn_angle").map_or(defaults.max_gyro_angle, f64::to_radians),
        impulse: f("Detonating.impulse").unwrap_or(0.0),
        ..defaults
    })
}

/// Loads the torpedo fit of a submarine unit, with the default load of `year`.
///
/// `name` is the unit folder under `data/Submarine/` or the `.cfg` `ClassName`
/// (case-insensitive). Boats that `Basic.cfg` does not list (mod-only units) get the
/// `.sim` tube count as bow tubes and no load.
pub fn load_submarine_fit(vfs: &Vfs, name: &str, year: i32) -> Result<SubmarineFit, DataError> {
    load_submarine_fit_of(vfs, name, None, year)
}

/// [`load_submarine_fit`] for boat version `boat` (`[SUBMARINE<t>]` type and version,
/// e.g. `VIIC/41` on the VIIC hull): the tubes and load of that version's
/// `[SUBMARINE_AMMOn]`; `None` = the version the class name ends with.
pub fn load_submarine_fit_of(
    vfs: &Vfs,
    name: &str,
    boat: Option<(usize, usize)>,
    year: i32,
) -> Result<SubmarineFit, DataError> {
    let (unit, cfg_path, cfg) = find_submarine(vfs, name)?;
    let class_name = cfg.get("Unit", "ClassName").unwrap_or(&unit).to_string();
    let sim_path = format!("{}.sim", &cfg_path[..cfg_path.len() - 4]);
    let sys = torpedo_system(vfs, &sim_path)?;
    let classes = load_torpedo_classes(vfs)?;

    let mut fit = SubmarineFit {
        unit,
        class_name: class_name.clone(),
        fore_tubes: sys.tubes,
        aft_tubes: 0,
        kinds: Vec::new(),
        tubes: vec![None; sys.tubes as usize],
        fore_reserve: Vec::new(),
        aft_reserve: Vec::new(),
        fore_external: Vec::new(),
        aft_external: Vec::new(),
        fore_reload_seconds: sys.fore_load * RELOAD_SECONDS_PER_UNIT,
        aft_reload_seconds: sys.aft_load * RELOAD_SECONDS_PER_UNIT,
        transfer_seconds: sys.transfer * RELOAD_SECONDS_PER_UNIT,
        eject_seconds: sys.eject,
        slots: StoreSlots::default(),
        salvos: salvo_presets(&cfg),
    };
    let basic = read_basic(vfs)?;
    let ammo = match boat {
        Some(b) => crate::fit::ammo_section(&basic, b),
        None => ammo_section(&basic, &class_name),
    };
    let Some(ammo) = ammo else {
        tracing::debug!(%class_name, "no [SUBMARINE_AMMOn] for this class: tubes empty");
        return Ok(fit);
    };
    let count = |k: &str| ammo.get_i64(k).unwrap_or(0).max(0) as usize;
    fit.fore_tubes = count("ForeTubes") as u8;
    fit.aft_tubes = count("AftTubes") as u8;
    let row = year_row(ammo, year);
    let mut kinds: BTreeMap<i64, Option<usize>> = BTreeMap::new();
    let mut slots = |prefix: &str, n: usize, fit: &mut SubmarineFit| -> Vec<Option<usize>> {
        (0..n)
            .map(|i| {
                let t = ammo.get_i64(&format!("{prefix}{row}{i}"))?;
                if t < 0 {
                    return None;
                }
                *kinds.entry(t).or_insert_with(|| {
                    let class = classes.iter().find(
                        |c| matches!(&c.params, ClassParams::Torpedo(p) if i64::from(p.type_index) == t),
                    );
                    if class.is_none() {
                        tracing::warn!(t, "loadout names a torpedo type without a class");
                    }
                    class.map(|c| {
                        fit.kinds.push(c.clone());
                        fit.kinds.len() - 1
                    })
                })
            })
            .collect()
    };
    let fore = slots("ForeTube", count("ForeTubes"), &mut fit);
    let aft = slots("AftTubes", count("AftTubes"), &mut fit);
    fit.tubes = fore.into_iter().chain(aft).collect();
    let flat = |v: Vec<Option<usize>>| v.into_iter().flatten().collect::<Vec<_>>();
    fit.fore_reserve = flat(slots("ForeResIntern", count("ForeResIntern"), &mut fit));
    let extra = flat(slots("ForeResExtra", count("ForeResExtra"), &mut fit));
    fit.fore_reserve.extend(extra);
    fit.aft_reserve = flat(slots("AftResIntern", count("AftResIntern"), &mut fit));
    fit.fore_external = flat(slots("ForeResExtern", count("ForeResExtern"), &mut fit));
    fit.aft_external = flat(slots("AftResExtern", count("AftResExtern"), &mut fit));
    fit.slots = StoreSlots {
        fore_intern: count("ForeResIntern"),
        fore_extra: count("ForeResExtra"),
        aft_intern: count("AftResIntern"),
        fore_external: count("ForeResExtern"),
        aft_external: count("AftResExtern"),
    };
    if fit.tubes.len() != sys.tubes as usize {
        tracing::warn!(
            %class_name,
            cfg = fit.tubes.len(),
            sim = sys.tubes,
            "tube count differs between Basic.cfg and the unit .sim"
        );
    }
    Ok(fit)
}

/// Most tubes in one salvo preset (the data's largest has 6).
pub const SALVO_TUBES: usize = 8;

/// One `[Salvo]` row: its tubes (0-based) in the order the data lists them, which is the
/// order the salvo knob's face shows them ("I, III, II, IV"; observed by an agent playing
/// the original stock game, 2026-12-13, from the observer's screenshots).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SalvoPreset {
    tubes: [u8; SALVO_TUBES],
    len: u8,
}

impl SalvoPreset {
    /// A preset from 0-based tubes (at most [`SALVO_TUBES`]; tubes above 15 and repeats
    /// are dropped).
    pub fn new(tubes: &[u8]) -> Self {
        let mut p = Self::default();
        for &t in tubes {
            if t < 16 && !p.tubes().contains(&t) && usize::from(p.len) < SALVO_TUBES {
                p.tubes[usize::from(p.len)] = t;
                p.len += 1;
            }
        }
        p
    }

    /// The tubes (0-based) in the data's order.
    pub fn tubes(&self) -> &[u8] {
        &self.tubes[..usize::from(self.len)]
    }

    /// The tubes as a mask (bit n = tube n).
    pub fn mask(&self) -> u16 {
        self.tubes().iter().fold(0, |m, &t| m | 1 << t)
    }

    /// No tubes (an empty knob position).
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }
}

/// The `[Salvo]` presets of a unit `.cfg` by key number (`1`, `2`, …); tube numbers
/// outside 1..=16 and keys that are not numbers are skipped.
pub fn salvo_presets(cfg: &Ini) -> Vec<SalvoPreset> {
    let Some(section) = cfg.section("Salvo") else {
        return Vec::new();
    };
    let mut rows: Vec<(u32, SalvoPreset)> = section
        .pairs()
        .into_iter()
        .filter_map(|(key, value)| {
            let n = key.trim().parse::<u32>().ok()?;
            let tubes: Vec<u8> = value
                .split(',')
                .filter_map(|t| t.trim().parse::<u8>().ok())
                .filter(|t| (1..=16).contains(t))
                .map(|t| t - 1)
                .collect();
            let preset = SalvoPreset::new(&tubes);
            (!preset.is_empty()).then_some((n, preset))
        })
        .collect();
    rows.sort_by_key(|&(n, _)| n);
    rows.into_iter().map(|(_, m)| m).collect()
}

/// Values of `wpn_SubTorpedoSys`.
struct TorpedoSystem {
    tubes: u8,
    fore_load: f64,
    aft_load: f64,
    transfer: f64,
    eject: f64,
}

fn torpedo_system(vfs: &Vfs, path: &str) -> Result<TorpedoSystem, DataError> {
    let scene = read_scene(vfs, path)?;
    let c = scene
        .controllers
        .iter()
        .find(|c| c.class == "wpn_SubTorpedoSys")
        .ok_or_else(|| invalid(path, "no wpn_SubTorpedoSys"))?;
    let body = controllers::decode(c).map_err(|e| invalid(path, e))?;
    let tree = body
        .tree()
        .ok_or_else(|| invalid(path, "wpn_SubTorpedoSys: no property tree"))?;
    let f = |k: &str| tree.number(k).unwrap_or(0.0);
    Ok(TorpedoSystem {
        tubes: tree
            .get("Tubes")
            .and_then(Value::as_array)
            .map_or(0, |a| a.len() as u8),
        fore_load: f("Rooms.Fore.load_time"),
        aft_load: f("Rooms.Aft.load_time"),
        transfer: f("External.Fore.xfer_time"),
        eject: eject_seconds(tree.number("eject_time")),
    })
}

/// The eject time of a torpedo system's `eject_time` (s): [`super::EJECT_SECONDS`] when not
/// set (absent, zero or not a number), never under [`super::EJECT_MIN_SECONDS`]
/// (twoteam/behaviour_spec_two_team.md 3.4 (A)).
pub(super) fn eject_seconds(data: Option<f64>) -> f64 {
    data.filter(|t| t.is_finite() && *t > 0.0)
        .unwrap_or(super::EJECT_SECONDS)
        .max(super::EJECT_MIN_SECONDS)
}

/// Finds a submarine unit by folder name or `ClassName`: (folder, cfg path, cfg).
pub(crate) fn find_submarine(vfs: &Vfs, name: &str) -> Result<(String, String, Ini), DataError> {
    // Fast path: the folder name (a listing of the data costs far more than a lookup).
    let direct = format!("data/Submarine/{name}/{name}.cfg");
    if let Some(e) = vfs.entry(&direct) {
        let cfg = vfs
            .read(&e.path)
            .map(|b| Ini::parse(&b, Comments::Inline))
            .map_err(|err| DataError::NotFound(format!("{}: {err}", e.path)))?;
        let folder = e.path.rsplit('/').nth(1).unwrap_or(name).to_string();
        return Ok((folder, e.path.clone(), cfg));
    }
    for e in vfs.files_in("data/Submarine") {
        if e.extension() != "cfg" {
            continue;
        }
        let mut parts = e.path.rsplit('/');
        let (Some(file), Some(folder)) = (parts.next(), parts.next()) else {
            continue;
        };
        let stem = &file[..file.len() - 4];
        if !stem.eq_ignore_ascii_case(folder) {
            continue;
        }
        let read = || {
            vfs.read(&e.path)
                .map(|b| Ini::parse(&b, Comments::Inline))
                .map_err(|err| DataError::NotFound(format!("{}: {err}", e.path)))
        };
        if folder.eq_ignore_ascii_case(name) {
            return Ok((folder.to_string(), e.path.clone(), read()?));
        }
        let cfg = read()?;
        if cfg
            .get("Unit", "ClassName")
            .is_some_and(|c| c.eq_ignore_ascii_case(name))
        {
            return Ok((folder.to_string(), e.path.clone(), cfg));
        }
    }
    Err(DataError::NotFound(name.to_string()))
}

/// The `[SUBMARINE_AMMOn]` section of a class: its version is the `[SUBMARINEt]`
/// `Name<k>` that the `ClassName` ends with (longest match), e.g. `VIIC`.
pub(crate) fn ammo_section<'a>(basic: &'a Ini, class_name: &str) -> Option<&'a Section> {
    let lower = class_name.to_ascii_lowercase();
    let mut best: Option<(usize, i64, i64)> = None;
    for s in &basic.sections {
        let Some(t) = s
            .name
            .strip_prefix("SUBMARINE")
            .and_then(|n| n.parse::<i64>().ok())
        else {
            continue;
        };
        for e in &s.entries {
            let Some(k) = e
                .key
                .strip_prefix("Name")
                .and_then(|k| k.parse::<i64>().ok())
            else {
                continue;
            };
            let v = e.value.trim().to_ascii_lowercase();
            if !v.is_empty() && lower.ends_with(&v) && best.is_none_or(|(len, _, _)| v.len() > len)
            {
                let version = s.get_i64(&format!("Version{k}")).unwrap_or(k);
                best = Some((v.len(), t, version));
            }
        }
    }
    let (_, t, v) = best?;
    basic.sections.iter().find(|s| {
        s.name.starts_with("SUBMARINE_AMMO")
            && s.get_i64("Type") == Some(t)
            && s.get_i64("Version") == Some(v)
    })
}

/// Index of the loadout row for `year`: the last `Year<y>` not after it (the first row
/// for earlier years).
pub(crate) fn year_row(ammo: &Section, year: i32) -> usize {
    let n = ammo.get_i64("NbYears").unwrap_or(1).max(1) as usize;
    (0..n)
        .rev()
        .find(|y| {
            ammo.get_i64(&format!("Year{y}"))
                .is_some_and(|v| v <= i64::from(year))
        })
        .unwrap_or(0)
}

fn read_scene(vfs: &Vfs, path: &str) -> Result<Scene, DataError> {
    let bytes = vfs
        .read(path)
        .map_err(|e| DataError::NotFound(format!("{path}: {e}")))?;
    Scene::parse(&bytes).map_err(|e| invalid(path, e))
}

fn invalid(path: &str, message: impl ToString) -> DataError {
    DataError::Invalid {
        path: path.to_string(),
        message: message.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn salvo_presets_as_masks() {
        let ini = Ini::parse_str(
            "[Unit]\nClassName=X\n[Salvo]\n2=1,4\n1=1,3,2,4\nx=1\n3=0,17\n",
            Comments::Inline,
        );
        let p = salvo_presets(&ini);
        assert_eq!(
            p.iter().map(SalvoPreset::mask).collect::<Vec<_>>(),
            [0b1111, 0b1001]
        );
        assert_eq!(p[0].tubes(), [0, 2, 1, 3], "the data's order");
        assert!(salvo_presets(&Ini::parse_str("[Unit]\n", Comments::Inline)).is_empty());
    }

    #[test]
    fn designation_strips_library_prefix() {
        assert_eq!(torpedo_designation("XX_Torpedo_G7a_TI"), "G7a_TI");
        assert_eq!(torpedo_designation("other"), "other");
    }

    #[test]
    fn ammo_section_by_version_name() {
        let ini = Ini::parse_str(
            "[SUBMARINE1]\nVersion0=0\nName0=VIIB\nVersion1=1\nName1=VIIC\n\
             [SUBMARINE_AMMO2]\nType=1\nVersion=0\n[SUBMARINE_AMMO3]\nType=1\nVersion=1\n\
             NbYears=3\nYear0=1939\nYear1=1940\nYear2=1941\n",
            Comments::Inline,
        );
        let s = ammo_section(&ini, "SSTypeVIIC").unwrap();
        assert_eq!(s.name, "SUBMARINE_AMMO3");
        assert_eq!(year_row(s, 1938), 0);
        assert_eq!(year_row(s, 1940), 1);
        assert_eq!(year_row(s, 1950), 2);
        assert!(ammo_section(&ini, "SSTypeXXI").is_none());
    }
}
