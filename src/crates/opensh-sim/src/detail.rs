//! Detail levels for the units nobody can perceive (owner: core; model, rules and costs:
//! `documentation/simulation/detail-levels.md`, "Detail levels").
//!
//! Every check ([`DetailConfig::check_ticks`], at the start of the tick after the light)
//! decides for each ship and submarine but the player's whether it is *in play*: within reach of
//! the player's sensors or of its own sensors on the player (visual by the visual pass's
//! own bound for the pair, hydrophone, active sonar as heard, radar, radar warning; from the
//! data's sets, the light and the weather), within reach of an own-side unit in play, within
//! reach of a hostile unit or it of one, engaged (damaged, burning, sinking, firing, hunting
//! or alarmed, alerted, a torpedo within its run), or under way over shallow water or near a
//! minefield or net within [`DetailConfig::hazard_reach`] of the player's boat (farther off
//! only where a unit goes counts). A margin on every reach and a hold time keep units from flapping.
//!
//! A ship or submarine out of play runs [`Detail::Kinematic`] (a boat at the depth she is
//! at): the helmsman's (or the convoy's) course
//! and speed orders followed kinematically (`physics::kinematic`), no wave sampling, no
//! sensors as an observer (its contacts fade as out of sight), no avoidance, collisions with
//! other ships out of play, sea-floor or hazard checks, no guns or escort AI. A convoy whose
//! members on station are all out of play, settled on their stations and not alerted runs
//! as a group ([`Detail::Group`]): its guide follows the route with its zig-zag, wheel and
//! speed (`convoy`), and the members ride at their stations at the formation's course and
//! speed. When the group or any member comes into play every member is handed back to full
//! detail on its station with the convoy's course and speed. The render camera never
//! decides anything here (`instructions/code-conventions.md`, "Camera state never feeds
//! world state"); without a player boat every unit runs at full detail.
//!
//! A ship or submarine in play (at full detail) *watches* only while a hostile unit is
//! within reach of it or it of one (the same reaches and margins), or while it is engaged:
//! otherwise its sensors neither look nor listen and its contacts fade as out of sight. A
//! moored harbour full of own ships in the player's sight then costs its physics, not
//! every observer's look at every other unit. Nothing but its own sensors reads a unit's
//! contacts of units that are not hostile to it (the AI, escorts, guns, convoys, ramming,
//! searchlights and aircraft all pick hostile targets; the player's boat always watches),
//! and a unit that does not watch has no hostile within reach, so the fight goes on
//! exactly as with every unit watching. The player's boat, aircraft and torpedoes always
//! watch.
//!
//! Levels, the last check each unit was in play, who watches and the last check each had a
//! reason to, and the grouped convoys are saved (`sim.detail`), so a loaded patrol goes on
//! exactly as the saved one.

mod save;

use glam::DVec3;

use crate::broad::SweepIndex;
use crate::convoy::ConvoyId;
use crate::scratch::refill;
use crate::sensors::{Reach, ReachLook};
use crate::state::{ClassParams, SimState, UnitId, UnitKind};
use crate::time::{DT, Tick};

/// How much of the simulation a unit gets.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Default, serde::Serialize, serde::Deserialize,
)]
pub enum Detail {
    /// Every system.
    #[default]
    Full,
    /// Out of play on its own: kinematic route following, no sensors, no checks.
    Kinematic,
    /// Out of play as a member of a convoy run as a group: placed on its station.
    Group,
}

