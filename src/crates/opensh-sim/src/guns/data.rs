//! Guns and shells from the original data (owner: guns).
//!
//! - Gun mounts: `wpn_Cannon` controllers of the library `.sim` files (stock
//!   `data/Library/GUNS_SUB.sim` for the boats' deck and flak guns, `guns.sim` for ships;
//!   mods may keep them elsewhere, so every library `.sim` holding one is read), named after
//!   their target node in the paired `.dat`, which the units' `.eqp` mounts link by name
//!   (`notes/formats/eqp.md`); aircraft carry theirs in their own `.sim`. A unit's `.eqp`
//!   entry fits one gun per mount point of its name in the unit's own model
//!   (`opensh_assets::unit::mount_count`; at least one), the copies together in model order.
//!   `notes/formats/sim/weapons.md`, "`wpn_Cannon`": `type` (0 surface, 1 anti-aircraft; reading
//!   Likely: every boat flak mount is 1, the deck guns 0), `shell_speed` (m/s),
//!   `recoil_time` (s between rounds; 20 mm single 0.215 s = 280 rounds a minute, our
//!   reading, Likely), `clip_size`, `reload_time` (s per clip; for one-round clips the
//!   loading time per round), `Range.range`/`Range.angle` (maximum range and its elevation),
//!   `obj_Turret.Traverse`/`Elevation` limits and speeds (degrees, degrees per second),
//!   `ammo_storage` `AP`/`HE`/`AA`/`SS` (`shell` link, `amount`), `Fire.Muzzles[]`;
//!   for the drawn gun `recoil_dist` (m the barrel runs back at a shot), `recoil_time` (s
//!   it takes to return) and `anm_reload` (the node whose clip plays when a reload ends).
//! - Shells: `amun_Shell` of `Shells.sim` (`Detonation.range`: the time fuse's range for
//!   AA and star shells) and `AmmoDamageInfo` of the library `.zon` files
//!   (`notes/formats/zon.md`: `MinEF`/`MaxEF` effect, `AP` penetration, `MinRadius`/
//!   `MaxRadius`); the same record exists for the torpedo (120..180) and the aircraft stores.

use std::collections::BTreeMap;
use std::sync::Arc;

use opensh_assets::library_scan::{LibraryScan, Mark};
use opensh_formats::controllers::{self, PropertyTree, Value};
use opensh_formats::scene::Scene;
use opensh_vfs::Vfs;

use super::ballistics::RangeTable;

/// What a gun is for (`wpn_Cannon` `type`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GunRole {
    /// `type` 0: surface fire (deck guns, ships' main and secondary guns).
    Surface,
    /// `type` 1: anti-aircraft (flak, machine guns); may also fire at surface targets.
    AntiAircraft,
}

/// Ammunition kinds of a mount's magazine (`ammo_storage` slots).
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, serde::Serialize, serde::Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum AmmoKind {
    /// Armour piercing (`AP`).
    ArmourPiercing,
    /// High explosive (`HE`).
    HighExplosive,
    /// Anti-aircraft, time fused (`AA`).
    AntiAircraft,
    /// Star shell (`SS`; illumination, no damage modelled).
    Star,
}

impl AmmoKind {
    /// All kinds in slot order.
    pub const ALL: [AmmoKind; 4] = [
        AmmoKind::ArmourPiercing,
        AmmoKind::HighExplosive,
        AmmoKind::AntiAircraft,
        AmmoKind::Star,
    ];

    /// The `ammo_storage` slot name.
    pub fn slot(self) -> &'static str {
        match self {
            AmmoKind::ArmourPiercing => "AP",
            AmmoKind::HighExplosive => "HE",
            AmmoKind::AntiAircraft => "AA",
            AmmoKind::Star => "SS",
        }
    }
}

/// Damage record of a round or store (`AmmoDamageInfo`; data units). The default is no
/// record (every field 0).
#[derive(Debug, Clone, Copy, PartialEq, Default, serde::Serialize, serde::Deserialize)]
pub struct AmmoDamage {
    /// Smallest effect (`MinEF`).
    pub min_effect: f64,
    /// Largest effect (`MaxEF`).
    pub max_effect: f64,
    /// Penetration (`AP`; not used yet).
    pub penetration: f64,
    /// Radius of full effect (m; `MinRadius`, reading Likely).
    pub min_radius: f64,
    /// Radius of any effect (m; `MaxRadius`, reading Likely).
    pub max_radius: f64,
}

impl AmmoDamage {
    /// The stock 20 mm AP round's record (fallback when a shell has none).
    pub const SMALL: AmmoDamage = AmmoDamage {
        min_effect: 0.5,
        max_effect: 2.0,
        penetration: 9.0,
        min_radius: 0.3,
        max_radius: 0.5,
    };

    /// The mean effect.
    pub fn mean_effect(&self) -> f64 {
        0.5 * (self.min_effect + self.max_effect)
    }
}

/// Effect of the torpedo warhead on the `AmmoDamageInfo` scale when the data has no
/// torpedo record: the stock record (`Torpedo.zon`: MinEF 120, MaxEF 180 for every
/// torpedo). The set's own value is read at load ([`load_torpedo_effect`],
/// `damage::EffectScale`; GWX 114..155).
pub const TORPEDO_EFFECT: f64 = 150.0;

/// The torpedoes' damage records (`AmmoDamageInfo`).
pub const TORPEDO_ZON: &str = "data/Library/Torpedo.zon";

