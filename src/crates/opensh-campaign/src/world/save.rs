//! The world's patrol state in a patrol save (`saves.md`, `game.campaign`): the report
//! clock, the generated orders with their packs, the other boats' attacks, the resupply
//! state and the damage of the units out of play ([`CarriedDamage`]), each deriving its save
//! (the rules, the sea and the cached contacts are left out and kept from the rebuilt
//! world). Air patrols save in `crate::air`. The contact reports themselves are transient
//! (radio lines in the log).

use std::collections::BTreeMap;

use opensh_sim::damage::HullDamage;
use opensh_sim::fire::ZoneFires;
use opensh_sim::{SimState, UnitId};

/// One unit's damage as it left play: its hull's (structure, water, flooding state and
/// machinery) and its burn zones' (damage and fires).
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct UnitDamage {
    /// The hull's (`None`: intact, or no ship).
    pub hull: Option<HullDamage>,
    /// The burn zones' (`None`: untouched).
    pub fires: Option<ZoneFires>,
}

impl UnitDamage {
    /// Unit `id`'s damage now: `None` for a unit that is not afloat in play and for an
    /// undamaged one.
    pub fn of(state: &SimState, id: UnitId) -> Option<Self> {
        let u = state.units.get(id.index())?;
        if !u.alive || u.removed {
            return None;
        }
        let d = UnitDamage {
            hull: state.damage.hull_damage(id),
            fires: state.fire.zone_fires(id),
        };
        (d.hull.is_some() || d.fires.is_some()).then_some(d)
    }

    /// Gives unit `id` (spawned again, of the class it left as) this damage.
    pub fn apply(&self, state: &mut SimState, id: UnitId) {
        if let Some(h) = &self.hull {
            state.damage.carry_hull_damage(id, h);
        }
        if let Some(f) = &self.fires {
            state.fire.carry_zone_fires(id, f);
        }
    }
}

/// The damage of units of campaign groups that left play damaged, by group
/// ([`super::pack_key`]) and unit name: a unit takes it back when it comes into play again
/// with its group, so leaving play repairs nothing. Saved with the world's patrol state.
/// A sunk unit never comes back (`super::BoatAttacks::strip`); the game drops what it kept.
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct CarriedDamage {
    groups: BTreeMap<u64, BTreeMap<String, UnitDamage>>,
}

impl CarriedDamage {
    /// Keeps unit `name`'s damage of `group` (replacing what it kept before).
    pub fn keep(&mut self, group: u64, name: &str, damage: UnitDamage) {
        self.groups
            .entry(group)
            .or_default()
            .insert(name.to_string(), damage);
    }

    /// Takes unit `name`'s damage of `group` back (it comes into play again).
    pub fn take(&mut self, group: u64, name: &str) -> Option<UnitDamage> {
        let units = self.groups.get_mut(&group)?;
        let d = units.remove(name);
        if units.is_empty() {
            self.groups.remove(&group);
        }
        d
    }

    /// The damage unit `name` of `group` keeps.
    pub fn get(&self, group: u64, name: &str) -> Option<&UnitDamage> {
        self.groups.get(&group)?.get(name)
    }

    /// The number of units keeping damage.
    pub fn len(&self) -> usize {
        self.groups.values().map(BTreeMap::len).sum()
    }

