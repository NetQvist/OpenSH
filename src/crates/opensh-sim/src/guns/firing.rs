//! Firing: the per-tick gun update, ammunition choice, one round's aim and fate, and the
//! mount's pause, reload and damage (part of [`super`]).

use super::*;
use crate::fidelity::Switch;
use crate::tunables::Tunable;

/// Fires the guns and lands the shells (after weapons, before ASW and damage).
pub fn update(state: &mut SimState, events: &mut Vec<SimEvent>) {
    let tick = state.tick;
    let sea = sea_state(state);
    // The rounds in flight fly on before anything new is fired: an AI ship's rounds at ships
    // and boats against their target's hull (`shells::fly_surface`), then the rounds at
    // aircraft (`flak`).
    fly_surface(state);
    flak::fly(state);
    unpark_surface(state);
    // Every player boat (several in multiplayer): holds fire until ordered, and
    // its gun crews tire while their guns fire.
    let mut players = std::mem::take(&mut state.scratch.guns.players);
    let mut firing_player = std::mem::take(&mut state.scratch.guns.firing);
    let mut flak = std::mem::take(&mut state.scratch.guns.flak);
    players.clear();
    players.extend(state.players());
    firing_player.clear();
    firing_player.resize(players.len(), [false; 2]);
    for &p in &players {
        state.guns.set_player(p);
    }
    let seat = |id: UnitId| players.iter().position(|&p| p == id);
    for i in 0..state.guns.rows.len() {
        if state.guns.rows[i].mounts.is_empty() {
            continue;
        }
        let id = UnitId(i as u32);
        // Released for good with a round in flight when it went: freed once that is down.
        if state.units[i].released {
            state.guns.release(id);
            continue;
        }
        // Out of play (`detail`) nothing hostile is in reach: no target.
        if !state.detail.full(id) {
            for m in &mut state.guns.rows[i].mounts {
                m.target = None;
            }
            continue;
        }
        // A dived boat has no men at the guns, however she went under (nothing holds a
        // dive; the crews go below as she goes under, `crew`): the guns must be manned
        // again after surfacing.
        if state.units[i].kind == UnitKind::Submarine
            && !SubmarineParams::surfaced(&state.bodies[i])
        {
            state.guns.rows[i].manned = [false; 2];
        }
        // Nothing below changes the crew or the mounts' stations: the flak mounts' levels
        // are taken once for the unit.
        flak_mount_crews(state, id, &mut flak);
        for mi in 0..state.guns.rows[i].mounts.len() {
            let station = state.guns.rows[i].mounts[mi].station;
            // A boat's flak mount works by its own men (twoteam/crew_spec_two_team.md 3.5).
            let mount_crew = flak.get(mi).copied().flatten();
            if !usable(state, id, station) || mount_crew == Some(0.0) {
                state.guns.rows[i].mounts[mi].target = None;
                continue;
            }
            // The player lays this mount himself: no target of the crew's (`hand`).
            if hand::is_hand(state, i, mi) {
                let crew = crate::crew::efficiency(state, id, station.system()).max(0.0);
                if hand::update(state, id, mi, sea, crew, events)
                    && let Some(k) = seat(id)
                {
                    firing_player[k][station.index()] = true;
                }
                continue;
            }
            let target = if picks_now(state, id) {
                choose_target(state, id, &state.guns.rows[i].mounts[mi])
            } else {
                kept_target(state, state.guns.rows[i].mounts[mi].target)
            };
            let Some(t) = target else {
                state.guns.rows[i].mounts[mi].target = None;
                // No unit to engage: a land site, if ordered or in reach firing at will.
                let site = choose_site(state, id, &state.guns.rows[i].mounts[mi]);
                if site.is_none() {
                    state.guns.rows[i].mounts[mi].site = None;
                }
                if let Some(si) = site
                    && engage_site(state, id, mi, si, sea, events)
                    && let Some(k) = seat(id)
                {
                    firing_player[k][station.index()] = true;
                }
                continue;
            };
            state.guns.rows[i].mounts[mi].site = None;
            let body = state.bodies[i];
            let tb = state.bodies[t.index()];
            // Bearings are the mount's own, from where it stands in the hull.
            let from = mount_origin(&body, &state.guns.rows[i].mounts[mi]);
            let bearing = crate::air::flight::bearing(from, tb.position);
            let relative = (bearing - body.heading).rem_euclid(std::f64::consts::TAU);
            let crew = mount_crew
                .unwrap_or_else(|| crate::crew::efficiency(state, id, station.system()))
                .max(0.0);
            let disabled = mount_health(state, id, mi) <= MOUNT_DISABLED;
            let band = solution_band(state, id, mi, t);
            let m = &mut state.guns.rows[i].mounts[mi];
            if m.in_clip == 0 {
                // Spent while badly damaged: silent until repaired, then a reload.
                if disabled {
                    continue;
                }
                reload_mount(m, false, 0.0);
            }
            // The data's arc, the data's windows and the shadow of her own structure
            // (`limits`, the shadow ours): a bearing closed there is no target, a target
            // none of whose band the bearing's elevations reach is held, and one whose
            // waterline lies below them is laid on at the lowest.
            let deg = relative.to_degrees();
            let solution = match &m.limits {
                None => Some(band.0),
                Some(l) => l.lay_in(deg, band),
            };
            let Some(solution) = solution.filter(|_| in_arc(&m.gun, deg)) else {
                m.target = None;
                continue;
            };
            if m.target != Some(t) {
                // The crew lays on a new target ([`LAY_TIME`]) while the mount trains and
                // elevates onto it at the data's speeds (below).
                m.laid_at = Tick(tick.0 + (LAY_TIME / DT).round() as u64);
                m.target = Some(t);
                let u = unit_random(state.seed, tick, id, Stream::GunLayX.salt() + mi as u64);
                let v = unit_random(state.seed, tick, id, Stream::GunLayY.salt() + mi as u64);
                let range = horizontal(tb.position - body.position);
                m.bias = normal(u, v) * RANGE_ESTIMATE_ERROR * range;
                m.ranged = 0;
            }
            // Train and elevate towards the solution at the data's speeds; the gun fires
            // only within its firing tolerance of it (twoteam/behaviour_spec_two_team.md
            // 6.10 (A); `Fire.trav_tolerance` / `elev_tolerance`).
            // Training across a bearing only the data's windows close, it fires once it
            // stands on an open one.
            let on = lay_mount(m, relative, solution)
                && m.limits
                    .as_ref()
                    .is_none_or(|l| l.open(m.train.to_degrees()));
            if tick.0 < m.laid_at.0 {
                continue;
            }
            m.count_down(DT * crew.max(0.25), tick);
            if !on {
                // The loaders keep the round ready; it is fired once the gun bears.
                m.cooldown = m.cooldown.max(0.0);
                continue;
            }
            // Never a round from a closed bearing (the shadow and the data's limits).
            debug_assert!(
                state.guns.rows[i].mounts[mi]
                    .limits
                    .as_ref()
                    .is_none_or(|l| l.open(state.guns.rows[i].mounts[mi].train.to_degrees())),
                "mount {mi} of unit {i} fires from a closed bearing"
            );
            fire_ready(state, id, mi, t, sea, crew, events);
            if let Some(k) = seat(id) {
                firing_player[k][station.index()] = true;
            }
        }
    }
    for (&p, firing) in players.iter().zip(&firing_player) {
        if let Some(c) = state.crew.get_mut(p) {
            c.set_guns_firing(firing[0], firing[1]);
        }
    }
    state.scratch.guns.players = players;
    state.scratch.guns.firing = firing_player;
    state.scratch.guns.flak = flak;
    land_shells(state, events);
}

