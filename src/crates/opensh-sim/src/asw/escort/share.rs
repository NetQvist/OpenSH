//! How a contact reaches the escorts (part of [`super`]): torpedo attacks and the side's
//! ordinary detections are offered to the group's leader, which plans a hunt, and spread
//! one unit a detection round over the side (`documentation/simulation/escorts/hunt-and-plans.md`);
//! a listener's fixes reach the attackers of its group ([`listener_fix`]); with the extra
//! `escort_group_sharing` a held contact reaches the other escort groups nearby, which send help
//! ([`group_share`]).

use super::*;

/// A contact as the side learns of it: a torpedo attack (the ship, where the torpedo
/// struck or was seen, the remembered contact on the attacker, the escort commander's rough
/// fix, the boat that fired, and whether it struck) or a unit's own new detection of a
/// hostile boat (`found`: the unit, its fix, the boat).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Attacked {
    victim: UnitId,
    position: DVec3,
    fix: DVec3,
    shooter: Option<UnitId>,
    hit: bool,
    found: bool,
}

/// The torpedoes ships see for the first time this tick (`weapons::wake`), each
/// with the remembered contact it gives a ship that holds no contacts: back along the
/// torpedo's track [`FIX_DISTANCE`] from where it was seen
/// (`documentation/open-values/escorts-aircraft.md`).
fn sightings(
    state: &SimState,
    out: &mut Vec<Attacked>,
    running: &mut Vec<UnitId>,
    seen: &mut Vec<crate::weapons::wake::WakeSighting>,
) {
    let tick = state.tick;
    // Only the running torpedoes a lookout can see are ever sighted: none, no sighting.
    crate::weapons::wake::fill_running(state, running);
    if running.is_empty() {
        return;
    }
    for s in state.live_ids() {
        let u = &state.units[s.index()];
        if !u.alive || u.player || u.kind != UnitKind::Ship {
            continue;
        }
        crate::weapons::wake::sighted_among(state, s, running, seen);
        for &w in seen.iter() {
            if !w.first || crate::asw::busy_with_contacts(state, s) {
                continue;
            }
            let shooter = state.weapons.run(w.torpedo).map(|r| r.shooter);
            if shooter
                .filter(|b| b.index() < state.units.len())
                .is_some_and(|b| !crate::asw::hostile_units(state, s, b))
            {
                continue;
            }
            let r = roll(state, tick, s, 0x7E_0000 + u64::from(w.torpedo.0));
            let at = flat(w.position);
            out.push(Attacked {
                victim: s,
                position: at,
                fix: at - heading_vector(w.heading) * fix_distance(r),
                shooter,
                hit: false,
                found: false,
            });
        }
    }
}

