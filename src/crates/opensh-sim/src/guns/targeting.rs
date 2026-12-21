//! Whether a station can fire (manned, sea, surfaced) and the choice of target (part of
//! [`super`]).

use super::*;
use crate::ai::kinds::AiKind;

/// Whether a station's crew is at the gun: crew efficiency above 0 with a crew model that
/// has the compartment, else the manned flag (player) or always (AI units).
pub(super) fn manned(state: &SimState, id: UnitId, station: GunStation) -> bool {
    let row = &state.guns.rows[id.index()];
    match state.crew.get(id) {
        Some(c) if c.layout.has(station.compartment()) => {
            crate::crew::efficiency(state, id, station.system()) > 0.0
        }
        _ if row.player || state.units[id.index()].player => row.manned[station.index()],
        _ => true,
    }
}

/// The crew factor of each of a crewed boat's flak mounts (`documentation/open-values/sensors.md`;
/// each flak gun works by its own mount's level, from its own men only, without the bridge officer;
/// A?: an unmanned mount, at None, does not fire): 0 at None, else the level's value, at least
/// `crew::SENSOR_FLOOR`. `None` for other mounts and for units without a crew model. Fills `out`
/// with one entry per mount of `id` (the levels worked out once for all its flak mounts).
pub(super) fn flak_mount_crews(state: &SimState, id: UnitId, out: &mut Vec<Option<f64>>) {
    let row = &state.guns.rows[id.index()];
    out.clear();
    out.resize(row.mounts.len(), None);
    let Some(crew) = state.crew.get(id) else {
        return;
    };
    if !crew.layout.has(crate::crew::Compartment::Flak) {
        return;
    }
    let n = row
        .mounts
        .iter()
        .filter(|m| m.station == GunStation::Flak)
        .count();
    if n == 0 {
        return;
    }
    let levels = crew.flak_mount_levels(n);
    let mut k = 0;
    for (m, c) in row.mounts.iter().zip(out.iter_mut()) {
        if m.station != GunStation::Flak {
            continue;
        }
        let level = levels[k];
        k += 1;
        *c = Some(if level == crate::crew::EfficiencyLevel::None {
            0.0
        } else {
            level.value().max(crate::crew::SENSOR_FLOOR)
        });
    }
}

/// The sea state for gunnery (the modelled sea's, else the sensors' environment).
pub(super) fn sea_state(state: &SimState) -> f64 {
    state
        .sea
        .douglas_sea_state()
        .unwrap_or(state.sensors.environment.sea_state)
}

/// Whether a station can fire now: alive, a boat surfaced, manned, a ship's mounts not
/// under water ([`mounts_awash`]). The
/// sea limit applies when the guns are manned ([`guns_too_rough`]): a crew at the guns
/// stays and fires (the observer, 2026-12-12, from play: crews are not washed off).
pub(super) fn usable(state: &SimState, id: UnitId, station: GunStation) -> bool {
    let info = &state.units[id.index()];
    if !info.alive {
        return false;
    }
    match info.kind {
        UnitKind::Submarine => state.on_surface(id) && manned(state, id, station),
        UnitKind::Ship => manned(state, id, station) && !mounts_awash(&state.bodies[id.index()]),
        UnitKind::Aircraft => true,
        UnitKind::Torpedo => false,
    }
}

/// How far an AI unit's surface guns reach a boat (m): `Sim.cfg [AI Cannons] Max fire
/// range`, the AI's open-fire distance, whatever the guns' own rated range; `None` without a surface gun that fires
/// (`ai::alarm`: an armed merchant that sees a surfaced boat within it is alerted).
pub fn surface_reach(state: &SimState, id: UnitId) -> Option<f64> {
    state
        .guns
        .mounts(id)
        .iter()
        .any(|m| m.gun.role == GunRole::Surface && m.gun.fires())
        .then_some(state.guns.ai.cannons.max_fire_range)
}

/// A boat counts as a gun target while surfaced.
pub(crate) fn surfaced_boat(state: &SimState, t: UnitId) -> bool {
    state.on_surface(t)
}

