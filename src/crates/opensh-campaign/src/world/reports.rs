//! Contact reports: enemy groups whose position headquarters or a friendly U-boat radios to
//! the player (the owner, 2026-12-13: "HQ radios convoy sightings and contact reports").
//!
//! **Which groups and how often** (*data*): a group's `ReportPosMin` (minutes) and
//! `ReportPosProbability` (percent) (`notes/formats/mis/campaign-layers.md`, "Campaign layers"). OpenSH
//! reading: the group's life since its start is cut into report slots of `ReportPosMin`
//! minutes; at the start of each slot its position is reported with
//! `ReportPosProbability` percent. A group seen for the first time waits for its next slot
//! (no burst of reports when a patrol starts). Groups with `ReportPosMin` ≤ 0 or
//! probability 0 are never reported.
//!
//! **Which groups the player hears of**: convoys and task forces ([`kind_of`], ours) of a
//! side hostile to the player (the owner: "HQ radios convoy sightings and contact
//! reports"; single ships would flood the radio: about 15 at the start of a stock patrol in
//! the Channel), within the data's display range of radio contacts from the boat
//! ([`RadioContacts`], `Contacts.cfg` `[ContactSettings]`): headquarters' reports within the
//! important contacts' range (stock 1500 km, OAE 500, GWX 750), a boat's own within the
//! opportunity contacts' range (stock 300 km, OAE 200, GWX 250); a boat's sighting beyond
//! that comes relayed by headquarters. That headquarters' reports are the "important" ones
//! is our reading of the key names.
//!
//! **Who reports** (ours, the owner's "other U-boats sail the same ocean"): a U-boat of
//! the player's side sailing in the reported group itself (the packs put German Type VIIC/41
//! and IX boats into the Allied convoy templates, *data*: they shadow the convoy), else the
//! nearest friendly U-boat of the layers holding it at long range (the data's long contact
//! range, [`RadioContacts::long_range_m`]), else
//! headquarters. U-tankers do not report. Stock's layers hold no German submarine, so its
//! reports all come from headquarters (`documentation/campaign/README.md`).

use std::collections::BTreeMap;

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

/// The radio contact settings, `data/Cfg/Contacts.cfg` `[ContactSettings]` (*data*;
/// defaults: stock's values).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RadioContacts {
    /// `Display Range To Important Radio Contacts` (map metres): headquarters' reports.
    pub important_range_m: f64,
    /// `Display Range To Opportunity Radio Contacts` (map metres): a boat's reports.
    pub opportunity_range_m: f64,
    /// `Decay Time For Important Radio Contacts` (minutes): how long a reported contact
    /// (and an order on it) stands.
    pub important_decay_min: f64,
    /// `Decay Time For Opportunity Radio Contacts` (minutes).
    pub opportunity_decay_min: f64,
    /// `[ContactRange] Long` (m): the farthest a contact is held ("long range"): a friendly
    /// boat this near a group reports it, and the player's boat this near an ordered
    /// group has made contact (our use of the value).
    pub long_range_m: f64,
}

impl Default for RadioContacts {
    fn default() -> Self {
        RadioContacts {
            important_range_m: 1_500_000.0,
            opportunity_range_m: 300_000.0,
            important_decay_min: 2880.0,
            opportunity_decay_min: 540.0,
            long_range_m: 20_000.0,
        }
    }
}

impl RadioContacts {
    /// Reads `data/Cfg/Contacts.cfg`; missing keys keep stock's values.
    pub fn load(vfs: &Vfs) -> Self {
        let mut out = Self::default();
        let Ok(bytes) = vfs.read("data/Cfg/Contacts.cfg") else {
            tracing::warn!("data/Cfg/Contacts.cfg missing; stock radio contact settings used");
            return out;
        };
        let ini = Ini::parse(&bytes, Comments::for_extension("cfg"));
        let get = |key: &str| {
            ini.get("ContactSettings", key)
                .and_then(|v| v.split(';').next()?.trim().parse::<f64>().ok())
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
        if let Some(m) = ini
            .get("ContactRange", "Long")
            .and_then(|v| v.split(';').next()?.trim().parse::<f64>().ok())
            .filter(|v| *v > 0.0)
        {
            out.long_range_m = m;
        }
        out
    }

    /// The farthest report heard (map metres).
    pub fn reach_m(&self) -> f64 {
        self.important_range_m.max(self.opportunity_range_m)
    }
}

/// What was sighted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ContactKind {
    /// At least 5 merchants and an escort (the campaign statistics' definition).
    Convoy,
    /// Warships only, at least two.
    TaskForce,
    /// Anything else.
    #[default]
    Ships,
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
    /// Who reported it.
    pub reporter: Reporter,
}