/// A target hull's outline for [`first_struck`]: its forward and starboard unit vectors
/// (horizontal), length and beam (m).
#[derive(Debug, Clone, Copy)]
pub(super) struct Outline {
    pub(super) fwd: DVec3,
    pub(super) right: DVec3,
    pub(super) length: f64,
    pub(super) beam: f64,
}

/// Where along the hull (m forward of midships) a round on the line of fire `los` (unit,
/// horizontal), passing `lateral` m from the target's centre across it (`perp`), strikes
/// first: the part of the hull (the `outline`; the tower's span only for a round
/// above a boat's casing) whose outline it crosses, nearest the gun. Broadside this is
/// the point the round passes; bow-on (or stern-on) the near end.
pub(super) fn first_struck(
    outline: &Outline,
    los: DVec3,
    perp: DVec3,
    lateral: f64,
    tower: bool,
) -> f64 {
    let Outline {
        fwd,
        right,
        length: l,
        beam: b,
    } = *outline;
    let (lo, hi) = if tower {
        (-TOWER_HALF, TOWER_HALF)
    } else {
        (-0.5 * l, 0.5 * l)
    };
    let k = fwd.dot(perp);
    let half = 0.5 * b * right.dot(perp).abs() + 0.5;
    let (mut a, mut z) = if k.abs() < 1e-6 {
        (lo, hi)
    } else {
        let (p, q) = ((lateral - half) / k, (lateral + half) / k);
        (p.min(q).max(lo), p.max(q).min(hi))
    };
    if a > z {
        // The aspect test said hit but the outline is just missed: the nearer end.
        let mid = 0.5 * (a + z);
        a = mid.clamp(lo, hi);
        z = a;
    }
    // The round travels along `los`: the first point is the one with the smallest
    // projection on it.
    if fwd.dot(los) > 0.0 { a } else { z }
}

/// Whether a relative bearing (degrees) is inside the mount's traverse arc.
pub(super) fn in_arc(gun: &GunParams, relative: f64) -> bool {
    let (lo, hi) = gun.traverse;
    in_sector(lo, hi, relative)
}

/// Whether a bearing (degrees) lies in the sector from `lo` clockwise to `hi` (degrees,
/// wrapping through north when `lo > hi`; a span of 359 degrees or more is all round).
/// Shared by the boat's mounts (traverse arcs) and the land sites' (traverse arcs and
/// `Fire[]` windows).
pub fn in_sector(lo: f64, hi: f64, relative: f64) -> bool {
    if hi - lo >= 359.0 {
        return true;
    }
    let r = relative.rem_euclid(360.0);
    let lo = lo.rem_euclid(360.0);
    let hi = hi.rem_euclid(360.0);
    if lo <= hi {
        (lo..=hi).contains(&r)
    } else {
        r >= lo || r <= hi
    }
}

/// Whether `id`'s guns choose their targets this tick: an enemy ship's or AI boat's only
/// at its detection rounds (twoteam/ai_escorts_spec_two_team.md 2.1 (A):
/// `sensors::detect::Rounds`), everyone else's (the player's boats and ships, aircraft)
/// every tick.
fn picks_now(state: &SimState, id: UnitId) -> bool {
    let info = &state.units[id.index()];
    let enemy = !info.player
        && !state.guns.rows[id.index()].player
        && matches!(info.kind, UnitKind::Ship | UnitKind::Submarine);
    !enemy || state.sensors.rounds.acts(id, state.tick)
}

/// The target a mount keeps between its unit's rounds: the one it is laid on while that is
/// alive and, a boat, still surfaced or showing a periscope (*our reading*: the round
/// re-picks, the mount does not fire at a boat gone under in between).
fn kept_target(state: &SimState, target: Option<UnitId>) -> Option<UnitId> {
    target.filter(|t| {
        let u = &state.units[t.index()];
        u.alive
            && !(u.kind == UnitKind::Ship && state.damage.loss_mode(*t).is_some())
            && (u.kind != UnitKind::Submarine || ai_gun_boat(state, *t))
    })
}

/// The ammunition slot a mount uses against `t`, if any is left.
pub(super) fn pick_ammo(state: &SimState, id: UnitId, m: &Mount, t: UnitId) -> Option<usize> {
    pick_slot(
        state,
        id,
        m,
        state.units[t.index()].kind == UnitKind::Aircraft,
    )
}

/// The ammunition slot a mount uses against an aircraft (`air`) or a surface target.
pub(super) fn pick_slot(state: &SimState, id: UnitId, m: &Mount, air: bool) -> Option<usize> {
    let chosen = state.guns.rows[id.index()].ammo[m.station.index()];
    let order: [AmmoKind; 3] = if air {
        [
            AmmoKind::AntiAircraft,
            AmmoKind::HighExplosive,
            AmmoKind::ArmourPiercing,
        ]
    } else {
        [
            AmmoKind::HighExplosive,
            AmmoKind::ArmourPiercing,
            AmmoKind::AntiAircraft,
        ]
    };
    // A slot without a shell link fires nothing (the mods' props: directors, range
    // finders, torpedo tubes carry rounds but no shell; [`GunParams::fires`]).
    let slot = |k: AmmoKind| {
        m.gun
            .ammo
            .iter()
            .position(|a| a.kind == k && a.shell.is_some())
            .filter(|&s| m.ammo[s] > 0)
    };
    chosen
        .and_then(slot)
        .or_else(|| order.into_iter().find_map(slot))
}

/// One round being fired by [`fire_round`]: the mount, its target and the values drawn for
/// it, shared by the aircraft and surface-target paths.
struct Round {
    id: UnitId,
    mi: usize,
    t: UnitId,
    kind: AmmoKind,
    gun: Arc<GunParams>,
    /// The round has a shell link (a fused anti-aircraft round bursts near the target).
    has_shell: bool,
    /// The shell's range (m; `Detonation.range`): a round at aircraft bursts there.
    fuse_range: f64,
    origin: DVec3,
    /// The target's body and velocity.
    tb: crate::state::Body,
    tv: DVec3,
    target_kind: UnitKind,
    /// The firing unit is an aircraft.
    from_air: bool,
    /// AI gunnery class (ships' guns), `None` for the player's guns and aircraft.
    ai_class: Option<AiGunClass>,
    sea: f64,
    crew: f64,
    draws: [f64; 8],
    /// The laying error of the volley this round belongs to (training, elevation; uniform
    /// 0..1), held by the layer for every round of it ([`burst_draws`]).
    burst: [f64; 2],
}