/// The data's torpedo effect: the mean effect of the `AmmoDamageInfo` records of
/// [`TORPEDO_ZON`] (all torpedoes share one record in all three sets: stock and OAE
/// 120..180, GWX 114..155). `None` without the file or a record.
pub fn load_torpedo_effect(vfs: &Vfs) -> Option<f64> {
    let bytes = vfs.read(TORPEDO_ZON).ok()?;
    let zon = Scene::parse(&bytes).ok()?;
    let effects: Vec<f64> = zon
        .controllers
        .iter()
        .filter(|c| c.class == "AmmoDamageInfo")
        .filter_map(|c| tree(c).map(|t| ammo_damage(&t, "")))
        .filter(|d| d.max_effect > 0.0)
        .map(|d| d.mean_effect())
        .collect();
    (!effects.is_empty()).then(|| effects.iter().sum::<f64>() / effects.len() as f64)
}

/// A shell type.
#[derive(Debug, Clone, PartialEq)]
pub struct ShellParams {
    /// Library node name (`88mm_HE_shell`).
    pub name: String,
    /// Damage record.
    pub damage: AmmoDamage,
    /// Fuse range of a time-fused round (m; `Detonation.range`; 50 000 = none in effect).
    pub fuse_range: f64,
}

/// One magazine slot of a mount.
#[derive(Debug, Clone, PartialEq)]
pub struct AmmoSlot {
    /// Kind.
    pub kind: AmmoKind,
    /// The shell (`None` if the link does not resolve).
    pub shell: Option<ShellParams>,
    /// Rounds carried.
    pub amount: u32,
}

/// One gun mount type.
#[derive(Debug, Clone, PartialEq)]
pub struct GunParams {
    /// Library node name (`88mm_UDeck_Gun_High`).
    pub name: String,
    /// Surface or anti-aircraft.
    pub role: GunRole,
    /// Muzzle speed (m/s).
    pub muzzle_speed: f64,
    /// Time between two rounds while the clip lasts (s; `recoil_time`).
    pub round_interval: f64,
    /// Rounds per clip.
    pub clip: u32,
    /// Time to load a clip (s; for one-round clips: per round).
    pub reload: f64,
    /// Maximum range (m; `Range.range`).
    pub max_range: f64,
    /// Traverse limits relative to the bow (degrees, clockwise; `obj_Turret.Traverse`).
    pub traverse: (f64, f64),
    /// The firing windows (`obj_Turret.Fire[]`: `trav_min`, `trav_max`, `elev_min`,
    /// `elev_max`, degrees; the bearing sector is from the bow clockwise, wrapping through
    /// 0 when min > max). Where the list is not empty the mount fires only at a bearing and
    /// an elevation one window holds (*data*: the mods' cruisers and destroyers; stock and
    /// the capital ships have none). Read for ships' and land sites' guns alike
    /// ([`fire_windows`]).
    pub windows: Vec<[f64; 4]>,
    /// Training speed (degrees per second).
    pub traverse_speed: f64,
    /// Elevation limits (degrees).
    pub elevation: (f64, f64),
    /// Elevating speed (degrees per second; `obj_Turret.Elevation.speed`, *data*; a mount
    /// without one elevates at its training speed, *ours*).
    pub elevation_speed: f64,
    /// How far off the solution in training the mount still fires (degrees;
    /// `Fire.trav_tolerance`, *data*; without one [`DEFAULT_TOLERANCE`]).
    pub train_tolerance: f64,
    /// How far off the solution in elevation the mount still fires (degrees;
    /// `Fire.elev_tolerance`, *data*; without one [`DEFAULT_TOLERANCE`]).
    pub elevation_tolerance: f64,
    /// Barrels (muzzles).
    pub barrels: u32,
    /// Magazine.
    pub ammo: Vec<AmmoSlot>,
    /// Range table from the muzzle speed and maximum range.
    pub table: RangeTable,
    /// The muzzle effect: the particle-library node `Fire.effect` links to
    /// (`$Gun_muzzle_flash`, `$MGun_muzzle_flash`, `$Big_muzzle_flash`, …; *data*). The
    /// sound table names the report of an effect `Particles.P<nn>_<effect>` (the game picks
    /// the gun's sound by it). `None` without a link (the mods' directors and range finders).
    pub muzzle_effect: Option<String>,
    /// How far the barrel runs back along its bore at a shot (m; `recoil_dist`, *data*: the
    /// figure is metres; 0 without one). Drawn only.
    pub recoil_dist: f64,
    /// Seconds the barrel takes to return from a shot (`recoil_time`, *data*; 0 without
    /// one: the barrel does not recoil). Drawn only; the round time is [`Self::round_interval`].
    pub recoil_time: f64,
    /// The node whose clip plays once when a reload ends (`anm_reload`, *data*: the stock
    /// 8.8 cm deck gun names its loader's socket, every other stock gun none; `None` without
    /// one: the gun has no reload clip).
    pub reload_anim: Option<String>,
}

/// The firing windows of a turret tree: the array `key` (`obj_Turret.Fire` in a `wpn_Cannon`,
/// `Fire` in a standalone `obj_Turret`) of `trav_min`, `trav_max`, `elev_min`, `elev_max`
/// entries (degrees). A missing number reads 0; no array, none. One parser for the ships'
/// guns and the land sites' ([`crate::land::SiteGun`]).
pub fn fire_windows(t: &PropertyTree, key: &str) -> Vec<[f64; 4]> {
    t.get(key)
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .map(|w| {
                    ["trav_min", "trav_max", "elev_min", "elev_max"]
                        .map(|k| w.get(k).and_then(Value::as_number).unwrap_or(0.0))
                })
                .collect()
        })
        .unwrap_or_default()
}

