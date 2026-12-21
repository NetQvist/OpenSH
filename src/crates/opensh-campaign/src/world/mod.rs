//! The living campaign world around a patrol (`documentation/campaign/living-world.md`, "The
//! living world"): what the game adds to the streamed traffic as campaign time passes.
//!
//! - [`reports`]: contact reports of enemy groups by headquarters or by the friendly
//!   U-boats of the layers (the groups' `ReportPosMin` / `ReportPosProbability`, *data*),
//!   and the friendly boats near the player (the wolfpack's members).
//! - [`orders`]: generated objectives: an order to intercept a reported convoy or task
//!   force, and the pack gathering on it (the data's headquarters lines).
//! - [`resupply`]: supply points (friendly naval bases, the scripted layer's supply ships
//!   and secret ports, U-tankers) and the docking rules.
//! - [`land`]: the land layer's defences as sites for the simulation's `land` module.
//! - [`attacks`]: the other U-boats attacking the convoys they meet (abstract away from the
//!   player; the ships sunk stay gone when a group streams in).
//!
//! Air patrols are [`crate::air`]. Every state here derives its save (serde), so a
//! patrol save carries it (`saves.md`, `campaign.world`).

pub mod attacks;
pub mod land;
pub mod orders;
pub mod pack_episode;
pub mod pack_gate;
pub mod reports;
pub mod resupply;
mod save;

use opensh_formats::lines::LineTable;
use opensh_formats::menu::StringTable;
use opensh_vfs::Vfs;

use crate::layers::Layer;
use crate::spawn::GroupKey;

pub use attacks::{AttackRules, Attackers, BoatAttack, BoatAttacks, PackAttacker, SunkShip};
pub use land::site_specs;
pub(crate) use orders::line as roll_line;
pub use orders::{InterceptOrder, OpenSea, OrderEvent, Pack, PackRules, RadioLine, WorldOrders};
pub use pack_gate::PackConditions;
pub use reports::{
    ContactKind, ContactReport, ContactReports, ContactSize, ContactSizes, FriendlyBoat,
    HELD_NEWS_IGNORED_S, HeldGroups, PLAYER_REPORT_WINDOW_S, RadioContacts, ReportScan, Reporter,
    Standing, compass_text_id, kind_text_id, nearest_contact_line, nearest_radio_contact,
    player_report_entry, player_reports, plot_holds, radio_decay_min, radio_plot,
};
pub use resupply::{
    DockKind, DockRefusal, OperationStep, ResupplyRules, ResupplyState, SupplyPoint, TankerOutcome,
    TankerSupply, WorldOrder, end_page_base, is_tanker, supply_points, tanker_supplies_type,
    world_order,
};
pub use save::{CarriedDamage, UnitDamage};

