//! Applying hits: explosions, ship hits with the keel load, and depth-charge shocks on boats
//! (part of [`super`]).

use super::*;

/// Salt of the hull armour bar's draw within the hit stream ([`hull_bar`]).
pub(super) const HULL_BAR_SALT: u64 = 0x4855_4C4C;

/// A cargo explosion inside `source` (`fire`): an `Explosion` event and its hits on every
/// other live hull (falloff of [`explosion_effect`]; contact within [`CONTACT_RADIUS`]; with
/// a `range`, none beyond it: the cargo explosion's reach),
/// applied at once with a `Damaged` event per hull. The source is struck as by any blast
/// (twoteam/behaviour_spec_two_team.md 6.8 (A; A? for the distance)): its girder takes the
/// whole strength less the fall-off by the distance from the blast to the nearest part of
/// its hull box (inside it: none), with the critical roll (magazine) but no new hole (the
/// blast vents through the decks, and the hit that set it off has already holed the hull),
/// stopped only by the hull's armour bar ([`cargo_blast_lands`]: a cargo blast pierces
/// [`CARGO_BLAST_PIERCING`], so only a hull of armour 80 or more can stop it; the same for
/// every other hull it reaches). Her own burn zones take the blast by their distance from
/// it, so a box it brings to whole explodes in turn (`fire::hit`); they meet no bar (6.8
/// (A), round 5: the piercing reaches their armour).
pub(crate) fn explode(
    state: &mut SimState,
    source: UnitId,
    position: DVec3,
    strength: f64,
    range: Option<f64>,
    salt: u64,
    events: &mut Vec<SimEvent>,
) {
    if state.units.get(source.index()).is_some_and(|u| u.alive)
        && let Some(hull) = state.damage.rows[source.index()].hull
    {
        let body = state.bodies[source.index()];
        let (d, along, _) = hull_relation(&body, &hull.dims, position);
        let charge = match range {
            Some(r) => depth_charge_effect(strength, d, r),
            None => explosion_effect(strength, d),
        };
        let charge = if cargo_blast_lands(state, source, charge, salt) {
            charge
        } else {
            0.0
        };
        crate::fire::hit(state, source, position, strength);
        let roll = unit_random(
            state.seed,
            state.tick,
            source,
            Stream::KeelBreak.salt() + salt,
        );
        // A ship with keel data breaks where the blast loads her keel past its hit points
        // (`keel`). A ship whose hit points run out dies of it (`flooding::flood`); a boat's
        // hull spent breaks.
        let keel = keel_load(state, source, &body, position, charge);
        let critical = charge > 0.0 && roll < critical_chance(state, source, position);
        let points = if hull.submarine {
            charge
        } else {
            super::ship_points(&state.damage.scale, charge)
        };
        let row = &mut state.damage.rows[source.index()];
        row.damage += points;
        let hull_gone = hull.submarine && keel.is_none() && row.damage >= hull.hit_points;
        if (critical || hull_gone || keel == Some(true)) && !row.broken {
            row.broken = true;
            row.damage = row.damage.max(hull.hit_points);
            if let (Some(m), Some(flood)) = (hull.ship, row.flood.as_mut()) {
                flood.break_hull(&m, along);
            } else {
                for k in 0..hull.compartments {
                    row.inflow[k] += row.capacity[k] / BROKEN_FILL_TIME;
                }
            }
        }
        events.push(SimEvent {
            tick: state.tick,
            kind: SimEventKind::Damaged {
                unit: source,
                integrity: state.damage.integrity(source),
            },
        });
    }
    let tick = state.tick;
    events.push(SimEvent {
        tick,
        kind: SimEventKind::Explosion { position, strength },
    });
    let hits: Vec<Hit> = state
        .ids()
        .filter(|id| *id != source && state.units[id.index()].alive)
        .filter_map(|id| {
            let hull = state.damage.rows[id.index()].hull?;
            let (d, ..) = hull_relation(&state.bodies[id.index()], &hull.dims, position);
            // A cargo explosion reaches only its own range (`fire`, `CargoExplosionRange`).
            let charge = match range {
                Some(r) => depth_charge_effect(strength, d, r),
                None => explosion_effect(strength, d),
            };
            // A boat takes it by the rooms' distances ([`boat_blast`]).
            let burst = hull
                .submarine
                .then(|| plain_burst(&state.damage.scale, strength, range));
            (charge > 0.0 && cargo_blast_lands(state, id, charge, salt)).then_some(Hit {
                contact: d <= CONTACT_RADIUS,
                blast: true,
                burst,
                ..Hit::plain(id, position, charge)
            })
        })
        .collect();
    for (k, hit) in hits.iter().enumerate() {
        crate::fire::hit(state, hit.unit, hit.position, hit.charge);
        apply_hit_into(
            state,
            hit,
            Stream::ExplosionHits.salt() + salt * 64 + k as u64,
            events,
        );
        events.push(SimEvent {
            tick,
            kind: SimEventKind::Damaged {
                unit: hit.unit,
                integrity: state.damage.integrity(hit.unit),
            },
        });
    }
}

