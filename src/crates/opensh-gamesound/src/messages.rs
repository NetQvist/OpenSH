//! The officers' message text: the original's own English strings (`Menu/en_menu.txt`, ids
//! below) and the contact range classes (`Cfg/Contacts.cfg` `[ContactRange]`), read at load.
//! Where the data has no string the callers pass an English fallback (marked at each use in
//! `events.rs`).

use opensh_formats::menu::StringTable;
use opensh_formats::text::decode_cp1252;
use opensh_sim::crew::{Compartment, CrewRefusal};
use opensh_sim::damage::BoatSystem;
use opensh_sim::sensors::acoustic::{ContactClass, RangeClass, SoundContactView, SpeedClass};
use opensh_vfs::Vfs;

/// Range class limits when `Contacts.cfg` is missing (metres: short, medium, long).
pub const DEFAULT_RANGES: [f64; 3] = [1000.0, 3000.0, 20000.0];

/// String ids in the English string table.
pub mod id {
    /// The weather summary format (clouds, precipitation, fog, wind, direction).
    pub const WEATHER_SUMMARY: u32 = 4128;
    /// Fog level names 0..3 (+0 … +3).
    pub const FOG_LEVELS: u32 = 4100;
    /// Cloud level names 0..2 (+0 … +2).
    pub const CLOUD_LEVELS: u32 = 4110;
    /// Precipitation level names 0..2 (+0 … +2).
    pub const PRECIP_LEVELS: u32 = 4120;
    /// "Torpedo Impact!"
    pub const TORPEDO_IMPACT: u32 = 597;
    /// "Torpedo is a dud, sir!"
    pub const TORPEDO_DUD: u32 = 710;
    /// "Torpedo missed, sir!"
    pub const TORPEDO_MISSED: u32 = 711;
    /// "Firing tube %d, sir!"
    pub const FIRING_TUBE: u32 = 650;
    /// "Hull damaged, sir!"
    pub const HULL_DAMAGED: u32 = 595;
    /// "U-Boat destroyed."
    pub const BOAT_DESTROYED: u32 = 560;
    /// "Enemy Unit Destroyed", "Friendly …", "Neutral …" (+0, +1, +2).
    pub const UNIT_DESTROYED: u32 = 4140;
    /// Range words: Short, Medium, Long (+0, +1, +2).
    pub const RANGE_WORDS: u32 = 801;
    /// "Ship spotted, sir! Bearing %03d! %s range!"
    pub const SHIP_SPOTTED: u32 = 810;
    /// "Submarine spotted, sir! Bearing %03d! %s range!"
    pub const SUBMARINE_SPOTTED: u32 = 812;
    /// "All stop" (the telegraph names follow: 1011 slow ... 1015 flank).
    pub const ALL_STOP: u32 = 1010;
    /// "Back slow", "Back standard", "Back full" (+0, +1, +2).
    pub const BACK_SLOW: u32 = 1016;
    /// "Current depth %.0f meters"
    pub const CURRENT_DEPTH: u32 = 1029;
    /// "Surface the boat"
    pub const SURFACE: u32 = 1031;
    /// "Periscope depth"
    pub const PERISCOPE_DEPTH: u32 = 1032;
    /// "Blow ballast"
    pub const BLOW_BALLAST: u32 = 1034;
    /// "Crash dive"
    pub const CRASH_DIVE: u32 = 1035;
    /// "New depth %.0f meters!"
    pub const NEW_DEPTH: u32 = 4427;
    /// "New course %03.0f degrees!"
    pub const NEW_COURSE: u32 = 4428;
    /// "Rig for silent running"
    pub const RIG_SILENT: u32 = 1003;
    /// "Secure from silent running"
    pub const SECURE_SILENT: u32 = 1004;
    /// "Sound contact, sir! %s %s %s Bearing %03d! %s range!" (class, speed, aspect,
    /// bearing, range word).
    pub const SOUND_CONTACT: u32 = 815;
    /// "Sweeping!" (the sound man back on the all-round sweep).
    pub const SWEEPING: u32 = 4900;
    /// "Nearest sound contact: %s %s! %s Bearing %03.0f! %s" (type, speed, aspect,
    /// bearing, range).
    pub const NEAREST_SOUND_CONTACT: u32 = 4912;
    /// "No sound contact!"
    pub const NO_SOUND_CONTACT: u32 = 4913;
    /// "Short range!", "Medium range!", "Long range!" (+0 … +2; the sound room's).
    pub const SONAR_RANGES: u32 = 4916;
    /// "Following contact %s! Bearing %03.0f! %s! %s" (type, bearing, speed, aspect).
    pub const FOLLOWING_CONTACT: u32 = 4919;
    /// "%s now on Bearing %03.0f, %s! %s" (type, bearing, speed, aspect).
    pub const CONTACT_NOW_ON: u32 = 4920;
    /// "%s lost on Bearing %03.0f!" (type, bearing).
    pub const CONTACT_LOST: u32 = 4921;
    /// "Nearest warship sound contact: %s %s! %s Bearing %03.0f! %s".
    pub const NEAREST_WARSHIP_CONTACT: u32 = 4922;
    /// "No warship sound contact!"
    pub const NO_WARSHIP_CONTACT: u32 = 4923;
    /// "Warship"
    pub const WARSHIP: u32 = 821;
    /// "Merchant"
    pub const MERCHANT: u32 = 822;
    /// "Closing!"
    pub const CLOSING: u32 = 841;
    /// "Moving away!"
    pub const MOVING_AWAY: u32 = 842;
    /// Speed words: Stationary, Moving Slow, Medium Speed, Moving Fast, Moving Very Fast
    /// (+0 … +4).
    pub const SPEED_WORDS: u32 = 4240;
    /// "Enemy is pinging us, sir!"
    pub const PINGING: u32 = 598;
    /// "Radar contact, sir! Bearing %03d! %s range!"
    pub const RADAR_CONTACT: u32 = 814;
    /// "Detecting radar signals!"
    pub const RADAR_SIGNALS: u32 = 817;
    /// "Deploying decoys!"
    pub const DEPLOYING_DECOYS: u32 = 4413;
    /// "Standard propulsion!" (+1: "Recharging batteries!"; the chief).
    pub const STANDARD_PROPULSION: u32 = 4406;
    /// "Identifying target!" (the weapons officer).
    pub const IDENTIFYING_TARGET: u32 = 4500;
    /// "Nearest visual contact at bearing %03.0f, range %.0f meters!" (+1: "No visual
    /// contact!"; the watch officer).
    pub const NEAREST_VISUAL_CONTACT: u32 = 4616;
    /// "Decoys not available!"
    pub const DECOYS_NOT_AVAILABLE: u32 = 4414;
    /// "Depth charges in the water, sir!"
    pub const DEPTH_CHARGES: u32 = 603;
    /// "We're taking damage, sir!"
    pub const TAKING_DAMAGE: u32 = 604;
    /// "We have flooding, sir!", "… heavy flooding …", "… critical flooding …" (+0 … +2).
    pub const FLOODING: u32 = 592;
    /// "%s damaged, sir!"
    pub const NAMED_DAMAGED: u32 = 633;
    /// "%s destroyed, sir!"
    pub const NAMED_DESTROYED: u32 = 634;
    /// "Flooding in %s, sir!"
    pub const FLOODING_IN: u32 = 635;
    /// "%s repaired, sir!"
    pub const NAMED_REPAIRED: u32 = 707;
    /// "%s ready, sir!" (an item back in service whose voice line says "ready").
    pub const NAMED_READY: u32 = 708;
    /// "%s intact, sir!" (an item back in service whose voice line says "intact").
    pub const NAMED_INTACT: u32 = 709;
    /// "Depth under keel is %d meters" (the navigator).
    pub const DEPTH_UNDER_KEEL: u32 = 4705;
    /// "We're in shallow waters, sir!" (the navigator's line and voice clip; English string
    /// table). The data has no line for touching the bottom; this is the nearest.
    pub const SHALLOW_WATERS: u32 = 4409;
    /// "We cannot stop the flooding!!!"
    pub const FLOODING_UNCONTROLLED: u32 = 4518;
    /// Equipment names by damage slot (`451 + slot`; `damage::EquipmentDef::name_string`).
    pub const EQUIPMENT_NAMES: u32 = 451;
    /// Compartment names in crew compartment id order: Watch Tower, Radio Room, Command
    /// Room, Diesel Engines, Electric Engines, Bow Torpedo, Bow Quarters, Stern Quarters,
    /// Stern Torpedo, Forward Deck, Flak Gun (+0 … +10).
    pub const COMPARTMENT_NAMES: u32 = 636;
    /// "Damage Control"
    pub const DAMAGE_CONTROL: u32 = 423;
    /// "Tube %d ready, sir!"
    pub const TUBE_READY: u32 = 659;
    /// "We are closing to critical depth, sir!"
    pub const CRITICAL_DEPTH: u32 = 514;
    /// Flooding states: No Flooding, Leaking, Light, Serious, Critical Flooding (+0 … +4).
    pub const FLOODING_STATES: u32 = 570;
    /// "Damaged"
    pub const DAMAGED: u32 = 557;
    /// "CREW/DAMAGE MANAGEMENT"
    pub const CREW_TITLE: u32 = 2168;
    /// "HULL INTEGRITY %s %"
    pub const HULL_INTEGRITY: u32 = 589;
    /// "Destroyed"
    pub const DESTROYED: u32 = 559;
    /// "Hydrophone"
    pub const HYDROPHONE: u32 = 455;
    /// "Active Sonar"
    pub const ACTIVE_SONAR: u32 = 480;
    /// "Main Pump"
    pub const MAIN_PUMP: u32 = 458;
    /// "Bow Dive Planes"
    pub const BOW_PLANES: u32 = 466;
    /// "Stern Dive Planes"
    pub const STERN_PLANES: u32 = 470;
    /// "Bow tubes", "Stern tubes" (+0, +1).
    pub const BOW_TUBES: u32 = 495;
    /// "Batteries"
    pub const BATTERIES: u32 = 1251;
    /// Crew refusals: "Compartment full!"
    pub const COMPARTMENT_FULL: u32 = 107;
    /// "Location not accessible!"
    pub const NOT_ACCESSIBLE: u32 = 399;
    /// "Quarters full!"
    pub const QUARTERS_FULL: u32 = 401;
    /// "No crew available!"
    pub const NO_CREW: u32 = 402;
    /// "Cannot move in the same compartment!"
    pub const SAME_COMPARTMENT: u32 = 403;
    /// "Cannot man the guns while in rough waters!"
    pub const ROUGH_WATER: u32 = 404;
    /// "Cannot bury crew while submerged!"
    pub const BURY_SUBMERGED: u32 = 405;
    /// "Already in quarters!"
    pub const ALREADY_IN_QUARTERS: u32 = 413;
    /// "Not possible to have crew in Tower Deck and in Guns compartment!"
    pub const WATCH_AND_GUNS: u32 = 507;
    /// "Cannot assign crew to tower deck or guns compartments when submerged."
    pub const OUTSIDE_SUBMERGED: u32 = 715;
    /// "No officer at helms station!" (GWX: "The required station is unmanned!")
    pub const NO_HELMSMAN: u32 = 4970;
    /// "Too deep to launch torpedoes, sir!" (4510 "We are too deep to launch, sir!" is the
    /// voiced line's text, not shown).
    pub const TOO_DEEP_TO_LAUNCH: u32 = 4527;
    /// "Not enough crew on %s room, sir!"
    pub const NOT_ENOUGH_CREW_ON: u32 = 647;
    /// "%s not active, sir!"
    pub const NOT_ACTIVE: u32 = 655;
    /// "Forward Deck", "Flak Gun": the gun rooms' names in the reports (+0, +1).
    pub const FORWARD_DECK: u32 = 645;
    /// "Enemy aircraft engaging us, sir!"
    pub const AIRCRAFT_ATTACKING: u32 = 600;
    /// "Aircraft spotted, sir! Bearing %03d! %s range!"
    pub const AIRCRAFT_SPOTTED: u32 = 811;
    /// "Men down on the deck!"
    pub const MEN_DOWN: u32 = 591;
    /// "No more ammunition!"
    pub const NO_AMMUNITION: u32 = 654;
    /// "Firing at will" (deck gunner's reply; 1063 the flak gunner's).
    pub const DECK_FIRING_AT_WILL: u32 = 1054;
    /// "Holding fire" (deck gunner's reply; 1064 the flak gunner's).
    pub const DECK_HOLDING_FIRE: u32 = 1055;
    /// "Firing at will" (flak gunner).
    pub const FLAK_FIRING_AT_WILL: u32 = 1063;
    /// "Holding fire" (flak gunner).
    pub const FLAK_HOLDING_FIRE: u32 = 1064;
    /// "Cannot man the deck gun! Sea is too rough, sir!"
    pub const DECK_ROUGH: u32 = 712;
    /// "Cannot man the flak gun! Sea is too rough, sir!"
    pub const FLAK_ROUGH: u32 = 713;
    /// "Transfer not possible!" (a refused move on the weapons page).
    pub const TRANSFER_NOT_POSSIBLE: u32 = 721;
    /// "Alaaaarm! We must wait %2.0f minutes to dive." (the packs only: a crash dive
    /// refused while torpedoes come in from the deck containers).
    pub const DIVE_WAIT_ALARM: u32 = 4822;
    /// "We must wait %2.0f minutes to dive." (the packs only).
    pub const DIVE_WAIT: u32 = 4823;
    /// "Reloading external torpedoes." (the packs only: a deck transfer began).
    pub const DECK_RELOADING: u32 = 4819;
    /// "External torpedoes reloaded." (the packs only).
    pub const DECK_RELOADED: u32 = 4820;
    /// "Bad weather. Cannot reload external torpedoes." (the packs only).
    pub const DECK_BAD_WEATHER: u32 = 4821;
    /// "We can dive now." (the packs only: the deck is secured).
    pub const DECK_CAN_DIVE: u32 = 4824;
    /// "Radio Message Received" (the radio man's log line, observed as
    /// `RA: Radio Message Received`).
    pub const RADIO_MESSAGE_RECEIVED: u32 = 4191;
    /// "Mission objectives" (a newly shown objective's log line).
    pub const MISSION_OBJECTIVES: u32 = 2719;
    /// Objective states: Incomplete, Complete, Failed (+0 … +2; the debriefing's words).
    pub const OBJECTIVE_STATES: u32 = 579;
    /// "Primary Objectives Completed" (the mission accomplished).
    pub const PRIMARY_COMPLETED: u32 = 4215;
}

