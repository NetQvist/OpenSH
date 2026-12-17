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
//! Air patrols are [`crate::air`]. The observer's description of the original (2026-12-13):
//! `notes/observed/career/campaign-world.md`. Every state here has a `Persist` impl (`save`), so a
//! patrol save carries it (`saves.md`, "[game campaign]").

pub mod attacks;
pub mod land;
pub mod orders;
pub mod pack_gate;
pub mod reports;
pub mod resupply;
mod save;

use opensh_formats::lines::LineTable;
use opensh_formats::menu::StringTable;
use opensh_vfs::Vfs;

use crate::layers::Layer;
use crate::spawn::GroupKey;

pub use attacks::{
    AttackRules, Attackers, BoatAttack, BoatAttacks, BoatTally, PackAttacker, SunkShip,
};
pub use land::site_specs;
pub(crate) use orders::line as roll_line;
pub use orders::{
    AtBoat, InterceptOrder, OpenSea, OrderEvent, Pack, PackRules, RadioLine, WorldOrders,
};
pub use pack_gate::PackConditions;
pub use reports::{
    ContactKind, ContactReport, ContactReports, ContactSize, ContactSizes, FriendlyBoat,
    RadioContacts, ReportScan, Reporter, nearest_contact_line, nearest_radio_contact,
};
pub use resupply::{
    DockKind, DockRefusal, OperationStep, ResupplyRules, ResupplyState, SupplyPoint, TankerSupply,
    is_tanker, supply_points,
};

/// The living world's per-set switches the data cannot express (the profile's
/// `[CAMPAIGN WORLD]`, `[REPORTS] ContactReportInterval` and `[RESUPPLY] PackTanker`; read by
/// the game, `opensh::profile::world_rules`). The defaults are stock's (the observer,
/// 2026-12-14: no intercept orders, no wolfpack messages, no reports of other boats'
/// sinkings, aircraft not grounded by fog, no pack U-tanker rules).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct WorldRules {
    /// Headquarters orders the boat to intercept a reported convoy or task force
    /// ([`WorldOrders::intercept`]).
    pub intercept_orders: bool,
    /// A pack gathers on an order's contact with headquarters' pack lines
    /// ([`WorldOrders::packs`]; the packs' lines 4863–4892).
    pub wolfpacks: bool,
    /// The other boats' sinkings are radioed (ours: the data has no line for them).
    pub boat_kill_reports: bool,
    /// Least minutes between two of the player's contact reports (the packs' wolfpack
    /// rule); `None`: no limit.
    pub contact_report_interval_min: Option<f64>,
    /// From this mission fog level at the boat the air bases send no aircraft
    /// (`crate::air::AirPatrols::grounding_fog_level`; GWX's manual); `None`: never.
    pub grounding_fog_level: Option<i64>,
    /// The packs' U-tanker rules ([`ResupplyRules::pack_tanker`]).
    pub pack_tanker: bool,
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
    /// The player's contact report as sent: what, size, grid, course, speed (all sets): the player's
    /// own report (the observer, 2026-12-14).
    pub const REPORTED: u32 = 4195;
    /// Stock: headquarters' acknowledgement of the player's
    /// report (the observer, 2026-12-14); the packs reword it (logged and plotted, attack
    /// if possible).
    pub const REPORT_ACKNOWLEDGED: u32 = 4196;
    /// A contact with its position (all sets).
    pub const POSITION: u32 = 4201;
    /// A convoy sighted with estimated speed and course (`|` line breaks).
    pub const CONVOY_SIGHTED: u32 = 4202;
    /// A task force sighted (as 4202).
    pub const TASK_FORCE_SIGHTED: u32 = 4203;
    /// A single contact's name (all sets).
    pub const SHIP: u32 = 4255;
    /// Size word: small convoy.
    pub const SMALL_CONVOY: u32 = 4256;
    /// Size word: convoy.
    pub const CONVOY: u32 = 4257;
    /// Size word: large convoy.
    pub const LARGE_CONVOY: u32 = 4258;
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
    /// OpenSH's own: a ship count in a report.
    pub const OWN_SHIPS: u32 = 90201;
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
