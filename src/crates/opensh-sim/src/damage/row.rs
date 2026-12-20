//! A unit's damage row: built from the hull and zones, its compartments, outer zones, holes, health.

use super::*;

impl Row {
    pub(super) fn new(hull: Option<Hull>, depths: Option<crate::physics::Depths>) -> Self {
        let n = hull.map_or(0, |h| h.compartments);
        let spans = match hull {
            Some(h) if h.submarine => equal_spans(h.dims.length, &[true; 8]).to_vec(),
            _ => Vec::new(),
        };
        let capacity = match hull {
            Some(Hull { ship: Some(m), .. }) => (0..n).map(|i| m.capacity(i)).collect(),
            Some(h) if h.submarine => boat_capacities(&h, &BOAT_COMPARTMENTS, &spans),
            Some(h) => vec![h.capacity; n],
            None => Vec::new(),
        };
        let submarine = submarine_hull(hull);
        let mut row = Self {
            hull,
            flooded: vec![0.0; n],
            inflow: vec![0.0; n],
            capacity,
            leak: vec![0.0; n],
            breach: vec![0.0; n],
            zone_damage: vec![0.0; n],
            hole: vec![0.0; n],
            destroyed: vec![false; n],
            flood_level: vec![FloodLevel::None; n],
            zones: if submarine_hull(hull) {
                BOAT_COMPARTMENTS.to_vec()
            } else {
                Vec::new()
            },
            depths,
            hull_crush: None,
            flood: hull.and_then(|h| h.ship).map(|m| ship::Flood::new(&m)),
            spans,
            outer: if submarine {
                OUTER_ZONES.map(Some)
            } else {
                [None; 3]
            },
            ..Self::default()
        };
        if submarine {
            row.set_equipment(BoatEquipment::type_vii().items);
        }
        row
    }

    /// Replaces the equipment (undamaged).
    pub(super) fn set_equipment(&mut self, items: Vec<EquipmentDef>) {
        let n = items.len();
        self.equipment = items;
        self.item_damage = vec![0.0; n];
        self.item_destroyed = vec![false; n];
        self.item_status = vec![SystemStatus::Functional; n];
    }

    /// Replaces a boat's compartment zones (their hit points, flotability and flooding
    /// times) and sizes each room by its new `Flotability` share ([`boat_capacities`]).
    pub(super) fn set_zones(&mut self, zones: &[CompartmentZone]) {
        let Some(h) = self.hull.filter(|h| h.submarine) else {
            return;
        };
        if zones.len() != self.capacity.len() {
            return;
        }
        self.zones = zones.to_vec();
        self.capacity = boat_capacities(&h, zones, &self.spans);
        for (f, c) in self.flooded.iter_mut().zip(&self.capacity) {
            *f = f.min(*c);
        }
    }

    /// Water in compartment `c`, share of its floodable volume 0..1 (0 for one that holds
    /// none: a compartment the boat lacks).
    pub(crate) fn fill(&self, c: usize) -> f64 {
        let cap = self.capacity.get(c).copied().unwrap_or(0.0);
        if cap > 0.0 {
            (self.flooded[c] / cap).clamp(0.0, 1.0)
        } else {
            0.0
        }
    }

    /// Whether the crew compartment `at` is destroyed, damaged to
    /// [`repair::WRECKED_ROOM`] or flooded to `share` of its capacity (false for rooms
    /// outside the pressure hull, absent rooms and ships).
    pub(crate) fn ruined(&self, at: crate::crew::Compartment, share: f64) -> bool {
        if self.hull.is_none_or(|h| !h.submarine) {
            return false;
        }
        let Some(c) =
            equipment::hull_index(at).filter(|&c| c < self.capacity.len() && self.present(c))
        else {
            return false;
        };
        self.destroyed[c]
            || self.flooded[c] >= share * self.capacity[c]
            || self.zone_damage[c] >= repair::WRECKED_ROOM * self.zone(c).hit_points * ZONE_HP_SCALE
    }