/// The bore (m) named in a library gun or shell name: a number followed by `mm`, `cm`, `in`
/// or `inch` (`88mm_UDeck_Gun_High` 0.088, `2cmMK20` 0.02, `5in38_Mk21` 0.127,
/// `4_7InchSingleN` 0.1194: an underscore between digits is the decimal point); `None` if
/// the name has none.
pub fn calibre_in_name(name: &str) -> Option<f64> {
    let n = name.to_ascii_lowercase();
    let b = n.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i].is_ascii_digit() && (i == 0 || !b[i - 1].is_ascii_digit()) {
            let start = i;
            while i < b.len()
                && (b[i].is_ascii_digit()
                    || ((b[i] == b'_' || b[i] == b'.')
                        && b.get(i + 1).is_some_and(u8::is_ascii_digit)))
            {
                i += 1;
            }
            let value: f64 = n[start..i].replace('_', ".").parse().unwrap_or(0.0);
            let rest = &n[i..];
            let metres = if rest.starts_with("mm") {
                value / 1000.0
            } else if rest.starts_with("cm") {
                value / 100.0
            } else if rest.starts_with("in") {
                value * 0.0254
            } else {
                0.0
            };
            if (0.005..0.5).contains(&metres) {
                return Some(metres);
            }
        } else {
            i += 1;
        }
    }
    None
}

/// The `[SUBMARINE_AMMOLIMITS<n>]` section number (1..=4: 105 mm, 88 mm, 37 mm, 20 mm
/// per the section comments in `Basic.cfg`) of a gun of bore `calibre` (m): the nearest
/// of the four calibres, so a 2 cm quad and a 3.7 cm twin map to 4 and 3.
pub fn ammo_limit_section(calibre: f64) -> usize {
    const BORES: [f64; 4] = [0.105, 0.088, 0.037, 0.020];
    (0..4)
        .min_by(|&a, &b| {
            (BORES[a] - calibre)
                .abs()
                .total_cmp(&(BORES[b] - calibre).abs())
        })
        .map_or(4, |i| i + 1)
}

impl GunParams {
    /// The gun's bore (m) from its library name, else from its shells' names
    /// ([`calibre_in_name`]; *data*: the names carry it).
    pub fn calibre(&self) -> Option<f64> {
        calibre_in_name(&self.name).or_else(|| {
            self.ammo
                .iter()
                .filter_map(|a| a.shell.as_ref())
                .find_map(|s| calibre_in_name(&s.name))
        })
    }

    /// True if the mount fires anything: at least one magazine slot links a shell. The mods
    /// fit directors, range finders, radar aerials, torpedo-tube props and sirens as
    /// `wpn_Cannon` mounts (so they train on targets) with rounds but no shell link (*data*:
    /// OAE 51 and GWX 30 of the library mounts, stock none); they never fire.
    pub fn fires(&self) -> bool {
        self.ammo.iter().any(|a| a.shell.is_some())
    }

    /// Seconds per round with a full magazine cycle: one-round clips `max(reload,
    /// round_interval)`, others the clip's rounds at `round_interval` plus the reload,
    /// spread over the clip.
    pub fn mean_round_time(&self) -> f64 {
        if self.clip <= 1 {
            self.reload.max(self.round_interval).max(0.05)
        } else {
            (self.round_interval * self.clip as f64 + self.reload) / self.clip as f64
        }
    }

    /// A stand-in deck gun: the stock boat deck gun's data values (`88mm_UDeck_Gun_High`:
    /// 750 m/s, 4 s per round, 14 175 m at 43°, 120 AP + 40 AA + 5 star rounds).
    pub fn stand_in_deck_gun() -> Self {
        Self::stand_in(
            "88mm_UDeck_Gun_High",
            GunRole::Surface,
            (750.0, 0.5, 1, 4.0, 14_175.0, 43.0),
            (-10.0, 30.0),
            vec![
                (
                    AmmoKind::ArmourPiercing,
                    "88mm_AP_shell",
                    120,
                    (8.0, 16.0, 22.0, 0.5, 2.0),
                ),
                (
                    AmmoKind::AntiAircraft,
                    "88mm_AA_shell",
                    40,
                    (15.0, 25.0, 15.0, 2.0, 12.0),
                ),
            ],
        )
    }

    /// A stand-in 20 mm flak gun: the stock single mount (`20mmSingle_UFlak_High`: 835 m/s,
    /// 0.215 s per round, 20-round clips, 5.5 s reload, 5000 m, 240 AP rounds).
    pub fn stand_in_flak() -> Self {
        Self::stand_in(
            "20mmSingle_UFlak_High",
            GunRole::AntiAircraft,
            (835.0, 0.215, 20, 5.5, 5000.0, 45.0),
            (-10.0, 75.0),
            vec![(
                AmmoKind::ArmourPiercing,
                "20mm_AP_shell",
                240,
                (0.5, 2.0, 9.0, 0.3, 0.5),
            )],
        )
    }

    /// A stand-in ship's gun: the stock 4-inch values of the shell library (*data*: the
    /// 4-inch HE record) with a 800 m/s, 6 s per round, 15 000 m mount *(guess)*.
    pub fn stand_in_ship_gun() -> Self {
        Self::stand_in(
            "4InchSingle",
            GunRole::Surface,
            (800.0, 0.5, 1, 6.0, 15_000.0, 30.0),
            (-10.0, 30.0),
            vec![(
                AmmoKind::HighExplosive,
                "4Inch_HE_shell",
                200,
                (15.0, 28.0, 20.0, 1.0, 5.0),
            )],
        )
    }