/// Torpedo attacks reach the escorts (`documentation/simulation/escorts/contacts-and-crews.md`): a
/// hit (a dud's strike too, *our choice*) on a ship that does not hold its attacker, or a torpedo a
/// ship sees for the first time while it holds no contacts, gives a remembered contact at the rough
/// fix. The victim offers it to its group's leader at once: the group's nearest free escort
/// searches it in the same tick (an escort alone searches itself). The contact then
/// spreads ([`spread`]): every holder passes it to one more unit at each of its detection
/// rounds (`sensors::detect::Rounds`); another group's leader that takes it plans a search at once, its
/// nearest free escort running to the fix. A group already hunting that boat only keeps
/// its hunt. At night the hit ship fires a star shell over the fix if her guns carry one
/// and no other unit takes the report (*reference*), unless one burns near the fix
/// ([`flare_holds_back`]).
pub(crate) fn alarms(
    state: &mut SimState,
    events: &mut Vec<SimEvent>,
    scratch: &mut crate::asw::AswScratch,
) {
    let tick = state.tick;
    let crate::asw::AswScratch {
        hits,
        running,
        seen_wakes,
        subs,
        ..
    } = scratch;
    hits.clear();
    let n = state.units.len();
    for e in events.iter().filter(|e| e.tick == tick) {
        let (torpedo, victim, position, hit) = match e.kind {
            SimEventKind::TorpedoHit {
                torpedo,
                target,
                position,
            } => (torpedo, target, position, true),
            SimEventKind::TorpedoDud { torpedo, target } if torpedo.index() < n => (
                torpedo,
                target,
                state.bodies[torpedo.index()].position,
                false,
            ),
            _ => continue,
        };
        if victim.index() >= n || torpedo.index() >= n {
            continue;
        }
        let shooter = state.weapons.run(torpedo).map(|r| r.shooter);
        // A ship that already holds her attacker needs no fix.
        if shooter.is_some_and(|b| state.sensors.holds(victim, b)) {
            continue;
        }
        hits.push(Attacked {
            victim,
            position,
            fix: hit_fix(state, torpedo, victim),
            shooter,
            hit,
            found: false,
        });
    }
    sightings(state, hits, running, seen_wakes);
    detections(state, hits, subs);
    let night = is_night(state);
    let mut flares: Vec<(UnitId, DVec3)> = Vec::new();
    for (k, a) in hits.iter().enumerate() {
        // The victim's own group: its leader plans at once (an escort that found the boat
        // itself plans its attack in `think`).
        let own = group_of(state, a.victim);
        let mut plans: Vec<(Tick, Group, GroupPlan)> = Vec::new();
        if !(a.found && is_escort(state, a.victim.index()))
            && let Some(p) = group_plan(state, own, a, a.victim, k as u64)
        {
            plans.push((tick, own, p));
        }
        // The spread: other groups' leaders that take the contact plan a hunt, at once,
        // the sweep's 5 km measured from the ship that passed it.
        let passed = spread(state, a.victim, a.found);
        // Another unit takes the report: it was passed on, or the victim's group sends
        // someone other than herself.
        let taken = !passed.is_empty()
            || plans
                .iter()
                .any(|(_, _, p)| plan_units(p).iter().any(|&u| u != a.victim));
        for (due, leader, from) in passed {
            // An aircraft that takes the contact attacks its datum once it has reached it (a
            // boat seen moves on at the speed it had; a torpedo's fix is a still point).
            if state.units[leader.index()].kind == UnitKind::Aircraft {
                if let Some(boat) = a.shooter {
                    let velocity = if a.found {
                        let b = &state.bodies[boat.index()];
                        b.forward() * b.speed
                    } else {
                        DVec3::ZERO
                    };
                    let on_its_way = due.0.saturating_sub(tick.0) as f64 * DT;
                    let r = &mut state.asw.rows[leader.index()];
                    if r.queued_contact.is_none_or(|q| due < q.due) {
                        r.queued_contact = Some(PassedContact {
                            due,
                            boat,
                            fix: a.fix + velocity * on_its_way,
                            velocity,
                        });
                    }
                }
                continue;
            }
            let group = group_of(state, leader);
            if group == own {
                continue;
            }
            if let Some(p) = group_plan(state, group, a, from, k as u64) {
                plans.push((due, group, p));
            }
        }
        for (due, group, plan) in plans {
            match (plan, group) {
                (GroupPlan::Search(u), _) => {
                    let r = &mut state.asw.rows[u.index()];
                    if r.queued_alarm.is_none_or(|(d, _)| due < d) {
                        r.queued_alarm = Some((due, a.fix));
                    }
                }
                // The sweep starts at once (*ours*: not held to the leader's round).
                (GroupPlan::Sweep(escorts), Group::Convoy(c)) => {
                    start_sweep(state, c, &escorts, a.fix, a.shooter, tick);
                }
                (GroupPlan::Sweep(_), Group::Alone(_)) => {}
                // The attack starts at once (*ours*: not held to the leader's round).
                (GroupPlan::Attack(escorts), _) => {
                    if let Some(boat) = a.shooter {
                        let velocity = if a.found {
                            let b = &state.bodies[boat.index()];
                            b.forward() * b.speed
                        } else {
                            DVec3::ZERO
                        };
                        start_held_attack(state, &escorts, boat, (a.fix, velocity), tick);
                    }
                }
            }
        }
        // At night the hit ship fires an illumination round over the fix when no
        // other unit takes the report.
        if a.hit
            && !taken
            && night
            && star_stock(state, a.victim) > state.asw.rows[a.victim.index()].stars_fired
        {
            state.asw.rows[a.victim.index()].stars_fired += 1;
            flares.push((a.victim, a.fix));
        }
    }
    for (ship, at) in flares {
        fire_unless_held_back(state, ship, at, events);
    }
    // The extra `escort_group_sharing`: held contacts reach other escort groups nearby.
    if state
        .fidelity
        .on(crate::fidelity::Switch::EscortGroupSharing)
    {
        group_share(state);
    }
    // Alarms due arrive (the victim's group's in the tick of the attack), and the contacts
    // passed on to aircraft.
    let mut passed_on: Vec<(UnitId, PassedContact)> = Vec::new();
    for i in state.live_ids().map(|id| id.index()) {
        let r = &mut state.asw.rows[i];
        if let Some(q) = r.queued_contact.take_if(|q| q.due <= tick) {
            passed_on.push((UnitId(i as u32), q));
        }
        if let Some((due, fix)) = r.queued_alarm
            && due <= tick
        {
            r.queued_alarm = None;
            r.alarm = Some(fix);
        }
    }
    for (aircraft, q) in passed_on {
        crate::air::take_contact(state, aircraft, q.boat, q.fix, q.velocity);
    }
}

