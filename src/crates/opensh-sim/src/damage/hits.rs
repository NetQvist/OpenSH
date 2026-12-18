//! Hit collection: this tick's explosions and torpedo hits turned into hits with distance
//! falloff, and the collision and seabed hits (part of [`super`]).

use super::*;
use crate::scratch::refill;

/// Effective charge of an explosion of `strength` at `distance` metres from a hull:
/// full within [`CONTACT_RADIUS`], falling with the square of the distance, zero below
/// [`MIN_EFFECT`].
pub fn explosion_effect(strength: f64, distance: f64) -> f64 {
    let d = distance.max(CONTACT_RADIUS);
    let e = strength * (CONTACT_RADIUS / d).powi(2);
    if e < MIN_EFFECT { 0.0 } else { e }
}

/// Where a point lies relative to a hull: distance to the hull box, and the nearest box
/// point's coordinates along (forward +) and across (starboard +) the hull.
pub(super) fn hull_relation(body: &Body, dims: &HullProfile, point: DVec3) -> (f64, f64, f64) {
    let fwd = body.forward();
    let right = DVec3::new(body.heading.cos(), 0.0, body.heading.sin());
    let rel = point - body.position;
    let local = DVec3::new(rel.dot(fwd), rel.y, rel.dot(right));
    let clamped = DVec3::new(
        local.x.clamp(-dims.length / 2.0, dims.length / 2.0),
        local.y.clamp(-dims.draft, dims.freeboard()),
        local.z.clamp(-dims.beam / 2.0, dims.beam / 2.0),
    );
    ((local - clamped).length(), clamped.x, clamped.z)
}

/// One hit to apply: target, where, effective charge, contact or not, and whether it is a
/// depth-charge shock.
pub(super) struct Hit {
    pub(super) unit: UnitId,
    pub(super) position: DVec3,
    pub(super) charge: f64,
    pub(super) contact: bool,
    pub(super) shock: bool,
    /// Charge a collision puts on the keel boxes it strikes (0: none; a contact hit loads
    /// the keel with its whole charge).
    pub(super) keel: f64,
}

/// Effective charge of a depth charge of `strength` at `distance` metres from a hull: the
/// falloff of [`explosion_effect`], zero beyond the charge's `explosion_range` (data).
pub fn depth_charge_effect(strength: f64, distance: f64, range: f64) -> f64 {
    if distance > range {
        0.0
    } else {
        explosion_effect(strength, distance)
    }
}

/// The tick's hit buffers (`scratch`).
#[derive(Default)]
pub(crate) struct HitScratch {
    /// The explosions (position, strength).
    explosions: Vec<(DVec3, f64)>,
    /// (explosion, unit) pairs an explosion spares (the torpedo hit took its charge).
    spared: Vec<(usize, UnitId)>,
    /// The hits to apply.
    pub(super) hits: Vec<Hit>,
    /// The units damaged.
    pub(super) damaged: Vec<UnitId>,
}