    #[allow(clippy::type_complexity)]
    fn stand_in(
        name: &str,
        role: GunRole,
        (v, interval, clip, reload, range, angle): (f64, f64, u32, f64, f64, f64),
        elevation: (f64, f64),
        ammo: Vec<(AmmoKind, &str, u32, (f64, f64, f64, f64, f64))>,
    ) -> Self {
        Self {
            name: name.into(),
            role,
            muzzle_speed: v,
            round_interval: interval,
            clip,
            reload,
            max_range: range,
            traverse: (0.0, 360.0),
            windows: Vec::new(),
            traverse_speed: if role == GunRole::Surface { 10.0 } else { 90.0 },
            elevation,
            elevation_speed: if role == GunRole::Surface { 10.0 } else { 90.0 },
            train_tolerance: DEFAULT_TOLERANCE,
            elevation_tolerance: DEFAULT_TOLERANCE,
            barrels: 1,
            ammo: ammo
                .into_iter()
                .map(|(kind, shell, amount, (a, b, p, r0, r1))| AmmoSlot {
                    kind,
                    shell: Some(ShellParams {
                        name: shell.into(),
                        damage: AmmoDamage {
                            min_effect: a,
                            max_effect: b,
                            penetration: p,
                            min_radius: r0,
                            max_radius: r1,
                        },
                        fuse_range: 50_000.0,
                    }),
                    amount,
                })
                .collect(),
            table: RangeTable::new(v, range, angle, elevation.1.max(angle)),
            muzzle_effect: None,
            recoil_dist: 0.0,
            recoil_time: 0.0,
            reload_anim: None,
        }
    }
}

/// Firing tolerance of a mount whose data gives none (degrees, training and elevation).
/// *Ours* (the middle of the data's 0–15).
pub const DEFAULT_TOLERANCE: f64 = 5.0;

/// Seconds per round of a gun whose data gives none (`recoil_time` and `reload_time`
/// missing or 0), by its bore (m; [`calibre_in_name`]) and role. *Guesses* after historical
/// practical rates: 20 mm about 250 rounds a minute, 37–40 mm about 100, 3-inch 20, 4-inch
/// 15, 4.7- to 5.5-inch 10–12, 6-inch 8, 8-inch 6, heavier 2. Without a bore: a light
/// gun's rate for anti-aircraft mounts, a 4.7-inch's for surface mounts.
pub fn fallback_round_time(calibre: Option<f64>, role: GunRole) -> f64 {
    match calibre {
        Some(c) if c < 0.025 => 0.25,
        Some(c) if c < 0.045 => 0.6,
        Some(c) if c < 0.085 => 3.0,
        Some(c) if c < 0.11 => 4.0,
        Some(c) if c < 0.145 => 5.0,
        Some(c) if c < 0.16 => 7.5,
        Some(c) if c < 0.21 => 10.0,
        Some(_) => 30.0,
        None => match role {
            GunRole::AntiAircraft => 0.6,
            GunRole::Surface => 5.0,
        },
    }
}

/// The gun and shell libraries of a data set.
#[derive(Debug, Clone, Default)]
pub struct GunLibrary {
    /// Gun mounts by lower-case node name.
    pub guns: BTreeMap<String, Arc<GunParams>>,
    /// Shells by node id.
    pub shells: BTreeMap<u64, ShellParams>,
    /// Damage records of every library node that has one (shells, bombs, torpedoes) by
    /// node id.
    pub damage: BTreeMap<u64, (String, AmmoDamage)>,
    /// Particle-library effect node names by node id (`data/Library/particles.dat`; the
    /// guns' muzzle effects link to them).
    pub effects: BTreeMap<u64, String>,
    /// Gun mounts by lower-case library root name whose guns sit on nodes below the root
    /// (GWX's aircraft torpedo racks `AiR_torp_rack`, `AiR_torp_rack_FIDO`: a library `.dat`
    /// beside a `.sim` holding the `wpn_Cannon` controllers itself), each with every gun of
    /// its subtree in file order. An `.eqp` link naming such a root mounts them all
    /// ([`Self::unit_guns`]; twoteam/behaviour_spec_two_team.md 11.5 (A?, as read): the rack
    /// is a gun mount the aircraft's gunnery fires, not a store).
    pub mounts: BTreeMap<String, Vec<Arc<GunParams>>>,
}

impl GunLibrary {
    /// [`Self::load`], shared by the users of one data set ([`opensh_assets::shared`]): the
    /// catalogue, the guns', the land's and the air's fits each read it before.
    pub fn shared(vfs: &Vfs) -> Arc<Self> {
        static SHARED: opensh_assets::shared::Shared<GunLibrary> =
            opensh_assets::shared::Shared::new();
        SHARED.get_or_build(vfs, || Self::load(vfs))
    }