/// The rules' margins and intervals. *Ours* (`documentation/open-values/sensors.md`, "Detail
/// levels").
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct DetailConfig {
    /// Ticks between two checks (20 = one simulated second).
    pub check_ticks: u64,
    /// A unit out of play comes into play this far beyond a reach (m).
    pub enter_margin: f64,
    /// A unit in play leaves it only this far beyond every reach (m).
    pub leave_margin: f64,
    /// ... and only after this long without a reason to be in play (s).
    pub hold: f64,
    /// Under way over water shallower than this the floor checks need full detail (m).
    pub shallow: f64,
    /// Under way within this of a minefield's or net's bounds (m).
    pub hazard_margin: f64,
    /// Shallows and hazards keep a unit in play only this close to the player's boat (m):
    /// farther off only where it goes counts, not whether it grounds or meets a mine.
    pub hazard_reach: f64,
    /// A ship faster than this is under way (m/s).
    pub moving: f64,
    /// An alerted ship stays in play this long after the alarm (s).
    pub alert_hold: f64,
    /// A convoy runs as a group only with every member on station this close to it (m).
    pub group_settle: f64,
    /// A torpedo keeps the ships within its longest run plus this in play (m).
    pub torpedo_margin: f64,
}

impl Default for DetailConfig {
    fn default() -> Self {
        Self {
            check_ticks: 20,
            enter_margin: 3000.0,
            leave_margin: 6000.0,
            hold: 120.0,
            shallow: 40.0,
            hazard_margin: 2000.0,
            hazard_reach: 20_000.0,
            moving: 0.25,
            alert_hold: 1800.0,
            group_settle: 250.0,
            torpedo_margin: 2000.0,
        }
    }
}

/// The detail table (`SimState::detail`).
#[derive(Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct DetailState {
    /// The rules' margins and intervals.
    pub config: DetailConfig,
    /// Every unit at full detail ([`DetailState::set_force_full`]).
    force_full: bool,
    /// Each unit's level.
    levels: Vec<Detail>,
    /// The last check that found each unit in play.
    last_in: Vec<Option<Tick>>,
    /// The convoys run as a group, by convoy index.
    grouped: Vec<bool>,
    /// Whether each unit's sensors look and listen (module docs; true until a check says
    /// otherwise).
    watching: Vec<bool>,
    /// The last check that found a reason for each unit to watch.
    last_watch: Vec<Option<Tick>>,
    /// A check's working lists, kept for the next (not saved; not part of the state).
    #[serde(skip)]
    lists: CheckLists,
}

impl std::fmt::Debug for DetailState {
    /// The state without the working lists (as derived otherwise).
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DetailState")
            .field("config", &self.config)
            .field("force_full", &self.force_full)
            .field("levels", &self.levels)
            .field("last_in", &self.last_in)
            .field("grouped", &self.grouped)
            .field("watching", &self.watching)
            .field("last_watch", &self.last_watch)
            .finish()
    }
}

/// The lists a check works with ([`update`], [`perceive`]), refilled at each check. They
/// carry nothing from one check to the next: equal whatever they hold, and a clone starts
/// empty.
#[derive(Default)]
struct CheckLists {
    players: Vec<UnitId>,
    /// Per unit: in play now.
    in_play: Vec<bool>,
    /// Per unit: a reason to watch now.
    watch: Vec<bool>,
    /// Per unit: wanted at full detail.
    wanted: Vec<bool>,
    /// Per unit: its sensors' reach, and its reach against any target.
    reach: Vec<Reach>,
    any: Vec<f64>,
    /// The units in play that look on a player boat's behalf.
    perceivers: Vec<usize>,
    /// The live units by position.
    hostiles: SweepIndex,
    /// The torpedoes running: where, and how far each can still run.
    torpedoes: Vec<(DVec3, f64)>,
}

impl Clone for CheckLists {
    fn clone(&self) -> Self {
        Self::default()
    }
}

impl PartialEq for CheckLists {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl DetailState {
    /// Adds the row of a new unit (full detail until the next check).
    pub fn on_spawn(&mut self, id: UnitId) {
        let n = id.index() + 1;
        if self.levels.len() < n {
            self.levels.resize(n, Detail::Full);
            self.last_in.resize(n, None);
        }
        if self.watching.len() < n {
            self.watching.resize(n, true);
            self.last_watch.resize(n, None);
        }
    }

    /// A unit's level.
    pub fn level(&self, id: UnitId) -> Detail {
        self.levels.get(id.index()).copied().unwrap_or_default()
    }