/// A contact on its way to an aircraft: when it arrives (the passing unit's round), the
/// boat, where she is reckoned then and how she moves.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub(crate) struct PassedContact {
    pub(super) due: Tick,
    pub(super) boat: UnitId,
    pub(super) fix: DVec3,
    pub(super) velocity: DVec3,
}

impl Default for PassedContact {
    fn default() -> Self {
        Self {
            due: Tick(0),
            boat: UnitId(0),
            fix: DVec3::ZERO,
            velocity: DVec3::ZERO,
        }
    }
}

/// With the extra `escort_group_sharing`: another escort group's leader takes a contact
/// held by a ship of a group within this of it (m; the default of
/// `Tunable::AswGroupShareRadius`, *guess*) ...
pub const GROUP_SHARE_RADIUS: f64 = 20_000.0;
/// ... the reported fix it takes lies up to this off the passing ship's own fix, drawn per
/// receiving group (m; the default of `Tunable::AswGroupShareError`, *guess*) ...
pub const GROUP_SHARE_ERROR: f64 = 1000.0;
/// ... and it sends this many escorts to search it (*ours*).
pub const GROUP_SHARE_HELPERS: usize = 1;

/// A contact passed to another group by radio: the passing ship's own fix `fix` moved
/// `error` × the second draw on a bearing of the first (draws in `[0, 1)`): the receiving
/// group's own error, never the boat's true place.
pub fn reported_fix(fix: DVec3, error: f64, (bearing, share): (f64, f64)) -> DVec3 {
    flat(fix) + heading_vector(std::f64::consts::TAU * bearing) * (error.max(0.0) * share)
}

/// Escort groups share held contacts (the extra `escort_group_sharing`, run each tick after
/// the side's detections): while a ship of a group that has escorts holds a hostile boat
/// (her own fresh fix, never a memory; the group's best fix when several hold her), every
/// other escort group of her side whose leader lies within `asw.group_share_radius` of her
/// and that is not hunting (no member off patrol, no alarm waiting, none holding the boat
/// itself) takes it as a reported contact: the torpedo alarm's path, its
/// [`GROUP_SHARE_HELPERS`] free escorts nearest the fix searching a fix
/// `asw.group_share_error` rough ([`reported_fix`]), under the escort doctrine in force. A
/// group sends one helper at a time: while she hunts the group is busy; back on patrol
/// (the search's end or the contact forgotten) she rejoins her group.
fn group_share(state: &mut SimState) {
    use crate::tunables::Tunable;
    let tick = state.tick;
    let radius = state.tunables.get(Tunable::AswGroupShareRadius);
    let error = state.tunables.get(Tunable::AswGroupShareError);
    // The escort groups, in unit order.
    let mut groups: Vec<Group> = Vec::new();
    for id in state.live_ids() {
        let g = group_of(state, id);
        if is_escort(state, id.index()) && !groups.contains(&g) {
            groups.push(g);
        }
    }
    if groups.len() < 2 {
        return;
    }
    // Each escort group's held boats: (group, holder, fix).
    let mut held: Vec<(Group, UnitId, (UnitId, Fix, u8))> = Vec::new();
    for id in state.live_ids() {
        let Some(boat) = state.asw.rows.get(id.index()).and_then(|r| r.holding) else {
            continue;
        };
        let u = &state.units[id.index()];
        let g = group_of(state, id);
        if !u.alive || u.player || !groups.contains(&g) {
            continue;
        }
        let Some(k) = own_fix(state, id, boat).filter(|k| age(tick, k.1.at) <= FRESH) else {
            continue;
        };
        match held.iter_mut().find(|h| h.0 == g && h.2.0 == boat) {
            Some(h) if better(k, Some(h.2)) => *h = (g, id, k),
            Some(_) => {}
            None => held.push((g, id, k)),
        }
    }
    for (from, holder, (boat, fix, _)) in held {
        let side = state.units[holder.index()].side;
        let at = state.bodies[holder.index()].position;
        for &g in &groups {
            if g == from {
                continue;
            }
            let Some(leader) = leader_of(state, g) else {
                continue;
            };
            let l = &state.units[leader.index()];
            if !l.alive
                || l.side != side
                || horizontal_hypot(state.bodies[leader.index()].position - at) > radius
                || group_busy(state, g, boat)
            {
                continue;
            }
            let salt = 0x65_0000 + 2 * u64::from(boat.0);
            let draws = (
                roll(state, tick, leader, salt),
                roll(state, tick, leader, salt + 1),
            );
            let report = reported_fix(fix.position, error, draws);
            let mut free: Vec<(f64, UnitId)> = free_of(state, g)
                .into_iter()
                .map(|u| {
                    (
                        horizontal_hypot(state.bodies[u.index()].position - report),
                        u,
                    )
                })
                .collect();
            free.sort_by(|x, y| x.0.total_cmp(&y.0).then(x.1.0.cmp(&y.1.0)));
            for (_, u) in free.into_iter().take(GROUP_SHARE_HELPERS) {
                state.asw.rows[u.index()].queued_alarm = Some((tick, report));
            }
        }
    }
}

