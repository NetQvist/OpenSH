//! Land defences (`documentation/simulation/land-defences.md`, "Land defences"): coastal batteries, flak
//! sites and searchlights of the campaign's land layer, standing at fixed places and
//! opening fire on a surfaced enemy boat in range.
//!
//! A site is not a unit: it has no hull, no motion and no sensors of its own, so it is kept
//! in its own table ([`LandState`]) rather than in the unit registry. The game adds the
//! sites of the land groups it streams in ([`add_sites`], from [`LandSiteSpec`]s) and takes
//! them out again ([`remove_group`]).
//!
//! - **Guns** come from the data: the site class's unit folder under `data/Land`
//!   (`ClassName` in its cfg, *data*), its `.eqp` and `.sim` through the gun library
//!   ([`crate::guns::GunLibrary::unit_guns`], the mission's `Loadout` choosing among the
//!   platform's loadouts as for ships). A class without guns is not a defence, except a
//!   searchlight (class name, *data*): it is a [`SiteKind::Structure`] (houses, a village,
//!   lighthouses, memorials; the packs' `UnitType` 408 environment units), drawn and
//!   hittable but silent. Air and naval bases are left out by the caller (their models
//!   are empty).
//! - **Heading**: the layer unit's `Heading` (*data*), turning the model and nothing else
//!   (the footprint is a circle).
//! - **Opening fire**: a battery or flak site fires on the nearest surfaced submarine of a
//!   hostile side within the shorter of the gun's `Range` and the data's AI open-fire
//!   range (`Sim.cfg` `[AI Cannons]` / `[AI AA guns]` `Max fire range`, *data*), if it can
//!   see it. Every land unit's `.sns` links the AI's visual set (`AI_Visual`, *data*), so a
//!   site sees as far as that set's `MaxRange` (`AI_Sensors.dat`) within the weather's
//!   visibility; in the dark (daylight below the visual model's
//!   [`crate::sensors::SILHOUETTE_NIGHT_LIGHT`]) only a hull's silhouette out to
//!   [`crate::sensors::SILHOUETTE_NIGHT_RANGE`] (the visual model's night rule, fitted to an
//!   observation). A searchlight does not help them see (the observer, 2026-12-13): it comes on
//!   once a boat is spotted ([`crate::searchlight`]).
//! - **Height**: the guns stand on the ground under the site (the world relief through the
//!   simulation's sea-floor source); without one, [`SITE_HEIGHT_M`].
//! - **Rate**: one round per gun every `(recoil_time × (clip − 1) + reload) / clip`
//!   seconds (*data*: the gun's clip and reload) / barrels, plus the AI's pause before each
//!   volley as for ships: uniform up to `Max fire wait` (`Sim.cfg`, *data*) × the crew's
//!   [`crate::guns::skill_pause_factor`], a volley being the clip (at most
//!   [`crate::guns::VOLLEY_MAX`] rounds); spread over the volley's rounds here.
//! - **Accuracy**: the data's AI bearing error (`Max error angle`, scaled by the crew's
//!   [`crate::guns::skill_error_factor`], *data*) gives the lateral miss, uniformly; the
//!   range error is twice that (ours). A round hits when it falls on the boat's outline as
//!   seen from the site (length and beam by the aspect) plus [`FALL_BAND_M`] along the line
//!   of fire (ours).
//! - **A hit** strikes the hull like a ship's shell (`damage::shell_hit_record`, the round's
//!   `MinEF`..`MaxEF` effect and its own record: `AP`, `MinRadius`/`MaxRadius`). A miss is a
//!   splash (`ShellBurst`).
//!
//! - **Being shot** (`hits`): a site has hit points from its own damage zones (the
//!   class's `.zon`, *data*) and stands on a footprint of its cfg `Length` × `Width`. A
//!   round from a unit's guns that falls on it is a hit (`LandSiteHit`); past its hit points
//!   it is destroyed (`LandSiteDestroyed`): its guns and light go out, its model stays.

mod hits;
mod save;
mod sites;
mod tick;

