//! What the navigation map knows of other units: the player's held contacts, remembered
//! with the time of their last fix, and grouped into one symbol where they crowd.
//!
//! - Only the crew's knowledge: the snapshot's held contacts (`Snapshot::contacts`, a
//!   bearing and range to the last known position) and the sound man's bearings
//!   (`PlayerView::sound_contacts`). A contact's type and side are what the lookouts make
//!   out on sighting (the unit's kind and category); its course and speed only while it
//!   is in sight.
//! - A fix is current while the reported position is the unit's position this tick (the
//!   sensors update it while the target is in sight). Otherwise the contact shows where it
//!   was last seen, with the time since; contacts the sensors dropped stay remembered for
//!   [`FORGET_AFTER`] (*ours*).
//! - Realism "No map contact update" (string 2348: it disables the navigation map's "god's
//!   eye mode") hides them all: the player plots contacts with the tools (*Likely*).
//! - From `Maps.cfg` `GroupsZoom` up, contacts of one type and side within a symbol's
//!   width share one symbol, sized by their number (`MatSymb<X><Y>`), so a convoy shows as
//!   the group the crew sees (*our clustering*).

use std::collections::HashMap;

use glam::DVec2;
use opensh_sim::{ShipCategory, Side, Snapshot, UnitId, UnitKind};

use crate::map::style::SymbolKind;

/// Remembered contacts the sensors dropped are forgotten after this long (seconds; *ours*).
pub const FORGET_AFTER: f64 = 3600.0;
/// A fix within this many metres (plus 0.2 % of the range) of the unit is current.
const FRESH_TOLERANCE: f64 = 5.0;

/// One contact as the map knows it.
#[derive(Debug, Clone, PartialEq)]
pub struct KnownContact {
    /// The unit.
    pub id: UnitId,
    /// Plane position of the last fix.
    pub pos: DVec2,
    /// Symbol type.
    pub kind: SymbolKind,
    /// Its side.
    pub side: Side,
    /// Not sunk or shot down (when last known).
    pub alive: bool,
    /// Course and speed (compass radians, m/s) of the last fix.
    pub heading: f64,
    /// Speed of the last fix.
    pub speed: f64,
    /// Hull length and beam (metres) for the close-in drawing.
    pub size: DVec2,
    /// Game time of the last current fix.
    pub fixed_at: f64,
    /// The sensors still hold it.
    pub held: bool,
}

impl KnownContact {
    /// Seconds since the last current fix.
    pub fn age(&self, now: f64) -> f64 {
        (now - self.fixed_at).max(0.0)
    }
}

/// The symbol type of a unit.
pub fn symbol_kind(kind: UnitKind, category: ShipCategory) -> Option<SymbolKind> {
    match kind {
        UnitKind::Torpedo => None,
        UnitKind::Aircraft => Some(SymbolKind::Aircraft),
        UnitKind::Submarine => Some(SymbolKind::Submarine),
        UnitKind::Ship => Some(match category {
            ShipCategory::Warship => SymbolKind::Warship,
            ShipCategory::Submarine => SymbolKind::Submarine,
            ShipCategory::Merchant | ShipCategory::Other => SymbolKind::Merchant,
        }),
    }
}

/// The contacts the map remembers.
#[derive(Debug, Clone, Default)]
pub struct ContactBook {
    known: HashMap<UnitId, KnownContact>,
}

impl ContactBook {
    /// Takes a snapshot: updates held contacts, marks dropped ones, forgets old ones.
    /// `own` is the player's boat's plane position, `time` the game time (seconds).
    pub fn update(
        &mut self,
        snap: &Snapshot,
        own: DVec2,
        time: f64,
        plane: impl Fn(glam::DVec3) -> DVec2,
    ) {
        for k in self.known.values_mut() {
            k.held = false;
        }
        for c in &snap.contacts {
            let Some(u) = snap.units.get(c.target.index()) else {
                continue;
            };
            let Some(kind) = symbol_kind(u.kind, u.category) else {
                continue;
            };
            if u.removed {
                continue;
            }
            let pos = own + crate::map::tools::direction(c.bearing) * c.range;
            let fresh = (plane(u.position) - pos).length() <= FRESH_TOLERANCE + 0.002 * c.range;
            let entry = self.known.entry(c.target).or_insert_with(|| KnownContact {
                id: c.target,
                pos,
                kind,
                side: u.side,
                alive: u.alive,
                heading: u.heading,
                speed: u.speed,
                size: DVec2::new(u.length, u.beam),
                fixed_at: time,
                held: true,
            });
            entry.held = true;
            entry.pos = pos;
            entry.kind = kind;
            if fresh {
                entry.fixed_at = time;
                entry.alive = u.alive;
                entry.heading = u.heading;
                entry.speed = u.speed;
                entry.size = DVec2::new(u.length, u.beam);
            }
        }
        self.known
            .retain(|_, k| k.held || time - k.fixed_at <= FORGET_AFTER);
    }

