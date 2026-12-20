//! Shell hits: a ship's hull and flotation zones, a boat's rooms, holes at the waterline,
//! items and fire damage (part of [`super`]).

use super::*;

/// Share of a shell's charge one item inside a boat's compartment takes from a round that
/// bursts in the casing over it (through the item's armour). *Guess.*
pub const SHELL_INSIDE_ITEM: f64 = 0.1;

/// Salt of a ship shell's draws (square hit, armour bars) within the hit stream.
const SHIP_SHELL_SALT: u64 = 0x5348_454C;

/// Share of a shell's charge one exposed item takes (the bridge's and the guns' equipment
/// on the tower or the casing, struck directly). *Guess*, fitted to the observation (by an
/// agent playing the original stock game, 2026-12-12) of a boat shelled for ten minutes
/// at 900 m: the deck gun and the bridge items were damaged, not destroyed, and repaired.
pub const SHELL_EXPOSED_ITEM: f64 = 0.25;
/// Share of a shell's charge the one item inside a boat's compartment takes from a round
/// that strikes it at or below the water line. *Guess* (the compartment itself takes the
/// round's effect, `shell_compartment_damage`).
pub const SHELL_BELOW_WATER: f64 = 0.1;

/// The damage (charge units) a shell that passes the hull's armour by `share` does to the
/// boat compartment it strikes (the strip at the waterline or below): its effect on the
/// zone's `HitPoints` scale (*data*: the zones' `Multiplier` is 1 for every boat
/// compartment in all three sets and no other hole or flooding factor exists), so an
/// effect of 40 takes a fifth of a stock compartment (200 points).
pub(super) fn shell_compartment_damage(scale: &EffectScale, charge: f64, share: f64) -> f64 {
    share * scale.effect(charge) * ZONE_HP_SCALE
}
/// Height above a boat's waterline (m) under which a shell hit counts as at the waterline
/// (it can open the compartment to the sea, `shell_hole`). *Guess* (the plating at the
/// waterline, the swell's few decimetres).
pub const SHELL_WATERLINE_HOLE: f64 = 0.2;
/// Height above a boat's water line (m) below which a round reaches the pressure hull
/// (holes it and its compartment, as below the water). *Guess*, fitted (with the AI
/// guns' ranging, `guns::AI_RANGING_START`) to the observation of a stock merchant
/// shelling a surfaced boat at 900 m (by an agent playing the original stock game,
/// 2026-12-12): 10–17 % of the hull lost in ten minutes (was 0.5 m: 0–9 %).
pub const SHELL_WATERLINE_BAND: f64 = 0.8;

/// A direct shell hit (`guns`, `land`) of `charge` (the damage model's scale) and armour
/// piercing `penetration` (`AP`) with no reach beyond the box it strikes: [`shell_hit_record`]
/// with an outer radius of 0. `_hole_area` is not used: a ship's zones and a boat's rooms
/// are holed by the damage they take.
pub(crate) fn shell_hit(
    state: &mut SimState,
    unit: UnitId,
    position: DVec3,
    charge: f64,
    penetration: f64,
    _hole_area: f64,
    events: &mut Vec<SimEvent>,
) -> Option<crate::crew::Compartment> {
    let record = crate::guns::data::AmmoDamage {
        min_effect: 0.0,
        max_effect: 0.0,
        penetration,
        min_radius: 0.0,
        max_radius: 0.0,
    };
    shell_hit_record(state, unit, position, charge, &record, events)
}

