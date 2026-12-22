//! A ship's machinery damage from her zone plan: each screw's engine room and propeller, and
//! her rudder (part of [`super`]).
//!
//! The zone types of `data/Zones.cfg` say what a box is (*reference*): the engine rooms
//! `EngineRoom`, `EngineRoomB`, `NEngineRoom`, `NEEngineRoom` and `BBEngineRoom` each drive a
//! screw (the packs' `AISEngineRoom` drives none), `Propellers` is a screw and `Rudders` a
//! rudder. A box's damage is its wreck (0..1, [`ZoneWater::wreck`]).
//!
//! The screws are her `Propellers` boxes in plan order (her engine-room boxes where she has
//! none). Screw k is driven by the engine-room boxes that fall to it in plan order: with as
//! many engine rooms as screws the k-th; with more, the k-th consecutive group (their mean
//! wreck); with fewer, the one whose share of the list covers the screw (*ours*: the data
//! pairs them by nothing else; stock's warships list as many engine rooms as screws, fore
//! to aft, each driving one shaft).

use super::{FloatPlan, ZoneWater};
use crate::UnitId;
use crate::damage::DamageState;

/// The engine-room zone types: each box of one drives a screw (*reference*).
pub const ENGINE_ZONES: [&str; 5] = [
    "EngineRoom",
    "EngineRoomB",
    "NEngineRoom",
    "NEEngineRoom",
    "BBEngineRoom",
];
/// The screw zone type (*reference*).
pub const PROPELLER_ZONE: &str = "Propellers";
/// The rudder zone type (*reference*).
pub const RUDDER_ZONE: &str = "Rudders";

/// The kind of machinery a zone type is ([`ENGINE_ZONES`], [`PROPELLER_ZONE`],
/// [`RUDDER_ZONE`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MachineryZone {
    /// An engine room driving a screw.
    Engine,
    /// A screw.
    Propeller,
    /// A rudder.
    Rudder,
}

impl MachineryZone {
    /// The kind of the zone type `name` (trimmed, any case); `None` for any other zone.
    pub fn of(name: &str) -> Option<Self> {
        let name = name.trim();
        let is = |n: &str| name.eq_ignore_ascii_case(n);
        if ENGINE_ZONES.iter().any(|n| is(n)) {
            Some(Self::Engine)
        } else if is(PROPELLER_ZONE) {
            Some(Self::Propeller)
        } else if is(RUDDER_ZONE) {
            Some(Self::Rudder)
        } else {
            None
        }
    }
}

/// One screw's damage (0..1 each).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct ScrewDamage {
    /// Her engine room's: the mean wreck of the engine-room boxes driving the screw.
    pub engine: f64,
    /// The screw's own: its `Propellers` box's wreck (0 without one).
    pub propeller: f64,
}

impl ScrewDamage {
    /// The share of the screw's revolutions left: 1 less her engine room's damage.
    pub fn revolutions(&self) -> f64 {
        1.0 - self.engine.clamp(0.0, 1.0)
    }

    /// The screw's damage as one share: 1 − (1 − engine)(1 − propeller) (*reference*).
    pub fn combined(&self) -> f64 {
        1.0 - (1.0 - self.engine.clamp(0.0, 1.0)) * (1.0 - self.propeller.clamp(0.0, 1.0))
    }
}

/// A ship's machinery damage ([`machinery()`]).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Machinery {
    /// Each screw's damage, in plan order (empty: no screws in her plan).
    pub screws: Vec<ScrewDamage>,
    /// Her rudder's damage: the mean wreck of her `Rudders` boxes (0 without one; each of two
    /// rudders alike).
    pub rudder: f64,
}

impl Machinery {
    /// Any damage to her rudder, a screw or its engine room (*reference*): she counts as
    /// damaged.
    pub fn damaged(&self) -> bool {
        self.rudder > 0.0 || self.screws.iter().any(|s| s.combined() > 0.0)
    }

