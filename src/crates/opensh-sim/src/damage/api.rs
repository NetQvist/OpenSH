//! [`DamageState`]'s queries and setters, and loading a boat's equipment (part of [`super`]).

use super::*;

impl DamageState {
    /// The number of per-unit rows (`crate::save` checks a load kept it).
    pub(crate) fn row_count(&self) -> usize {
        self.rows.len()
    }

    /// Forgets each boat's crush-depth spread, which a loaded game draws again at the save
    /// time (`documentation/game/tests.md`; A?; [`crate::SimState::apply_load_resets`]).
    pub(crate) fn apply_load_resets(&mut self) {
        for row in &mut self.rows {
            row.crush_spread = Drawn(None);
        }
    }

    /// The crew compartments of a unit that are destroyed or flooded to `share` of their
    /// capacity (`Row::ruined`).
    pub(crate) fn ruined_rooms(&self, id: UnitId, share: f64) -> Vec<crate::crew::Compartment> {
        let Some(row) = self.rows.get(id.index()) else {
            return Vec::new();
        };
        crate::crew::Compartment::ALL
            .into_iter()
            .filter(|&c| row.ruined(c, share))
            .collect()
    }

    /// Adds the row of a new unit.
    pub fn on_spawn(&mut self, _id: UnitId, class: &UnitClass) {
        let hull = HullProfile::for_class(class).map(|dims| match &class.params {
            // A ship's hit points from her `.zon` hull record where she has one.
            ClassParams::Ship(p) => Hull::ship(
                dims,
                ShipModel::new(
                    &dims,
                    p.unit_type,
                    Some(crate::physics::HullResponse::for_ship(p, false).gm),
                ),
                p.hull_record,
            ),
            // The boat's reserve is the physics' own: the `.sim` submerged less surfaced
            // displacement (`SubmarineParams::reserve`), as sea water.
            ClassParams::Submarine(p) => Hull::boat(
                dims,
                Some(p.reserve() / crate::physics::vertical::WATER_DENSITY),
            ),
            _ => Hull::new(dims, None),
        });
        let depths = match &class.params {
            ClassParams::Submarine(p) => Some(p.depths),
            _ => None,
        };
        let mut row = Row::new(hull, depths);
        match &class.params {
            ClassParams::Submarine(p) => row.hull_crush = p.hull_crush,
            // Her armour bar at the default rule until the set's is read with her zones
            // ([`Self::set_ship_armour`], `keel::equip_units`).
            ClassParams::Ship(p) => {
                if let Some(r) = p.hull_record {
                    row.armour = r.armour * row.penetration.factor;
                }
            }
            _ => {}
        }
        self.rows.push(row);
        self.keel.on_spawn();
    }

    /// A unit taken out of the scenario for good (`SimState::release_unit`): its
    /// compartments, equipment, zones, flooding model and keel strain are freed. The hull,
    /// the hull damage, the loss and the sinking motion stay (a removed wreck goes on
    /// settling as before); only live units are hit, flooded or repaired.
    pub(crate) fn release(&mut self, id: UnitId) {
        if let Some(row) = self.rows.get_mut(id.index()) {
            row.flooded = Vec::new();
            row.inflow = Vec::new();
            row.capacity = Vec::new();
            row.leak = Vec::new();
            row.breach = Vec::new();
            row.zone_damage = Vec::new();
            row.hole = Vec::new();
            row.destroyed = Vec::new();
            row.equipment = Vec::new();
            row.item_damage = Vec::new();
            row.zones = Vec::new();
            row.item_destroyed = Vec::new();
            row.item_status = Vec::new();
            row.flood_level = Vec::new();
            row.spans = Vec::new();
            row.flood = None;
        }
        self.keel.release(id);
    }

    /// Whether a lost unit's wreck has come to rest (its sinking motion is over: nothing
    /// moves it again, `SimState::release_spent`).
    pub(crate) fn at_rest(&self, id: UnitId) -> bool {
        self.rows
            .get(id.index())
            .and_then(|r| r.sinking)
            .is_some_and(|s| s.phase == Phase::Rest)
    }

    /// Repairs a share (0..1) of a unit's hull damage, flooding, leaks and equipment damage
    /// (a supply boat's quick repair, a port's full one; `opensh_campaign::world`), the
    /// compartments' holes with their damage. A share of 1 also restores destroyed equipment
    /// and compartments (everything in port).
    pub fn repair_hull(&mut self, id: UnitId, share: f64) {
        let Some(row) = self.rows.get_mut(id.index()) else {
            return;
        };
        let keep = 1.0 - share.clamp(0.0, 1.0);
        row.damage *= keep;
        for v in row
            .flooded
            .iter_mut()
            .chain(row.inflow.iter_mut())
            .chain(row.leak.iter_mut())
            .chain(row.breach.iter_mut())
            .chain(row.zone_damage.iter_mut())
            .chain(row.hole.iter_mut())
            .chain(row.item_damage.iter_mut())
            .chain(row.outer_damage.iter_mut())
        {
            *v *= keep;
        }
        if keep == 0.0 {
            row.item_destroyed.iter_mut().for_each(|d| *d = false);
            row.destroyed.iter_mut().for_each(|d| *d = false);
        }
    }