impl Round {
    fn rnd(&self, k: usize) -> f64 {
        self.draws[k]
    }
}

/// A round's fate: outcome, end point and time of flight (s).
type Fate = (ShellOutcome, DVec3, f64);

/// Fires one round of mount `mi` at `t`; false if it cannot (no ammunition, out of range).
pub(super) fn fire_round(
    state: &mut SimState,
    id: UnitId,
    mi: usize,
    t: UnitId,
    sea: f64,
    crew: f64,
    events: &mut Vec<SimEvent>,
) -> bool {
    let tick = state.tick;
    let i = id.index();
    let m = &state.guns.rows[i].mounts[mi];
    if m.in_clip == 0 {
        return false;
    }
    let Some(slot) = pick_ammo(state, id, m, t) else {
        return false;
    };
    // A round of another kind than the one in the breech (the ordered kind ran out, or
    // the first round after an order): one reload cycle first.
    let kind = m.gun.ammo[slot].kind;
    if m.loaded_kind.is_some_and(|k| k != kind) {
        state.guns.rows[i].mounts[mi].change_ammo(kind);
        return false;
    }
    let m = &state.guns.rows[i].mounts[mi];
    let gun = m.gun.clone();
    let shell = gun.ammo[slot].shell.as_ref();
    let damage = shell.map_or(AmmoDamage::SMALL, |s| s.damage);
    let has_shell = shell.is_some();
    let fuse_range = shell.map_or(NO_FUSE, |s| s.fuse_range);
    let body = state.bodies[i];
    let tb = state.bodies[t.index()];
    let origin = if state.units[i].kind == UnitKind::Aircraft {
        body.position
    } else {
        mount_origin(&body, m)
    };
    let (draws, ai_draws) = round_draws(state.seed, tick, id, u64::from(m.fired) * 16 + mi as u64);
    let burst = burst_draws(state.seed, id, mi, m.volleys);
    // AI guns (ships; not the player's, not aircraft) lay by the data's AI gunnery.
    let row_player = state.guns.rows[i].player || state.units[i].player;
    let ai_class = (!row_player && state.units[i].kind == UnitKind::Ship)
        .then(|| *state.guns.ai.class(gun.role));
    let ai_skill = crate::asw::crew_skill(state, id);
    let badly_damaged = mount_health(state, id, mi) <= MOUNT_DISABLED;
    let target_kind = state.units[t.index()].kind;
    let tv = if target_kind == UnitKind::Aircraft {
        tb.forward() * tb.speed + DVec3::Y * tb.vertical_speed
    } else {
        tb.forward() * tb.speed
    };
    let round = Round {
        id,
        mi,
        t,
        kind,
        gun,
        has_shell,
        fuse_range,
        origin,
        tb,
        tv,
        target_kind,
        from_air: state.units[i].kind == UnitKind::Aircraft,
        ai_class,
        sea,
        crew,
        draws,
        burst,
    };
    let flown = match (target_kind, ai_class) {
        (UnitKind::Aircraft, _) => Some(air_round(state, &round)),
        (_, Some(c)) => Some(ai_surface_round(state, &round, c)),
        _ => None,
    };
    let (fate, flight) = match flown {
        Some(Some((fate, flight))) => (Some(fate), Some(flight)),
        Some(None) => (None, None),
        None => (surface_round(state, &round), None),
    };
    let Some((outcome, end, time)) = fate else {
        return false;
    };
    let effect = damage.min_effect + (damage.max_effect - damage.min_effect) * round.rnd(7);
    let m = &mut state.guns.rows[i].mounts[mi];
    m.ammo[slot] -= 1;
    m.note_round(tick);
    m.loaded_kind = Some(kind);
    // AI crews wait a random moment before each volley, up to the data's `Max fire wait`
    // scaled by their rating ([`ai_pause`]); the player's crews and aircraft fire when ready.
    let pause = ai_class.map_or(0.0, |c| ai_pause(c.max_fire_wait, ai_skill, ai_draws[1]));
    let ready = m.cooldown;
    after_round(m, pause, badly_damaged);
    // An aircraft's rail lets the rest of its salvo go with this round.
    if round.from_air && m.in_clip > 0 && fires_as_salvo(&m.gun) {
        m.cooldown = ready;
    }
    let impact = Tick(tick.0 + (time / DT).round().max(1.0) as u64);
    events.push(SimEvent {
        tick,
        kind: SimEventKind::GunFired {
            unit: id,
            mount: mi as u8,
            position: origin,
            target: Some(t),
            time,
        },
    });
    state.guns.shells.push(Shell {
        shooter: id,
        mount: mi as u8,
        target: Some(t),
        ammo: kind,
        origin,
        end,
        fired: tick,
        impact,
        outcome,
        damage,
        effect,
        flight,
    });
    true
}

/// Most rounds a mount fires in one step (*ours*: a fast gun's rounds due within it; a salvo goes
/// whole, [`salvo_size`]).
const ROUNDS_PER_STEP: u32 = 8;

/// Fires the rounds mount `mi` has ready at `t` in this step: each as its time comes, at
/// most [`ROUNDS_PER_STEP`], a salvo all together ([`salvo_size`]). Returns the rounds fired.
pub(super) fn fire_ready(
    state: &mut SimState,
    id: UnitId,
    mi: usize,
    t: UnitId,
    sea: f64,
    crew: f64,
    events: &mut Vec<SimEvent>,
) -> u32 {
    let most = salvo_size(state, id, mi).max(ROUNDS_PER_STEP);
    let mut shots = 0;
    while state.guns.rows[id.index()].mounts[mi].cooldown <= 0.0 && shots < most {
        if !fire_round(state, id, mi, t, sea, crew, events) {
            break;
        }
        shots += 1;
    }
    shots
}

/// Whether a gun fires its whole load as one salvo (a rocket rail): a surface gun (`type` 0)
/// whose clip holds every round it carries, more than one, each on a launcher of its own
/// (the clip no larger than its `Fire.Muzzles`). Known by the data, not by name (*data*:
/// OAE's and GWX's 3-inch rails, 4 muzzles, `clip_size` 4, 4 rounds; their 5-inch rails 3 of
/// each; the aircraft's machine guns carry more rounds than muzzles).
pub(super) fn fires_as_salvo(gun: &GunParams) -> bool {
    let carried: u32 = gun.ammo.iter().map(|a| a.amount).sum();
    gun.role == GunRole::Surface && gun.clip >= 2 && gun.clip <= gun.barrels && carried <= gun.clip
}

/// The rounds mount `mi` fires together: an aircraft's rail ([`fires_as_salvo`]) its
/// loaded clip, all at once, one salvo a sortie (the rail carries no more); 0 for any other
/// mount, whose rounds go one by one at the gun's round time.
fn salvo_size(state: &SimState, id: UnitId, mi: usize) -> u32 {
    let m = &state.guns.rows[id.index()].mounts[mi];
    if state.units[id.index()].kind == UnitKind::Aircraft && fires_as_salvo(&m.gun) {
        m.in_clip
    } else {
        0
    }
}

