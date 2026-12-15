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
use crate::route::{self, MotionState, PathEnd, PathPoint, RouteBound};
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

/// Spawn attempts tried at most when looking for the first instance of an endless group.
const MAX_ATTEMPTS: i64 = 100_000;

/// The head start of a route that ends only after chance back jumps (a `Loop` to an
/// earlier waypoint below 100 %): its instances live at most this long (minutes; never
/// shorter than one pass of the route), so the ones that set out up to this long before a
/// patrol start are at sea at its start. Three weeks: the observer's "up to about three
/// weeks" of traffic already at sea at a patrol start (*guess*, `open-values.md`); no set's
/// data has a head start or pre-roll setting. Finite routes need no cap (their own duration
/// bounds them); endless ones have one instance.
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
    /// exit (endless loop or kept at the end). For chance back jumps a cut
    /// ([`HEAD_START_CAP_MIN`]): an older instance is gone even if its route goes on.
    lifetime: Option<f64>,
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
                speed_kn: w.speed_kn.max(0.0),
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
        for (i, e) in self.random.iter().enumerate() {
            if !area.touches(&e.bounds) {
                continue;
            }
            let instances =
                slot.random[i].get_or_insert_with(|| random_instances(e, i as u32, t, seed));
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
                let placed =
                    kept[i].get_or_insert_with(|| scripted_placement(e, layer, i as u32, t, seed));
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

    /// Units of a random instance: each copy of each template rolled against its
    /// `SpawnProbability`, classes chosen from the roster where the template names none,
    /// laid out in the formation. `None` if no unit is present.
    fn compose_random(
        &self,
        g: &RandomGroup,
        placed: &Placed,
        t: CampaignTime,
        seed: u64,
    ) -> Option<SpawnGroup> {
        let key = placed.key;
        let ids = [
            key.layer.id(),
            u64::from(key.index),
            u64::from(key.instance),
        ];
        let spawn_date = placed.started.date_code();
        let now_date = t.date_code();
        struct Pick<'a> {
            entry: usize,
            copy: u32,
            class: String,
            name: String,
            tmpl: &'a crate::layers::RandomUnit,
        }
        let mut picks: Vec<Pick> = Vec::new();
        let mut unresolved = 0;
        for (j, u) in g.units.iter().enumerate() {
            for c in 0..u.count {
                let uid = [ids[0], ids[1], ids[2], j as u64, u64::from(c)];
                if !Roll::new(seed, Purpose::UnitPresent, &uid).chance(u.spawn_probability, 0) {
                    continue;
                }
                let class = match &u.class {
                    Some(c) => c.clone(),
                    None => {
                        let all: Vec<_> = self.roster.of_type(&u.origin, u.type_code).collect();
                        let live: Vec<_> = all
                            .iter()
                            .copied()
                            .filter(|c| c.available(spawn_date))
                            .collect();
                        let pool = if live.is_empty() { &all } else { &live };
                        if pool.is_empty() {
                            unresolved += 1;
                            continue;
                        }
                        let r = Roll::new(seed, Purpose::Class, &uid).u64(0);
                        pool[(r % pool.len() as u64) as usize].class_name.clone()
                    }
                };
                let name = self.hull_name(&u.origin, &class, spawn_date, seed, &uid);
                picks.push(Pick {
                    entry: j,
                    copy: c,
                    class,
                    name,
                    tmpl: u,
                });
            }
        }
        if picks.is_empty() {
            return None;
        }
        // Command entry first, then the other column ships, escorts last.
        picks.sort_by_key(|p| {
            (
                p.tmpl.escort,
                !(p.entry == g.command_entry && p.copy == 0),
                p.entry,
                p.copy,
            )
        });
        let escorts = picks.iter().filter(|p| p.tmpl.escort).count();
        let stations = formation(picks.len() - escorts, escorts, g.columns, g.spacing_m);
        let m = placed.motion;
        let mut units: Vec<SpawnUnit> = picks
            .into_iter()
            .zip(stations)
            .map(|(p, station)| {
                let (de, dn) = rotate(station, m.course_deg);
                SpawnUnit {
                    name: p.name,
                    class: p.class,
                    type_code: p.tmpl.type_code,
                    kind: UnitKind::from_type(p.tmpl.type_code),
                    origin: p.tmpl.origin.clone(),
                    side: self
                        .roster
                        .side_of(&p.tmpl.origin, now_date)
                        .unwrap_or(p.tmpl.side),
                    file_side: p.tmpl.side,
                    escort: p.tmpl.escort,
                    docked: false,
                    position: WorldPos::from_mission(m.east + de, m.north + dn, g.height),
                    heading_deg: m.course_deg,
                    speed_kn: m.speed_kn,
                    crew_rating: p.tmpl.crew_rating,
                    cfg_date: p.tmpl.cfg_date,
                    cargo_ext: p.tmpl.cargo_ext,
                    cargo_int: p.tmpl.cargo_int,
                    loadout: p.tmpl.loadout.clone(),
                    station,
                }
            })
            .collect();
        unique_names(&mut units);
        Some(SpawnGroup {
            key,
            name: g.name.clone(),
            category: g.category,
            started: placed.started,
            position: WorldPos::from_mission(m.east, m.north, g.height),
            course_deg: m.course_deg,
            speed_kn: m.speed_kn,
            state: m.state,
            command: 0,
            units,
            route: remaining_route(&placed.points, m.next, g.height),
            delete_on_last_waypoint: g.delete_on_last_waypoint,
            report_pos: (g.report_pos_min, g.report_pos_probability),
            unresolved_units: unresolved,
        })
    }

    /// A hull name of `class` in service on `date`, else `<display name or class>#<n>`.
    fn hull_name(&self, origin: &str, class: &str, date: u32, seed: u64, uid: &[u64]) -> String {
        let r = Roll::new(seed, Purpose::Hull, uid).u64(0);
        if let Some(c) = self.roster.class(origin, class) {
            let hulls: Vec<_> = c.hulls_on(date).filter(|h| !h.name.is_empty()).collect();
            // A single "pseudo hull" is a generic class (bunkers, fishing boats): no name.
            if c.hulls.len() > 1 && !hulls.is_empty() {
                return hulls[(r % hulls.len() as u64) as usize].name.clone();
            }
            if !c.display_name.is_empty() {
                return format!("{}#{}", c.display_name, 1 + r % 99);
            }
        }
        format!("{class}#{}", 1 + r % 99)
    }

    /// Units of an active scripted or land group: each unit in its own window, followers
    /// without a path keeping their start offset from the command unit.
    fn compose_scripted(
        &self,
        g: &ScriptedGroup,
        placed: &Placed,
        t: CampaignTime,
    ) -> Option<SpawnGroup> {
        let m = placed.motion;
        let leader = g.leader();
        let now_date = t.date_code();
        let mut units = Vec::new();
        let mut command = 0;
        for (i, su) in g.units.iter().enumerate() {
            if !su.extras.window.contains(t) {
                continue;
            }
            let u = &su.unit;
            if i == g.command {
                command = units.len();
            }
            let (east, north, heading, speed) = if i == g.command {
                (m.east, m.north, m.course_deg, m.speed_kn)
            } else {
                // Same rule as the sim's loader: a fixed offset from the leader.
                (
                    m.east + (u.long - placed.start.0),
                    m.north + (u.lat - placed.start.1),
                    if m.state == MotionState::Moving {
                        m.course_deg
                    } else {
                        u.heading_deg
                    },
                    m.speed_kn,
                )
            };
            units.push(SpawnUnit {
                name: u.name.clone(),
                class: u.class.clone(),
                type_code: u.type_code,
                kind: UnitKind::from_type(u.type_code),
                origin: u.origin.clone(),
                side: self.roster.side_of(&u.origin, now_date).unwrap_or(u.side),
                file_side: u.side,
                escort: false,
                docked: su.extras.docked,
                position: WorldPos::from_mission(east, north, u.height),
                heading_deg: heading,
                speed_kn: speed,
                crew_rating: u.crew_rating,
                cfg_date: su.extras.cfg_date,
                cargo_ext: su.extras.cargo_ext,
                cargo_int: su.extras.cargo_int,
                loadout: su.extras.loadout.clone(),
                station: (0.0, 0.0),
            });
        }
        if units.is_empty() {
            return None;
        }
        Some(SpawnGroup {
            key: placed.key,
            name: g.name.clone(),
            category: g.category,
            started: placed.started,
            position: WorldPos::from_mission(m.east, m.north, leader.unit.height),
            course_deg: m.course_deg,
            speed_kn: m.speed_kn,
            state: m.state,
            command,
            units,
            route: remaining_route(&placed.points, m.next, leader.unit.height),
            delete_on_last_waypoint: leader.unit.delete_on_last_waypoint,
            report_pos: (
                leader.extras.report_pos_min,
                leader.extras.report_pos_probability,
            ),
            unresolved_units: 0,
        })
    }
}