    /// Restores `share` (0..1) of a unit's hull hit points, its structural damage never below
    /// none (a U-tanker's hull work, `supplies::top_up`): no flooding, leak, equipment or
    /// compartment is made good.
    pub fn restore_hit_points(&mut self, id: UnitId, share: f64) {
        let Some(row) = self.rows.get_mut(id.index()) else {
            return;
        };
        let Some(hull) = row.hull else {
            return;
        };
        row.damage = (row.damage - share.clamp(0.0, 1.0) * hull.hit_points).max(0.0);
    }

    /// Scripted damage (the headless script's `damage` / `sink`): raises a unit's structural
    /// damage to `share` (0..1) of its hull's hit points; at 1 the hull breaks as under a
    /// critical hit (every compartment floods, a ship's girder breaks amidships). Never
    /// repairs. Returns false for a unit without a hull.
    pub fn script_damage(&mut self, id: UnitId, share: f64) -> bool {
        let Some(row) = self.rows.get_mut(id.index()) else {
            return false;
        };
        let Some(hull) = row.hull else {
            return false;
        };
        let share = share.clamp(0.0, 1.0);
        row.damage = row.damage.max(share * hull.hit_points);
        if share >= 1.0 && !row.broken {
            row.broken = true;
            if let (Some(m), Some(flood)) = (hull.ship, row.flood.as_mut()) {
                flood.break_hull(&m, 0.0);
            } else {
                for k in 0..hull.compartments {
                    row.inflow[k] += row.capacity[k] / BROKEN_FILL_TIME;
                }
            }
        }
        true
    }

    /// Hull integrity 0..1: the lower of structural strength left and reserve buoyancy left.
    pub fn integrity(&self, id: UnitId) -> f64 {
        self.rows[id.index()].integrity()
    }

    /// The hull dimensions of a unit (`None` for torpedoes).
    pub fn hull(&self, id: UnitId) -> Option<HullProfile> {
        self.rows.get(id.index())?.hull.map(|h| h.dims)
    }

    /// Replaces a unit's hull dimensions (until the class data carries them; call right
    /// after spawning). Resets its damage.
    pub fn set_hull(&mut self, id: UnitId, dims: HullProfile) {
        let row = &mut self.rows[id.index()];
        let hull = match row.hull {
            // A boat keeps the reserve her class gave her.
            Some(h @ Hull { ship: None, .. }) => Hull::boat(dims, Some(h.reserve)),
            // A ship keeps her hull record.
            Some(Hull {
                ship: Some(m),
                record,
                ..
            }) => Hull::ship(dims, ShipModel::new(&dims, m.unit_type, None), record),
            None => Hull::new(dims, Some(ShipModel::new(&dims, -1, None))),
        };
        let equipment = std::mem::take(&mut row.equipment);
        *row = Row::new(Some(hull), row.depths);
        if !equipment.is_empty() {
            row.set_equipment(equipment);
        }
    }

    /// Gives a boat its equipment and compartment zones (from the data:
    /// [`BoatEquipment::load`]; at spawn every boat has the stock Type VII table and the
    /// stock zones). Resets the equipment's damage. Ignored for ships.
    pub fn set_equipment(&mut self, id: UnitId, equipment: BoatEquipment) {
        if let Some(row) = self.rows.get_mut(id.index())
            && row.hull.is_some_and(|h| h.submarine)
        {
            row.set_equipment(equipment.items);
            row.set_zones(&equipment.compartments);
            row.penetration = equipment.penetration;
            for k in 0..row.outer.len() {
                row.outer[k] = equipment.outer_present[k].then_some(equipment.outer[k]);
                if row.outer[k].is_none() {
                    row.outer_damage[k] = 0.0;
                }
            }
        }
    }

    /// Gives a boat the zone and equipment definitions of changed data (the debug mode's hot
    /// reload, `crate::data::DataReload`): the compartments' and outer zones' values, the
    /// equipment items and the armour rule are replaced; her damage, water and equipment
    /// states stay, and so do which zones she has. Refused, nothing changed, when a list's
    /// length differs from hers: `Err((what, hers, the data's))`. `Ok(false)` for ships
    /// and released units (nothing to give).
    pub(crate) fn reload_equipment(
        &mut self,
        id: UnitId,
        equipment: &BoatEquipment,
    ) -> Result<bool, (&'static str, usize, usize)> {
        let Some(row) = self.rows.get_mut(id.index()) else {
            return Ok(false);
        };
        if row.hull.is_none_or(|h| !h.submarine) || row.zones.is_empty() {
            return Ok(false);
        }
        if row.equipment.len() != equipment.items.len() {
            let lens = (row.equipment.len(), equipment.items.len());
            return Err(("equipment items", lens.0, lens.1));
        }
        if row.zones.len() != equipment.compartments.len() {
            let lens = (row.zones.len(), equipment.compartments.len());
            return Err(("compartments", lens.0, lens.1));
        }
        row.equipment.clone_from(&equipment.items);
        row.set_zones(&equipment.compartments);
        row.penetration = equipment.penetration;
        for (zone, new) in row.outer.iter_mut().zip(equipment.outer) {
            if zone.is_some() {
                *zone = Some(new);
            }
        }
        Ok(true)
    }

    /// Sets where a boat's zones outside the pressure hull lie along her hull
    /// ([`equipment::outer_spans`]: their `.zon` boxes; `None` without one). Ships ignore it.
    pub fn set_outer_spans(&mut self, id: UnitId, spans: [Option<[f64; 2]>; 3]) {
        if let Some(row) = self.rows.get_mut(id.index())
            && row.hull.is_some_and(|h| h.submarine)
        {
            row.outer_spans = spans;
        }
    }

