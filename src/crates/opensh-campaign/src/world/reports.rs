//! Contact reports: groups whose position headquarters or a friendly U-boat radios to
//! the player (the observer, 2026-12-13: "HQ radios convoy sightings and contact reports").
//!
//! **Which groups and how often** (*data*): a group's `ReportPosMin` (minutes) and
//! `ReportPosProbability` (percent) (`notes/formats/mis/campaign-layers.md`, "Campaign layers"). OpenSH
//! reading: the group's life since its start is cut into report slots of `ReportPosMin`
//! minutes; at the start of each slot its position is reported with
//! `ReportPosProbability` percent. A group seen for the first time waits for its next slot
//! (no burst of reports when a patrol starts). Groups with `ReportPosMin` ≤ 0 or
//! probability 0 are never reported.
//!
//! **Which groups the player hears of**: groups of any side (*reference*; the line names
//! whose they are, [`Standing`], and the map shows it by the colour) of at least the data's single contact size (`Contacts.cfg` `Single Contact Min Size`, *data*: 1 in
//! every set; the observer, 2026-12-14: single ships are reported), named by the data's size
//! words (`Ship`, `Small Convoy`, `Convoy`, `Large Convoy`, `Task Force`; [`kind_of`],
//! [`ContactSizes`]), within the data's display range of radio contacts from the boat
//! ([`RadioContacts`], `Contacts.cfg` `[ContactSettings]`): a report of warships (a single
//! warship, a task force) within the important contacts' range, any other (ordinary ships,
//! convoys) within the opportunity contacts' range (`documentation/campaign/living-world.md`); a
//! boat's own report is heard within the opportunity range, a sighting beyond that comes relayed by
//! headquarters. Sunk ships are not reported: a group's size and kind count its living ships only,
//! and a group with every ship sunk is not reported again ([`ContactReports::scan`], [`living`]).
//!
//! **Who reports** (ours, the observer's "other U-boats sail the same ocean"): a U-boat of
//! the player's side sailing in the reported group itself (the packs put German Type VIIC/41
//! and IX boats into the Allied convoy templates, *data*: they shadow the convoy), else the
//! nearest friendly U-boat of the layers holding it at long range (the data's long contact
//! range, [`RadioContacts::long_range_m`]), else
//! headquarters. U-tankers do not report. Stock's layers hold no German submarine, so its
//! reports all come from headquarters (`documentation/campaign/README.md`).

use std::borrow::Cow;
use std::collections::BTreeMap;

use opensh_core::angle::compass_degrees;
use opensh_core::coords::{GeoPos, WorldPos};
use opensh_formats::ini::{Comments, Ini};
use opensh_vfs::Vfs;

use crate::area::Area;
use crate::campaign::Campaign;
use crate::grid::GridSquare;
use crate::layers::{GroupCategory, UnitKind};
use crate::rng::{Purpose, Roll};
use crate::spawn::SpawnGroup;
use crate::time::CampaignTime;

use super::{WorldTexts, fill, pack_key, text_ids};

/// The data's group sizes of a contact (`data/Cfg/Contacts.cfg` `[ContactSettings]`
/// `Single` / `Small` / `Medium` / `Large Contact Min Size`, *data*; the defaults, used
/// only when the file is missing, are stock's); below the small size a contact is a
/// single one, below the single size none.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ContactSizes {
    /// `Single Contact Min Size`.
    pub single: usize,
    /// `Small Contact Min Size`.
    pub small: usize,
    /// `Medium Contact Min Size`.
    pub medium: usize,
    /// `Large Contact Min Size`.
    pub large: usize,
}

impl Default for ContactSizes {
    fn default() -> Self {
        ContactSizes {
            single: 1,
            small: 3,
            medium: 7,
            large: 13,
        }
    }
}

/// A contact's size class ([`ContactSizes`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, PartialOrd, Ord)]
pub enum ContactSize {
    /// Below the small size.
    #[default]
    Single,
    /// From `Small Contact Min Size`.
    Small,
    /// From `Medium Contact Min Size`.
    Medium,
    /// From `Large Contact Min Size`.
    Large,
}

impl ContactSizes {
    /// The size class of `ships` surface ships.
    pub fn size(&self, ships: usize) -> ContactSize {
        if ships >= self.large {
            ContactSize::Large
        } else if ships >= self.medium {
            ContactSize::Medium
        } else if ships >= self.small {
            ContactSize::Small
        } else {
            ContactSize::Single
        }
    }