/// A round's random draws from the seed (`salt`: the mount's rounds fired and its index):
/// eight for its flight, two for the AI gunnery (the second its pause).
pub(super) fn round_draws(seed: u64, tick: Tick, id: UnitId, salt: u64) -> ([f64; 8], [f64; 2]) {
    let draws: [f64; 8] = std::array::from_fn(|k| {
        unit_random(seed, tick, id, Stream::GunShot.salt() + salt * 8 + k as u64)
    });
    let ai_draws: [f64; 2] = std::array::from_fn(|k| {
        unit_random(seed, tick, id, Stream::GunAi.salt() + salt * 4 + k as u64)
    });
    (draws, ai_draws)
}

/// The laying error of volley `volley` of mount `mi` of `id` (two uniforms 0..1: training,
/// elevation). Drawn from the volley's number, not the time, so every round of it gets the
/// same: the layer holds his error through the burst and corrects it only for the next.
pub(super) fn burst_draws(seed: u64, id: UnitId, mi: usize, volley: u32) -> [f64; 2] {
    let key = (u64::from(volley) << 8 | mi as u64) << 1;
    std::array::from_fn(|k| {
        unit_random(
            seed,
            Tick(key),
            id,
            Stream::GunAi.salt() + BURST_SALT + k as u64,
        )
    })
}

/// Sets the volley draws ([`burst_draws`]) apart from the per-round ones of the same stream,
/// which add at most a few thousand to its salt.
const BURST_SALT: u64 = 0xB0_0000;

/// A round at an aircraft, flown as a real shell (`flak`; twoteam/behaviour_spec_two_team.md
/// 11.4 (A)): laid on the aircraft's position after the time of flight, raised by the
/// round's drop, with the crew's angular error and lead error (the old hit chance's σ:
/// [`ballistics::AIR_ANGULAR_SIGMA`], the sea's share, [`ballistics::AIR_LEAD_ERROR`] of the
/// crossing travel, ÷ the crew factor) drawn across the line of fire; a time-fused round
/// (AA) set to burst at that time of flight ([`FUSE_ERROR`]). An AI ship's gun instead
/// (twoteam/ai_escorts_spec_two_team.md 5.1, 5.2 (A)) lays with an error up to ± `Max error
/// angle` × (1 − skill) in training and in elevation (uniform, held for the whole volley,
/// [`burst_draws`]), the sea's share drawn for each round on top, and
/// sets the fuse to the predicted distance, at least [`AI_FUSE_MIN`], spread evenly by up to
/// ± [`AI_FUSE_SPREAD`] × (1 − skill). Its planned fate (where it bursts or falls if it meets
/// nothing) and its flight. `None`: out of range.
fn air_round(state: &SimState, r: &Round) -> Option<(Fate, Flight)> {
    let (gun, tb, tv, rnd) = (&r.gun, &r.tb, r.tv, |k| r.rnd(k));
    let d = tb.position - r.origin;
    let dist = d.length();
    if r.ai_class.is_none() && dist > gun.max_range.max(gun.table.max_range()) {
        return None;
    }
    let mut time = gun.table.time_to(dist);
    let mut future = tb.position + tv * time;
    for _ in 0..2 {
        time = gun.table.time_to((future - r.origin).length());
        future = tb.position + tv * time;
    }
    let to = future - r.origin;
    let range = to.length().max(1.0);
    let los = to / range;
    let crossing = (tv - los * tv.dot(los)).length();
    let crew = r.crew.clamp(0.5, 2.0);
    let sigma = (ballistics::AIR_ANGULAR_SIGMA
        + ballistics::SEA_ANGULAR_SIGMA * r.sea.max(0.0)
        + ballistics::AIR_LEAD_ERROR * crossing * time / range)
        / crew;
    let aim = (to + DVec3::Y * 0.5 * ballistics::G * time * time).normalize_or(los);
    let side = aim.cross(DVec3::Y).normalize_or(DVec3::X);
    let up = side.cross(aim);
    let ai_skill = r
        .ai_class
        .map(|c| (c, skill_error_factor(crate::asw::crew_skill(state, r.id))));
    let (across, over) = match ai_skill {
        Some((c, share)) => {
            // The layer's error is the volley's; the sea moves each round on its own.
            let max = (c.max_error_deg * share).to_radians().tan();
            let sea = ballistics::SEA_ANGULAR_SIGMA * r.sea.max(0.0);
            let [train, elevate] = r.burst;
            (
                (2.0 * train - 1.0) * max + normal(rnd(2), rnd(6)) * sea,
                (2.0 * elevate - 1.0) * max + normal(rnd(4), rnd(6)) * sea,
            )
        }
        None => (
            normal(rnd(1), rnd(2)) * sigma,
            normal(rnd(3), rnd(4)) * sigma,
        ),
    };
    let dir = (aim + side * across + up * over).normalize_or(aim);
    let fused = matches!(r.kind, AmmoKind::AntiAircraft) && r.has_shell;
    let fuse = match ai_skill {
        _ if !fused => NO_FUSE,
        Some((_, share)) => {
            let set =
                range.max(AI_FUSE_MIN) * (1.0 + AI_FUSE_SPREAD * share * (2.0 * rnd(5) - 1.0));
            gun.table.time_to(set).max(DT)
        }
        None => (time * (1.0 + FUSE_ERROR * normal(rnd(5), rnd(6)))).max(DT),
    };
    let shooter = state.bodies[r.id.index()];
    let carried = if r.from_air {
        shooter.forward() * shooter.speed + DVec3::Y * shooter.vertical_speed
    } else {
        DVec3::ZERO
    };
    let flight = flak::launch(gun, r.origin, dir, carried, rnd(0), (fuse, r.fuse_range));
    let (_, end, ticks) = flak::plan(r.origin, flight);
    Some(((ShellOutcome::Flak, end, ticks as f64 * DT), flight))
}

/// Where mount `m` of a unit at `body` fires from: a ship's mount at its pivot in the hull
/// ([`limits::MountLimits::offset`]), every other at the unit's origin raised by
/// [`MUZZLE_HEIGHT`] (ships' mounts without a model, boats: no mount positions).
pub(super) fn mount_origin(body: &crate::state::Body, m: &Mount) -> DVec3 {
    match &m.limits {
        Some(l) => body.position + l.world_offset(body.heading),
        None => body.position + DVec3::Y * MUZZLE_HEIGHT,
    }
}

/// The elevations (rad) mount `mi` of `id` fires at `t` between ([`solution_from`]).
fn solution_band(state: &SimState, id: UnitId, mi: usize, t: UnitId) -> (f64, f64) {
    let m = &state.guns.rows[id.index()].mounts[mi];
    let origin = mount_origin(&state.bodies[id.index()], m);
    solution_from(state, &m.gun, origin, t)
}

