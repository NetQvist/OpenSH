//! Fires starting: broken out by hits, cargo and fuel lit in a zone, oil spilled.

use super::*;

/// Cargo explosion strength factor of ammunition (twoteam/behaviour_spec_two_team.md 6.8 (A)).
const AMMO_FACTOR: f64 = 2.0;
/// Cargo explosion strength factor of fuel and custom cargo (6.8 (A)).
const FUEL_FACTOR: f64 = 1.0;
/// Lowest and highest share of the strength the spread draws (6.8 (A): 60-140 %).
const SPREAD_MIN: f64 = 0.6;
const SPREAD_MAX: f64 = 1.4;
/// The effect of a zone whose data has no explosion line (6.8 (A)).
const FALLBACK_EFFECT: &str = "#Splinter_explosion";

/// A ship's keel broke at model-space `at` (`damage::keel`): the burn zones within
/// [`damage::keel::BREAK_FIRE_REACH`] of the break go up at once at
/// [`damage::keel::BREAK_FIRE_INTENSITY`] (observed 2026-12-12: smoke and fire on the
/// break of a C2 within 2 s). Zones holding fuel (bunkers, oil cargo) burn as oil fires,
/// the rest big; a ship with any fuel zone spills burning oil on the sea at the break
/// (*guess*, fitted to the same observation: a fire on the water beside the sinking
/// sections that outlasted them, under a column of black smoke).
pub(crate) fn break_fires(state: &mut SimState, id: UnitId, at: DVec3) {
    let i = id.index();
    let Some(body) = state.bodies.get(i).copied() else {
        return;
    };
    let cargo = state.units[i].cargo;
    // A zone burns at the break only by its own fire lines or by what it holds: a `Custom`
    // hold without mission cargo has neither (6.8 (A), round 5).
    let zones: Vec<(usize, Holds, bool)> = state
        .fire
        .zones(id)
        .iter()
        .enumerate()
        .map(|(k, z)| {
            let what = holds(z, cargo);
            let burns = z.fire.is_some() || what != Holds::Nothing;
            let near = burns && z.distance(at) <= damage::keel::BREAK_FIRE_REACH;
            (k, what, near)
        })
        .collect();
    let mut fuel = false;
    for (k, what, near) in zones {
        let oil = matches!(what, Holds::Oil | Holds::Bunker);
        fuel |= oil;
        if near {
            let fire = if oil { FireKind::Oil } else { FireKind::Big };
            state
                .fire
                .ignite_at(id, k, fire, damage::keel::BREAK_FIRE_INTENSITY);
        }
    }
    // The broken hull tears her fuel spaces open: oil pours out at the break and the
    // fires there light it.
    if fuel {
        spill(state, id, world_position(&body, at));
    }
}

pub(super) fn new_fire(kind: FireKind, fuel: f64) -> Fire {
    Fire {
        kind,
        intensity: START_INTENSITY[kind.index()],
        fuel,
        floor: 0.0,
    }
}

/// A hit of `charge` (the damage model's units, after its distance falloff) at `position`
/// (mission frame) on `unit`: damages its burn zones with the explosion falloff from the
/// point to each zone (× the zone's multiplier) and queues the ignition checks for
/// [`update`]. Called by `damage` for explosions, shells and shocks; a collision takes
/// [`collision_hit`].
pub(crate) fn hit(state: &mut SimState, unit: UnitId, position: DVec3, charge: f64) {
    let i = unit.index();
    let Some(body) = state.bodies.get(i).copied() else {
        return;
    };
    // Effect units per charge unit (*data*: the set's torpedo record, `damage::EffectScale`).
    let scale = state.damage.scale;
    let Some(r) = state.fire.rows.get_mut(i) else {
        return;
    };
    if r.zones.is_empty() || charge <= 0.0 {
        return;
    }
    let local = model_position(&body, position);
    let breach = position.y <= 1.0;
    for (k, z) in r.zones.iter().enumerate() {
        let e = scale.effect(damage::explosion_effect(charge, z.distance(local)));
        if e <= 0.0 {
            continue;
        }
        r.damage[k] += e * z.multiplier;
        r.pending.push(Pending {
            zone: k,
            effect: e * z.multiplier,
            breach,
        });
    }
}