/// Whether a cargo blast of `charge` (damage-model units, after its fall-off) at the hull
/// of `id` clears the hull's armour bar (twoteam/behaviour_spec_two_team.md 6.8 (A), round
/// 5): (her `ArmorLevel` − [`CARGO_BLAST_PIERCING`] × a factor drawn within ±
/// `Penetration Threshold`) × `Armor Level Factor` ([`hull_bar`]), the blow on the data's
/// scale ([`EffectScale::effect`]). Nothing for any hull below armour 80; a hull without
/// armour data takes every blast.
pub(super) fn cargo_blast_lands(state: &SimState, id: UnitId, charge: f64, salt: u64) -> bool {
    let Some(row) = state.damage.rows.get(id.index()) else {
        return true;
    };
    if row.armour <= 0.0 {
        return true;
    }
    let u = unit_random(
        state.seed,
        state.tick,
        id,
        Stream::ExplosionHits.salt() + HULL_BAR_SALT + salt,
    );
    let level = row.armour / row.penetration.factor.max(1e-9);
    state.damage.scale.effect(charge) >= hull_bar(level, CARGO_BLAST_PIERCING, &row.penetration, u)
}

/// [`apply_hit_into`] without an event list (tests of a ship's hits).
#[cfg(test)]
pub(super) fn apply_hit(state: &mut SimState, hit: &Hit, salt: u64) {
    apply_hit_into(state, hit, salt, &mut Vec::new());
}