/// The elevations (rad) a gun at `origin` must fire between to strike `t`: against an
/// aircraft the angle to its position after the time of flight, raised by the round's drop
/// (both ends); against a ship or boat from the elevation that brings the round down to
/// her waterline from the gun's height ([`ballistics::RangeTable::surface_elevation`]) to
/// the one that brings it to her top ([`target_top`]: the parts a round can strike).
pub(super) fn solution_from(
    state: &SimState,
    gun: &GunParams,
    origin: DVec3,
    t: UnitId,
) -> (f64, f64) {
    let tb = &state.bodies[t.index()];
    if state.units[t.index()].kind == UnitKind::Aircraft {
        let tv = tb.forward() * tb.speed + DVec3::Y * tb.vertical_speed;
        let time = gun.table.time_to((tb.position - origin).length());
        let to = tb.position + tv * time - origin;
        let rise = to.y + 0.5 * ballistics::G * time * time;
        let e = rise.atan2(horizontal(to).max(1e-6));
        return (e, e);
    }
    let low = gun.table.surface_elevation(origin, tb.position);
    let high = target_top(state, t).map_or(low, |top| {
        let at = DVec3::new(tb.position.x, top, tb.position.z);
        gun.table.surface_elevation(origin, at).max(low)
    });
    (low, high)
}

/// Whether mount `m` of `id` can bear on `t` now: its pivot's bearing inside the limits of
/// the mount ([`limits::MountLimits`]: the data's arc and windows, the shadow of her own
/// structure) and an elevation there that strikes her ([`solution_from`],
/// [`limits::MountLimits::lay_in`]). Mounts without limits bear on anything (their
/// arc is tested where it always was).
pub(super) fn bears(state: &SimState, id: UnitId, m: &Mount, t: UnitId) -> bool {
    let Some(l) = &m.limits else { return true };
    let body = &state.bodies[id.index()];
    let tb = &state.bodies[t.index()];
    let from = mount_origin(body, m);
    let deg = (crate::air::flight::bearing(from, tb.position) - body.heading)
        .rem_euclid(std::f64::consts::TAU)
        .to_degrees();
    if !in_arc(&m.gun, deg) {
        return false;
    }
    l.lay_in(deg, solution_from(state, &m.gun, from, t))
        .is_some()
}

/// Trains and elevates a crew-laid mount one tick towards the solution (`relative`
/// bearing from the bow, `elevation`, rad) at the data's training and elevating speeds,
/// within its arc and elevation limits; true when it lies within the data's firing
/// tolerance of it (training and elevation).
pub(super) fn lay_mount(m: &mut Mount, relative: f64, elevation: f64) -> bool {
    let gun = m.gun.clone();
    let train_step = gun.traverse_speed.max(0.1).to_radians() * DT;
    m.train = limits::train_step(
        m.limits.as_deref(),
        gun.traverse,
        m.train,
        relative,
        train_step,
    );
    let (lo, hi) = (gun.elevation.0.to_radians(), gun.elevation.1.to_radians());
    let wanted = elevation.clamp(lo, hi.max(lo));
    let elevation_step = gun.elevation_speed.max(0.1).to_radians() * DT;
    m.elevation += (wanted - m.elevation).clamp(-elevation_step, elevation_step);
    let off_train = crate::air::flight::angle_to(m.train, relative).abs();
    let off_elevation = (elevation - m.elevation).abs();
    off_train <= gun.train_tolerance.to_radians() + 1e-9
        && off_elevation <= gun.elevation_tolerance.to_radians() + 1e-9
}

/// A round of an AI ship's gun at a ship or boat, flown as a real shell (`shells::fly_surface`;
/// the hit is wherever it meets her hull, `shells::target_parts`). The gun lays for each
/// volley on a random point of the target's box ([`ai_aim_point`]; a dived boat showing only
/// her masts on her highest point, the tip of her highest mast), led by her motion over the
/// time of flight, at the elevation that brings the shell there ([`ballistics::lay_elevation`];
/// beyond the gun's reach the elevation of its longest range, so the round falls short;
/// within the elevations the mount's limits allow at its bearing). The
/// round leaves off that line by the volley's laying error ([`ai_laying_error`]: evenly within
/// ± `Max error angle` × (1 − skill) in training and in elevation, held for the volley,
/// [`burst_draws`]) at the gun's muzzle speed ± [`MUZZLE_SPEED_SPREAD`] ([`flak::launch`]).
/// With the extra `ai_gunnery_warmup` ([`ai_error_scale`]) the errors are wider while the gun finds
/// the range, with a vertical error and the sea's share on top. Its planned fate (where it
/// falls if it strikes nothing) and its flight; `None`: nothing to lay on, or no range table.
fn ai_surface_round(state: &mut SimState, r: &Round, c: AiGunClass) -> Option<(Fate, Flight)> {
    let (gun, tb, tv, rnd) = (&r.gun, &r.tb, r.tv, |k| r.rnd(k));
    let (along, height) = ai_aim(state, r)?;
    let aim = DVec3::new(tb.position.x, 0.0, tb.position.z) + tb.forward() * along;
    // Led by the target's motion over the time of flight.
    let reach = gun.table.max_range();
    let flight_time = |d: f64| {
        gun.table
            .at(d.min(reach))
            .map_or(d / gun.table.muzzle_speed.max(1.0), |p| p.time)
    };
    let mut future = aim;
    for _ in 0..3 {
        future = aim + tv * flight_time(horizontal(future - r.origin));
    }
    let range = horizontal(future - r.origin).max(1.0);
    let traj = gun
        .table
        .at(range)
        .or_else(|| gun.table.points.last().copied())?;
    let elevation = if range <= reach {
        let rise = height - r.origin.y;
        ballistics::lay_elevation(
            gun.table.muzzle_speed,
            gun.table.drag,
            range,
            rise,
            traj.elevation,
        )
    } else {
        traj.elevation
    };
    // No lower than the mount may depress at its bearing (its limits: a point under the
    // lowest elevation allowed is laid on from that one, over it).
    let m = &state.guns.rows[r.id.index()].mounts[r.mi];
    let elevation = m
        .limits
        .as_ref()
        .and_then(|l| l.elevations(m.train.to_degrees()))
        .map_or(elevation, |(lo, hi)| elevation.max(lo).min(hi.max(lo)));
    let skill = crate::asw::crew_skill(state, r.id);
    let warm = ai_error_scale(state, r.id, r.mi, gun.role);
    let (mut train, mut elevate) = ai_laying_error(c.max_error_deg, skill, warm, r.burst);
    if state.fidelity.on(Switch::AiGunneryWarmup) {
        // The extra: the layer's vertical error for his rating and the sea's share, drawn
        // for each round.
        let vertical = state.tunables.get(Tunable::AiElevationError) * skill_error_factor(skill)
            / skill_error_factor(DEFAULT_SKILL);
        let sea = ballistics::SEA_ANGULAR_SIGMA * r.sea.max(0.0);
        train += normal(rnd(2), rnd(3)) * sea;
        elevate += normal(rnd(4), rnd(5)) * vertical * warm + normal(rnd(6), rnd(1)) * sea;
    }
    let los = {
        let d = future - r.origin;
        DVec3::new(d.x, 0.0, d.z).normalize_or(DVec3::NEG_Z)
    };
    let (s, co) = train.sin_cos();
    let across = DVec3::new(los.x * co - los.z * s, 0.0, los.x * s + los.z * co);
    let e = elevation + elevate;
    let dir = across * e.cos() + DVec3::Y * e.sin();
    let flight = flak::launch(gun, r.origin, dir, DVec3::ZERO, rnd(0), (NO_FUSE, NO_FUSE));
    let (end, ticks) = surface_plan(flight);
    Some(((ShellOutcome::Water, end, ticks as f64 * DT), flight))
}