/// Turns this tick's `TorpedoHit` and `Explosion` events into `scratch.hits`. A torpedo hit takes the charge of the explosion at its
/// position (within 2 m) and that explosion then spares the hit unit; other units get the
/// explosion with distance falloff.
pub(super) fn collect_hits(state: &SimState, events: &[SimEvent], scratch: &mut HitScratch) {
    let HitScratch {
        explosions,
        spared,
        hits,
        ..
    } = scratch;
    let now = || {
        events
            .iter()
            .filter(|e| e.tick == state.tick)
            .map(|e| &e.kind)
    };
    refill(
        explosions,
        now().filter_map(|k| match k {
            SimEventKind::Explosion { position, strength } => Some((*position, *strength)),
            _ => None,
        }),
    );
    spared.clear();
    hits.clear();
    for kind in now() {
        if let SimEventKind::TorpedoHit {
            torpedo,
            target,
            position,
        } = kind
        {
            let matched = explosions
                .iter()
                .position(|(p, _)| p.distance(*position) <= 2.0);
            let warhead = match state
                .units
                .get(torpedo.index())
                .map(|_| state.class_of(*torpedo))
            {
                Some(UnitClass {
                    params: ClassParams::Torpedo(t),
                    ..
                }) if t.impulse > 0.0 => t.impulse,
                _ => DEFAULT_TORPEDO_CHARGE,
            };
            let charge = matched.map_or(warhead, |i| explosions[i].1);
            if let Some(i) = matched {
                spared.push((i, *target));
            }
            hits.push(Hit {
                unit: *target,
                position: *position,
                charge,
                contact: true,
                shock: false,
                keel: 0.0,
            });
        }
    }
    // Depth charges: their damage comes from the charge's damage record and the rolled
    // effect (`asw::Detonation`), never from the impulse of the `Explosion`.
    let detonations = state.asw.detonations();
    let scale = state.damage.scale;
    for (i, (position, strength)) in explosions.iter().enumerate() {
        let dc = shock_record(state, detonations, *position);
        // A depth charge (not a mine) damages ships by its record's taper too.
        let charge_blast = detonations
            .iter()
            .any(|d| d.position.distance(*position) <= 0.5);
        for id in state.live_ids() {
            if !state.units[id.index()].alive || spared.contains(&(i, id)) {
                continue;
            }
            let Some(hull) = state.damage.rows[id.index()].hull else {
                continue;
            };
            let (distance, ..) = hull_relation(&state.bodies[id.index()], &hull.dims, *position);
            let charge = match dc {
                Some((effect, record, _)) if hull.submarine => {
                    boat_depth_charge_damage(effect, &record, distance)
                }
                Some((effect, record, _)) if charge_blast => {
                    // A ship as any hull, the dropper included, against her hull's armour
                    // bar (twoteam/behaviour_spec_two_team.md 6.5 (A), round 7).
                    let row = &state.damage.rows[id.index()];
                    let u = unit_random(
                        state.seed,
                        state.tick,
                        id,
                        Stream::HitKeel.salt() + super::apply::HULL_BAR_SALT,
                    );
                    if ship_charge_clears(
                        row.armour,
                        &row.penetration,
                        effect,
                        &record,
                        distance,
                        u,
                    ) {
                        ship_depth_charge_damage(&scale, effect, &record, distance)
                    } else {
                        0.0
                    }
                }
                Some((effect, _, range)) => {
                    ship_depth_charge_effect(&scale, effect, distance, range)
                }
                None => explosion_effect(*strength, distance),
            };
            if charge > 0.0 {
                hits.push(Hit {
                    unit: id,
                    position: *position,
                    charge,
                    contact: distance <= CONTACT_RADIUS,
                    shock: dc.is_some(),
                    keel: 0.0,
                });
            }
        }
    }
}

/// The rolled effect, damage record and range of this tick's depth charge (or mine,
/// `hazards`, which carries a record like a depth charge's) going off at `position`.
pub(super) fn shock_record(
    state: &SimState,
    detonations: &[crate::asw::Detonation],
    position: DVec3,
) -> Option<(f64, crate::guns::data::AmmoDamage, f64)> {
    detonations
        .iter()
        .find(|d| d.position.distance(position) <= 0.5)
        .map(|d| (d.effect, d.damage, d.range))
        .or_else(|| {
            state
                .hazards
                .blasts()
                .iter()
                .find(|b| b.position.distance(position) <= 0.5)
                .map(|b| (b.effect, b.damage, b.damage.max_radius))
        })
}

/// Distance (m) from `point` to each boat compartment (`spans`: where each lies along the
/// hull, metres forward of midships, [`Row::compartment_at`]; infinite for one the boat
/// lacks): to the nearest point of the compartment's box, its span along the hull with the
/// beam and height of the box of [`hull_relation`]; nil inside it
/// (twoteam/behaviour_spec_two_team.md 6.5 (A), round 7, "The distance for a zone"). A charge
/// abeam a bulkhead is at the same distance from both compartments.
pub(super) fn compartment_distances(
    body: &Body,
    dims: &HullProfile,
    spans: &[Option<[f64; 2]>],
    point: DVec3,
) -> Vec<f64> {
    let fwd = body.forward();
    let right = DVec3::new(body.heading.cos(), 0.0, body.heading.sin());
    let rel = point - body.position;
    let local = DVec3::new(rel.dot(fwd), rel.y, rel.dot(right));
    spans
        .iter()
        .map(|span| {
            let Some([lo, hi]) = *span else {
                return f64::INFINITY;
            };
            let clamped = DVec3::new(
                local.x.clamp(lo.min(hi), hi.max(lo)),
                local.y.clamp(-dims.draft, dims.freeboard()),
                local.z.clamp(-dims.beam / 2.0, dims.beam / 2.0),
            );
            (local - clamped).length()
        })
        .collect()
}

