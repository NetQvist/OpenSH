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
//!   the data's decay time counted from the moment the sensors dropped them
//!   (`Contacts.cfg` `Decay Time For Precise Sensor Contacts` after a current fix, `Decay
//!   Time For Imprecise Sensor Contacts` for a contact only ever estimated; stock, OAE
//!   and GWX: 60 s and 600 s; which sensor is "precise" is our reading). A dropped contact
//!   fades evenly to nothing over that time ([`KnownContact::alpha`];
//!   no step and no age label). A contact never
//!   fixed currently has an unknown side: grey (*our reading*: grey for
//!   "unknown").
//! - Realism "No map contact update" (string 2348: it disables the navigation map's "god's
//!   eye mode") hides them all: the player plots contacts with the tools (*Likely*).
//! - From `Maps.cfg` `GroupsZoom` up, contacts of one type and side within a symbol's
//!   width share one symbol, sized by their number (`MatSymb<X><Y>`), so a convoy shows as
//!   the group the crew sees (*our clustering*: the distance, [`GROUP_RADIUS_PX`], is a
//!   guess; the data's `Single` / `Small` / `Medium` / `Large Contact Min Size` give the
//!   size class of a group, [`opensh_campaign::world::ContactSizes`]).

use std::collections::HashMap;

use glam::DVec2;
use opensh_sim::sensors::SensorRanges;
use opensh_sim::{ShipCategory, Side, Snapshot, UnitId, UnitKind};

use opensh_campaign::world::RadioContacts;

use crate::style::SymbolKind;
use opensh_player::messages::Messages;

/// Contacts within this many layout pixels of a group's first member share one symbol
/// (*guess*: no data value; `Contacts.cfg` only gives the group sizes).
pub const GROUP_RADIUS_PX: f64 = 16.0;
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
    /// Game time the sensors last held it (the start of its decay).
    pub held_at: f64,
    /// A current (exact) fix was made at some time: the precise decay time applies once
    /// the sensors drop it, else the imprecise one.
    pub precise: bool,
    /// The ranges of its sensors from the data, as of the last current fix (the circles
    /// round a clicked ship).
    pub ranges: SensorRanges,
}

impl KnownContact {
    /// Seconds the map keeps this contact after the sensors dropped it (`Contacts.cfg`).
    pub fn decay(&self, settings: &RadioContacts) -> f64 {
        if self.precise {
            settings.precise_decay_s
        } else {
            settings.imprecise_decay_s
        }
    }

    /// How much of its colour the map shows at game time `now`: 1 while the sensors hold
    /// it, then falling evenly to 0 over its decay time.
    pub fn alpha(&self, now: f64, settings: &RadioContacts) -> f64 {
        if self.held {
            return 1.0;
        }
        let decay = self.decay(settings);
        if decay <= 0.0 {
            return 0.0;
        }
        (1.0 - (now - self.held_at) / decay).clamp(0.0, 1.0)
    }

    /// The crew knows its side: a current fix was made (else the symbol is grey).
    pub fn side_known(&self) -> bool {
        self.precise
    }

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
    settings: RadioContacts,
}

impl ContactBook {
    /// A book with the decay times of a set's `Contacts.cfg`.
    pub fn with_settings(settings: RadioContacts) -> Self {
        ContactBook {
            known: HashMap::new(),
            settings,
        }
    }

    /// The set's contact settings (decay times, group sizes).
    pub fn settings(&self) -> &RadioContacts {
        &self.settings
    }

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
            let Some(u) = snap.unit(c.target) else {
                continue;
            };
            let Some(kind) = symbol_kind(u.kind, u.category) else {
                continue;
            };
            let pos = own + crate::tools::direction(c.bearing) * c.range;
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
                held_at: time,
                precise: false,
                ranges: SensorRanges::default(),
            });
            entry.held = true;
            entry.held_at = time;
            entry.pos = pos;
            entry.kind = kind;
            if fresh {
                entry.fixed_at = time;
                entry.precise = true;
                entry.alive = u.alive;
                entry.heading = u.heading;
                entry.speed = u.speed;
                entry.size = DVec2::new(u.length, u.beam);
                entry.ranges = u.sensor_ranges;
            }
        }
        let settings = self.settings;
        self.known
            .retain(|_, k| k.held || time - k.held_at <= k.decay(&settings));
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

/// The label of a reported contact's time (+1 its type, +2 its course, +3 its speed; menu
/// strings of all sets).
const LABEL_TIME: u32 = 2100;
/// The speed words of a reported contact, stationary to very fast (all sets).
const SPEED_WORDS: u32 = 2126;

/// A contact reported by radio (headquarters or another boat): the reported position and
/// when it was heard. The navigation map shows it fading over the data's decay time of its
/// kind and within the data's display range ([`RadioContacts`]), also with the realism
/// option "no map contact updates" (`documentation/campaign/living-world.md`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RadioContact {
    /// Reported plane position.
    pub pos: DVec2,
    /// Game time (seconds) the report was heard.
    pub heard_at: f64,
    /// Warships (a single warship or a task force): the "important" contacts' range and
    /// decay; any other report the "opportunity" contacts'.
    pub important: bool,
    /// Ships in the reported group.
    pub ships: usize,
    /// The reported group (the campaign's key): a later report of it keeps the pick.
    pub group: u64,
    /// Whose the ships are: the symbol's colour.
    pub side: Side,
    /// What was reported.
    pub kind: opensh_campaign::world::ContactKind,
    /// How large it is.
    pub size: opensh_campaign::world::ContactSize,
    /// Reported course (degrees).
    pub course_deg: f64,
    /// Reported speed (knots).
    pub speed_kn: f64,
    /// Clock time of the report (hour, minute).
    pub clock: (u32, u32),
}