/// A dived boat that shows only a raised mast above the water (her tower under): the
/// enemy's guns shoot at the periscope they see (`documentation/simulation/guns.md`).
pub(crate) fn mast_boat(state: &SimState, t: UnitId) -> bool {
    state.units[t.index()].kind == UnitKind::Submarine
        && !state.on_surface(t)
        && !tower_boat(state, t)
        && crate::sensors::periscope::head_exposed(state, t)
}

/// A boat not counted surfaced whose tower top still stands out of the calm water: coming
/// up after a blow, settling as she floods, or running awash (*ours*: the observer,
/// 2026-12-19, the guns shoot at whatever of a boat their eyes see; a boat that had blown her
/// tanks lay held in plain sight for a minute without a shot). Whether it is seen is the
/// eyes' rule (`SensorState::held_by`, the waves included).
pub(crate) fn tower_boat(state: &SimState, t: UnitId) -> bool {
    let body = &state.bodies[t.index()];
    state.units[t.index()].kind == UnitKind::Submarine
        && !state.on_surface(t)
        && state
            .damage
            .hull(t)
            .is_some_and(|h| h.height + body.position.y > 0.0)
}

/// A boat an AI gun may take: whatever of her shows above the water, the hull surfaced, the
/// tower awash ([`tower_boat`]) or a raised periscope ([`mast_boat`]); the eyes must hold her.
pub(crate) fn ai_gun_boat(state: &SimState, t: UnitId) -> bool {
    surfaced_boat(state, t) || tower_boat(state, t) || mast_boat(state, t)
}

/// The target a mount engages now, if any.
pub(super) fn choose_target(state: &SimState, id: UnitId, m: &Mount) -> Option<UnitId> {
    let row = &state.guns.rows[id.index()];
    let s = m.station.index();
    let me = state.bodies[id.index()].position;
    let side = state.units[id.index()].side;
    let kind = state.units[id.index()].kind;
    if kind == UnitKind::Aircraft {
        return aircraft_target(state, id, m, me, side);
    }
    let player_side = row.player || state.units[id.index()].player;
    // Holding fire stands over an ordered target too (only the player's boat has fire modes:
    // every other unit fires at will).
    if row.mode[s] != FireMode::FireAtWill {
        return None;
    }
    // A land site ordered and in reach comes before any unit ([`choose_site`]).
    if ordered_site(state, id, m).is_some() {
        return None;
    }
    if let Some(t) = row.ordered[s] {
        return ordered_target(state, id, m, t, me, player_side);
    }
    // A merchant holds fire until it is attacked (`ai::alarm`); a neutral one fires at once
    // on an offender it holds (`documentation/simulation/ai.md`;
    // while the offender's clock runs every neutral
    // treats it as an enemy in every respect, whether or not it was attacked itself).
    if !player_side
        && kind == UnitKind::Ship
        && state.units[id.index()].side != crate::state::Side::Neutral
        && matches!(&state.class_of(id).params, ClassParams::Ship(p) if p.is_merchant())
        && !state.ai.alerted(id)
    {
        return None;
    }
    if !player_side {
        return ai_target(state, id, m, me, kind);
    }
    // Hostile units this unit holds a contact on, in id order (a removed unit is not
    // alive).
    let candidates = || {
        state.sensors.held_by(id).filter(move |&t| {
            let u = &state.units[t.index()];
            t != id && u.alive && crate::asw::hostile_units(state, id, t)
        })
    };
    let open = crew_reach(state, m).min(row.engage[s].unwrap_or(f64::INFINITY));
    let in_reach = |t: &UnitId| {
        target_distance(state, me, *t) <= open && super::firing::bears(state, id, m, *t)
    };
    match m.gun.role {
        // The player's flak: aircraft only, by the officer's priority.
        GunRole::AntiAircraft => {
            let air = candidates()
                .filter(|t| state.units[t.index()].kind == UnitKind::Aircraft)
                .filter(in_reach);
            pick_aircraft(state, me, row.air, air)
        }
        // The player's deck gun: the nearest ship or surfaced boat.
        GunRole::Surface => nearest(
            state,
            me,
            candidates()
                .filter(|&t| {
                    state.units[t.index()].kind == UnitKind::Ship || surfaced_boat(state, t)
                })
                .filter(in_reach),
        ),
    }
}

