//! Fires starting: broken out by hits, cargo and fuel lit in a zone, oil spilled.

use super::*;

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
    let kind = match &state.class_of(id).params {
        ClassParams::Ship(p) => Some(CargoKind::of(p.unit_type, p.hull.length)),
        _ => None,
    };
    let cargo = state.units[i].cargo;
    let zones: Vec<(usize, Holds, bool)> = state
        .fire
        .zones(id)
        .iter()
        .enumerate()
        .map(|(k, z)| {
            let near = z.distance(at) <= damage::keel::BREAK_FIRE_REACH;
            (k, holds(z, cargo, kind), near)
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
    }
}

/// A hit of `charge` (the damage model's units, after its distance falloff) at `position`
/// (mission frame) on `unit`: damages its burn zones with the explosion falloff from the
/// point to each zone (× the zone's multiplier) and queues the ignition checks for
/// [`update`]. Called by `damage` for explosions, shells and shocks, and for the zones a
/// collision strikes (`damage::hull_collision_hit`, at each struck box's centre).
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

pub(super) fn holds(z: &BurnZone, cargo: Option<i64>, kind: Option<CargoKind>) -> Holds {
    match z.cargo {
        ZoneCargo::None => Holds::Nothing,
        ZoneCargo::Ammo => Holds::Ammo,
        ZoneCargo::Fuel => Holds::Bunker,
        ZoneCargo::Custom => match cargo {
            Some(1) => Holds::Ammo,
            Some(2) => Holds::Oil,
            Some(_) => Holds::Freight,
            None if kind == Some(CargoKind::Tanker) => Holds::Oil,
            None if kind == Some(CargoKind::Warship) => Holds::Nothing,
            None => Holds::Freight,
        },
    }
}

