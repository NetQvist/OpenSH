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
    /// A blast (a warhead, charge, mine or cargo going off), not a collision: it acts on a
    /// ship's flotation zones ([`super::flotation`]).
    pub(super) blast: bool,
    /// A magnetic pistol fired the warhead under her keel.
    pub(super) under_keel: bool,
    /// The blast's own damage record, where it has one (a depth charge, mine or bomb): how
    /// it reaches a ship's flotation zones and the effect it brings to them. A blast on a
    /// boat always carries one: a torpedo's warhead the set's torpedo record, any other
    /// blast without a record [`super::apply::plain_burst`].
    pub(super) burst: Option<super::flotation::Burst>,
    /// The zone type (`Zones.cfg` id) the shooter aimed at, if any: a blast inside a box of
    /// that zone hits it squarely ([`super::flotation::FloatPlan::square_hit`]). No weapon
    /// aims at a zone yet.
    pub(super) aimed: Option<u32>,
}

impl Hit {
    /// A plain hit of `charge` at `position`: no contact, shock, keel load or blast (a
    /// collision as it is; the other kinds set what they are on top).
    pub(super) fn plain(unit: UnitId, position: DVec3, charge: f64) -> Self {
        Self {
            unit,
            position,
            charge,
            contact: false,
            shock: false,
            keel: 0.0,
            blast: false,
            under_keel: false,
            burst: None,
            aimed: None,
        }
    }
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
            // A warhead fired under the keel does more than one on the side only by where
            // it goes off: the zones it reaches (`flotation`).
            let under_keel = now().any(|k| {
                matches!(k, SimEventKind::TorpedoUnderKeel { torpedo: t, target: u }
                    if t == torpedo && u == target)
            });
            let charge = matched.map_or(warhead, |i| explosions[i].1);
            if let Some(i) = matched {
                spared.push((i, *target));
            }
            // A boat takes the warhead by the set's torpedo record (its reach, its `AP`)
            // at her rooms' distances (`boat_blast`); a ship by her flotation zones.
            let boat = state
                .damage
                .rows
                .get(target.index())
                .and_then(|r| r.hull)
                .is_some_and(|h| h.submarine);
            let scale = state.damage.scale;
            hits.push(Hit {
                contact: true,
                blast: true,
                under_keel,
                burst: boat.then(|| super::flotation::Burst {
                    reach: scale.torpedo_reach,
                    effect: scale.effect(charge),
                }),
                ..Hit::plain(*target, *position, charge)
            });
        }
    }
    // Depth charges: their damage comes from the charge's damage record and the rolled
    // effect (`asw::Detonation`), never from the impulse of the `Explosion`.
    let detonations = state.asw.detonations();
    let scale = state.damage.scale;
    for (i, (position, strength)) in explosions.iter().enumerate() {
        let dc = shock_record(state, detonations, *position);
        let burst = blast_record(state, events, *position, *strength, dc);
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
                // A boat takes a blast with no record of its own by a plain one
                // (`plain_burst`).
                let burst = match burst {
                    None if hull.submarine => {
                        Some(super::apply::plain_burst(&scale, *strength, None))
                    }
                    b => b,
                };
                hits.push(Hit {
                    contact: distance <= CONTACT_RADIUS,
                    shock: dc.is_some(),
                    blast: true,
                    burst,
                    ..Hit::plain(id, *position, charge)
                });
            }
        }
    }
}