/// Applies one hit (its fire damage is the caller's, `fire::hit`): a ship's by her flooding
/// model, flotation zones and keel; a boat's by her rooms, a blast by its own record
/// ([`boat_blast`]), any other blow (a collision, a net, a homing weapon's contact, the sea
/// floor's side contact) as a collision's small blast ([`boat_plain_hit`]).
pub(super) fn apply_hit_into(
    state: &mut SimState,
    hit: &Hit,
    salt: u64,
    events: &mut Vec<SimEvent>,
) {
    let i = hit.unit.index();
    if !state.units.get(i).is_some_and(|u| u.alive) {
        return;
    }
    let Some(hull) = state.damage.rows[i].hull else {
        return;
    };
    if hull.submarine {
        if hit.blast {
            boat_blast(state, hit, salt, events);
        } else {
            boat_plain_hit(state, hit, salt, events);
        }
        return;
    }
    let body = state.bodies[i];
    // The player's boat with "Realistic vulnerability" takes more ([`vulnerability`]).
    let charge = hit.charge * vulnerability(state, hit.unit);
    // A ship with flotation zones takes a blast by them ([`zoned_hit`]).
    if hit.blast
        && let Some(plan) = state.damage.keel.plan(hit.unit)
        && state.damage.rows[i]
            .flood
            .as_ref()
            .is_some_and(ship::Flood::zoned)
    {
        zoned_hit(state, hit, &plan, charge, salt);
        return;
    }
    let roll = unit_random(
        state.seed,
        state.tick,
        hit.unit,
        Stream::HitKeel.salt() + salt,
    );
    // A contact hit that loads a keel box of the data past its hit points breaks the keel
    // (`keel`): the ship is lost moments later. Such a ship breaks only so (or on the
    // critical roll), not by the hull's hit points or the short-hull rule.
    let keel = if hit.contact {
        keel_load(state, hit.unit, &body, hit.position, charge)
    } else if hit.keel > 0.0 {
        keel_load(state, hit.unit, &body, hit.position, hit.keel)
    } else {
        state.damage.keel.of(hit.unit).map(|_| false)
    };
    let keel_break = keel == Some(true);
    let critical = hit.contact && roll < critical_chance(state, hit.unit, hit.position);
    let girder_share = state.tunables.get(crate::tunables::Tunable::GirderShare);
    // A blast wears her hull by its effect on the data's scale × 4 ([`ship_points`]); a
    // collision, net or homing weapon's contact comes in hull points already.
    let points = if hit.blast {
        super::ship_points(&state.damage.scale, charge)
    } else {
        charge
    };
    let row = &mut state.damage.rows[i];
    row.damage += points;
    let (_, along, across) = hull_relation(&body, &hull.dims, hit.position);
    let half = BREACH_LENGTH_PER_CBRT * charge.cbrt() / 2.0;
    if let (Some(m), Some(flood)) = (hull.ship, row.flood.as_mut()) {
        if hit.position.y <= BREACH_MAX_HEIGHT {
            let area = ship::REFERENCE_HOLE * (charge / REFERENCE_CHARGE).powf(2.0 / 3.0);
            let height = hit.position.y - body.position.y + m.draft;
            flood.breach(&m, along, half, area, height, across);
        }
        // The girder breaks under a critical hit (magazine, boiler, keel), or a contact hit
        // amidships on a short hull at the girder share of its hit points or more
        // ([`ship::GIRDER_SHARE`]). Her hit points spent she dies (`flooding::flood`).
        let girder = keel.is_none()
            && hit.contact
            && m.length < ship::GIRDER_LENGTH
            && along.abs() <= ship::GIRDER_ZONE * m.length
            && row.damage >= girder_share * hull.hit_points;
        if critical || girder || keel_break {
            row.broken = true;
            row.damage = row.damage.max(hull.hit_points);
            flood.break_hull(&m, along);
        }
    }
    // Ships always have their flooding model (`on_spawn`); nothing else reaches here.
}

/// Salts of a zoned hit's draws within its hit stream: the square hit, its armour check, the
/// zones' armour bar and the break.
const SQUARE_SALT: u64 = 0x5351_5541;
const SQUARE_PIERCE_SALT: u64 = 0x5351_5550;
const ZONE_BAR_SALT: u64 = 0x5A4F_4E45;
const BREAK_SALT: u64 = 0x4252_4B31;