pub use sites::*;
pub use tick::*;

pub use hits::{
    SITE_HIT_POINTS, SiteStrength, near_miss, near_miss_share, shell_on_site, site_at,
    site_strength,
};

use std::collections::HashMap;
use std::sync::Arc;

use glam::DVec3;
use opensh_core::angle::horizontal;
use opensh_formats::ini::{Comments, Ini};
use opensh_vfs::Vfs;

use crate::event::{SimEvent, SimEventKind};
use crate::guns::{AmmoKind, GunLibrary, GunParams, GunRole};
use crate::rng::{Stream, unit_random};
use crate::state::{Side, SimState, UnitId, UnitKind};
use crate::time::{TICKS_PER_SECOND, Tick};

/// Height of a site's guns above the sea when the simulation has no relief (m). *Guess*
/// (cliff and quay batteries); with the world relief the ground height is used.
pub const SITE_HEIGHT_M: f64 = 15.0;
/// Extra depth of the target area along the line of fire (m): a round falling short
/// within it still strikes the hull side or the tower. *Guess*.
pub const FALL_BAND_M: f64 = 10.0;
/// Shortest time between two rounds of one gun (s), whatever its data says.
const MIN_INTERVAL_S: f64 = 1.0;

/// What a land site is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum SiteKind {
    /// Coastal guns (surface guns).
    #[default]
    Battery,
    /// Anti-aircraft guns only; they fire on a surfaced boat too (the observer, 2026-12-13).
    Flak,
    /// A searchlight: lights a boat at night for the guns of its side.
    Searchlight,
    /// Not a defence: a building or other land unit without guns (houses, a village,
    /// lighthouses). Drawn and hit like a site; it never fires and is never chosen by
    /// guns firing at will (only an ordered target, `GunCommand::TargetSite`).
    Structure,
}

impl SiteKind {
    /// A defence (battery, flak or searchlight), not a [`SiteKind::Structure`].
    pub fn is_defence(self) -> bool {
        self != SiteKind::Structure
    }
}

/// One gun of a site, with what the fire model needs (from the gun library at spawn).
#[derive(Debug, Clone, PartialEq, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct SiteGun {
    /// Library name of the mount.
    pub name: String,
    /// An anti-aircraft mount (`GunRole::AntiAircraft`).
    pub anti_aircraft: bool,
    /// Longest range (m).
    pub max_range: f64,
    /// Seconds between two rounds of the mount (all barrels).
    pub interval: f64,
    /// Muzzle speed (m/s), for the shell's flight time.
    pub muzzle_speed: f64,
    /// Bore (m), if known.
    pub calibre: Option<f64>,
    /// The round's damage record (its high-explosive or first shell): `MinEF`, `MaxEF`,
    /// penetration, `MinRadius`, `MaxRadius`.
    pub damage: [f64; 5],
    /// Rounds in a volley (the clip, at most [`crate::guns::VOLLEY_MAX`]).
    pub volley: u32,
    /// When it may fire next.
    pub next: Tick,
    /// Rounds fired (its volleys: this ÷ `volley`, each with its own aim point).
    pub fired: u32,
    /// The mount's traverse limits (degrees clockwise from the site's heading: min, max);
    /// `[0, 0]` (unset, an old save) means no limit.
    pub traverse: [f64; 2],
    /// The mount's elevation limits (degrees: min, max); `[0, 0]` means no limit.
    pub elevation: [f64; 2],
    /// The standalone turret's `Fire[]` windows, four numbers each (`trav_min`, `trav_max`,
    /// `elev_min`, `elev_max`, degrees): the mount fires only where a window holds the
    /// bearing and the elevation. Empty: no windows.
    pub windows: Vec<f64>,
    /// The range table sampled as (range m, elevation degrees) pairs, rising: the elevation
    /// a shot needs at a range.
    pub aim: Vec<f64>,
}

/// Most samples kept of a gun's range table ([`SiteGun::aim`]).
const AIM_SAMPLES: usize = 16;