/// The own damage record of the blast at `position` this tick, as the flotation zones take
/// it: a depth charge's or mine's (`dc`, [`shock_record`]: its rolled effect), or a bomb's
/// that struck a hull there (the air library's contact-fused store of that `strength`: its
/// mean effect). `None` for a torpedo's warhead, a cargo going off or a store the library
/// does not tell apart.
#[allow(clippy::float_cmp)] // exact: records are copies of stored values, equal or not
pub(super) fn blast_record(
    state: &SimState,
    events: &[SimEvent],
    position: DVec3,
    strength: f64,
    dc: Option<(f64, crate::guns::data::AmmoDamage, f64)>,
) -> Option<super::flotation::Burst> {
    use super::flotation::{Burst, Reach};
    if let Some((effect, record, _)) = dc {
        return Reach::of(&record).map(|reach| Burst { reach, effect });
    }
    let bomb = events.iter().any(|e| {
        e.tick == state.tick
            && matches!(e.kind, SimEventKind::StoreHit { position: p, .. }
                if p.distance(position) <= 0.5)
    });
    if !bomb {
        return None;
    }
    let library = state.air.library.as_ref()?;
    let mut records = library
        .stores
        .values()
        .filter(|s| s.contact_fuse && s.charge.impulse == strength)
        .map(|s| s.damage.unwrap_or(s.charge.damage));
    let record = records.next()?;
    // Stores of the same strength but different records: no telling which fell.
    if records.any(|r| r != record) {
        return None;
    }
    Reach::of(&record).map(|reach| Burst {
        reach,
        effect: record.mean_effect(),
    })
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

/// Damage from a collision (`collision`): a non-explosive hit of `charge` at `position`
/// (hit points, and a ship's breach or a boat's rooms holed by a collision's small blast,
/// [`super::apply::apply_hit_into`]; no critical roll). Emits `Damaged`.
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
    let hit = Hit::plain(unit, position, charge);
    apply_hit_into(state, &hit, Stream::CollisionHit.salt() + salt, events);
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
pub(super) fn damage_item(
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
    Compartment,
    /// A zone outside it ([`OUTER_ZONES`] order: tower, casing, flak).
    Outer(usize),
}

/// A zone of a hull that a collision struck (`collision`): its `Zones.cfg` id (`None`: a
/// box of no zone), the centre of its box (mission frame) and the distance from the contact
/// point to the box's nearest point (m; the small blast's fall-off).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StruckZone {
    /// Zone id (`[Zones List]`).
    pub zone: Option<u32>,
    /// Box centre (mission frame).
    pub centre: DVec3,
    /// Distance from the contact point to the box (m; 0 inside it).
    pub distance: f64,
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
            None => equipment::host_index(loc).map(|_| Structure::Compartment),
        }
    });
    match (by_id, outer, item) {
        (Some(_), ..) => (Some(Structure::Compartment), None),
        (None, Some(o), _) => (Some(Structure::Outer(o)), None),
        (None, None, Some(id)) => (host, Some(id)),
        (None, None, None) => (
            boat_compartment(state, unit, z.centre).map(|_| Structure::Compartment),
            None,
        ),
    }
}

/// The blow a collision lands on a hull (`collision`, twoteam/behaviour_spec_two_team.md 6.18
/// (A)): the hull's figure, taken off its hit points against its armour bar, and the same
/// figure as a small blast at the contact point on its zones.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CollisionBlow {
    /// The hull's figure: energy lost × `Collision Factor` ÷ its own mass (J/kg × 10), its
    /// damage on the data's scale (a hull's `Hit_Points`, a zone's `HitPoints`), whole
    /// within [`COLLISION_BLAST_INNER`] of the contact point (6.18 (A), round 9: "the figure's
    /// unit").
    pub effect: f64,
    /// The scale on top of the figure (the packs' scale of the player's boat's collision
    /// damage, `Tuning::boat_collision_factor`; 1 otherwise).
    pub scale: f64,
    /// True for land, the sea bed and harbour works: the blow's armour piercing is the hull's
    /// own `ArmorLevel` + 1, drawn as any weapon's (6.18 (A), round 9). Between hulls the blow
    /// has no armour piercing.
    pub pierces: bool,
}

