//! A launch decided by a session: where it goes and the group it becomes.

use super::*;

/// A patrol aircraft sent by an air session.
#[derive(Debug, Clone, PartialEq)]
pub struct AirLaunch {
    /// Identity (session number and base index); with [`Self::target`] unique for the
    /// campaign.
    pub key: (i64, u32),
    /// The target's key ([`AirTarget::key`]; [`PLAYER_TARGET`] for the player's boat).
    pub target: u32,
    /// When it appears: the session's time ([`AirSessionOptions::takeoff_delay`] later).
    pub at: CampaignTime,
    /// The base.
    pub base: AirBase,
    /// Side of the base at launch.
    pub side: i64,
    /// Aircraft class and type code.
    pub class: String,
    /// Cfg `UnitType`.
    pub unit_type: i32,
    /// Where it searches: a point in the detection area around the target.
    pub search_at: WorldPos,
    /// Where the target stood at the session (the boat at the enemy's radio fix with
    /// [`AirSessionOptions::direction_finding`]): the raid appears [`ARRIVAL_DISTANCE_M`]
    /// from it. `None` (launches saved without it): from [`Self::search_at`].
    pub target_at: Option<WorldPos>,
    /// Chance the session rolled against.
    pub chance: f64,
    /// The carrier it flies from (the simulation's unit number), if a carrier's: it lands
    /// on her again (`opensh_sim::air::AirState::set_carrier`).
    pub carrier: Option<u32>,
    /// The loadout it carries (the mission's `Loadout`): by the target's kind
    /// ([`AirCover::loadout_for`]); `None`, the class's own default.
    pub loadout: Option<String>,
    /// Aircraft in the flight (at least 1): the raid's size ([`large_target::raid_size`]).
    pub count: u32,
    /// The class's cruise speed (m/s; 0 = unknown): the raid flies in at
    /// [`ARRIVAL_SPEED_SHARE`] of it.
    pub cruise_ms: f64,
}

impl AirLaunch {
    /// The launch as a mission group for `opensh_sim::mission::spawn_group`: the aircraft
    /// at its appearing point, [`ARRIVAL_HEIGHT_M`], heading for the search point (its one
    /// waypoint; it searches there and flies home when its fuel runs low), and the base
    /// itself (`Type` 406: not spawned, registered as the aircraft's home, `air.bases`),
    /// placed at the appearing point. A carrier's aircraft comes without the base: its home
    /// is the carrier, set after the spawn.
    pub fn to_mis_group(&self) -> MisGroup {
        // The aircraft appear 41 km from the target on the line towards their base, fly in
        // at 80 % of their cruise speed at 100 m, attack, and fly back out to that point at
        // 1,500 m: no take-off, no landing (*reference*). The point is the aircraft's home
        // (a carrier's: the carrier), so the sim's own return ends there.
        let target = self.target_at.unwrap_or(self.search_at);
        let to_base = self.base.position.horizontal_distance(target);
        let out = ARRIVAL_DISTANCE_M.min(to_base);
        let [tlong, tlat, _] = target.to_mission();
        let [base_long, base_lat, _] = self.base.position.to_mission();
        let (blong, blat) = if to_base > 1.0 {
            let k = out / to_base;
            (
                tlong + (base_long - tlong) * k,
                tlat + (base_lat - tlat) * k,
            )
        } else {
            (base_long, base_lat)
        };
        let [slong, slat, _] = self.search_at.to_mission();
        let start = WorldPos::from_mission(blong, blat, 0.0);
        let heading = start.bearing_to(self.search_at).to_degrees();
        let speed_kn = if self.cruise_ms > 0.0 {
            self.cruise_ms * ARRIVAL_SPEED_SHARE / opensh_core::units::KNOT
        } else {
            0.0
        };
        let id = if self.target == PLAYER_TARGET {
            format!("{}.{}", self.key.0, self.key.1)
        } else {
            format!("{}.{}.{}", self.key.0, self.key.1, self.target)
        };
        let name = format!("{} patrol {id}", self.base.name);
        let aircraft = MisUnit {
            section: format!("Campaign air {id}"),
            name: name.clone(),
            class: self.class.clone(),
            type_code: i64::from(self.unit_type).clamp(300, 305),
            origin: self.base.origin.clone(),
            side: self.side,
            long: blong,
            lat: blat,
            height: ARRIVAL_HEIGHT_M,
            heading_deg: heading.rem_euclid(360.0),
            crew_rating: self.base.rating,
            loadout: self.loadout.clone(),
            speed_kn,
            waypoints: vec![MisWaypoint {
                speed_kn,
                long: slong,
                lat: slat,
                height: ARRIVAL_HEIGHT_M,
                ..MisWaypoint::default()
            }],
            ..MisUnit::default()
        };
        let aircraft_name = aircraft.name.clone();
        let base = MisUnit {
            section: format!("Campaign air base {}", self.base.name),
            name: self.base.name.clone(),
            class: self.base.class.clone(),
            type_code: AIR_BASE_TYPE,
            origin: self.base.origin.clone(),
            side: self.side,
            long: blong,
            lat: blat,
            crew_rating: self.base.rating,
            ..MisUnit::default()
        };
        let mut units = vec![aircraft];
        units.extend(large_target::wingmen(self, &units[0]));
        if self.carrier.is_none() {
            units.push(base);
        }
        MisGroup {
            name,
            command_unit_name: aircraft_name,
            units,
            start_radius_km: 0.0,
            category: opensh_sim::mission::mis::AIR_CATEGORY,
        }
    }
}