/// A blast of `charge` (damage-model units, the vulnerability included) on a ship with
/// flotation zones ([`flotation`]): her hull wears by its effect there × 4 against her hit
/// points ([`ship_points`]) when the effect clears her hull's armour bar against the blast's
/// piercing ([`hull_bar`]), the zones within its reach are wrecked and holed (by the blast's
/// own record where it has one, [`Hit::burst`]: its reach, piercing and its effect at the
/// burst; else the torpedo's), and the strain may break her in two at the seam of her hull
/// halves. A torpedo's warhead under her keel goes off where the hull's lowest zone lies
/// above it. Any explosive hit inside a zone may hit it squarely
/// ([`flotation::FloatPlan::square_hit`]: the zone the shooter aimed at, or a critical zone
/// on the roll when the hit pierces it): the blast then counts the zone's `Multiplier`
/// times, on the zones and on the hull, and both its radii stretch by it. Spent hit points
/// wreck every zone: she fills everywhere, and dies ([`flooding::flood`]).
pub(super) fn zoned_hit(
    state: &mut SimState,
    hit: &Hit,
    plan: &flotation::FloatPlan,
    charge: f64,
    salt: u64,
) {
    let i = hit.unit.index();
    let body = state.bodies[i];
    let Some(hull) = state.damage.rows[i].hull else {
        return;
    };
    let Some(m) = hull.ship else { return };
    let hit_points = hull.hit_points;
    let (_, along, _) = hull_relation(&body, &hull.dims, hit.position);
    let draw = |k: u64| {
        unit_random(
            state.seed,
            state.tick,
            hit.unit,
            Stream::HitKeel.salt().wrapping_add(salt).wrapping_add(k),
        )
    };
    // The hull wears by the blast where it meets her; the zones take it from the burst.
    let wear = state.damage.scale.effect(charge.max(0.0));
    let (reach, burst) = hit
        .burst
        .map_or((plan.reach, wear), |b| (b.reach, b.effect.max(0.0)));
    let mut at = crate::fire::model_position(&body, hit.position);
    if hit.under_keel {
        at = plan.bottom_above(at, m.draft);
    }
    let rule = plan.penetration;
    let square = plan.square_hit(
        at,
        hit.aimed,
        reach.piercing,
        draw(SQUARE_SALT),
        draw(SQUARE_PIERCE_SALT),
    );
    let times = square.unwrap_or(1.0);
    let blast = flotation::Blast {
        at,
        effect: burst * times,
        reach,
        stretch: times,
    };
    let bar_draw = draw(ZONE_BAR_SALT);
    let break_draw = draw(BREAK_SALT);
    let hull_draw = draw(HULL_BAR_SALT);
    let under = |p: DVec3| crate::fire::world_position(&body, p).y < 0.0;
    let row = &mut state.damage.rows[i];
    // Her hull's own armour bar (`ArmorLevel` × the factor, [`hull_bar`]).
    let level = row.armour / row.penetration.factor.max(1e-9);
    let takes =
        row.armour <= 0.0 || wear * times >= hull_bar(level, reach.piercing, &rule, hull_draw);
    if takes {
        row.damage += wear * times * HULL_POINT_HIT_POINTS;
    }
    let Some(flood) = row.flood.as_mut() else {
        return;
    };
    let mut load = flotation::strike(plan, &mut flood.zones, blast, under, |armour| {
        hull_bar(armour, reach.piercing, &rule, bar_draw)
    });
    // On the data's scale (the zones' and the strain's).
    let past = (row.damage - hit_points) / HULL_POINT_HIT_POINTS;
    if past >= 0.0 {
        // Her hit points are spent: every zone is wrecked and she fills everywhere.
        flotation::wreck_hull(plan, &mut flood.zones);
        load += past;
    }
    let strain = flotation::Strain {
        at,
        effect: blast.effect,
        load,
        spent: past.max(0.0) * HULL_POINT_HIT_POINTS / hit_points.max(1e-9),
        settled: -body.position.y,
    };
    let odds = plan
        .seam
        .map_or(0.0, |seam| flotation::break_odds(&strain, seam, m.length));
    if odds > 0.0 && break_draw < odds && !row.broken {
        flood.break_hull(&m, along);
        row.broken = true;
        row.damage = row.damage.max(hit_points);
        state.damage.keel.broke(hit.unit, state.tick);
        crate::fire::break_fires(state, hit.unit, at);
    }
}