/// A zone's armour bar against a blow of armour piercing `piercing` (twoteam/
/// behaviour_spec_two_team.md 6.18 (A), round 9, "The armour against a collision's blow"; 6.5
/// (A), "The bar for zones"): its zone type's `Armor Level` less the piercing, × the `Armor
/// Level Factor` `factor`; none for an armour of 0 or less (rooms and magazines carry -1) or
/// once the piercing reaches it. (The `.zon` boxes' own armour, which 6.5 puts first, is not
/// read.)
pub(crate) fn zone_bar(
    table: Option<&ZoneTable>,
    zone: Option<u32>,
    factor: f64,
    piercing: f64,
) -> f64 {
    let level = zone.and_then(|id| table?.zones.get(&id)?.armour);
    damage::armour_bar(level, piercing, factor)
}

/// A collision's blow on `unit`'s burn zones (twoteam/behaviour_spec_two_team.md 6.18 (A)):
/// like a small blast at `position` (mission frame): `effect` (the hull's figure, effect
/// units) × the fall-off ([`damage::blast_fall`], radii [`damage::COLLISION_BLAST_INNER`] 1 m
/// and [`damage::COLLISION_BLAST_OUTER`] 5 m, 6.18 (A), round 9) by the distance to each
/// zone's box, as a part of the zone's `HitPoints` (no `Multiplier`); nothing where the blow is
/// below the zone's own bar
/// ([`zone_bar`], against the blow's armour `piercing`: 0 between hulls). The ignition checks
/// are queued as for any hit: a zone's effects and fire follow its damage (6.6 (A)) and a
/// cargo box brought to whole explodes (6.8 (A); a stock `[AmmoBunker]`, 50 hit points and
/// no armour, goes whole from a figure of 97 within about 1.5 m of the contact, 6.18 (A),
/// round 9, "The rammer's magazines").
pub(crate) fn collision_hit(
    state: &mut SimState,
    unit: UnitId,
    position: DVec3,
    effect: f64,
    piercing: f64,
) {
    let i = unit.index();
    let Some(body) = state.bodies.get(i).copied() else {
        return;
    };
    let table = state.fire.table.clone();
    let factor = state.damage.armour_factor(unit);
    let Some(r) = state.fire.rows.get_mut(i) else {
        return;
    };
    if r.zones.is_empty() || effect <= 0.0 {
        return;
    }
    let local = model_position(&body, position);
    let breach = position.y <= 1.0;
    for (k, z) in r.zones.iter().enumerate() {
        let fall = damage::blast_fall(
            damage::COLLISION_BLAST_INNER,
            damage::COLLISION_BLAST_OUTER,
            z.distance(local),
        );
        let blow = effect * fall;
        if blow <= 0.0 || blow < zone_bar(table.as_deref(), z.zone, factor, piercing) {
            continue;
        }
        // A part of the zone's `HitPoints` as it stands: no `Multiplier` (6.18 (A), round 9:
        // the stock `[AmmoBunker]`, `Multiplier` 5, goes whole from 97 only within about
        // 1.5 m, so the blow is not multiplied).
        r.damage[k] += blow;
        r.pending.push(Pending {
            zone: k,
            effect: blow,
            breach,
        });
    }
}

pub(super) fn holds(z: &BurnZone, cargo: Option<i64>) -> Holds {
    match z.cargo {
        ZoneCargo::None => Holds::Nothing,
        ZoneCargo::Ammo => Holds::Ammo,
        ZoneCargo::Fuel => Holds::Bunker,
        // The unit's mission cargo (twoteam/behaviour_spec_two_team.md 6.8 (A)): 1
        // ammunition, 2 fuel, 3 custom; 0, -1 or none: no cargo, so no blast and nothing
        // to burn (6.8 (A), round 5: a tanker's `Custom` tanks without mission cargo
        // neither explode nor burn; fire comes only from a zone's own effect lines).
        ZoneCargo::Custom => match cargo {
            Some(1) => Holds::Ammo,
            Some(2) => Holds::Oil,
            Some(3) => Holds::Cargo,
            _ => Holds::Nothing,
        },
    }
}