    /// The kind and size of a group of `ships` surface ships of which `warships` are
    /// warships: a single contact is [`ContactKind::Ships`]; from the small size on,
    /// warships only make a task force, anything else a convoy (the data's words 4256–4261).
    pub fn classify(&self, ships: usize, warships: usize) -> (ContactKind, ContactSize) {
        let size = self.size(ships);
        let kind = if size == ContactSize::Single {
            ContactKind::Ships
        } else if warships >= ships {
            ContactKind::TaskForce
        } else {
            ContactKind::Convoy
        };
        (kind, size)
    }
}

/// The radio contact settings, `data/Cfg/Contacts.cfg` `[ContactSettings]` (*data*;
/// defaults: stock's values).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RadioContacts {
    /// `Display Range To Important Radio Contacts` (map metres): reports of warships.
    pub important_range_m: f64,
    /// `Display Range To Opportunity Radio Contacts` (map metres): reports of ordinary ships
    /// and convoys.
    pub opportunity_range_m: f64,
    /// `Decay Time For Important Radio Contacts` (minutes): how long a reported contact
    /// (and an order on it) stands.
    pub important_decay_min: f64,
    /// `Decay Time For Opportunity Radio Contacts` (minutes).
    pub opportunity_decay_min: f64,
    /// `Decay Time For Precise Sensor Contacts` (s): how long the map keeps a contact the
    /// sensors lost after a precise fix (a position the sensors gave exactly).
    pub precise_decay_s: f64,
    /// `Decay Time For Imprecise Sensor Contacts` (s): the same after only an estimated
    /// position (our reading of "imprecise": no current fix was ever made).
    pub imprecise_decay_s: f64,
    /// `[ContactRange] Long` (m): the farthest a contact is held ("long range"): a friendly
    /// boat this near a group reports it, and the player's boat this near an ordered
    /// group has made contact (our use of the value).
    pub long_range_m: f64,
    /// The group sizes.
    pub sizes: ContactSizes,
    /// `[ContactSpeeds] Convoy` (knots): below each a reported contact counts as stationary,
    /// slow, medium and fast; from the last on very fast ([`Self::speed_class`]).
    pub speeds_kn: [f64; 4],
}

impl Default for RadioContacts {
    fn default() -> Self {
        RadioContacts {
            important_range_m: 1_500_000.0,
            opportunity_range_m: 300_000.0,
            important_decay_min: 2880.0,
            opportunity_decay_min: 540.0,
            precise_decay_s: 60.0,
            imprecise_decay_s: 600.0,
            long_range_m: 20_000.0,
            sizes: ContactSizes::default(),
            speeds_kn: [0.1, 8.0, 12.0, 35.0],
        }
    }
}

impl RadioContacts {
    /// The speed class of a reported contact, 0 stationary to 4 very fast.
    pub fn speed_class(&self, speed_kn: f64) -> u32 {
        let v = speed_kn.abs();
        self.speeds_kn.iter().filter(|&&s| v >= s).count() as u32
    }

    /// Reads `data/Cfg/Contacts.cfg`; missing keys keep stock's values.
    pub fn load(vfs: &Vfs) -> Self {
        let Ok(bytes) = vfs.read("data/Cfg/Contacts.cfg") else {
            tracing::warn!("data/Cfg/Contacts.cfg missing; stock radio contact settings used");
            return Self::default();
        };
        Self::parse(&bytes)
    }