    /// The share of the revolutions her screws together still turn
    /// ([`crate::physics::model::screws_revolution_share`]); 1 without screws.
    pub fn revolution_share(&self) -> f64 {
        crate::physics::model::screws_revolution_share(
            self.screws.iter().map(ScrewDamage::revolutions),
        )
    }
}

/// The wreck of box `i` (0..1; 0 without its state).
fn wreck(zones: &[ZoneWater], i: usize) -> f64 {
    zones.get(i).map_or(0.0, |w| w.wreck.clamp(0.0, 1.0))
}

/// No box is wrecked at all: all machinery is whole. Ships ask for their screws and rudder
/// several times a tick, and nearly every ship is whole, so this is asked before the zone
/// types are looked at.
fn whole(zones: &[ZoneWater]) -> bool {
    zones.iter().all(|w| w.wreck <= 0.0)
}

/// The boxes of `plan` of machinery `kind`, in plan order.
fn boxes(plan: &FloatPlan, kind: MachineryZone) -> impl Iterator<Item = usize> + '_ {
    (0..plan.boxes.len()).filter(move |&i| {
        plan.zone(i)
            .is_some_and(|z| MachineryZone::of(&z.name) == Some(kind))
    })
}

/// Whether the `j`-th of `rooms` engine rooms drives the `k`-th of `screws` screws (the
/// module's pairing, *ours*).
fn drives(j: usize, k: usize, rooms: usize, screws: usize) -> bool {
    if rooms >= screws {
        j * screws / rooms == k
    } else {
        j == k * rooms / screws
    }
}

/// Each screw's damage in `plan` with its zones' state `zones` (the module's pairing).
pub fn screws<'a>(
    plan: &'a FloatPlan,
    zones: &'a [ZoneWater],
) -> impl Iterator<Item = ScrewDamage> + 'a {
    let rooms = boxes(plan, MachineryZone::Engine).count();
    let propellers = boxes(plan, MachineryZone::Propeller).count();
    let n = if propellers > 0 { propellers } else { rooms };
    (0..n).map(move |k| {
        let (sum, count) = boxes(plan, MachineryZone::Engine)
            .enumerate()
            .filter(|&(j, _)| drives(j, k, rooms, n))
            .fold((0.0, 0usize), |(s, c), (_, i)| (s + wreck(zones, i), c + 1));
        ScrewDamage {
            engine: if count == 0 { 0.0 } else { sum / count as f64 },
            propeller: boxes(plan, MachineryZone::Propeller)
                .nth(k)
                .map_or(0.0, |i| wreck(zones, i)),
        }
    })
}

/// Her rudder's damage in `plan` with `zones`: the mean wreck of her `Rudders` boxes (0
/// without one).
pub fn rudder_damage(plan: &FloatPlan, zones: &[ZoneWater]) -> f64 {
    if whole(zones) {
        return 0.0;
    }
    let (sum, n) = boxes(plan, MachineryZone::Rudder)
        .fold((0.0, 0usize), |(s, n), i| (s + wreck(zones, i), n + 1));
    if n == 0 { 0.0 } else { sum / n as f64 }
}

/// A ship's machinery damage by `plan` with `zones` ([`screws`], [`rudder_damage`]).
pub fn machinery(plan: &FloatPlan, zones: &[ZoneWater]) -> Machinery {
    Machinery {
        screws: screws(plan, zones).collect(),
        rudder: rudder_damage(plan, zones),
    }
}

impl DamageState {
    /// Ship `id`'s machinery damage by her zone plan ([`machinery()`]); none without a plan
    /// (and for boats, whose machinery is their equipment).
    pub fn ship_machinery(&self, id: UnitId) -> Machinery {
        match self.keel.plan(id) {
            Some(plan) => machinery(&plan, self.flotation_zones(id)),
            None => Machinery::default(),
        }
    }