/// Ignition check of one zone after a hit (`hit`): a ship zone's fire starts when its damage
/// share reaches its first fire line (no roll). Explodes ammunition and fuel zones a hit takes
/// past their hit points. A boat's compartments never burn (twoteam/
/// damage_control_spec_two_team.md 2.1 (A)); their named effects follow the room's own damage
/// ([`boat_effects`]).
pub(super) fn check(
    state: &mut SimState,
    table: &ZoneTable,
    id: UnitId,
    k: usize,
    hit: Option<Pending>,
    events: &mut Vec<SimEvent>,
) {
    let i = id.index();
    if state.fire.rows[i].zones[k].compartment.is_some() {
        return;
    }
    // The zone's named effects play whatever else the zone does.
    if !state.fire.rows[i].zones[k].effects.is_empty() {
        let r = &state.fire.rows[i];
        let share = r.damage[k] / r.zones[k].hit_points.max(1e-9);
        let at = world_position(&state.bodies[i], r.zones[k].centre);
        zone_effects(state, id, k, share, at, events);
    }
    let r = &state.fire.rows[i];
    // A burning zone is checked again only to cook off (past its hit points, once).
    if r.fires[k].is_some() && (r.damage[k] < r.zones[k].hit_points || r.cooked[k]) {
        return;
    }
    let z = r.zones[k].clone();
    let dmg = r.damage[k];
    let cooked = r.cooked[k];
    let what = holds(&z, state.units[i].cargo);
    let share = dmg / z.hit_points.max(1e-9);
    let body = state.bodies[i];
    let at = world_position(&body, z.centre);
    if !z.burns() {
        return;
    }
    // Nothing above the water to burn (the hull settled or went down).
    if at.y + z.half.y < DROWNED {
        return;
    }
    let zone = IgnitionZone {
        z: &z,
        what,
        share,
        cooked,
        hit,
        at,
        id,
        k,
    };
    let Some((kind, fuel)) = zone.cargo_fire(state, table, events) else {
        return;
    };
    let r = &mut state.fire.rows[i];
    if r.fires[k].is_some() {
        return;
    }
    let mut fire = new_fire(kind, fuel);
    if let Some((_, intensity)) = zone_fire(&r.zones[k], share) {
        fire.intensity = intensity;
    }
    r.fires[k] = Some(fire);
    events.push(SimEvent {
        tick: state.tick,
        kind: SimEventKind::FireStarted {
            unit: id,
            zone: k as u16,
            position: at,
            kind,
        },
    });
    let flooding = state.damage.flooding(id) > 0.0;
    if kind == FireKind::Oil && (hit.is_some_and(|p| p.breach) || flooding) {
        spill(state, id, at);
    }
}

/// Plays the named effects of zone `k` of `id` ([`BurnZone::effects`]; the data's
/// `Effect<n>=#<name>, <percent>` lines other than the fire links) whose start share its
/// damage `share` has reached, each once: a `ZoneEffect` event per effect.
pub(super) fn zone_effects(
    state: &mut SimState,
    id: UnitId,
    k: usize,
    share: f64,
    at: DVec3,
    events: &mut Vec<SimEvent>,
) {
    let tick = state.tick;
    let r = &mut state.fire.rows[id.index()];
    let zones = r.zones.clone();
    let effects = &zones[k].effects;
    for (n, e) in effects.iter().enumerate().take(32) {
        let bit = 1u32 << n;
        if share >= e.start && r.effects_done[k] & bit == 0 {
            r.effects_done[k] |= bit;
            events.push(SimEvent {
                tick,
                kind: SimEventKind::ZoneEffect {
                    unit: id,
                    zone: k as u16,
                    position: at,
                    name: e.name.clone(),
                },
            });
        }
    }
}