/// Loaded message text and range classes.
#[derive(Debug, Clone)]
pub struct Messages {
    /// `Menu/en_menu.txt`; values are read with their trailing blanks trimmed.
    strings: StringTable,
    ranges: [f64; 3],
}

impl Default for Messages {
    /// No data: every lookup returns its fallback; default range classes.
    fn default() -> Self {
        Self {
            strings: StringTable::default(),
            ranges: DEFAULT_RANGES,
        }
    }
}

/// `[ContactRange]` Short/Medium/Long of a `Contacts.cfg`.
fn parse_ranges(bytes: &[u8]) -> Option<[f64; 3]> {
    let text = decode_cp1252(bytes);
    let mut in_section = false;
    let mut out = DEFAULT_RANGES;
    let mut found = false;
    for line in text.lines() {
        let line = line.split(';').next().unwrap_or("").trim();
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            in_section = name.trim().eq_ignore_ascii_case("ContactRange");
        } else if in_section && let Some((key, value)) = line.split_once('=') {
            let slot = ["short", "medium", "long"]
                .iter()
                .position(|k| key.trim().eq_ignore_ascii_case(k));
            if let (Some(slot), Ok(v)) = (slot, value.trim().parse::<f64>()) {
                out[slot] = v;
                found = true;
            }
        }
    }
    found.then_some(out)
}