/// A gun's range table thinned to at most [`AIM_SAMPLES`] (range, elevation degrees) pairs.
fn aim_samples(gun: &GunParams) -> Vec<f64> {
    let t = &gun.table;
    let n = t.points.len();
    let step = n.div_ceil(AIM_SAMPLES).max(1);
    let mut idx: Vec<usize> = (0..n).step_by(step).collect();
    if n > 0 && idx.last() != Some(&(n - 1)) {
        idx.push(n - 1);
    }
    idx.into_iter()
        .flat_map(|i| [t.points[i].range, t.points[i].elevation.to_degrees()])
        .collect()
}

impl SiteGun {
    /// The fire values of a library gun.
    pub fn of(gun: &GunParams) -> Self {
        let clip = gun.clip.max(1);
        let per_round = (gun.round_interval * f64::from(clip - 1) + gun.reload) / f64::from(clip);
        let shell = gun
            .ammo
            .iter()
            .find(|a| a.kind == AmmoKind::HighExplosive && a.shell.is_some())
            .or_else(|| gun.ammo.iter().find(|a| a.shell.is_some()))
            .and_then(|a| a.shell.as_ref());
        SiteGun {
            name: gun.name.clone(),
            anti_aircraft: gun.role == GunRole::AntiAircraft,
            max_range: gun.max_range,
            interval: (per_round / f64::from(gun.barrels.max(1))).max(MIN_INTERVAL_S),
            muzzle_speed: gun.muzzle_speed.max(1.0),
            calibre: gun.calibre(),
            damage: damage_values(&shell.map_or(crate::guns::AmmoDamage::SMALL, |s| s.damage)),
            volley: clip.clamp(1, crate::guns::VOLLEY_MAX),
            next: Tick(0),
            fired: 0,
            traverse: [gun.traverse.0, gun.traverse.1],
            elevation: [gun.elevation.0, gun.elevation.1],
            windows: Vec::new(),
            aim: aim_samples(gun),
        }
    }

    /// Takes the limits and `Fire[]` windows of the site's standalone `obj_Turret` for this
    /// mount (`traverse` and `elevation` as min/max degrees; `windows` four numbers each).
    pub fn set_turret(&mut self, traverse: [f64; 2], elevation: [f64; 2], windows: Vec<f64>) {
        self.traverse = traverse;
        self.elevation = elevation;
        self.windows = windows;
    }

    /// The elevation (degrees) a shot needs to reach `range`; `None` without a table or
    /// beyond it.
    pub fn elevation_at(&self, range: f64) -> Option<f64> {
        let p: Vec<[f64; 2]> = self.aim.chunks_exact(2).map(|c| [c[0], c[1]]).collect();
        let first = p.first()?;
        if range <= first[0] {
            return Some(first[1] * (range / first[0].max(1e-9)).clamp(0.0, 1.0));
        }
        let i = p.iter().position(|q| q[0] >= range)?;
        let (a, b) = (p[i - 1], p[i]);
        let f = (range - a[0]) / (b[0] - a[0]).max(1e-9);
        Some(a[1] + (b[1] - a[1]) * f)
    }

    /// Whether the mount can engage a boat at `relative` degrees clockwise from the site's
    /// heading, `range` m away: inside its traverse and elevation limits and, if it has
    /// `Fire[]` windows, inside one of them (bearing and the elevation the shot needs).
    pub fn can_engage(&self, relative: f64, range: f64) -> bool {
        let elev = self.elevation_at(range);
        let [tl, th] = self.traverse;
        if (tl != 0.0 || th != 0.0) && !crate::guns::in_sector(tl, th, relative) {
            return false;
        }
        let [el, eh] = self.elevation;
        if let Some(e) = elev
            && (el != 0.0 || eh != 0.0)
            && (e < el || e > eh)
        {
            return false;
        }
        self.windows.is_empty()
            || self.windows.chunks_exact(4).any(|w| {
                crate::guns::in_sector(w[0], w[1], relative)
                    && elev.is_none_or(|e| e >= w[2] && e <= w[3])
            })
    }