impl IgnitionZone<'_> {
    /// A ship zone: its cargo explodes when a hit takes it past its hit points, and its
    /// fire starts when the damage share reaches its first fire line (no roll).
    pub(super) fn cargo_fire(
        &self,
        state: &mut SimState,
        table: &ZoneTable,
        events: &mut Vec<SimEvent>,
    ) -> Option<(FireKind, f64)> {
        // A box explodes once, when its own damage reaches whole, and only with cargo
        // (twoteam/behaviour_spec_two_team.md 6.8 (A)); only a box of the ship's own `.zon`:
        // a stand-in hull's fallback zones have nothing to explode (6.8 (A), round 4).
        if self.z.zone.is_some()
            && matches!(
                self.what,
                Holds::Ammo | Holds::Oil | Holds::Bunker | Holds::Cargo
            )
            && self.share >= 1.0
            && !self.cooked
            && self.hit.is_some()
        {
            self.explode(state, table, events);
        }
        let (kind, _) = zone_fire(self.z, self.share)?;
        Some((kind, BURN_TIME[kind.index()]))
    }

    /// The zone's cargo explodes (twoteam/behaviour_spec_two_team.md 6.8 (A), corrected):
    /// strength = half the volume (m3) of one data box ([`BurnZone::blast_volume`]) × a fixed factor ([`AMMO_FACTOR`] ammunition,
    /// [`FUEL_FACTOR`] fuel and custom) × a 60-140 % spread (seeded); reach =
    /// `CargoExplosionRange` × the factor × √(strength ÷ 100); the data's force multipliers are
    /// not used. The effect plays unscaled at the top centre of the box; a zone with no effect
    /// line in the data uses [`FALLBACK_EFFECT`].
    fn explode(&self, state: &mut SimState, table: &ZoneTable, events: &mut Vec<SimEvent>) {
        let (id, k, at) = (self.id, self.k, self.at);
        let ammo = self.what == Holds::Ammo;
        let (factor, effect) = if ammo {
            (AMMO_FACTOR, &table.ammo_explosion)
        } else {
            (FUEL_FACTOR, &table.fuel_explosion)
        };
        state.fire.rows[id.index()].cooked[k] = true;
        let spread = SPREAD_MIN
            + (SPREAD_MAX - SPREAD_MIN)
                * unit_random(
                    state.seed,
                    state.tick,
                    id,
                    Stream::CargoSpread.salt() + k as u64,
                );
        // One box of the data, not the merged zone (`BurnZone::blast_volume`).
        let units = 0.5 * self.z.blast_volume.max(0.0) * factor * spread;
        let strength = state.damage.scale.charge(units);
        let reach = table.cargo_explosion_range * factor * (units / 100.0).sqrt();
        events.push(SimEvent {
            tick: state.tick,
            kind: SimEventKind::CargoExploded {
                unit: id,
                position: at,
                strength,
            },
        });
        let name = effect
            .clone()
            .unwrap_or_else(|| FALLBACK_EFFECT.to_string());
        events.push(SimEvent {
            tick: state.tick,
            kind: SimEventKind::CargoExplosionEffect {
                unit: id,
                position: at + DVec3::Y * self.z.half.y,
                effect: name,
                size: self.z.box_size(),
                reach,
            },
        });
        damage::explode(state, id, at, strength, Some(reach), k as u64, events);
    }
}

/// Burning oil spreads on the sea below `at`. Oil from a ship that already has a patch
/// burning within its reach feeds that patch (one fire on the water per wreck, its clock
/// not restarted by each bunker that goes under).
pub(super) fn spill(state: &mut SimState, id: UnitId, at: DVec3) {
    let (l, _) = state.class_of(id).length_beam();
    let reach = (OIL_RADIUS_SHARE * l).clamp(15.0, 80.0);
    let here = DVec3::new(at.x, 0.0, at.z);
    if state
        .fire
        .oil
        .iter()
        .any(|o| o.source == id && o.position.distance(here) <= o.max_radius.max(reach))
    {
        return;
    }
    if state.fire.oil.len() >= MAX_OIL {
        state.fire.oil.remove(0);
    }
    state.fire.oil.push(BurningOil {
        source: id,
        position: here,
        radius: 5.0,
        intensity: 1.0,
        since: state.tick,
        burn: state.fire.oil_burn(),
        max_radius: reach,
    });
    tracing::debug!(unit = id.0, "burning oil on the sea");
}

#[cfg(test)]
mod tests;