/// Loads the keel of `unit` (a ship with keel data) with an explosion of `charge` at
/// `position` (mission frame, [`keel::KeelState::load`]). `None` without keel data;
/// `Some(true)` when the keel breaks now: it is marked broken (the loss follows) and the
/// burn zones near the break go up (`fire::break_fires`).
pub(super) fn keel_load(
    state: &mut SimState,
    unit: UnitId,
    body: &Body,
    position: DVec3,
    charge: f64,
) -> Option<bool> {
    let at = crate::fire::model_position(body, position);
    let strain = state.damage.keel.load(unit, at, charge)?;
    if strain < 1.0 {
        return Some(false);
    }
    if state.damage.keel.is_broken(unit) {
        return Some(true);
    }
    state.damage.keel.broke(unit, state.tick);
    crate::fire::break_fires(state, unit, at);
    Some(true)
}

/// A collision's small blast (twoteam/behaviour_spec_two_team.md 6.18 (A)) on the keel boxes
/// of ship `unit`: `effect` (the hull's figure, effect units) × the fall-off
/// ([`blast_fall`], [`COLLISION_BLAST_INNER`]–[`COLLISION_BLAST_OUTER`]) by the distance from
/// `position` (mission frame) to each box, nothing where the blow is below the box's own
/// armour bar against the blow's armour `piercing` (`fire::zone_bar`).
/// A keel it loads past its hit points breaks as under a contact hit ([`keel_load`]): the
/// ship is lost and her hull breaks there. True when it broke now.
pub(super) fn keel_collision(
    state: &mut SimState,
    unit: UnitId,
    position: DVec3,
    effect: f64,
    piercing: f64,
) -> bool {
    let i = unit.index();
    let body = state.bodies[i];
    let at = crate::fire::model_position(&body, position);
    let table = state.fire.table.clone();
    let factor = state.damage.armour_factor(unit);
    let blow = |zone: u32, distance: f64| {
        let b = effect * blast_fall(COLLISION_BLAST_INNER, COLLISION_BLAST_OUTER, distance);
        if b < crate::fire::zone_bar(table.as_deref(), Some(zone), factor, piercing) {
            0.0
        } else {
            b
        }
    };
    let Some(strain) = state.damage.keel.load_with(unit, at, blow) else {
        return false;
    };
    if strain < 1.0 || state.damage.keel.is_broken(unit) {
        return false;
    }
    state.damage.keel.broke(unit, state.tick);
    crate::fire::break_fires(state, unit, at);
    let row = &mut state.damage.rows[i];
    if let Some(hull) = row.hull {
        row.broken = true;
        row.damage = row.damage.max(hull.hit_points);
        if let (Some(m), Some(flood)) = (hull.ship, row.flood.as_mut()) {
            let (_, along, _) = hull_relation(&body, &hull.dims, position);
            flood.break_hull(&m, along);
        }
    }
    true
}

/// Keel depth of a boat's row (the gauge, [`crate::physics::Depths::keel_depth`]).
pub(super) fn keel_of(row: &Row, body: &Body) -> f64 {
    row.depths
        .map_or(body.depth(), |d| d.keel_depth(body.depth()))
}

/// The record a blast without one of its own (a cargo going off, an explosion no weapon
/// record names) reaches a boat's hull and rooms by (*ours*): its strength on the data's
/// scale, whole within [`CONTACT_RADIUS`], nothing past `range` (the cargo explosion's
/// reach) or, without one, past where [`explosion_effect`] falls below [`MIN_EFFECT`]; it
/// pierces [`CARGO_BLAST_PIERCING`], as a cargo blast does.
pub(super) fn plain_burst(
    scale: &EffectScale,
    strength: f64,
    range: Option<f64>,
) -> flotation::Burst {
    let strength = strength.max(0.0);
    let outer = range
        .unwrap_or_else(|| CONTACT_RADIUS * (strength / MIN_EFFECT).sqrt())
        .max(CONTACT_RADIUS);
    flotation::Burst {
        reach: flotation::Reach {
            inner: CONTACT_RADIUS.min(outer),
            outer,
            piercing: CARGO_BLAST_PIERCING,
        },
        effect: scale.effect(strength),
    }
}