/// The living world's per-set switches the data cannot express (the profile's
/// `[CAMPAIGN WORLD]`, `[REPORTS] ContactReportInterval`, `[RESUPPLY]`, `[HQ REPLIES]` and
/// `[GRID CHANGE]`; read by
/// the game, `opensh::profile::world_rules`). The defaults are stock's (the observer,
/// 2026-12-14: no intercept orders, no wolfpack messages, no reports of other boats'
/// sinkings, aircraft not grounded by fog, no pack U-tanker rules).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct WorldRules {
    /// Headquarters orders the boat to intercept a reported convoy or task force
    /// ([`WorldOrders::intercept`]).
    pub intercept_orders: bool,
    /// A pack gathers on an order's contact with headquarters' pack lines
    /// ([`WorldOrders::packs`]; the packs' lines 4863–4892).
    pub wolfpacks: bool,
    /// The fewest and the most reports a pack episode takes (`PackReports`,
    /// [`PackRules::reports`]); `None`: [`pack_gate::DEFAULT_REPORTS`].
    pub pack_reports: Option<(u32, u32)>,
    /// The other boats' sinkings are radioed (ours: the data has no line for them).
    pub boat_kill_reports: bool,
    /// Least minutes between two of the player's contact reports (the packs' wolfpack
    /// rule); `None`: no limit.
    pub contact_report_interval_min: Option<f64>,
    /// From this mission fog level at the boat the air bases send no aircraft
    /// (`crate::air::AirPatrols::grounding_fog_level`; GWX's manual); `None`: never.
    pub grounding_fog_level: Option<i64>,
    /// A CAM ship launches once per mission and is then spent
    /// (`crate::air::AirPatrols::cam_one_flight`; GWX); off: a carrier like any other.
    pub cam_one_flight: bool,
    /// The packs' U-tanker rules ([`ResupplyRules::pack_tanker`]).
    pub pack_tanker: bool,
    /// The U-tanker's amounts and limits (the profile's `[RESUPPLY]` `TankerMinDays`,
    /// `TankerFuelShare`, `TankerMaxTorpedoes`, `TankerMaxWind`, `TankerHull`; missing keys
    /// keep [`ResupplyRules::default`]'s); its `pack_tanker` is [`Self::pack_tanker`]'s.
    pub tanker: ResupplyRules,
    /// The packs' status-answer odds and trouble limits (the profile's `[HQ REPLIES]`,
    /// [`crate::career::hq::HqReplyRules`]).
    pub hq: crate::career::hq::HqReplyRules,
    /// The new-grid table for grid requests (the profile's `[GRID CHANGE] Areas`,
    /// [`crate::career::requests::GridAreas`]); empty: the flotilla's patrol pool alone.
    pub grid_areas: crate::career::requests::GridAreas,
}

/// A group key packed into one number (layer, template index, instance): the form the
/// world's saved state and the land sites' tags use.
pub fn pack_key(key: GroupKey) -> u64 {
    (key.layer_id() << 62) | (u64::from(key.index) << 31) | u64::from(key.instance & 0x7FFF_FFFF)
}

/// The key of [`pack_key`].
pub fn unpack_key(v: u64) -> Option<GroupKey> {
    let layer = match v >> 62 {
        1 => Layer::Land,
        2 => Layer::Random,
        3 => Layer::Scripted,
        _ => return None,
    };
    Some(GroupKey {
        layer,
        index: ((v >> 31) & 0x7FFF_FFFF) as u32,
        instance: (v & 0x7FFF_FFFF) as u32,
    })
}

impl GroupKey {
    fn layer_id(self) -> u64 {
        match self.layer {
            Layer::Land => 1,
            Layer::Random => 2,
            Layer::Scripted => 3,
        }
    }
}

