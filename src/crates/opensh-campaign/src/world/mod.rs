//! The living campaign world around a patrol (`documentation/campaign/README.md`, "The living
//! world"): what the game adds to the streamed traffic as campaign time passes.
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
//! Air patrols are [`crate::air`]. The owner's description of the original (2026-12-13):
//! `notes/observed/career/campaign-world.md`. Every state here has a `Persist` impl (`save`), so a
//! patrol save carries it (`saves.md`, "[game campaign]").

pub mod attacks;
pub mod land;
pub mod orders;
pub mod reports;
pub mod resupply;
mod save;

use opensh_formats::menu::StringTable;
use opensh_vfs::Vfs;

use crate::layers::Layer;
use crate::spawn::GroupKey;

pub use attacks::{AttackRules, BoatAttack, BoatAttacks, BoatTally, PackAttacker, SunkShip};
pub use land::site_specs;
pub(crate) use orders::line as roll_line;
pub use orders::{InterceptOrder, OrderEvent, Pack, WorldOrders};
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
/// the game, `opensh::profile::world_rules`). The defaults are stock's (the owner,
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
    /// "Dock at: %s" (stock and packs).
    pub const DOCK_AT: u32 = 151;
    /// "Continue mission".
    pub const CONTINUE: u32 = 575;
    /// "Return to base".
    pub const RETURN: u32 = 576;
    /// "Radio Report Received! %s %s, %s, Course %s, Speed %d KTS!" (all sets; GWX "Radio
    /// contact report received! ..."): a report heard.
    pub const REPORT_RECEIVED: u32 = 816;
    /// "Contact Reported. %s %s , %s , Course %s, Speed %d KTS!" (all sets): the player's
    /// own report (the owner, 2026-12-14).
    pub const REPORTED: u32 = 4195;
    /// Stock: "Contact report received. Good work!", headquarters' answer to the player's
    /// report (the owner, 2026-12-14); the packs reword it ("Contact report logged and
    /// plotted. ... Attack if possible.").
    pub const REPORT_ACKNOWLEDGED: u32 = 4196;
    /// "%s. Position %s" (all sets).
    pub const POSITION: u32 = 4201;
    /// "Convoy sighted.|Estimated speed %d knots.|Estimated course %d degrees."
    pub const CONVOY_SIGHTED: u32 = 4202;
    /// "Task Force sighted.|..."
    pub const TASK_FORCE_SIGHTED: u32 = 4203;
    /// "Ship" (a single contact's name; all sets).
    pub const SHIP: u32 = 4255;
    /// "Small Convoy".
    pub const SMALL_CONVOY: u32 = 4256;
    /// "Convoy".
    pub const CONVOY: u32 = 4257;
    /// "Large Convoy".
    pub const LARGE_CONVOY: u32 = 4258;
    /// "Task Force".
    pub const TASK_FORCE: u32 = 4261;
    /// "We should move beside to supply boat!" (the crew, near a supply point but not
    /// alongside; all sets).
    pub const MOVE_BESIDE: u32 = 4607;
    /// "Transferring supplies!".
    pub const TRANSFERRING: u32 = 4608;
    /// "Re-supply operation on going!".
    pub const SUPPLY_ONGOING: u32 = 4609;
    /// "Re-supply operation interrupted!".
    pub const SUPPLY_INTERRUPTED: u32 = 4610;
    /// "Re-supply operation completed!".
    pub const SUPPLY_COMPLETED: u32 = 4611;
    /// "We're docking!" (the crew; GWX "We're docking!", stock "We're docking, sir!").
    pub const DOCKING: u32 = 4615;
    /// Packs: "Repairs and refuelling at U-Tanker finished. %1.0f Torpedoes loaded."
    pub const TANKER_DONE: u32 = 4830;
    /// Packs: "Weather too bad. Docking not possible."
    pub const TANKER_WEATHER: u32 = 4831;
    /// Packs: "Repeated docking not possible."
    pub const TANKER_REPEATED: u32 = 4832;
    /// Packs: "Docking not possible for Uboat types II and XXI."
    pub const TANKER_TYPE: u32 = 4833;
    /// Packs: headquarters' orders to attack alone (4863..=4866).
    pub const ATTACK_ALONE: std::ops::RangeInclusive<u32> = 4863..=4866;
    /// Packs: headquarters' answers to a first contact report, other boats coming
    /// (4867..=4870).
    pub const FIRST_REPORT: std::ops::RangeInclusive<u32> = 4867..=4870;
    /// Packs: the pack has assembled (4881..=4884).
    pub const PACK_ASSEMBLED: std::ops::RangeInclusive<u32> = 4881..=4884;
    /// Packs: the pack cannot come (4885..=4888).
    pub const PACK_FAILED: std::ops::RangeInclusive<u32> = 4885..=4888;
    /// Stock: "Nearest radio contact at bearing %03.0f, range %.1f Km!" (the packs use the
    /// id for "Prepare to abandon ...").
    pub const NEAREST_CONTACT: u32 = 4809;
    /// Stock: "No radio messages received!".
    pub const NO_RADIO_CONTACT: u32 = 4810;
    /// "Report sent!" (all sets).
    pub const REPORT_SENT: u32 = 4811;
    /// "Could not send report!" (all sets).
    pub const REPORT_FAILED: u32 = 4812;
}

/// The data's strings for the world's messages, with our English fallbacks where a set
/// lacks one (stock has no U-tanker or pack lines).
#[derive(Debug, Clone, Default)]
pub struct WorldTexts {
    table: StringTable,
}

impl WorldTexts {
    /// Reads `data/Menu/<lang>_menu.txt` (English if that language is missing; empty if
    /// neither is there).
    pub fn load(vfs: &Vfs, lang: &str) -> Self {
        let table = [lang, "en"]
            .iter()
            .find_map(|l| vfs.read(&format!("data/Menu/{l}_menu.txt")).ok())
            .map(|b| StringTable::parse(&b))
            .unwrap_or_default();
        WorldTexts { table }
    }

    /// A table of strings (tests).
    pub fn from_table(table: StringTable) -> Self {
        WorldTexts { table }
    }

    /// The data's text of `id`, trimmed, if present.
    pub fn get(&self, id: u32) -> Option<String> {
        self.table
            .get(id)
            .map(|s| s.split(';').next().unwrap_or(s).trim().to_string())
            .filter(|s| !s.is_empty())
    }

    /// The data's text of `id`, else `fallback`.
    pub fn or(&self, id: u32, fallback: &str) -> String {
        self.get(id).unwrap_or_else(|| fallback.to_string())
    }

    /// True if the set has the string.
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
                "Contact Reported. %s %s , %s , Course %s, Speed %d KTS!",
                &[
                    "Convoy".into(),
                    "12 ships".into(),
                    "AN 1234".into(),
                    "275".into(),
                    "9".into()
                ]
            ),
            "Contact Reported. Convoy 12 ships , AN 1234 , Course 275, Speed 9 KTS!"
        );
        assert_eq!(
            fill("%1.0f Torpedoes, 30%% fuel", &["3".into()]),
            "3 Torpedoes, 30% fuel"
        );
        assert_eq!(fill("Dock at: %s", &[]), "Dock at: ");
        let t = WorldTexts::from_table(StringTable::parse(
            b"[STRINGS]\r\n4838=Very good results!\t\t ; 20000- 40000t\r\n575=Continue mission\r\n",
        ));
        assert_eq!(t.get(4838).as_deref(), Some("Very good results!"));
        assert_eq!(t.or(576, "Return to base"), "Return to base");
        assert!(t.has(575) && !t.has(4830));
    }
}
