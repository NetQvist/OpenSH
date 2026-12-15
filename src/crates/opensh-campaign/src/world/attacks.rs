//! Other U-boats attacking the convoys they meet (the observer, 2026-12-13: "AI boats
//! sometimes join an attack"; the packs' wolfpack lines, `super::text_ids`).
//!
//! Away from the player's tactical bubble the attacks are abstract: a friendly boat of the
//! layers that meets a hostile convoy (it sails in the convoy's own group as a shadower,
//! *data*, or is within the data's long contact range of it, `Contacts.cfg`
//! `[ContactRange] Long`), or a boat of the pack gathered by an intercept order once it has
//! arrived and headquarters has ordered the attack (in the dark: mod-pack documentation),
//! attacks with [`AttackRules::chance`] once per [`AttackRules::interval_min`] and
//! sinks one or two of the convoy's merchants (rolled from the seed). The ships sunk are
//! kept by group and unit name ([`BoatAttacks::gone`]): a group that streams into the bubble
//! later comes without them ([`BoatAttacks::strip`]); ships the player sinks go into the
//! same list. Groups inside the bubble are left to the simulation (the game fires the AI
//! boats' torpedoes there and credits their sinkings with [`BoatAttacks::record`]).
//!
//! Every number here is *ours* (`documentation/open-values.md`): the data has no attack
//! records for AI boats.

use std::collections::BTreeMap;

use crate::grid::GridSquare;
use crate::layers::{GroupCategory, UnitKind};
use crate::rng::{Purpose, Roll};
use crate::spawn::SpawnGroup;
use crate::time::CampaignTime;

use super::pack_key;
use super::reports::{ContactKind, ContactSizes, FriendlyBoat, kind_of};

/// The rules of the abstract attacks (all *guesses*).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AttackRules {
    /// A boat attacks at most once in this many minutes (one attack a night).
    pub interval_min: i64,
    /// Chance (percent) that a boat meeting a convoy attacks in an interval.
    pub chance: i64,
    /// Merchants sunk in one attack (least, most).
    pub ships: (u32, u32),
    /// Attacks a boat makes in a patrol (its torpedoes).
    pub max_attacks: u32,
    /// A boat this close to a convoy meets it (map metres; the game sets the data's long
    /// contact range).
    pub meet_m: f64,
    /// The data's contact sizes, which tell a convoy (the game sets `Contacts.cfg`'s).
    pub sizes: ContactSizes,
}

impl Default for AttackRules {
    fn default() -> Self {
        AttackRules {
            interval_min: 720,
            chance: 50,
            ships: (1, 2),
            max_attacks: 3,
            meet_m: 20_000.0,
            sizes: ContactSizes::default(),
        }
    }
}

/// A ship sunk by another U-boat.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SunkShip {
    /// The boat that sank it.
    pub boat: String,
    /// Its group ([`pack_key`]).
    pub group: u64,
    /// Unit name (unique in its group).
    pub name: String,
    /// Class.
    pub class: String,
    /// Tonnage (the unit cfg's `Displacement`).
    pub tonnage: f64,
    /// When.
    pub at: CampaignTime,
}

/// One abstract attack.
#[derive(Debug, Clone, PartialEq)]
pub struct BoatAttack {
    /// The boat.
    pub boat: String,
    /// The convoy's grid square.
    pub grid: String,
    /// The ships sunk.
    pub ships: Vec<SunkShip>,
}

impl BoatAttack {
    /// The radio line (OpenSH's own, [`super::text_ids::OWN_BOAT_ATTACK`]: the data has no
    /// line for another boat's success).
    pub fn text(&self, texts: &super::WorldTexts) -> String {
        let tons: f64 = self.ships.iter().map(|s| s.tonnage).sum();
        let id = super::text_ids::OWN_BOAT_ATTACK + u32::from(self.ships.len() != 1);
        super::fill(
            &texts.text(id),
            &[
                self.boat.clone(),
                self.grid.clone(),
                self.ships.len().to_string(),
                format!("{tons:.0}"),
            ],
        )
    }
}

/// The boats that may attack a convoy ([`BoatAttacks::scan`]): the friendly boats of the
/// layers and the arrived boats of an intercept order.
#[derive(Debug, Clone, Copy)]
pub struct Attackers<'a> {
    /// The friendly boats of the layers.
    pub friends: &'a [FriendlyBoat],
    /// The arrived boats of an intercept order.
    pub pack: &'a [PackAttacker],
}

/// A boat of an intercept order's pack at its convoy.
#[derive(Debug, Clone, PartialEq)]
pub struct PackAttacker {
    /// Unit name.
    pub name: String,
    /// The convoy ([`pack_key`]).
    pub group: u64,
}

/// One line of the other boats' tonnage table.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BoatTally {
    /// The boat.
    pub boat: String,
    /// Ships sunk this patrol.
    pub ships: u32,
    /// Tonnage sunk this patrol.
    pub tonnage: f64,
}