    /// Reads the text of a `Contacts.cfg`; missing keys keep stock's values.
    pub fn parse(bytes: &[u8]) -> Self {
        let mut out = Self::default();
        let ini = Ini::parse(bytes, Comments::for_extension("cfg"));
        let get = |key: &str| {
            ini.section("ContactSettings")
                .and_then(|s| s.num(key))
                .filter(|v| *v > 0.0)
        };
        if let Some(km) = get("Display Range To Important Radio Contacts") {
            out.important_range_m = km * 1000.0;
        }
        if let Some(km) = get("Display Range To Opportunity Radio Contacts") {
            out.opportunity_range_m = km * 1000.0;
        }
        if let Some(s) = get("Decay Time For Important Radio Contacts") {
            out.important_decay_min = s / 60.0;
        }
        if let Some(s) = get("Decay Time For Opportunity Radio Contacts") {
            out.opportunity_decay_min = s / 60.0;
        }
        if let Some(s) = get("Decay Time For Precise Sensor Contacts") {
            out.precise_decay_s = s;
        }
        if let Some(s) = get("Decay Time For Imprecise Sensor Contacts") {
            out.imprecise_decay_s = s;
        }
        let speeds: Vec<f64> = ini
            .get("ContactSpeeds", "Convoy")
            .map(|s| s.split(',').filter_map(|x| x.trim().parse().ok()).collect())
            .unwrap_or_default();
        if let Ok(speeds) = <[f64; 4]>::try_from(speeds) {
            out.speeds_kn = speeds;
        }
        for (key, slot) in [
            ("Single Contact Min Size", &mut out.sizes.single),
            ("Small Contact Min Size", &mut out.sizes.small),
            ("Medium Contact Min Size", &mut out.sizes.medium),
            ("Large Contact Min Size", &mut out.sizes.large),
        ] {
            if let Some(n) = get(key) {
                *slot = n.round().max(1.0) as usize;
            }
        }
        if let Some(m) = ini
            .section("ContactRange")
            .and_then(|s| s.num("Long"))
            .filter(|v| *v > 0.0)
        {
            out.long_range_m = m;
        }
        out
    }

    /// The range a report is heard in (map metres): warships and task forces use the
    /// important contacts' range, ordinary ships and convoys the opportunity contacts'
    /// (`documentation/game/script.md`).
    pub fn range_m(&self, warship: bool) -> f64 {
        if warship {
            self.important_range_m
        } else {
            self.opportunity_range_m
        }
    }

    /// The farthest report heard (map metres).
    pub fn reach_m(&self) -> f64 {
        self.important_range_m.max(self.opportunity_range_m)
    }
}

/// What was sighted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum ContactKind {
    /// A group of the small size or more with merchants ([`ContactSizes::classify`]).
    Convoy,
    /// Warships only, of the small size or more.
    TaskForce,
    /// A single contact (below the small size).
    #[default]
    Ships,
}

/// Whose the reported ships are, as the player sees it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Standing {
    /// Neutral.
    Neutral,
    /// Of the player's side.
    Friendly,
    /// Hostile: orders, packs and headquarters' sighting lines are about these only.
    #[default]
    Enemy,
}

impl Standing {
    /// The standing of side `side` to a player of `player_side` (0 neutral, 1 Allies,
    /// 2 Axis).
    pub fn of(side: i64, player_side: i64) -> Self {
        if side == 0 {
            Self::Neutral
        } else if side == player_side {
            Self::Friendly
        } else {
            Self::Enemy
        }
    }

    /// Its word in the data (all sets).
    pub fn text_id(self) -> u32 {
        text_ids::NEUTRAL
            + match self {
                Self::Neutral => 0,
                Self::Friendly => 1,
                Self::Enemy => 2,
            }
    }
}

/// The data's word for a reported contact (all sets): single ship 4255 or warship 4260,
/// small convoy 4256, convoy 4257, large convoy 4258, task force 4261.
pub fn kind_text_id(kind: ContactKind, size: ContactSize, warship: bool) -> u32 {
    match (kind, size) {
        (ContactKind::TaskForce, _) => text_ids::TASK_FORCE,
        (ContactKind::Ships, _) if warship => text_ids::WARSHIP,
        (ContactKind::Ships, _) => text_ids::SHIP,
        (ContactKind::Convoy, ContactSize::Large) => text_ids::LARGE_CONVOY,
        (ContactKind::Convoy, ContactSize::Small | ContactSize::Single) => text_ids::SMALL_CONVOY,
        (ContactKind::Convoy, ContactSize::Medium) => text_ids::CONVOY,
    }
}

/// The data's compass name of a course in degrees (2110 north, clockwise by 22.5°; all
/// sets).
pub fn compass_text_id(course_deg: f64) -> u32 {
    let point = (course_deg.rem_euclid(360.0) / 22.5).round() as u32 % 16;
    text_ids::COMPASS + point
}

/// Who radioed the report.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Reporter {
    /// Headquarters (the intelligence service).
    #[default]
    Headquarters,
    /// A friendly U-boat of the layers (its unit name).
    Boat(String),
}