    /// True when the unit gets every system.
    pub fn full(&self, id: UnitId) -> bool {
        self.level(id) == Detail::Full
    }

    /// True when the unit's sensors look and listen: full detail, and watching (module
    /// docs).
    pub fn observes(&self, id: UnitId) -> bool {
        self.full(id) && self.watches(id)
    }

    /// True while the unit watches (module docs; whatever its level).
    pub fn watches(&self, id: UnitId) -> bool {
        self.watching.get(id.index()).copied().unwrap_or(true)
    }

    /// True while convoy `id` runs as a group.
    pub fn grouped(&self, id: ConvoyId) -> bool {
        self.grouped.get(id.0 as usize).copied().unwrap_or(false)
    }

    /// Forces every unit to full detail from the next tick on (tests, debugging); off,
    /// the rules decide again at the next check. Saved.
    pub fn set_force_full(&mut self, on: bool) {
        self.force_full = on;
    }

    /// See [`DetailState::set_force_full`].
    pub fn force_full(&self) -> bool {
        self.force_full
    }

    /// How many of the ships the rules manage ([`managed`]) are at each level: (full,
    /// kinematic, group).
    pub fn counts(state: &SimState) -> (usize, usize, usize) {
        let mut c = (0, 0, 0);
        for (i, &l) in state.detail.levels.iter().enumerate() {
            if !managed(state, UnitId(i as u32)) {
                continue;
            }
            match l {
                Detail::Full => c.0 += 1,
                Detail::Kinematic => c.1 += 1,
                Detail::Group => c.2 += 1,
            }
        }
        c
    }