/// Makes unit names unique inside a group (the sim finds the command unit by name).
fn unique_names(units: &mut [SpawnUnit]) {
    let mut seen: HashMap<String, u32> = HashMap::new();
    for u in units.iter_mut() {
        let n = seen.entry(u.name.clone()).or_insert(0);
        *n += 1;
        if *n > 1 {
            u.name = format!("{} ({})", u.name, n);
        }
    }
}

fn random_entry(group: RandomGroup) -> RandomEntry {
    let mut bounds = Bounds::EMPTY;
    bounds.add(
        group.long,
        group.lat,
        group.start_radius * RADIUS_UNIT_M + FORMATION_MARGIN_M,
    );
    for w in &group.waypoints {
        bounds.add(
            w.long,
            w.lat,
            w.radius.max(0.0) * RADIUS_UNIT_M + FORMATION_MARGIN_M,
        );
    }
    let nominal = path_points(&group.waypoints, |_| Roll::new(0, Purpose::Waypoint, &[]));
    let slack: Vec<f64> = group
        .waypoints
        .iter()
        .enumerate()
        .map(|(k, w)| {
            let prev = if k == 0 {
                group.start_radius
            } else {
                group.waypoints[k - 1].radius
            };
            (w.radius.max(0.0) + prev.max(0.0)) * RADIUS_UNIT_M
        })
        .collect();
    // Placement draws are zero-radius here, so `nominal` is the unrandomised route.
    let bound = route::route_bound((group.long, group.lat), group.speed_kn, &nominal, &slack);
    let lifetime = match bound {
        _ if !group.delete_on_last_waypoint => None,
        RouteBound::Finite(m) => Some(m * 1.05 + 1.0),
        RouteBound::Chance(m) => Some((m * 1.05 + 1.0).max(HEAD_START_CAP_MIN)),
        RouteBound::Endless => None,
    };
    RandomEntry {
        group,
        bounds,
        lifetime,
    }
}

