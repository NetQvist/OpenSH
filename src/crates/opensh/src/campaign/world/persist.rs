use opensh_save::{SaveError, Value, load_into};

use super::*;

/// The world's patrol state in a patrol save (`crate::saves`, `campaign.world`), with the
/// stragglers in play and the damage the units out of play keep. The air
/// patrols, reports, orders, resupply and attacks load into the rebuilt world's in place
/// (their rules, the sea and the cached contacts stay the rebuilt ones). Keys of older saves
/// no longer read (a pending repeat request, `error_reply`) are ignored.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct SavedWorld {
    air: Value,
    last_player_report: Option<CampaignTime>,
    report_reply: Option<CampaignTime>,
    reply_id: u32,
    reply_text: Option<String>,
    left_start: bool,
    aircraft: Vec<(UnitId, f64)>,
    reports: Value,
    orders: Value,
    resupply: Value,
    attacks: Value,
    port: Option<String>,
    pack_spawned: Vec<String>,
    log: Vec<(CampaignTime, String)>,
    stats: WorldStats,
    next_report: f64,
    stragglers: Vec<Straggler>,
    carried: world::CarriedDamage,
}

impl WorldRun {
    /// The world's patrol state to save.
    pub fn saved(&self) -> SavedWorld {
        use opensh_save::to_value;
        SavedWorld {
            air: to_value(&self.patrols),
            last_player_report: self.last_player_report,
            report_reply: self.report_reply,
            reply_id: self.reply_id,
            reply_text: self.reply_text.clone(),
            left_start: self.left_start,
            aircraft: self.aircraft.clone(),
            reports: to_value(&self.reports),
            orders: to_value(&self.orders),
            resupply: to_value(&self.resupply),
            attacks: to_value(&self.attacks),
            port: self.port.clone(),
            pack_spawned: self.pack_spawned.clone(),
            log: self.log.clone(),
            stats: self.stats,
            next_report: self.next_report,
            stragglers: self.stragglers.clone(),
            carried: self.carried.clone(),
        }
    }

    /// Reads what [`Self::saved`] gave (a JSON value) into the rebuilt world.
    pub fn load_saved(&mut self, saved: &Value) -> Result<(), SaveError> {
        let at = |e| SaveError::field("campaign.world", e);
        let s: SavedWorld = opensh_save::from_value(saved).map_err(at)?;
        load_into(&mut self.patrols, &s.air).map_err(|e| at(e.at_key("air")))?;
        self.last_player_report = s.last_player_report;
        self.report_reply = s.report_reply;
        self.reply_id = s.reply_id;
        self.reply_text = s.reply_text;
        self.left_start = s.left_start;
        self.aircraft = s.aircraft;
        load_into(&mut self.reports, &s.reports).map_err(|e| at(e.at_key("reports")))?;
        load_into(&mut self.orders, &s.orders).map_err(|e| at(e.at_key("orders")))?;
        // The reserve list is not saved: the rebuilt one, less the boats a pack took.
        self.orders.drop_placed_from_reserve();
        load_into(&mut self.resupply, &s.resupply).map_err(|e| at(e.at_key("resupply")))?;
        load_into(&mut self.attacks, &s.attacks).map_err(|e| at(e.at_key("attacks")))?;
        self.port = s.port;
        self.pack_spawned = s.pack_spawned;
        self.log = s.log;
        self.stats = s.stats;
        self.next_report = s.next_report;
        self.stragglers = s.stragglers;
        self.carried = s.carried;
        Ok(())
    }
}