    /// Reads every library file that holds guns, shells or damage records; a broken file is
    /// logged and skipped.
    pub fn load(vfs: &Vfs) -> Self {
        let mut lib = Self::default();
        let entries = vfs.files_in("data/Library");
        // Stems as the companion lookup matches them (a library's `.dat` may differ from its
        // `.sim` by a space, `opensh_vfs::Vfs::companion`).
        let stem = |p: &str| opensh_vfs::companion_key(opensh_vfs::without_extension(p));
        let sims: std::collections::BTreeSet<String> = entries
            .iter()
            .filter(|e| e.extension() == "sim")
            .map(|e| stem(&e.path))
            .collect();
        // Controllers live in `.sim`/`.zon` files, and in the `.dat` of a library without a
        // `.sim` (a GWX deck-gun library).
        let files: Vec<String> = entries
            .iter()
            .filter(|e| match e.extension().as_str() {
                "sim" | "zon" => true,
                "dat" => !sims.contains(&stem(&e.path)),
                _ => false,
            })
            .map(|e| e.path.clone())
            .collect();
        // Library `.dat` files beside a `.sim` that hold gun controllers themselves (GWX's
        // aircraft torpedo racks): read after the rest, for their racks ([`Self::mounts`]),
        // shells and damage records.
        let rack_files: Vec<String> = entries
            .iter()
            .filter(|e| e.extension() == "dat" && sims.contains(&stem(&e.path)))
            .map(|e| e.path.clone())
            .collect();
        if let Some(p) = vfs
            .read("data/Library/particles.dat")
            .ok()
            .and_then(|b| Scene::parse(&b).ok())
        {
            lib.effects = p.names.into_iter().map(|(id, n)| (id.0, n)).collect();
        }
        let mut scenes: Vec<(String, Scene, Option<Scene>)> = Vec::new();
        // One read of the library for all its readers; only files that may hold the
        // classes are read again.
        let scan = LibraryScan::shared(vfs);
        let racks_from = files.len();
        for (k, path) in files.iter().chain(rack_files.iter()).enumerate() {
            let rack = k >= racks_from;
            let marks: &[Mark] = if rack {
                &[Mark::Cannon]
            } else {
                &[Mark::Cannon, Mark::Shell, Mark::AmmoDamage]
            };
            if !scan.may_hold(path, marks) {
                continue;
            }
            let Ok(bytes) = vfs.read(path) else { continue };
            let has = |needle: &[u8]| opensh_formats::search::contains(&bytes, needle);
            if rack && !has(b"wpn_Cannon") {
                continue;
            }
            if !(has(b"wpn_Cannon") || has(b"amun_Shell") || has(b"AmmoDamageInfo")) {
                continue;
            }
            let scene = match Scene::parse(&bytes) {
                Ok(s) => s,
                Err(e) => {
                    tracing::warn!("{path}: {e}");
                    continue;
                }
            };
            let dat = Some(path)
                .filter(|p| !opensh_vfs::extension_of(p).eq_ignore_ascii_case("dat"))
                .and_then(|p| vfs.companion(p, "dat"))
                .and_then(|d| vfs.read(&d).ok())
                .and_then(|b| Scene::parse_names(&b).ok());
            scenes.push((path.clone(), scene, dat));
        }
        // Damage records first (shells link to them by node id), then shells, then guns.
        for (_, sim, dat) in &scenes {
            for c in sim
                .controllers
                .iter()
                .filter(|c| c.class == "AmmoDamageInfo")
            {
                let Some(t) = tree(c) else { continue };
                let name = dat
                    .as_ref()
                    .unwrap_or(sim)
                    .name(c.target)
                    .unwrap_or("?")
                    .to_string();
                lib.damage
                    .entry(c.target.0)
                    .or_insert((name, ammo_damage(&t, "")));
            }
        }
        for (_, sim, dat) in &scenes {
            for c in sim.controllers.iter().filter(|c| c.class == "amun_Shell") {
                let Some(t) = tree(c) else { continue };
                let name = dat
                    .as_ref()
                    .unwrap_or(sim)
                    .name(c.target)
                    .unwrap_or("shell")
                    .to_string();
                let damage = lib
                    .damage
                    .get(&c.target.0)
                    .map_or(AmmoDamage::SMALL, |d| d.1);
                lib.shells.entry(c.target.0).or_insert(ShellParams {
                    name,
                    damage,
                    fuse_range: t.number("Detonation.range").unwrap_or(50_000.0),
                });
            }
        }
        // The first controller of each name wins; the guns' range tables (a few
        // milliseconds each, hundreds of guns in the packs) are worked out on all cores.
        let mut trees: Vec<(String, PropertyTree)> = Vec::new();
        for (path, sim, dat) in &scenes {
            if rack_files.contains(path) {
                continue;
            }
            for c in sim.controllers.iter().filter(|c| c.class == "wpn_Cannon") {
                let Some(name) = dat.as_ref().unwrap_or(sim).name(c.target) else {
                    continue;
                };
                let Some(t) = gun_tree(c, "a library .sim", name) else {
                    continue;
                };
                if !trees.iter().any(|(n, _)| n.eq_ignore_ascii_case(name)) {
                    trees.push((name.to_string(), t));
                }
            }
        }
        let guns = lib.guns_from_trees(&trees);
        for ((name, _), gun) in trees.iter().zip(guns) {
            lib.guns.insert(name.to_ascii_lowercase(), Arc::new(gun));
        }
        for (path, scene, _) in &scenes {
            if rack_files.contains(path) {
                lib.add_mounts(scene);
            }
        }
        lib
    }

    /// The racks of a library `.dat` that holds its own gun controllers ([`Self::mounts`]):
    /// every `wpn_Cannon` under a root whose name is not a gun already.
    fn add_mounts(&mut self, scene: &Scene) {
        let parent: std::collections::HashMap<_, _> =
            scene.nodes.iter().map(|n| (n.id, n.parent)).collect();
        let root_of = |mut id| {
            while let Some(&p) = parent.get(&id) {
                if p == opensh_formats::container::ObjectId::NONE {
                    break;
                }
                id = p;
            }
            id
        };
        for c in scene.controllers.iter().filter(|c| c.class == "wpn_Cannon") {
            let Some(t) = tree(c) else { continue };
            let (Some(root), Some(name)) = (scene.name(root_of(c.target)), scene.name(c.target))
            else {
                continue;
            };
            let key = mount_key(root);
            if self.guns.contains_key(&root.to_ascii_lowercase()) {
                continue;
            }
            let gun = Arc::new(self.gun_from_tree(&t, name));
            self.mounts.entry(key).or_default().push(gun);
        }
    }