impl Messages {
    /// Reads the string table and `Contacts.cfg` from the data roots (missing files give
    /// fallbacks and default ranges).
    pub fn load(vfs: &Vfs) -> Self {
        let strings = match vfs.read("data/Menu/en_menu.txt") {
            Ok(b) => StringTable::parse(&b),
            Err(e) => {
                tracing::warn!("English string table not read: {e}");
                StringTable::default()
            }
        };
        let ranges = vfs
            .read("data/Cfg/Contacts.cfg")
            .ok()
            .and_then(|b| parse_ranges(&b))
            .unwrap_or(DEFAULT_RANGES);
        Self { strings, ranges }
    }

    /// The string `id`, or `fallback`.
    pub fn text<'a>(&'a self, id: u32, fallback: &'a str) -> &'a str {
        self.strings.get(id).map_or(fallback, str::trim_end)
    }

    /// The data set has string `id` (the packs' own lines are absent from stock).
    pub fn has(&self, id: u32) -> bool {
        self.strings.get(id).is_some()
    }

    /// The string `id` (or `fallback`) with its format specifiers filled from `args`.
    pub fn line(&self, id: u32, fallback: &str, args: &[&str]) -> String {
        fill(self.text(id, fallback), args)
    }

    /// The weather summary (string 4128: "Clouds %s, Precipitations %s, Fog %s|Wind
    /// Speed %d meters per second, direction %3d." in stock; each set words it its own way,
    /// always clouds, precipitation, fog, wind, direction) with the set's level names
    /// (strings 4100–4103 fog, 4110–4112 clouds, 4120–4122 precipitation). The `|` line
    /// break becomes a space.
    pub fn weather_summary(
        &self,
        fog: u8,
        clouds: u8,
        precip: u8,
        wind: u32,
        heading: u32,
    ) -> String {
        const FOG: [&str; 4] = ["None", "Light", "Medium", "Heavy"];
        const CLOUDS: [&str; 3] = ["Clear", "Partial", "Overcast"];
        const PRECIP: [&str; 3] = ["None", "Medium", "Heavy"];
        let f = usize::from(fog.min(3));
        let c = usize::from(clouds.min(2));
        let p = usize::from(precip.min(2));
        let line = self.line(
            id::WEATHER_SUMMARY,
            "Clouds %s, Precipitations %s, Fog %s|Wind Speed %d meters per second, direction %3d.",
            &[
                self.text(id::CLOUD_LEVELS + c as u32, CLOUDS[c]),
                self.text(id::PRECIP_LEVELS + p as u32, PRECIP[p]),
                self.text(id::FOG_LEVELS + f as u32, FOG[f]),
                &wind.to_string(),
                &format!("{:3}", heading % 360),
            ],
        );
        line.replace('|', " ")
    }