    /// The share of the revolutions ship `id`'s screws still turn by her engine rooms'
    /// damage ([`Machinery::revolution_share`]); 1 without a plan.
    pub fn screw_share(&self, id: UnitId) -> f64 {
        let zones = self.flotation_zones(id);
        if whole(zones) {
            return 1.0;
        }
        self.keel.plan_ref(id).map_or(1.0, |plan| {
            crate::physics::model::screws_revolution_share(
                screws(plan, zones).map(|s| s.revolutions()),
            )
        })
    }

    /// Ship `id` counts as damaged (*reference*): water in her hull, or any damage to her
    /// rudder, a screw or its engine room ([`Machinery::damaged`]). False for boats and units
    /// without a hull.
    pub fn ship_damaged(&self, id: UnitId) -> bool {
        let Some(hull) = self.rows.get(id.index()).and_then(|r| r.hull) else {
            return false;
        };
        if hull.submarine {
            return false;
        }
        self.flooding(id) > 0.0
            || self.keel.plan_ref(id).is_some_and(|plan| {
                let zones = self.flotation_zones(id);
                !whole(zones)
                    && (rudder_damage(plan, zones) > 0.0
                        || screws(plan, zones).any(|s| s.combined() > 0.0))
            })
    }
}

#[cfg(test)]
mod tests {
    use glam::DVec3;

    use super::super::{FloatBox, FloatTable, Reach};
    use super::*;

    const CFG: &str = "[Zones List]\r\n0=Main\r\n1=NEEngineRoom\r\n2=Propellers\r\n3=Rudders\r\n\
        4=AISEngineRoom\r\n\r\n\
        [Main]\r\nFlotability=60\r\nFloodingTime=600\r\nHitPoints=100\r\n\r\n\
        [NEEngineRoom]\r\nCategory=Engines Room\r\nFlotability=20\r\nFloodingTime=300\r\nHitPoints=50\r\n\r\n\
        [Propellers]\r\nCategory=Propulsion\r\nHitPoints=20\r\n\r\n\
        [Rudders]\r\nCategory=Propulsion\r\nHitPoints=10\r\n\r\n\
        [AISEngineRoom]\r\nCategory=Engines Room\r\nFlotability=1\r\nHitPoints=80\r\n";

    /// A destroyer-like plan with `rooms` engine-room boxes along the hull and `screws`
    /// propeller boxes side by side aft, one rudder and the packs' extra engine zone.
    fn plan(rooms: usize, screws: usize) -> FloatPlan {
        let t = FloatTable::parse(CFG.as_bytes());
        let b = |zone, centre: [f64; 3], afloat| FloatBox {
            zone,
            centre: DVec3::from(centre),
            half: DVec3::splat(1.0),
            armour: None,
            afloat,
        };
        let mut boxes = vec![b(0, [0.0, -1.0, -20.0], true), b(4, [0.0, -1.0, 0.0], true)];
        boxes.extend((0..rooms).map(|j| b(1, [0.0, -1.0, 10.0 - 8.0 * j as f64], true)));
        boxes.extend((0..screws).map(|k| b(2, [2.0 * k as f64 - 1.0, -2.0, 40.0], false)));
        boxes.push(b(3, [0.0, -1.0, 44.0], false));
        FloatPlan {
            boxes,
            zones: t.zones,
            hull_points: 300.0,
            reach: Reach::default(),
            penetration: t.penetration,
            seam: None,
        }
    }

    /// The zones of `p` with the wreck of each box of zone type id `zone` set by `wrecks`
    /// (in plan order; boxes past the list stay whole).
    fn wrecked(p: &FloatPlan, zone: u32, wrecks: &[f64]) -> Vec<ZoneWater> {
        let mut zones = vec![ZoneWater::default(); p.boxes.len()];
        let mut w = wrecks.iter();
        for (b, z) in p.boxes.iter().zip(&mut zones) {
            if b.zone == zone
                && let Some(&x) = w.next()
            {
                z.wreck = x;
            }
        }
        zones
    }