/// Damage from a collision (`collision`): a non-explosive contact hit of `charge` at
/// `position` (hit points and a breach as for a charge, no critical roll). Emits
/// `Damaged`.
pub(crate) fn collision_hit(
    state: &mut SimState,
    unit: UnitId,
    position: DVec3,
    charge: f64,
    salt: u64,
    events: &mut Vec<SimEvent>,
) {
    if state.damage.rows[unit.index()].hull.is_none() || charge <= 0.0 {
        return;
    }
    let hit = Hit {
        unit,
        position,
        charge,
        contact: false,
        shock: false,
        keel: 0.0,
    };
    apply_hit(state, &hit, Stream::CollisionHit.salt() + salt);
    events.push(SimEvent {
        tick: state.tick,
        kind: SimEventKind::Damaged {
            unit,
            integrity: state.damage.integrity(unit),
        },
    });
}

/// What a boat's contact with the sea floor does to one compartment (`seabed`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(crate) struct SeabedBlow<'a> {
    /// Compartment index (stern first).
    pub compartment: usize,
    /// Charge units against the hull's hit points and the compartment's structure (not its
    /// equipment inside: the keel and the pressure hull take it).
    pub structure: f64,
    /// Systems whose gear outside the hull (planes, rudder, screws) is hit, if hosted in
    /// this compartment.
    pub systems: &'a [BoatSystem],
    /// Charge units against each item of `systems`.
    pub external: f64,
}

/// A submarine hits the sea floor (`seabed`): a small blast at the contact point. The
/// compartment's structure takes the damage and, the contact lying below the waterline, the
/// same as hole, so it leaks by the ordinary rule once the hole passes its `Critic
/// Flotation` and the crew mends it as any other; no separate grounding leaks; the hull's
/// hit points take it too (twoteam/damage_control_spec_two_team.md 3.1a (A)). Its outside
/// gear is hit as well (`SeabedBlow`). A hull past its hit points breaks. Emits
/// `CompartmentDamaged`, `CompartmentDestroyed`, `SystemDamaged`, `EquipmentDamaged` and
/// `Leak` as other hits do; the caller sends the one `Damaged`. Live submarines only.
pub(crate) fn seabed_hit(
    state: &mut SimState,
    unit: UnitId,
    blow: &SeabedBlow,
    events: &mut Vec<SimEvent>,
) {
    let i = unit.index();
    if !state.units.get(i).is_some_and(|u| u.alive) {
        return;
    }
    let Some(hull) = state.damage.rows[i].hull.filter(|h| h.submarine) else {
        return;
    };
    let tick = state.tick;
    // The player's boat with "Realistic vulnerability" takes more ([`vulnerability`]).
    let severity = vulnerability(state, unit);
    let blow = SeabedBlow {
        structure: blow.structure * severity,
        external: blow.external * severity,
        ..*blow
    };
    let blow = &blow;
    let row = &mut state.damage.rows[i];
    let c = row.nearest_present(blow.compartment.min(hull.compartments.saturating_sub(1)));
    if c >= row.zone_damage.len() {
        return;
    }
    row.damage += blow.structure.max(0.0);
    let flooding = row.hole_inflow(c) > 0.0;
    damage_compartment(row, unit, c, blow.structure, tick, events);
    row.open_to_sea(c, blow.structure);
    if blow.external > 0.0 {
        let mut hit_systems: Vec<BoatSystem> = Vec::new();
        for k in 0..row.equipment.len() {
            let Some(system) = row.equipment[k].system else {
                continue;
            };
            if !blow.systems.contains(&system)
                || equipment::host_index(row.equipment[k].location) != Some(c)
            {
                continue;
            }
            if damage_item(row, unit, k, blow.external, tick, events)
                && !hit_systems.contains(&system)
            {
                hit_systems.push(system);
            }
        }
        report_systems(row, unit, &hit_systems, tick, events);
    }
    // Reported when the compartment starts to take water.
    if !flooding && !row.destroyed[c] && row.hole_inflow(c) > 0.0 {
        events.push(SimEvent {
            tick,
            kind: SimEventKind::Leak {
                unit,
                compartment: c as u8,
            },
        });
    }
    if row.damage >= hull.hit_points && !row.broken {
        row.broken = true;
        row.damage = hull.hit_points;
        for k in 0..hull.compartments {
            row.inflow[k] += row.capacity[k] / BROKEN_FILL_TIME;
        }
    }
}

/// Adds `structure` (charge units) to boat compartment `c`'s damage (not the hull's):
/// `CompartmentDamaged`, `CompartmentDestroyed` ([`Row::wreck`]).
fn damage_compartment(
    row: &mut Row,
    unit: UnitId,
    c: usize,
    structure: f64,
    tick: Tick,
    events: &mut Vec<SimEvent>,
) {
    let was = row.zone_damage[c];
    row.zone_damage[c] += structure.max(0.0);
    super::shells::report_compartment(row, unit, c, was, tick, events);
    row.wreck(unit, c, was, tick, events);
}