    /// Where a boat's zones outside the pressure hull lie along her hull, from their `.zon`
    /// boxes (`None` without one; all `None` for ships).
    pub fn outer_spans(&self, id: UnitId) -> [Option<[f64; 2]>; 3] {
        self.rows
            .get(id.index())
            .map_or([None; 3], |r| r.outer_spans)
    }

    /// The zones outside a boat's pressure hull she has (tower, deck casing, flak, in
    /// [`OUTER_ZONES`] order; `None` for one she lacks; all `None` for ships).
    pub fn outer_zones(&self, id: UnitId) -> [Option<OuterZone>; 3] {
        self.rows.get(id.index()).map_or([None; 3], |r| r.outer)
    }

    /// Structure damage share 0..1 of a boat location: a pressure-hull compartment's or an
    /// outer zone's (tower, deck casing, flak); 0 for anything else.
    pub fn location_damage(&self, id: UnitId, at: crate::crew::Compartment) -> f64 {
        let Some(row) = self.rows.get(id.index()) else {
            return 0.0;
        };
        if let Some(c) = equipment::hull_index(at).filter(|&c| c < row.zone_damage.len()) {
            let hp = row.zone(c).hit_points * ZONE_HP_SCALE;
            return if hp > 0.0 {
                (row.zone_damage[c] / hp).clamp(0.0, 1.0)
            } else {
                0.0
            };
        }
        equipment::outer_index(at).map_or(0.0, |k| row.outer_share(k))
    }

    /// Damages a boat location's structure to `share` 0..1 of its hit points: a
    /// pressure-hull compartment ([`DamageState::set_compartment_damage`]) or an outer zone
    /// the boat has (scripts and tests; no event, its equipment untouched).
    pub fn set_location_damage(&mut self, id: UnitId, at: crate::crew::Compartment, share: f64) {
        if let Some(c) = equipment::hull_index(at) {
            self.set_compartment_damage(id, c, share);
            return;
        }
        if let Some(row) = self.rows.get_mut(id.index())
            && let Some(k) = equipment::outer_index(at)
            && let Some(z) = row.outer[k]
        {
            row.outer_damage[k] = share.clamp(0.0, 1.0) * z.hit_points * ZONE_HP_SCALE;
        }
    }

    /// Sets where a boat's compartments lie along her hull and which she has
    /// ([`equipment::compartment_spans`]: the class's `.zon` and `[SUBMARINEn]`); the
    /// floodable volume is split anew over the compartments she has, and one she lacks
    /// holds no water and takes no hits. Ignored for ships and when no compartment is given.
    pub fn set_compartment_spans(&mut self, id: UnitId, spans: [Option<[f64; 2]>; 8]) {
        let Some(row) = self.rows.get_mut(id.index()) else {
            return;
        };
        let Some(h) = row.hull.filter(|h| h.submarine) else {
            return;
        };
        if spans.iter().all(Option::is_none) || row.capacity.len() != spans.len() {
            return;
        }
        row.spans = spans.to_vec();
        row.capacity = boat_capacities(&h, &row.zones, &row.spans);
        for (f, c) in row.flooded.iter_mut().zip(&row.capacity) {
            *f = f.min(*c);
        }
    }

    /// Whether a boat has compartment `c` (`BOAT_COMPARTMENTS` order; false for ships and
    /// out of range).
    pub fn has_compartment(&self, id: UnitId, c: usize) -> bool {
        self.rows.get(id.index()).is_some_and(|r| {
            r.hull.is_some_and(|h| h.submarine) && c < r.capacity.len() && r.present(c)
        })
    }

    /// The boat compartment at `share` of her length forward of midships (−0.5 the stern,
    /// 0.5 the bow), by her layout; `None` for ships.
    pub fn compartment_at_share(&self, id: UnitId, share: f64) -> Option<usize> {
        let row = self.rows.get(id.index())?;
        let h = row.hull.filter(|h| h.submarine)?;
        row.compartment_at(share * h.dims.length)
    }

    /// Where a boat's compartments lie along her hull (metres forward of midships,
    /// `BOAT_COMPARTMENTS` order; `None` for one she lacks; empty for ships).
    pub fn compartment_spans(&self, id: UnitId) -> Vec<Option<[f64; 2]>> {
        self.rows
            .get(id.index())
            .map(|r| r.spans.clone())
            .unwrap_or_default()
    }

    /// Sets a boat's hull armour and strength from its data: shells below the threshold
    /// no longer count against the hull, and the hull's hit points become the data's
    /// `Hit_Points` × [`HULL_POINT_HIT_POINTS`].
    pub fn set_hull_armour(&mut self, id: UnitId, armour: equipment::HullArmour) {
        if let Some(row) = self.rows.get_mut(id.index())
            && let Some(h) = row.hull.as_mut().filter(|h| h.submarine)
        {
            h.hit_points = armour.hit_points * HULL_POINT_HIT_POINTS;
            row.armour = armour.threshold();
        }
    }

    /// Sets a ship's hull armour level from her data (`ArmorLevel` of her `.zon`'s hull
    /// record) with the set's armour rule: the bar a cargo blast, a depth charge and a shell
    /// meet on her hull ([`explode`]).
    /// Her hit points come from the same record at spawn. Boats keep
    /// [`Self::set_hull_armour`].
    pub fn set_ship_armour(&mut self, id: UnitId, level: f64, rule: equipment::Penetration) {
        if let Some(row) = self.rows.get_mut(id.index())
            && row.hull.as_ref().is_some_and(|h| !h.submarine)
        {
            row.armour = (level * rule.factor).max(0.0);
            row.penetration = rule;
        }
    }