fn scripted_entry(group: ScriptedGroup) -> ScriptedEntry {
    let mut bounds = Bounds::EMPTY;
    for su in &group.units {
        let u = &su.unit;
        bounds.add(
            u.long,
            u.lat,
            su.extras.start_radius * RADIUS_UNIT_M + 1000.0,
        );
        for w in &u.waypoints {
            bounds.add(w.long, w.lat, w.radius.max(0.0) * RADIUS_UNIT_M + 1000.0);
        }
    }
    // Followers keep their offset from the leader along the whole route.
    let leader = group.leader().unit.clone();
    let (mut max_de, mut max_dn) = (0.0f64, 0.0f64);
    for su in &group.units {
        max_de = max_de.max((su.unit.long - leader.long).abs());
        max_dn = max_dn.max((su.unit.lat - leader.lat).abs());
    }
    bounds.min_e -= max_de;
    bounds.max_e += max_de;
    bounds.min_n -= max_dn;
    bounds.max_n += max_dn;
    ScriptedEntry { group, bounds }
}

/// Instances of a random group alive at `t`.
///
/// Spawn attempt `k` happens at `entry + DelayMin + k * DelayMinInterv` while inside the
/// group's window and succeeds with `SpawnProbability` percent (Likely). An instance
/// starts at the group's position (within `RandStartRadius`), runs its route at the
/// group's speed and is removed at its last waypoint. Groups whose route never ends (a
/// back jump of 100 %, or `DeleteOnLastWaypoint=false`) have one instance, from their
/// first successful attempt to their exit (OpenSH choice: repeating attempts would pile
/// up hundreds of endless patrols); finite instances outlive the group's exit date.
/// Routes that end only after chance back jumps repeat like finite ones, each instance
/// living at most [`HEAD_START_CAP_MIN`].
///
/// This is the traffic's head start: every instance that set out before `t` and is still
/// on its route is placed where its route has taken it by `t`, computed directly.
fn random_instances(e: &RandomEntry, index: u32, t: CampaignTime, seed: u64) -> Vec<Placed> {
    let g = &e.group;
    let first = g.window.entry.0.saturating_add(g.delay_min);
    let last_time = t.0.min(g.window.exit.0.saturating_sub(1));
    if last_time < first {
        return Vec::new();
    }
    let interval = g.interval_min;
    let k_max = if interval > 0 {
        (last_time - first) / interval
    } else {
        0
    };
    let spawn_ok = |k: i64| {
        Roll::new(
            seed,
            Purpose::Spawn,
            &[Layer::Random.id(), u64::from(index), k as u64],
        )
        .chance(g.spawn_probability, 0)
    };
    let mut out = Vec::new();
    match e.lifetime {
        None => {
            if t >= g.window.exit {
                return out;
            }
            if let Some(k) = (0..=k_max.min(MAX_ATTEMPTS)).find(|&k| spawn_ok(k))
                && let Some(p) = place_random(g, index, k, first + k * interval, t, seed)
            {
                out.push(p);
            }
        }
        Some(life) => {
            let k_min = if interval > 0 {
                ((t.0 as f64 - life - first as f64) / interval as f64)
                    .ceil()
                    .max(0.0) as i64
            } else {
                0
            };
            for k in k_min.max(k_max - MAX_ATTEMPTS)..=k_max {
                let spawned = first + k * interval;
                if (t.0 - spawned) as f64 > life {
                    continue;
                }
                if spawn_ok(k)
                    && let Some(p) = place_random(g, index, k, spawned, t, seed)
                {
                    out.push(p);
                }
            }
        }
    }
    out
}