/// The other boats' attacks during a patrol.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BoatAttacks {
    /// The campaign seed.
    pub seed: u64,
    /// Ships sunk by other boats, oldest first.
    pub kills: Vec<SunkShip>,
    /// Every ship sunk in the campaign groups so far, by anyone: unit names by group.
    pub gone: BTreeMap<u64, Vec<String>>,
    /// Each boat's last attack.
    pub last: BTreeMap<String, CampaignTime>,
    /// Each boat's attacks so far.
    pub attacks: BTreeMap<String, u32>,
    /// The rules (not saved).
    pub rules: AttackRules,
}

/// A stable number for a boat's name (FNV-1a).
fn name_id(name: &str) -> u64 {
    name.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    })
}

impl BoatAttacks {
    /// The attacks of a patrol with the campaign seed.
    pub fn new(seed: u64) -> Self {
        BoatAttacks {
            seed,
            ..Self::default()
        }
    }

    /// True if the unit `name` of group `group` was sunk.
    pub fn is_gone(&self, group: u64, name: &str) -> bool {
        self.gone
            .get(&group)
            .is_some_and(|names| names.iter().any(|n| n == name))
    }

    /// Marks a ship of a campaign group sunk (by the player or in the simulation).
    pub fn mark_gone(&mut self, group: u64, name: &str) {
        if !self.is_gone(group, name) {
            self.gone.entry(group).or_default().push(name.to_string());
        }
    }

    /// A sinking in the simulation by another boat: counted for it and marked gone.
    pub fn record(&mut self, ship: SunkShip) {
        self.mark_gone(ship.group, &ship.name);
        self.kills.push(ship);
    }

    /// The group without its sunk ships (the command unit moves to the first left).
    pub fn strip(&self, group: &SpawnGroup) -> SpawnGroup {
        let key = pack_key(group.key);
        let mut out = group.clone();
        if !self.gone.contains_key(&key) {
            return out;
        }
        let command = group.units.get(group.command).map(|u| u.name.clone());
        out.units.retain(|u| !self.is_gone(key, &u.name));
        out.command = command
            .and_then(|c| out.units.iter().position(|u| u.name == c))
            .unwrap_or(0);
        out
    }

    /// The other boats' tonnage table of the patrol, most tonnage first.
    pub fn tally(&self) -> Vec<BoatTally> {
        let mut by: BTreeMap<&str, BoatTally> = BTreeMap::new();
        for k in &self.kills {
            let e = by.entry(k.boat.as_str()).or_insert_with(|| BoatTally {
                boat: k.boat.clone(),
                ..BoatTally::default()
            });
            e.ships += 1;
            e.tonnage += k.tonnage;
        }
        let mut out: Vec<BoatTally> = by.into_values().collect();
        out.sort_by(|a, b| b.tonnage.total_cmp(&a.tonnage));
        out
    }

    /// The abstract attacks at `t` among `groups` (placed at `t`) by `boats`; `in_bubble`
    /// tells the groups the simulation runs (skipped), `player_side` the player's side
    /// (1 Allies, 2 Axis), `tonnage` a class's tonnage.
    pub fn scan(
        &mut self,
        groups: &[SpawnGroup],
        t: CampaignTime,
        boats: Attackers,
        in_bubble: impl Fn(u64) -> bool,
        player_side: i64,
        mut tonnage: impl FnMut(&str) -> f64,
    ) -> Vec<BoatAttack> {
        let Attackers { friends, pack } = boats;
        let convoys: Vec<&SpawnGroup> = groups
            .iter()
            .filter(|g| {
                g.category == GroupCategory::Sea
                    && kind_of(g, &self.rules.sizes).0 == ContactKind::Convoy
                    && !in_bubble(pack_key(g.key))
                    && g.units
                        .get(g.command)
                        .is_some_and(|u| u.side != player_side && u.side != 0)
            })
            .collect();
        if convoys.is_empty() {
            return Vec::new();
        }
        // Who meets which convoy: shadowers and boats near it, then the pack.
        let mut meets: Vec<(String, u64)> = Vec::new();
        for f in friends {
            let near = convoys
                .iter()
                .map(|g| {
                    let key = pack_key(g.key);
                    let d = if f.group == key {
                        0.0
                    } else {
                        f.position.horizontal_distance(g.position)
                    };
                    (key, d)
                })
                .filter(|(_, d)| *d <= self.rules.meet_m)
                .min_by(|a, b| a.1.total_cmp(&b.1));
            if let Some((key, _)) = near {
                meets.push((f.name.clone(), key));
            }
        }
        // The pack attacks in the dark (mod-pack documentation: headquarters orders the
        // attack when it is dark and there is no fog; the fog is the order's,
        // `super::orders`).
        for p in pack {
            let dark = convoys
                .iter()
                .find(|g| pack_key(g.key) == p.group)
                .is_some_and(|g| crate::air::is_night(t, g.geo()));
            if dark && !meets.iter().any(|(n, _)| *n == p.name) {
                meets.push((p.name.clone(), p.group));
            }
        }
        let mut out = Vec::new();
        for (boat, key) in meets {
            if let Some(a) = self.attack(&convoys, &boat, key, t, &mut tonnage) {
                out.push(a);
            }
        }
        out
    }