    /// The range word ("Short", "Medium", "Long") for a range in metres.
    pub fn range_word(&self, metres: f64) -> &str {
        let (slot, fallback) = if metres < self.ranges[0] {
            (0, "Short")
        } else if metres < self.ranges[1] {
            (1, "Medium")
        } else {
            (2, "Long")
        };
        self.text(id::RANGE_WORDS + slot, fallback)
    }

    /// The range class of a range in metres (the classes of [`Messages::range_word`]).
    pub fn range_class(&self, metres: f64) -> RangeClass {
        if metres < self.ranges[0] {
            RangeClass::Short
        } else if metres < self.ranges[1] {
            RangeClass::Medium
        } else {
            RangeClass::Long
        }
    }

    /// The range word of a sound contact's range class.
    pub fn range_class_word(&self, r: RangeClass) -> &str {
        match r {
            RangeClass::Short => self.text(id::RANGE_WORDS, "Short"),
            RangeClass::Medium => self.text(id::RANGE_WORDS + 1, "Medium"),
            RangeClass::Long => self.text(id::RANGE_WORDS + 2, "Long"),
        }
    }

    /// The sound man's report: "Sound contact, sir! Warship Moving Fast Closing! Bearing
    /// 014! Long range!" (`notes/observed/reference/video1-message-log.md`).
    pub fn sound_contact(&self, c: &SoundContactView) -> String {
        self.line(
            id::SOUND_CONTACT,
            "Sound contact, sir! %s %s %s Bearing %03d! %s range!",
            &[
                self.contact_class(c.class),
                self.contact_speed(c.speed),
                self.contact_aspect(c.closing),
                &bearing_digits(c.bearing),
                self.range_class_word(c.range),
            ],
        )
    }