    /// Gives a ship the zone state of her flotation `plan` ([`super::flotation`]; `None`:
    /// she floods by her holes). A ship that already has the same zones keeps their state
    /// (fitted again after a load or when her group is set up anew).
    pub(crate) fn fit_flotation(&mut self, id: UnitId, plan: Option<&flotation::FloatPlan>) {
        let Some(row) = self.rows.get_mut(id.index()) else {
            return;
        };
        let (Some(hull), Some(flood)) = (row.hull, row.flood.as_mut()) else {
            return;
        };
        let Some(m) = hull.ship else { return };
        match plan {
            Some(p) if flood.zones.len() == p.boxes.len() => {}
            Some(p) => {
                flood.zones = vec![flotation::ZoneWater::default(); p.boxes.len()];
                flood.lean = vec![0.0; m.compartments];
            }
            None => {
                flood.zones.clear();
                flood.lean.clear();
                flood.zone_water = 0.0;
            }
        }
    }

    /// The flotation zones' state of a ship (empty: she floods by her holes).
    pub fn flotation_zones(&self, id: UnitId) -> &[flotation::ZoneWater] {
        self.rows
            .get(id.index())
            .and_then(|r| r.flood.as_ref())
            .map_or(&[], |f| f.zones.as_slice())
    }

    /// [`flotation_zones`](Self::flotation_zones), to set by hand (tests).
    #[cfg(test)]
    pub(crate) fn flotation_zones_mut(&mut self, id: UnitId) -> &mut [flotation::ZoneWater] {
        self.rows
            .get_mut(id.index())
            .and_then(|r| r.flood.as_mut())
            .map_or(&mut [], |f| f.zones.as_mut_slice())
    }

    /// The set's `Armor Level Factor` for `id` (4 without armour data).
    pub(crate) fn armour_factor(&self, id: UnitId) -> f64 {
        self.rows
            .get(id.index())
            .map_or(4.0, |r| r.penetration.factor)
    }

    /// Mass of the water in `id`'s hull (kg: its flooded volume × the sea's density), added
    /// to the hull's mass in a collision (`documentation/simulation/collisions.md`;
    /// "The figure's unit").
    pub fn flood_mass(&self, id: UnitId) -> f64 {
        self.rows.get(id.index()).map_or(0.0, |r| {
            r.flooded_total().max(0.0) * crate::physics::vertical::WATER_DENSITY
        })
    }

    /// A unit's hull hit points (0 without a hull).
    pub fn hull_hit_points(&self, id: UnitId) -> f64 {
        self.rows
            .get(id.index())
            .and_then(|r| r.hull)
            .map_or(0.0, |h| h.hit_points)
    }

    /// A boat hull's armour × the armour factor, held against a shell's penetration (`AP`)
    /// (0: every hit; [`set_hull_armour`](Self::set_hull_armour)).
    pub fn hull_armour(&self, id: UnitId) -> f64 {
        self.rows.get(id.index()).map_or(0.0, |r| r.armour)
    }

    /// Share of a shell of penetration `penetration` (`AP`) that gets through a boat's
    /// hull (1 for ships and boats without hull data; [`equipment::Penetration::share`]).
    pub fn hull_share(&self, id: UnitId, penetration: f64) -> f64 {
        let Some(row) = self.rows.get(id.index()) else {
            return 1.0;
        };
        if !row.hull.as_ref().is_some_and(|h| h.submarine) {
            return 1.0;
        }
        row.penetration
            .share(Some(row.armour / row.penetration.factor), penetration)
    }

    /// A boat's compartment zones, stern first (empty for ships).
    pub fn compartment_zones(&self, id: UnitId) -> &[CompartmentZone] {
        self.rows.get(id.index()).map_or(&[], |r| &r.zones)
    }

    /// A boat's equipment (empty for ships).
    pub fn equipment(&self, id: UnitId) -> &[EquipmentDef] {
        self.rows.get(id.index()).map_or(&[], |r| &r.equipment)
    }

    /// Health 0..1 of one equipment item by slot (1 if the boat has no such slot); 0 when
    /// destroyed or not working.
    pub fn equipment_health(&self, id: UnitId, slot: u16) -> f64 {
        let Some(row) = self.rows.get(id.index()) else {
            return 1.0;
        };
        row.equipment
            .iter()
            .position(|e| e.slot == slot)
            .map_or(1.0, |k| row.item_health(k))
    }

    /// Remaining health 0..1 of one equipment item by slot (1 if the boat has no such
    /// slot): 0 only when destroyed, whether or not the item still works.
    pub fn equipment_condition(&self, id: UnitId, slot: u16) -> f64 {
        let Some(row) = self.rows.get(id.index()) else {
            return 1.0;
        };
        row.equipment
            .iter()
            .position(|e| e.slot == slot)
            .map_or(1.0, |k| row.item_condition(k))
    }