/// [`ai_surface_round`]: where on the target the gun lays for this volley, along her (m
/// forward of her reference point) and in height above the sea: a dived boat showing only her
/// masts at the tip of her highest one; any other on a random point of the box round her hull
/// parts ([`ai_aim_point`], a new one each volley). `None`: nothing of her to lay on.
fn ai_aim(state: &mut SimState, r: &Round) -> Option<(f64, f64)> {
    if r.target_kind == UnitKind::Submarine && mast_boat(state, r.t) {
        return crate::sensors::periscope::exposure(state, r.t).map(|(_, _, tip)| (0.0, tip));
    }
    let mut parts = std::mem::take(&mut state.scratch.guns.parts);
    target_parts(state, r.t, &mut parts);
    let bound = parts
        .iter()
        .filter(|p| p.part == Part::Hull)
        .map(|p| (p.centre - p.half, p.centre + p.half))
        .reduce(|(lo, hi), (a, b)| (lo.min(a), hi.max(b)));
    state.scratch.guns.parts = parts;
    let (lo, hi) = bound?;
    let volley = state.guns.rows[r.id.index()].mounts[r.mi].volleys;
    let v = |k: u64| {
        unit_random(
            state.seed,
            Tick(u64::from(volley)),
            r.id,
            Stream::BoatAimPoint.salt() + r.mi as u64 * 4 + k,
        )
    };
    Some(ai_aim_point(
        0.5 * (lo.x + hi.x),
        hi.x - lo.x,
        lo.y,
        hi.y,
        v(0),
        v(1),
    ))
}

/// The factor on the laying errors of mount `mi` of `id` (an AI gun of `role`,
/// [`ai_laying_error`]): 1, or with the extra `ai_gunnery_warmup` on a surface gun's
/// [`ranging_factor`] after its volleys at its target (the tunables `guns.ai_ranging_start`,
/// `guns.ai_ranging_volleys`; light flak walks its tracer on and has none, *our choice*).
pub(super) fn ai_error_scale(state: &SimState, id: UnitId, mi: usize, role: GunRole) -> f64 {
    if !state.fidelity.on(Switch::AiGunneryWarmup) || role != GunRole::Surface {
        return 1.0;
    }
    ranging_factor(
        state.guns.rows[id.index()].mounts[mi].ranged,
        state.tunables.get(Tunable::AiRangingStart),
        state.tunables.get(Tunable::AiRangingVolleys),
    )
}

/// Where the player's round (or an aircraft's) at a surface target is laid: the trajectory
/// point, the line of fire and its perpendicular, the target's future position, and the
/// round's error across the line of fire (`lateral`) and its height (`z`) at the target (the
/// error along it is in the height).
struct Laid {
    traj: ballistics::TrajectoryPoint,
    los: DVec3,
    perp: DVec3,
    future: DVec3,
    lateral: f64,
    z: f64,
    /// Target length, beam and tower height.
    l: f64,
    b: f64,
    tower_height: f64,
}

/// A round of the player's guns or an aircraft's at a ship or a surfaced boat: laid with the
/// gunnery's errors ([`lay_round`]), then a hull hit or a fall in the water ([`strike`]).
/// `None`: out of range.
fn surface_round(state: &mut SimState, r: &Round) -> Option<Fate> {
    let laid = lay_round(state, r)?;
    Some(strike(state, r, &laid))
}

/// Lays a round at a surface target: range table, dispersion, the range bias or the range
/// set by hand, and the aim height.
fn lay_round(state: &mut SimState, r: &Round) -> Option<Laid> {
    let (t, i) = (r.t, r.id.index());
    let (gun, tb, tv, origin, rnd) = (&r.gun, &r.tb, r.tv, r.origin, |k| r.rnd(k));
    let (sea, crew) = (r.sea, r.crew);
    let target_range = horizontal(tb.position - origin);
    let traj = gun.table.at(target_range)?;
    let range = traj.range;
    let time = traj.time;
    let future = tb.position + tv * time;
    let los = {
        let d = future - origin;
        DVec3::new(d.x, 0.0, d.z).normalize_or_zero()
    };
    let perp = DVec3::new(-los.z, 0.0, los.x);
    let crossing = tv.dot(perp);
    let mut sigma = dispersion(range, sea, crossing, time, crew);
    if r.from_air {
        // Fixed guns aimed by the aircraft's flight path, or hand-held guns in a
        // moving aircraft.
        sigma.lateral *= AIRCRAFT_GUN_SPREAD;
        sigma.along *= AIRCRAFT_GUN_SPREAD;
    }
    let lateral = normal(rnd(2), rnd(3)) * sigma.lateral;
    let (l, b) = state.class_of(t).length_beam();
    let tower_height = match &state.class_of(t).params {
        ClassParams::Submarine(p) => p.tower_height(),
        _ => crate::physics::params::TOWER_HEIGHT,
    };
    // A range set by hand: the round falls where it is laid, whatever the target's range.
    let by_hand =
        state.guns.rows[i].laid[GunStation::of(gun.role).index()].map_or(0.0, |l| l - target_range);
    let m = &mut state.guns.rows[i].mounts[r.mi];
    let along = if by_hand != 0.0 {
        by_hand + normal(rnd(0), rnd(1)) * sigma.along
    } else {
        m.bias + normal(rnd(0), rnd(1)) * sigma.along
    };
    m.bias *= 0.5;
    let z = lay_height(state, r, along, &traj);
    Some(Laid {
        traj,
        los,
        perp,
        future,
        lateral,
        z,
        l,
        b,
        tower_height,
    })
}

/// [`lay_round`], the height (`z`) a round reaches at the target: the aim height (the
/// officer's on a ship for the player's deck gun), plus the fall over the error `along` the
/// line of fire.
fn lay_height(state: &SimState, r: &Round, along: f64, traj: &ballistics::TrajectoryPoint) -> f64 {
    let (t, i) = (r.t, r.id.index());
    // The player's deck gun on a ship lays at the officer's aim point.
    let base = if !r.from_air && r.target_kind == UnitKind::Ship {
        let height = state
            .damage
            .hull(t)
            .map_or(5.0 / SHIP_TARGET_HEIGHT, |h| h.height);
        aim_height(state.guns.rows[i].aim[GunStation::Deck.index()], height)
    } else {
        AIM_HEIGHT
    };
    base + along * traj.descent.tan()
}

