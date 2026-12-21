//! [`Campaign`]: the three layers loaded, and which groups exist where at a given time
//! (`documentation/campaign/README.md`).

use std::collections::HashMap;
use std::sync::Mutex;

use opensh_core::coords::WorldPos;
use opensh_vfs::{Vfs, VfsError};

use crate::area::{Area, Bounds};
use crate::layers::{
    GroupCategory, Layer, LayerFile, OrdnanceField, RandomGroup, ScriptedGroup, UnitKind,
    parse_layer,
};
use crate::rng::{Purpose, Roll};
use crate::roster::Roster;
use crate::route::{self, MotionState, PathEnd, PathPoint, Reroutes, RouteBound};
use crate::spawn::{GroupKey, SpawnGroup, SpawnUnit, formation, remaining_route, rotate};
use crate::time::CampaignTime;

/// Folder of the layer files.
pub const CAMPAIGN_DIR: &str = "data/Campaigns/Campaign";

/// Metres per unit of waypoint `Radius` and `RandStartRadius`: kilometres (Likely). In
/// the random layer every non-zero waypoint radius is below the shorter of its two legs
/// when read as km (stock: largest ratio 0.95 over 6277 radii; OAE/GWX: 99 % below 0.66),
/// while as metres radii of 15..400 would be meaningless on legs of 100+ km.
pub const RADIUS_UNIT_M: f64 = 1000.0;

/// Margin added round a group's route when pre-filtering by area: the largest formation
/// (9 columns at 2000 m plus the escort screen) fits in it.
const FORMATION_MARGIN_M: f64 = 25_000.0;

/// Spawn attempts counted at most for one group at one time (a bound on a degenerate
/// interval).
const MAX_ATTEMPTS: i64 = 100_000;

/// The head start of a route that ends only after chance back jumps (a `Loop` to an
/// earlier waypoint below 100 %): the instances that set out up to this long before a
/// patrol start (minutes; never shorter than one pass of the route) are at sea at its start;
/// after it they sail on until their rolls let them reach their last waypoint (no lifetime
/// cap). Three weeks: the observer's "up to about three weeks" of traffic already at sea at
/// a patrol start (*guess*, `open-values.md`); no set's data has a head start or pre-roll
/// setting. Finite routes need none (their own duration bounds them); endless ones use it
/// only when no running time of the route can be worked out.
pub const HEAD_START_CAP_MIN: f64 = 21.0 * 1440.0;

/// Errors loading a campaign.
#[derive(Debug, thiserror::Error)]
pub enum CampaignError {
    /// None of the three layer files is in the data.
    #[error("no campaign layer files under {CAMPAIGN_DIR}")]
    NotFound,
    /// A layer file could not be read or parsed.
    #[error("{path}: {message}")]
    Invalid {
        /// Virtual path.
        path: String,
        /// What went wrong.
        message: String,
    },
}

/// A random group template with what the queries need precomputed.
#[derive(Debug, Clone)]
struct RandomEntry {
    group: RandomGroup,
    bounds: Bounds,
    /// Upper bound of an instance's lifetime in minutes; `None` = lives until the group's
    /// exit (endless loop or kept at the end). For chance back jumps only the bound of the
    /// walk (`CHANCE_LOOP_SAFETY_CAP_MIN`).
    lifetime: Option<f64>,
    /// How far before a patrol's start the rolls are placed (minutes): for an endless route
    /// the route's running time ([`route::running_time`]), [`HEAD_START_CAP_MIN`] when none
    /// can be worked out (twoteam/behaviour_spec_two_team.md 9.1 (A)); for chance back jumps
    /// [`HEAD_START_CAP_MIN`], never less than one pass; for a finite route its lifetime.
    head_min: f64,
}

#[derive(Debug, Clone)]
struct ScriptedEntry {
    group: ScriptedGroup,
    bounds: Bounds,
}

/// Counts of what was loaded.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct CampaignReport {
    /// Layer files found, by suffix.
    pub layers: Vec<&'static str>,
    /// Scripted groups and stand-alone units (scripted layer).
    pub scripted_groups: usize,
    /// Land groups and stand-alone land units.
    pub land_groups: usize,
    /// Random group templates.
    pub random_groups: usize,
    /// Minefields and nets.
    pub ordnance: usize,
    /// Units dropped by the parser.
    pub dropped_units: usize,
    /// Random groups dropped (no units or position).
    pub dropped_groups: usize,
    /// Roster class files read.
    pub roster_classes: usize,
}

/// The campaign world of a data set.
#[derive(Debug, Clone)]
pub struct Campaign {
    random: Vec<RandomEntry>,
    scripted: Vec<ScriptedEntry>,
    land: Vec<ScriptedEntry>,
    ordnance: Vec<OrdnanceField>,
    roster: Roster,
    report: CampaignReport,
    /// The placements of the last campaign times asked ([`Campaign::spawns_in`]).
    memo: PlacementMemo,
    /// The patrol's start, from which the traffic's head start counts
    /// ([`Campaign::with_head_start`]).
    head_start: Option<CampaignTime>,
    /// The groups' reroutes every placement follows ([`Campaign::reroute`]; empty without
    /// the extra `convoy_reroute`).
    reroutes: reroute::RerouteTable,
}

