//! The load points a unit's damage puts on its hull (part of [`super`]): for a boat, the
//! water in each room as a weight at the room's own place; for a ship, the water of each
//! flotation zone at its box's centre and the rest of her compartments' water at each
//! compartment (a ship without a zone plan has only her compartments: the box set from her
//! hull's dimensions, `ship::ShipModel`). The damage model publishes them
//! ([`DamageState::loads`], [`DamageState::ship_load`]); the boat's vertical step and the
//! ship's buoyant body (`physics::ship_body`) carry them as forces at their points, so the
//! water trims and lists the hull as well as making her heavy. The systems share nothing
//! else: each is testable alone, and the loads of one unit never depend on another's.

use super::*;

/// The most load points a unit carries (a boat's rooms, [`BOAT_COMPARTMENTS`], fit; a
/// ship's zones and compartments past it are merged into the nearest point,
/// [`Loads::push_merged`]).
pub const MAX_LOADS: usize = 2 * BOAT_COMPARTMENTS.len();

/// One weight on a hull.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct LoadPoint {
    /// Mass (kg): its weight acts straight down at the point, and the hull moves it with her.
    pub mass: f64,
    /// Metres forward of the body's reference point, the hull frame hits and the rooms'
    /// spans use ([`DamageState::compartment_spans`]).
    pub along: f64,
    /// Metres to starboard of the centreline (a boat's rooms span the beam: 0).
    pub across: f64,
}

/// The load points of one unit this tick (at most [`MAX_LOADS`]; none for units without a
/// hull). Fixed-size, so it is copied without allocating.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Loads {
    points: [LoadPoint; MAX_LOADS],
    len: usize,
}

impl Loads {
    /// No loads.
    pub const NONE: Loads = Loads {
        points: [LoadPoint {
            mass: 0.0,
            along: 0.0,
            across: 0.0,
        }; MAX_LOADS],
        len: 0,
    };

    /// Adds a load point; false (and nothing added) once [`MAX_LOADS`] are held.
    pub fn push(&mut self, point: LoadPoint) -> bool {
        if self.len >= MAX_LOADS {
            return false;
        }
        self.points[self.len] = point;
        self.len += 1;
        true
    }

    /// Adds a load point; once [`MAX_LOADS`] are held it joins the nearest one along the
    /// hull at their common centre of mass, so the mass and both first moments stay
    /// exact. A point without mass is dropped.
    pub fn push_merged(&mut self, point: LoadPoint) {
        if point.mass <= 0.0 || self.push(point) {
            return;
        }
        let Some(near) = self.points[..self.len].iter_mut().min_by(|a, b| {
            (a.along - point.along)
                .abs()
                .total_cmp(&(b.along - point.along).abs())
        }) else {
            return;
        };
        let mass = near.mass + point.mass;
        near.along = (near.along * near.mass + point.along * point.mass) / mass;
        near.across = (near.across * near.mass + point.across * point.mass) / mass;
        near.mass = mass;
    }

    /// The load points.
    pub fn as_slice(&self) -> &[LoadPoint] {
        &self.points[..self.len]
    }

    /// Their mass together (kg).
    pub fn mass(&self) -> f64 {
        self.as_slice().iter().map(|p| p.mass).sum()
    }

    /// Their first moment along the hull (kg·m, + forward of the reference point).
    pub fn moment(&self) -> f64 {
        self.as_slice().iter().map(|p| p.mass * p.along).sum()
    }

    /// Their first moment across the hull (kg·m, + to starboard).
    pub fn moment_across(&self) -> f64 {
        self.as_slice().iter().map(|p| p.mass * p.across).sum()
    }
}

/// What a ship's damage puts on her buoyant body this tick (`physics::ship_body`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShipLoad {
    /// Her flooding model (the hull's figures the body is built from).
    pub model: ShipModel,
    /// Her water as load points ([`Row::ship_loads`]).
    pub loads: Loads,
    /// Her effective metacentric height (m): the static balance of her water
    /// ([`ship::Flood::gm`]), her intact one while dry.
    pub gm: f64,
    /// She is lost: her hull open to the sea ([`ship::Flood::open_lost`]).
    pub lost: bool,
}