/// Where a laid round lands: on the hull when it falls within the target's outline and
/// height (the first point struck, [`first_struck`]), else in the water short or over.
fn strike(state: &SimState, r: &Round, laid: &Laid) -> Fate {
    let (t, tb, origin, kind, target_kind) = (r.t, &r.tb, r.origin, r.kind, r.target_kind);
    let Laid {
        traj,
        los,
        perp,
        future,
        lateral,
        z,
        l,
        b,
        tower_height,
        ..
    } = *laid;
    let time = traj.time;
    let fwd = tb.forward();
    let hull = state.damage.hull(t);
    let aspect = (crate::air::flight::bearing(origin, future) - tb.heading)
        .sin()
        .abs();
    // A dived boat: only her raised masts stand out of the water; a round that passes them
    // falls in the water.
    if target_kind == UnitKind::Submarine && mast_boat(state, t) {
        let masts = crate::sensors::periscope::masts(state, t).unwrap_or([None; 2]);
        let hit = masts.iter().enumerate().find_map(|(k, m)| {
            let m = (*m)?;
            let half = 0.5 * (m.along * aspect + m.across * (1.0 - aspect));
            (lateral.abs() <= half && (0.0..=m.tip).contains(&z)).then_some(k)
        });
        if let Some(k) = hit {
            let point = future + perp * lateral + DVec3::Y * z;
            return (ShellOutcome::Mast { scope: k as u8 }, point, time);
        }
        return water_fate(r, laid);
    }
    let half_width = 0.5 * (l * aspect + b * (1.0 - aspect));
    let top = match target_kind {
        UnitKind::Submarine => {
            // An awash boat shows that much less ([`tower_boat`]).
            let sunk = tb.depth().max(0.0);
            if lateral.abs() <= tower_half_span(fwd.dot(perp)).min(half_width) {
                // The tower's top, from the boat's model (`SubmarineParams::tower_height`).
                tower_height - sunk
            } else {
                BOAT_DECK - sunk
            }
        }
        _ => hull.map_or(5.0, |h| SHIP_TARGET_HEIGHT * h.height),
    };
    let point = future + perp * lateral + DVec3::Y * z;
    // Rounds from an aircraft come down steeply: one short of the hull is in the water.
    // Fused rounds (HE, AA) burst on the water short of the hull (*guess*); only solid
    // shot (AP, star) runs on to strike it under water.
    let lowest = if r.from_air { 0.0 } else { lowest_strike(kind) };
    if lateral.abs() <= half_width && z >= lowest && z <= top {
        let right = DVec3::new(tb.heading.cos(), 0.0, tb.heading.sin());
        let tower = target_kind == UnitKind::Submarine && z > BOAT_DECK;
        let outline = Outline {
            fwd,
            right,
            length: l,
            beam: b,
        };
        let along_hull = first_struck(&outline, los, perp, lateral, tower);
        let across = (point - future).dot(right).clamp(-0.5 * b, 0.5 * b);
        let local = DVec3::new(along_hull, z, across);
        let point = future + fwd * along_hull + right * across + DVec3::Y * z;
        (ShellOutcome::Hull { local }, point, time)
    } else {
        water_fate(r, laid)
    }
}

/// A round short or over: where it meets the water. A round at height `z` over the target's
/// plane comes down at its descent angle: over the target by z / tan(descent) when it passes
/// high (never past the gun's longest range), short of it when it is already below the water
/// there.
fn water_fate(r: &Round, laid: &Laid) -> Fate {
    let Laid {
        traj,
        los,
        perp,
        future,
        lateral,
        z,
        ..
    } = *laid;
    let (range, time) = (traj.range, traj.time);
    let over = miss_over(z, traj.descent, r.gun.table.max_range(), range);
    let water = future + perp * lateral + los * over;
    (ShellOutcome::Water, DVec3::new(water.x, 0.0, water.z), time)
}

/// How far beyond the target (m, negative: short of it) a round passing `z` m above its
/// waterline (below it: negative) comes down, falling at `descent` (rad) at `range` m from a
/// gun that throws at most `reach` m: never behind the muzzle, never past its reach.
fn miss_over(z: f64, descent: f64, reach: f64, range: f64) -> f64 {
    let farthest = (reach - range).max(0.0);
    (z / descent.tan().max(1e-3)).clamp(-range, farthest)
}

/// A hull hit on a ship may strike one of its gun mounts ([`MOUNT_HIT_CHANCE`], the mount
/// drawn at random), which loses `charge / MOUNT_HIT_POINTS` of its health.
pub(super) fn hit_mount(state: &mut SimState, shooter: UnitId, t: UnitId, charge: f64, salt: u64) {
    if state.units[t.index()].kind != UnitKind::Ship {
        return;
    }
    // A deck gun ordered to aim for the weapons strikes mounts more often.
    let factor = match state.guns.rows.get(shooter.index()) {
        Some(r) if r.aim[GunStation::Deck.index()] == AimPoint::Weapons => WEAPONS_AIM_MOUNT_FACTOR,
        _ => 1.0,
    };
    let n = state.guns.mounts(t).len();
    if n == 0 {
        return;
    }
    let tick = state.tick;
    let seed = state.seed;
    if unit_random(seed, tick, t, Stream::MountHit.salt() + salt)
        >= (MOUNT_HIT_CHANCE * factor).min(1.0)
    {
        return;
    }
    let k = ((unit_random(seed, tick, t, Stream::MountHitPick.salt() + salt) * n as f64) as usize)
        .min(n - 1);
    if let Some(row) = state.guns.rows.get_mut(t.index()) {
        let m = &mut row.mounts[k];
        m.health = (m.health - charge / MOUNT_HIT_POINTS).max(0.0);
    }
}

/// The mount's schedule after a round: the next round of the volley after the gun's round
/// time; after a volley of [`VOLLEY_MAX`] rounds (a long magazine) the round time plus the
/// crew's `pause`; with the ready-use load spent the reload plus the `pause`
/// ([`reload_mount`]; a `disabled` mount stays silent).
pub(super) fn after_round(m: &mut Mount, pause: f64, disabled: bool) {
    m.in_clip = m.in_clip.saturating_sub(1);
    m.volley_left = m.volley_left.saturating_sub(1);
    if m.in_clip == 0 || m.volley_left == 0 {
        m.volleys = m.volleys.wrapping_add(1);
        m.ranged = m.ranged.saturating_add(1);
    }
    if m.in_clip == 0 {
        reload_mount(m, disabled, pause);
    } else if m.volley_left == 0 {
        m.volley_left = m.in_clip.min(VOLLEY_MAX);
        m.cooldown += m.gun.round_interval + pause;
    } else {
        m.cooldown += m.gun.round_interval;
    }
}