    /// Compartment `c`'s damage rose from `was` (charge units): a submarine's room passing
    /// [`repair::WRECKED_ROOM`] of its hit points is lost: `CompartmentDestroyed` once
    /// (the player hears 634 "%s destroyed, sir!"; the men in it are lost, `crew::update`);
    /// at whole damage it counts as fully holed (`destroyed`, its open hull floods it in
    /// `FloodingTime`). A ship's compartment reports at whole damage
    /// (twoteam/damage_control_spec_two_team.md 3.1, 4.1, 5.4 (A)).
    pub(super) fn wreck(
        &mut self,
        unit: UnitId,
        c: usize,
        was: f64,
        tick: Tick,
        events: &mut Vec<SimEvent>,
    ) {
        let zone = *self.zone(c);
        let cap = zone.hit_points * ZONE_HP_SCALE;
        let lost = if self.hull.is_some_and(|h| h.submarine) {
            repair::WRECKED_ROOM * cap
        } else {
            cap
        };
        if was < lost && self.zone_damage[c] >= lost {
            events.push(SimEvent {
                tick,
                kind: SimEventKind::CompartmentDestroyed {
                    unit,
                    compartment: c as u8,
                },
            });
        }
        if !self.destroyed[c] && self.zone_damage[c] >= cap {
            self.destroyed[c] = true;
            self.inflow[c] += self.capacity[c] / zone.flooding_time.max(1.0);
        }
    }

    /// Whether boat compartment `c` exists on this boat (ships: every compartment).
    pub(crate) fn present(&self, c: usize) -> bool {
        self.spans.is_empty() || self.spans.get(c).is_some_and(Option::is_some)
    }

    /// The boat compartment `along` metres forward of midships: the one whose span holds
    /// it (the shortest where spans nest, as the Type II's radio room in its control
    /// room; on a bulkhead the forward one), else the nearest; `None` for ships.
    pub(crate) fn compartment_at(&self, along: f64) -> Option<usize> {
        let gap = |[lo, hi]: [f64; 2]| (lo - along).max(along - hi).max(0.0);
        self.spans
            .iter()
            .enumerate()
            .filter_map(|(c, s)| s.map(|s| (c, gap(s), s[1] - s[0])))
            // On a bulkhead the forward one (as equal lengths did).
            .min_by(|a, b| {
                a.1.total_cmp(&b.1)
                    .then(a.2.total_cmp(&b.2))
                    .then(b.0.cmp(&a.0))
            })
            .map(|(c, ..)| c)
    }

    /// Boat compartment `c` if the boat has it, else the nearest one it has (by its place
    /// in the stern-first order; the sea floor's stations, a stand-in fire zone).
    pub(crate) fn nearest_present(&self, c: usize) -> usize {
        if self.present(c) {
            return c;
        }
        (0..self.spans.len())
            .filter(|&k| self.present(k))
            .min_by_key(|&k| k.abs_diff(c))
            .unwrap_or(c)
    }

    /// Compartment zone `c` (the stock values for a row without its own).
    pub(crate) fn zone(&self, c: usize) -> &CompartmentZone {
        self.zones
            .get(c)
            .unwrap_or(&BOAT_COMPARTMENTS[c.min(BOAT_COMPARTMENTS.len() - 1)])
    }

    /// Hits the men inside compartment `c` for the share of its hit points it lost since its
    /// damage stood at `was` (a room wrecked from whole costs 1 share; nothing more once it
    /// is destroyed), whatever struck it: a hull hit, a shell's burst or its blast beyond.
    pub(super) fn add_crew_share(&mut self, c: usize, was: f64) {
        let total = self.zone(c).hit_points * ZONE_HP_SCALE;
        let now = self.zone_damage.get(c).copied().unwrap_or(was);
        if let Some(slot) = self.crew_share.get_mut(c)
            && total > 0.0
        {
            *slot += (now.min(total) - was.min(total)) / total;
        }
    }

    /// Damage share 0..1 of outer zone `k` (0 for one the boat lacks).
    pub(crate) fn outer_share(&self, k: usize) -> f64 {
        match self.outer.get(k).copied().flatten() {
            Some(z) if z.hit_points > 0.0 => {
                (self.outer_damage[k] / (z.hit_points * ZONE_HP_SCALE)).clamp(0.0, 1.0)
            }
            _ => 0.0,
        }
    }