/// Whether a contact hit on boat `hit.unit` (a torpedo's warhead, a blast within
/// [`CONTACT_RADIUS`] that is no depth charge or mine) sets off a critical zone: the
/// `Critical Chance` near it ([`critical_chance`]).
fn boat_critical(state: &SimState, hit: &Hit, salt: u64) -> bool {
    if !hit.contact || hit.shock {
        return false;
    }
    let roll = unit_random(
        state.seed,
        state.tick,
        hit.unit,
        Stream::HitKeel.salt() + salt,
    );
    roll < critical_chance(state, hit.unit, hit.position)
}

/// A hull past its hit points (or a critical hit) breaks: every room opens to the sea.
fn break_boat(row: &mut Row, hull: &Hull, critical: bool) {
    if (critical || row.damage >= hull.hit_points) && !row.broken {
        row.broken = true;
        row.damage = row.damage.max(hull.hit_points);
        for c in 0..hull.compartments {
            row.inflow[c] += row.capacity[c] / BROKEN_FILL_TIME;
        }
    }
}

/// Compartment `c` of a boat takes `z` (charge units on its `HitPoints` scale) inside and
/// `outside` on the zones and gear over it, holed by as much when `holes`; `Leak` when it
/// starts to take water.
#[allow(clippy::too_many_arguments)]
fn room_blow(
    row: &mut Row,
    unit: UnitId,
    c: usize,
    z: f64,
    outside: f64,
    holes: bool,
    tick: Tick,
    events: &mut Vec<SimEvent>,
) {
    if z <= 0.0 || c >= row.zone_damage.len() {
        return;
    }
    let flooding = row.hole_inflow(c) > 0.0;
    compartment_hit(row, unit, c, z, outside, tick, events);
    if holes {
        row.open_to_sea(c, z);
    }
    if !flooding && !row.destroyed[c] && row.hole_inflow(c) > 0.0 {
        events.push(SimEvent {
            tick,
            kind: SimEventKind::Leak {
                unit,
                compartment: c as u8,
            },
        });
    }
}