    /// [`Self::gun_from_tree`] for each `(name, tree)`, in order, spread over the cores.
    fn guns_from_trees(&self, trees: &[(String, PropertyTree)]) -> Vec<GunParams> {
        let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
        let chunk = trees.len().div_ceil(threads).max(1);
        std::thread::scope(|s| {
            let handles: Vec<_> = trees
                .chunks(chunk)
                .map(|part| {
                    s.spawn(move || {
                        part.iter()
                            .map(|(name, t)| self.gun_from_tree(t, name))
                            .collect::<Vec<_>>()
                    })
                })
                .collect();
            handles
                .into_iter()
                .flat_map(|h| h.join().unwrap_or_else(|e| std::panic::resume_unwind(e)))
                .collect()
        })
    }

    /// A gun mount from a `wpn_Cannon` tree (shell links resolved in this library).
    pub fn gun_from_tree(&self, t: &PropertyTree, name: &str) -> GunParams {
        let muzzle_speed = t
            .number("shell_speed")
            .filter(|v| *v > 0.0)
            .unwrap_or(800.0);
        let max_range = t.number("Range.range").unwrap_or(0.0);
        let angle = t.number("Range.angle").filter(|a| *a > 0.0).unwrap_or(45.0);
        let elevation = (
            t.number("obj_Turret.Elevation.min").unwrap_or(-10.0),
            t.number("obj_Turret.Elevation.max").unwrap_or(angle),
        );
        let role = match t.get("type").and_then(Value::as_i32) {
            Some(1) => GunRole::AntiAircraft,
            _ => GunRole::Surface,
        };
        let ammo: Vec<AmmoSlot> = AmmoKind::ALL
            .iter()
            .filter_map(|&kind| {
                let amount = t
                    .get(&format!("ammo_storage.{}.amount", kind.slot()))
                    .and_then(Value::as_i32)?
                    .max(0) as u32;
                let shell = t
                    .get(&format!("ammo_storage.{}.shell", kind.slot()))
                    .and_then(Value::as_id)
                    .and_then(|id| self.shells.get(&id.0).cloned());
                // An empty slot with a shell is kept: the player's stock fills it
                // (`stock`; the stock 8.8 cm magazine has 0 HE, `Basic.cfg` 160).
                (amount > 0 || shell.is_some()).then_some(AmmoSlot {
                    kind,
                    shell,
                    amount,
                })
            })
            .collect();
        let barrels = t
            .get("Fire.Muzzles")
            .and_then(Value::as_array)
            .map_or(1, |a| a.len().max(1) as u32);
        let clip = t
            .get("clip_size")
            .and_then(Value::as_i32)
            .map_or(1, |c| c.max(1) as u32);
        let recoil = t.number("recoil_time").filter(|v| *v > 0.0);
        let mut reload = t.number("reload_time").unwrap_or(0.0).max(0.0);
        // Rates the data leaves out come from the bore (`fallback_round_time`): a missing
        // round time within a clip, and a one-round clip with no reload either.
        let fallback = || {
            let calibre = calibre_in_name(name).or_else(|| {
                ammo.iter()
                    .filter_map(|a| a.shell.as_ref())
                    .find_map(|s| calibre_in_name(&s.name))
            });
            fallback_round_time(calibre, role)
        };
        let round_interval = match recoil {
            Some(r) => r,
            None if clip <= 1 && reload > 0.0 => reload.min(1.0),
            None => fallback(),
        };
        if clip <= 1 && reload <= 0.0 && recoil.is_none() {
            reload = fallback();
        }
        let muzzle_effect = t
            .get("Fire.effect")
            .and_then(Value::as_id)
            .and_then(|id| self.effects.get(&id.0).cloned());
        let traverse_speed = t
            .number("obj_Turret.Traverse.speed")
            .filter(|v| *v > 0.0)
            .unwrap_or(10.0);
        let tolerance = |k: &str| {
            t.number(k)
                .filter(|v| v.is_finite() && *v >= 0.0)
                .unwrap_or(DEFAULT_TOLERANCE)
        };
        GunParams {
            name: name.to_string(),
            role,
            muzzle_speed,
            round_interval,
            clip,
            reload,
            max_range,
            traverse: (
                t.number("obj_Turret.Traverse.min").unwrap_or(0.0),
                t.number("obj_Turret.Traverse.max").unwrap_or(360.0),
            ),
            windows: fire_windows(t, "obj_Turret.Fire"),
            traverse_speed,
            elevation,
            elevation_speed: t
                .number("obj_Turret.Elevation.speed")
                .filter(|v| *v > 0.0)
                .unwrap_or(traverse_speed),
            train_tolerance: tolerance("Fire.trav_tolerance"),
            elevation_tolerance: tolerance("Fire.elev_tolerance"),
            barrels,
            ammo,
            table: RangeTable::new(muzzle_speed, max_range, angle, elevation.1.max(1.0)),
            muzzle_effect,
            recoil_dist: t
                .number("recoil_dist")
                .filter(|v| v.is_finite() && *v > 0.0)
                .unwrap_or(0.0),
            recoil_time: recoil.filter(|v| v.is_finite()).unwrap_or(0.0),
            reload_anim: t
                .get("anm_reload")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|n| !n.is_empty())
                .map(str::to_string),
        }
    }

    /// The guns a unit carries on `date` (`YYYYMMDD`) with the `.eqp` loadout label
    /// `loadout` (the mission's `Loadout`; `None` = the base set): its `.eqp` links that
    /// name library guns, then the `wpn_Cannon` controllers of its own `.sim` (aircraft),
    /// in file order.
    pub fn unit_guns(
        &self,
        vfs: &Vfs,
        model: &str,
        date: u32,
        loadout: Option<&str>,
    ) -> Vec<Arc<GunParams>> {
        if !opensh_vfs::extension_of(model).eq_ignore_ascii_case("dat") {
            return Vec::new();
        }
        let mut out = Vec::new();
        // Where each fitted gun stands: its `.eqp` node and which copy of it (the mounts the
        // unit's own `obj_Turret` controllers name).
        let mut slots: Vec<(String, usize)> = Vec::new();
        if let Ok(bytes) = vfs.read(&opensh_vfs::sibling(model, "eqp")) {
            let options = opensh_assets::unit::UnitOptions {
                date: Some(date),
                loadout: loadout.map(str::to_string),
                ..Default::default()
            };
            let dat = opensh_assets::shared::unit_scene(vfs, model).ok();
            for e in opensh_assets::unit::select_equipment(&bytes, &options) {
                // One entry fills every mount of its name (the mod packs repeat a name
                // across a group of turrets); the copies stay together, in model order.
                let copies = dat
                    .as_ref()
                    .map_or(1, |d| opensh_assets::unit::mount_count(d, &e.node))
                    .max(1);
                let key = e.link.to_ascii_lowercase();
                if let Some(g) = self.guns.get(&key) {
                    for k in 0..copies {
                        out.push(g.clone());
                        slots.push((e.node.clone(), k));
                    }
                } else if let Some(m) = self.mounts.get(&mount_key(&e.link)) {
                    for k in 0..copies {
                        for g in m {
                            out.push(g.clone());
                            slots.push((e.node.clone(), k));
                        }
                    }
                }
            }
        }
        self.apply_own_turrets(vfs, model, &slots, &mut out);
        // The unit's files are shared with its other readers during a load
        // (`opensh_assets::shared::unit_scene`).
        if let Ok(scene) =
            opensh_assets::shared::unit_scene(vfs, &opensh_vfs::sibling(model, "sim"))
        {
            let dat = opensh_assets::shared::unit_scene(vfs, model).ok();
            for c in scene.controllers.iter().filter(|c| c.class == "wpn_Cannon") {
                let name = dat
                    .as_ref()
                    .and_then(|d| d.name(c.target))
                    .unwrap_or("gun")
                    .to_string();
                let Some(t) = gun_tree(c, "a unit's .sim", &name) else {
                    continue;
                };
                out.push(Arc::new(self.gun_from_tree(&t, &name)));
            }
        }
        out
    }

    /// Gives each fitted gun the limits of the `obj_Turret` controller of the unit's own
    /// `.sim` that names its mount node (the ships' packs: Dido's turrets train 240..120 with
    /// `Fire[]` windows, the library's gun has none): `Traverse`, `Elevation` with their
    /// speeds and `Fire[]`. `slots` are the guns' `.eqp` node and copy, in `guns` order. A
    /// mount with no controller keeps the library gun's.
    fn apply_own_turrets(
        &self,
        vfs: &Vfs,
        model: &str,
        slots: &[(String, usize)],
        guns: &mut [Arc<GunParams>],
    ) {
        let (Ok(sim), Ok(dat)) = (
            opensh_assets::shared::unit_scene(vfs, &opensh_vfs::sibling(model, "sim")),
            opensh_assets::shared::unit_scene(vfs, model),
        ) else {
            return;
        };
        if !sim.controllers.iter().any(|c| c.class == "obj_Turret") {
            return;
        }
        for (gun, (node, k)) in guns.iter_mut().zip(slots) {
            let Some(id) = opensh_assets::unit::mount_nodes(&dat, node)
                .get(*k)
                .copied()
            else {
                continue;
            };
            let Some(t) = sim
                .controllers
                .iter()
                .find(|c| c.class == "obj_Turret" && c.target == id)
                .and_then(tree)
            else {
                continue;
            };
            let mut own = (**gun).clone();
            let number = |key: &str| t.number(key).filter(|v| v.is_finite());
            if let (Some(lo), Some(hi)) = (number("Traverse.min"), number("Traverse.max")) {
                own.traverse = (lo, hi);
            }
            // An angle written round the circle (a pack's 330 for -30) is the same angle.
            let wrap = |v: f64| {
                if v.abs() > 180.0 {
                    (v + 180.0).rem_euclid(360.0) - 180.0
                } else {
                    v
                }
            };
            if let (Some(lo), Some(hi)) = (number("Elevation.min"), number("Elevation.max")) {
                own.elevation = (wrap(lo), wrap(hi));
            }
            if let Some(v) = number("Traverse.speed").filter(|v| *v > 0.0) {
                own.traverse_speed = v;
            }
            if let Some(v) = number("Elevation.speed").filter(|v| *v > 0.0) {
                own.elevation_speed = v;
            }
            own.windows = fire_windows(&t, "Fire");
            if own != **gun {
                *gun = Arc::new(own);
            }
        }
    }

    /// Whether `link` (an `.eqp` link, case-insensitive) is a gun of the library: a mount
    /// [`Self::unit_guns`] fits (OAE's aircraft rocket rails among them, and GWX's aircraft
    /// torpedo racks, [`Self::mounts`]).
    pub fn is_gun(&self, link: &str) -> bool {
        self.guns.contains_key(&link.to_ascii_lowercase())
            || self.mounts.contains_key(&mount_key(link))
    }

    /// The damage record of a library node by name (case-insensitive).
    pub fn damage_by_name(&self, name: &str) -> Option<AmmoDamage> {
        self.damage
            .values()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, d)| *d)
    }
}