/// One contact report.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ContactReport {
    /// The reported group ([`pack_key`]).
    pub group: u64,
    /// When.
    pub at: CampaignTime,
    /// Where the group was (map metres).
    pub position: WorldPos,
    /// Its naval grid square (4 digits), if the grid places it.
    pub grid: String,
    /// Course (degrees).
    pub course_deg: f64,
    /// Speed (knots).
    pub speed_kn: f64,
    /// What it is.
    pub kind: ContactKind,
    /// Number of ships.
    pub ships: usize,
    /// Its size class (the data's sizes).
    pub size: ContactSize,
    /// Whose the ships are.
    pub standing: Standing,
    /// Who reported it.
    pub reporter: Reporter,
    /// Warships only (a single warship or a task force): such a report is heard within the
    /// important contacts' range, any other within the opportunity contacts' range
    /// ([`RadioContacts::range_m`]).
    pub warship: bool,
}

impl ContactReport {
    /// The contact's name in the data's words ([`kind_text_id`]).
    pub fn kind_word(&self, texts: &WorldTexts) -> String {
        texts.text(kind_text_id(self.kind, self.size, self.warship))
    }

    /// The radio line of a report heard, in the data's words: headquarters' convoy or
    /// task force sighting with estimated speed and course (4202, 4203; the observer,
    /// 2026-12-14) with the contact and its position (4201) after it, for enemies; anything
    /// else (a single ship, a boat's own report, neutral and own-side ships) the set's
    /// report-heard line (816, all sets: whose, what, where, the course's compass name, the
    /// speed; *reference*). The reporter goes in front. Empty if the set has no such line.
    pub fn text(&self, texts: &WorldTexts) -> String {
        let sighted = match (&self.reporter, self.kind) {
            _ if self.standing != Standing::Enemy => None,
            (Reporter::Headquarters, ContactKind::Convoy) => texts.get(text_ids::CONVOY_SIGHTED),
            (Reporter::Headquarters, ContactKind::TaskForce) => {
                texts.get(text_ids::TASK_FORCE_SIGHTED)
            }
            _ => None,
        };
        let line = match sighted {
            Some(format) => {
                let head = fill(
                    &format.replace('|', " "),
                    &[
                        format!("{:.0}", self.speed_kn),
                        format!("{:.0}", self.course_deg.rem_euclid(360.0)),
                    ],
                );
                let position = fill(
                    &texts.text(text_ids::POSITION),
                    &[self.what(texts), self.grid_words(texts)],
                );
                format!("{head} {position}")
            }
            None => self.fill_line(texts, texts.text(text_ids::REPORT_RECEIVED)),
        };
        if line.trim().is_empty() {
            return String::new();
        }
        match &self.reporter {
            // Every contact report is a message from headquarters; the boat that made it is named
            // in it.
            Reporter::Headquarters => texts.hq_contact_line(&line),
            Reporter::Boat(name) => texts.hq_contact_line(&format!("{name}: {line}")),
        }
    }

    /// The size word with the ship count (OpenSH's own form, [`text_ids::OWN_WHAT`]).
    fn what(&self, texts: &WorldTexts) -> String {
        fill(
            &texts.text(text_ids::OWN_WHAT),
            &[self.kind_word(texts), self.ships.to_string()],
        )
    }

    /// The grid as named in a report (OpenSH's own form, [`text_ids::OWN_GRID`]).
    fn grid_words(&self, texts: &WorldTexts) -> String {
        fill(
            &texts.text(text_ids::OWN_GRID),
            std::slice::from_ref(&self.grid),
        )
    }

    fn fill_line(&self, texts: &WorldTexts, format: String) -> String {
        fill(
            &format,
            &[
                texts.text(self.standing.text_id()),
                self.kind_word(texts),
                self.grid_words(texts),
                texts.text(compass_text_id(self.course_deg)),
                // Cut off to whole knots, not rounded.
                format!("{:.0}", self.speed_kn.trunc()),
            ],
        )
    }
}

/// How long after its last sensor fix a contact on the boat's plot still goes into the
/// player's contact report (seconds of game time, *reference*).
pub const PLAYER_REPORT_WINDOW_S: f64 = 300.0;