/// How far (m) the player's crew at mount `m` takes targets: the data's selection range
/// ([`CrewGunnery::selection`]), a deck gun's also within the gun's reach.
fn crew_reach(state: &SimState, m: &Mount) -> f64 {
    let selection = state.guns.crew.selection(m.station);
    match m.gun.role {
        GunRole::AntiAircraft => selection,
        GunRole::Surface => selection.min(m.gun.table.max_range().max(m.gun.max_range)),
    }
}

/// The distance (m) of target `t` from `me` as the crews' ranges count it: to an aircraft
/// through the air, to anything else over the water.
fn target_distance(state: &SimState, me: DVec3, t: UnitId) -> f64 {
    let d = state.bodies[t.index()].position - me;
    if state.units[t.index()].kind == UnitKind::Aircraft {
        d.length()
    } else {
        horizontal(d)
    }
}

/// Drops the orders of player boat `id`'s stations whose target is gone, so that a crew
/// firing at will goes on with the next enemy: a unit dead, dived, out of the boat's sight
/// (neither a held contact nor in plain sight, as the TDC's lock) or outside every mount's
/// reach or arc (*reference*); a land site out of action. A site only out of reach stays
/// ordered (*ours*: it is laid down on the map from far off).
pub(super) fn drop_gone_targets(state: &mut SimState, id: UnitId) {
    for station in [GunStation::Deck, GunStation::Flak] {
        let s = station.index();
        let row = &state.guns.rows[id.index()];
        let unit_gone = row.ordered[s].is_some_and(|t| !still_a_target(state, id, station, t));
        let site_gone = row.site[s].is_some_and(|si| !site_stands(state, id, si));
        let row = &mut state.guns.rows[id.index()];
        if unit_gone {
            tracing::debug!(?id, ?station, target = ?row.ordered[s], "ordered target gone");
            row.ordered[s] = None;
        }
        if site_gone {
            row.site[s] = None;
        }
    }
}

/// Whether the target `t` ordered for `station` can still be engaged by one of its mounts
/// ([`drop_gone_targets`]; the ordered engagement range only holds the fire).
fn still_a_target(state: &SimState, id: UnitId, station: GunStation, t: UnitId) -> bool {
    let me = state.bodies[id.index()].position;
    (state.sensors.holds(id, t) || crate::tdc::sight::in_plain_sight(state, id, t))
        && state.guns.rows[id.index()]
            .mounts
            .iter()
            .filter(|m| m.station == station)
            .any(|m| {
                takes(state, m, t)
                    && target_distance(state, me, t) <= crew_reach(state, m)
                    && super::firing::bears(state, id, m, t)
            })
}

/// Whether mount `m` can be ordered onto unit `t`: a live ship, a surfaced boat or, for an
/// anti-aircraft gun, an aircraft.
fn takes(state: &SimState, m: &Mount, t: UnitId) -> bool {
    let u = &state.units[t.index()];
    u.alive
        && match u.kind {
            UnitKind::Aircraft => m.gun.role == GunRole::AntiAircraft,
            UnitKind::Ship => true,
            UnitKind::Submarine => surfaced_boat(state, t),
            UnitKind::Torpedo => false,
        }
}

/// How much an AI gun prefers a target of kind `k`, higher wins, 0 never
/// (`documentation/simulation/guns.md`): an AA gun aircraft 4, submarines and
/// escorts 3, merchants 2, heavy warships 1; a surface gun with AA rounds (`aa_rounds`)
/// submarines and escorts 4, merchants 3, aircraft 2, heavy warships 1; without them the
/// same but never aircraft. Shore units and units of no kind are no gun target
/// (*our reading*: none is listed).
pub(super) fn gun_preference(role: GunRole, aa_rounds: bool, k: AiKind) -> u8 {
    match (role, k) {
        (_, AiKind::Shore | AiKind::None) => 0,
        (GunRole::AntiAircraft, AiKind::Aircraft) => 4,
        (GunRole::AntiAircraft, AiKind::Submarine | AiKind::Escort) => 3,
        (GunRole::AntiAircraft, AiKind::Merchant) => 2,
        (GunRole::AntiAircraft, AiKind::HeavyWarship) => 1,
        (GunRole::Surface, AiKind::Submarine | AiKind::Escort) => 4,
        (GunRole::Surface, AiKind::Merchant) => 3,
        (GunRole::Surface, AiKind::Aircraft) => {
            if aa_rounds {
                2
            } else {
                0
            }
        }
        (GunRole::Surface, AiKind::HeavyWarship) => 1,
    }
}