/// Ids of the data's strings the world uses (`data/Menu/<lang>_menu.txt`, *data*).
pub mod text_ids {
    /// The go-alongside menu entry with a place (stock and packs).
    pub const DOCK_AT: u32 = 151;
    /// Carry on (a menu entry).
    pub const CONTINUE: u32 = 575;
    /// Head for base (a menu entry).
    pub const RETURN: u32 = 576;
    /// A contact report heard: what, size, grid, course, speed (all sets; GWX words it
    /// its own way).
    pub const REPORT_RECEIVED: u32 = 816;
    /// "Contact Reported": what, size, grid, course, speed (all sets). Not used: never the
    /// player's own report ([`PLAYER_REPORT`]), and headquarters' relayed sightings take
    /// [`CONVOY_SIGHTED`] / [`TASK_FORCE_SIGHTED`] (the observer, 2026-12-14).
    pub const REPORTED: u32 = 4195;
    /// Stock: headquarters' acknowledgement of the player's
    /// report (the observer, 2026-12-14); the packs reword it (logged and plotted, attack
    /// if possible).
    pub const REPORT_ACKNOWLEDGED: u32 = 4196;
    /// The heading of the player's contact report ("Contact report", all sets).
    pub const PLAYER_REPORT: u32 = 4200;
    /// A contact with its position (all sets); in the player's contact report the date and
    /// the boat, then her grid.
    pub const POSITION: u32 = 4201;
    /// A convoy sighted with estimated speed and course (`|` line breaks).
    pub const CONVOY_SIGHTED: u32 = 4202;
    /// A task force sighted (as 4202).
    pub const TASK_FORCE_SIGHTED: u32 = 4203;
    /// The first month's name ("January"; the twelve in order, all sets).
    pub const MONTHS: u32 = 691;
    /// The first compass name ("N"; the sixteen clockwise in order, all sets).
    pub const COMPASS: u32 = 2110;
    /// Whose ships are reported: neutral (+1 friendly, +2 enemy; all sets).
    pub const NEUTRAL: u32 = 4250;
    /// A single contact's name (all sets).
    pub const SHIP: u32 = 4255;
    /// Size word: small convoy.
    pub const SMALL_CONVOY: u32 = 4256;
    /// Size word: convoy.
    pub const CONVOY: u32 = 4257;
    /// Size word: large convoy.
    pub const LARGE_CONVOY: u32 = 4258;
    /// A single warship's name (all sets).
    pub const WARSHIP: u32 = 4260;
    /// Size word: task force.
    pub const TASK_FORCE: u32 = 4261;
    /// Close the supply boat first (the crew, near a supply point but not
    /// alongside; all sets).
    pub const MOVE_BESIDE: u32 = 4607;
    /// Supplies being taken aboard.
    pub const TRANSFERRING: u32 = 4608;
    /// Supply under way.
    pub const SUPPLY_ONGOING: u32 = 4609;
    /// Supply broken off.
    pub const SUPPLY_INTERRUPTED: u32 = 4610;
    /// Supply finished.
    pub const SUPPLY_COMPLETED: u32 = 4611;
    /// Going alongside (the crew; stock and GWX word it slightly differently).
    pub const DOCKING: u32 = 4615;
    /// Packs: supply at sea finished, with the torpedoes taken aboard.
    pub const TANKER_DONE: u32 = 4830;
    /// Packs: the sea too rough to go alongside.
    pub const TANKER_WEATHER: u32 = 4831;
    /// Packs: supplied at this point already.
    pub const TANKER_REPEATED: u32 = 4832;
    /// Packs: the boat type cannot be supplied at sea.
    pub const TANKER_TYPE: u32 = 4833;
    /// Packs: headquarters' orders to attack alone (4863..=4866).
    pub const ATTACK_ALONE: std::ops::RangeInclusive<u32> = 4863..=4866;
    /// Packs: headquarters' answers to a first contact report, other boats coming
    /// (4867..=4870).
    pub const FIRST_REPORT: std::ops::RangeInclusive<u32> = 4867..=4870;
    /// Packs: the pack has assembled (4881..=4884).
    pub const PACK_ASSEMBLED: std::ops::RangeInclusive<u32> = 4881..=4884;
    /// Packs: headquarters' answers to the contact holder's later reports, hold contact
    /// and transmit hourly (4871..=4878).
    pub const HOLD_CONTACT: std::ops::RangeInclusive<u32> = 4871..=4878;
    /// Packs: the pack is on the way, to a boat that did not report the contact itself
    /// (4879..=4880).
    pub const PACK_COMING: std::ops::RangeInclusive<u32> = 4879..=4880;
    /// Packs: the pack is called off at a report ("low on fuel", "local fog", ...: 4885..=4888).
    pub const PACK_CALL_OFF: std::ops::RangeInclusive<u32> = 4885..=4888;
    /// Packs: a pack marked to fail ends with one of these when the number of reports is
    /// reached (4889..=4892).
    pub const PACK_FAILS: std::ops::RangeInclusive<u32> = 4889..=4892;
    /// Packs: the pack gives up after waiting too long ("low on fuel").
    pub const PACK_LOW_FUEL: u32 = 4885;
    /// Packs: the pack gives up in fog ("local fog", solo attack).
    pub const PACK_FOG: u32 = 4886;
    /// Packs: the pack gives up in heavy weather ("weather expected to deteriorate").
    pub const PACK_WEATHER: u32 = 4887;
    /// Packs: the pack cannot reach the convoy (every boat lost on the way).
    pub const PACK_UNREACHABLE: u32 = 4888;
    /// Packs: enemy reinforcements join the convoy tomorrow, the holder attacks tonight
    /// (the packs' comment: the pack cannot reach the area for massive enemy activity).
    pub const PACK_REINFORCEMENTS: u32 = 4889;
    /// Packs: the pack disbanded (the contact lapsed or is gone before the attack).
    pub const PACK_DISBANDED: u32 = 4890;
    /// Packs: strong enemy activity around the convoy, attack alone (the packs' comment:
    /// massive enemy activity).
    pub const PACK_ENEMY_ACTIVITY: u32 = 4891;
    /// Packs: no report of the convoy for too long, the pack lost it.
    pub const PACK_CONTACT_LOST: u32 = 4892;
    /// Packs: headquarters did not get the last message ("Error in transmission! Repeat
    /// last message!").
    pub const TRANSMISSION_ERROR: u32 = 4836;
    /// Stock: the nearest radio contact's bearing and range in km (the packs use the
    /// id for their abandon-boat warning).
    pub const NEAREST_CONTACT: u32 = 4809;
    /// Stock: no radio traffic.
    pub const NO_RADIO_CONTACT: u32 = 4810;
    /// The report went out (all sets).
    pub const REPORT_SENT: u32 = 4811;
    /// The report could not be sent (all sets).
    pub const REPORT_FAILED: u32 = 4812;
    /// OpenSH's own: a contact's kind word with its ship count.
    pub const OWN_WHAT: u32 = 90200;
    /// OpenSH's own: a grid square in a report.
    pub const OWN_GRID: u32 = 90202;
    /// OpenSH's own: headquarters' intercept order (the objective).
    pub const OWN_OPERATE: u32 = 90203;
    /// OpenSH's own: the intercept objective, by kind (convoy, task force, ships; +0 … +2;
    /// the grid).
    pub const OWN_INTERCEPT: u32 = 90204;
    /// OpenSH's own: another boat attacked a convoy (boat, grid, ships, tons; +0 one ship,
    /// +1 more).
    pub const OWN_BOAT_ATTACK: u32 = 90210;
    /// OpenSH's own: another boat sank a ship (boat, ship, tons).
    pub const OWN_BOAT_KILL: u32 = 90212;
    /// OpenSH's own: an intercept objective done (the objective).
    pub const OWN_OBJECTIVE_DONE: u32 = 90213;
    /// OpenSH's own: an intercept objective failed (the objective).
    pub const OWN_OBJECTIVE_FAILED: u32 = 90214;
    /// OpenSH's own: supplied by stock's U-tanker (the tanker, torpedoes loaded).
    pub const OWN_SUPPLIED: u32 = 90215;
    /// OpenSH's own: refitted in a port (the port, torpedoes loaded).
    pub const OWN_REFIT: u32 = 90216;
    /// OpenSH's own: a request this set does not offer.
    pub const OWN_NO_REQUEST: u32 = 90217;
    /// OpenSH's own: the crew of an abandoned boat picked up by a U-boat.
    pub const OWN_CREW_RESCUED: u32 = 90218;
    /// OpenSH's own: the crew of an abandoned boat taken prisoner.
    pub const OWN_CREW_CAPTURED: u32 = 90219;
    /// Headquarters' name as a radio sender (all sets).
    pub const BDU: u32 = 4193;
    /// The radio log's heading of a headquarters message ("Radio Message", all sets).
    pub const RADIO_MESSAGE: u32 = 4190;
    /// The message log's line for a headquarters message received ("Radio Message
    /// Received", all sets).
    pub const RADIO_RECEIVED: u32 = 4191;
    /// The layout of a headquarters message (`From: %s|To: %s|%s`: sender, receiver, text).
    pub const MESSAGE_LAYOUT: u32 = 4192;
    /// The radio log's heading of a radio contact report ("Radio Contact Report").
    pub const RADIO_CONTACT_REPORT: u32 = 4194;
}