    #[test]
    fn the_zone_types_name_the_machinery() {
        assert_eq!(
            MachineryZone::of(" BBEngineRoom "),
            Some(MachineryZone::Engine)
        );
        assert_eq!(MachineryZone::of("engineroom"), Some(MachineryZone::Engine));
        assert_eq!(
            MachineryZone::of("Propellers"),
            Some(MachineryZone::Propeller)
        );
        assert_eq!(MachineryZone::of("Rudders"), Some(MachineryZone::Rudder));
        // The packs' engine zone drives no screw; a boat's diesel room is no ship's engine.
        assert_eq!(MachineryZone::of("AISEngineRoom"), None);
        assert_eq!(MachineryZone::of("DieselEngineRoom"), None);
    }

    #[test]
    fn each_screw_takes_its_own_engine_rooms_damage() {
        let p = plan(2, 2);
        let whole = machinery(&p, &wrecked(&p, 1, &[]));
        assert_eq!(whole.screws.len(), 2);
        assert!(!whole.damaged());
        assert_eq!(whole.revolution_share(), 1.0);
        // The forward engine room half wrecked: the first screw at half revolutions.
        let m = machinery(&p, &wrecked(&p, 1, &[0.5, 0.0]));
        assert_eq!(m.screws[0].engine, 0.5);
        assert_eq!(m.screws[1].engine, 0.0);
        assert!(m.damaged());
        // Both wrecked: no revolutions; the packs' engine zone wrecked too changes nothing.
        let mut z = wrecked(&p, 1, &[1.0, 1.0]);
        z[1].wreck = 1.0;
        assert_eq!(machinery(&p, &z).revolution_share(), 0.0);
        let mut aux = wrecked(&p, 1, &[]);
        aux[1].wreck = 1.0;
        assert!(!machinery(&p, &aux).damaged());
    }

    #[test]
    fn engine_rooms_fall_to_the_screws_in_plan_order() {
        // Four rooms, two screws: two each, their mean.
        let p = plan(4, 2);
        let m = machinery(&p, &wrecked(&p, 1, &[1.0, 0.0, 0.0, 0.5]));
        assert_eq!(m.screws[0].engine, 0.5);
        assert_eq!(m.screws[1].engine, 0.25);
        // One room, two screws: it drives both.
        let p = plan(1, 2);
        let m = machinery(&p, &wrecked(&p, 1, &[0.4]));
        assert_eq!(
            m.screws.iter().map(|s| s.engine).collect::<Vec<_>>(),
            [0.4, 0.4]
        );
        // No propeller boxes: a screw per engine room.
        let p = plan(3, 0);
        let m = machinery(&p, &wrecked(&p, 1, &[0.0, 1.0, 0.0]));
        assert_eq!(m.screws.len(), 3);
        assert_eq!(m.screws[1].engine, 1.0);
        assert_eq!(m.screws[1].propeller, 0.0);
        // No machinery at all: no screws, nothing damaged.
        let p = plan(0, 0);
        assert!(machinery(&p, &wrecked(&p, 1, &[])).screws.is_empty());
    }

    #[test]
    fn a_damaged_propeller_or_rudder_marks_her_damaged_without_costing_revolutions() {
        let p = plan(2, 2);
        let m = machinery(&p, &wrecked(&p, 2, &[0.0, 0.3]));
        assert!(m.damaged());
        assert!((m.screws[1].combined() - 0.3).abs() < 1e-12);
        assert_eq!(m.revolution_share(), 1.0);
        let s = ScrewDamage {
            engine: 0.5,
            propeller: 0.5,
        };
        assert!((s.combined() - 0.75).abs() < 1e-12);
        let r = machinery(&p, &wrecked(&p, 3, &[0.2]));
        assert!(r.damaged() && (r.rudder - 0.2).abs() < 1e-12);
        // The rudder law's efficiency reads this damage: 1 less it.
        let z = wrecked(&p, 3, &[0.2]);
        let eff = crate::physics::handling::ship_rudder_efficiency(Some(&p), &z);
        assert!((eff - (1.0 - rudder_damage(&p, &z))).abs() < 1e-12);
    }
}