/// A shell hit (`guns`, `land`): `charge` on the damage model's scale (the round's effect,
/// drawn between the record's `MinEF` and `MaxEF`, through the data's [`EffectScale`]),
/// `record` the round's own damage record (its `AP`: what armour it pierces; its
/// `MinRadius`/`MaxRadius`: how far it reaches beyond the box it strikes), no critical roll
/// on a boat and no girder rule.
///
/// A ship takes it as any explosive hit on her flotation zones ([`zoned_hit`]): the zones
/// within its reach by the blast fall-off ([`blast_fall`]) on their `HitPoints`, each held
/// off by its armour bar ([`hull_bar`]: (armour − `AP` × 1 ± the `Penetration Threshold`) ×
/// the `Armor Level Factor`), holed where they lie under the sea; her hull by the effect × 4
/// against her hit points, past her hull's own bar; a square hit on the zone it bursts in
/// ([`flotation::FloatPlan::square_hit`]). A round with no reach (a direct hit) strikes the
/// nearest of her hull's boxes only and opens no hole in it ([`flotation::strike`]). A ship
/// without zones takes the hull points alone.
///
/// A boat's round strikes one place ([`boat_shell_hit`]): at or below the water line band
/// the room it strikes and one item in it, the room holed by its damage there (the rooms'
/// hole rule, [`Row::hole_inflow`]); a round with an outer radius reaches the rooms whose
/// boxes lie within it by the blast fall-off, holed as much; one with none only the struck
/// room. Above the band the round bursts in the casing or the tower: one exposed item there
/// (the tower's bridge and flak items, the casing's deck gun) takes [`SHELL_EXPOSED_ITEM`]
/// of the charge, or one item inside [`SHELL_INSIDE_ITEM`]; a round on the tower, the deck
/// casing or the flak also damages that zone's own structure ([`boat_shell_hit`]). Emits
/// `Damaged`. Returns the boat's location the round struck, where the men there are hit by
/// the damage (`crew::Crew::hit_by_damage`): the zone outside the pressure hull, or the
/// compartment a round through the hull burst in; `None` otherwise (ships, a round the
/// hull's armour held off).
pub fn shell_hit_record(
    state: &mut SimState,
    unit: UnitId,
    position: DVec3,
    charge: f64,
    record: &crate::guns::data::AmmoDamage,
    events: &mut Vec<SimEvent>,
) -> Option<crate::crew::Compartment> {
    let penetration = record.penetration;
    let i = unit.index();
    if !state.units.get(i).is_some_and(|u| u.alive) || charge <= 0.0 {
        return None;
    }
    let hull = state.damage.rows[i].hull?;
    let mut struck = None;
    // The player's boat with "Realistic vulnerability" takes more ([`vulnerability`]).
    let charge = charge * vulnerability(state, unit);
    // Shells start no fires on a boat (*guess*: none in the observed ten minutes of
    // shelling; a boat carries little that burns above the pressure hull).
    if !hull.submarine {
        crate::fire::hit(state, unit, position, charge);
    }
    let tick = state.tick;
    let body = state.bodies[i];
    let (_, along, _) = hull_relation(&body, &hull.dims, position);
    if hull.ship.is_some() && state.damage.rows[i].flood.is_some() {
        ship_shell_hit(state, unit, position, charge, record);
    } else {
        struck = pressure_hull_hit(
            state,
            ShellShot {
                unit,
                position,
                charge,
                penetration,
                reach: [record.min_radius, record.max_radius],
                along,
                tick,
                body,
                hull,
            },
            events,
        );
    }
    events.push(SimEvent {
        tick,
        kind: SimEventKind::Damaged {
            unit,
            integrity: state.damage.integrity(unit),
        },
    });
    struck
}

/// [`shell_hit_record`] on a ship: by her flotation zones where she has them, else on her
/// hull's hit points alone (the effect × 4 past her hull's armour bar).
fn ship_shell_hit(
    state: &mut SimState,
    unit: UnitId,
    position: DVec3,
    charge: f64,
    record: &crate::guns::data::AmmoDamage,
) {
    let i = unit.index();
    let body = state.bodies[i];
    let effect = state.damage.scale.effect(charge);
    let piercing = record.penetration.max(0.0);
    let salt = SHIP_SHELL_SALT ^ position.x.to_bits() ^ position.z.to_bits().rotate_left(21);
    let reach = flotation::Reach::of(record).unwrap_or(flotation::Reach {
        inner: 0.0,
        outer: 0.0,
        piercing,
    });
    let zoned = state.damage.rows[i]
        .flood
        .as_ref()
        .is_some_and(ship::Flood::zoned);
    match state.damage.keel.plan(unit).filter(|_| zoned) {
        Some(plan) => {
            // A direct hit bursts on the nearest of her hull's boxes.
            let mut at = position;
            if reach.outer <= 0.0 {
                let local = crate::fire::model_position(&body, position);
                if let Some(b) = plan
                    .boxes
                    .iter()
                    .filter(|b| b.afloat)
                    .min_by(|a, b| a.distance(local).total_cmp(&b.distance(local)))
                {
                    at = crate::fire::world_position(&body, b.nearest(local));
                }
            }
            let hit = Hit {
                blast: true,
                burst: Some(flotation::Burst { reach, effect }),
                ..Hit::plain(unit, at, charge)
            };
            zoned_hit(state, &hit, &plan, charge, salt);
        }
        None => {
            let u = unit_random(
                state.seed,
                state.tick,
                unit,
                Stream::HitKeel.salt().wrapping_add(salt),
            );
            let row = &mut state.damage.rows[i];
            let level = row.armour / row.penetration.factor.max(1e-9);
            if row.armour <= 0.0 || effect >= hull_bar(level, piercing, &row.penetration, u) {
                row.damage += effect * HULL_POINT_HIT_POINTS;
            }
        }
    }
}