    /// The remembered contacts, in unit order.
    pub fn contacts(&self) -> Vec<&KnownContact> {
        let mut v: Vec<&KnownContact> = self.known.values().collect();
        v.sort_by_key(|k| k.id);
        v
    }

    /// Forgets everything (a new mission).
    pub fn clear(&mut self) {
        self.known.clear();
    }
}

/// A symbol on the map: one contact or a group.
#[derive(Debug, Clone, PartialEq)]
pub struct Group {
    /// Symbol type.
    pub kind: SymbolKind,
    /// Side.
    pub side: Side,
    /// Plane position (the members' mean).
    pub pos: DVec2,
    /// Members (unit ids).
    pub members: Vec<UnitId>,
}

/// Groups live contacts of one type and side whose positions lie within `radius` metres
/// of a group's first member (greedy, in unit order).
pub fn group(contacts: &[&KnownContact], radius: f64) -> Vec<Group> {
    let mut groups: Vec<(DVec2, Group)> = Vec::new();
    for k in contacts.iter().filter(|k| k.alive) {
        match groups.iter_mut().find(|(anchor, g)| {
            g.kind == k.kind && g.side == k.side && (*anchor - k.pos).length() <= radius
        }) {
            Some((_, g)) => {
                let n = g.members.len() as f64;
                g.pos = (g.pos * n + k.pos) / (n + 1.0);
                g.members.push(k.id);
            }
            None => groups.push((
                k.pos,
                Group {
                    kind: k.kind,
                    side: k.side,
                    pos: k.pos,
                    members: vec![k.id],
                },
            )),
        }
    }
    groups.into_iter().map(|(_, g)| g).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use opensh_sim::sensors::ContactView;
    use opensh_sim::snapshot::{PlayerView, UnitView};

    fn plane(p: glam::DVec3) -> DVec2 {
        DVec2::new(p.x, -p.z)
    }

    fn snap(target_at: glam::DVec3, reported: DVec2) -> Snapshot {
        let mut s = Snapshot::capture(&opensh_sim::SimState::new(1));
        s.units = vec![
            UnitView {
                id: UnitId(0),
                kind: UnitKind::Submarine,
                alive: true,
                ..UnitView::default()
            },
            UnitView {
                id: UnitId(1),
                kind: UnitKind::Ship,
                category: ShipCategory::Merchant,
                side: Side::Allies,
                position: target_at,
                speed: 4.0,
                alive: true,
                ..UnitView::default()
            },
        ];
        s.player = Some(PlayerView::default());
        s.contacts = vec![ContactView {
            target: UnitId(1),
            bearing: crate::map::tools::compass(reported),
            range: reported.length(),
        }];
        s
    }

    #[test]
    fn a_contact_ages_once_out_of_sight_and_is_forgotten() {
        let mut book = ContactBook::default();
        let at = glam::DVec3::new(3000.0, 0.0, -4000.0);
        book.update(
            &snap(at, DVec2::new(3000.0, 4000.0)),
            DVec2::ZERO,
            10.0,
            plane,
        );
        let k = book.contacts()[0].clone();
        assert_eq!(k.kind, SymbolKind::Merchant);
        assert_eq!(k.age(10.0), 0.0);
        // The ship moved on; the report stays at the last fix.
        let moved = glam::DVec3::new(3500.0, 0.0, -4000.0);
        book.update(
            &snap(moved, DVec2::new(3000.0, 4000.0)),
            DVec2::ZERO,
            70.0,
            plane,
        );
        let k = book.contacts()[0].clone();
        assert_eq!(k.age(70.0), 60.0);
        assert!(k.held);
        // Dropped by the sensors: remembered, then forgotten.
        let mut none = snap(moved, DVec2::new(3000.0, 4000.0));
        none.contacts.clear();
        book.update(&none, DVec2::ZERO, 100.0, plane);
        assert!(!book.contacts()[0].held);
        book.update(&none, DVec2::ZERO, 10.0 + FORGET_AFTER + 1.0, plane);
        assert!(book.contacts().is_empty());
    }

    #[test]
    fn close_contacts_of_a_kind_form_one_group() {
        let k = |id: u32, x: f64, kind| KnownContact {
            id: UnitId(id),
            pos: DVec2::new(x, 0.0),
            kind,
            side: Side::Allies,
            alive: true,
            heading: 0.0,
            speed: 0.0,
            size: DVec2::ZERO,
            fixed_at: 0.0,
            held: true,
        };
        let list = [
            k(1, 0.0, SymbolKind::Merchant),
            k(2, 500.0, SymbolKind::Merchant),
            k(3, 400.0, SymbolKind::Warship),
            k(4, 9000.0, SymbolKind::Merchant),
        ];
        let refs: Vec<&KnownContact> = list.iter().collect();
        let g = group(&refs, 1000.0);
        assert_eq!(g.len(), 3);
        assert_eq!(g[0].members, vec![UnitId(1), UnitId(2)]);
        assert_eq!(g[0].pos, DVec2::new(250.0, 0.0));
    }
}