/// Marks a headquarters line that is a radio contact report, in the logs that hold lines as
/// plain text ([`WorldTexts::hq_contact_line`], [`RadioFormat::entry`]); an invisible
/// character, removed by [`plain`].
pub const CONTACT_MARK: char = '\u{2063}';

/// The line without [`CONTACT_MARK`].
pub fn plain(line: &str) -> &str {
    line.strip_prefix(CONTACT_MARK).unwrap_or(line)
}

/// A radio log line as the radio messages page and the message log show it.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct RadioEntry {
    /// The page's heading after the time (key 4194 for a radio contact report, 4190 for any
    /// other headquarters message); empty for a line that is not from headquarters.
    pub heading: String,
    /// The message: the data's layout `From: BdU|To: <boat>|<text>` for a headquarters
    /// message, else the plain line.
    pub text: String,
    /// The message log's line for it (key 4191 for a headquarters message that is not a
    /// contact report); `None`: the line's text goes there with the radio prefix.
    pub log_line: Option<String>,
}

/// How headquarters' radio lines are laid out in a set: the data's strings 4190 to 4194 and
/// the boat's name as the receiver (every
/// headquarters message is "from BdU", laid out by 4192; only radio contact reports are
/// headed 4194, all others 4190 with the log line 4191). Empty (default): lines stay plain.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct RadioFormat {
    sender: String,
    layout: String,
    message: String,
    contact: String,
    received: String,
    boat: String,
}