/// One shell for [`pressure_hull_hit`]: the round (`position`, effective `charge`,
/// `penetration`, its record's inner and outer radius `reach`), where it struck the hull
/// (`along`) and the hull.
#[derive(Clone, Copy)]
struct ShellShot {
    unit: UnitId,
    position: DVec3,
    charge: f64,
    penetration: f64,
    reach: [f64; 2],
    along: f64,
    tick: Tick,
    body: Body,
    hull: Hull,
}

/// [`shell_hit_record`] on a boat: the hull's wear, the rooms and items
/// ([`boat_shell_hit`], [`shell_reach`]), their holes, a broken hull. Returns the boat's
/// location the round struck.
fn pressure_hull_hit(
    state: &mut SimState,
    shot: ShellShot,
    events: &mut Vec<SimEvent>,
) -> Option<crate::crew::Compartment> {
    let ShellShot {
        unit,
        position,
        charge,
        penetration,
        reach,
        along,
        tick,
        body,
        hull,
    } = shot;
    let i = unit.index();
    let mut struck = None;
    // A boat's hull worn to its hit points by shells is holed beyond saving: every
    // compartment floods (below, as a broken hull).
    // How much of a shell gets through a boat's hull: its penetration against the
    // hull's armour × the factor, the equipment rule (`equipment::Penetration::share`;
    // *data*: the round's `AmmoDamageInfo` `AP`, the hull's `ColisionableObject`
    // `ArmorLevel`, `Zones.cfg` "armour compared with the projectile's penetration",
    // `Armor Level Factor` 4, `Penetration Threshold` 0.2). Stock VIIC 25 × 4 = 100:
    // 20 mm (AP 9) nothing, the 4.7-inch (25) a quarter, the 8-inch (50) half; the
    // packs' 10 × 4 = 40. Short of the threshold only what stands outside the pressure
    // hull is hurt (the observer, 2026-12-12; 2026-12-13: stock shore batteries hurt the
    // hull, which the damage effect against 100 never allowed).
    let share = state.damage.hull_share(unit, penetration);
    let scale = state.damage.scale;
    let row = &mut state.damage.rows[i];
    let pierced = share > 0.0;
    // A hit on the tower or the deck casing hurts the gear and the men there, not the
    // hull: only a round in the strip of upper hull at the waterline
    // (`SHELL_WATERLINE_BAND`) or below lands in a hull compartment (the observer,
    // 2026-12-13: hull integrity falls only when a round that passes the armour lands
    // in a hull compartment).
    let in_hull = position.y < SHELL_WATERLINE_BAND;
    if pierced && hull.submarine && in_hull {
        // On the data's scale: the round's effect × its share against the hull's points
        // (`HULL_POINT_HIT_POINTS`).
        row.damage += share * scale.effect(charge) * HULL_POINT_HIT_POINTS;
    }
    let c = row
        .compartment_at(along)
        .unwrap_or_else(|| compartment_along(&hull, along));
    if hull.submarine {
        let roll = unit_random(
            state.seed,
            tick,
            unit,
            Stream::BoatShellHit.salt()
                ^ position.x.to_bits()
                ^ position.z.to_bits().rotate_left(21),
        );
        let row = &mut state.damage.rows[i];
        let shell = BoatShell {
            c,
            along,
            height: position.y,
            charge,
            share,
            penetration,
            roll,
            scale: state.damage.scale,
        };
        struck = boat_shell_hit(row, unit, shell, tick, events).or_else(|| {
            (pierced && in_hull)
                .then(|| equipment::location_of_hull(c))
                .flatten()
        });
    }
    let row = &mut state.damage.rows[i];
    let waterline = position.y < SHELL_WATERLINE_HOLE;
    // A hole by the zones' flooding rule ([`shell_hole`]).
    let opened = hull.submarine
        && pierced
        && waterline
        && shell_hole(row, c, shell_compartment_damage(&scale, charge, share));
    if hull.submarine && pierced && in_hull {
        let reached = ShellReach {
            struck: c,
            effect: share * scale.effect(charge),
            reach,
            holes: waterline,
        };
        shell_reach(row, unit, &hull, &body, position, reached, tick, events);
    }
    if opened {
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
    struck
}

/// Index of the compartment (stern first) `along` metres forward of midships.
pub(super) fn compartment_along(hull: &Hull, along: f64) -> usize {
    let seg = hull.dims.length / hull.compartments as f64;
    (((along + hull.dims.length / 2.0) / seg).floor() as isize)
        .clamp(0, hull.compartments as isize - 1) as usize
}

/// A round's reach beyond the room it struck ([`shell_reach`]): the struck room, the
/// round's effect through the hull's armour (data scale), its record's inner and outer radius
/// and whether it holes what it damages (at the waterline or below).
#[derive(Debug, Clone, Copy)]
struct ShellReach {
    struck: usize,
    effect: f64,
    reach: [f64; 2],
    holes: bool,
}

/// The boat rooms other than the struck one whose boxes lie within the round's outer radius
/// ([`compartment_distances`]) take its effect × the blast fall-off ([`blast_fall`]) on their
/// `HitPoints` scale, holed as much when the round struck at the waterline; a direct hit (an
/// outer radius of 0) reaches none of them.
#[allow(clippy::too_many_arguments)]
fn shell_reach(
    row: &mut Row,
    unit: UnitId,
    hull: &Hull,
    body: &Body,
    position: DVec3,
    shot: ShellReach,
    tick: Tick,
    events: &mut Vec<SimEvent>,
) {
    let [inner, outer] = shot.reach;
    if outer <= 0.0 || shot.effect <= 0.0 {
        return;
    }
    let distances = compartment_distances(body, &hull.dims, &row.spans, position);
    for (c, &d) in distances.iter().enumerate() {
        if c == shot.struck || !d.is_finite() || c >= row.zone_damage.len() {
            continue;
        }
        let z = shot.effect * blast_fall(inner, outer, d) * ZONE_HP_SCALE;
        if z <= 0.0 {
            continue;
        }
        let was = row.zone_damage[c];
        row.zone_damage[c] += z;
        report_compartment(row, unit, c, was, tick, events);
        row.wreck(unit, c, was, tick, events);
        if shot.holes && shell_hole(row, c, z) {
            events.push(SimEvent {
                tick,
                kind: SimEventKind::Leak {
                    unit,
                    compartment: c as u8,
                },
            });
        }
    }
}

/// The pressure-hull compartment (stern first) of a boat under `position` (mission frame),
/// `None` for other units.
pub(crate) fn boat_compartment(state: &SimState, unit: UnitId, position: DVec3) -> Option<usize> {
    let row = state.damage.rows.get(unit.index())?;
    let hull = row.hull?;
    if !hull.submarine {
        return None;
    }
    let (_, along, _) = hull_relation(&state.bodies[unit.index()], &hull.dims, position);
    row.compartment_at(along)
}

/// A shell hit at the waterline on boat compartment `c` (the observer, 2026-12-13): the
/// compartment damage it did (`structure`, charge units) adds to the compartment's
/// waterline damage, its hole ([`Row::open_to_sea`], shared with the depth-charge shock;
/// hits higher up never add to it); water comes in by the zones' rule
/// ([`Row::hole_inflow`]: once the waterline damage's share passes `Critic Flotation`, at
/// that share × the volume / `FloodingTime`; a wrecked compartment floods anyway). True
/// when water starts coming in.
pub(super) fn shell_hole(row: &mut Row, c: usize, structure: f64) -> bool {
    if c >= row.zone_damage.len() {
        return false;
    }
    let before = row.hole_inflow(c) > 0.0;
    row.open_to_sea(c, structure);
    !before && row.hole_inflow(c) > 0.0
}

/// Damage `inside` (charge units) to boat compartment `c` and the equipment in it, and
/// `outside` to the equipment of the locations over it (bridge, guns:
/// [`equipment::host_index`]); destroys the compartment past its hit points (it floods in
/// its flooding time). `SystemDamaged` once per aggregate system hit, `EquipmentDamaged`
/// when an item's status changes.
pub(super) fn compartment_hit(
    row: &mut Row,
    unit: UnitId,
    c: usize,
    inside: f64,
    outside: f64,
    tick: Tick,
    events: &mut Vec<SimEvent>,
) {
    if c >= row.zone_damage.len() {
        return;
    }
    let was = row.zone_damage[c];
    row.zone_damage[c] += inside;
    report_compartment(row, unit, c, was, tick, events);
    let zone = *row.zone(c);
    // The men inside are hit for the share of the room's hit points it lost (a room
    // wrecked from whole costs 1 share; nothing more once it is destroyed).
    if let Some(slot) = row.crew_share.get_mut(c) {
        let total = zone.hit_points * ZONE_HP_SCALE;
        if total > 0.0 {
            *slot += (row.zone_damage[c].min(total) - was.min(total)) / total;
        }
    }
    row.wreck(unit, c, was, tick, events);
    // The zones outside the pressure hull over it (tower, casing, flak) take the outside
    // share on their own structure, as their gear does.
    for o in 0..row.outer.len() {
        if row.outer_host(o) == Some(c) {
            row.damage_outer(unit, o, outside, tick, events);
        }
    }
    let mut hit_systems: Vec<BoatSystem> = Vec::new();
    for k in 0..row.equipment.len() {
        let loc = row.equipment[k].location;
        if equipment::host_index(loc) != Some(c) || row.item_destroyed[k] {
            continue;
        }
        let e = if equipment::hull_index(loc).is_some() {
            inside
        } else {
            outside
        };
        let cap = row.equipment[k].hit_points * ZONE_HP_SCALE;
        if e <= 0.0 || row.item_damage[k] >= cap {
            continue;
        }
        row.item_damage[k] = (row.item_damage[k] + e).min(cap);
        if row.item_damage[k] >= cap && row.equipment[k].destructible {
            row.item_destroyed[k] = true;
        }
        if let Some(s) = row.equipment[k].system
            && !hit_systems.contains(&s)
        {
            hit_systems.push(s);
        }
        report_item(row, unit, k, tick, events);
    }
    for system in hit_systems {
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

/// One shell on a boat for [`boat_shell_hit`]: compartment `c`, `along` (metres forward
/// of midships), `height` above the sea, effective `charge`, the `share` through the
/// hull's armour (0: none), the round's `penetration` (`AP`), the item `roll` and the
/// data's effect `scale`.
#[derive(Debug, Clone, Copy)]
pub(super) struct BoatShell {
    c: usize,
    along: f64,
    height: f64,
    charge: f64,
    share: f64,
    penetration: f64,
    roll: f64,
    scale: EffectScale,
}

/// Metres beyond the ends of the deck casing's `.zon` box a round on the casing still
/// counts as on the casing zone (the box covers the gun's platform only). *Guess.*
pub const CASING_REACH: f64 = 2.0;

/// Whether a round on the casing (not the tower, above the hull's waterline band) at
/// `along` over compartment `c` strikes the deck-casing zone: inside its `.zon` box
/// (± [`CASING_REACH`]); without a box, over the compartment under it.
fn on_casing_zone(row: &Row, c: usize, along: f64) -> bool {
    const CASING: usize = 1;
    if row.outer[CASING].is_none() {
        return false;
    }
    match row.outer_spans[CASING] {
        Some([lo, hi]) => along >= lo - CASING_REACH && along <= hi + CASING_REACH,
        None => row.outer_host(CASING) == Some(c),
    }
}

/// One shell on boat compartment `c` (see [`shell_hit`]) at `height` above the sea:
/// the structure share and one item, picked by `roll` (0..1) among the places the round
/// can reach: on the tower (above the casing) the bridge and flak items, on the casing
/// the deck gun and the snorkel where the casing zone is ([`on_casing_zone`]) and the
/// items inside, below the water the items inside. A round on the tower or the casing
/// damages that zone's structure too (the zone of the item it struck: the tower, or the
/// flak for a flak gun; *data*: the items' zones are children of these, `Father`): its
/// effect × the share of its `AP` that gets through the zone's `Armor Level`
/// ([`equipment::Penetration::share`]; stock tower 15 × 4: the 4.7-inch's 25 gets 0.42
/// through, 20 mm nothing; the casing's and the flak's 1 × 4 let everything through),
/// against the zone's hit points. Returns the outer location struck.
pub(super) fn boat_shell_hit(
    row: &mut Row,
    unit: UnitId,
    shell: BoatShell,
    tick: Tick,
    events: &mut Vec<SimEvent>,
) -> Option<crate::crew::Compartment> {
    use crate::crew::Compartment;
    let BoatShell {
        c,
        along,
        height,
        charge,
        share,
        penetration,
        roll,
        scale,
    } = shell;
    // `share`: what gets through the hull's armour (0: nothing).
    let pierced = share > 0.0;
    if c >= row.zone_damage.len() {
        return None;
    }
    // Rounds at or near the water line reach the pressure hull (`SHELL_WATERLINE_BAND`).
    let below = height < SHELL_WATERLINE_BAND;
    let tower = height > crate::guns::BOAT_DECK;
    let exposed = |loc: Compartment| {
        matches!(
            loc,
            Compartment::Bridge | Compartment::Flak | Compartment::DeckGun
        )
    };
    // What stands on the casing itself: the deck gun. The bridge's and the flak's gear sit
    // on the tower, out of reach of a round striking the casing or the hull's side under
    // it (the observation of a stock merchant shelling a surfaced boat, by an agent
    // playing the original stock game: the reports were mostly rooms and their machinery).
    let casing_zone = !tower && !below && on_casing_zone(row, c, along);
    let picked = shell_pick(row, c, tower, pierced, below, casing_zone, roll);
    // The outer zone the round struck: on the tower the tower's or, for a flak gun, the
    // flak's; on the casing the casing's.
    let struck = if tower {
        let at = picked
            .map(|k| row.equipment[k].location)
            .filter(|&l| l == Compartment::Flak && row.outer[2].is_some())
            .unwrap_or(Compartment::Bridge);
        equipment::outer_index(at).filter(|&o| row.outer[o].is_some())
    } else if casing_zone {
        Some(1)
    } else {
        None
    };
    if let Some(o) = struck
        && let Some(z) = row.outer[o]
    {
        let through = row.penetration.share(z.armour, penetration);
        row.damage_outer(
            unit,
            o,
            through * scale.effect(charge) * ZONE_HP_SCALE,
            tick,
            events,
        );
    }
    let struck = struck.map(|o| OUTER_ZONES[o].location);
    // Structure: the pressure hull under the burst; a tower hit leaves it whole (the
    // observer, 2026-12-13).
    let was = row.zone_damage[c];
    if pierced && below {
        row.zone_damage[c] += shell_compartment_damage(&scale, charge, share);
        report_compartment(row, unit, c, was, tick, events);
    }
    // Otherwise the pressure hull holds, or the round burst on the tower or the casing:
    // no structure damage (the observer, 2026-12-13).
    row.wreck(unit, c, was, tick, events);
    let Some(k) = picked else {
        return struck;
    };
    let amount = if below {
        charge * SHELL_BELOW_WATER
    } else if exposed(row.equipment[k].location) {
        charge * SHELL_EXPOSED_ITEM
    } else {
        charge * SHELL_INSIDE_ITEM
    };
    // The item's own armour (the zone's `Armor Level`) holds off light rounds.
    let effect = scale.effect(charge);
    let amount = amount * row.penetration.share(row.equipment[k].armour, effect);
    if amount <= 0.0 {
        return struck;
    }
    shell_item(row, unit, k, amount, tick, events);
    struck
}

/// A round striking the raised mast of a dived boat's periscope `slot` (its equipment slot;
/// `guns`): the periscope alone takes [`SHELL_EXPOSED_ITEM`] of the charge, as an exposed
/// item on the tower does, held off by its own armour (the zone's `Armor Level`, *data*);
/// the mast stands clear of the hull, so nothing else is hurt. Emits `Damaged` when it
/// takes damage.
pub(crate) fn mast_hit(
    state: &mut SimState,
    unit: UnitId,
    slot: u16,
    charge: f64,
    events: &mut Vec<SimEvent>,
) {
    let i = unit.index();
    if !state.units.get(i).is_some_and(|u| u.alive) || charge <= 0.0 {
        return;
    }
    let charge = charge * vulnerability(state, unit);
    let (tick, scale) = (state.tick, state.damage.scale);
    let row = &mut state.damage.rows[i];
    let Some(k) = row.equipment.iter().position(|e| e.slot == slot) else {
        return;
    };
    let amount = charge
        * SHELL_EXPOSED_ITEM
        * row
            .penetration
            .share(row.equipment[k].armour, scale.effect(charge));
    if amount <= 0.0 {
        return;
    }
    shell_item(row, unit, k, amount, tick, events);
    events.push(SimEvent {
        tick,
        kind: SimEventKind::Damaged {
            unit,
            integrity: state.damage.integrity(unit),
        },
    });
}

/// The item a shell on boat compartment `c` strikes, picked by `roll` among those it can
/// reach (a step of [`boat_shell_hit`]).
fn shell_pick(
    row: &Row,
    c: usize,
    tower: bool,
    pierced: bool,
    below: bool,
    casing_zone: bool,
    roll: f64,
) -> Option<usize> {
    use crate::crew::Compartment;
    let on_casing = |loc: Compartment| loc == Compartment::DeckGun && casing_zone;
    let candidates: Vec<usize> = (0..row.equipment.len())
        .filter(|&k| !row.item_destroyed[k])
        .filter(|&k| {
            let loc = row.equipment[k].location;
            if tower {
                matches!(loc, Compartment::Bridge | Compartment::Flak)
            } else if !pierced {
                // Short of the armour: only what stands on the casing.
                on_casing(loc)
            } else if below {
                equipment::hull_index(loc) == Some(c)
            } else {
                on_casing(loc) || equipment::hull_index(loc) == Some(c)
            }
        })
        .collect();
    (!candidates.is_empty())
        .then(|| candidates[((roll * candidates.len() as f64) as usize).min(candidates.len() - 1)])
}

/// Shell damage `amount` to item `k` and its reports (a step of [`boat_shell_hit`]).
fn shell_item(
    row: &mut Row,
    unit: UnitId,
    k: usize,
    amount: f64,
    tick: Tick,
    events: &mut Vec<SimEvent>,
) {
    let cap = row.equipment[k].hit_points * ZONE_HP_SCALE;
    row.item_damage[k] = (row.item_damage[k] + amount).min(cap);
    if row.item_damage[k] >= cap && row.equipment[k].destructible {
        row.item_destroyed[k] = true;
    }
    report_item(row, unit, k, tick, events);
    if let Some(system) = row.equipment[k].system {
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

/// `CompartmentDamaged` when boat compartment `c`'s structure, whole at `was`, took
/// damage (not once it is destroyed: `CompartmentDestroyed` says that).
pub(super) fn report_compartment(
    row: &Row,
    unit: UnitId,
    c: usize,
    was: f64,
    tick: Tick,
    events: &mut Vec<SimEvent>,
) {
    if was <= 0.0 && row.zone_damage[c] > 0.0 && !row.destroyed[c] {
        events.push(SimEvent {
            tick,
            kind: SimEventKind::CompartmentDamaged {
                unit,
                compartment: c as u8,
            },
        });
    }
}

/// Reports a change of item `k`'s status: `EquipmentDamaged` when it got worse,
/// `EquipmentRepaired` when it is whole again.
pub(super) fn report_item(
    row: &mut Row,
    unit: UnitId,
    k: usize,
    tick: Tick,
    events: &mut Vec<SimEvent>,
) {
    let health =
        (1.0 - row.item_damage[k] / (row.equipment[k].hit_points * ZONE_HP_SCALE)).clamp(0.0, 1.0);
    let status = SystemStatus::of(health, row.item_destroyed[k]);
    let last = row.item_status[k];
    if status == last {
        return;
    }
    row.item_status[k] = status;
    let slot = row.equipment[k].slot;
    let kind = if status > last {
        SimEventKind::EquipmentDamaged {
            unit,
            slot,
            status,
            health,
        }
    } else if status == SystemStatus::Functional {
        SimEventKind::EquipmentRepaired { unit, slot }
    } else {
        return;
    };
    events.push(SimEvent { tick, kind });
}

/// Damage from a fire (`fire`): `amount` charge units against the hull (a ship's in hull
/// points by the data's scale, [`ship_points`]), and for a boat compartment `compartment`
/// also against that compartment and its systems. A boat's hull past its hit points breaks
/// as under explosions; a ship's hit points spent, she dies (`flooding::flood`). Live units
/// only. `_along` (metres forward of midships) is where the fire burns.
pub(crate) fn fire_damage(
    state: &mut SimState,
    unit: UnitId,
    amount: f64,
    _along: f64,
    compartment: Option<usize>,
    events: &mut Vec<SimEvent>,
) {
    let i = unit.index();
    if !state.units.get(i).is_some_and(|u| u.alive) || amount <= 0.0 {
        return;
    }
    let tick = state.tick;
    let scale = state.damage.scale;
    let row = &mut state.damage.rows[i];
    let Some(hull) = row.hull else { return };
    if !hull.submarine {
        row.damage += ship_points(&scale, amount);
        return;
    }
    if let Some(c) = compartment {
        let c = row.nearest_present(c);
        compartment_hit(row, unit, c, amount, 0.0, tick, events);
    }
    row.damage += amount;
    if row.damage >= hull.hit_points && !row.broken {
        row.broken = true;
        row.damage = hull.hit_points;
        for k in 0..hull.compartments {
            row.inflow[k] += row.capacity[k] / BROKEN_FILL_TIME;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crew::Compartment;

    fn boat() -> Row {
        let dims = HullProfile {
            length: 67.0,
            beam: 6.2,
            draft: 4.7,
            height: 9.6,
            displacement: 770.0,
        };
        let mut row = Row::new(Some(Hull::new(dims, None)), None);
        // The stock VIIC's casing box over the forward deck (7.3–12 m forward).
        row.outer_spans[1] = Some([7.3, 12.0]);
        row
    }

    fn shell(c: usize, along: f64, height: f64, penetration: f64) -> BoatShell {
        BoatShell {
            c,
            along,
            height,
            charge: EffectScale::default().charge(20.0),
            share: 0.0,
            penetration,
            roll: 0.0,
            scale: EffectScale::default(),
        }
    }

    fn located(events: &[SimEvent]) -> Vec<u8> {
        events
            .iter()
            .filter_map(|e| match e.kind {
                SimEventKind::CompartmentDamaged { compartment, .. } => Some(compartment),
                _ => None,
            })
            .collect()
    }

    /// A round on the tower damages the tower's structure through its armour (stock 15 × 4:
    /// AP 25 gets 0.42 through, 20 mm's 9 nothing); on the casing over the gun's box the
    /// casing's (armour 1); on the casing aft of it neither.
    #[test]
    fn rounds_damage_the_zone_they_strike() {
        let mut row = boat();
        let mut events = Vec::new();
        let at = boat_shell_hit(
            &mut row,
            UnitId(0),
            shell(4, 0.0, 3.0, 25.0),
            Tick(1),
            &mut events,
        );
        assert_eq!(at, Some(Compartment::Bridge));
        let tower = row.outer_share(0);
        let full = EffectScale::default().effect(EffectScale::default().charge(20.0)) / 200.0;
        assert!((tower - 25.0 / 60.0 * full).abs() < 1e-9, "{tower} {full}");
        assert_eq!(located(&events), [8]);
        // 20 mm glances off the tower.
        let mut light = boat();
        boat_shell_hit(
            &mut light,
            UnitId(0),
            shell(4, 0.0, 3.0, 9.0),
            Tick(1),
            &mut Vec::new(),
        );
        assert_eq!(light.outer_share(0), 0.0);
        // The casing over the gun: everything gets through its armour of 1.
        let mut events = Vec::new();
        let at = boat_shell_hit(
            &mut row,
            UnitId(0),
            shell(6, 9.0, 1.0, 9.0),
            Tick(2),
            &mut events,
        );
        assert_eq!(at, Some(Compartment::DeckGun));
        assert!((row.outer_share(1) - full).abs() < 1e-9);
        assert_eq!(located(&events), [9]);
        // The casing aft of the box is no zone of its own.
        let at = boat_shell_hit(
            &mut row,
            UnitId(0),
            shell(2, -10.0, 1.0, 9.0),
            Tick(3),
            &mut Vec::new(),
        );
        assert_eq!(at, None);
        // A boat without a casing (the Type II's) takes nothing there.
        let mut ii = boat();
        ii.outer[1] = None;
        let at = boat_shell_hit(
            &mut ii,
            UnitId(0),
            shell(6, 9.0, 1.0, 9.0),
            Tick(2),
            &mut Vec::new(),
        );
        assert_eq!((at, ii.outer_share(1)), (None, 0.0));
    }

    /// A depth-charge shock's outside share reaches the zones over the compartment hit
    /// (the tower and the flak over the control room) and stops at their hit points.
    #[test]
    fn a_shock_reaches_the_zones_over_the_compartment() {
        let mut row = boat();
        let mut events = Vec::new();
        let control = 4;
        compartment_hit(
            &mut row,
            UnitId(0),
            control,
            10.0,
            1.0e6,
            Tick(1),
            &mut events,
        );
        assert_eq!(row.outer_share(0), 1.0);
        assert_eq!(row.outer_share(2), 1.0);
        assert_eq!(row.outer_share(1), 0.0);
        let mut at = located(&events);
        at.sort_unstable();
        assert_eq!(at, [4, 8, 10]);
    }
}