/// A rack's key in [`GunLibrary::mounts`]: the name lower-case without the control
/// characters the data sometimes carries inside it (GWX: a `0x1F` in one rack's link and
/// node name alike).
fn mount_key(name: &str) -> String {
    name.chars()
        .filter(|c| !c.is_control())
        .collect::<String>()
        .trim()
        .to_ascii_lowercase()
}

/// An `AmmoDamageInfo` record at `prefix` (empty or `AmmoDamageInfo.`).
pub(crate) fn ammo_damage(t: &PropertyTree, prefix: &str) -> AmmoDamage {
    let g = |k: &str| t.number(&format!("{prefix}{k}")).unwrap_or(0.0);
    AmmoDamage {
        min_effect: g("MinEF"),
        max_effect: g("MaxEF").max(g("MinEF")),
        penetration: g("AP"),
        min_radius: g("MinRadius"),
        max_radius: g("MaxRadius").max(g("MinRadius")),
    }
}

/// [`tree`] of a gun block, telling once at `info` when its total length runs past its
/// chunk (a `BadFraming` diagnostic at offset 0; the block is bounded by the chunk), with
/// the file named by its kind (`what`: "a unit's .sim", "a library .sim") and the gun's
/// node `name`.
fn gun_tree(c: &opensh_formats::scene::Controller, what: &str, name: &str) -> Option<PropertyTree> {
    let t = tree(c)?;
    if let Some((declared, actual)) = t.diagnostics.iter().find_map(|d| match d.kind {
        opensh_formats::controllers::DiagnosticKind::BadFraming { declared, actual }
            if d.offset == 0 =>
        {
            Some((declared, actual))
        }
        _ => None,
    }) {
        tracing::info!(
            "{what}: gun block {name}: its length runs {} bytes past its chunk; read within it",
            declared.saturating_sub(actual)
        );
    }
    Some(t)
}