    /// Sets one item's health 0..1 by slot (scripts and tests; no event); 0 destroys a
    /// `Destructible` item.
    pub fn set_equipment_health(&mut self, id: UnitId, slot: u16, health: f64) {
        let Some(row) = self.rows.get_mut(id.index()) else {
            return;
        };
        if let Some(k) = row.equipment.iter().position(|e| e.slot == slot) {
            let h = health.clamp(0.0, 1.0);
            row.item_damage[k] = (1.0 - h) * row.equipment[k].hit_points * ZONE_HP_SCALE;
            row.item_destroyed[k] = h <= 0.0 && row.equipment[k].destructible;
            row.item_status[k] = SystemStatus::of(h, row.item_destroyed[k]);
        }
    }

    /// Opens a scripted breach of `rate` m³/s in a boat compartment, the same at any depth
    /// (the crew cannot seal it; scripts and tests only; no event).
    pub fn add_breach(&mut self, id: UnitId, compartment: usize, rate: f64) {
        if let Some(b) = self
            .rows
            .get_mut(id.index())
            .and_then(|r| r.breach.get_mut(compartment))
        {
            *b += rate.max(0.0);
        }
    }

    /// Damages a boat compartment's structure to `share` 0..1 of its hit points (scripts
    /// and tests; no event, its equipment untouched).
    pub fn set_compartment_damage(&mut self, id: UnitId, compartment: usize, share: f64) {
        if let Some(row) = self.rows.get_mut(id.index())
            && compartment < row.zone_damage.len()
        {
            let hp = row.zone(compartment).hit_points;
            row.zone_damage[compartment] = share.clamp(0.0, 1.0) * hp * ZONE_HP_SCALE;
        }
    }

    /// Destroys a boat compartment (scripts and tests; no event): wrecked, it floods in its
    /// `FloodingTime` and is not repaired at sea.
    pub fn destroy_compartment(&mut self, id: UnitId, compartment: usize) {
        if let Some(row) = self.rows.get_mut(id.index())
            && compartment < row.zone_damage.len()
            && row.present(compartment)
            && !row.destroyed[compartment]
        {
            let z = *row.zone(compartment);
            row.zone_damage[compartment] = z.hit_points * ZONE_HP_SCALE;
            row.destroyed[compartment] = true;
            row.inflow[compartment] += row.capacity[compartment] / z.flooding_time.max(1.0);
        }
    }

    /// The damage-control state of a boat.
    pub fn repair_state(&self, id: UnitId) -> RepairState {
        self.rows
            .get(id.index())
            .map_or_else(RepairState::default, |r| r.repair)
    }

    /// The boat's bilge pumps are running (heard by the enemy; submarines).
    pub fn pumping(&self, id: UnitId) -> bool {
        self.rows.get(id.index()).is_some_and(|r| r.pumping)
    }

    /// How a lost surface ship went down (`None` while afloat and for submarines).
    pub fn loss_mode(&self, id: UnitId) -> Option<LossMode> {
        self.rows.get(id.index())?.loss
    }

    /// A surface ship's flooding model (`None` for submarines and torpedoes).
    pub fn ship_model(&self, id: UnitId) -> Option<ShipModel> {
        self.rows.get(id.index())?.hull?.ship
    }

    /// A flooding surface ship's posture: sinkage (m), trim and list (rad, as `Body`
    /// pitch and roll) and effective metacentric height (m). `None` for submarines.
    pub fn posture(&self, id: UnitId) -> Option<Posture> {
        let f = self.rows.get(id.index())?.flood.as_ref()?;
        Some(Posture {
            sinkage: f.sinkage,
            trim: f.trim,
            list: f.list,
            gm: f.gm,
            broken: f.broken,
        })
    }

    /// Flood water as a share of the reserve buoyancy (0 dry). A ship is lost by her
    /// flooding model before it reaches 1; a boat's rooms together hold the sum of their
    /// `Flotability` shares (stock 1.64, the packs about 2.1), and she is not lost by the
    /// water as such: it is weight the physics carries ([`DamageState::loads`]).
    pub fn flooding(&self, id: UnitId) -> f64 {
        let row = &self.rows[id.index()];
        row.hull
            .map_or(0.0, |h| row.flooded_total() / h.reserve.max(1e-9))
    }

    /// Whether a lost boat went down by flooding: her flood water was at least
    /// [`FLOOD_LOSS_SHARE`] of her reserve when her hull gave out (the loss reason "by
    /// flooding" the data's text names). False for ships, live units and units without a
    /// hull.
    pub fn lost_by_flooding(&self, id: UnitId) -> bool {
        self.rows.get(id.index()).is_some_and(|r| {
            r.sinking.is_some()
                && r.hull.is_some_and(|h| h.submarine)
                && self.flooding(id) >= FLOOD_LOSS_SHARE
        })
    }

    /// Number of compartments and how full each is (0..1), stern first.
    pub fn compartments(&self, id: UnitId) -> Vec<f64> {
        let row = &self.rows[id.index()];
        row.flooded
            .iter()
            .zip(&row.capacity)
            .map(|(f, c)| f / c)
            .collect()
    }

    /// Whether any compartment holds water: some value of [`Self::compartments`] is above
    /// 0, without building the list.
    pub fn holds_water(&self, id: UnitId) -> bool {
        let row = &self.rows[id.index()];
        row.flooded
            .iter()
            .zip(&row.capacity)
            .any(|(f, c)| f / c > 0.0)
    }