/// Campaign times whose placements [`PlacementMemo`] keeps: a streaming update asks
/// several areas at its time (the streaming bubble, the ports, the reports, an order's
/// group) and its read-ahead the next update's time, which the next update asks again.
const MEMO_TIMES: usize = 2;

/// The groups' placements ([`random_instances`], [`scripted_placement`]) at the last
/// [`MEMO_TIMES`] campaign times asked, per entry, made when an area first touches the
/// entry. A placement dead-reckons the group along its route from its start, which for a
/// patrol route with chance loops walks every leg since the campaign put it to sea
/// (hundreds of legs a group, months into a war): a streaming update asked for the same
/// placements four or five times. Placements are pure functions of the entry, the time and
/// the seed, so a kept one is the one made again.
#[derive(Default)]
struct PlacementMemo {
    slots: Mutex<Vec<MemoSlot>>,
}

/// The placements made at one campaign time and seed.
struct MemoSlot {
    t: CampaignTime,
    seed: u64,
    /// Per random entry: its instances (`None`: not made yet).
    random: Vec<Option<Vec<Placed>>>,
    /// Per scripted and per land entry: its placement (`None`: not made yet).
    scripted: Vec<Option<Option<Placed>>>,
    land: Vec<Option<Option<Placed>>>,
}

impl Clone for PlacementMemo {
    /// A copy starts with nothing kept.
    fn clone(&self) -> Self {
        Self::default()
    }
}

impl std::fmt::Debug for PlacementMemo {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PlacementMemo")
    }
}

/// A random-group instance or active scripted group before its units are made.
#[derive(Debug, Clone)]
struct Placed {
    key: GroupKey,
    started: CampaignTime,
    points: Vec<PathPoint>,
    motion: route::Motion,
    /// Offsets (east, north) of followers from the command unit for scripted groups.
    start: (f64, f64),
}

fn path_points(
    waypoints: &[opensh_sim::mission::mis::MisWaypoint],
    roll: impl Fn(usize) -> Roll,
) -> Vec<PathPoint> {
    let count = waypoints.len();
    waypoints
        .iter()
        .enumerate()
        .map(|(k, w)| {
            let (de, dn) = roll(k).in_disc(w.radius.max(0.0) * RADIUS_UNIT_M);
            PathPoint {
                east: w.long + de,
                north: w.lat + dn,
                // NaN (no `Speed` key) keeps the speed, 0 stops the unit there.
                speed_kn: if w.speed_kn.is_finite() {
                    w.speed_kn.max(0.0)
                } else {
                    f64::NAN
                },
                jump: w
                    .loop_to
                    .and_then(|l| usize::try_from(l).ok())
                    .filter(|&l| l < count)
                    .map(|l| (l, w.loop_probability.clamp(0, 100))),
            }
        })
        .collect()
}

impl Campaign {
    /// Loads the three layers from `data/Campaigns/Campaign/Campaign_{LND,RND,SCR}.mis`
    /// and the roster. A missing layer is skipped with a warning; none at all is an error.
    pub fn load(vfs: &Vfs) -> Result<Self, CampaignError> {
        let mut layers = Vec::new();
        for layer in [Layer::Land, Layer::Random, Layer::Scripted] {
            let path = format!("{CAMPAIGN_DIR}/Campaign_{}.mis", layer.suffix());
            match vfs.read(&path) {
                Ok(bytes) => {
                    let file = parse_layer(&bytes, layer).map_err(|e| CampaignError::Invalid {
                        path: path.clone(),
                        message: e.to_string(),
                    })?;
                    layers.push((layer, file));
                }
                Err(VfsError::NotFound(_)) => {
                    tracing::warn!(path, "campaign layer missing");
                }
                Err(e) => {
                    return Err(CampaignError::Invalid {
                        path,
                        message: e.to_string(),
                    });
                }
            }
        }
        if layers.is_empty() {
            return Err(CampaignError::NotFound);
        }
        let campaign = Self::from_layers(layers, Roster::load(vfs));
        let r = &campaign.report;
        tracing::info!(
            random = r.random_groups,
            scripted = r.scripted_groups,
            land = r.land_groups,
            ordnance = r.ordnance,
            roster = r.roster_classes,
            "campaign loaded"
        );
        Ok(campaign)
    }