/// Adds `amount` (charge units) to boat item `k`'s damage, at most its hit points
/// (destroyed there if `Destructible`): `EquipmentDamaged`. False if the item was destroyed
/// or worn out already.
fn damage_item(
    row: &mut Row,
    unit: UnitId,
    k: usize,
    amount: f64,
    tick: Tick,
    events: &mut Vec<SimEvent>,
) -> bool {
    let cap = row.equipment[k].hit_points * ZONE_HP_SCALE;
    if row.item_destroyed[k] || row.item_damage[k] >= cap || amount <= 0.0 {
        return false;
    }
    row.item_damage[k] = (row.item_damage[k] + amount).min(cap);
    if row.item_damage[k] >= cap && row.equipment[k].destructible {
        row.item_destroyed[k] = true;
    }
    report_item(row, unit, k, tick, events);
    true
}

/// `SystemDamaged` for each of `systems`.
fn report_systems(
    row: &Row,
    unit: UnitId,
    systems: &[BoatSystem],
    tick: Tick,
    events: &mut Vec<SimEvent>,
) {
    for &system in systems {
        events.push(SimEvent {
            tick,
            kind: SimEventKind::SystemDamaged {
                unit,
                system,
                health: row.system_health(system),
            },
        });
    }
}

/// The structure a struck zone of a boat loads ([`hull_collision_hit`]).
#[derive(Debug, Clone, Copy)]
enum Structure {
    /// A pressure-hull compartment (stern first).
    Compartment(usize),
    /// A zone outside it ([`OUTER_ZONES`] order: tower, casing, flak).
    Outer(usize),
}

/// A zone of a hull that a collision struck (`collision`): its `Zones.cfg` id (`None`: a
/// box of no zone) and the centre of its box (mission frame).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StruckZone {
    /// Zone id (`[Zones List]`).
    pub zone: Option<u32>,
    /// Box centre (mission frame).
    pub centre: DVec3,
}

/// [`hull_collision_hit`] on a boat, one struck zone `z`: the structure it loads (a
/// compartment, or a zone outside the pressure hull: tower, casing, flak) and the item zone
/// struck.
fn struck_target(
    state: &SimState,
    unit: UnitId,
    z: &StruckZone,
) -> (Option<Structure>, Option<u32>) {
    let row = &state.damage.rows[unit.index()];
    let by_id = z
        .zone
        .and_then(|id| row.zones.iter().position(|c| u32::from(c.zone) == id));
    let outer = z.zone.and_then(|id| {
        (0..row.outer.len()).find(|&o| row.outer[o].is_some_and(|zone| u32::from(zone.zone) == id))
    });
    let item = z
        .zone
        .filter(|id| row.equipment.iter().any(|e| e.zone == Some(*id)));
    // An item's zone lies in its parent zone (`Father`): the compartment that
    // hosts the item, or the tower, casing or flak it stands on.
    let host = item.and_then(|id| {
        let loc = row.equipment.iter().find(|e| e.zone == Some(id))?.location;
        match equipment::outer_index(loc).filter(|&o| row.outer[o].is_some()) {
            Some(o) => Some(Structure::Outer(o)),
            None => equipment::host_index(loc).map(Structure::Compartment),
        }
    });
    match (by_id, outer, item) {
        (Some(c), ..) => (Some(Structure::Compartment(c)), None),
        (None, Some(o), _) => (Some(Structure::Outer(o)), None),
        (None, None, Some(id)) => (host, Some(id)),
        (None, None, None) => (
            boat_compartment(state, unit, z.centre).map(Structure::Compartment),
            None,
        ),
    }
}

/// The blow a collision lands on a hull's zones (`collision`, twoteam/behaviour_spec_two_team.md
/// 6.18 (A)): like a small blast at the contact point.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CollisionBlow {
    /// The hull's figure: its damage on the data's scale (effect units, as a zone's
    /// `HitPoints`), whole within [`COLLISION_BLAST_INNER`] of the contact point.
    pub effect: f64,
    /// True for land and the sea bed: no armour bar stops it. Between hulls the blow has no
    /// armour piercing, so a zone whose bar is above the blow takes nothing.
    pub pierces: bool,
}