/// The contacts the player's contact report names, in the order given: of the `candidates`
/// (a group in play as reported, whether it is hostile to the boat, and the seconds since
/// the boat's own sensors last fixed its plot entry, `None` when the plot holds none,
/// [`HeldGroups::since_fix`]) each enemy group of the small size or more (size class 1 and
/// up: a convoy or a task force, [`ContactSizes`]) fixed within the last
/// [`PLAYER_REPORT_WINDOW_S`] (*reference*). A lone ship is never named.
pub fn player_reports(
    candidates: impl IntoIterator<Item = (ContactReport, bool, Option<f64>)>,
) -> Vec<ContactReport> {
    candidates
        .into_iter()
        .filter(|(r, hostile, since)| {
            *hostile
                && r.size >= ContactSize::Small
                && since.is_some_and(|s| (0.0..=PLAYER_REPORT_WINDOW_S).contains(&s))
        })
        .map(|(r, _, _)| r)
        .collect()
}

/// The player's contact report as one log entry (`|` breaks its lines), in the data's
/// words: "Contact report" (4200); the date (the month's name, 691–702, as the captain's
/// log writes dates), the boat and her grid ("%s. Position %s", 4201); then one line per
/// contact ([`player_reports`]): a task force (warships only) "Task Force sighted.
/// Estimated speed %d knots. Estimated course %d degrees." (4203), anything else "Convoy
/// sighted. ..." (4202), speed and course cut off to whole numbers (*reference*). The time
/// is the log's own. Lines the set lacks are left out.
pub fn player_report_entry(
    texts: &WorldTexts,
    t: CampaignTime,
    boat: &str,
    grid: &str,
    contacts: &[ContactReport],
) -> String {
    let (year, month, day, _, _) = t.ymd_hm();
    let date = format!(
        "{} {day}, {year}",
        texts.text(text_ids::MONTHS + month.clamp(1, 12) - 1)
    );
    let mut lines = vec![
        texts.text(text_ids::PLAYER_REPORT),
        fill(
            &texts.text(text_ids::POSITION),
            &[format!("{date}, {boat}"), grid.to_string()],
        ),
    ];
    for c in contacts {
        let id = if c.warship {
            text_ids::TASK_FORCE_SIGHTED
        } else {
            text_ids::CONVOY_SIGHTED
        };
        lines.push(fill(
            &texts.text(id).replace('|', " "),
            &[
                format!("{:.0}", c.speed_kn.max(0.0).trunc()),
                format!("{:.0}", c.course_deg.rem_euclid(360.0).trunc()),
            ],
        ));
    }
    lines.retain(|l| !l.trim().is_empty());
    lines.join("|")
}

/// The nearest radio contact still standing at `t` among the reports `heard`: stock's
/// "Report contacts" (menu string 2905) reads the same plot entries with the same decay as
/// the map ([`radio_plot`]; `documentation/game/maps.md`). Returns the true
/// bearing from `boat` (degrees, 0 north, clockwise) and the range (km) to the reported
/// position (*ours*: the position as reported, not moved on by its course and speed).
pub fn nearest_radio_contact(
    heard: &[ContactReport],
    t: CampaignTime,
    boat: WorldPos,
    contacts: &RadioContacts,
) -> Option<(f64, f64)> {
    radio_plot(heard, t, contacts)
        .into_iter()
        .map(|r| {
            let d = r.position.0 - boat.0;
            (d.x, d.z, d.x.hypot(d.z))
        })
        .min_by(|a, b| a.2.total_cmp(&b.2))
        // East is +x, south +z: north is -z.
        .map(|(dx, dz, d)| (compass_degrees(dx.atan2(-dz)), d / 1000.0))
}

/// Whether the radio contact plot holds an entry of `group` at `t` among the reports
/// `heard` ([`radio_plot`]). A report of such a group only renews its entry; a report of a
/// group the plot does not hold creates one (`documentation/game/maps.md`).
pub fn plot_holds(
    heard: &[ContactReport],
    group: u64,
    t: CampaignTime,
    contacts: &RadioContacts,
) -> bool {
    radio_plot(heard, t, contacts)
        .iter()
        .any(|r| r.group == group)
}

/// How long a radio entry stands after its latest update (minutes): by the contact's kind,
/// chosen anew at each update and never by the sender: the important contacts' decay for a
/// warship or warship group, the opportunity contacts' for every other kind.
pub fn radio_decay_min(warship: bool, contacts: &RadioContacts) -> f64 {
    if warship {
        contacts.important_decay_min
    } else {
        contacts.opportunity_decay_min
    }
}