    /// Builds a campaign from parsed layer files (each tagged with its layer) and a roster.
    pub fn from_layers(layers: Vec<(Layer, LayerFile)>, roster: Roster) -> Self {
        let mut c = Campaign {
            random: Vec::new(),
            scripted: Vec::new(),
            land: Vec::new(),
            ordnance: Vec::new(),
            report: CampaignReport {
                roster_classes: roster.len(),
                ..CampaignReport::default()
            },
            roster,
            memo: PlacementMemo::default(),
            head_start: None,
            reroutes: reroute::RerouteTable::default(),
        };
        for (layer, file) in layers {
            c.report.layers.push(layer.suffix());
            c.report.dropped_units += file.report.dropped_units;
            c.report.dropped_groups += file.report.dropped_groups;
            for group in file.random {
                c.random.push(random_entry(group));
            }
            for group in file.groups {
                let entry = scripted_entry(group);
                if layer == Layer::Land {
                    c.land.push(entry);
                } else {
                    c.scripted.push(entry);
                }
            }
            c.ordnance.extend(file.ordnance);
        }
        c.report.random_groups = c.random.len();
        c.report.scripted_groups = c.scripted.len();
        c.report.land_groups = c.land.len();
        c.report.ordnance = c.ordnance.len();
        c
    }

    /// The campaign for a patrol starting at `start`: a random group whose route never ends
    /// has the instances of one route pass of rolls before `start` and every roll after it
    /// (twoteam/behaviour_spec_two_team.md 9.1 (A)); one whose route ends only after chance
    /// back jumps those of the [`HEAD_START_CAP_MIN`] before `start` and every roll after
    /// it, each until it ends. Without it the head start counts back from the time asked.
    pub fn with_head_start(mut self, start: CampaignTime) -> Self {
        self.head_start = Some(start);
        self
    }

    /// What was loaded.
    pub fn report(&self) -> &CampaignReport {
        &self.report
    }

    /// The roster used for class choice and sides.
    pub fn roster(&self) -> &Roster {
        &self.roster
    }

    /// Random group templates.
    pub fn random_groups(&self) -> impl Iterator<Item = &RandomGroup> {
        self.random.iter().map(|e| &e.group)
    }

    /// Scripted groups and stand-alone units of the scripted layer.
    pub fn scripted_groups(&self) -> impl Iterator<Item = &ScriptedGroup> {
        self.scripted.iter().map(|e| &e.group)
    }

    /// Groups and stand-alone units of the land layer.
    pub fn land_groups(&self) -> impl Iterator<Item = &ScriptedGroup> {
        self.land.iter().map(|e| &e.group)
    }

    /// Every minefield and net of the layers, whatever its dates.
    pub fn ordnance(&self) -> &[OrdnanceField] {
        &self.ordnance
    }

    /// Minefields and nets active at `t` with any waypoint (or the entity) in `area`.
    pub fn ordnance_in(&self, t: CampaignTime, area: &Area) -> Vec<&OrdnanceField> {
        self.ordnance
            .iter()
            .filter(|o| o.window.contains(t))
            .filter(|o| {
                area.contains(o.long, o.lat)
                    || o.waypoints.iter().any(|w| area.contains(w.long, w.lat))
            })
            .collect()
    }

    /// Every group that exists at `t` with its reference point in `area`: random-group
    /// instances spawned before `t` and still on their route, active scripted groups and
    /// units, and land units, each dead-reckoned to `t`. Deterministic for a `seed`; the
    /// same group has the same [`GroupKey`], units and position in every query with that
    /// seed, whatever the area.
    pub fn spawns_in(&self, t: CampaignTime, area: &Area, seed: u64) -> Vec<SpawnGroup> {
        let mut out = Vec::new();
        let mut slots = self
            .memo
            .slots
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let slot = match slots.iter().position(|s| s.t == t && s.seed == seed) {
            Some(k) => k,
            None => {
                if slots.len() >= MEMO_TIMES {
                    slots.remove(0);
                }
                slots.push(MemoSlot {
                    t,
                    seed,
                    random: vec![None; self.random.len()],
                    scripted: vec![None; self.scripted.len()],
                    land: vec![None; self.land.len()],
                });
                slots.len() - 1
            }
        };
        let slot = &mut slots[slot];
        let reroutes = self.reroutes.get();
        for (i, e) in self.random.iter().enumerate() {
            if !area.touches(&e.bounds) {
                continue;
            }
            let instances = slot.random[i].get_or_insert_with(|| {
                random_instances(
                    e,
                    i as u32,
                    t,
                    seed,
                    self.head_start.unwrap_or(t),
                    &reroutes,
                )
            });
            for placed in instances.iter() {
                if area.contains(placed.motion.east, placed.motion.north)
                    && let Some(g) = self.compose_random(&e.group, placed, t, seed)
                {
                    out.push(g);
                }
            }
        }
        for (layer, list, kept) in [
            (Layer::Scripted, &self.scripted, &mut slot.scripted),
            (Layer::Land, &self.land, &mut slot.land),
        ] {
            for (i, e) in list.iter().enumerate() {
                if !area.touches(&e.bounds) {
                    continue;
                }
                let placed = kept[i].get_or_insert_with(|| {
                    scripted_placement(e, layer, i as u32, t, seed, &reroutes)
                });
                if let Some(placed) = placed.as_ref()
                    && area.contains(placed.motion.east, placed.motion.north)
                    && let Some(g) = self.compose_scripted(&e.group, placed, t)
                {
                    out.push(g);
                }
            }
        }
        out
    }
}

mod compose;
mod placement;
mod reroute;

pub use reroute::RouteBranches;

use placement::*;

#[cfg(test)]
mod tests;