/// Whether a mount has anti-aircraft rounds left (a slot with a shell link and rounds).
fn has_aa_rounds(m: &Mount) -> bool {
    m.gun
        .ammo
        .iter()
        .zip(&m.ammo)
        .any(|(a, &n)| a.kind == AmmoKind::AntiAircraft && a.shell.is_some() && n > 0)
}

/// [`choose_target`] for an AI unit's mount firing at will (`documentation/simulation/guns.md`):
/// among the hostile contacts its own ship's eyes hold (`SensorState::held_by`, the visual tracks
/// only) within the open-fire distance and the mount's training arc, those it bears on now (within
/// its data training tolerance of its present training) by [`gun_preference`], then the nearest; if
/// it bears on none, the one needing the least training (*our reading*: the shorter way round, as
/// if the arc had no dead zone). Open-fire distances: surface guns `Sim.cfg [AI Cannons] Max fire
/// range` (aircraft too, with AA rounds), AI ships' AA guns `[AI AA guns] Max fire range` for every
/// target; an AI boat's flak only at aircraft within the crew's `AAGuns Selection Range`. A boat is
/// a target surfaced, or dived with a periscope or mast its eyes see above the water
/// ([`mast_boat`]; a raised periscope is shot at).
fn ai_target(state: &SimState, id: UnitId, m: &Mount, me: DVec3, kind: UnitKind) -> Option<UnitId> {
    let row = &state.guns.rows[id.index()];
    let s = m.station.index();
    let ai = &state.guns.ai;
    let aa_rounds = has_aa_rounds(m);
    // The open-fire distances at aircraft and at surface targets (`None`: not at all).
    let (air_reach, surface_reach) = match m.gun.role {
        GunRole::AntiAircraft if kind == UnitKind::Ship => {
            (Some(ai.aa.max_fire_range), Some(ai.aa.max_fire_range))
        }
        GunRole::AntiAircraft => (
            Some(
                state
                    .guns
                    .crew
                    .flak_selection
                    .min(row.engage[s].unwrap_or(f64::INFINITY)),
            ),
            None,
        ),
        GunRole::Surface => (
            aa_rounds.then_some(ai.cannons.max_fire_range),
            Some(ai.cannons.max_fire_range),
        ),
    };
    let body = &state.bodies[id.index()];
    let from = super::firing::mount_origin(body, m);
    let tolerance = m.gun.train_tolerance.to_radians() + 1e-9;
    // Best among the contacts the mount bears on: (target, preference, distance); else
    // the least training: (target, angle).
    let mut bearing_best: Option<(UnitId, u8, f64)> = None;
    let mut training_best: Option<(UnitId, f64)> = None;
    for t in state.sensors.held_by(id) {
        let u = &state.units[t.index()];
        // A ship already going down (`damage::loss_mode`) is no target (*our reading*: the
        // gunners shift to what still fights; the observer, 2026-12-19: destroyers kept
        // shelling sinking ships while a surfaced boat lay among them).
        if t == id
            || !u.alive
            || (u.kind == UnitKind::Ship && state.damage.loss_mode(t).is_some())
            || !crate::asw::hostile_units(state, id, t)
        {
            continue;
        }
        let tb = &state.bodies[t.index()];
        let (target_kind, distance, reach) = match u.kind {
            UnitKind::Aircraft => (AiKind::Aircraft, (tb.position - me).length(), air_reach),
            UnitKind::Submarine if ai_gun_boat(state, t) => (
                AiKind::Submarine,
                horizontal(tb.position - me),
                surface_reach,
            ),
            UnitKind::Ship => (
                AiKind::of(state, t),
                horizontal(tb.position - me),
                surface_reach,
            ),
            _ => continue,
        };
        if reach.is_none_or(|r| distance > r) {
            continue;
        }
        let preference = gun_preference(m.gun.role, aa_rounds, target_kind);
        if preference == 0 {
            continue;
        }
        // The mount's own bearing, and whether its limits (data arc and windows, the
        // shadow of her own structure) let it take the target at all.
        let relative = (crate::air::flight::bearing(from, tb.position) - body.heading)
            .rem_euclid(std::f64::consts::TAU);
        if !super::firing::in_arc(&m.gun, relative.to_degrees())
            || !super::firing::bears(state, id, m, t)
        {
            continue;
        }
        let off = crate::air::flight::angle_to(m.train, relative).abs();
        if off <= tolerance {
            if bearing_best
                .is_none_or(|(_, p, d)| preference > p || (preference == p && distance < d))
            {
                bearing_best = Some((t, preference, distance));
            }
        } else if training_best.is_none_or(|(_, a)| off < a) {
            training_best = Some((t, off));
        }
    }
    bearing_best
        .map(|(t, ..)| t)
        .or(training_best.map(|(t, _)| t))
}

