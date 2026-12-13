//! The living world of a campaign patrol (`documentation/campaign/living-world.md`, "The living world";
//! the owner's description: `notes/observed/career/campaign-world.md`). [`WorldRun`] rides on the
//! [`super::PatrolStreamer`] and runs at each streaming update:
//!
//! - **air patrols**: the air bases' sessions ([`AirCover`], [`AirPatrols`]) launch patrol
//!   aircraft at the boat ([`mission::spawn_group`]); aircraft beyond the leave radius are
//!   taken out;
//! - **land defences**: the land groups streamed in become the simulation's land sites
//!   ([`opensh_sim::land`]), taken out when the group leaves;
//! - **contact reports, orders and the pack** every [`REPORT_INTERVAL`]: headquarters' and
//!   friendly boats' reports, the intercept order and its pack ([`opensh_campaign::world`]);
//! - **resupply**: stopped alongside a U-tanker or in a friendly or supply port, the boat is
//!   offered the dock prompt and takes "Continue mission" (the refit; there is no prompt
//!   screen yet, so the choice is always to continue).
//!
//! Messages go to [`WorldRun::log`] (and a career patrol's radio log).

use opensh_campaign::world::{
    self, ContactReports, DockKind, ResupplyRules, ResupplyState, SupplyPoint, WorldOrders,
    WorldTexts, pack_key, supply_points,
};
use opensh_campaign::{
    AirCover, AirPatrols, Area, Campaign, CampaignTime, GroupCategory, SpawnGroup,
};
use opensh_core::coords::{GeoPos, WorldPos};
use opensh_sim::data::UnitCatalog;
use opensh_sim::land::LandCatalog;
use opensh_sim::mission;
use opensh_sim::state::{Side, UnitKind};
use opensh_sim::{SimState, UnitId};
use opensh_vfs::Vfs;

/// Game seconds between two report scans (ours; the report slots are hours to days long).
pub const REPORT_INTERVAL: f64 = 600.0;
/// The player's side code (Axis).
const PLAYER_SIDE: i64 = 2;
/// The player's country (the naval bases of the player's own country are home bases).
const PLAYER_ORIGIN: &str = "German";
/// Radius of the search for ports and supply ships around the boat (map metres).
const PORT_SCAN_M: f64 = 20_000.0;
/// Knots to m/s.
const KNOT: f64 = 1852.0 / 3600.0;

/// Counts of what the world did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct WorldStats {
    /// Patrol aircraft launched at the boat.
    pub aircraft: usize,
    /// Land sites added.
    pub land_sites: usize,
    /// Contact reports received.
    pub reports: usize,
    /// Intercept orders given.
    pub orders: usize,
    /// Supplies taken (tankers and ports).
    pub supplies: usize,
}

/// The world's part of a patrol.
pub struct WorldRun {
    cover: AirCover,
    texts: WorldTexts,
    land: LandCatalog,
    rules: ResupplyRules,
    /// Air sessions.
    pub patrols: AirPatrols,
    /// Aircraft of the air sessions in play, with their distance from the boat at the last
    /// update (map metres).
    pub aircraft: Vec<(UnitId, f64)>,
    /// Report clock.
    pub reports: ContactReports,
    /// Generated orders.
    pub orders: WorldOrders,
    /// Resupply state.
    pub resupply: ResupplyState,
    /// Messages (time, text), oldest first.
    pub log: Vec<(CampaignTime, String)>,
    /// Counts.
    pub stats: WorldStats,
    next_report: f64,
    seed: u64,
}

impl std::fmt::Debug for WorldRun {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WorldRun")
            .field("stats", &self.stats)
            .field("aircraft", &self.aircraft.len())
            .finish()
    }
}

impl WorldRun {
    /// The world of a patrol with `seed`, messages in `lang`.
    pub fn new(vfs: &Vfs, campaign: &Campaign, seed: u64, lang: &str) -> Self {
        let contacts = world::RadioContacts::load(vfs);
        let mut reports = ContactReports::new(seed);
        reports.contacts = contacts;
        let mut orders = WorldOrders::new(seed);
        orders.contacts = contacts;
        WorldRun {
            cover: AirCover::load(vfs, campaign),
            texts: WorldTexts::load(vfs, lang),
            land: LandCatalog::build(vfs),
            rules: ResupplyRules::default(),
            patrols: AirPatrols::new(seed),
            aircraft: Vec::new(),
            reports,
            orders,
            resupply: ResupplyState::new(seed),
            log: Vec::new(),
            stats: WorldStats::default(),
            next_report: 0.0,
            seed,
        }
    }

    fn say(&mut self, t: CampaignTime, text: String) {
        tracing::info!("campaign world: {text}");
        self.log.push((t, text));
    }

    /// The generated objectives (line, done).
    pub fn objectives(&self) -> Vec<(String, bool)> {
        self.orders.objectives()
    }