/// A blast on a submarine by its own record (`hit.burst`: a depth charge's or mine's rolled
/// effect, a bomb's, a torpedo's warhead with the set's torpedo record, [`plain_burst`] for
/// the rest): the hull takes the effect × the fall-off at its distance × [`HULL_POINT_HIT_POINTS`]
/// ([`boat_depth_charge_damage`]), and every room the effect × the fall-off
/// ([`blast_fall`]) at the distance to the nearest point of its own box
/// ([`compartment_distances`]) against its whole `HitPoints`, the same share added to its
/// hole when the blast lies below the sea, its equipment with it; a room at its hit points
/// is destroyed. The hull's armour is a bar (twoteam/diving_spec_two_team.md 8.2 (A), round
/// 4): a blow below (armour level − the record's `AP` × 0.8–1.2) × 4 takes nothing from the
/// hull. Without a record the hull takes the hit's charge and the nearest room its share.
/// A torpedo's warhead may set off a critical zone ([`boat_critical`]). Close blasts add
/// up: the hull is not restored at sea.
pub(super) fn boat_blast(state: &mut SimState, hit: &Hit, salt: u64, events: &mut Vec<SimEvent>) {
    let i = hit.unit.index();
    if !state.units.get(i).is_some_and(|u| u.alive) {
        return;
    }
    let tick = state.tick;
    let body = state.bodies[i];
    // The player's boat with "Realistic vulnerability" takes more ([`vulnerability`]).
    let severity = vulnerability(state, hit.unit);
    let bar_draw = unit_random(
        state.seed,
        state.tick,
        hit.unit,
        Stream::HitKeel.salt() + HULL_BAR_SALT,
    );
    let critical = boat_critical(state, hit, salt);
    let row = &mut state.damage.rows[i];
    let Some(hull) = row.hull else { return };
    let distances = compartment_distances(&body, &hull.dims, &row.spans, hit.position);
    // An under-water blast holes what it damages (any hit counts as at the waterline when
    // the boat is dived, and a charge or mine goes off below the surfaced boat's
    // waterline); water comes in once a hole reaches the zone's `Critic Flotation`
    // ([`Row::hole_inflow`]).
    let holes = hit.position.y <= BREACH_MAX_HEIGHT;
    match hit.burst {
        Some(b) => {
            let fall = |d: f64| b.effect.max(0.0) * blast_fall(b.reach.inner, b.reach.outer, d);
            // The bar: a room whose box and type carry no armour (rooms: -1 in all three
            // sets) gets the hull's level, the same bar as the hull's, rather than no bar at
            // all. Our choice: a dozen charges 20 m off leave the boat untouched, which only
            // the hull's bar gives. A close charge clears that bar either way.
            let bar = if row.armour > 0.0 {
                let level = row.armour / row.penetration.factor.max(1e-9);
                hull_bar(level, b.reach.piercing, &row.penetration, bar_draw)
            } else {
                0.0
            };
            let (d_hull, ..) = hull_relation(&body, &hull.dims, hit.position);
            let blow = fall(d_hull);
            if blow > 0.0 && blow >= bar {
                row.damage += blow * HULL_POINT_HIT_POINTS * severity;
            }
            for (c, &d) in distances.iter().enumerate() {
                if !d.is_finite() {
                    continue;
                }
                let blow = fall(d);
                if blow <= 0.0 || blow < bar {
                    continue;
                }
                let z = blow * ZONE_HP_SCALE * severity;
                room_blow(row, hit.unit, c, z, z, holes, tick, events);
            }
        }
        None => {
            let charge = hit.charge * severity;
            row.damage += charge;
            let nearest = (0..distances.len())
                .filter(|&c| distances[c].is_finite())
                .min_by(|&a, &b| distances[a].total_cmp(&distances[b]));
            if let Some(c) = nearest {
                let z = charge / hull.hit_points.max(1e-9) * row.zone(c).hit_points * ZONE_HP_SCALE;
                room_blow(row, hit.unit, c, z, z, holes, tick, events);
            }
        }
    }
    break_boat(row, &hull, critical);
}

/// A blow on a submarine that is no blast (a collision landing as [`collision_hit`], a net,
/// a homing weapon's contact, the sea floor's side contact): `hit.charge` (hull hit points,
/// the realism's factor on top) off the hull, and on every room a collision's small blast
/// (twoteam/behaviour_spec_two_team.md 6.18 (A)): the charge on the data's scale (over
/// [`HULL_POINT_HIT_POINTS`]) × the fall-off ([`blast_fall`], [`COLLISION_BLAST_INNER`]–
/// [`COLLISION_BLAST_OUTER`]) at the distance to its box, against its whole `HitPoints`, holed
/// as much when the blow lies within [`BREACH_MAX_HEIGHT`] of the sea. No breach of its own:
/// the water comes in by the rooms' hole rule.
fn boat_plain_hit(state: &mut SimState, hit: &Hit, salt: u64, events: &mut Vec<SimEvent>) {
    let i = hit.unit.index();
    let tick = state.tick;
    let body = state.bodies[i];
    let charge = hit.charge * vulnerability(state, hit.unit);
    let critical = boat_critical(state, hit, salt);
    let row = &mut state.damage.rows[i];
    let Some(hull) = row.hull else { return };
    row.damage += charge.max(0.0);
    let effect = charge.max(0.0) / HULL_POINT_HIT_POINTS;
    let holes = hit.position.y <= BREACH_MAX_HEIGHT;
    let distances = compartment_distances(&body, &hull.dims, &row.spans, hit.position);
    for (c, &d) in distances.iter().enumerate() {
        if !d.is_finite() {
            continue;
        }
        let z =
            effect * blast_fall(COLLISION_BLAST_INNER, COLLISION_BLAST_OUTER, d) * ZONE_HP_SCALE;
        room_blow(row, hit.unit, c, z, 0.0, holes, tick, events);
    }
    break_boat(row, &hull, critical);
}