/// [`choose_target`] for an aircraft's guns: the boat or ship it strafes, or the aircraft a
/// fighter chases, else the nearest hostile aircraft held within reach.
fn aircraft_target(
    state: &SimState,
    id: UnitId,
    m: &Mount,
    me: DVec3,
    side: crate::state::Side,
) -> Option<UnitId> {
    let reach = crate::air::STRAFE_RANGE.min(m.gun.max_range);
    let within = |t: UnitId| (state.bodies[t.index()].position - me).length() <= reach;
    // Strafe the boat or ship under attack, or shoot at the aircraft a fighter chases.
    if let Some(t) = state.air.strafing(id) {
        let u = &state.units[t.index()];
        let fit = u.alive
            && match u.kind {
                UnitKind::Submarine => surfaced_boat(state, t),
                UnitKind::Ship | UnitKind::Aircraft => true,
                UnitKind::Torpedo => false,
            };
        if fit && within(t) {
            return Some(t);
        }
    }
    // Otherwise the gunners defend: the nearest hostile aircraft held within reach
    // (*our choice*: bombers' and patrol aircraft's turrets against fighters).
    nearest(
        state,
        me,
        state.sensors.held_by(id).filter(|&t| {
            let u = &state.units[t.index()];
            t != id && u.alive && u.kind == UnitKind::Aircraft && hostile(side, u.side) && within(t)
        }),
    )
}

/// [`choose_target`] for a mount given target `t` by order: `t` if the gun can take it
/// and, for the player's side, it has closed within the officer's engagement range.
fn ordered_target(
    state: &SimState,
    id: UnitId,
    m: &Mount,
    t: UnitId,
    me: DVec3,
    player_side: bool,
) -> Option<UnitId> {
    // The officer's engagement range holds the crew until the target closes.
    let engage = state.guns.rows[id.index()].engage[m.station.index()];
    let held = player_side && engage.is_some_and(|e| target_distance(state, me, t) > e);
    (takes(state, m, t) && !held && super::firing::bears(state, id, m, t)).then_some(t)
}

/// The aircraft the player's flak takes by the officer's priority (*our choice*): the
/// nearest of the preferred kind (fighters: unit type 300, bombers: 301..=303, closing: range
/// shrinking), else the nearest of all.
pub(super) fn pick_aircraft(
    state: &SimState,
    me: DVec3,
    priority: AirPriority,
    ids: impl Iterator<Item = UnitId>,
) -> Option<UnitId> {
    let ids: Vec<UnitId> = ids.collect();
    let preferred = |t: &UnitId| match priority {
        AirPriority::Any => true,
        AirPriority::Fighters | AirPriority::Bombers => {
            let ty = match &state.class_of(*t).params {
                ClassParams::Aircraft(p) => p.unit_type,
                _ => return false,
            };
            if priority == AirPriority::Fighters {
                ty == 300
            } else {
                (301..=303).contains(&ty)
            }
        }
        AirPriority::Closing => {
            let b = &state.bodies[t.index()];
            let v = b.forward() * b.speed + DVec3::Y * b.vertical_speed;
            v.dot(me - b.position) > 0.0
        }
    };
    nearest(state, me, ids.iter().copied().filter(preferred))
        .or_else(|| nearest(state, me, ids.into_iter()))
}

pub(super) fn nearest(
    state: &SimState,
    me: DVec3,
    ids: impl Iterator<Item = UnitId>,
) -> Option<UnitId> {
    ids.map(|t| (t, (state.bodies[t.index()].position - me).length()))
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(t, _)| t)
}