    /// "Warship" or "Merchant".
    pub fn contact_class(&self, class: ContactClass) -> &str {
        match class {
            ContactClass::Warship => self.text(id::WARSHIP, "Warship"),
            ContactClass::Merchant => self.text(id::MERCHANT, "Merchant"),
        }
    }

    /// The speed words ("Moving Fast").
    pub fn contact_speed(&self, speed: SpeedClass) -> &str {
        let (slot, fallback) = match speed {
            SpeedClass::Stationary => (0, "Stationary"),
            SpeedClass::Slow => (1, "Moving Slow"),
            SpeedClass::Medium => (2, "Medium Speed"),
            SpeedClass::Fast => (3, "Moving Fast"),
            SpeedClass::VeryFast => (4, "Moving Very Fast"),
        };
        self.text(id::SPEED_WORDS + slot, fallback)
    }

    /// "Closing!" or "Moving away!".
    pub fn contact_aspect(&self, closing: bool) -> &str {
        if closing {
            self.text(id::CLOSING, "Closing!")
        } else {
            self.text(id::MOVING_AWAY, "Moving away!")
        }
    }

    /// The sound room's range words with "range!" ("Short range!", strings 4916–4918).
    pub fn sonar_range(&self, r: RangeClass) -> &str {
        match r {
            RangeClass::Short => self.text(id::SONAR_RANGES, "Short range!"),
            RangeClass::Medium => self.text(id::SONAR_RANGES + 1, "Medium range!"),
            RangeClass::Long => self.text(id::SONAR_RANGES + 2, "Long range!"),
        }
    }