impl ContactReport {
    /// The radio line, in the data's words where the set has them: GWX's "Radio contact
    /// report received! ..." (816), else the report line all sets have (4195), with the
    /// reporter in front. The fields are our reading of the line: kind, size, grid,
    /// course, speed.
    pub fn text(&self, texts: &WorldTexts) -> String {
        let kind = match self.kind {
            ContactKind::Convoy => "Convoy",
            ContactKind::TaskForce => "Task Force",
            ContactKind::Ships => "Ships",
        };
        let format = texts
            .get(text_ids::REPORT_RECEIVED)
            .or_else(|| texts.get(text_ids::REPORTED))
            .unwrap_or_else(|| "Contact Reported. %s %s , %s , Course %s, Speed %d KTS!".into());
        let line = fill(
            &format,
            &[
                kind.into(),
                format!("({} ships)", self.ships),
                format!("grid {}", self.grid),
                format!("{:03.0}", self.course_deg.rem_euclid(360.0)),
                format!("{:.0}", self.speed_kn),
            ],
        );
        match &self.reporter {
            Reporter::Headquarters => format!("BdU: {line}"),
            Reporter::Boat(name) => format!("{name}: {line}"),
        }
    }
}

/// The nearest radio contact still standing at `t` among the reports `heard` (stock's
/// "Report contacts", menu string 2905): a report stands for the data's decay time of its
/// kind (headquarters' the important contacts', a boat's the opportunity contacts';
/// [`RadioContacts`]). Returns the true bearing from `boat` (degrees, 0 north, clockwise)
/// and the range (km) to the reported position (*ours*: the position as reported, not
/// moved on by its course and speed).
pub fn nearest_radio_contact(
    heard: &[ContactReport],
    t: CampaignTime,
    boat: WorldPos,
    contacts: &RadioContacts,
) -> Option<(f64, f64)> {
    heard
        .iter()
        .filter(|r| {
            let decay = match r.reporter {
                Reporter::Headquarters => contacts.important_decay_min,
                Reporter::Boat(_) => contacts.opportunity_decay_min,
            };
            let age = (t.0 - r.at.0) as f64;
            (0.0..=decay).contains(&age)
        })
        .map(|r| {
            let d = r.position.0 - boat.0;
            (d.x, d.z, d.x.hypot(d.z))
        })
        .min_by(|a, b| a.2.total_cmp(&b.2))
        // East is +x, south +z: north is -z.
        .map(|(dx, dz, d)| (dx.atan2(-dz).to_degrees().rem_euclid(360.0), d / 1000.0))
}

/// The radio man's answer to "Report contacts": the data's "Nearest radio contact at
/// bearing …, range … Km!" (4809) or "No radio messages received!" (4810), stock's lines;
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
        None => Some(texts.or(text_ids::NO_RADIO_CONTACT, "No radio messages received!")),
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

/// The kind of a group.
pub fn kind_of(group: &SpawnGroup) -> ContactKind {
    let (ships, escorts) = group.count_escorts();
    let warships = group
        .units
        .iter()
        .filter(|u| u.kind == UnitKind::Ship && (0..=16).contains(&u.type_code))
        .count();
    if ships >= 5 && escorts >= 1 {
        ContactKind::Convoy
    } else if warships >= 2 && warships == group.units.len() {
        ContactKind::TaskForce
    } else {
        ContactKind::Ships
    }
}

/// The side of a group (its command unit's).
fn side_of(group: &SpawnGroup) -> i64 {
    group.units.get(group.command).map_or(0, |u| u.side)
}