    fn attack(
        &mut self,
        convoys: &[&SpawnGroup],
        boat: &str,
        key: u64,
        t: CampaignTime,
        tonnage: &mut impl FnMut(&str) -> f64,
    ) -> Option<BoatAttack> {
        let r = self.rules;
        if self.attacks.get(boat).copied().unwrap_or(0) >= r.max_attacks
            || self
                .last
                .get(boat)
                .is_some_and(|l| t.minutes_since(*l) < r.interval_min)
        {
            return None;
        }
        let g = convoys.iter().find(|g| pack_key(g.key) == key)?;
        let slot = (t.0 / r.interval_min.max(1)) as u64;
        let roll = Roll::new(self.seed, Purpose::BoatAttack, &[name_id(boat), key, slot]);
        if !roll.chance(r.chance, 0) {
            return None;
        }
        let mut victims: Vec<usize> = g
            .units
            .iter()
            .enumerate()
            .filter(|(_, u)| u.kind == UnitKind::Ship && !u.escort && !self.is_gone(key, &u.name))
            .map(|(i, _)| i)
            .collect();
        if victims.is_empty() {
            return None;
        }
        let span = u64::from(r.ships.1.saturating_sub(r.ships.0)) + 1;
        let n = (r.ships.0 as usize + (roll.u64(1) % span) as usize).min(victims.len());
        let mut ships = Vec::with_capacity(n);
        for k in 0..n {
            let i = victims.remove((roll.u64(2 + k as u64) % victims.len() as u64) as usize);
            let u = &g.units[i];
            let ship = SunkShip {
                boat: boat.to_string(),
                group: key,
                name: u.name.clone(),
                class: u.class.clone(),
                tonnage: tonnage(&u.class),
                at: t,
            };
            self.record(ship.clone());
            ships.push(ship);
        }
        self.last.insert(boat.to_string(), t);
        *self.attacks.entry(boat.to_string()).or_insert(0) += 1;
        Some(BoatAttack {
            boat: boat.to_string(),
            grid: GridSquare::name_at(g.geo(), 4).unwrap_or_else(|| "?".into()),
            ships,
        })
    }
}

/// The boats of an open order's pack that have arrived at its convoy by `t`, once
/// headquarters has ordered the attack (the pack assembled, `super::orders`).
pub fn pack_at(orders: &super::WorldOrders, t: CampaignTime) -> Vec<PackAttacker> {
    orders
        .open()
        .filter(|o| o.pack.assembled && !o.pack.failed)
        .map(|o| {
            o.pack
                .boats
                .iter()
                .filter(|b| b.arrives <= t && !b.lost)
                .map(|b| PackAttacker {
                    name: b.name.clone(),
                    group: o.group,
                })
                .collect()
        })
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layers::{Layer, parse_layer};
    use crate::roster::Roster;
    use crate::world::reports::tests::LAYER;
    use crate::{Area, Campaign};

    #[test]
    fn a_boat_near_a_convoy_sinks_merchants_once_a_night_and_they_stay_gone() {
        let file = parse_layer(LAYER.as_bytes(), Layer::Random).unwrap();
        let c = Campaign::from_layers(vec![(Layer::Random, file)], Roster::default());
        let t = CampaignTime::from_codes(19410101, 600).unwrap();
        let groups = c.spawns_in(t, &Area::World, 1);
        let friends = super::super::reports::friendly_boats(&groups, 2);
        assert!(!friends.is_empty());
        let mut a = BoatAttacks::new(1);
        a.rules.chance = 100;
        let boats = Attackers {
            friends: &friends,
            pack: &[],
        };
        let got = a.scan(&groups, t, boats, |_| false, 2, |_| 5000.0);
        assert_eq!(got.len(), 1, "{got:?}");
        let sunk = got[0].ships.len();
        assert!((1..=2).contains(&sunk));
        assert!(
            got[0]
                .text(&super::super::WorldTexts::default())
                .contains("tons")
        );
        // Not again the same night; the convoy comes into the bubble without them.
        assert!(
            a.scan(&groups, t.plus_minutes(60.0), boats, |_| false, 2, |_| 0.0)
                .is_empty()
        );
        let convoy = groups
            .iter()
            .find(|g| kind_of(g, &ContactSizes::default()).0 == ContactKind::Convoy)
            .unwrap();
        assert_eq!(a.strip(convoy).units.len(), convoy.units.len() - sunk);
        assert_eq!(a.tally()[0].ships as usize, sunk);
    }
}