    /// The pressure-hull compartment under outer zone `k`, which shares its blasts: the one
    /// under the middle of its `.zon` box, else the one under its location
    /// ([`equipment::host_index`]: the tower and the flak over the control room, the casing
    /// over the forward quarters), the nearest the boat has.
    pub(crate) fn outer_host(&self, k: usize) -> Option<usize> {
        let z = self.outer.get(k).copied().flatten()?;
        match self.outer_spans[k] {
            Some([lo, hi]) => self.compartment_at(0.5 * (lo + hi)),
            None => equipment::host_index(z.location).map(|c| self.nearest_present(c)),
        }
    }

    /// Adds `amount` (charge units) to outer zone `k`'s damage, at most its hit points (the
    /// zones are not `Destructible`: a wrecked tower stays a location, *data*);
    /// `CompartmentDamaged` with its location index (8 + `k`) when it was whole.
    pub(crate) fn damage_outer(
        &mut self,
        unit: UnitId,
        k: usize,
        amount: f64,
        tick: Tick,
        events: &mut Vec<SimEvent>,
    ) {
        let Some(z) = self.outer.get(k).copied().flatten() else {
            return;
        };
        if amount <= 0.0 {
            return;
        }
        let was = self.outer_damage[k];
        self.outer_damage[k] = (was + amount).min(z.hit_points * ZONE_HP_SCALE);
        let total = z.hit_points * ZONE_HP_SCALE;
        if total > 0.0 {
            self.crew_share[BOAT_COMPARTMENTS.len() + k] += (self.outer_damage[k] - was) / total;
        }
        if was <= 0.0 && self.outer_damage[k] > 0.0 {
            events.push(SimEvent {
                tick,
                kind: SimEventKind::CompartmentDamaged {
                    unit,
                    compartment: (BOAT_COMPARTMENTS.len() + k) as u8,
                },
            });
        }
    }

    /// Damage `charge` (charge units, already added to `zone_damage`) to compartment `c`
    /// that holes it to the sea (shared by the shock and shell paths).
    pub(crate) fn open_to_sea(&mut self, c: usize, charge: f64) {
        if let Some(h) = self.hole.get_mut(c) {
            *h += charge.max(0.0);
        }
    }

    /// Share of compartment `c`'s strength that is holed (0..1): its hole, at most its
    /// damage (repairs close it with the structure), 1 once the compartment is wrecked.
    pub(crate) fn hole_share(&self, c: usize) -> f64 {
        let cap = self.zone(c).hit_points * ZONE_HP_SCALE;
        let damage = self.zone_damage.get(c).copied().unwrap_or(0.0);
        if cap <= 0.0 {
            return 0.0;
        }
        if damage >= cap {
            return 1.0;
        }
        let hole = self.hole.get(c).copied().unwrap_or(0.0);
        (hole.min(damage) / cap).clamp(0.0, 1.0)
    }

    /// Inflow through compartment `c`'s hole, the same at any depth (m³/s; *data*: the
    /// zone's `Critic Flotation`, `FloodingTime`, `Flotability`): none while the holed share
    /// is short of the zone's `Critic Flotation`, into a compartment of `Flotability` 0, or
    /// while the room's lowest point stands above the sea ([`Row::dry`]); otherwise the
    /// compartment fills at the holed share × its volume / `FloodingTime`, no depth term. A
    /// destroyed compartment floods through its own `inflow` instead.
    pub(crate) fn hole_inflow(&self, c: usize) -> f64 {
        let zone = self.zone(c);
        let share = self.hole_share(c);
        if self.destroyed.get(c).copied().unwrap_or(true)
            || self.dry.get(c).copied().unwrap_or(false)
            || zone.flotability <= 0.0
            || share <= 0.0
            || share < zone.critic_flotation
        {
            return 0.0;
        }
        self.capacity[c] * share / zone.flooding_time.max(1.0)
    }

    /// No repair work anywhere ([`repair::upkeep`]'s fast path): no leak, no water standing in a compartment that stands, no hole letting
    /// water in, no structure damage in a compartment that stands or in a zone outside the
    /// hull, no damage on an item that is not destroyed. Every location's urgency is then 0
    /// and the team has nothing to do.
    pub(crate) fn nothing_to_repair(&self) -> bool {
        let n = self.zone_damage.len();
        !self.leak.iter().any(|&l| l > 0.0)
            && (0..n).all(|c| {
                (self.destroyed[c] || self.zone_damage[c] <= 0.0) && self.hole_inflow(c) <= 0.0
            })
            && (0..n).all(|c| self.destroyed[c] || self.flooded[c] <= 0.0)
            && !self.outer_damage.iter().any(|&d| d > 0.0)
            && self
                .item_damage
                .iter()
                .zip(&self.item_destroyed)
                .all(|(&d, &gone)| gone || d <= 0.0)
    }