    /// A land group entered: its defences become land sites.
    pub fn land_entered(&mut self, state: &mut SimState, vfs: &Vfs, group: &SpawnGroup, date: u32) {
        if group.category != GroupCategory::Land {
            return;
        }
        let origin = state.mission_origin.unwrap_or(WorldPos::ORIGIN);
        let specs = world::site_specs(group, origin);
        if specs.is_empty() {
            return;
        }
        let added = opensh_sim::land::add_sites(state, vfs, &self.land, date, &specs);
        if !added.is_empty() {
            tracing::info!(
                "campaign land group {}: {} defence sites",
                group.name,
                added.len()
            );
        }
        self.stats.land_sites += added.len();
    }

    /// A group left: its land sites go.
    pub fn group_left(&mut self, state: &mut SimState, key: opensh_campaign::GroupKey) {
        opensh_sim::land::remove_group(state, pack_key(key));
    }

    /// One update at campaign time `t` with the boat at `centre`: air sessions, reports
    /// and orders given, docking. Then call [`Self::update_orders`].
    #[allow(clippy::too_many_arguments)]
    pub fn update(
        &mut self,
        state: &mut SimState,
        campaign: &Campaign,
        vfs: &Vfs,
        catalog: &UnitCatalog,
        t: CampaignTime,
        centre: GeoPos,
        radius_m: f64,
    ) {
        let now = state.tick.seconds();
        let boat = WorldPos::from_geo(centre);
        self.air(state, vfs, catalog, t, boat, radius_m);
        if now >= self.next_report {
            self.next_report = now + REPORT_INTERVAL;
            let scan = self.reports.update(campaign, t, centre, PLAYER_SIDE);
            for r in &scan.reports {
                self.stats.reports += 1;
                let line = r.text(&self.texts);
                self.say(t, line);
                for e in self.orders.on_report(r, centre, &scan.friends, &self.texts) {
                    self.order_event(t, e);
                }
            }
        }
        self.dock(state, campaign, t, centre);
    }

    /// The open order at `t` with the boat at `centre`: `group_at` gives the ordered
    /// group's position now (`None`: gone).
    pub fn update_orders(
        &mut self,
        t: CampaignTime,
        centre: GeoPos,
        group_at: impl Fn(u64) -> Option<WorldPos>,
    ) {
        let boat = WorldPos::from_geo(centre);
        let events = self.orders.update(t, boat, &group_at, &self.texts);
        for e in events {
            self.order_event(t, e);
        }
    }

    fn order_event(&mut self, t: CampaignTime, e: world::OrderEvent) {
        use world::OrderEvent;
        let text = match e {
            OrderEvent::Issued(s) => {
                self.stats.orders += 1;
                s
            }
            OrderEvent::Pack(s) => format!("BdU: {s}"),
            OrderEvent::Done(s) => format!("Objective complete: {s}"),
            OrderEvent::Failed(s) => format!("Objective failed: {s}"),
        };
        self.say(t, text);
    }

    /// Air sessions: launches at the boat; aircraft far away or gone are taken out.
    fn air(
        &mut self,
        state: &mut SimState,
        vfs: &Vfs,
        catalog: &UnitCatalog,
        t: CampaignTime,
        boat: WorldPos,
        radius_m: f64,
    ) {
        for launch in self.patrols.update(&self.cover, t, boat, PLAYER_SIDE) {
            let (ids, _) =
                mission::spawn_group(state, vfs, catalog, &launch.to_mis_group(), t.date_code());
            let planes: Vec<UnitId> = ids
                .into_iter()
                .filter(|id| state.units[id.index()].kind == UnitKind::Aircraft)
                .collect();
            if planes.is_empty() {
                continue;
            }
            tracing::info!(
                "campaign air patrol: {} from {} ({:.0} km)",
                launch.class,
                launch.base.name,
                launch.base.position.horizontal_distance(boat) / 1000.0
            );
            self.stats.aircraft += planes.len();
            self.aircraft
                .extend(planes.into_iter().map(|id| (id, f64::INFINITY)));
        }
        let origin = state.mission_origin.unwrap_or(WorldPos::ORIGIN);
        let leave = radius_m * opensh_campaign::LEAVE_FACTOR;
        // An aircraft flies in from its base far away: it goes only when it is beyond the
        // leave radius and flying away (home, or searching elsewhere).
        let mut far = Vec::new();
        self.aircraft.retain_mut(|(id, last)| {
            let u = &state.units[id.index()];
            if !u.alive || u.removed {
                return false;
            }
            let d = origin
                .offset(state.bodies[id.index()].position)
                .horizontal_distance(boat);
            let receding = d > *last;
            *last = d;
            if d > leave && receding {
                far.push(*id);
                return false;
            }
            true
        });
        mission::remove_units(state, &far);
    }