    /// A crew compartment's name ("Command Room").
    pub fn compartment(&self, c: Compartment) -> &str {
        let fallback = match c {
            Compartment::Bridge => "Watch Tower",
            Compartment::RadioRoom => "Radio Room",
            Compartment::CommandRoom => "Command Room",
            Compartment::DieselEngines => "Diesel Engines",
            Compartment::ElectricEngines => "Electric Engines",
            Compartment::BowTorpedo => "Bow Torpedo",
            Compartment::BowQuarters => "Bow Quarters",
            Compartment::SternQuarters => "Stern Quarters",
            Compartment::SternTorpedo => "Stern Torpedo",
            Compartment::DeckGun => "Forward Deck",
            Compartment::Flak => "Flak Gun",
            Compartment::DamageControl => return self.text(id::DAMAGE_CONTROL, "Damage Control"),
        };
        self.text(id::COMPARTMENT_NAMES + c.id() as u32, fallback)
    }

    /// The name of a damage zone of the boat (`damage::BOAT_COMPARTMENTS` names), as the
    /// crew compartment it lies in.
    pub fn zone(&self, zone: &str) -> String {
        match zone_compartment(zone) {
            Some(c) => self.compartment(c).to_string(),
            None => zone.to_string(),
        }
    }

    /// A boat system's name ("Main Pump"); "Rudder" and "Propellers" have no string of
    /// their own (the data names the port and starboard parts).
    pub fn system(&self, s: BoatSystem) -> &str {
        match s {
            BoatSystem::Hydrophone => self.text(id::HYDROPHONE, "Hydrophone"),
            BoatSystem::Sonar => self.text(id::ACTIVE_SONAR, "Active Sonar"),
            BoatSystem::Diesels => self.compartment(Compartment::DieselEngines),
            BoatSystem::ElectricMotors => self.compartment(Compartment::ElectricEngines),
            BoatSystem::Batteries => self.text(id::BATTERIES, "Batteries"),
            BoatSystem::Pumps => self.text(id::MAIN_PUMP, "Main Pump"),
            BoatSystem::BowPlanes => self.text(id::BOW_PLANES, "Bow Dive Planes"),
            BoatSystem::SternPlanes => self.text(id::STERN_PLANES, "Stern Dive Planes"),
            // fallback: no plain "Rudder" / "Propellers" string.
            BoatSystem::Rudder => "Rudder",
            BoatSystem::Propellers => "Propellers",
            BoatSystem::BowTubes => self.text(id::BOW_TUBES, "Bow tubes"),
            BoatSystem::SternTubes => self.text(id::BOW_TUBES + 1, "Stern tubes"),
        }
    }