/// The radio contact plot at `t` from the reports `heard` (oldest first): one entry per ship
/// or group, renewed in place: a later report moves the one entry to the newly reported
/// position and restarts its full decay ([`radio_decay_min`] of that report's kind); the
/// entry is gone once that decay has run out (`documentation/game/maps.md`). Everything that reads
/// the plot (the map, the smoke report, the contact report, the radioman's nearest contact) sees
/// these entries. A report from beyond the display range of its kind was never entered
/// ([`ContactReports::scan`]), and an entry once made stays without a range test. In the order the
/// entries were first heard.
pub fn radio_plot<'a>(
    heard: &'a [ContactReport],
    t: CampaignTime,
    contacts: &RadioContacts,
) -> Vec<&'a ContactReport> {
    let mut out: Vec<&ContactReport> = Vec::new();
    for r in heard {
        match out.iter_mut().find(|e| e.group == r.group) {
            Some(e) if r.at >= e.at => *e = r,
            Some(_) => {}
            None => out.push(r),
        }
    }
    out.retain(|r| (0.0..=radio_decay_min(r.warship, contacts)).contains(&((t.0 - r.at.0) as f64)));
    out
}

/// The radio man's answer to the report-contacts order: the nearest radio contact's
/// bearing off the bow (degrees) and range in km (4809) or no radio traffic (4810), stock's lines;
/// `None` where the set has no such line (the packs reuse 4809 for abandoning ship).
pub fn nearest_contact_line(texts: &WorldTexts, nearest: Option<(f64, f64)>) -> Option<String> {
    let format = texts
        .get(text_ids::NEAREST_CONTACT)
        .filter(|f| f.contains('%'))?;
    match nearest {
        Some((bearing, km)) => Some(fill(
            &format,
            &[format!("{bearing:03.0}"), format!("{km:.1}")],
        )),
        None => Some(texts.text(text_ids::NO_RADIO_CONTACT)),
    }
}

/// A friendly U-boat of the layers near the player.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct FriendlyBoat {
    /// Its group ([`pack_key`]).
    pub group: u64,
    /// Unit name.
    pub name: String,
    /// Class.
    pub class: String,
    /// Where (map metres).
    pub position: WorldPos,
}

/// What one report scan found.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ReportScan {
    /// New reports, in group order.
    pub reports: Vec<ContactReport>,
    /// The friendly boats within the report radius.
    pub friends: Vec<FriendlyBoat>,
}

/// The kind and size of a group by the data's sizes: its surface ships, warships being the
/// type codes 0–16 (*data*, the roster's warship types).
pub fn kind_of(group: &SpawnGroup, sizes: &ContactSizes) -> (ContactKind, ContactSize) {
    let ships = group
        .units
        .iter()
        .filter(|u| u.kind == UnitKind::Ship)
        .count();
    let warships = group
        .units
        .iter()
        .filter(|u| u.kind == UnitKind::Ship && (0..=16).contains(&u.type_code))
        .count();
    sizes.classify(ships, warships)
}

/// Whether a group is warships only (so a warship or task force report): at least one surface
/// ship, all of them warships (the type codes of [`kind_of`]).
pub fn warships_only(group: &SpawnGroup) -> bool {
    let ships = group
        .units
        .iter()
        .filter(|u| u.kind == UnitKind::Ship)
        .count();
    let warships = group
        .units
        .iter()
        .filter(|u| u.kind == UnitKind::Ship && (0..=16).contains(&u.type_code))
        .count();
    ships > 0 && warships >= ships
}

/// `group` without its units `sunk` (by name); the command passes to the first left when
/// its own unit is sunk. Borrowed as it is when none is.
pub fn living(group: &SpawnGroup, sunk: impl Fn(&str) -> bool) -> Cow<'_, SpawnGroup> {
    if !group.units.iter().any(|u| sunk(&u.name)) {
        return Cow::Borrowed(group);
    }
    let mut out = group.clone();
    out.units.retain(|u| !sunk(&u.name));
    let command = group.units.get(group.command).map(|u| u.name.as_str());
    out.command = command
        .and_then(|c| out.units.iter().position(|u| u.name == c))
        .unwrap_or(0);
    Cow::Owned(out)
}

/// The side of a group (its command unit's).
fn side_of(group: &SpawnGroup) -> i64 {
    group.units.get(group.command).map_or(0, |u| u.side)
}

