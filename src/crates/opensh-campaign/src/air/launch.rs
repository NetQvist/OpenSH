//! A launch decided by a session: where it goes and the group it becomes.

use super::*;

/// What a session sends aircraft at: a place and how many ships are there.
#[derive(Debug, Clone, Copy)]
pub(super) struct Target {
    pub(super) at: WorldPos,
    pub(super) ships: usize,
}

/// A patrol aircraft sent by an air session.
#[derive(Debug, Clone, PartialEq)]
pub struct AirLaunch {
    /// Identity (session number and base index), unique for the campaign.
    pub key: (i64, u32),
    /// When it took off.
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
    /// Chance the session rolled against.
    pub chance: f64,
    /// The carrier it flies from (the simulation's unit number), if a carrier's: it lands
    /// on her again (`opensh_sim::air::AirState::set_carrier`).
    pub carrier: Option<u32>,
    /// The loadout it carries (the mission's `Loadout`): the anti-ship one for friendly
    /// aircraft sent at reported ships; `None`, the class's anti-submarine loadout.
    pub loadout: Option<String>,
    /// Aircraft in the flight (at least 1): the raid's size ([`large_target::raid_size`]).
    pub count: u32,
    /// The class's cruise speed (m/s; 0 = unknown): the raid flies in at
    /// [`ARRIVAL_SPEED_SHARE`] of it.
    pub cruise_ms: f64,
}

impl AirLaunch {
    /// The launch as a mission group for `opensh_sim::mission::spawn_group`: the aircraft
    /// at its base, [`PATROL_HEIGHT`], heading for the search point (its one waypoint; it
    /// searches there and flies home when its fuel runs low), and the base itself
    /// (`Type` 406: not spawned, registered as the aircraft's home, `air.bases`). A
    /// carrier's aircraft comes without the base: its home is the carrier, set after the
    /// spawn.
    pub fn to_mis_group(&self) -> MisGroup {
        // The aircraft appear about 41 km out from the target on the line towards their base,
        // fly in at about 80 % speed, attack, and fly back out to that point: no take-off,
        // no landing (twoteam/behaviour_spec_two_team.md 4.7 (A)). The point is the aircraft's
        // home (a carrier's: the carrier), so the sim's own return ends there.
        let to_base = self.base.position.horizontal_distance(self.search_at);
        let out = ARRIVAL_DISTANCE_M.min(to_base);
        let [tlong, tlat, _] = self.search_at.to_mission();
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
        let name = format!("{} patrol {}.{}", self.base.name, self.key.0, self.key.1);
        let aircraft = MisUnit {
            section: format!("Campaign air {}.{}", self.key.0, self.key.1),
            name: name.clone(),
            class: self.class.clone(),
            type_code: i64::from(self.unit_type).clamp(300, 305),
            origin: self.base.origin.clone(),
            side: self.side,
            long: blong,
            lat: blat,
            height: PATROL_HEIGHT,
            heading_deg: heading.rem_euclid(360.0),
            crew_rating: self.base.rating,
            loadout: self.loadout.clone(),
            speed_kn,
            waypoints: vec![MisWaypoint {
                speed_kn,
                long: slong,
                lat: slat,
                height: PATROL_HEIGHT,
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
impl opensh_save::Persist for AirLaunch {
    fn save(&self, s: &mut opensh_save::DocSection, key: &str) {
        use opensh_save::persist::join;
        self.key.save(s, &join(key, "key"));
        self.at.0.save(s, &join(key, "at"));
        self.base.name.save(s, &join(key, "base_name"));
        self.base.class.save(s, &join(key, "base_class"));
        self.base.origin.save(s, &join(key, "base_origin"));
        self.base.file_side.save(s, &join(key, "base_side"));
        self.base.position.0.save(s, &join(key, "base_position"));
        self.base.rating.save(s, &join(key, "base_rating"));
        self.side.save(s, &join(key, "side"));
        self.class.save(s, &join(key, "class"));
        self.unit_type.save(s, &join(key, "unit_type"));
        self.search_at.0.save(s, &join(key, "search_at"));
        self.chance.save(s, &join(key, "chance"));
        self.carrier.save(s, &join(key, "carrier"));
        self.loadout.save(s, &join(key, "loadout"));
        self.count.save(s, &join(key, "count"));
        self.cruise_ms.save(s, &join(key, "cruise_ms"));
    }

    fn load(
        &mut self,
        s: &opensh_save::DocSection,
        key: &str,
    ) -> Result<(), opensh_save::SaveError> {
        use opensh_save::persist::join;
        self.key.load(s, &join(key, "key"))?;
        self.at.0.load(s, &join(key, "at"))?;
        self.base.name.load(s, &join(key, "base_name"))?;
        self.base.class.load(s, &join(key, "base_class"))?;
        self.base.origin.load(s, &join(key, "base_origin"))?;
        self.base.file_side.load(s, &join(key, "base_side"))?;
        self.base.position.0.load(s, &join(key, "base_position"))?;
        self.base.rating.load(s, &join(key, "base_rating"))?;
        self.side.load(s, &join(key, "side"))?;
        self.class.load(s, &join(key, "class"))?;
        self.unit_type.load(s, &join(key, "unit_type"))?;
        self.search_at.0.load(s, &join(key, "search_at"))?;
        self.chance.load(s, &join(key, "chance"))?;
        self.carrier.load(s, &join(key, "carrier"))?;
        self.loadout.load(s, &join(key, "loadout"))?;
        // Saves from before the flights: one aircraft.
        self.count = 1;
        if s.get(&join(key, "count")).is_some() {
            self.count.load(s, &join(key, "count"))?;
        }
        self.cruise_ms = 0.0;
        if s.get(&join(key, "cruise_ms")).is_some() {
            self.cruise_ms.load(s, &join(key, "cruise_ms"))?;
        }
        Ok(())
    }
}

impl Default for AirLaunch {
    fn default() -> Self {
        Self {
            key: (0, 0),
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
            chance: 0.0,
            carrier: None,
            loadout: None,
            count: 1,
            cruise_ms: 0.0,
        }
    }
}