/// One instance spawned at `spawned` (attempt `k`) walked to `t`; `None` once removed.
fn place_random(
    g: &RandomGroup,
    index: u32,
    k: i64,
    spawned: i64,
    t: CampaignTime,
    seed: u64,
) -> Option<Placed> {
    let ids = [Layer::Random.id(), u64::from(index), k as u64];
    let (se, sn) = Roll::new(seed, Purpose::Start, &ids).in_disc(g.start_radius * RADIUS_UNIT_M);
    let start = (g.long + se, g.lat + sn);
    let points = path_points(&g.waypoints, |wp| {
        Roll::new(
            seed,
            Purpose::Waypoint,
            &[ids[0], ids[1], ids[2], wp as u64],
        )
    });
    let end = if g.delete_on_last_waypoint {
        PathEnd::Delete
    } else {
        PathEnd::Stop
    };
    let motion = route::walk(
        start,
        g.speed_kn,
        g.heading_deg,
        &points,
        end,
        (t.0 - spawned) as f64,
        |wp, visit| {
            Roll::new(
                seed,
                Purpose::Jump,
                &[ids[0], ids[1], ids[2], wp as u64, visit],
            )
            .chance(g.waypoints[wp].loop_probability, 0)
        },
    );
    (motion.state != MotionState::Finished).then_some(Placed {
        key: GroupKey {
            layer: Layer::Random,
            index,
            instance: u32::try_from(k).unwrap_or(u32::MAX),
        },
        started: CampaignTime(spawned),
        points,
        motion,
        start,
    })
}