/// Whether group `g` is busy for a shared contact on `boat`: a member hunts (off patrol) or
/// has an alarm waiting, or holds the boat herself (her own detection plans her group's
/// hunt).
fn group_busy(state: &SimState, g: Group, boat: UnitId) -> bool {
    let members = match g {
        Group::Convoy(c) => state.convoy.members(c),
        Group::Alone(u) => vec![u],
    };
    members.iter().any(|&u| {
        state.asw.rows.get(u.index()).is_some_and(|r| {
            r.mode != EscortMode::Patrol
                || r.alarm.is_some()
                || r.queued_alarm.is_some()
                || r.holding == Some(boat)
        })
    })
}

/// The escorts a group plan sends.
fn plan_units(plan: &GroupPlan) -> &[UnitId] {
    match plan {
        GroupPlan::Search(u) => std::slice::from_ref(u),
        GroupPlan::Sweep(v) | GroupPlan::Attack(v) => v,
    }
}

/// Fires escort `ship`'s star shell at `at` unless one burns within [`STAR_HOLD_BACK`] of it
/// ([`flare_holds_back`]); a round held back is not spent.
pub(super) fn fire_unless_held_back(
    state: &mut SimState,
    ship: UnitId,
    at: DVec3,
    events: &mut Vec<SimEvent>,
) {
    if flare_holds_back(state.asw.flares(), [], at, state.tick) {
        let r = &mut state.asw.rows[ship.index()];
        r.stars_fired = r.stars_fired.saturating_sub(1);
    } else {
        crate::asw::fire_star_shell(state, ship, at, events);
    }
}

/// The best own fix of a listener of the same boat in escort `i`'s group (by voice radio),
/// with where the listener stands (a bearing is hers): `own` each escort's own best fix,
/// `hunting` the rows not on patrol. `None` for a listener itself or without one.
pub(super) fn listener_fix(
    state: &SimState,
    i: usize,
    own: &[Option<(UnitId, Fix, u8)>],
    hunting: &[usize],
) -> Option<((UnitId, Fix, u8), DVec3)> {
    let row = &state.asw.rows[i];
    let target = row.target?;
    if row.listener {
        return None;
    }
    let group = group_of(state, UnitId(i as u32));
    hunting
        .iter()
        .copied()
        .filter(|&j| {
            let r = &state.asw.rows[j];
            j != i
                && r.listener
                && r.mode == EscortMode::Attack
                && r.target == Some(target)
                && group_of(state, UnitId(j as u32)) == group
        })
        .filter_map(|j| own.get(j).copied().flatten().map(|k| (k, j)))
        .filter(|(k, _)| k.0 == target)
        .fold(None, |best: Option<((UnitId, Fix, u8), usize)>, (k, j)| {
            if better(k, best.map(|b| b.0)) {
                Some((k, j))
            } else {
                best
            }
        })
        .map(|(k, j)| (k, state.bodies[j].position))
}