impl RadioFormat {
    /// The set's layout with `boat` as the receiver (`None` strings: no headquarters layout).
    pub fn new(texts: &WorldTexts, boat: &str) -> Self {
        let get = |id| {
            texts
                .get(id)
                .map(|s| s.trim().to_string())
                .unwrap_or_default()
        };
        RadioFormat {
            sender: get(text_ids::BDU),
            layout: texts.get(text_ids::MESSAGE_LAYOUT).unwrap_or_default(),
            message: get(text_ids::RADIO_MESSAGE),
            contact: get(text_ids::RADIO_CONTACT_REPORT),
            received: get(text_ids::RADIO_RECEIVED),
            boat: boat.to_string(),
        }
    }

    /// One logged radio line as the pages show it.
    pub fn entry(&self, raw: &str) -> RadioEntry {
        let contact = raw.starts_with(CONTACT_MARK);
        let line = plain(raw);
        let body = (!self.sender.is_empty())
            .then(|| line.strip_prefix(&format!("{}: ", self.sender)))
            .flatten();
        let Some(body) = body else {
            return RadioEntry {
                heading: String::new(),
                text: line.to_string(),
                log_line: None,
            };
        };
        let text = if self.layout.is_empty() {
            line.to_string()
        } else {
            fill(
                &self.layout,
                &[self.sender.clone(), self.boat.clone(), body.to_string()],
            )
        };
        RadioEntry {
            heading: if contact {
                &self.contact
            } else {
                &self.message
            }
            .clone(),
            text,
            log_line: (!contact && !self.received.is_empty()).then(|| self.received.clone()),
        }
    }
}

/// The world's message lines: the set's strings over OpenSH's own
/// ([`opensh_formats::lines`]); a line neither has is not shown (stock has no U-tanker or
/// pack lines).
#[derive(Debug, Clone, Default)]
pub struct WorldTexts {
    lines: LineTable,
}

impl WorldTexts {
    /// The set's lines in `lang` over OpenSH's own (`opensh_assets::language::load_lines`:
    /// a language the set lacks is English).
    pub fn load(vfs: &Vfs, lang: &str) -> Self {
        WorldTexts {
            lines: opensh_assets::language::load_lines(vfs, lang),
        }
    }

    /// A table of strings (tests); missing lines show their bare id.
    pub fn from_table(table: StringTable) -> Self {
        WorldTexts {
            lines: LineTable::new(table, StringTable::default()).showing_ids(),
        }
    }