/// The weight (kg) of a boat room's water: its `Flotability` in hundredths × the boat's
/// reserve (kg) × its fill 0..1 (*data*: `Zones.cfg` `Flotability`, the `.sim` reserve, the
/// submerged less the surfaced displacement). A full stock control room (30) of a boat with a
/// reserve of 104 t weighs about 31 t.
pub fn room_weight(flotability: f64, reserve: f64, fill: f64) -> f64 {
    room_volume(flotability, reserve) * fill.clamp(0.0, 1.0)
}

impl Row {
    /// The boat's room water as load points: each room that holds water, its weight
    /// ([`room_weight`]: the flooded volume as sea water) at the middle of its span along
    /// the hull, on the centreline. None for ships.
    pub(super) fn loads(&self) -> Loads {
        let mut loads = Loads::NONE;
        if !self.hull.is_some_and(|h| h.submarine) {
            return loads;
        }
        for (c, &water) in self.flooded.iter().enumerate() {
            let Some([lo, hi]) = self.spans.get(c).copied().flatten() else {
                continue;
            };
            if water <= 0.0 {
                continue;
            }
            loads.push(LoadPoint {
                mass: water * crate::physics::vertical::WATER_DENSITY,
                along: 0.5 * (lo + hi),
                across: 0.0,
            });
        }
        loads
    }
}

impl Row {
    /// A ship's water as load points: each zone box of her plan that holds water, its
    /// share of her reserve × its fill as sea water ([`flotation::FloatPlan::holds`]) at
    /// the box's centre (forward of the reference point, to starboard: where the zone
    /// lies); and the water of each compartment that the zones did not bring
    /// ([`ship::Flood::zoned`]) at the compartment's middle, off the centre line by the
    /// static balance's lever ([`ship::Flood::compartment_weights`]). The weights come to
    /// [`MAX_LOADS`] points at most, merged by place. None for boats and dry ships.
    pub(super) fn ship_loads(&self, plan: Option<&flotation::FloatPlan>) -> Loads {
        let mut loads = Loads::NONE;
        let (Some(m), Some(flood)) = (self.hull.and_then(|h| h.ship), self.flood.as_ref()) else {
            return loads;
        };
        let density = crate::physics::vertical::WATER_DENSITY;
        let skip: &[f64] = match plan.filter(|_| flood.zoned()) {
            Some(plan) => {
                let reserve = m.reserve();
                for (k, (b, w)) in plan.boxes.iter().zip(&flood.zones).enumerate() {
                    let volume = w.fill * plan.holds(k) * reserve;
                    loads.push_merged(LoadPoint {
                        mass: volume * density,
                        along: -b.centre.z,
                        across: b.centre.x,
                    });
                }
                &flood.zoned
            }
            None => &[],
        };
        for (_, t, along, across) in flood.compartment_weights(&m, &self.flooded, skip) {
            loads.push_merged(LoadPoint {
                mass: t * 1000.0,
                along,
                across,
            });
        }
        loads
    }
}

impl DamageState {
    /// The load points unit `id`'s damage puts on its hull now ([`Loads`]): a boat's room
    /// water at each room's place, a ship's zone and compartment water at theirs
    /// ([`Row::ship_loads`]); none for units without a hull.
    pub fn loads(&self, id: UnitId) -> Loads {
        let Some(row) = self.rows.get(id.index()) else {
            return Loads::NONE;
        };
        if row.hull.is_some_and(|h| h.submarine) {
            row.loads()
        } else {
            row.ship_loads(self.keel.plan_ref(id))
        }
    }