    /// Docking: the boat surfaced and stopped within reach of a supply point.
    fn dock(&mut self, state: &mut SimState, campaign: &Campaign, t: CampaignTime, centre: GeoPos) {
        let Some(player) = state.player() else {
            return;
        };
        let body = state.bodies[player.index()];
        if !opensh_sim::physics::SubmarineParams::surfaced(&body) {
            return;
        }
        let origin = state.mission_origin.unwrap_or(WorldPos::ORIGIN);
        let boat = origin.offset(body.position);
        let mut points: Vec<SupplyPoint> = supply_points(
            &campaign.spawns_in(t, &Area::around(centre, PORT_SCAN_M), self.seed),
            PLAYER_SIDE,
            PLAYER_ORIGIN,
        )
        .into_iter()
        .filter(|p| p.kind != DockKind::Tanker)
        .collect();
        // U-tankers are units of the simulation.
        for (i, u) in state.units.iter().enumerate() {
            if u.alive
                && !u.player
                && u.kind == UnitKind::Submarine
                && u.side == Side::Axis
                && world::is_tanker(&state.classes[u.class.0 as usize].name)
            {
                points.push(SupplyPoint {
                    name: u.name.clone(),
                    kind: DockKind::Tanker,
                    position: origin.offset(state.bodies[i].position),
                    origin: PLAYER_ORIGIN.into(),
                });
            }
        }
        let near = points
            .iter()
            .map(|p| (p, p.position.horizontal_distance(boat)))
            .filter(|(p, d)| *d <= p.kind.range_m())
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(p, _)| p.clone());
        let stopped = body.speed.abs() <= self.rules.max_speed_kn * KNOT;
        let beside = near.as_ref().filter(|_| stopped).map(|p| p.name.as_str());
        if !self.resupply.beside(beside, t) {
            return;
        }
        let Some(point) = near else {
            return;
        };
        self.resupply.docked_at = Some(point.name.clone());
        let prompt = world::resupply::dock_prompt(&self.texts, &point.name);
        self.say(t, prompt);
        let boat_class = state.class_of(player).name.clone();
        if point.kind == DockKind::Tanker {
            let wind = opensh_sim::weather::wind_speed(state).unwrap_or(0.0);
            let deck = opensh_sim::guns::storm_limit(state, player).map(|l| l.max_wind);
            if let Err(why) = self
                .resupply
                .tanker_check(&self.rules, t, wind, deck, &boat_class)
            {
                let text = why.text(&self.texts);
                self.say(t, text);
                return;
            }
            let docking = self.texts.or(world::text_ids::DOCKING, "We're docking!");
            self.say(t, docking);
            let got = self.resupply.take_tanker(&self.rules, t);
            let loaded = state.weapons.restock(player, got.torpedoes as usize) as u32;
            state.damage.repair_hull(player, got.repair);
            let fuel = state.supplies.fuel(player).max(got.fuel);
            state.supplies.set_fuel(player, fuel);
            let text = got.text(&self.texts, loaded);
            self.say(t, text);
        } else {
            let docking = self.texts.or(world::text_ids::DOCKING, "We're docking!");
            self.say(t, docking);
            self.resupply.take_port();
            opensh_sim::supplies::replenish(state, player);
            let loaded = state.weapons.restock(player, usize::MAX);
            state.damage.repair_hull(player, 1.0);
            self.say(
                t,
                format!(
                    "Refit at {}: {loaded} torpedoes loaded, fuel and air full, repairs done.",
                    point.name
                ),
            );
        }
        self.stats.supplies += 1;
    }

    /// Writes the world's patrol state under `key`.
    pub fn save(&self, s: &mut opensh_save::DocSection, key: &str) {
        use opensh_save::Persist;
        use opensh_save::persist::join;
        self.patrols.save(s, &join(key, "air"));
        let ids: Vec<(u32, f64)> = self.aircraft.iter().map(|(id, d)| (id.0, *d)).collect();
        ids.save(s, &join(key, "aircraft"));
        self.reports.save(s, &join(key, "reports"));
        self.orders.save(s, &join(key, "orders"));
        self.resupply.save(s, &join(key, "resupply"));
        self.log.save(s, &join(key, "log"));
        let st = self.stats;
        [
            st.aircraft,
            st.land_sites,
            st.reports,
            st.orders,
            st.supplies,
        ]
        .save(s, &join(key, "stats"));
        self.next_report.save(s, &join(key, "next_report"));
    }

    /// Reads what [`Self::save`] wrote.
    pub fn load(
        &mut self,
        s: &opensh_save::DocSection,
        key: &str,
    ) -> Result<(), opensh_save::SaveError> {
        use opensh_save::Persist;
        use opensh_save::persist::join;
        self.patrols.load(s, &join(key, "air"))?;
        let mut ids: Vec<(u32, f64)> = Vec::new();
        ids.load(s, &join(key, "aircraft"))?;
        self.aircraft = ids.into_iter().map(|(id, d)| (UnitId(id), d)).collect();
        self.reports.load(s, &join(key, "reports"))?;
        self.orders.load(s, &join(key, "orders"))?;
        self.resupply.load(s, &join(key, "resupply"))?;
        self.log.load(s, &join(key, "log"))?;
        let mut c = [0usize; 5];
        c.load(s, &join(key, "stats"))?;
        self.stats = WorldStats {
            aircraft: c[0],
            land_sites: c[1],
            reports: c[2],
            orders: c[3],
            supplies: c[4],
        };
        self.next_report.load(s, &join(key, "next_report"))
    }
}