    /// Health 0..1 of a boat system: the mean working health of its equipment items (an
    /// item not working or destroyed counts 0); 1 for units without it.
    pub fn system_health(&self, id: UnitId, system: BoatSystem) -> f64 {
        self.rows
            .get(id.index())
            .map_or(1.0, |row| row.system_health(system))
    }

    /// Sets a boat system's health 0..1: every item of it (scenario scripts and tests; no
    /// event; items are not destroyed). Ignored for units without the system.
    pub fn set_system_health(&mut self, id: UnitId, system: BoatSystem, health: f64) {
        let Some(row) = self.rows.get_mut(id.index()) else {
            return;
        };
        let h = health.clamp(0.0, 1.0);
        for k in 0..row.equipment.len() {
            if row.equipment[k].system == Some(system) {
                row.item_damage[k] = (1.0 - h) * row.equipment[k].hit_points * ZONE_HP_SCALE;
                row.item_destroyed[k] = false;
                row.item_status[k] = SystemStatus::of(h, false);
            }
        }
    }

    /// Opens a scripted leak of `rate` m³/s in a compartment, the same at any depth (the crew
    /// seals it over time; scenario scripts and tests only; no event).
    pub fn add_leak(&mut self, id: UnitId, compartment: usize, rate: f64) {
        if let Some(l) = self
            .rows
            .get_mut(id.index())
            .and_then(|r| r.leak.get_mut(compartment))
        {
            *l += rate.max(0.0);
        }
    }

    /// Puts `volume` m³ of water into a compartment, up to its capacity (scenario scripts
    /// and tests).
    pub fn add_water(&mut self, id: UnitId, compartment: usize, volume: f64) {
        if let Some(row) = self.rows.get_mut(id.index())
            && let (Some(f), Some(c)) = (
                row.flooded.get_mut(compartment),
                row.capacity.get(compartment),
            )
        {
            *f = (*f + volume.max(0.0)).min(*c);
        }
    }

    /// Reserve buoyancy of a unit in m³ (a ship flooded beyond it is lost; a boat's rooms
    /// hold their `Flotability` shares of it; 0 without a hull).
    pub fn reserve_buoyancy(&self, id: UnitId) -> f64 {
        self.rows
            .get(id.index())
            .and_then(|r| r.hull)
            .map_or(0.0, |h| h.reserve)
    }

    /// Every boat system with its health 0..1 (empty for ships).
    pub fn systems(&self, id: UnitId) -> Vec<(BoatSystem, f64)> {
        let Some(row) = self.rows.get(id.index()) else {
            return Vec::new();
        };
        if row.equipment.is_empty() {
            return Vec::new();
        }
        BoatSystem::ALL
            .iter()
            .map(|&s| (s, row.system_health(s)))
            .collect()
    }

    /// Flooding not under control in unit `id`'s hull: a leak or a hole the crew is still
    /// working on, or water the crew cannot stop coming in faster than the pumps clear it
    /// (`RepairState::uncontrolled`). A breach the crew clears as fast as it comes in is under control,
    /// though it is not sealed at sea.
    pub fn flooding_unchecked(&self, id: UnitId) -> bool {
        let Some(row) = self.rows.get(id.index()) else {
            return false;
        };
        row.repair.uncontrolled
            || (0..row.zones.len()).any(|c| row.leak[c] > 1e-4 || row.hole_inflow(c) > 0.0)
    }

    /// The boat's compartments for the damage screen (empty for ships).
    pub fn compartment_views(&self, id: UnitId) -> Vec<CompartmentView> {
        let Some(row) = self.rows.get(id.index()) else {
            return Vec::new();
        };
        if !row.hull.is_some_and(|h| h.submarine) {
            return Vec::new();
        }
        row.zones
            .iter()
            .enumerate()
            .map(|(c, z)| CompartmentView {
                name: z.name,
                flooding: row.fill(c),
                damage: (row.zone_damage[c] / (z.hit_points * ZONE_HP_SCALE)).clamp(0.0, 1.0),
                leaking: row.leak[c] > 1e-4
                    || row.inflow[c] > 0.0
                    || row.breach[c] > 0.0
                    || row.hole_inflow(c) > 0.0,
                destroyed: row.destroyed[c],
            })
            .collect()
    }

    /// The effective crush depth (m, at the centre of gravity's depth: a boat's keel datum
    /// less her `gc_height`, a ship's keel less her `KG`; [`crush_limit`]): a boat's from
    /// her hull's own crush depth (`.zon` `CrashDepth`, else the class's `MaxDepth`;
    /// `documentation/simulation/damage.md`) with the hull's own spread once per mission on the
    /// player's boat in a data set that does so ([`crush_spread`]); a ship's from her `.zon` hull
    /// record ([`ship_crush`]). `None` for a ship without a record.
    pub fn crush_depth(&self, id: UnitId) -> Option<f64> {
        let row = self.rows.get(id.index())?;
        let h = row.hull?;
        let left = (1.0 - row.damage / h.hit_points).clamp(0.0, 1.0);
        let own = match (h.record, row.depths) {
            (Some(r), _) if !h.submarine => r.crash_depth,
            (_, Some(d)) if h.submarine => {
                row.hull_crush.map_or(d.max, |c| c.depth)
                    * (1.0 + row.crush_spread.0.unwrap_or(0.0))
            }
            _ => return None,
        };
        Some(crush_limit(own, left))
    }

    /// True once the unit is lost and its wreck is moving or resting.
    pub fn is_sinking(&self, id: UnitId) -> bool {
        self.rows[id.index()].sinking.is_some()
    }