    /// All sea water coming into compartment `c` (m³/s), the same at any depth (the
    /// observer, 2026-12-13: flooding does not get faster with depth): a wrecked or broken
    /// room's open hull, its hole, scripted leaks and breaches.
    pub(crate) fn sea_inflow(&self, c: usize) -> f64 {
        self.inflow[c] + self.hole_inflow(c) + self.leak[c] + self.breach[c]
    }

    /// Working health of item `k`: 0 when destroyed or not working.
    pub(super) fn item_health(&self, k: usize) -> f64 {
        let h = 1.0 - self.item_damage[k] / (self.equipment[k].hit_points * ZONE_HP_SCALE);
        if self.item_destroyed[k] || h <= repair::NOT_WORKING {
            0.0
        } else {
            h.clamp(0.0, 1.0)
        }
    }

    /// Remaining health of item `k` by its hit points alone: 0 only when destroyed, not
    /// cut off at the "not working" threshold (a fuel tank keeps that share of its fuel;
    /// twoteam/behaviour_spec_two_team.md 1.8 (A)).
    pub(super) fn item_condition(&self, k: usize) -> f64 {
        if self.item_destroyed[k] {
            return 0.0;
        }
        (1.0 - self.item_damage[k] / (self.equipment[k].hit_points * ZONE_HP_SCALE)).clamp(0.0, 1.0)
    }

    /// Health of an aggregate system (1 without items).
    pub(super) fn system_health(&self, system: BoatSystem) -> f64 {
        let (sum, n) = (0..self.equipment.len())
            .filter(|&k| self.equipment[k].system == Some(system))
            .fold((0.0, 0usize), |(s, n), k| (s + self.item_health(k), n + 1));
        if n == 0 { 1.0 } else { sum / n as f64 }
    }

    /// Flooded volume, weighted by each compartment's water density factor (oil tanks
    /// gain only the difference between sea water and oil), m³.
    pub(super) fn flooded_total(&self) -> f64 {
        match self.hull.and_then(|h| h.ship) {
            Some(m) => self
                .flooded
                .iter()
                .enumerate()
                .map(|(i, w)| w * m.compartment(i).1)
                .sum(),
            None => self.flooded.iter().sum(),
        }
    }

    pub(super) fn integrity(&self) -> f64 {
        let Some(h) = &self.hull else { return 1.0 };
        let structure = 1.0 - self.damage / h.hit_points;
        let buoyancy = 1.0 - self.flooded_total() / h.reserve;
        structure.min(buoyancy).clamp(0.0, 1.0)
    }
}

/// A submarine hull.
pub(super) fn submarine_hull(hull: Option<Hull>) -> bool {
    hull.is_some_and(|h| h.submarine)
}

/// Floodable volume of each boat compartment (m³): its zone's `Flotability` in hundredths
/// of the boat's reserve (*data*: `Zones.cfg` `Flotability`, the `.sim` reserve; stock
/// rooms 10–30, 164 in all, the packs' 20–35, about 213), so a full room weighs that share
/// of the reserve; a compartment she lacks (`spans`) holds none.
pub(super) fn boat_capacities(
    h: &Hull,
    zones: &[CompartmentZone],
    spans: &[Option<[f64; 2]>],
) -> Vec<f64> {
    let has = |c: usize| spans.is_empty() || spans.get(c).is_some_and(Option::is_some);
    zones
        .iter()
        .enumerate()
        .map(|(c, z)| {
            if has(c) {
                room_volume(z.flotability, h.reserve)
            } else {
                0.0
            }
        })
        .collect()
}

/// A boat room's full volume (m³, or kg for a reserve in kg): `Flotability` / 100 × the
/// boat's `reserve`.
pub(crate) fn room_volume(flotability: f64, reserve: f64) -> f64 {
    flotability.max(0.0) / 100.0 * reserve.max(0.0)
}