    /// No unit keeps damage.
    pub fn is_empty(&self) -> bool {
        self.groups.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::super::orders::{InterceptOrder, Pack, PackBoat, RadioLine, WorldOrders};
    use super::super::reports::{ContactKind, ContactReports};
    use super::super::resupply::ResupplyState;
    use crate::time::CampaignTime;

    fn round_trip<T>(a: &T)
    where
        T: serde::Serialize + serde::de::DeserializeOwned + Default + PartialEq + std::fmt::Debug,
    {
        let text = opensh_save::json::to_text(&opensh_save::to_value(a));
        let mut b = T::default();
        opensh_save::load_into(&mut b, &opensh_save::parse_value(&text).unwrap()).unwrap();
        assert_eq!(&b, a);
        assert_eq!(opensh_save::json::to_text(&opensh_save::to_value(&b)), text);
    }

    #[test]
    fn world_state_round_trips() {
        let t = CampaignTime::from_codes(19420601, 1230).unwrap();
        let mut r = ContactReports::new(9);
        r.slots.insert(77, 3);
        r.made = 4;
        round_trip(&r);
        let o = WorldOrders {
            seed: 9,
            orders: vec![InterceptOrder {
                group: 77,
                issued: t,
                expires: t.plus_minutes(60.0),
                kind: ContactKind::TaskForce,
                grid: "AN 1234".into(),
                last_known: glam::DVec3::new(1.0, 0.0, -2.5),
                done: Some(t),
                failed: false,
                pack: Pack {
                    boats: vec![PackBoat {
                        name: "U-99".into(),
                        arrives: t,
                        place: glam::DVec3::new(5.0, 0.0, -7.0),
                    }],
                    assembled: true,
                    failed: true,
                },
                last_report: t,
                player_holds: true,
                updated: t.plus_minutes(5.0),
            }],
            pending: vec![RadioLine {
                due: t.plus_minutes(12.0),
                text: "Pack is on the way.".into(),
            }],
            sent: 3,
            ..Default::default()
        };
        round_trip(&o);
        let s = ResupplyState {
            seed: 9,
            last_tanker: Some(t),
            supplies: 2,
            docked_at: Some("Cadiz".into()),
            alongside: Some(("Cadiz".into(), t)),
            operation: Some(("Cadiz".into(), t.plus_minutes(30.0))),
            ..Default::default()
        };
        round_trip(&s);
    }

    /// A ship of a campaign group (a cargo ship of the default 50 m hull, without zone
    /// data) spawned into `state`.
    fn ship(state: &mut opensh_sim::SimState, name: &str) -> opensh_sim::UnitId {
        use opensh_sim::physics::ShipParams;
        use opensh_sim::state::{Body, ClassParams, Side, UnitClass, UnitKind};
        let class = match state.classes.iter().position(|c| c.name == "cargo") {
            Some(k) => opensh_sim::state::ClassId(k as u32),
            None => state.add_class(UnitClass {
                name: "cargo".into(),
                model: String::new(),
                params: ClassParams::Ship(ShipParams {
                    unit_type: 102,
                    ..ShipParams::default()
                }),
            }),
        };
        state.spawn(
            name,
            UnitKind::Ship,
            Side::Allies,
            class,
            false,
            Body::default(),
        )
    }

    /// A ship that leaves play with 60 % of her hull and water in her comes back so.
    #[test]
    fn a_damaged_ship_keeps_hull_and_flooding_over_a_despawn() {
        use super::{CarriedDamage, UnitDamage};
        let mut state = opensh_sim::SimState::new(1);
        let her = ship(&mut state, "Merchant 1");
        let other = ship(&mut state, "Merchant 2");
        assert_eq!(UnitDamage::of(&state, her), None, "intact: nothing kept");
        assert!(state.damage.script_damage(her, 0.4));
        let compartments = state.damage.compartments(her).len();
        assert!(compartments > 1);
        state.damage.add_water(her, 1, 50.0);
        let integrity = state.damage.integrity(her);
        let water = state.damage.compartments(her);
        let flooding = state.damage.flooding(her);
        assert!(flooding > 0.0 && integrity <= 0.6 + 1e-9);
        // She leaves play: her damage is kept with her group, she is removed.
        let mut kept = CarriedDamage::default();
        kept.keep(
            77,
            "Merchant 1",
            UnitDamage::of(&state, her).expect("damaged"),
        );
        assert_eq!(UnitDamage::of(&state, other), None);
        opensh_sim::mission::remove_units(&mut state, &[her]);
        round_trip(&kept);
        // She comes back with her group as a new unit, and takes her damage back.
        let back = ship(&mut state, "Merchant 1");
        assert!((state.damage.integrity(back) - 1.0).abs() < 1e-12);
        kept.take(77, "Merchant 1")
            .expect("kept")
            .apply(&mut state, back);
        assert!(kept.is_empty() && kept.take(77, "Merchant 1").is_none());
        let hp = state.damage.hull_hit_points(back);
        let left = 1.0 - state.damage.hull_damage(back).unwrap().damage;
        assert!((left - 0.6).abs() < 1e-9, "{left} of {hp}");
        assert_eq!(state.damage.compartments(back), water);
        assert!((state.damage.flooding(back) - flooding).abs() < 1e-12);
        assert!((state.damage.integrity(back) - integrity).abs() < 1e-12);
    }
}