    /// Share of the engines' speed a ship can still make, 0..1 (for physics, in play and out
    /// of it, and for her convoy): her screws' revolution share by their engine rooms' damage
    /// ([`DamageState::screw_share`]) × (1 − 2 × min(x, ½)) for her flooding x
    /// ([`DamageState::ship_flooding`]; *reference*). A boat's flooding costs no speed here:
    /// it cuts the revolutions of the screws its engine rooms drive
    /// ([`DamageState::revolution_share`]); 1 for boats.
    pub fn speed_factor(&self, id: UnitId) -> f64 {
        let boat = self
            .rows
            .get(id.index())
            .and_then(|r| r.hull)
            .is_some_and(|h| h.submarine);
        if boat {
            return 1.0;
        }
        // Nearly every ship is whole and dry, and she is asked several times a tick.
        let zones = self.flotation_zones(id);
        if zones.iter().all(|w| w.wreck <= 0.0 && w.fill <= 0.0) {
            return ship_flood_throttle(self.flooding(id));
        }
        self.screw_share(id) * ship_flood_throttle(self.ship_flooding(id))
    }

    /// A ship's flooding x for her throttle ([`ship_flood_throttle`]): the sum of her zones'
    /// fill × `Flotability` in hundredths ([`flotation::held`]; *reference*), or her flooded
    /// share of the reserve where that is more (water that reached her hull outside her
    /// zones, a broken keel's; and a ship without a zone plan; *ours*).
    pub fn ship_flooding(&self, id: UnitId) -> f64 {
        let zones = self
            .keel
            .plan_ref(id)
            .map_or(0.0, |plan| flotation::held(plan, self.flotation_zones(id)));
        zones.max(self.flooding(id))
    }

    /// Ship `id`'s list as a share of her deck edge's angle (`Flood::list_share`); `None`
    /// for a unit without a ship's flooding model.
    pub fn list_share(&self, id: UnitId) -> Option<f64> {
        let row = self.rows.get(id.index())?;
        let m = row.hull?.ship?;
        Some(row.flood.as_ref()?.list_share(&m))
    }

    /// The fill 0..1 of the engine room that drives `plant` on boat `id`: the diesel room's
    /// for the diesels, the electric room's for the motors (0 for a room the boat lacks, for
    /// ships and for units without a hull).
    pub fn engine_room_flooding(&self, id: UnitId, plant: EnginePlant) -> f64 {
        let Some(row) = self.rows.get(id.index()) else {
            return 0.0;
        };
        if !row.hull.is_some_and(|h| h.submarine) {
            return 0.0;
        }
        let c = match plant {
            EnginePlant::Diesels => DIESEL_ROOM,
            EnginePlant::Motors => ELECTRIC_ROOM,
        };
        if row.present(c) { row.fill(c) } else { 0.0 }
    }

    /// The share 0..1 of each of boat `id`'s screws' revolutions `plant` can still turn:
    /// 1 less [`revolution_cut`] of the engines' damage share `engine_damage` and their
    /// room's water ([`DamageState::engine_room_flooding`]). Water in any other room costs
    /// no power. 1 for ships (their flooding is [`DamageState::speed_factor`]'s).
    pub fn revolution_share(&self, id: UnitId, plant: EnginePlant, engine_damage: f64) -> f64 {
        let boat = self
            .rows
            .get(id.index())
            .and_then(|r| r.hull)
            .is_some_and(|h| h.submarine);
        if !boat {
            return 1.0;
        }
        1.0 - revolution_cut(engine_damage, self.engine_room_flooding(id, plant))
    }
}

/// A boat's engine plant whose room's water cuts its screws ([`DamageState::revolution_share`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EnginePlant {
    /// The diesels (the diesel room).
    Diesels,
    /// The electric motors (the electric room).
    Motors,
}

/// The electric room's index in [`BOAT_COMPARTMENTS`].
pub const ELECTRIC_ROOM: usize = 1;
/// The diesel room's index in [`BOAT_COMPARTMENTS`].
pub const DIESEL_ROOM: usize = 2;

/// Fill of an engine room below which its water costs its screws nothing (*reference*).
pub const ENGINE_FLOOD_START: f64 = 0.2;
/// Revolutions lost per share of an engine room's fill above [`ENGINE_FLOOD_START`]: none at
/// a fifth, all at seven tenths (*reference*).
pub const ENGINE_FLOOD_SLOPE: f64 = 2.0;

/// The share 0..1 cut off a screw's revolutions: the larger of its engines' damage share
/// `engine_damage` and its engine room's water, 2 × (fill − 0.2) held to 0..1 (*reference*;
/// the two never add). The cut is on the revolutions, so the push falls with their cube.
pub fn revolution_cut(engine_damage: f64, flood: f64) -> f64 {
    let water = (ENGINE_FLOOD_SLOPE * (flood - ENGINE_FLOOD_START)).clamp(0.0, 1.0);
    engine_damage.clamp(0.0, 1.0).max(water)
}

/// A ship's throttle loss per share of her reserve flooded (*reference*).
pub const SHIP_FLOOD_THROTTLE_LOSS: f64 = 2.0;

/// The share of her throttle a ship keeps at flooding `x` ([`DamageState::ship_flooding`]):
/// 1 − 2 × min(x, ½), nothing from a half on (*reference*).
pub fn ship_flood_throttle(x: f64) -> f64 {
    1.0 - SHIP_FLOOD_THROTTLE_LOSS * x.clamp(0.0, 0.5)
}