    /// The shown text of `id`, trimmed, if the set or OpenSH's own table has it.
    pub fn get(&self, id: u32) -> Option<String> {
        self.lines
            .get(id)
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
    }

    /// The shown text of `id`, trimmed; empty (or `#<id>` when ids are shown) if no table
    /// has it.
    pub fn text(&self, id: u32) -> String {
        self.lines.text(id).trim().to_string()
    }

    /// True if the set (or OpenSH's own table) has the string.
    pub fn has(&self, id: u32) -> bool {
        self.get(id).is_some()
    }

    /// A headquarters radio line: the sender's name (the set's string 4193,
    /// [`text_ids::BDU`]; the radio log's heading) before `line`; the bare line where no
    /// table has the name.
    pub fn hq_line(&self, line: &str) -> String {
        match self.get(text_ids::BDU) {
            Some(sender) => format!("{sender}: {line}"),
            None => line.to_string(),
        }
    }

    /// [`Self::hq_line`] for a radio contact report: marked ([`CONTACT_MARK`]) so that the
    /// radio page heads it "Radio Contact Report" ([`RadioFormat::entry`]).
    pub fn hq_contact_line(&self, line: &str) -> String {
        format!("{CONTACT_MARK}{}", self.hq_line(line))
    }
}

/// Fills a printf-style text: `%s`, `%d` and `%<w>.<p>f` take the next argument in order
/// (`%%` is a percent sign); missing arguments leave the field empty.
pub fn fill(text: &str, args: &[String]) -> String {
    let mut out = String::with_capacity(text.len() + 16);
    let mut next = args.iter();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '%' {
            out.push(c);
            continue;
        }
        if chars.peek() == Some(&'%') {
            chars.next();
            out.push('%');
            continue;
        }
        // Flags, width and precision, then the conversion letter.
        let mut spec = String::new();
        while let Some(&d) = chars.peek() {
            if d.is_ascii_digit() || d == '.' || d == '-' || d == '0' {
                spec.push(d);
                chars.next();
            } else {
                break;
            }
        }
        match chars.next() {
            Some('s' | 'd' | 'f' | 'i' | 'u') => {
                if let Some(a) = next.next() {
                    out.push_str(a);
                }
            }
            Some(other) => {
                out.push('%');
                out.push_str(&spec);
                out.push(other);
            }
            None => out.push('%'),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_pack_and_unpack() {
        for key in [
            GroupKey {
                layer: Layer::Random,
                index: 2849,
                instance: 1_000_000,
            },
            GroupKey {
                layer: Layer::Land,
                index: 0,
                instance: 0,
            },
            GroupKey {
                layer: Layer::Scripted,
                index: 7763,
                instance: 3,
            },
        ] {
            assert_eq!(unpack_key(pack_key(key)), Some(key));
        }
        assert_eq!(unpack_key(0), None);
    }

    #[test]
    fn texts_fill_in_order() {
        assert_eq!(
            fill(
                "Report sent: %s %s, %s, course %s, %s kn",
                &[
                    "Convoy".into(),
                    "12 ships".into(),
                    "AN 1234".into(),
                    "275".into(),
                    "9".into()
                ]
            ),
            "Report sent: Convoy 12 ships, AN 1234, course 275, 9 kn"
        );
        assert_eq!(
            fill("%1.0f Torpedoes, 30%% fuel", &["3".into()]),
            "3 Torpedoes, 30% fuel"
        );
        assert_eq!(fill("Go alongside: %s", &[]), "Go alongside: ");
        let t = WorldTexts::from_table(StringTable::parse(
            b"[STRINGS]\r\n4838=Fine work!\t\t ; 20000- 40000t\r\n575=Carry on\r\n",
        ));
        assert_eq!(t.get(4838).as_deref(), Some("Fine work!"));
        assert_eq!(t.text(576), "#576");
        assert!(t.has(575) && !t.has(4830));
    }
}