fn hostile(a: i64, b: i64) -> bool {
    a != b && a != 0 && b != 0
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
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ContactReports {
    /// The campaign seed.
    pub seed: u64,
    /// Last report slot rolled, per group ([`pack_key`]).
    pub slots: BTreeMap<u64, i64>,
    /// Reports made so far.
    pub made: u32,
    /// The data's radio contact settings (not saved: read with the data).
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
    /// reports due and the friendly boats near.
    pub fn update(
        &mut self,
        campaign: &Campaign,
        t: CampaignTime,
        boat: GeoPos,
        player_side: i64,
    ) -> ReportScan {
        let reach = self.contacts.reach_m();
        let groups = campaign.spawns_in(t, &Area::around(boat, reach), self.seed);
        self.scan(&groups, t, WorldPos::from_geo(boat), player_side)
    }

    /// [`Self::update`] over groups already placed at `t`, the boat at `boat`.
    pub fn scan(
        &mut self,
        groups: &[SpawnGroup],
        t: CampaignTime,
        boat: WorldPos,
        player_side: i64,
    ) -> ReportScan {
        let friends = friendly_boats(groups, player_side);
        let mut seen = BTreeMap::new();
        let mut reports = Vec::new();
        for g in groups {
            let (every, percent) = g.report_pos;
            if g.category != GroupCategory::Sea
                || every <= 0
                || percent <= 0
                || !hostile(side_of(g), player_side)
                || g.units.is_empty()
            {
                continue;
            }
            let kind = kind_of(g);
            if kind == ContactKind::Ships {
                continue;
            }
            let key = pack_key(g.key);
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
            let reporter = friends
                .iter()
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
            // headquarters relays it within the important range.
            let d = g.position.horizontal_distance(boat);
            let reporter = match reporter {
                Reporter::Boat(_) if d > self.contacts.opportunity_range_m => {
                    Reporter::Headquarters
                }
                r => r,
            };
            if d > self.contacts.important_range_m {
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
                ships: g.units.len(),
                reporter,
            });
        }
        self.made += reports.len() as u32;
        self.slots = seen;
        ReportScan { reports, friends }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::layers::{Layer, parse_layer};
    use crate::roster::Roster;

    /// One British convoy template (5 merchants, 1 escort) reported every 6 hours at 100 %,
    /// and a German U-boat group about 11 km off it (within stock's 20 km long contact range).
    pub(crate) const LAYER: &str = "\r\n[Mission]\r\nMissionType=0\r\nMissionDataType=1\r\n\r\n\
        [RndGroup 1]\r\nGroupName=HX\r\nCategory=0\r\nCommandEntry=0\r\nLong=0.000000\r\nLat=6000000.000000\r\n\
        Height=0.000000\r\nDelayMin=60\r\nDelayMinInterv=100000\r\nSpawnProbability=100\r\nRandStartRadius=0.000000\r\n\
        ReportPosMin=360\r\nReportPosProbability=100\r\nHeading=90.000000\r\nSpeed=8.000000\r\nColumnsNo=2\r\nSpacing=600\r\n\
        DeleteOnLastWaypoint=true\r\nCurrentInstanceID=0\r\nGameEntryDate=19410101\r\nGameEntryTime=0\r\n\
        GameExitDate=19411231\r\nGameExitTime=0\r\nNextWP=0\r\n\r\n\
        [RndGroup 1.RndUnit 1]\r\nClass=NKD\r\nType=102\r\nOrigin=British\r\nSide=1\r\nCargoExt=-1\r\nCargoInt=-1\r\n\
        CfgDate=19390101\r\nNo=5\r\nEscort=false\r\nSpawnProbability=100\r\nCrewRating=2\r\n\r\n\
        [RndGroup 1.RndUnit 2]\r\nClass=NFL\r\nType=2\r\nOrigin=British\r\nSide=1\r\nCargoExt=-1\r\nCargoInt=-1\r\n\
        CfgDate=19390101\r\nNo=1\r\nEscort=true\r\nSpawnProbability=100\r\nCrewRating=2\r\n\r\n\
        [RndGroup 1.Waypoint 1]\r\nSpeed=8.000000\r\nRadius=0.000000\r\nLoop=-1\r\nLoopProbability=100\r\n\
        Long=2000000.000000\r\nLat=6000000.000000\r\nHeight=0.000000\r\n\r\n\
        [RndGroup 2]\r\nGroupName=GE Subs\r\nCategory=0\r\nCommandEntry=0\r\nLong=10000.000000\r\nLat=6005000.000000\r\n\
        Height=0.000000\r\nDelayMin=60\r\nDelayMinInterv=100000\r\nSpawnProbability=100\r\nRandStartRadius=0.000000\r\n\
        ReportPosMin=0\r\nReportPosProbability=0\r\nHeading=90.000000\r\nSpeed=8.000000\r\nColumnsNo=1\r\nSpacing=600\r\n\
        DeleteOnLastWaypoint=true\r\nCurrentInstanceID=0\r\nGameEntryDate=19410101\r\nGameEntryTime=0\r\n\
        GameExitDate=19411231\r\nGameExitTime=0\r\nNextWP=0\r\n\r\n\
        [RndGroup 2.RndUnit 1]\r\nClass=SSTypeVIIC\r\nType=200\r\nOrigin=German\r\nSide=2\r\nCargoExt=-1\r\nCargoInt=-1\r\n\
        CfgDate=19390101\r\nNo=1\r\nEscort=false\r\nSpawnProbability=100\r\nCrewRating=2\r\n\r\n\
        [RndGroup 2.Waypoint 1]\r\nSpeed=8.000000\r\nRadius=0.000000\r\nLoop=-1\r\nLoopProbability=100\r\n\
        Long=2010000.000000\r\nLat=6005000.000000\r\nHeight=0.000000\r\n";

    fn campaign() -> Campaign {
        let file = parse_layer(LAYER.as_bytes(), Layer::Random).unwrap();
        Campaign::from_layers(vec![(Layer::Random, file)], Roster::default())
    }

    #[test]
    fn a_group_is_reported_once_per_slot_by_the_boat_near_it() {
        let c = campaign();
        let mut r = ContactReports::new(1);
        let boat = GeoPos::new(1.0, 50.0, 0.0);
        let mut t = CampaignTime::from_codes(19410101, 600).unwrap();
        let mut all = Vec::new();
        let mut friends = 0;
        for _ in 0..48 {
            let scan = r.update(&c, t, boat, 2);
            friends = friends.max(scan.friends.len());
            all.extend(scan.reports);
            t = t.plus_minutes(30.0);
        }
        // 24 hours at one report per 6-hour slot, from the next slot on: 3 or 4.
        assert!((3..=4).contains(&all.len()), "{}", all.len());
        assert_eq!(friends, 1);
        let first = &all[0];
        assert_eq!(first.kind, ContactKind::Convoy);
        assert_eq!(first.ships, 6);
        assert_eq!(
            first.reporter,
            Reporter::Boat(
                c.spawns_in(t, &Area::World, 1)
                    .into_iter()
                    .find(|g| g.name == "GE Subs")
                    .unwrap()
                    .units[0]
                    .name
                    .clone()
            )
        );
        assert!(first.grid.len() >= 4, "{}", first.grid);
        let text = first.text(&WorldTexts::default());
        assert!(
            text.contains("Convoy") && text.contains("Course 090"),
            "{text}"
        );
        // An Allied player hears nothing of an Allied convoy.
        let mut r = ContactReports::new(1);
        assert!(r.update(&c, t, boat, 1).reports.is_empty());
    }

    #[test]
    fn the_nearest_standing_radio_contact() {
        use opensh_formats::menu::StringTable;
        let t0 = CampaignTime::parse("1941-03-01T00:00").unwrap();
        let report = |x: f64, z: f64, minutes: i64, reporter: Reporter| ContactReport {
            at: CampaignTime(t0.0 + minutes),
            position: WorldPos::new(x, 0.0, z),
            reporter,
            ..ContactReport::default()
        };
        let heard = vec![
            // 10 km north, by headquarters, still standing.
            report(0.0, -10_000.0, 0, Reporter::Headquarters),
            // 5 km east, by a boat, gone after the opportunity decay (540 min).
            report(5_000.0, 0.0, 0, Reporter::Boat("U-1".into())),
            // 30 km east, just heard.
            report(30_000.0, 0.0, 590, Reporter::Headquarters),
        ];
        let now = CampaignTime(t0.0 + 600);
        let rc = RadioContacts::default();
        let (bearing, km) = nearest_radio_contact(&heard, now, WorldPos::ORIGIN, &rc).unwrap();
        assert!(bearing.abs() < 1e-6 && (km - 10.0).abs() < 1e-9);
        let early = CampaignTime(t0.0 + 10);
        let (b, km) = nearest_radio_contact(&heard, early, WorldPos::ORIGIN, &rc).unwrap();
        assert!((b - 90.0).abs() < 1e-6 && (km - 5.0).abs() < 1e-9);
        let stock = WorldTexts::from_table(StringTable::parse(
            b"[STRINGS]\r\n4809=Nearest radio contact at bearing %03.0f, range %.1f Km!\r\n\
              4810=No radio messages received!\r\n",
        ));
        assert_eq!(
            nearest_contact_line(&stock, Some((5.0, 12.34))).as_deref(),
            Some("Nearest radio contact at bearing 005, range 12.3 Km!")
        );
        assert_eq!(
            nearest_contact_line(&stock, None).as_deref(),
            Some("No radio messages received!")
        );
        let pack = WorldTexts::from_table(StringTable::parse(
            b"[STRINGS]\r\n4809=Prepare to abandon U-boat!\r\n",
        ));
        assert!(nearest_contact_line(&pack, None).is_none());
    }
}