/// A scripted or land group at `t`: active while its command unit's window contains `t`,
/// dead-reckoned along the command unit's route from its entry time.
fn scripted_placement(
    e: &ScriptedEntry,
    layer: Layer,
    index: u32,
    t: CampaignTime,
    seed: u64,
) -> Option<Placed> {
    let g = &e.group;
    let leader = g.leader();
    let w = leader.extras.window;
    if !w.contains(t) {
        return None;
    }
    let u = &leader.unit;
    let ids = [layer.id(), u64::from(index), 0];
    let (se, sn) =
        Roll::new(seed, Purpose::Start, &ids).in_disc(leader.extras.start_radius * RADIUS_UNIT_M);
    let start = (u.long + se, u.lat + sn);
    let points = path_points(&u.waypoints, |wp| {
        Roll::new(seed, Purpose::Waypoint, &[ids[0], ids[1], 0, wp as u64])
    });
    let started = w.entry.plus_minutes(u.delay_min.max(0) as f64);
    let static_unit = matches!(g.category, GroupCategory::Land)
        || u.speed_kn <= 0.0 && points.iter().all(|p| p.speed_kn <= 0.0);
    let motion = if static_unit {
        route::Motion {
            east: start.0,
            north: start.1,
            course_deg: u.heading_deg,
            speed_kn: 0.0,
            next: None,
            state: MotionState::Stopped,
        }
    } else {
        route::walk(
            start,
            u.speed_kn,
            u.heading_deg,
            &points,
            if u.delete_on_last_waypoint {
                PathEnd::Delete
            } else {
                PathEnd::Stop
            },
            t.minutes_since(started).max(0) as f64,
            |wp, visit| {
                Roll::new(seed, Purpose::Jump, &[ids[0], ids[1], 0, wp as u64, visit])
                    .chance(u.waypoints[wp].loop_probability, 0)
            },
        )
    };
    (motion.state != MotionState::Finished).then_some(Placed {
        key: GroupKey {
            layer,
            index,
            instance: 0,
        },
        started,
        points: if static_unit { Vec::new() } else { points },
        motion,
        start: (u.long, u.lat),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layers::tests::RND;
    use crate::roster::RosterClass;
    use opensh_core::coords::GeoPos;

    fn campaign() -> Campaign {
        let file = parse_layer(RND.as_bytes(), Layer::Random).unwrap();
        let mut roster = Roster::default();
        roster.add(RosterClass {
            class_name: "DDTest".into(),
            origin: "British".into(),
            category: "Sea".into(),
            type_code: 4,
            appearance: 19380101,
            disappearance: 19460101,
            display_name: "Test DD".into(),
            hulls: Vec::new(),
        });
        Campaign::from_layers(vec![(Layer::Random, file)], roster)
    }

    #[test]
    fn daily_convoy_instances() {
        let c = campaign();
        // Route: 1200 km east at 10 knots = 64.8 h; a spawn every 24 h from 01:00 on
        // 1 January 1941, so on 10 January 12:00 three instances are under way.
        let t = CampaignTime::from_codes(19410110, 1200).unwrap();
        let groups = c.spawns_in(t, &Area::World, 1);
        assert_eq!(groups.len(), 3, "{groups:#?}");
        for g in &groups {
            assert_eq!(g.units.len(), 6);
            assert_eq!(g.count_escorts(), (4, 2));
            assert!(
                g.units
                    .iter()
                    .filter(|u| u.escort)
                    .all(|u| u.class == "DDTest")
            );
            assert!((g.course_deg - 90.0).abs() < 1e-6);
            assert_eq!(g.state, MotionState::Moving);
            let age_min = t.minutes_since(g.started) as f64;
            let expected = age_min * 10.0 * opensh_sim::physics::KNOT * 60.0;
            assert!((g.position.east() - expected).abs() < 1.0);
        }
        // Same seed, same answer; the area only filters.
        let again = c.spawns_in(t, &Area::World, 1);
        assert_eq!(groups, again);
        let first = &groups[0];
        let near = c.spawns_in(t, &Area::around(first.geo(), 10_000.0), 1);
        assert_eq!(near.len(), 1);
        assert_eq!(near[0], *first);
        // After the window plus the route time, nothing is left.
        let late = CampaignTime::from_codes(19410301, 0).unwrap();
        assert!(c.spawns_in(late, &Area::World, 1).is_empty());
    }

    /// The fixture's convoy changed by `edit` (its template is the only one).
    fn campaign_with(edit: impl FnOnce(&mut RandomGroup)) -> Campaign {
        let mut file = parse_layer(RND.as_bytes(), Layer::Random).unwrap();
        edit(&mut file.random[0]);
        let roster = campaign().roster;
        Campaign::from_layers(vec![(Layer::Random, file)], roster)
    }

    #[test]
    fn head_start_places_a_convoy_mid_route() {
        // One attempt (no repeat) at 1941-01-01 01:00; 4000 km due east at 10 knots.
        let c = campaign_with(|g| {
            g.interval_min = 0;
            g.waypoints[1].long = 4_000_000.0;
        });
        let set_out = CampaignTime::from_codes(19410101, 100).unwrap();
        let patrol = set_out.plus_minutes(5.0 * 1440.0);
        let groups = c.spawns_in(patrol, &Area::World, 3);
        assert_eq!(groups.len(), 1, "{groups:#?}");
        let g = &groups[0];
        assert_eq!(g.started, set_out);
        let run = 5.0 * 86_400.0 * 10.0 * opensh_sim::physics::KNOT;
        assert!(
            (g.position.east() - run).abs() < 1.0,
            "{}",
            g.position.east()
        );
        assert!((g.position.north() - 6_000_000.0).abs() < 1e-6);
        assert!((g.course_deg - 90.0).abs() < 1e-9 && g.speed_kn == 10.0);
        assert_eq!(g.state, MotionState::Moving);
        // Past the first waypoint: the rest of the route is the last waypoint only.
        assert_eq!(g.route.len(), 1);
        // The members in formation about it, turned to its course.
        for u in &g.units {
            let (de, dn) = rotate(u.station, g.course_deg);
            assert!((u.position.east() - g.position.east() - de).abs() < 1e-6);
            assert!((u.position.north() - g.position.north() - dn).abs() < 1e-6);
            assert_eq!(u.heading_deg, g.course_deg);
        }
        // Deterministic: the same seed gives the same group, in any area holding it.
        assert_eq!(c.spawns_in(patrol, &Area::World, 3), groups);
        assert_eq!(
            c.spawns_in(patrol, &Area::around(g.geo(), 20_000.0), 3),
            groups
        );
        // Nothing beyond the route's end: still short of it just before, gone after.
        let end_min = 4_000_000.0 / (10.0 * opensh_sim::physics::KNOT * 60.0);
        let before = c.spawns_in(set_out.plus_minutes(end_min - 30.0), &Area::World, 3);
        assert_eq!(before.len(), 1);
        assert!(before[0].position.east() < 4_000_000.0);
        assert!(
            c.spawns_in(set_out.plus_minutes(end_min + 30.0), &Area::World, 3)
                .is_empty()
        );
    }

    #[test]
    fn chance_loops_repeat_within_the_cap() {
        // A 50 % jump back to the start at the last waypoint: daily attempts all month,
        // each instance at most the cap old.
        let c = campaign_with(|g| {
            g.waypoints[1].loop_to = Some(0);
            g.waypoints[1].loop_probability = 50;
            g.window.exit = CampaignTime::from_codes(19410401, 0).unwrap();
        });
        let t = CampaignTime::from_codes(19410320, 1200).unwrap();
        let groups = c.spawns_in(t, &Area::World, 1);
        assert!(groups.len() > 2, "{}", groups.len());
        for g in &groups {
            let age = t.minutes_since(g.started) as f64;
            assert!((0.0..=HEAD_START_CAP_MIN).contains(&age), "{age}");
        }
        assert_eq!(c.spawns_in(t, &Area::World, 1), groups);
    }

    #[test]
    fn mission_group_conversion() {
        let c = campaign();
        let t = CampaignTime::from_codes(19410110, 1200).unwrap();
        let g = &c.spawns_in(t, &Area::World, 1)[0];
        let m = g.to_mis_group();
        assert_eq!(m.units.len(), 6);
        assert_eq!(m.command_index(), g.command);
        assert_eq!(m.units[m.command_index()].waypoints.len(), g.route.len());
        assert!(
            m.units
                .iter()
                .enumerate()
                .all(|(i, u)| i == m.command_index() || u.waypoints.is_empty())
        );
        let _ = GeoPos::default();
    }
}