    /// The message of a refused crew order.
    pub fn refusal(&self, r: CrewRefusal) -> String {
        let (id, fallback) = match r {
            CrewRefusal::CompartmentFull => (id::COMPARTMENT_FULL, "Compartment full!"),
            CrewRefusal::QuartersFull => (id::QUARTERS_FULL, "Quarters full!"),
            CrewRefusal::NoCrewAvailable => (id::NO_CREW, "No crew available!"),
            CrewRefusal::SameCompartment => {
                (id::SAME_COMPARTMENT, "Cannot move in the same compartment!")
            }
            CrewRefusal::AlreadyInQuarters => (id::ALREADY_IN_QUARTERS, "Already in quarters!"),
            CrewRefusal::Submerged => (
                id::OUTSIDE_SUBMERGED,
                "Cannot assign crew to tower deck or guns compartments when submerged.",
            ),
            CrewRefusal::RoughWater => (
                id::ROUGH_WATER,
                "Cannot man the guns while in rough waters!",
            ),
            CrewRefusal::DeckGunRoughSea => (
                id::DECK_ROUGH,
                "Cannot man the deck gun! Sea is too rough, sir!",
            ),
            CrewRefusal::FlakRoughSea => (
                id::FLAK_ROUGH,
                "Cannot man the flak gun! Sea is too rough, sir!",
            ),
            CrewRefusal::WatchAndGuns => (
                id::WATCH_AND_GUNS,
                "Not possible to have crew in Tower Deck and in Guns compartment!",
            ),
            CrewRefusal::BuryWhileSubmerged => {
                (id::BURY_SUBMERGED, "Cannot bury crew while submerged!")
            }
            CrewRefusal::NotAccessible => (id::NOT_ACCESSIBLE, "Location not accessible!"),
            CrewRefusal::NoHelmsman => (id::NO_HELMSMAN, "No officer at helms station!"),
            CrewRefusal::TooDeepToLaunch => {
                (id::TOO_DEEP_TO_LAUNCH, "Too deep to launch torpedoes, sir!")
            }
            CrewRefusal::ShallowCrashDive { under_keel } => {
                return self.line(
                    id::DEPTH_UNDER_KEEL,
                    "Depth under keel is %.0f meters!",
                    &[&under_keel.to_string()],
                );
            }
            // The gun rooms' reports (the owner, 2026-12-13, screenshot).
            CrewRefusal::DeckGunNotCrewed => {
                let room = self.text(id::FORWARD_DECK, "Forward Deck");
                return self.line(
                    id::NOT_ENOUGH_CREW_ON,
                    "Not enough crew on %s room, sir!",
                    &[room],
                );
            }
            CrewRefusal::FlakNotActive => {
                let gun = self.text(id::FORWARD_DECK + 1, "Flak Gun");
                return self.line(id::NOT_ACTIVE, "%s not active, sir!", &[gun]);
            }
        };
        self.text(id, fallback).to_string()
    }

    /// The flooding state word of a compartment ("Light Flooding").
    pub fn flooding_state(&self, level: FloodLevel) -> &str {
        let fallback = match level {
            FloodLevel::None => "No Flooding",
            FloodLevel::Leaking => "Leaking",
            FloodLevel::Light => "Light Flooding",
            FloodLevel::Serious => "Serious Flooding",
            FloodLevel::Critical => "Critical Flooding",
        };
        self.text(id::FLOODING_STATES + level as u32, fallback)
    }
}

/// Flooding states of a compartment, as the data's status words name them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FloodLevel {
    /// Dry and tight.
    #[default]
    None,
    /// Water coming in, little in the compartment yet.
    Leaking,
    /// Up to a third of the floodable volume.
    Light,
    /// Up to two thirds.
    Serious,
    /// More.
    Critical,
}