/// The friendly boats among `groups`: every submarine of `player_side` that is not a
/// U-tanker, alone or sailing in another side's group (a shadower).
pub fn friendly_boats(groups: &[SpawnGroup], player_side: i64) -> Vec<FriendlyBoat> {
    groups
        .iter()
        .filter(|g| g.category == GroupCategory::Sea)
        .flat_map(|g| {
            g.units
                .iter()
                .filter(|u| {
                    u.kind == UnitKind::Submarine
                        && u.side == player_side
                        && !super::is_tanker(&u.class)
                })
                .map(|u| FriendlyBoat {
                    group: pack_key(g.key),
                    name: u.name.clone(),
                    class: u.class.clone(),
                    position: u.position,
                })
        })
        .collect()
}

/// The report clock of a patrol: the last slot rolled per group.
#[derive(Debug, Clone, PartialEq, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct ContactReports {
    /// The campaign seed.
    pub seed: u64,
    /// Last report slot rolled, per group ([`pack_key`]).
    pub slots: BTreeMap<u64, i64>,
    /// Reports made so far.
    pub made: u32,
    /// The data's radio contact settings (not saved: read with the data).
    #[serde(skip)]
    pub contacts: RadioContacts,
}

impl ContactReports {
    /// A report clock with the campaign seed.
    pub fn new(seed: u64) -> Self {
        ContactReports {
            seed,
            ..Self::default()
        }
    }

    /// Scans the campaign at `t` around the boat (`player_side` 1 Allies, 2 Axis): the
    /// reports due and the friendly boats near, with no ship sunk.
    pub fn update(
        &mut self,
        campaign: &Campaign,
        t: CampaignTime,
        boat: GeoPos,
        player_side: i64,
    ) -> ReportScan {
        let reach = self.contacts.reach_m();
        let groups = campaign.spawns_in(t, &Area::around(boat, reach), self.seed);
        self.scan(&groups, t, WorldPos::from_geo(boat), player_side, |_, _| {
            false
        })
    }

    /// [`Self::update`] over groups already placed at `t`, the boat at `boat`, with
    /// `sunk(group, unit name)` telling the units sunk (a group's [`pack_key`]): a report
    /// counts only the living ships in its group's size and kind, a group with every ship
    /// sunk is not reported (so a sunk single ship is never reported again), and a sunk
    /// boat reports nothing.
    pub fn scan(
        &mut self,
        groups: &[SpawnGroup],
        t: CampaignTime,
        boat: WorldPos,
        player_side: i64,
        sunk: impl Fn(u64, &str) -> bool,
    ) -> ReportScan {
        let mut friends = friendly_boats(groups, player_side);
        friends.retain(|f| !sunk(f.group, &f.name));
        let mut seen = BTreeMap::new();
        let mut reports = Vec::new();
        for g in groups {
            let (every, percent) = g.report_pos;
            if g.category != GroupCategory::Sea || every <= 0 || percent <= 0 {
                continue;
            }
            let standing = Standing::of(side_of(g), player_side);
            let key = pack_key(g.key);
            let living = living(g, |name| sunk(key, name));
            let g = living.as_ref();
            if g.units.is_empty() {
                continue;
            }
            let (kind, size) = kind_of(g, &self.contacts.sizes);
            let ships = g.units.iter().filter(|u| u.kind == UnitKind::Ship).count();
            if ships == 0 || ships < self.contacts.sizes.single {
                continue;
            }
            let slot = t.minutes_since(g.started).max(0) / every;
            let last = self.slots.get(&key).copied().unwrap_or(slot);
            seen.insert(key, slot);
            if slot <= last {
                continue;
            }
            let roll = Roll::new(self.seed, Purpose::ContactReport, &[key, slot as u64]);
            if !roll.chance(percent, 0) {
                continue;
            }
            // Headquarters know their own side's ships without a boat's word (*ours*).
            let reporter = friends
                .iter()
                .filter(|_| standing != Standing::Friendly)
                .map(|f| {
                    let d = if f.group == key {
                        0.0
                    } else {
                        f.position.horizontal_distance(g.position)
                    };
                    (f, d)
                })
                .filter(|(_, d)| *d <= self.contacts.long_range_m)
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .map_or(Reporter::Headquarters, |(f, _)| {
                    Reporter::Boat(f.name.clone())
                });
            // A boat's own report is heard within the opportunity range; beyond it,
            // headquarters relays it. The range of the report itself goes by what was
            // sighted: warships the important range, anything else the opportunity range.
            let warship = warships_only(g);
            let d = g.position.horizontal_distance(boat);
            let reporter = match reporter {
                Reporter::Boat(_) if d > self.contacts.opportunity_range_m => {
                    Reporter::Headquarters
                }
                r => r,
            };
            if d > self.contacts.range_m(warship) {
                continue;
            }
            reports.push(ContactReport {
                group: key,
                at: t,
                position: g.position,
                grid: GridSquare::name_at(g.geo(), 4).unwrap_or_else(|| "?".into()),
                course_deg: g.course_deg,
                speed_kn: g.speed_kn,
                kind,
                ships,
                size,
                standing,
                reporter,
                warship,
            });
        }
        self.made += reports.len() as u32;
        self.slots = seen;
        ReportScan { reports, friends }
    }
}