/// Whether another escort than `i` attacks `i`'s boat (not a listener): a listener with none
/// left attacks herself ([`listener_released`]).
pub(super) fn attackers_left(state: &SimState, i: usize, hunting: &[usize]) -> bool {
    let target = state.asw.rows[i].target;
    target.is_some()
        && hunting.iter().any(|&j| {
            let r = &state.asw.rows[j];
            j != i && !r.listener && r.mode == EscortMode::Attack && r.target == target
        })
}

/// Whether `u`'s own sensors hold a live hostile ship, submarine or aircraft.
fn holds_hostile(state: &SimState, u: UnitId) -> bool {
    state.sensors.held_by(u).any(|t| {
        state.units.get(t.index()).is_some_and(|x| {
            x.alive
                && crate::asw::hostile_units(state, u, t)
                && matches!(
                    x.kind,
                    UnitKind::Ship | UnitKind::Submarine | UnitKind::Aircraft
                )
        })
    })
}

/// A unit's group: its convoy, or the unit alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Group {
    Convoy(crate::convoy::ConvoyId),
    Alone(UnitId),
}

pub(super) fn group_of(state: &SimState, id: UnitId) -> Group {
    state
        .convoy
        .convoy_of(id)
        .map_or(Group::Alone(id), Group::Convoy)
}

/// The leader of a group (a unit alone leads itself): a convoy's leader, unless she is
/// damaged (`DamageState::ship_damaged`): then the member who takes her lead by the
/// convoy's own handover rule (`convoy::ConvoyState::acting_leader`), none when all on
/// station are damaged.
fn leader_of(state: &SimState, g: Group) -> Option<UnitId> {
    match g {
        Group::Convoy(c) => state.convoy.acting_leader(c, |u| {
            crate::convoy::may_lead(&state.units, &state.damage, u)
        }),
        Group::Alone(u) => Some(u),
    }
}

/// What a group's leader sends at contact `a`'s fix, a remembered contact for it
/// ([`remembered_plan`]): the group's nearest free escort to the victim to search
/// it, or at night the sweep; none when one of the group already hunts the attacker (that
/// hunt is only refreshed). `holder` is the ship whose contact it is for the group
/// (the sweep's 5 km); `salt` keys the plan's draw.
fn group_plan(
    state: &SimState,
    g: Group,
    a: &Attacked,
    holder: UnitId,
    salt: u64,
) -> Option<GroupPlan> {
    let at = state.bodies[a.victim.index()].position;
    let members = match g {
        Group::Convoy(c) => state.convoy.members(c),
        Group::Alone(u) => vec![u],
    };
    // A boat held by a unit's own sensors is better than a remembered datum: an escort only
    // searching one (`Investigate`, `Search`) does not count as hunting her and is free
    // for the attack (*ours*: the observer, 2026-12-19, a destroyer searching a dud's fix
    // while the merchants of her convoy held the boat's periscope in sight).
    let hunted = members.iter().any(|&u| {
        let r = &state.asw.rows[u.index()];
        r.mode != EscortMode::Patrol
            && !(a.found && searching(r.mode))
            && a.shooter.is_some()
            && r.target == a.shooter
    });
    if hunted {
        return None;
    }
    let mut free = free_of(state, g);
    if a.found {
        let more: Vec<UnitId> = members
            .iter()
            .copied()
            .filter(|&u| {
                is_escort(state, u.index())
                    && searching(state.asw.rows[u.index()].mode)
                    && !free.contains(&u)
                    && !state.damage.ship_damaged(u)
            })
            .collect();
        free.extend(more);
    }
    let salt = salt * 64 + u64::from(a.victim.0 % 64);
    let from = state.bodies[holder.index()].position;
    // A unit's own detection is held firm or heard: the attack (or at night the sweep);
    // a torpedo's fix is only remembered: the search.
    if a.found
        && let Some(boat) = a.shooter
    {
        let is_firm = firm(state, a.victim, boat);
        return held_plan(state, g, free, (a.fix, from), is_firm, salt);
    }
    remembered_plan(state, g, free, at, (a.fix, from), salt)
}

/// A mode that only searches a remembered datum.
fn searching(mode: EscortMode) -> bool {
    matches!(mode, EscortMode::Investigate | EscortMode::Search)
}