/// Damage from a collision (`collision`) of `charge` (damage-model units) at `position`: the
/// hull's hit points and a hole there ([`apply_hit`], no critical roll).
/// - A ship's zones take `blow` as a small blast at the contact point
///   (twoteam/behaviour_spec_two_team.md 6.18 (A)): its effect × the blast fall-off
///   ([`blast_fall`], radii [`COLLISION_BLAST_INNER`] and [`COLLISION_BLAST_OUTER`], A?) by
///   the distance to the nearest point of each zone's box, against the zone's armour bar
///   (6.5 (A), "The bar for zones": its own `Armor Level` × the factor, else the hull's; none
///   when the blow pierces). The burn zones it reaches start their effects and fires by
///   their damage, and a cargo box it brings to whole explodes (`fire::collision_hit`; 6.6,
///   6.8 (A)); the keel boxes it reaches load the keel ([`keel_collision`]).
/// - A boat's `struck` zones (the data's boxes that touched the other hull) share `charge`,
///   one equal share each (zones of one id count once; *ours*): the compartment zones
///   (`Zones.cfg` id of a compartment) and the zones outside the pressure hull (tower,
///   casing, flak) take their shares on their structure, the equipment zones (an item's
///   zone id: periscopes, planes, screws, tubes...) on the items and on the zone hosting
///   them (the tower's gear on the tower), any other box on the compartment under it.
///
/// A boat without struck zones (a hull without boxes) and a hull already lost take
/// [`collision_hit`].
#[allow(clippy::too_many_arguments)]
pub(crate) fn hull_collision_hit(
    state: &mut SimState,
    unit: UnitId,
    position: DVec3,
    charge: f64,
    blow: CollisionBlow,
    struck: &[StruckZone],
    salt: u64,
    events: &mut Vec<SimEvent>,
) {
    let i = unit.index();
    let Some(hull) = state.damage.rows[i].hull.filter(|_| charge > 0.0) else {
        return;
    };
    if !state.units[i].alive {
        collision_hit(state, unit, position, charge, salt, events);
        return;
    }
    if !hull.submarine {
        let hit = Hit {
            unit,
            position,
            charge,
            contact: false,
            shock: false,
            keel: 0.0,
        };
        apply_hit(state, &hit, Stream::CollisionHit.salt() + salt);
        let row = &state.damage.rows[i];
        let bar = (!blow.pierces).then_some((row.armour, row.penetration.factor));
        crate::fire::collision_hit(state, unit, position, blow.effect, bar);
        keel_collision(state, unit, position, blow.effect, bar);
    } else if struck.is_empty() {
        collision_hit(state, unit, position, charge, salt, events);
        return;
    } else {
        // One entry per zone id (boxes of no zone each count).
        let mut zones: Vec<StruckZone> = Vec::with_capacity(struck.len());
        for z in struck {
            if z.zone.is_none() || !zones.iter().any(|o| o.zone == z.zone) {
                zones.push(*z);
            }
        }
        let share = charge / zones.len() as f64;
        let hit = Hit {
            unit,
            position,
            charge,
            contact: false,
            shock: false,
            keel: 0.0,
        };
        apply_hit(state, &hit, Stream::CollisionHit.salt() + salt);
        let tick = state.tick;
        // The player's boat with "Realistic vulnerability" takes more ([`vulnerability`]).
        let share = share * vulnerability(state, unit);
        // The structure each struck zone loads (a compartment, or a zone outside the
        // pressure hull: tower, casing, flak) and the item zone struck.
        let targets: Vec<(Option<Structure>, Option<u32>)> = zones
            .iter()
            .map(|z| struck_target(state, unit, z))
            .collect();
        let row = &mut state.damage.rows[i];
        let mut systems: Vec<BoatSystem> = Vec::new();
        for (c, item) in targets {
            match c {
                Some(Structure::Compartment(c)) if c < row.zone_damage.len() => {
                    damage_compartment(row, unit, c, share, tick, events);
                }
                Some(Structure::Outer(o)) => row.damage_outer(unit, o, share, tick, events),
                _ => {}
            }
            if let Some(id) = item {
                for k in 0..row.equipment.len() {
                    if row.equipment[k].zone != Some(id) {
                        continue;
                    }
                    if damage_item(row, unit, k, share, tick, events)
                        && let Some(s) = row.equipment[k].system
                        && !systems.contains(&s)
                    {
                        systems.push(s);
                    }
                }
            }
        }
        report_systems(row, unit, &systems, tick, events);
    }
    events.push(SimEvent {
        tick: state.tick,
        kind: SimEventKind::Damaged {
            unit,
            integrity: state.damage.integrity(unit),
        },
    });
}