    fn any_reduced(&self) -> bool {
        self.levels.iter().any(|&l| l != Detail::Full) || self.watching.contains(&false)
    }
}

/// The units the rules manage: live ships and submarines other than the player's.
/// Aircraft and torpedoes always run at full detail.
pub fn managed(state: &SimState, id: UnitId) -> bool {
    let u = &state.units[id.index()];
    u.alive && !u.removed && !u.player && matches!(u.kind, UnitKind::Ship | UnitKind::Submarine)
}

/// Decides the levels (every [`DetailConfig::check_ticks`]; at once when forced to full)
/// and hands units between the levels (start of the tick, after the light).
pub fn update(state: &mut SimState) {
    let n = state.units.len();
    let d = &mut state.detail;
    if d.levels.len() < n {
        d.levels.resize(n, Detail::Full);
        d.last_in.resize(n, None);
    }
    if d.watching.len() < n {
        d.watching.resize(n, true);
        d.last_watch.resize(n, None);
    }
    let convoys = state.convoy.count();
    if d.grouped.len() < convoys {
        d.grouped.resize(convoys, false);
    }
    if state.detail.force_full {
        if state.detail.any_reduced() {
            restore_all(state);
        }
        return;
    }
    let cfg = state.detail.config;
    if !state.tick.0.is_multiple_of(cfg.check_ticks.max(1)) {
        return;
    }
    let mut lists = std::mem::take(&mut state.detail.lists);
    refill(&mut lists.players, state.players());
    if lists.players.is_empty() {
        state.detail.lists = lists;
        // Nobody to perceive anything: every unit at full detail (as the sea's sampling).
        if state.detail.any_reduced() {
            restore_all(state);
        }
        return;
    }
    let players = std::mem::take(&mut lists.players);
    perceive(state, &players, &mut lists);
    lists.players = players;
    let tick = state.tick;
    let hold = (cfg.hold / DT) as u64;
    let CheckLists {
        in_play,
        watch,
        wanted,
        ..
    } = &mut lists;
    for (i, &reason) in watch.iter().enumerate() {
        let always = !watcher(state, UnitId(i as u32));
        let d = &mut state.detail;
        if reason {
            d.last_watch[i] = Some(tick);
        }
        d.watching[i] =
            reason || always || d.last_watch[i].is_some_and(|t| tick.0.saturating_sub(t.0) < hold);
    }
    refill(
        wanted,
        (0..n).map(|i| {
            if in_play[i] {
                state.detail.last_in[i] = Some(tick);
            }
            in_play[i]
                || state.detail.last_in[i].is_some_and(|t| tick.0.saturating_sub(t.0) < hold)
                || !managed(state, UnitId(i as u32))
        }),
    );
    // A formation comes into play whole: when any member keeping station is wanted, all
    // are (and a group comes back as one).
    let formations: Vec<Vec<UnitId>> = (0..convoys)
        .map(|ci| state.convoy.members(ConvoyId(ci as u32)))
        .collect();
    for on in &formations {
        if on.iter().any(|u| wanted[u.index()]) {
            for u in on {
                wanted[u.index()] = true;
            }
        }
    }
    for (ci, on) in formations.into_iter().enumerate() {
        let id = ConvoyId(ci as u32);
        let ok = !on.is_empty()
            && on.iter().all(|&u| managed(state, u) && !wanted[u.index()])
            && crate::convoy::may_group(state, id);
        let grouped = state.detail.grouped[ci];
        if grouped && !ok {
            ungroup(state, id);
        } else if !grouped && ok && state.convoy.settled(id, cfg.group_settle, &state.bodies) {
            state.detail.grouped[ci] = true;
            crate::convoy::enter_group(state, id);
            for u in on {
                state.detail.levels[u.index()] = Detail::Group;
            }
        }
    }
    for (i, &want) in wanted.iter().enumerate() {
        let id = UnitId(i as u32);
        let level = state.detail.levels[i];
        if level == Detail::Group
            && state
                .convoy
                .convoy_of(id)
                .is_some_and(|c| state.detail.grouped(c))
            && state.convoy.steers(id)
        {
            continue;
        }
        state.detail.levels[i] = if want {
            Detail::Full
        } else {
            Detail::Kinematic
        };
        if want && level != Detail::Full {
            enter_play(state, id);
        }
    }
    state.detail.lists = lists;
}

/// A unit comes into play: out of play it looked at neither the floor nor the fields, so
/// it may be where full detail would never have taken it (aground, in a minefield). Each
/// lets it out unharmed as for a unit placed there (`seabed`, `hazards::enter_play`).
fn enter_play(state: &mut SimState, id: UnitId) {
    state.seabed.enter_play(id);
    crate::hazards::enter_play(state, id);
}

/// Hands a grouped convoy back: every member on station at full detail on its station
/// with the formation's course and speed (`convoy::leave_group`); the next check decides
/// the levels again.
pub fn ungroup(state: &mut SimState, id: ConvoyId) {
    let Some(g) = state.detail.grouped.get_mut(id.0 as usize) else {
        return;
    };
    if !*g {
        return;
    }
    *g = false;
    for u in crate::convoy::leave_group(state, id) {
        state.detail.levels[u.index()] = Detail::Full;
        enter_play(state, u);
    }
}

fn restore_all(state: &mut SimState) {
    for ci in 0..state.detail.grouped.len() {
        ungroup(state, ConvoyId(ci as u32));
    }
    state.detail.levels.fill(Detail::Full);
    state.detail.watching.fill(true);
}

/// The units that watch only with a reason (module docs): live ships and submarines other
/// than the player's.
fn watcher(state: &SimState, id: UnitId) -> bool {
    let u = &state.units[id.index()];
    u.alive && !u.removed && !u.player && matches!(u.kind, UnitKind::Ship | UnitKind::Submarine)
}

fn flat_distance(a: DVec3, b: DVec3) -> f64 {
    (a.x - b.x).hypot(a.z - b.z)
}

/// Which units are in play now (module docs; units the rules do not manage are), and which
/// have a reason to watch ([`watcher`]s with a hostile within reach either way, or engaged;
/// false for the others, which always watch): `lists.in_play` and `lists.watch`.
///
/// Only the units not removed are worked out (`SimState::live_ids`): a unit the rules
/// manage, a [`watcher`] and a `live` unit are none removed.
fn perceive(state: &SimState, players: &[UnitId], lists: &mut CheckLists) {
    let n = state.units.len();
    let cfg = &state.detail.config;
    let look = ReachLook::new(state);
    let margin = |i: usize| {
        if state.detail.levels[i] == Detail::Full {
            cfg.leave_margin
        } else {
            cfg.enter_margin
        }
    };
    let live = |i: usize| {
        let u = &state.units[i];
        u.alive && !u.removed && u.kind != UnitKind::Torpedo
    };
    let CheckLists {
        in_play,
        watch,
        reach,
        any,
        perceivers,
        hostiles,
        torpedoes,
        ..
    } = lists;
    sensor_reach(state, &look, live, reach, any);
    let (reach, any) = (&*reach, &*any);
    let pos = |i: usize| state.bodies[i].position;
    refill(in_play, (0..n).map(|i| !managed(state, UnitId(i as u32))));
    // Each player boat's sensors on the unit and the unit's on the boat (several boats in
    // multiplayer, ADR 0025: in play for any of them).
    for &player in players {
        let p = player.index();
        for id in state.live_ids() {
            let i = id.index();
            if in_play[i] {
                continue;
            }
            let d = flat_distance(pos(i), pos(p));
            let m = margin(i);
            // Beyond either's reach of any target (`any`, which bounds the terms below):
            // out, without working out the visual terms.
            if d.partial_cmp(&(any[p].max(any[i]) + m)) == Some(std::cmp::Ordering::Greater) {
                continue;
            }
            let sets = reach[p].sets().max(reach[i].sets());
            in_play[i] = d <= sets + m
                || d <= reach[p].visual_to(state, &look, id) + m
                || d <= reach[i].visual_to(state, &look, player) + m;
        }
    }
    // Own-side units in a player boat's reach look on its behalf; hostile units within
    // reach of each other may fight.
    let is_player = |i: usize| players.iter().any(|q| q.index() == i);
    let live_rows = || state.live_ids().map(UnitId::index).filter(|&i| live(i));
    refill(
        perceivers,
        live_rows().filter(|&i| {
            !is_player(i)
                && in_play[i]
                && players.iter().any(|q| {
                    let p = q.index();
                    state.units[i].side == state.units[p].side
                        && flat_distance(pos(i), pos(p)) <= any[p].max(any[i]) + cfg.leave_margin
                })
        }),
    );
    // The live units by position, looked up within the widest reach of any.
    hostiles.rebuild(live_rows().map(|i| (i as u32, pos(i).x, pos(i).z)));
    let hostiles = &*hostiles;
    let widest =
        live_rows().map(|i| any[i]).fold(
            0.0,
            |w: f64, a| if a.is_nan() { f64::NAN } else { w.max(a) },
        );
    let near_hostile = |i: usize, m: f64| {
        let at = pos(i);
        let mine = state.units[i].side;
        let mut found = false;
        hostiles.query(at.x, at.z, widest.max(any[i]) + m, |h| {
            let h = h as usize;
            found = found
                || (crate::sensors::acoustic::hostile(mine, state.units[h].side)
                    && flat_distance(at, pos(h)) <= any[h].max(any[i]) + m);
        });
        found
    };
    // The torpedoes running: where, and how far each can still run (its longest run).
    running_torpedoes(state, torpedoes);
    let torpedoes = &*torpedoes;
    watch.clear();
    watch.resize(n, false);
    for id in state.live_ids() {
        let i = id.index();
        if !watcher(state, id) {
            continue;
        }
        let m = if state.detail.watches(id) {
            cfg.leave_margin
        } else {
            cfg.enter_margin
        };
        watch[i] = near_hostile(i, m) || engaged(state, id, torpedoes);
    }
    for id in state.live_ids() {
        let i = id.index();
        if in_play[i] {
            continue;
        }
        let m = margin(i);
        let at = pos(i);
        in_play[i] = perceivers.iter().any(|&q| {
            let d = flat_distance(at, pos(q));
            d <= any[q].max(any[i]) + m
                && (d <= reach[q].sets().max(reach[i].sets()) + m
                    || d <= reach[q].visual_to(state, &look, id) + m)
        }) || near_hostile(i, m)
            || engaged(state, id, torpedoes)
            || (players
                .iter()
                .any(|p| flat_distance(at, pos(p.index())) <= cfg.hazard_reach)
                && near_hazards(state, id));
    }
}

/// Each unit's sensors (`live` units only) and its reach against any target, the tallest
/// hull (a step of [`perceive`]), into `reach` and `any`. Every other row gets what
/// [`Reach::default`] gives.
fn sensor_reach(
    state: &SimState,
    look: &ReachLook,
    live: impl Fn(usize) -> bool,
    reach: &mut Vec<Reach>,
    any: &mut Vec<f64>,
) {
    let n = state.units.len();
    let look = *look;
    // A `live` unit is not removed: a live id.
    let live_rows = || state.live_ids().map(UnitId::index).filter(|&i| live(i));
    let top = live_rows()
        .filter_map(|i| state.damage.hull(UnitId(i as u32)))
        .map(|h| h.height)
        .fold(0.0, f64::max);
    let any_of = |r: &Reach| r.visual_any(&look, top).max(r.sets());
    reach.clear();
    reach.resize(n, Reach::default());
    any.clear();
    any.resize(n, any_of(&Reach::default()));
    for i in live_rows() {
        reach[i] = Reach::of(state, &look, UnitId(i as u32));
        any[i] = any_of(&reach[i]);
    }
}

/// The torpedoes running: where, and how far each can still run (its longest run; a step
/// of [`perceive`]), into `out`.
fn running_torpedoes(state: &SimState, out: &mut Vec<(DVec3, f64)>) {
    refill(
        out,
        state
            .units
            .iter()
            .enumerate()
            .filter(|(_, u)| u.alive && u.kind == UnitKind::Torpedo)
            .map(|(t, u)| {
                let run = match &state.classes[u.class.0 as usize].params {
                    ClassParams::Torpedo(p) => p.speeds.iter().map(|s| s.1).fold(0.0, f64::max),
                    _ => 0.0,
                };
                (state.bodies[t].position, run)
            }),
    );
}

/// The unit is in a fight or its aftermath (module docs).
fn engaged(state: &SimState, id: UnitId, torpedoes: &[(DVec3, f64)]) -> bool {
    let cfg = &state.detail.config;
    let tick = state.tick;
    let dmg = &state.damage;
    if dmg.is_sinking(id) || dmg.flooding(id) > 0.0 || dmg.integrity(id) < 1.0 {
        return true;
    }
    if state.fire.burning(id) || state.asw.controls(id) || state.asw.alarmed(id) {
        return true;
    }
    if state
        .ai
        .alerted_since(id)
        .is_some_and(|t| tick.0.saturating_sub(t.0) as f64 * DT < cfg.alert_hold)
    {
        return true;
    }
    if state.guns.mounts(id).iter().any(|m| m.target().is_some()) {
        return true;
    }
    if state
        .convoy
        .convoy_of(id)
        .is_some_and(|c| crate::convoy::is_alerted(state, c))
    {
        return true;
    }
    let at = state.bodies[id.index()].position;
    torpedoes
        .iter()
        .any(|&(t, run)| flat_distance(at, t) <= run + cfg.torpedo_margin)
}

/// Under way over shallow water or near a minefield or net: the floor and hazard checks
/// need full detail.
fn near_hazards(state: &SimState, id: UnitId) -> bool {
    let cfg = &state.detail.config;
    let b = &state.bodies[id.index()];
    let ordered = state
        .physics
        .helm(id)
        .ordered_speed
        .is_some_and(|v| v.abs() > cfg.moving);
    if b.speed.abs() <= cfg.moving && !ordered {
        return false;
    }
    if state
        .seabed
        .depth_at(b.position.x, b.position.z)
        .is_some_and(|d| d < cfg.shallow)
    {
        return true;
    }
    state.hazards.near_field(
        glam::DVec2::new(b.position.x, b.position.z),
        state.tick.seconds(),
        cfg.hazard_margin,
    )
}