/// The factor on the damage a hit does to `unit`: on the player's submarine with the realism
/// switch `RealisticVulnerability` on and the fidelity switch `realistic_damage_factors` on
/// (an OpenSH extra, off in Faithful) the tunable `damage.realistic_vulnerability`
/// ([`REALISTIC_VULNERABILITY`], *guess*), else 1: in Faithful the realism switch only
/// counts toward the realism percentage. Hits of every kind (torpedoes, explosions, depth
/// charges and mines, shells, collisions, the sea floor) take it on the hull, the
/// compartments and the equipment; fire, flooding and the sea's pressure below the crush
/// depth do not.
pub fn vulnerability(state: &SimState, unit: UnitId) -> f64 {
    let i = unit.index();
    let boat = state.units.get(i).is_some_and(|u| u.player)
        && state
            .damage
            .rows
            .get(i)
            .and_then(|r| r.hull)
            .is_some_and(|h| h.submarine);
    if boat
        && state.realism.realistic_vulnerability
        && state
            .fidelity
            .on(crate::fidelity::Switch::RealisticDamageFactors)
    {
        state
            .tunables
            .get(crate::tunables::Tunable::RealisticVulnerability)
    } else {
        1.0
    }
}

/// Loads a boat's equipment from the data (`Basic.cfg`, `Zones.cfg`) for its class and
/// gives it to the boat ([`DamageState::set_equipment`]). Ships are left alone.
pub fn load_equipment(
    vfs: &opensh_vfs::Vfs,
    state: &mut SimState,
    unit: UnitId,
) -> Result<(), crate::data::DataError> {
    let class = state.class_of(unit);
    if !matches!(class.params, ClassParams::Submarine(_)) {
        return Ok(());
    }
    let model = class.model.clone();
    let eq = BoatEquipment::load(vfs, &class.name.clone())?;
    let length = match &class.params {
        ClassParams::Submarine(p) => p.ship.hull.length,
        _ => 0.0,
    };
    let spans = equipment::compartment_spans(vfs, &model, &eq.hull_present, length);
    let outer = equipment::outer_spans(vfs, &model, &eq.outer);
    state.damage.set_equipment(unit, eq);
    state.damage.set_compartment_spans(unit, spans);
    state.damage.set_outer_spans(unit, outer);
    crate::fire::set_boat_compartments(vfs, state, unit, &spans);
    if let Some(armour) = equipment::HullArmour::load(vfs, &model) {
        state.damage.set_hull_armour(unit, armour);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The cut is the larger of the engines' damage and the room's water above a fifth, at
    /// twice its excess: nothing at 20 %, half at 45 %, all from 70 %; the two never add.
    #[test]
    fn the_revolution_cut_is_the_larger_of_damage_and_water() {
        assert_eq!(revolution_cut(0.0, 0.0), 0.0);
        assert_eq!(revolution_cut(0.0, 0.2), 0.0);
        assert!((revolution_cut(0.0, 0.45) - 0.5).abs() < 1e-12);
        assert!((revolution_cut(0.0, 0.7) - 1.0).abs() < 1e-12);
        assert_eq!(revolution_cut(0.0, 1.0), 1.0);
        assert!((revolution_cut(0.3, 0.3) - 0.3).abs() < 1e-12);
        assert!((revolution_cut(0.3, 0.5) - 0.6).abs() < 1e-12);
        assert_eq!(revolution_cut(1.5, -1.0), 1.0);
        // On the revolutions: the push, with their cube, keeps an eighth at half.
        let r = 1.0 - revolution_cut(0.0, 0.45);
        assert!((r * r * r - 0.125).abs() < 1e-12);
    }

    /// A ship keeps 1 − 2x of her throttle at flooding x, nothing from a half on.
    #[test]
    fn the_ships_throttle_falls_twice_as_fast_as_her_flooding() {
        assert_eq!(ship_flood_throttle(0.0), 1.0);
        assert!((ship_flood_throttle(0.2) - 0.6).abs() < 1e-12);
        assert!((ship_flood_throttle(0.25) - 0.5).abs() < 1e-12);
        assert_eq!(ship_flood_throttle(0.5), 0.0);
        assert_eq!(ship_flood_throttle(0.8), 0.0);
        assert_eq!(ship_flood_throttle(-1.0), 1.0);
    }

    /// A boat's flood water: no shortcut to her loss, no cap at one reserve, no speed lost
    /// by water outside her engine rooms.
    #[test]
    fn a_boats_flood_water_is_not_capped_at_her_reserve() {
        let dims = HullProfile {
            length: 67.1,
            beam: 6.2,
            draft: 4.8,
            height: 9.6,
            displacement: 761.0,
        };
        let mut state = DamageState::default();
        state
            .rows
            .push(Row::new(Some(Hull::boat(dims, Some(100.0))), None));
        let id = UnitId(0);
        for c in 0..8 {
            state.add_water(id, c, 1.0e6);
        }
        assert!(
            (state.flooding(id) - 1.64).abs() < 1e-9,
            "{}",
            state.flooding(id)
        );
        assert_eq!(state.speed_factor(id), 1.0);
        assert_eq!(state.revolution_share(id, EnginePlant::Diesels, 0.0), 0.0);
        assert!(!state.lost_by_flooding(id), "afloat: not lost");
    }
}
