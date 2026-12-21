use opensh_save::{SaveError, Value, load_into};

use super::*;

/// The world's patrol state in a patrol save (`crate::saves`, `campaign.world`), with the
/// stragglers in play, the damage the units out of play keep, and the AI boats' torpedoes
/// running, the shots waiting for their tube's door, the ships they struck and each boat's
/// last shot (so a hit or a sinking after the load is still that boat's; a save without
/// them loads with none). The air
/// patrols, reports, orders (with the packs' reserve list as saved), resupply and attacks
/// load into the rebuilt world's in place (their rules, the sea and the cached contacts stay
/// the rebuilt ones). Keys of older saves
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
    ai_torpedoes: Vec<AiTorpedo>,
    struck: Vec<(UnitId, UnitId)>,
    /// Each AI boat's last shot (simulation seconds), by unit number.
    last_shots: Vec<(UnitId, f64)>,
    /// AI shots waiting for their tube's door: (boat, tube).
    waiting_shots: Vec<(UnitId, u8)>,
    /// The extra `convoy_reroute`'s attacks and reroutes (only when it holds any).
    #[serde(skip_serializing_if = "RerouteWatch::is_idle")]
    reroute: RerouteWatch,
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
            ai_torpedoes: self.ai_torpedoes.clone(),
            struck: self.struck.clone(),
            last_shots: {
                let mut shots: Vec<(UnitId, f64)> =
                    self.last_shot.iter().map(|(&b, &t)| (b, t)).collect();
                shots.sort_by_key(|&(b, _)| b);
                shots
            },
            waiting_shots: self.waiting_shots.clone(),
            reroute: self.reroute.clone(),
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
        // The reserve list as saved (a save without it: the rebuilt one, less the boats its
        // packs took).
        self.orders
            .load_saved(&s.orders)
            .map_err(|e| at(e.at_key("orders")))?;
        load_into(&mut self.resupply, &s.resupply).map_err(|e| at(e.at_key("resupply")))?;
        load_into(&mut self.attacks, &s.attacks).map_err(|e| at(e.at_key("attacks")))?;
        self.port = s.port;
        self.pack_spawned = s.pack_spawned;
        self.log = s.log;
        self.stats = s.stats;
        self.next_report = s.next_report;
        self.stragglers = s.stragglers;
        self.carried = s.carried;
        // Checked against the restored simulation at the next tick
        // (`Self::track_torpedoes`).
        self.ai_torpedoes = s.ai_torpedoes;
        self.struck = s.struck;
        self.last_shot = s.last_shots.into_iter().collect();
        self.waiting_shots = s.waiting_shots;
        self.reroute = s.reroute;
        self.check_loaded = true;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use opensh_sim::physics::{ShipParams, SubmarineParams};
    use opensh_sim::state::{Body, UnitClass};

    /// An empty data set's world.
    fn world() -> WorldRun {
        let vfs = opensh_vfs::Vfs::new(Vec::<std::path::PathBuf>::new()).unwrap();
        let campaign =
            Campaign::from_layers(Vec::new(), opensh_campaign::roster::Roster::default());
        WorldRun::new(&vfs, &campaign, 1, "en", Default::default())
    }

    /// The world's state saved to text and read back into a fresh world.
    fn reloaded(world: &WorldRun) -> WorldRun {
        let text = opensh_save::to_value(&world.saved()).to_string();
        let value: Value = text.parse().unwrap();
        let mut back = self::world();
        back.load_saved(&value).unwrap();
        back
    }

    /// The player's boat, an AI boat, a merchant and the AI boat's torpedo running beside
    /// her.
    fn state() -> (SimState, [UnitId; 3]) {
        let mut state = SimState::new(1);
        let mut class = |name: &str, params| {
            state.add_class(UnitClass {
                name: name.into(),
                model: String::new(),
                params,
            })
        };
        let boat = class("boat", ClassParams::Submarine(SubmarineParams::default()));
        let cargo = class(
            "cargo",
            ClassParams::Ship(ShipParams {
                unit_type: 102,
                ..ShipParams::default()
            }),
        );
        let eel = class("eel", ClassParams::Torpedo(Default::default()));
        let at = |x: f64| Body {
            position: DVec3::new(x, 0.0, 0.0),
            ..Body::default()
        };
        state.spawn("U", UnitKind::Submarine, Side::Axis, boat, true, at(0.0));
        let ai = state.spawn(
            "U-Ahead",
            UnitKind::Submarine,
            Side::Axis,
            boat,
            false,
            at(900.0),
        );
        let ship = state.spawn(
            "Merchant",
            UnitKind::Ship,
            Side::Allies,
            cargo,
            false,
            at(2000.0),
        );
        let torpedo = state.spawn("T", UnitKind::Torpedo, Side::Axis, eel, false, at(1950.0));
        (state, [ai, ship, torpedo])
    }

    #[test]
    fn ai_torpedoes_struck_ships_and_last_shots_round_trip() {
        let mut a = world();
        a.ai_torpedoes = vec![
            AiTorpedo {
                torpedo: UnitId(7),
                boat: UnitId(3),
                last: DVec3::new(1.5, -3.0, 250.25),
            },
            AiTorpedo {
                torpedo: UnitId(9),
                boat: UnitId(4),
                last: DVec3::new(-10.0, -3.0, 0.5),
            },
        ];
        a.struck = vec![(UnitId(5), UnitId(3)), (UnitId(6), UnitId(4))];
        a.last_shot = [(UnitId(4), 610.0), (UnitId(3), 12.5)].into();
        a.waiting_shots = vec![(UnitId(8), 2)];
        let b = reloaded(&a);
        assert_eq!(b.ai_torpedoes, a.ai_torpedoes);
        assert_eq!(b.struck, a.struck);
        assert_eq!(b.last_shot, a.last_shot);
        assert_eq!(b.waiting_shots, a.waiting_shots);
        assert!(b.check_loaded, "checked against the restored simulation");
        // The saved form does not depend on the map's order: saved twice, the same text.
        let once = opensh_save::to_value(&b.saved()).to_string();
        assert_eq!(
            once,
            opensh_save::to_value(&reloaded(&b).saved()).to_string()
        );
    }

    /// The packs' reserve list comes back as saved: the world rebuilt at the load lists every
    /// parked boat again, the saved list (four taken by a pack) replaces it.
    #[test]
    fn the_reserve_list_loads_as_saved_not_as_rebuilt() {
        use opensh_campaign::world::orders::{PackBoat, ReserveBoat};
        let boat = |k: usize| ReserveBoat {
            name: format!("Wolf{k}"),
            class: "SSTypeVIIC".into(),
        };
        let mut a = world();
        a.orders.reserve = vec![boat(1), boat(2)];
        a.orders.orders.push(Default::default());
        a.orders.orders[0].pack.boats = (3..=6)
            .rev()
            .map(|k| PackBoat {
                name: format!("Wolf{k}"),
                ..PackBoat::default()
            })
            .collect();
        let text = opensh_save::to_value(&a.saved()).to_string();
        let value: Value = text.parse().unwrap();
        let mut b = world();
        b.orders.reserve = (1..=6).map(boat).collect();
        b.load_saved(&value).unwrap();
        assert_eq!(b.orders.reserve, a.orders.reserve);
        // A save written before the list was saved: the rebuilt list less the boats taken.
        let mut old = value;
        old["orders"].as_object_mut().unwrap().remove("reserve");
        let mut c = world();
        c.orders.reserve = (1..=6).map(boat).collect();
        c.load_saved(&old).unwrap();
        assert_eq!(c.orders.reserve, a.orders.reserve);
    }

    #[test]
    fn an_older_save_loads_with_no_ai_torpedoes() {
        let mut old = opensh_save::to_value(&world().saved());
        let map = old.as_object_mut().unwrap();
        for key in ["ai_torpedoes", "struck", "last_shots", "waiting_shots"] {
            assert!(map.remove(key).is_some(), "{key} is saved");
        }
        let mut w = world();
        w.struck.push((UnitId(1), UnitId(2)));
        w.load_saved(&old).unwrap();
        assert!(w.ai_torpedoes.is_empty() && w.struck.is_empty() && w.last_shot.is_empty());
        assert!(w.waiting_shots.is_empty());
    }

    /// Saved while the torpedo runs: after the load its hit is recorded and the ship's
    /// later sinking is the AI boat's kill.
    #[test]
    fn a_torpedo_running_at_the_save_still_credits_its_boat() {
        let (mut state, [ai, ship, torpedo]) = state();
        let mut a = world();
        a.ai_torpedoes.push(AiTorpedo {
            torpedo,
            boat: ai,
            last: state.bodies[torpedo.index()].position,
        });
        a.track_torpedoes(&state, &[]);
        let mut b = reloaded(&a);
        // The first tick after the load: still running.
        b.track_torpedoes(&state, &[]);
        assert_eq!(b.ai_torpedoes().collect::<Vec<_>>(), [(torpedo, ai)]);
        // It ends beside the merchant: struck by the AI boat.
        state.units[torpedo.index()].alive = false;
        state.units[torpedo.index()].removed = true;
        b.track_torpedoes(&state, &[]);
        assert_eq!(b.ai_torpedoes().count(), 0);
        assert_eq!(b.struck_by(ship), Some(ai));
        // Saved again and loaded, she sinks: the AI boat's kill.
        let mut c = reloaded(&b);
        c.track_torpedoes(&state, &[]);
        state.units[ship.index()].alive = false;
        let vfs = opensh_vfs::Vfs::new(Vec::<std::path::PathBuf>::new()).unwrap();
        let catalog = UnitCatalog::build(&vfs);
        let t = CampaignTime::from_codes(19410601, 1200).unwrap();
        c.ship_sunk(&state, &vfs, &catalog, 11, ship, t);
        let kills: Vec<(&str, &str, u64)> = c
            .attacks
            .kills
            .iter()
            .map(|k| (k.boat.as_str(), k.name.as_str(), k.group))
            .collect();
        assert_eq!(kills, [("U-Ahead", "Merchant", 11)]);
        assert!(c.attacks.is_gone(11, "Merchant"));
    }

    /// A saved torpedo or struck ship the restored simulation does not hold is dropped at
    /// the first tick; a torpedo that ended in that tick still strikes.
    #[test]
    fn what_the_restored_simulation_lacks_is_dropped() {
        let (mut state, [ai, ship, torpedo]) = state();
        let mut a = world();
        let last = state.bodies[torpedo.index()].position;
        a.ai_torpedoes = vec![
            AiTorpedo {
                torpedo,
                boat: ai,
                last,
            },
            // Not a torpedo.
            AiTorpedo {
                torpedo: ship,
                boat: ai,
                last,
            },
            // No such unit.
            AiTorpedo {
                torpedo: UnitId(40),
                boat: ai,
                last,
            },
            // Missing its keys in the save.
            AiTorpedo::default(),
        ];
        a.struck = vec![(UnitId(41), ai), (torpedo, ai), (ship, UnitId(42))];
        let mut b = reloaded(&a);
        assert_eq!(b.ai_torpedoes.len(), 4);
        // The real torpedo ended in the first tick after the load.
        state.units[torpedo.index()].alive = false;
        state.units[torpedo.index()].removed = true;
        b.track_torpedoes(&state, &[]);
        assert_eq!(b.ai_torpedoes().count(), 0);
        assert_eq!(b.struck, [(ship, ai)]);
        // A torpedo released for good in the restored simulation is gone too.
        let mut c = reloaded(&a);
        c.struck.clear();
        state.units[torpedo.index()].released = true;
        c.track_torpedoes(&state, &[]);
        assert_eq!(c.ai_torpedoes().count(), 0);
        assert!(c.struck.is_empty());
    }
}