impl FloodLevel {
    /// The state of a compartment from its water share and leak flag. *(Thresholds are
    /// ours: thirds of the floodable volume; "Leaking" below 2 %.)*
    pub fn of(flooding: f64, leaking: bool) -> Self {
        if flooding > 2.0 / 3.0 {
            Self::Critical
        } else if flooding > 1.0 / 3.0 {
            Self::Serious
        } else if flooding > 0.02 {
            Self::Light
        } else if leaking || flooding > 0.0 {
            Self::Leaking
        } else {
            Self::None
        }
    }
}

/// The crew compartment a damage zone of the boat lies in (`damage::BOAT_COMPARTMENTS`).
pub fn zone_compartment(zone: &str) -> Option<Compartment> {
    Some(match zone {
        "TorpedoRoomStern" => Compartment::SternTorpedo,
        "ElectricEngineRoom" => Compartment::ElectricEngines,
        "DieselEngineRoom" => Compartment::DieselEngines,
        "Quarters2" => Compartment::SternQuarters,
        "CommandRoom" => Compartment::CommandRoom,
        "CommunicationsRoom" => Compartment::RadioRoom,
        "Quarters1" => Compartment::BowQuarters,
        "TorpedoRoomFront" => Compartment::BowTorpedo,
        _ => return None,
    })
}

/// A compass bearing (radians) as three digits ("014").
pub fn bearing_digits(bearing: f64) -> String {
    format!(
        "{:03}",
        bearing.to_degrees().rem_euclid(360.0).round() as u32 % 360
    )
}

/// Replaces `%d`, `%03d`, `%s`, `%.0f`-style specifiers with `args` in order.
pub fn fill(template: &str, args: &[&str]) -> String {
    let mut out = String::with_capacity(template.len() + 16);
    let mut chars = template.chars().peekable();
    let mut next = args.iter();
    while let Some(c) = chars.next() {
        if c != '%' {
            out.push(c);
            continue;
        }
        // A `%` not starting a specifier (`50 %`, end of text) is literal.
        if !chars
            .peek()
            .is_some_and(|n| n.is_ascii_alphanumeric() || matches!(n, '.' | '-' | '%'))
        {
            out.push('%');
            continue;
        }
        let mut spec = String::new();
        while let Some(&n) = chars.peek() {
            chars.next();
            if n.is_ascii_alphabetic() {
                let arg = next.next().copied().unwrap_or("");
                // Zero padding: `%03d`, `%03.0f` (width before the precision).
                let width = spec
                    .strip_prefix('0')
                    .and_then(|w| w.split('.').next())
                    .and_then(|w| w.parse::<usize>().ok())
                    .unwrap_or(0);
                for _ in arg.len()..width {
                    out.push('0');
                }
                out.push_str(arg);
                break;
            }
            if n == '%' {
                out.push('%');
                break;
            }
            spec.push(n);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fills_specifiers() {
        assert_eq!(
            fill(
                "Ship spotted, sir! Bearing %03d! %s range!",
                &["5", "Short"]
            ),
            "Ship spotted, sir! Bearing 005! Short range!"
        );
        assert_eq!(
            fill("Current depth %.0f meters", &["10"]),
            "Current depth 10 meters"
        );
        assert_eq!(
            fill("New course %03.0f degrees!", &["5"]),
            "New course 005 degrees!"
        );
        assert_eq!(fill("Battery %d%%, sir!", &["50"]), "Battery 50%, sir!");
        assert_eq!(fill("HULL INTEGRITY %s %", &["80"]), "HULL INTEGRITY 80 %");
    }

    #[test]
    fn parses_tables() {
        let m = Messages {
            strings: StringTable::parse(
                b"[STRINGS]\r\nMaxStrings=5\r\n;c\r\n7=Hi there \r\n8=\r\n",
            ),
            ranges: DEFAULT_RANGES,
        };
        assert_eq!(m.text(7, "-"), "Hi there");
        assert!(m.has(8));
        let r = parse_ranges(b"[ContactRange]\nShort=500 ;x\nMedium=2000\nLong=9000\n").unwrap();
        assert_eq!(r, [500.0, 2000.0, 9000.0]);
        let msgs = Messages {
            strings: StringTable::default(),
            ranges: r,
        };
        assert_eq!(msgs.range_word(1500.0), "Medium");
        assert_eq!(Messages::default().range_word(25000.0), "Long");
    }
}