/// Starts the reload of a mount whose ready-use load is spent: the gun's own reload time
/// (a one-round clip: its round time) plus the crew's `pause`. A badly damaged mount
/// (`disabled`) stays empty and silent.
pub(super) fn reload_mount(m: &mut Mount, disabled: bool, pause: f64) {
    if disabled {
        m.in_clip = 0;
        m.volley_left = 0;
        return;
    }
    let own = if m.gun.clip <= 1 {
        m.gun.reload.max(m.gun.round_interval)
    } else {
        m.gun.round_interval + m.gun.reload
    };
    m.in_clip = m.gun.clip.max(1);
    m.volley_left = m.in_clip.min(VOLLEY_MAX);
    m.cooldown = m.cooldown.max(0.0) + own + pause;
    m.clock.reloading = true;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_volleys_rounds_share_their_laying_error_and_the_next_volley_draws_afresh() {
        let id = UnitId(3);
        let a = burst_draws(11, id, 0, 7);
        // The same volley gives the same draws whenever its rounds go.
        assert_eq!(a, burst_draws(11, id, 0, 7));
        assert!(a.iter().all(|u| (0.0..1.0).contains(u)));
        // Another volley, mount, unit or seed draws anew.
        assert_ne!(a, burst_draws(11, id, 0, 8));
        assert_ne!(a, burst_draws(11, id, 1, 7));
        assert_ne!(a, burst_draws(11, UnitId(4), 0, 7));
        assert_ne!(a, burst_draws(12, id, 0, 7));
        // Spread evenly over many volleys.
        let n = 4000;
        let mean = (0..n).map(|v| burst_draws(11, id, 0, v)[0]).sum::<f64>() / f64::from(n);
        assert!((mean - 0.5).abs() < 0.02, "{mean}");
    }

    /// A 4-round rocket rail as the data gives it: a surface gun, four muzzles, a clip of
    /// four and four rounds, 1 s a round, 29 s to reload.
    fn rail() -> GunParams {
        let mut g = GunParams::stand_in_ship_gun();
        g.clip = 4;
        g.barrels = 4;
        g.round_interval = 1.0;
        g.reload = 29.0;
        g.ammo[0].amount = 4;
        g
    }

    /// A unit of `kind` at 100 m flying (or steaming) north at 80 m/s with `gun`, and a
    /// hostile ship 800 m ahead. Returns (state, shooter, ship).
    fn rail_scene(kind: UnitKind, gun: GunParams) -> (SimState, UnitId, UnitId) {
        use crate::physics::{HullDims, ShipParams};
        use crate::state::{Side, UnitClass};
        let mut state = SimState::new(5);
        let class = |params| UnitClass {
            name: "unit".into(),
            model: String::new(),
            params,
        };
        let params = match kind {
            UnitKind::Aircraft => {
                ClassParams::Aircraft(crate::air::AircraftParams::stand_in_patrol())
            }
            _ => ClassParams::Ship(ShipParams::default()),
        };
        let c = state.add_class(class(params));
        let height = if kind == UnitKind::Aircraft {
            100.0
        } else {
            0.0
        };
        let shooter = state.spawn(
            "shooter",
            kind,
            Side::Allies,
            c,
            false,
            crate::Body {
                position: DVec3::new(0.0, height, 0.0),
                speed: 80.0,
                ..crate::Body::default()
            },
        );
        let s = state.add_class(class(ClassParams::Ship(ShipParams {
            hull: HullDims {
                length: 78.3,
                beam: 10.6,
                draught: 6.8,
            },
            mass: 2.325e6,
            ..ShipParams::default()
        })));
        let ship = state.spawn(
            "ship",
            UnitKind::Ship,
            Side::Axis,
            s,
            false,
            crate::Body {
                position: DVec3::new(0.0, 0.0, -800.0),
                ..crate::Body::default()
            },
        );
        state.guns.set_mounts(shooter, vec![Arc::new(gun)]);
        (state, shooter, ship)
    }

    /// Steps the mount's clock and fires what it has ready for `seconds`: the rounds fired.
    fn fire_for(state: &mut SimState, id: UnitId, t: UnitId, seconds: f64) -> u32 {
        let mut events = Vec::new();
        let mut n = 0;
        for _ in 0..(seconds / DT).round() as u64 {
            state.tick = Tick(state.tick.0 + 1);
            let tick = state.tick;
            state.guns.rows[id.index()].mounts[0].count_down(DT, tick);
            n += fire_ready(state, id, 0, t, 0.0, 1.0, &mut events);
        }
        n
    }

    #[test]
    fn an_aircrafts_rocket_rail_fires_its_four_rounds_as_one_salvo_then_none() {
        assert!(fires_as_salvo(&rail()));
        let (mut state, plane, ship) = rail_scene(UnitKind::Aircraft, rail());
        let mut events = Vec::new();
        assert_eq!(
            fire_ready(&mut state, plane, 0, ship, 0.0, 1.0, &mut events),
            4
        );
        let ticks: Vec<Tick> = events
            .iter()
            .filter(|e| matches!(e.kind, SimEventKind::GunFired { .. }))
            .map(|e| e.tick)
            .collect();
        assert_eq!(ticks, [state.tick; 4], "the four rounds leave together");
        // None for the rest of the sortie: past the rail's 29 s reload it carries no more.
        assert_eq!(fire_for(&mut state, plane, ship, 120.0), 0);
        assert_eq!(state.guns.rows[plane.index()].mounts[0].ammo, [0]);
    }

    #[test]
    fn only_a_rail_on_an_aircraft_fires_as_a_salvo() {
        // More rounds than the clip holds: a gun reloading in the air, round by round.
        let mut g = rail();
        g.ammo[0].amount = 8;
        assert!(!fires_as_salvo(&g));
        let (mut state, plane, ship) = rail_scene(UnitKind::Aircraft, g);
        assert_eq!(fire_for(&mut state, plane, ship, DT), 1);
        assert_eq!(fire_for(&mut state, plane, ship, 3.5), 3, "1 s a round");
        // More rounds in the clip than muzzles, or an anti-aircraft gun: no rail.
        let mut g = rail();
        g.barrels = 3;
        assert!(!fires_as_salvo(&g));
        let mut g = rail();
        g.role = GunRole::AntiAircraft;
        assert!(!fires_as_salvo(&g));
        // An aircraft's machine gun whose clip is its whole load: more rounds than muzzles.
        let mut mg = GunParams::stand_in_flak();
        mg.clip = 200;
        mg.ammo[0].amount = 200;
        mg.barrels = 2;
        assert!(!fires_as_salvo(&mg));
        // The rail on a ship fires round by round.
        let (mut state, firer, ship) = rail_scene(UnitKind::Ship, rail());
        assert_eq!(salvo_size(&state, firer, 0), 0);
        assert_eq!(fire_for(&mut state, firer, ship, DT), 1);
    }

    #[test]
    fn a_round_falling_wide_lands_beyond_or_short_within_the_guns_reach() {
        // The over/short of a miss is its height error over the slope of the fall, never
        // short of the muzzle nor beyond the farthest the gun can throw.
        assert!((miss_over(10.0, 0.5, 3000.0, 2000.0) - 10.0 / 0.5f64.tan()).abs() < 1e-9);
        assert!(miss_over(-10.0, 0.5, 3000.0, 2000.0) < 0.0);
        assert_eq!(miss_over(-1e6, 0.5, 3000.0, 2000.0), -2000.0);
        assert_eq!(miss_over(1e6, 0.5, 3000.0, 2000.0), 1000.0);
        assert_eq!(miss_over(1e6, 0.5, 1500.0, 2000.0), 0.0);
        // A flat fall does not divide by zero.
        assert!(miss_over(1.0, 0.0, 3000.0, 2000.0).is_finite());
    }
}