impl RadioContact {
    /// The report `r` placed at `pos` of the map's plane.
    pub fn placed(r: &RadioReport, pos: DVec2) -> Self {
        Self {
            pos,
            heard_at: r.heard_at,
            important: r.important,
            ships: r.ships,
            group: r.group,
            side: r.side,
            kind: r.kind,
            size: r.size,
            course_deg: r.course_deg,
            speed_kn: r.speed_kn,
            clock: r.clock,
        }
    }

    /// The lines beside a picked contact, in the data's words (all sets): the time of the
    /// report, what it is, its course by its compass name and its speed class
    /// ([`RadioContacts::speed_class`]).
    pub fn lines(&self, m: &Messages, settings: &RadioContacts) -> [String; 4] {
        use opensh_campaign::world::{compass_text_id, kind_text_id};
        let word = |label: u32, value: &str| format!("{} {value}", m.text(label).trim_end());
        [
            word(
                LABEL_TIME,
                &format!("{:02}:{:02}", self.clock.0, self.clock.1),
            ),
            word(
                LABEL_TIME + 1,
                m.text(kind_text_id(self.kind, self.size, self.important)),
            ),
            word(LABEL_TIME + 2, m.text(compass_text_id(self.course_deg))),
            word(
                LABEL_TIME + 3,
                m.text(SPEED_WORDS + settings.speed_class(self.speed_kn)),
            ),
        ]
    }

    /// How much of its colour the map shows at game time `now`, 0 once it decayed.
    pub fn alpha(&self, now: f64, settings: &RadioContacts) -> f64 {
        let decay_min = if self.important {
            settings.important_decay_min
        } else {
            settings.opportunity_decay_min
        };
        let decay = decay_min * 60.0;
        if decay <= 0.0 {
            return 0.0;
        }
        (1.0 - (now - self.heard_at) / decay).clamp(0.0, 1.0)
    }

    /// Whether `own` lies within the data's display range of the report.
    pub fn in_range(&self, own: DVec2, settings: &RadioContacts) -> bool {
        let range = if self.important {
            settings.important_range_m
        } else {
            settings.opportunity_range_m
        };
        (self.pos - own).length() <= range
    }
}

/// A radio contact report as the campaign hands it over (`PatrolBoard::radio_plot`): the
/// reported latitude and longitude, the game time it was heard, its kind and size. The map
/// places it on its plane ([`crate::MapState::set_radio_reports`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RadioReport {
    /// Reported position.
    pub at: opensh_core::coords::GeoPos,
    /// Game time (seconds) the report was heard.
    pub heard_at: f64,
    /// Warships ([`RadioContact::important`]).
    pub important: bool,
    /// Ships in the reported group.
    pub ships: usize,
    /// The reported group (the campaign's key).
    pub group: u64,
    /// Whose the ships are.
    pub side: Side,
    /// What was reported.
    pub kind: opensh_campaign::world::ContactKind,
    /// How large it is.
    pub size: opensh_campaign::world::ContactSize,
    /// Reported course (degrees).
    pub course_deg: f64,
    /// Reported speed (knots).
    pub speed_kn: f64,
    /// Clock time of the report (hour, minute).
    pub clock: (u32, u32),
}

/// A symbol on the map: one contact or a group.
#[derive(Debug, Clone, PartialEq)]
pub struct Group {
    /// Symbol type.
    pub kind: SymbolKind,
    /// Side.
    pub side: Side,
    /// The members' side is known ([`KnownContact::side_known`]).
    pub known: bool,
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
            g.kind == k.kind
                && g.side == k.side
                && g.known == k.side_known()
                && (*anchor - k.pos).length() <= radius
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
                    known: k.side_known(),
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
            bearing: crate::tools::compass(reported),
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
        // Precise (last held at 70 s): forgotten after the data's decay, not before, and
        // fading evenly to nothing meanwhile.
        let decay = book.settings().precise_decay_s;
        book.update(&none, DVec2::ZERO, 70.0 + decay / 2.0, plane);
        let k = book.contacts()[0].clone();
        assert!(!k.held);
        assert!((k.alpha(70.0 + decay / 2.0, book.settings()) - 0.5).abs() < 1e-9);
        book.update(&none, DVec2::ZERO, 70.0 + decay + 1.0, plane);
        assert!(book.contacts().is_empty());
    }

    #[test]
    fn an_estimated_contact_decays_by_the_imprecise_time_of_the_set() {
        let settings = RadioContacts {
            precise_decay_s: 30.0,
            imprecise_decay_s: 200.0,
            ..RadioContacts::default()
        };
        let mut book = ContactBook::with_settings(settings);
        // Reported 2 km off its true place: never a current fix.
        let at = glam::DVec3::new(3000.0, 0.0, -4000.0);
        let mut s = snap(at, DVec2::new(5000.0, 4000.0));
        book.update(&s, DVec2::ZERO, 0.0, plane);
        assert!(!book.contacts()[0].precise);
        s.contacts.clear();
        book.update(&s, DVec2::ZERO, 150.0, plane);
        assert_eq!(book.contacts().len(), 1);
        book.update(&s, DVec2::ZERO, 201.0, plane);
        assert!(book.contacts().is_empty());
        // A current fix uses the set's precise time.
        let mut s = snap(at, DVec2::new(3000.0, 4000.0));
        book.update(&s, DVec2::ZERO, 300.0, plane);
        assert!(book.contacts()[0].precise);
        s.contacts.clear();
        book.update(&s, DVec2::ZERO, 331.0, plane);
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
            held_at: 0.0,
            precise: true,
            ranges: SensorRanges::default(),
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