    /// The damage record.
    pub fn damage(&self) -> crate::guns::AmmoDamage {
        let [min_effect, max_effect, penetration, min_radius, max_radius] = self.damage;
        crate::guns::AmmoDamage {
            min_effect,
            max_effect,
            penetration,
            min_radius,
            max_radius,
        }
    }

    fn role(&self) -> GunRole {
        if self.anti_aircraft {
            GunRole::AntiAircraft
        } else {
            GunRole::Surface
        }
    }
}

fn damage_values(d: &crate::guns::AmmoDamage) -> [f64; 5] {
    [
        d.min_effect,
        d.max_effect,
        d.penetration,
        d.min_radius,
        d.max_radius,
    ]
}

/// A site to add (the game builds these from the campaign's land units).
#[derive(Debug, Clone, PartialEq)]
pub struct LandSiteSpec {
    /// Instance name.
    pub name: String,
    /// Class (`ClassName`).
    pub class: String,
    /// Side.
    pub side: Side,
    /// Country (`Origin`), whose side of the day it takes ([`crate::sides`]); `None`: it
    /// keeps `side`.
    pub country: Option<String>,
    /// Mission-frame position (metres; `y` ignored).
    pub position: DVec3,
    /// Heading: compass radians (the layer unit's `Heading`, *data*).
    pub heading: f64,
    /// `CrewRating` 0..4.
    pub crew_rating: i64,
    /// The mission's `Loadout` label, if any (the AA platform's guns).
    pub loadout: Option<String>,
    /// The caller's tag (a campaign group), for [`remove_group`].
    pub group: u64,
}

/// A land site in play.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct LandSite {
    /// Instance name.
    pub name: String,
    /// Class.
    pub class: String,
    /// Kind.
    pub kind: SiteKind,
    /// Side.
    pub side: Side,
    /// Country, whose side of the day it takes ([`crate::sides`]); `None`: it keeps `side`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub country: Option<String>,
    /// Mission-frame position of the guns (metres).
    pub position: DVec3,
    /// Heading of the model: compass radians (the layer's `Heading`, *data*).
    pub heading: f64,
    /// Crew skill (`asw::Skill` of its `CrewRating`).
    pub skill: f64,
    /// Guns.
    pub guns: Vec<SiteGun>,
    /// The caller's tag.
    pub group: u64,
    /// Still in play.
    pub active: bool,
    /// Rounds fired.
    pub fired: u32,
    /// Rounds that hit.
    pub hits: u32,
    /// The boat it lights or fires at now (unit number).
    pub target: Option<u32>,
    /// How far it sees by day (m): the `AI_Visual` set's `MaxRange`.
    pub sight: f64,
    /// The class's model (`data/Land/<F>/<F>.dat`), for drawing.
    pub model: String,
    /// Footprint: the class cfg's `Length` and `Width` (m).
    pub size: [f64; 2],
    /// What it takes: hit points, armour, damage multiplier ([`site_strength`]).
    pub strength: SiteStrength,
    /// Damage taken (effect units, against `strength.hit_points`).
    pub damage: f64,
    /// Out of hit points: silent and dark, drawn as it stands.
    pub destroyed: bool,
    /// The mission's `Loadout` label it was added with (picks its equipment, as for its
    /// guns; the model is drawn with the same).
    pub loadout: Option<String>,
}

impl LandSite {
    /// In play and not destroyed: its guns fire and its light burns.
    pub fn in_action(&self) -> bool {
        self.active && !self.destroyed
    }

    /// Radius of its footprint (m): half the longer side of `size`.
    pub fn radius(&self) -> f64 {
        0.5 * self.size[0].max(self.size[1])
    }

    /// Health 0..1 (1 untouched).
    pub fn health(&self) -> f64 {
        (1.0 - self.damage / self.strength.hit_points.max(1e-9)).clamp(0.0, 1.0)
    }
}