    /// What ship `id`'s damage puts on her buoyant body now ([`ShipLoad`]); `None` for
    /// boats and units without a ship's hull.
    pub fn ship_load(&self, id: UnitId) -> Option<ShipLoad> {
        let row = self.rows.get(id.index())?;
        let model = row.hull?.ship?;
        let gm = row.flood.as_ref().map_or(model.gm, |f| f.gm);
        Some(ShipLoad {
            model,
            loads: row.ship_loads(self.keel.plan_ref(id)),
            gm,
            lost: row.loss.is_some(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn boat(reserve_t: f64) -> Row {
        let dims = HullProfile {
            length: 67.1,
            beam: 6.2,
            draft: 4.8,
            height: 9.6,
            displacement: 761.0,
        };
        let reserve = reserve_t * 1000.0 / crate::physics::vertical::WATER_DENSITY;
        Row::new(Some(Hull::boat(dims, Some(reserve))), None)
    }

    /// A full room weighs its `Flotability` in hundredths of the reserve, wherever it lies
    /// and whatever the other rooms hold: the stock control room (30) of a 104 t reserve
    /// 31.2 t, the radio room (12) 12.5 t; half full half that.
    #[test]
    fn a_rooms_weight_follows_its_flotability_and_the_reserve() {
        let mut row = boat(104.0);
        let control = 4;
        let radio = 5;
        assert_eq!(row.zone(control).flotability, 30.0);
        assert_eq!(row.zone(radio).flotability, 12.0);
        row.flooded[control] = row.capacity[control];
        row.flooded[radio] = 0.5 * row.capacity[radio];
        let loads = row.loads();
        assert_eq!(loads.as_slice().len(), 2);
        let [radio_load, control_load] = [loads.as_slice()[1], loads.as_slice()[0]];
        assert!(
            (control_load.mass - 31_200.0).abs() < 1.0,
            "{control_load:?}"
        );
        assert!(
            (radio_load.mass - 0.5 * 12_480.0).abs() < 1.0,
            "{radio_load:?}"
        );
        assert!((room_weight(30.0, 104_000.0, 1.0) - 31_200.0).abs() < 1e-6);
        // The rooms together hold the sum of their shares (stock 164 %), not one reserve.
        for c in 0..row.flooded.len() {
            row.flooded[c] = row.capacity[c];
        }
        let total = row.loads().mass();
        assert!((total - 1.64 * 104_000.0).abs() < 10.0, "{total}");
        // A twice as large reserve, twice the weight.
        let mut big = boat(208.0);
        big.flooded[control] = big.capacity[control];
        assert!((big.loads().mass() - 62_400.0).abs() < 1.0);
    }

    /// Each room's weight sits at the middle of its span: the bow room's forward, the stern
    /// room's aft; a room the boat lacks and a dry room add none.
    #[test]
    fn loads_sit_at_their_rooms() {
        let mut row = boat(104.0);
        let (stern, bow) = (0, 7);
        row.flooded[bow] = row.capacity[bow];
        row.flooded[stern] = row.capacity[stern];
        let loads = row.loads();
        let [aft, fwd] = [loads.as_slice()[0], loads.as_slice()[1]];
        let [lo, hi] = row.spans[bow].unwrap();
        assert!((fwd.along - 0.5 * (lo + hi)).abs() < 1e-12 && fwd.along > 25.0);
        assert!(aft.along < -25.0);
        assert_eq!(fwd.across, 0.0);
        // A forward weight heavier than the aft one: the moment is forward.
        assert!(loads.moment() > 0.0);
        row.spans[stern] = None;
        assert_eq!(row.loads().as_slice().len(), 1);
    }

    #[test]
    fn the_set_holds_at_most_its_capacity() {
        let mut loads = Loads::NONE;
        for k in 0..MAX_LOADS {
            assert!(loads.push(LoadPoint {
                mass: 1.0,
                along: k as f64,
                across: 0.0,
            }));
        }
        assert!(!loads.push(LoadPoint::default()));
        assert_eq!(loads.mass(), MAX_LOADS as f64);
    }
}