/// The free escorts of group `g` (an escort alone: itself, if free). A damaged ship
/// (`documentation/simulation/escorts/contacts-and-crews.md`; `DamageState::ship_damaged`) is never
/// free: no plan sends her.
pub(super) fn free_of(state: &SimState, g: Group) -> Vec<UnitId> {
    let mut free = match g {
        Group::Convoy(c) => free_escorts(state, c, None),
        Group::Alone(u) => {
            let r = &state.asw.rows[u.index()];
            (is_escort(state, u.index())
                && r.mode == EscortMode::Patrol
                && r.queued_alarm.is_none())
            .then_some(u)
            .into_iter()
            .collect()
        }
    };
    free.retain(|&u| !state.damage.ship_damaged(u));
    free
}

/// The side's ordinary detections (`documentation/simulation/escorts/hunt-and-plans.md`): a live AI
/// unit whose own sensors now hold a hostile boat (a fix within [`FRESH`]) and held none at the
/// last tick offers it to its group's leader and passes it on ([`spread`]) like an alarm, the
/// boat's position as its fix. Merchants and aircraft pass it like any unit. Held firm or heard, it
/// brings a group's attack ([`held_plan`]: up to three escorts at full speed), not a search; an
/// armed aircraft on patrol that takes it attacks it.
fn detections(state: &mut SimState, out: &mut Vec<Attacked>, boats: &mut Vec<UnitId>) {
    let tick = state.tick;
    boats.clear();
    boats.extend(state.live_ids().filter(|&t| {
        let u = &state.units[t.index()];
        u.alive && u.kind == UnitKind::Submarine
    }));
    // The live ids own their list: the rows below may change while they are walked.
    for id in state.live_ids() {
        let i = id.index();
        let u = &state.units[i];
        let looks = u.alive
            && !u.player
            && matches!(
                u.kind,
                UnitKind::Ship | UnitKind::Submarine | UnitKind::Aircraft
            )
            && state.detail.full(id);
        let now = if looks {
            boats
                .iter()
                .filter(|&&t| t != id && crate::asw::hostile_units(state, id, t))
                .find_map(|&t| {
                    own_fix(state, id, t)
                        .filter(|(_, f, _)| age(tick, f.at) <= FRESH)
                        .map(|(t, f, _)| (t, f.position))
                })
        } else {
            None
        };
        let Some(row) = state.asw.rows.get_mut(i) else {
            continue;
        };
        let was = row.holding;
        row.holding = now.map(|(t, _)| t);
        if let (None, Some((t, at))) = (was, now) {
            out.push(Attacked {
                victim: id,
                position: flat(state.bodies[i].position),
                fix: flat(at),
                shooter: Some(t),
                hit: false,
                found: true,
            });
        }
    }
}