pub(crate) fn tree(c: &opensh_formats::scene::Controller) -> Option<PropertyTree> {
    match controllers::decode(c) {
        Ok(body) => body.tree().cloned(),
        Err(e) => {
            tracing::debug!("{}: {e}", c.class);
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ammo_limit_sections_by_bore() {
        assert_eq!(ammo_limit_section(0.105), 1);
        assert_eq!(ammo_limit_section(0.088), 2);
        assert_eq!(ammo_limit_section(0.037), 3);
        assert_eq!(ammo_limit_section(0.02), 4);
    }

    #[test]
    fn calibres_from_names() {
        let c = |n: &str| calibre_in_name(n).map(|v| (v * 10_000.0).round() / 10_000.0);
        assert_eq!(c("88mm_UDeck_Gun_High"), Some(0.088));
        assert_eq!(c("2cmMK20"), Some(0.02));
        assert_eq!(c("20mmGBSingle"), Some(0.02));
        assert_eq!(c("5in38_Mk21"), Some(0.127));
        assert_eq!(c("3in50_mk22"), Some(0.0762));
        assert_eq!(c("4_7InchSingleN"), Some(0.1194));
        assert_eq!(c("3InchSingle"), Some(0.0762));
        assert_eq!(c("DeckGun"), None);
        assert_eq!(GunParams::stand_in_ship_gun().calibre(), Some(0.1016));
    }

    #[test]
    fn missing_rates_come_from_the_bore_and_props_never_fire() {
        let f = |c: f64| fallback_round_time(Some(c), GunRole::Surface);
        assert_eq!(f(0.02), 0.25);
        assert_eq!(f(0.04), 0.6);
        assert_eq!(f(0.0762), 3.0);
        assert_eq!(f(0.1016), 4.0);
        assert_eq!(f(0.1194), 5.0);
        assert_eq!(f(0.152), 7.5);
        assert_eq!(f(0.203), 10.0);
        assert_eq!(f(0.381), 30.0);
        assert_eq!(fallback_round_time(None, GunRole::AntiAircraft), 0.6);
        assert_eq!(fallback_round_time(None, GunRole::Surface), 5.0);
        let mut prop = GunParams::stand_in_ship_gun();
        assert!(prop.fires());
        for slot in &mut prop.ammo {
            slot.shell = None;
        }
        assert!(!prop.fires());
    }

    /// The drawn gun's recoil and reload clip come from the mount's record: a 0.5 m run
    /// back over 0.8 s and the loader's socket; without them the barrel stands still.
    #[test]
    fn recoil_and_reload_clip_from_the_record() {
        use opensh_formats::controllers::Property;
        let prop = |name: &str, value: Value| Property {
            name: name.into(),
            value,
        };
        let tree = |props: Vec<Property>| PropertyTree {
            class: "wpn_Cannon".into(),
            properties: props,
            diagnostics: Vec::new(),
        };
        let lib = GunLibrary::default();
        let gun = lib.gun_from_tree(
            &tree(vec![
                prop("recoil_time", Value::Float(0.8)),
                prop("recoil_dist", Value::Float(0.5)),
                prop("clip_size", Value::Int(1)),
                prop("reload_time", Value::Float(4.0)),
                prop("anm_reload", Value::Str(" DMY_Loader ".into())),
            ]),
            "Deck",
        );
        assert!((gun.recoil_dist - 0.5).abs() < 1e-6);
        assert!((gun.recoil_time - 0.8).abs() < 1e-6);
        assert_eq!(gun.reload_anim.as_deref(), Some("DMY_Loader"));
        let bare = lib.gun_from_tree(
            &tree(vec![prop("anm_reload", Value::Str(String::new()))]),
            "Deck",
        );
        assert_eq!((bare.recoil_dist, bare.recoil_time), (0.0, 0.0));
        assert_eq!(bare.reload_anim, None);
    }

    #[test]
    fn stand_ins_have_rates_and_tables() {
        let deck = GunParams::stand_in_deck_gun();
        assert!((deck.mean_round_time() - 4.0).abs() < 1e-9);
        assert!(deck.table.max_range() > 13_000.0);
        let flak = GunParams::stand_in_flak();
        // 20 rounds at 0.215 s plus 5.5 s reload: about 0.49 s a round.
        assert!((flak.mean_round_time() - (0.215 * 20.0 + 5.5) / 20.0).abs() < 1e-9);
    }
}