/// How long radio news of a contact the boat's own sensors held is ignored, in seconds of
/// game time, counted from the entry's sensor mark.
pub const HELD_NEWS_IGNORED_S: f64 = 90.0;

/// One entry of the boat's contact plot made by its own sensors.
#[derive(Debug, Clone, Copy, PartialEq)]
struct HeldEntry {
    /// Game second of the entry's sensor mark.
    mark: f64,
    /// Game second a sensor last held it (the entry decays from here).
    last: f64,
    /// Seconds it stands without a sensor ([`RadioContacts::precise_decay_s`] for lookouts
    /// and radar, [`RadioContacts::imprecise_decay_s`] for the hydrophone and the sonar).
    decay: f64,
}

/// The entries of the contact plot the boat's own sensors made (lookouts, radar,
/// hydrophone, sonar; not the radar warning receiver, not earlier radio news), by
/// [`pack_key`]: radio news of an entry whose sensor mark is under [`HELD_NEWS_IGNORED_S`]
/// of game time old is ignored and changes nothing (the radio man has nothing to add to what
/// the lookouts or the sound man already reported). Each ship and each group has its own
/// entry, judged alone: a ship's mark is renewed whenever a sensor holds it; a group's is
/// set when a sensor sighting of one of its ships creates the entry and not renewed by later
/// sightings (A? for the group's later sightings). An entry nobody holds decays and is made anew by the next sighting.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct HeldGroups {
    entries: BTreeMap<u64, HeldEntry>,
}

impl HeldGroups {
    /// Notes that the boat's sensors hold the entry `group` at game second `now`: `single`
    /// for a lone ship (its mark follows the sensors), else a group (its mark stays from the
    /// sighting that made the entry); `decay_s` how long the entry stands without a sensor.
    pub fn note(&mut self, group: u64, now: f64, single: bool, decay_s: f64) {
        match self.entries.get_mut(&group) {
            Some(e) if now - e.last <= e.decay => {
                e.last = now;
                e.decay = e.decay.max(decay_s);
                if single {
                    e.mark = now;
                }
            }
            _ => {
                self.entries.insert(
                    group,
                    HeldEntry {
                        mark: now,
                        last: now,
                        decay: decay_s,
                    },
                );
            }
        }
    }

    /// True if the entry of `group` has a sensor mark within the last
    /// [`HELD_NEWS_IGNORED_S`] seconds at `now`.
    pub fn recent(&self, group: u64, now: f64) -> bool {
        self.entries
            .get(&group)
            .is_some_and(|e| (0.0..=HELD_NEWS_IGNORED_S).contains(&(now - e.mark)))
    }

    /// Seconds from the last time a sensor held the entry of `group` to `now`, while the
    /// entry stands on the plot (`None`: no entry, or it has decayed).
    pub fn since_fix(&self, group: u64, now: f64) -> Option<f64> {
        self.entries
            .get(&group)
            .filter(|e| (0.0..=e.decay).contains(&(now - e.last)))
            .map(|e| now - e.last)
    }

    /// Drops the news of entries held lately from `reports` (they change nothing); forgets
    /// entries that have decayed.
    pub fn filter(&mut self, reports: &mut Vec<ContactReport>, now: f64) {
        self.entries.retain(|_, e| now - e.last <= e.decay);
        reports.retain(|r| !self.recent(r.group, now));
    }
}

#[cfg(test)]
pub(crate) mod tests;