/// A launch waiting for its take-off as saved: what [`AirLaunch::to_mis_group`] and the
/// game use. The base keeps its name, class, origin, side, place and rating; its window
/// and squadron lists, which the launch no longer needs, load empty.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct SavedLaunch {
    key: (i64, u32),
    target: u32,
    at: CampaignTime,
    base_name: String,
    base_class: String,
    base_origin: String,
    base_side: i64,
    base_position: WorldPos,
    base_rating: i64,
    side: i64,
    class: String,
    unit_type: i32,
    search_at: WorldPos,
    target_at: Option<WorldPos>,
    chance: f64,
    carrier: Option<u32>,
    loadout: Option<String>,
    count: u32,
    cruise_ms: f64,
}

impl Default for SavedLaunch {
    fn default() -> Self {
        opensh_save::Mirror::to_saved(&AirLaunch::default())
    }
}

impl opensh_save::Mirror for AirLaunch {
    type Saved = SavedLaunch;

    fn to_saved(&self) -> SavedLaunch {
        SavedLaunch {
            key: self.key,
            target: self.target,
            at: self.at,
            base_name: self.base.name.clone(),
            base_class: self.base.class.clone(),
            base_origin: self.base.origin.clone(),
            base_side: self.base.file_side,
            base_position: self.base.position,
            base_rating: self.base.rating,
            side: self.side,
            class: self.class.clone(),
            unit_type: self.unit_type,
            search_at: self.search_at,
            target_at: self.target_at,
            chance: self.chance,
            carrier: self.carrier,
            loadout: self.loadout.clone(),
            count: self.count,
            cruise_ms: self.cruise_ms,
        }
    }

    fn load_saved(&mut self, s: SavedLaunch) -> Result<(), String> {
        self.key = s.key;
        self.target = s.target;
        self.at = s.at;
        self.base.name = s.base_name;
        self.base.class = s.base_class;
        self.base.origin = s.base_origin;
        self.base.file_side = s.base_side;
        self.base.position = s.base_position;
        self.base.rating = s.base_rating;
        self.side = s.side;
        self.class = s.class;
        self.unit_type = s.unit_type;
        self.search_at = s.search_at;
        self.target_at = s.target_at;
        self.chance = s.chance;
        self.carrier = s.carrier;
        self.loadout = s.loadout;
        self.count = s.count;
        self.cruise_ms = s.cruise_ms;
        Ok(())
    }

    fn blank() -> AirLaunch {
        AirLaunch::default()
    }
}

opensh_save::mirror_serde!(AirLaunch);

impl Default for AirLaunch {
    fn default() -> Self {
        Self {
            key: (0, 0),
            target: PLAYER_TARGET,
            at: CampaignTime(0),
            base: AirBase {
                name: String::new(),
                class: String::new(),
                origin: String::new(),
                file_side: 0,
                position: WorldPos(glam::DVec3::ZERO),
                rating: 0,
                window: Window {
                    entry: CampaignTime(0),
                    exit: CampaignTime(0),
                },
                groups: Vec::new(),
            },
            side: 0,
            class: String::new(),
            unit_type: 0,
            search_at: WorldPos(glam::DVec3::ZERO),
            target_at: None,
            chance: 0.0,
            carrier: None,
            loadout: None,
            count: 1,
            cruise_ms: 0.0,
        }
    }
}