/// Ignition check of one zone: `hit` = from a hit (rolls for fuel and freight), `None` =
/// from heat (no roll). Explodes ammunition and fuel past their hit points.
pub(super) fn check(
    state: &mut SimState,
    table: &ZoneTable,
    id: UnitId,
    k: usize,
    hit: Option<Pending>,
    salt: u64,
    events: &mut Vec<SimEvent>,
) {
    let i = id.index();
    let r = &state.fire.rows[i];
    // A burning zone is checked again only to cook off (past its hit points, once).
    if r.fires[k].is_some() && (r.damage[k] < r.zones[k].hit_points || r.cooked[k]) {
        return;
    }
    let z = r.zones[k].clone();
    let dmg = r.damage[k];
    let cooked = r.cooked[k];
    let kind = match &state.class_of(id).params {
        ClassParams::Ship(p) => Some(CargoKind::of(p.unit_type, p.hull.length)),
        _ => None,
    };
    let what = holds(&z, state.units[i].cargo, kind);
    let (seed, tick) = (state.seed, state.tick);
    let share = dmg / z.hit_points.max(1e-9);
    let body = state.bodies[i];
    let at = world_position(&body, z.centre);
    // Nothing above the water to burn (the hull settled or went down).
    if z.compartment.is_none() && at.y + z.half.y < DROWNED {
        return;
    }
    // Heat (no hit) lights a fuel zone only if its one roll says so.
    let heat_lights = hit.is_none()
        && matches!(what, Holds::Oil | Holds::Bunker)
        && share >= FUEL_START
        && *state.fire.rows[i].heat_catch[k].get_or_insert_with(|| {
            unit_random(seed, tick, id, Stream::FuelHeatIgnition.salt() + k as u64)
                < HEAT_FUEL_IGNITION
        });
    let zone = IgnitionZone {
        z: &z,
        what,
        share,
        cooked,
        hit,
        at,
        seed,
        tick,
        id,
        k,
        salt,
        heat_lights,
    };
    let ignite = if z.compartment.is_some() {
        zone.boat_fire()
    } else {
        zone.cargo_fire(state, table, events)
    };
    let Some((kind, fuel)) = ignite else { return };
    let r = &mut state.fire.rows[i];
    if r.fires[k].is_some() {
        return;
    }
    r.fires[k] = Some(new_fire(kind, fuel));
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

impl IgnitionZone<'_> {
    pub(super) fn roll(&self, salt2: u64) -> f64 {
        unit_random(
            self.seed,
            self.tick,
            self.id,
            Stream::FireSpread.salt() + self.salt * 97 + salt2,
        )
    }

    /// One cargo roll per ship and tick: one torpedo either lights the cargo or not.
    pub(super) fn cargo_roll(&self, what: Holds) -> f64 {
        unit_random(
            self.seed,
            self.tick,
            self.id,
            Stream::CargoFire.salt() + what as u64,
        )
    }

    pub(super) fn fuel_lights(&self, what: Holds) -> bool {
        match self.hit {
            Some(_) => self.cargo_roll(what) < FUEL_IGNITION,
            None => self.heat_lights,
        }
    }

    /// A boat compartment: a fire by chance on a heavy hit.
    pub(super) fn boat_fire(&self) -> Option<(FireKind, f64)> {
        let c = self.z.compartment?;
        let p = self.hit?;
        let chance = BOAT_FIRE_CHANCE.get(c).copied().unwrap_or(0.05)
            * (p.effect / BOAT_FIRE_EFFECT).min(1.0);
        (self.roll(self.k as u64) < chance).then_some((FireKind::Small, BURN_TIME[0]))
    }

    /// A ship zone: cargo cooks off or catches fire, or the zone's own fire starts.
    pub(super) fn cargo_fire(
        &self,
        state: &mut SimState,
        table: &ZoneTable,
        events: &mut Vec<SimEvent>,
    ) -> Option<(FireKind, f64)> {
        let (what, share, hit, at, k, id) =
            (self.what, self.share, self.hit, self.at, self.k, self.id);
        let mut ignite: Option<(FireKind, f64)> = None;
        match what {
            // Ammunition cooks off from hits or heat; fuel tanks burst only from a hit (oil
            // in a tank heated by a fire burns, it does not explode; *guess*).
            Holds::Ammo | Holds::Oil | Holds::Bunker
                if share >= 1.0 && !self.cooked && (what == Holds::Ammo || hit.is_some()) =>
            {
                let force = if what == Holds::Ammo {
                    table.ammo_force
                } else {
                    table.fuel_force
                };
                state.fire.rows[id.index()].cooked[k] = true;
                let strength = state.damage.scale.charge(self.z.hit_points * force);
                events.push(SimEvent {
                    tick: state.tick,
                    kind: SimEventKind::CargoExploded {
                        unit: id,
                        position: at,
                        strength,
                    },
                });
                damage::explode(state, id, at, strength, k as u64, events);
                // Exploding ammunition always sets the zone alight; a burst tank only by
                // the fuel's chance.
                if what == Holds::Ammo {
                    ignite = Some((FireKind::Big, BURN_TIME[1]));
                } else if self.fuel_lights(what) {
                    ignite = Some((FireKind::Oil, oil_fuel(what)));
                }
            }
            Holds::Oil | Holds::Bunker if share >= FUEL_START && self.fuel_lights(what) => {
                ignite = Some((FireKind::Oil, oil_fuel(what)));
            }
            Holds::Freight
                if share >= FREIGHT_START
                    && (hit.is_none() || self.cargo_roll(what) < FREIGHT_IGNITION) =>
            {
                ignite = Some((FireKind::Big, BURN_TIME[3]));
            }
            _ => {}
        }
        if ignite.is_none()
            && let Some((size, start)) = self.z.fire
            && share >= start
        {
            let kind = match size {
                FireSize::Small => FireKind::Small,
                FireSize::Big => FireKind::Big,
            };
            ignite = Some((kind, BURN_TIME[kind.index()]));
        }
        ignite
    }
}

pub(super) fn oil_fuel(what: Holds) -> f64 {
    if what == Holds::Oil {
        BURN_TIME[4]
    } else {
        BURN_TIME[2]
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