impl Default for LandSite {
    fn default() -> Self {
        LandSite {
            name: String::new(),
            class: String::new(),
            kind: SiteKind::Battery,
            side: Side::Neutral,
            country: None,
            position: DVec3::ZERO,
            heading: 0.0,
            skill: 0.0,
            guns: Vec::new(),
            group: 0,
            active: false,
            fired: 0,
            hits: 0,
            target: None,
            sight: crate::sensors::AIRCRAFT_VISUAL_RANGE,
            model: String::new(),
            size: [0.0; 2],
            strength: SiteStrength::default(),
            damage: 0.0,
            destroyed: false,
            loadout: None,
        }
    }
}

/// A round from a site in flight.
#[derive(Debug, Clone, PartialEq, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct LandShell {
    /// Index of the firing site.
    pub site: u32,
    /// The site's gun that fired (index in `LandSite::guns`).
    pub gun: u8,
    /// When it was fired.
    pub fired: Tick,
    /// The boat aimed at (unit number).
    pub target: Option<u32>,
    /// Arrives.
    pub impact: Tick,
    /// It strikes the boat (else it falls at `end`).
    pub hit: bool,
    /// Where a miss falls (mission frame).
    pub end: DVec3,
    /// Effect if it hits.
    pub effect: f64,
    /// The round's damage record (`AmmoDamageInfo`: its `AP` and its reach beyond the box it
    /// strikes).
    pub damage: crate::guns::AmmoDamage,
    /// Where a hit strikes, in the boat's frame: m forward of midships, height above the
    /// waterline (m), across (m, to starboard).
    pub local: DVec3,
}

/// The land sites and their rounds in flight.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct LandState {
    /// Sites (indices stay stable: removed sites are kept, inactive).
    pub sites: Vec<LandSite>,
    /// Rounds in flight.
    pub shells: Vec<LandShell>,
}

impl LandState {
    /// Sites in play.
    pub fn active(&self) -> impl Iterator<Item = (usize, &LandSite)> {
        self.sites.iter().enumerate().filter(|(_, s)| s.active)
    }
}

/// A land site for the renderer (in the snapshot): its model where it stands.
#[derive(Debug, Clone, PartialEq)]
pub struct LandSiteView {
    /// Index in `LandState::sites`.
    pub site: u32,
    /// The class's model (`.dat` path).
    pub model: String,
    /// Where it stands (mission frame; `y` the ground).
    pub position: DVec3,
    /// Heading of the model: compass radians.
    pub heading: f64,
    /// What it is (a structure is not a defence).
    pub kind: SiteKind,
    /// Side.
    pub side: Side,
    /// Destroyed.
    pub destroyed: bool,
    /// Health 0..1.
    pub health: f64,
    /// The `Loadout` label its equipment was chosen by (the model's guns).
    pub loadout: Option<String>,
}

impl Default for LandSiteView {
    fn default() -> Self {
        Self {
            site: 0,
            model: String::new(),
            position: DVec3::ZERO,
            heading: 0.0,
            kind: SiteKind::Battery,
            side: Side::Neutral,
            destroyed: false,
            health: 1.0,
            loadout: None,
        }
    }
}

impl LandSiteView {
    /// The sites in play that have a model.
    pub fn capture(state: &SimState) -> Vec<Self> {
        state
            .land
            .active()
            .filter(|(_, s)| !s.model.is_empty())
            .map(|(i, s)| LandSiteView {
                site: i as u32,
                model: s.model.clone(),
                position: s.position,
                heading: s.heading,
                kind: s.kind,
                side: s.side,
                destroyed: s.destroyed,
                health: s.health(),
                loadout: s.loadout.clone(),
            })
            .collect()
    }
}

/// Folder of every class under `data/Land` (`[Unit] ClassName` of the cfg, case-insensitive)
/// and the class's `.dat` path.
#[derive(Debug, Clone, Default)]
pub struct LandCatalog {
    models: HashMap<String, String>,
    /// The class cfg's `Length` and `Width` (m) by class (lower case).
    sizes: HashMap<String, [f64; 2]>,
    /// The AI's visual range (m): `AI_Sensors.dat` `AI_Visual` `MaxRange`.
    sight: f64,
}

#[cfg(test)]
mod tests;