/// The armour piercing a collision's blow on `row`'s hull carries (twoteam/
/// behaviour_spec_two_team.md 6.18 (A), round 9): none between hulls; land's is the hull's
/// `ArmorLevel` + 1 × a factor drawn within ± the `Penetration Threshold` (`u`: 0..1).
pub(super) fn collision_piercing(row: &Row, pierces: bool, u: f64) -> f64 {
    if !pierces {
        return 0.0;
    }
    let level = (row.armour / row.penetration.factor.max(1e-9)).max(0.0);
    (level + 1.0) * (1.0 + row.penetration.threshold * (2.0 * u.clamp(0.0, 1.0) - 1.0))
}

/// The bar (data's scale) a blow of armour piercing `piercing` meets at an armour level
/// `level` with the armour factor `factor`: (level − piercing) × factor, none for an armour of
/// 0 or less or once the piercing reaches it (twoteam/behaviour_spec_two_team.md 6.5 (A),
/// "The bar for zones"; 6.18 (A), round 9).
pub(crate) fn armour_bar(level: Option<f64>, piercing: f64, factor: f64) -> f64 {
    match level {
        Some(l) if l > 0.0 => ((l - piercing.max(0.0)) * factor).max(0.0),
        _ => 0.0,
    }
}

/// Damage from a collision (`collision`, twoteam/behaviour_spec_two_team.md 6.18 (A), round 9)
/// at `position` (the contact point on this hull):
/// - The hull: the figure meets the hull's own armour bar ([`collision_piercing`],
///   [`armour_bar`]: between hulls `ArmorLevel` × 4 in full); a figure below it leaves the
///   hit points untouched, one at or above it is taken whole, × [`HULL_POINT_HIT_POINTS`]
///   (the hull's hit points being its `.zon` `Hit_Points` × that) × the blow's scale, with a
///   hole there when the point lies within 1 m of the sea ([`apply_hit_into`], no critical roll).
/// - A ship's zones take the figure as a small blast at the contact point: × the blast
///   fall-off ([`blast_fall`], [`COLLISION_BLAST_INNER`] 1 m, [`COLLISION_BLAST_OUTER`] 5 m)
///   by the distance to the nearest point of each zone's box, against each zone's own bar
///   (`fire::zone_bar`); the burn zones start their effects and fires by their damage and a
///   cargo box brought to whole explodes (`fire::collision_hit`; 6.6, 6.8 (A)); the keel
///   boxes it reaches load the keel ([`keel_collision`]).
/// - A boat's rooms take it the same way: each compartment by the distance to the nearest
///   point of its own box ([`compartment_distances`]), against its whole `HitPoints` (rooms
///   have `Armor Level` -1, no bar; 6.5 (A), round 9), holed as much when the contact lies
///   below the sea ([`BREACH_MAX_HEIGHT`]); the rooms' equipment with them. The zones outside
///   the pressure hull (tower, casing, flak) and the gear on them take it by the distance to
///   their own struck box (`struck`), against their own bars.
///
/// A hull already lost, and a boat without compartment spans, take [`collision_hit`].
#[allow(clippy::too_many_arguments)]
pub(crate) fn hull_collision_hit(
    state: &mut SimState,
    unit: UnitId,
    position: DVec3,
    blow: CollisionBlow,
    struck: &[StruckZone],
    salt: u64,
    events: &mut Vec<SimEvent>,
) {
    let i = unit.index();
    let charge = blow.effect.max(0.0) * HULL_POINT_HIT_POINTS * blow.scale.max(0.0);
    let Some(hull) = state.damage.rows[i].hull.filter(|_| charge > 0.0) else {
        return;
    };
    if !state.units[i].alive {
        collision_hit(state, unit, position, charge, salt, events);
        return;
    }
    let u = unit_random(
        state.seed,
        state.tick,
        unit,
        Stream::CollisionHit.salt() + HULL_BAR_SALT + salt,
    );
    let row = &state.damage.rows[i];
    let piercing = collision_piercing(row, blow.pierces, u);
    let factor = row.penetration.factor;
    let level = (row.armour > 0.0).then(|| row.armour / factor.max(1e-9));
    let hull_takes = blow.effect >= armour_bar(level, piercing, factor);
    let hit = Hit::plain(unit, position, charge);
    if !hull.submarine {
        if hull_takes {
            apply_hit_into(state, &hit, Stream::CollisionHit.salt() + salt, events);
        }
        let effect = blow.effect * blow.scale.max(0.0);
        crate::fire::collision_hit(state, unit, position, effect, piercing);
        keel_collision(state, unit, position, effect, piercing);
    } else {
        let body = state.bodies[i];
        let distances = {
            let row = &state.damage.rows[i];
            compartment_distances(&body, &hull.dims, &row.spans, position)
        };
        if !distances.iter().any(|d| d.is_finite()) {
            if hull_takes {
                collision_hit(state, unit, position, charge, salt, events);
            }
            return;
        }
        let severity = vulnerability(state, unit);
        let effect = blow.effect * blow.scale.max(0.0);
        let fall = |d: f64| effect * blast_fall(COLLISION_BLAST_INNER, COLLISION_BLAST_OUTER, d);
        // The zones outside the pressure hull and the gear on them, by their struck boxes.
        let targets: Vec<(Option<Structure>, Option<u32>, f64)> = struck
            .iter()
            .map(|z| {
                let (s, item) = struck_target(state, unit, z);
                (s, item, z.distance)
            })
            .collect();
        let tick = state.tick;
        let holes = position.y <= BREACH_MAX_HEIGHT;
        let row = &mut state.damage.rows[i];
        if hull_takes {
            row.damage += charge * severity;
        }
        for (c, &d) in distances.iter().enumerate() {
            let z = fall(d) * ZONE_HP_SCALE * severity;
            if !d.is_finite() || z <= 0.0 || c >= row.zone_damage.len() {
                continue;
            }
            let flooding = row.hole_inflow(c) > 0.0;
            compartment_hit(row, unit, c, z, 0.0, tick, events);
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
        let mut done: Vec<u32> = Vec::new();
        let mut systems: Vec<BoatSystem> = Vec::new();
        for (s, item, d) in targets {
            let b = fall(d);
            // The bar of the zone outside the pressure hull it lies on (none for a room).
            let bar = match s {
                Some(Structure::Outer(o)) => row
                    .outer
                    .get(o)
                    .copied()
                    .flatten()
                    .map_or(0.0, |z| armour_bar(z.armour, piercing, factor)),
                _ => 0.0,
            };
            if b <= 0.0 || b < bar {
                continue;
            }
            let amount = b * ZONE_HP_SCALE * severity;
            match (s, item) {
                // The gear outside the pressure hull (the rooms' own gear went with them):
                // one hit per item zone.
                (_, Some(id)) => {
                    if done.contains(&id) {
                        continue;
                    }
                    done.push(id);
                    for k in 0..row.equipment.len() {
                        if row.equipment[k].zone == Some(id)
                            && equipment::hull_index(row.equipment[k].location).is_none()
                            && damage_item(row, unit, k, amount, tick, events)
                            && let Some(s) = row.equipment[k].system
                            && !systems.contains(&s)
                        {
                            systems.push(s);
                        }
                    }
                }
                (Some(Structure::Outer(o)), None) => {
                    row.damage_outer(unit, o, amount, tick, events)
                }
                _ => {}
            }
        }
        report_systems(row, unit, &systems, tick, events);
        if row.damage >= hull.hit_points && !row.broken {
            row.broken = true;
            row.damage = row.damage.max(hull.hit_points);
            for c in 0..hull.compartments {
                row.inflow[c] += row.capacity[c] / BROKEN_FILL_TIME;
            }
        }
    }
    events.push(SimEvent {
        tick: state.tick,
        kind: SimEventKind::Damaged {
            unit,
            integrity: state.damage.integrity(unit),
        },
    });
}