/// How a contact first held by `first` spreads over its side
/// (`documentation/open-values/escorts-aircraft.md`): at each of its detection rounds after it
/// took the contact (0.7–1.3 s apart, 7–13 s in slow rounds; `sensors::detect::
/// Rounds::ahead`, each holder in the rounds it runs now) every holder passes it to **one**
/// unit of its side that holds none, the first suitable one in unit order (not the
/// nearest), of any kind: a unit of the holder's own group at any distance; for a unit of
/// another group (or one alone), that group's leader instead, if it lies within
/// [`SHARE_RANGE`] of the holder, is no merchant and holds no contacts. Returns the tick
/// each unit took it at and the unit that passed it, in the order they took it; the
/// positions are those of the moment of the attack. A contact a unit holds (`held`) also
/// reaches an escort only searching a remembered datum whose sensors hold nothing
/// (*ours*, [`group_plan`]).
fn spread(state: &SimState, first: UnitId, held_contact: bool) -> Vec<(Tick, UnitId, UnitId)> {
    let side = state.units[first.index()].side;
    let units: Vec<UnitId> = state
        .live_ids()
        .filter(|&u| {
            let info = &state.units[u.index()];
            info.alive
                && !info.player
                && info.side == side
                && matches!(
                    info.kind,
                    UnitKind::Ship | UnitKind::Submarine | UnitKind::Aircraft
                )
        })
        .collect();
    let mut held = vec![false; state.units.len()];
    held[first.index()] = true;
    // Units already busy with contacts of their own take none.
    for &u in &units {
        let only_searching = held_contact
            && state
                .asw
                .rows
                .get(u.index())
                .is_some_and(|r| searching(r.mode))
            && !holds_hostile(state, u);
        if u != first && crate::asw::busy_with_contacts(state, u) && !only_searching {
            held[u.index()] = true;
        }
    }
    let merchant = |u: UnitId| {
        matches!(&state.class_of(u).params,
            crate::state::ClassParams::Ship(p) if p.is_merchant())
    };
    let (seed, rounds) = (state.seed, &state.sensors.rounds);
    // A holder's first pass: its first round after the tick it took the contact.
    let pass_after = |h: UnitId, after: Tick| {
        rounds
            .ahead(seed, h, Tick(after.0 + 1), rounds.slow(h))
            .next()
            .unwrap_or(Tick(after.0 + 1))
    };
    // The passes due, earliest first (then by holder id, for a fixed order).
    let mut due = std::collections::BinaryHeap::new();
    due.push(std::cmp::Reverse((pass_after(first, state.tick), first.0)));
    let mut out = Vec::new();
    while let Some(std::cmp::Reverse((when, hid))) = due.pop() {
        let h = UnitId(hid);
        {
            let gh = group_of(state, h);
            let at = state.bodies[h.index()].position;
            let pick = units.iter().find_map(|&u| {
                let gu = group_of(state, u);
                let to = if gu == gh && matches!(gh, Group::Convoy(_)) {
                    u
                } else {
                    let l = leader_of(state, gu)?;
                    if !state.units.get(l.index()).is_some_and(|i| i.alive) {
                        return None;
                    }
                    let near =
                        horizontal_hypot(state.bodies[l.index()].position - at) <= SHARE_RANGE;
                    if !near || merchant(l) {
                        return None;
                    }
                    l
                };
                (!held[to.index()]).then_some(to)
            });
            // A holder that finds no one never will (the holders only grow): it stops.
            if let Some(to) = pick {
                held[to.index()] = true;
                out.push((when, to, h));
                due.push(std::cmp::Reverse((pass_after(to, when), to.0)));
                due.push(std::cmp::Reverse((pass_after(h, when), h.0)));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::super::think::tests::{FORE_ENGINES, deck_gun_hit, destroyer};
    use super::*;

    /// Runs half a second: the rounds' shares reach their zones.
    fn settle(state: &mut SimState, events: &mut Vec<SimEvent>) {
        for _ in 0..10 {
            crate::step(state, &[], events);
        }
    }

    #[test]
    fn a_damaged_guide_hands_over_the_lead_and_no_plan_sends_a_damaged_ship() {
        let mut state = SimState::new(13);
        let a = destroyer(&mut state, DVec3::ZERO);
        let b = destroyer(&mut state, DVec3::new(500.0, 0.0, 0.0));
        let c = destroyer(&mut state, DVec3::new(-500.0, 0.0, 0.0));
        let convoy = crate::convoy::form(&mut state, &[a, b, c], a, 19_410_601).unwrap();
        let g = Group::Convoy(convoy);
        assert_eq!(leader_of(&state, g), Some(a));
        assert_eq!(free_of(&state, g), vec![a, b, c]);
        // A round wrecks the guide's engine room: the next whole member leads, and the
        // guide is no longer free.
        let mut events = Vec::new();
        deck_gun_hit(&mut state, a, FORE_ENGINES, &mut events);
        settle(&mut state, &mut events);
        assert!(state.damage.ship_damaged(a));
        assert_eq!(leader_of(&state, g), Some(b));
        assert_eq!(free_of(&state, g), vec![b, c]);
        // Neither a call for help nor a sweep takes her.
        assert_eq!(super::super::attack_free(&state, convoy, None), vec![b, c]);
        // All of them damaged: none leads, none is free.
        deck_gun_hit(&mut state, b, FORE_ENGINES, &mut events);
        deck_gun_hit(&mut state, c, FORE_ENGINES, &mut events);
        settle(&mut state, &mut events);
        assert_eq!(leader_of(&state, g), None);
        assert!(free_of(&state, g).is_empty());
        // A ship alone leads herself, damaged or not.
        assert_eq!(leader_of(&state, Group::Alone(a)), Some(a));
    }

    #[test]
    fn a_reported_fix_lies_within_the_error_of_the_passing_ships_fix() {
        let fix = DVec3::new(300.0, -60.0, -4000.0);
        for k in 0..100 {
            let draws = ((k as f64 * 0.37) % 1.0, (k as f64 * 0.61) % 1.0);
            let p = reported_fix(fix, GROUP_SHARE_ERROR, draws);
            let off = horizontal_hypot(p - fix);
            assert!(p.y == 0.0, "on the surface");
            assert!(off <= GROUP_SHARE_ERROR + 1e-9, "{off:.0} m");
            assert!((off - GROUP_SHARE_ERROR * draws.1).abs() < 1e-6);
        }
        // No error, the passing ship's own fix.
        assert_eq!(reported_fix(fix, 0.0, (0.3, 0.9)), flat(fix));
    }

    #[test]
    fn a_group_hunting_or_alarmed_takes_no_shared_contact() {
        let mut state = SimState::new(5);
        let a = destroyer(&mut state, DVec3::ZERO);
        let b = destroyer(&mut state, DVec3::new(500.0, 0.0, 0.0));
        let boat = UnitId(99);
        let convoy = crate::convoy::form(&mut state, &[a, b], a, 19_410_601).unwrap();
        let g = Group::Convoy(convoy);
        assert!(!group_busy(&state, g, boat));
        // An alarm waiting for one member: one helper at a time.
        state.asw.rows[b.index()].queued_alarm = Some((state.tick, DVec3::ZERO));
        assert!(group_busy(&state, g, boat));
        state.asw.rows[b.index()].queued_alarm = None;
        // A member that holds the boat herself plans her group's own hunt.
        state.asw.rows[a.index()].holding = Some(boat);
        assert!(group_busy(&state, g, boat));
        assert!(!group_busy(&state, g, UnitId(98)));
        state.asw.rows[a.index()].holding = None;
        // A member off patrol.
        state.asw.rows[b.index()].set_mode(EscortMode::Search, state.tick);
        assert!(group_busy(&state, g, boat));
    }

    /// A contact passed on to an aircraft reaches it at the passing ship's round, the boat
    /// reckoned on to where she is then, not at the moment of the detection.
    #[test]
    fn an_aircraft_takes_a_passed_contact_after_its_delay() {
        use crate::air::{AirMode, AircraftParams};
        use crate::physics::SubmarineParams;
        use crate::state::{Body, ClassParams, Side, UnitClass};
        let mut state = SimState::new(5);
        let ship = destroyer(&mut state, DVec3::ZERO);
        let class = state.add_class(UnitClass {
            name: "plane".into(),
            model: String::new(),
            params: ClassParams::Aircraft(AircraftParams::stand_in_patrol()),
        });
        let body = Body {
            position: DVec3::new(0.0, 500.0, 5000.0),
            speed: 60.0,
            ..Body::default()
        };
        let plane = state.spawn("p", UnitKind::Aircraft, Side::Allies, class, false, body);
        let class = state.add_class(UnitClass {
            name: "boat".into(),
            model: String::new(),
            params: ClassParams::Submarine(SubmarineParams::default()),
        });
        let body = Body {
            position: DVec3::new(0.0, 0.0, -2000.0),
            speed: 5.0,
            ..Body::default()
        };
        let boat = state.spawn("b", UnitKind::Submarine, Side::Axis, class, true, body);
        state.detail.set_force_full(true);
        state.sensors.force_hold(ship, boat);
        let mut events = Vec::new();
        let mut scratch = crate::asw::AswScratch::default();
        let attacks = |state: &SimState| {
            let view = state.air.view(plane).expect("an aircraft");
            view.mode == AirMode::Attack && view.target == Some(boat)
        };
        alarms(&mut state, &mut events, &mut scratch);
        let q = state.asw.rows[plane.index()]
            .queued_contact
            .expect("on its way");
        assert!(q.due > state.tick && q.boat == boat);
        let seconds = (q.due.0 - state.tick.0) as f64 * DT;
        assert!((0.05..=1.3).contains(&seconds), "{seconds} s");
        let fix = own_fix(&state, ship, boat).expect("held").1.position;
        let moved = flat(q.fix) - flat(fix);
        assert!((moved - q.velocity * seconds).length() < 1e-9);
        assert!((q.velocity.length() - 5.0).abs() < 1e-9);
        assert!(!attacks(&state), "not at the moment of the detection");
        state.tick = Tick(q.due.0 - 1);
        alarms(&mut state, &mut events, &mut scratch);
        assert!(!attacks(&state), "not before it is due");
        state.tick = q.due;
        alarms(&mut state, &mut events, &mut scratch);
        assert!(attacks(&state), "when it is due");
        assert_eq!(state.asw.rows[plane.index()].queued_contact, None);
    }
}
