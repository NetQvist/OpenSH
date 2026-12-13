//! The crew's reports: what an officer says for a game event, as message text and as voice
//! lines from one description (`documentation/game/event-log.md` "Event log" and "Sound",
//! `notes/content/presentation/sound-and-voice.md`).
//!
//! A [`Report`] is one thing the crew tells the captain. From it come:
//! - the log line ([`Report::text`]): the data's string (menu text id, `crate::messages`)
//!   with its fallback, prefixed by the officer's log code (`CE: `);
//! - the utterance ([`Report::utterance`]): the officer and the phrase names of the voice-line
//!   files `<Role>_<Mood>_<Phrase>.ogg`. Multi-part reports follow the slot lists of the
//!   data's `Cfg/Message_*.cfg` (e.g. the sound man's contact report: `Contact`, the type,
//!   `Closing`/`Moving_away`, `Bearing`, the digits, the range word); order echoes use the
//!   phrase named like the order (`Ahead_Full`), or `Yes_Sir` where the data has none.
//!   Numbers are read digit by digit, the last digit's `_end` file closing the number;
//! - priority and timeout ([`Report::request`]): from the message of the officer's message
//!   file that offers the utterance's first phrase, else our defaults.
//!
//! Which recording is used: one voice set per officer ([`VoiceCast`], our choice; the crew
//! configs' `VoiceIdx` is not read yet), the mood letter from the situation ([`Mood`]:
//! `K` calm, `P` under attack, `S` silent running; meaning Likely), falling back to the other
//! moods and then the other voice sets when a phrase is missing. A voice from another
//! compartment comes over the intercom ([`channel`]).

use opensh_audio::speaker::{Channel, SpeechRequest};
use opensh_audio::{MessageTable, SHARED_SET, SpeechIndex};
use opensh_sim::EngineOrder;
use opensh_sim::crew::CrewRefusal;
use opensh_sim::damage::BoatSystem;
use opensh_sim::sensors::acoustic::{ContactClass, RangeClass, SoundContactView};
use opensh_sim::sensors::periscope::{Scope, StopReason};
use opensh_sim::snapshot::PlayerView;

use crate::messages::{Messages, id};
use crate::unit_sounds::Listening;

/// Menu text ids used here that `crate::messages::id` does not name (from the English
/// string table, `notes/formats/txt.md`).
mod text {
    /// "The weather is improving!" (+1: "The weather is changing for the worse!").
    pub const WEATHER_IMPROVING: u32 = 4714;
    /// "We are diving too deep, sir!"
    pub const TOO_DEEP: u32 = 515;
    /// "We've been spotted, sir!"
    pub const SPOTTED_US: u32 = 596;
    /// "Enemy ship engaging us, sir!"
    pub const ENEMY_ENGAGING: u32 = 599;
    /// "We're under attack, sir!"
    pub const UNDER_ATTACK: u32 = 602;
    /// "Enemy ship is ramming us, sir!"
    pub const RAMMING: u32 = 606;
    /// "Torpedo in the water"
    pub const TORPEDO_IN_WATER: u32 = 706;
    /// "Hard to port", then "Hard to starboard", "Rudder amidships".
    pub const HARD_TO_PORT: u32 = 1026;
    /// "Snorkel depth"
    pub const SNORKEL_DEPTH: u32 = 1033;
    /// "Rudder %02.0f degrees to port!", then "... to starboard!".
    pub const RUDDER_PORT: u32 = 4400;
    /// "Rising snorkel!", then "Lowering snorkel!".
    pub const RAISING_SNORKEL: u32 = 4415;
    /// "Battery down to %d%%, sir!", then "Batteries empty, sir!".
    pub const BATTERY_DOWN: u32 = 4420;
    /// "Diesel fuel reserve down to %d%%, sir!", then "We're out of diesel fuel sir!".
    pub const FUEL_DOWN: u32 = 4418;
    /// "Oxygen down to %d%%, sir!", then "We're out of oxygen! We must surface, sir!" (OAE:
    /// "Resource balance of breathing cartridges %d%%!", "The crew is choking !!!").
    pub const OXYGEN_DOWN: u32 = 4422;
    /// "Compressed air down to %d%%, sir!", then "We're out of compressed air, sir!".
    pub const AIR_DOWN: u32 = 4424;
    /// "Oxygen reserve %d%%, sir!", then "Compressed air reserve %d%%, sir!".
    pub const OXYGEN_RESERVE: u32 = 4430;
    /// "Range:" (the boat panel's label).
    pub const RANGE: u32 = 113;
    /// "Set speed %.0f knots!"
    pub const SET_SPEED: u32 = 4426;
}

/// Priority of order echoes and other reports the message files do not list (our choice;
/// the files' priorities run 1 = most urgent .. 10).
const ORDER_PRIORITY: u8 = 3;
/// Seconds an order echo may wait (our choice: a late echo is confusing).
const ORDER_TIMEOUT: f32 = 6.0;
/// Priority and timeout of other reports without a message entry (our choice).
const OTHER_PRIORITY: u8 = 5;
const OTHER_TIMEOUT: f32 = 20.0;

/// An officer who speaks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Role {
    /// Chief engineer (`ChE`; `CE` in the log, message file `CH`).
    ChiefEngineer,
    /// Navigator (`NaO`; `NA`).
    Navigator,
    /// Radio man (`RaM`; `RA`).
    RadioMan,
    /// Sound man (`SoM`; `SO`).
    SoundMan,
    /// Watch officer (`WaO`; `WO`, message file `WA`).
    WatchOfficer,
    /// Weapons officer (`WeO`; `WE`).
    WeaponsOfficer,
}

impl Role {
    /// Every role.
    pub const ALL: [Role; 6] = [
        Role::ChiefEngineer,
        Role::Navigator,
        Role::RadioMan,
        Role::SoundMan,
        Role::WatchOfficer,
        Role::WeaponsOfficer,
    ];

    /// The role code in the voice-line file names.
    pub fn code(self) -> &'static str {
        match self {
            Self::ChiefEngineer => "ChE",
            Self::Navigator => "NaO",
            Self::RadioMan => "RaM",
            Self::SoundMan => "SoM",
            Self::WatchOfficer => "WaO",
            Self::WeaponsOfficer => "WeO",
        }
    }

    /// The officer's code in the event log (`notes/observed/reference/video1-message-log.md`).
    pub fn log_code(self) -> &'static str {
        match self {
            Self::ChiefEngineer => "CE",
            Self::Navigator => "NA",
            Self::RadioMan => "RA",
            Self::SoundMan => "SO",
            Self::WatchOfficer => "WO",
            Self::WeaponsOfficer => "WE",
        }
    }

    /// The code of the officer's `Cfg/Message_<code>.cfg`.
    pub fn message_file(self) -> &'static str {
        match self {
            Self::ChiefEngineer => "CH",
            Self::Navigator => "NA",
            Self::RadioMan => "RA",
            Self::SoundMan => "SO",
            Self::WatchOfficer => "WA",
            Self::WeaponsOfficer => "WE",
        }
    }

    /// A stable speaker number for the speech queue.
    pub fn speaker(self) -> u32 {
        self as u32
    }
}

/// Which voice set (numbered speech folder) each officer uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VoiceCast {
    /// Voice set per role, in [`Role::ALL`] order.
    pub sets: [u32; 6],
}

impl Default for VoiceCast {
    /// Six different voices (our choice; sets 1-6 are the ones the stock crew configs use).
    fn default() -> Self {
        Self {
            sets: [1, 5, 6, 3, 4, 2],
        }
    }
}

impl VoiceCast {
    /// The voice set of `role`.
    pub fn set(&self, role: Role) -> u32 {
        self.sets[role as usize]
    }
}

/// The delivery of a line (the mood letter; meaning Likely).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Mood {
    /// `K`: calm.
    Calm,
    /// `P`: under pressure (battle).
    Pressed,
    /// `S`: silent running (whispered).
    Silent,
}

impl Mood {
    /// The letter in the file names.
    pub fn letter(self) -> char {
        match self {
            Self::Calm => 'K',
            Self::Pressed => 'P',
            Self::Silent => 'S',
        }
    }

    /// This mood first, then the others.
    fn order(self) -> [Mood; 3] {
        match self {
            Self::Calm => [Self::Calm, Self::Pressed, Self::Silent],
            Self::Pressed => [Self::Pressed, Self::Calm, Self::Silent],
            Self::Silent => [Self::Silent, Self::Calm, Self::Pressed],
        }
    }
}

/// What the watch officer sighted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Sighting {
    /// A ship.
    Ship,
    /// A submarine.
    Submarine,
    /// An aircraft.
    Aircraft,
}

/// Whose unit was lost, seen from the player's side.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Allegiance {
    /// The enemy's.
    Enemy,
    /// Our side's.
    Friendly,
    /// A neutral's.
    Neutral,
}

/// A line of the packs' deck-container work (strings 4819-4821, 4824).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeckWork {
    /// A transfer began.
    Reloading,
    /// A transfer is done.
    Reloaded,
    /// The sea is too rough to start one.
    BadWeather,
    /// The deck is secured after an alarm: the boat may dive.
    CanDive,
}

/// One report of the crew.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Report {
    // Order echoes (the crew acknowledges the captain's order).
    /// "Ahead full" and the other telegraph steps.
    Telegraph(EngineOrder),
    /// "Set speed NN knots!"
    SetSpeed(u32),
    /// "Crash dive".
    CrashDive,
    /// "Blow ballast".
    BlowBallast,
    /// "New course NNN degrees!"
    NewCourse(u32),
    /// Rudder order, whole degrees, positive to starboard: "Hard to port", "Rudder NN
    /// degrees to starboard!", "Rudder amidships".
    Rudder(i32),
    /// "New depth NN meters!"
    NewDepth(u32),
    /// "Periscope depth".
    PeriscopeDepth,
    /// "Snorkel depth".
    SnorkelDepth,
    /// "Surface the boat".
    Surface,
    /// "Rising snorkel!" (true) / "Lowering snorkel!".
    Snorkel(bool),
    /// "Current depth NN meters": an ordered depth was reached.
    CurrentDepth(u32),
    /// "Rig for silent running".
    RigSilent,
    /// "Secure from silent running".
    SecureSilent,
    // Weapons.
    /// "Firing tube N, sir!" (tube index from 0).
    FiringTube(u8),
    /// "Torpedo in the water": the fired torpedo runs (our reading of the phrase).
    TorpedoRunning,
    /// "Torpedo Impact!"
    TorpedoImpact,
    /// "Torpedo is a dud, sir!"
    TorpedoDud,
    /// "Torpedo missed, sir!"
    TorpedoMissed,
    /// One of our torpedoes went off early (magnetic pistol; no data string).
    TorpedoPremature,
    /// One of our torpedoes went off under a keel (no data string).
    TorpedoUnderKeel,
    /// One of our torpedoes is running in circles (no data string).
    TorpedoCircling,
    /// The boat touched a mine (`hazards`; no data string).
    MineHit,
    /// The boat ran into an anti-submarine net (`hazards`; no data string).
    NetCaught,
    /// Lifeboats and men in the water after a sinking the boat saw (`hazards`; no data
    /// string).
    Survivors,
    /// "Tube N ready, sir!" (tube index from 0).
    TubeReady(u8),
    // Watch.
    /// "<Ship|Submarine|Aircraft> spotted, sir! Bearing NNN! <range> range!"
    Spotted {
        /// What.
        kind: Sighting,
        /// Bearing, whole degrees.
        bearing: u32,
        /// Range class.
        range: RangeClass,
    },
    /// "Enemy aircraft engaging us, sir!"
    AircraftAttacking,
    /// "Aircraft shot down, sir!" (no data string).
    AircraftShotDown,
    /// "Clear the deck! ... diving in N seconds!" (no data string).
    DeckClearing(u32),
    /// The packs' deck-container lines (no voice); only said where the data has the string.
    DeckWork(DeckWork),
    /// "Enemy aircraft dropped a homing torpedo, sir!" (no data string; ours, watch officer).
    HomingTorpedoDropped,
    /// "Transfer not possible!" (string 721): a refused move on the weapons page.
    TransferNotPossible,
    /// "We must wait N minutes to dive." (strings 4823, with the alarm 4822; the packs): a
    /// dive refused while torpedoes come in from the deck containers.
    DiveWait {
        /// Whole minutes until the transfer is done.
        minutes: u32,
        /// A crash dive ("Alaaaarm! …").
        alarm: bool,
    },
    /// A periscope order cancelled by a rule (`SimEventKind::PeriscopeStopped`; no data
    /// string): a raise refused (`refused`) or the scope lowered, and why.
    PeriscopeStopped {
        /// Which periscope.
        scope: opensh_sim::sensors::periscope::Scope,
        /// Why.
        reason: opensh_sim::sensors::periscope::StopReason,
        /// The raise was refused (the mast was down).
        refused: bool,
    },
    /// A ship is sinking (the sound man hears it break up).
    ShipSinking,
    /// "Enemy Unit Destroyed" (friendly, neutral): the navigator's log line when a ship is
    /// lost (observed by an agent playing the original stock game, 2026-12-12: "NA: Enemy
    /// Unit Destroyed" about 2 s after the torpedo impact that broke a merchant in two).
    UnitDestroyed(Allegiance),
    // Sound room.
    /// "Sound contact, sir! <type> <speed> <closing>! Bearing NNN! <range> range!"
    SoundContact(SoundContactView),
    /// Active sonar echo with bearing and range (no data string).
    SonarEcho {
        /// Bearing, whole degrees.
        bearing: u32,
        /// Range, metres.
        range: u32,
    },
    /// "Enemy is pinging us, sir!"
    Pinging,
    // Radar room (the radio man works the sets).
    /// "Radar contact, sir! Bearing NNN! <range> range!" (string 814; voiced as the radio
    /// man's "Single contact", the bearing and the range word, `Message_RA.cfg` message 0).
    RadarContact {
        /// Bearing, whole degrees.
        bearing: u32,
        /// Range class.
        range: RangeClass,
    },
    /// "Detecting radar signals!" (string 817; no voice line): the warning receiver hears
    /// enemy radar, new or growing stronger. No bearing (the owner, 2026-12-13).
    RadarSignals {
        /// The signal grew stronger since the last report (else it is new).
        stronger: bool,
    },
    /// "Deploying decoys!" (string 4413; the chief's voice line).
    DeployingDecoys,
    /// "Decoys not available!" (string 4414; no voice line).
    DecoysNotAvailable,
    /// "Depth charges in the water, sir!"
    DepthCharges,
    /// "Enemy ship engaging us, sir!": a warship fires its guns at the boat.
    EnemyEngaging,
    /// "Enemy ship is ramming us, sir!": a collision with another ship.
    Ramming,
    /// "We've been spotted, sir!": an enemy unit gained contact on the boat.
    SpottedUs,
    /// "We're under attack, sir!": shells or bombs hit the boat.
    UnderAttack,
    /// A torpedo of the enemy runs towards the boat (the sound man's mod-added line; no
    /// data string).
    IncomingTorpedo,
    /// Smoke of a convoy on the horizon (the watch officer's mod-added line; no data
    /// string).
    SmokeOnHorizon,
    // Damage.
    /// "Hull damaged, sir!"
    HullDamaged,
    /// "We're taking damage, sir!"
    TakingDamage,
    /// "We have (heavy/critical) flooding, sir!" (0, 1, 2).
    Flooding(u8),
    /// "Flooding in <compartment>, sir!" (damage zone index).
    FloodingIn(u8),
    /// "<compartment> destroyed, sir!" (damage zone index).
    CompartmentDestroyed(u8),
    /// "<equipment> damaged/destroyed, sir!" (one piece of equipment by damage slot, the
    /// name `451 + slot`).
    Equipment {
        /// Damage slot.
        slot: u16,
        /// Destroyed rather than damaged.
        destroyed: bool,
    },
    /// "<equipment> repaired, sir!"
    EquipmentRepaired(u16),
    /// "We cannot stop the flooding!!!"
    FloodingUncontrolled,
    /// A star shell lit the sea in sight (no data string).
    StarShell,
    /// The gunners answer a gun order: "Firing at will" / "Holding fire" (deck gun or
    /// flak; the watch officer's voice lines).
    GunMode {
        /// The deck gun (else the flak).
        deck: bool,
        /// Firing at will (else holding fire).
        fire: bool,
    },
    /// "We're in shallow waters, sir!": the boat touched the sea floor (the navigator's
    /// voice line; the data has no line for touching the bottom).
    ShallowWaters,
    /// "Depth under keel is N meters": asked for, or little water under a submerged boat.
    DepthUnderKeel(u32),
    /// "The weather is improving!" / "The weather is changing for the worse!" (the
    /// navigator, at a weather change; `worse`).
    WeatherChange {
        /// Worse (else better).
        worse: bool,
    },
    /// The weather summary after a change (the data's string 4128 with the set's level
    /// names; text only): fog, clouds and precipitation levels, wind (m/s) and heading.
    WeatherSummary {
        /// `Fog` 0..3.
        fog: u8,
        /// `Clouds` 0..2.
        clouds: u8,
        /// `Precip` 0..2.
        precip: u8,
        /// Wind speed, whole m/s.
        wind: u32,
        /// Wind heading, whole degrees.
        heading: u32,
    },
    /// The splashes of a hedgehog salvo seen or heard near the boat (no data string).
    Hedgehog,
    /// "<system> damaged/destroyed, sir!"
    System {
        /// The system.
        system: BoatSystem,
        /// Destroyed rather than damaged.
        destroyed: bool,
    },
    /// "We are closing to critical depth, sir!"
    CriticalDepth,
    /// "We are diving too deep, sir!": below crush depth.
    TooDeep,
    /// "Battery down to NN%, sir!"
    BatteryLow(u32),
    /// "Batteries empty, sir!"
    BatteryEmpty,
    /// "Diesel fuel reserve down to NN%, sir!", with "Range: NNNN nm" at the current
    /// speed when the captain asked (`range_nm`).
    Fuel {
        /// Fuel left, percent.
        percent: u32,
        /// Range left at the current speed (nautical miles), when asked.
        range_nm: Option<u32>,
    },
    /// "We're out of diesel fuel sir!"
    FuelEmpty,
    /// "Oxygen down to NN%, sir!" (`supplies::Atmosphere::reserve`).
    OxygenLow(u32),
    /// "We're out of oxygen! We must surface, sir!"
    OxygenOut,
    /// "Oxygen reserve NN%, sir!" (asked).
    OxygenReserve(u32),
    /// "Compressed air down to NN%, sir!"
    AirLow(u32),
    /// "We're out of compressed air, sir!"
    AirEmpty,
    /// "Compressed air reserve NN%, sir!" (asked).
    AirReserve(u32),
    // Not said by an officer.
    /// "U-Boat destroyed."
    BoatDestroyed,
    /// A refused crew order.
    Refusal(CrewRefusal),
}

/// One part of an utterance.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Part {
    /// A phrase (the file name part after the mood letter).
    Phrase(&'static str),
    /// A number read digit by digit with an optional phrase before (`Bearing`) and after
    /// (`degrees`); dropped as a whole if the speaker has no digit files.
    Number {
        /// Phrase before.
        label: Option<&'static str>,
        /// The digits as spoken (zero-padded where the log pads them).
        digits: String,
        /// Phrase after.
        unit: Option<&'static str>,
    },
}

/// What an officer says for a report.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Utterance {
    /// Who.
    pub role: Role,
    /// The parts in order.
    pub parts: Vec<Part>,
}

impl Utterance {
    /// The first phrase (the one that names the message), if any.
    pub fn first_phrase(&self) -> Option<&'static str> {
        self.parts.iter().find_map(|p| match p {
            Part::Phrase(s) => Some(*s),
            Part::Number { label, .. } => *label,
        })
    }
}

fn range_phrase(r: RangeClass) -> &'static str {
    match r {
        RangeClass::Short => "Short_range",
        RangeClass::Medium => "Medium_range",
        RangeClass::Long => "Long_range",
    }
}

fn number(
    label: Option<&'static str>,
    value: u32,
    width: usize,
    unit: Option<&'static str>,
) -> Part {
    Part::Number {
        label,
        digits: format!("{value:0width$}"),
        unit,
    }
}

const TUBE_FIRING: [&str; 6] = [
    "Firing_tube_1",
    "Firing_tube_2",
    "Firing_tube_3",
    "Firing_tube_4",
    "Firing_tube_5",
    "Firing_tube_6",
];
const TUBE_READY: [&str; 6] = [
    "Tube_1_ready_sir",
    "Tube_2_ready_sir",
    "Tube_3_ready_sir",
    "Tube_4_ready_sir",
    "Tube_5_ready_sir",
    "Tube_6_ready_sir",
];

/// The officer and phrase of a system report, if the data has a phrase.
fn system_phrase(system: BoatSystem, destroyed: bool) -> Option<(Role, &'static str)> {
    use BoatSystem as S;
    use Role::{ChiefEngineer as Ce, SoundMan as So, WeaponsOfficer as We};
    Some(match (system, destroyed) {
        (S::Batteries, false) => (Ce, "Batteries_damaged"),
        (S::Batteries, true) => (Ce, "Batteries_destroyed"),
        (S::Diesels, true) => (Ce, "Diesel_engines_destroyed"),
        (S::ElectricMotors, true) => (Ce, "Electric_engines_destroyed"),
        (S::Pumps, false) => (Ce, "Pumps_damaged"),
        (S::Pumps, true) => (Ce, "Pumps_destroyed"),
        (S::BowPlanes, false) => (Ce, "Bow_planes_damaged"),
        (S::SternPlanes, false) => (Ce, "Stern_planes_damaged"),
        (S::BowPlanes | S::SternPlanes, true) => (Ce, "Dive_planes_destroyed"),
        (S::Rudder, false) => (Ce, "Rudder_damaged"),
        (S::Rudder, true) => (Ce, "Rudder_destroyed"),
        (S::Propellers, false) => (Ce, "Propeller_damaged"),
        (S::Propellers, true) => (Ce, "Propeller_destroyed"),
        (S::Hydrophone, false) => (So, "Hydrophones_damaged"),
        (S::Hydrophone, true) => (So, "Hydrophones_destroyed"),
        (S::BowTubes, false) => (We, "Bow_tubes_damaged_sir"),
        (S::BowTubes, true) => (We, "Bow_tubes_destroyed_sir"),
        (S::SternTubes, false) => (We, "Stern_tubes_damaged_sir"),
        (S::SternTubes, true) => (We, "Stern_tubes_destroyed_sir"),
        _ => return None,
    })
}

/// What became of a piece of equipment, for its voice line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EquipmentState {
    Damaged,
    Destroyed,
    Repaired,
}

/// The officer and voice line for a piece of equipment by damage slot (named `451 + slot`
/// in the menu strings): the data's lines for the system (`…_damaged`, `…_destroyed`, and
/// `…_repaired`, `…_ready` or `…_intact` when it works again). `None` where the data has
/// none (the radio antenna's own, the active sonar, unnamed tubes).
fn equipment_phrase(slot: u16, state: EquipmentState) -> Option<(Role, &'static str)> {
    use EquipmentState::{Damaged as D, Destroyed as X, Repaired as R};
    use Role::{ChiefEngineer as Ce, RadioMan as Ra, SoundMan as So, WeaponsOfficer as We};
    let pick = |d, x, r| match state {
        D => d,
        X => x,
        R => r,
    };
    Some(match slot {
        0 => (
            We,
            pick(
                "Attack_periscope_damaged_sir",
                "Attack_periscope_destroyed_sir",
                "Attack_periscope_ready_sir",
            ),
        ),
        1 => (
            We,
            pick(
                "Observation_periscope_damaged_sir",
                "Observation_periscope_destroyed_sir",
                "Observation_periscope_ready_sir",
            ),
        ),
        2 | 5 => (
            Ra,
            pick(
                "Radio_damaged_sir",
                "Radio_destroyed_sir",
                "Radio_repaired_sir",
            ),
        ),
        3 | 6 => (
            Ra,
            pick(
                "Radar_damaged_sir",
                "Radar_destroyed_sir",
                "Radar_repaired_sir",
            ),
        ),
        4 => (
            So,
            pick(
                "Hydrophones_damaged",
                "Hydrophones_destroyed",
                "Hydrophones_repaired",
            ),
        ),
        7 => (Ce, pick("Pumps_damaged", "Pumps_destroyed", "Pumps_intact")),
        8 => (
            Ce,
            pick(
                "Fuel_Tanks_damaged",
                "Fuel_Tanks_heavily_damaged",
                "Fuel_Tanks_intact",
            ),
        ),
        9 => (
            Ce,
            pick(
                "Starboard_Diesel_engine_damaged",
                "Starboard_Diesel_engine_destroyed",
                "Diesel_engines_ready",
            ),
        ),
        10 => (
            Ce,
            pick(
                "Port_Diesel_engine_damaged",
                "Port_Diesel_engine_destroyed",
                "Diesel_engines_ready",
            ),
        ),
        11 | 30 => (
            Ce,
            pick(
                "Starboard_Electric_engine_damaged",
                "Starboard_Electric_engine_destroyed",
                "Electric_engines_ready",
            ),
        ),
        12 | 31 => (
            Ce,
            pick(
                "Port_Electric_engine_damaged",
                "Port_Electric_engine_destroyed",
                "Electric_engines_ready",
            ),
        ),
        13 => (
            Ce,
            pick(
                "Compressor_damaged",
                "Compressor_destroyed",
                "Compressor_intact",
            ),
        ),
        14 | 35..=38 => (
            We,
            pick(
                "Bow_tubes_damaged_sir",
                "Bow_tubes_destroyed_sir",
                "Bow_tubes_ready_sir",
            ),
        ),
        15 => (
            Ce,
            pick(
                "Bow_planes_damaged",
                "Dive_planes_destroyed",
                "Dive_planes_intact",
            ),
        ),
        16 | 17 => (
            Ce,
            pick(
                "Batteries_damaged",
                "Batteries_destroyed",
                "Batteries_intact",
            ),
        ),
        18 => (
            We,
            pick(
                "Stern_tube_damaged_sir",
                "Stern_tube_destroyed_sir",
                "Stern_tube_ready_sir",
            ),
        ),
        19 => (
            Ce,
            pick(
                "Stern_planes_damaged",
                "Dive_planes_destroyed",
                "Dive_planes_intact",
            ),
        ),
        20 | 21 => (
            Ce,
            pick("Rudder_damaged", "Rudder_destroyed", "Rudder_intact"),
        ),
        22 | 23 => (
            Ce,
            pick(
                "Propeller_damaged",
                "Propeller_destroyed",
                "Propeller_ready",
            ),
        ),
        24 => (
            We,
            pick(
                "Deck_gun_damaged_sir",
                "Deck_gun_destroyed_sir",
                "Deck_gun_ready_sir",
            ),
        ),
        25 => (
            Ce,
            pick("Snorkel_damaged", "Snorkel_destroyed", "Snorkel_intact"),
        ),
        26..=28 => (
            We,
            pick(
                "Flak_gun_damaged_sir",
                "Flak_gun_destroyed_sir",
                "Flak_gun_ready_sir",
            ),
        ),
        _ => return None,
    })
}

/// The voice line of a crew refusal the data has one for (the watch officer's rough-sea
/// lines).
fn refusal_phrase(r: CrewRefusal) -> Option<(Role, &'static str)> {
    match r {
        CrewRefusal::DeckGunRoughSea => Some((
            Role::WatchOfficer,
            "Cannot_man_the_deck_gun_Sea_is_too_rough_sir",
        )),
        CrewRefusal::FlakRoughSea => Some((
            Role::WatchOfficer,
            "Cannot_man_the_flak_gun_Sea_is_too_rough_sir",
        )),
        // The weapons officer's clip of the line (its text is 4510; 4527 is shown, the
        // owner, 2026-12-13, screenshot).
        CrewRefusal::TooDeepToLaunch => {
            Some((Role::WeaponsOfficer, "We_are_too_deep_to_launch_sir"))
        }
        _ => None,
    }
}

/// Who reports a refusal: the voiced ones' speaker; the guns' crew reports by the weapons
/// officer (the owner, 2026-12-13, screenshot: "WE: Flak Gun not active, sir!"); the helm
/// refusal has no speaker (observed: "No officer at helms station!" without a prefix).
fn refusal_role(r: CrewRefusal) -> Option<Role> {
    match r {
        CrewRefusal::DeckGunNotCrewed | CrewRefusal::FlakNotActive => Some(Role::WeaponsOfficer),
        _ => refusal_phrase(r).map(|(role, _)| role),
    }
}

/// The rudder angle (degrees) at or beyond which an order is "hard over".
fn is_hard_over(degrees: i32) -> bool {
    f64::from(degrees.unsigned_abs()) >= crate::controls::HARD_RUDDER_DEG - 0.5
}

/// The name of a boat damage zone by index (`damage::BOAT_COMPARTMENTS`).
/// The name of the equipment in damage slot `slot` (`451 + slot`).
fn equipment_name(m: &Messages, slot: u16) -> String {
    m.text(
        crate::messages::id::EQUIPMENT_NAMES + u32::from(slot),
        "Equipment",
    )
    .to_string()
}

fn zone_name(m: &Messages, index: u8) -> String {
    opensh_sim::damage::BOAT_COMPARTMENTS
        .get(usize::from(index))
        .map_or_else(|| format!("compartment {index}"), |z| m.zone(z.name))
}

/// A whole compass bearing in degrees from radians (360 reads as 0).
pub fn whole_degrees(radians: f64) -> u32 {
    radians.to_degrees().rem_euclid(360.0).round() as u32 % 360
}

/// The report for a depth order: surface, periscope depth, snorkel depth or a new depth.
///
/// "Periscope depth" only for the periscope-depth order itself, which orders exactly the
/// boat's `PeriscopeDepth`; a depth clicked on the dial near it (11.6, 12.4 m) is repeated
/// as a depth in metres (the owner, 2026-12-13, `notes/observed/handling/dive-sequence.md`).
pub fn depth_order(ordered: f64, p: &PlayerView) -> Report {
    const EPSILON: f64 = 0.5;
    /// The periscope-depth key orders the data's value exactly (`controls`).
    const EXACT: f64 = 1e-6;
    let periscope = crate::session::periscope_depth(p);
    if ordered <= EPSILON {
        Report::Surface
    } else if (ordered - periscope).abs() <= EXACT {
        Report::PeriscopeDepth
    } else if p.depths.snorkel > 0.0 && (ordered - p.depths.snorkel).abs() <= EPSILON {
        Report::SnorkelDepth
    } else {
        Report::NewDepth(ordered.round().max(0.0) as u32)
    }
}

/// Knots per m/s.
const KNOTS_PER_MS: f64 = 3600.0 / 1852.0;

/// The log text of a cancelled periscope order (our own words: the data has no string for
/// it). A speed limit is named in knots, so the player knows how slow to go.
fn periscope_stopped(scope: Scope, reason: StopReason, refused: bool) -> String {
    let name = match scope {
        Scope::Attack => "attack periscope",
        Scope::Observation => "observation periscope",
    };
    let action = if refused {
        format!("Cannot raise the {name}")
    } else {
        format!("Lowering the {name}")
    };
    match reason {
        StopReason::TooFast { limit } => {
            let knots = (limit * KNOTS_PER_MS * 10.0).round() / 10.0;
            format!("{action}, we are too fast, sir! Slow to {knots} knots or less.")
        }
        StopReason::Diving => format!("{action}, we are diving, sir!"),
        StopReason::Damaged => format!("{action}, it is out of action, sir!"),
    }
}

impl Report {
    /// The officer who says it (`None`: a message of the game, not of the crew).
    pub fn role(&self) -> Option<Role> {
        use Role::*;
        Some(match self {
            Self::Telegraph(_)
            | Self::SetSpeed(_)
            | Self::CrashDive
            | Self::BlowBallast
            | Self::NewCourse(_)
            | Self::Rudder(_)
            | Self::NewDepth(_)
            | Self::PeriscopeDepth
            | Self::SnorkelDepth
            | Self::Surface
            | Self::Snorkel(_)
            | Self::CurrentDepth(_)
            | Self::RigSilent
            | Self::SecureSilent
            | Self::HullDamaged
            | Self::TakingDamage
            | Self::Flooding(_)
            | Self::FloodingIn(_)
            | Self::CompartmentDestroyed(_)
            | Self::CriticalDepth
            | Self::TooDeep
            | Self::BatteryLow(_)
            | Self::BatteryEmpty
            | Self::Fuel { .. }
            | Self::FuelEmpty
            | Self::OxygenLow(_)
            | Self::OxygenOut
            | Self::OxygenReserve(_)
            | Self::AirLow(_)
            | Self::AirEmpty
            | Self::AirReserve(_) => ChiefEngineer,
            Self::Equipment { slot, destroyed } => {
                let state = if *destroyed {
                    EquipmentState::Destroyed
                } else {
                    EquipmentState::Damaged
                };
                return Some(equipment_phrase(*slot, state).map_or(ChiefEngineer, |(r, _)| r));
            }
            Self::EquipmentRepaired(slot) => {
                return Some(
                    equipment_phrase(*slot, EquipmentState::Repaired)
                        .map_or(ChiefEngineer, |(r, _)| r),
                );
            }
            // The data gives the line to the weapons officer.
            Self::FloodingUncontrolled => WeaponsOfficer,
            Self::FiringTube(_)
            | Self::TorpedoRunning
            | Self::TorpedoImpact
            | Self::TorpedoDud
            | Self::TorpedoMissed
            | Self::TorpedoPremature
            | Self::TorpedoUnderKeel
            | Self::TorpedoCircling
            | Self::TubeReady(_)
            | Self::MineHit
            | Self::NetCaught
            | Self::Ramming
            | Self::SpottedUs
            | Self::TransferNotPossible
            | Self::UnderAttack => WeaponsOfficer,
            Self::Spotted { .. }
            | Self::AircraftAttacking
            | Self::AircraftShotDown
            | Self::DeckClearing(_)
            | Self::DeckWork(_)
            | Self::HomingTorpedoDropped
            | Self::DiveWait { .. }
            | Self::PeriscopeStopped { .. }
            | Self::StarShell
            | Self::GunMode { .. }
            | Self::Survivors
            | Self::SmokeOnHorizon => WatchOfficer,
            Self::ShallowWaters
            | Self::DepthUnderKeel(_)
            | Self::UnitDestroyed(_)
            | Self::WeatherChange { .. }
            | Self::WeatherSummary { .. } => Navigator,
            Self::ShipSinking
            | Self::SoundContact(_)
            | Self::SonarEcho { .. }
            | Self::Pinging
            | Self::DepthCharges
            | Self::Hedgehog
            | Self::IncomingTorpedo
            | Self::EnemyEngaging => SoundMan,
            Self::System { system, destroyed } => {
                return Some(system_phrase(*system, *destroyed).map_or(ChiefEngineer, |(r, _)| r));
            }
            Self::RadarContact { .. } | Self::RadarSignals { .. } => RadioMan,
            Self::DeployingDecoys | Self::DecoysNotAvailable => ChiefEngineer,
            Self::Refusal(r) => return refusal_role(*r),
            Self::BoatDestroyed => return None,
        })
    }

    /// True for an echo of the captain's order.
    pub fn is_order(&self) -> bool {
        matches!(
            self,
            Self::Telegraph(_)
                | Self::SetSpeed(_)
                | Self::CrashDive
                | Self::BlowBallast
                | Self::NewCourse(_)
                | Self::Rudder(_)
                | Self::NewDepth(_)
                | Self::PeriscopeDepth
                | Self::SnorkelDepth
                | Self::Surface
                | Self::Snorkel(_)
                | Self::RigSilent
                | Self::SecureSilent
        )
    }

    /// True for reports said under attack (they pick the pressed mood).
    pub fn is_alarm(&self) -> bool {
        matches!(
            self,
            Self::HullDamaged
                | Self::TakingDamage
                | Self::DepthCharges
                | Self::Flooding(_)
                | Self::FloodingIn(_)
                | Self::CriticalDepth
                | Self::TooDeep
                | Self::CrashDive
                | Self::BlowBallast
                | Self::System { .. }
                | Self::Ramming
                | Self::MineHit
                | Self::NetCaught
                | Self::UnderAttack
                | Self::IncomingTorpedo
                | Self::EnemyEngaging
                | Self::AircraftAttacking
                | Self::FloodingUncontrolled
                | Self::TorpedoCircling
                | Self::Hedgehog
                | Self::Equipment { .. }
        )
    }

    /// The same report is not repeated within this many seconds (situation reports that
    /// would otherwise come with every shot or ping wait longer; our choice).
    pub fn repeat_seconds(&self) -> u64 {
        match self {
            Self::EnemyEngaging | Self::UnderAttack | Self::SpottedUs | Self::Pinging => 60,
            // The receiver reports each rise; a minute between (`sensors::warning`).
            Self::RadarSignals { .. } => 60,
            Self::StarShell | Self::Hedgehog | Self::FloodingUncontrolled => 30,
            _ => 10,
        }
    }

    /// The log line: the data's text (or its fallback) with the officer's code.
    pub fn text(&self, m: &Messages) -> String {
        let body = self.body(m);
        match self.role() {
            Some(r) => format!("{}: {}", r.log_code(), body.trim_end()),
            None => body.trim_end().to_string(),
        }
    }

    /// The text without the officer's code.
    fn body(&self, m: &Messages) -> String {
        let bearing = |b: u32| format!("{:03}", b % 360);
        match *self {
            Self::Telegraph(t) => {
                let (id, fallback) = match t {
                    EngineOrder::Stop => (id::ALL_STOP, "All stop"),
                    EngineOrder::Slow => (id::ALL_STOP + 1, "Ahead slow"),
                    EngineOrder::OneThird => (id::ALL_STOP + 2, "Ahead one third"),
                    EngineOrder::Standard => (id::ALL_STOP + 3, "Ahead standard"),
                    EngineOrder::Full => (id::ALL_STOP + 4, "Ahead full"),
                    EngineOrder::Flank => (id::ALL_STOP + 5, "Ahead flank"),
                    EngineOrder::SlowAstern => (id::BACK_SLOW, "Back slow"),
                    EngineOrder::HalfAstern => (id::BACK_SLOW + 1, "Back standard"),
                    EngineOrder::FullAstern => (id::BACK_SLOW + 2, "Back full"),
                };
                m.text(id, fallback).into()
            }
            Self::SetSpeed(kn) => {
                m.line(text::SET_SPEED, "Set speed %.0f knots!", &[&kn.to_string()])
            }
            Self::CrashDive => m.text(id::CRASH_DIVE, "Crash dive").into(),
            Self::BlowBallast => m.text(id::BLOW_BALLAST, "Blow ballast").into(),
            Self::NewCourse(c) => {
                m.line(id::NEW_COURSE, "New course %03.0f degrees!", &[&bearing(c)])
            }
            Self::Rudder(d) if is_hard_over(d) => {
                if d < 0 {
                    m.text(text::HARD_TO_PORT, "Hard to port").into()
                } else {
                    m.text(text::HARD_TO_PORT + 1, "Hard to starboard").into()
                }
            }
            Self::Rudder(0) => m.text(text::HARD_TO_PORT + 2, "Rudder amidships").into(),
            Self::Rudder(d) => {
                let n = format!("{:02}", d.unsigned_abs());
                if d < 0 {
                    m.line(text::RUDDER_PORT, "Rudder %02.0f degrees to port!", &[&n])
                } else {
                    m.line(
                        text::RUDDER_PORT + 1,
                        "Rudder %02.0f degrees to starboard!",
                        &[&n],
                    )
                }
            }
            Self::NewDepth(d) => m.line(id::NEW_DEPTH, "New depth %.0f meters!", &[&d.to_string()]),
            Self::PeriscopeDepth => m.text(id::PERISCOPE_DEPTH, "Periscope depth").into(),
            Self::SnorkelDepth => m.text(text::SNORKEL_DEPTH, "Snorkel depth").into(),
            Self::Surface => m.text(id::SURFACE, "Surface the boat").into(),
            Self::Snorkel(true) => m.text(text::RAISING_SNORKEL, "Rising snorkel!").into(),
            Self::Snorkel(false) => m
                .text(text::RAISING_SNORKEL + 1, "Lowering snorkel!")
                .into(),
            Self::CurrentDepth(d) => m.line(
                id::CURRENT_DEPTH,
                "Current depth %.0f meters",
                &[&d.to_string()],
            ),
            Self::RigSilent => m.text(id::RIG_SILENT, "Rig for silent running").into(),
            Self::SecureSilent => m
                .text(id::SECURE_SILENT, "Secure from silent running")
                .into(),
            Self::FiringTube(t) => m.line(
                id::FIRING_TUBE,
                "Firing tube %d, sir!",
                &[&(u32::from(t) + 1).to_string()],
            ),
            Self::TorpedoRunning => m
                .text(text::TORPEDO_IN_WATER, "Torpedo in the water")
                .into(),
            Self::TorpedoImpact => m.text(id::TORPEDO_IMPACT, "Torpedo Impact!").into(),
            Self::TorpedoDud => m.text(id::TORPEDO_DUD, "Torpedo is a dud, sir!").into(),
            Self::TorpedoMissed => m.text(id::TORPEDO_MISSED, "Torpedo missed, sir!").into(),
            // Our texts: the data has no lines for these.
            Self::TorpedoPremature => "Torpedo detonated prematurely, sir!".into(),
            Self::TorpedoUnderKeel => "Detonation under the keel!".into(),
            Self::TorpedoCircling => "Torpedo running in circles, sir!".into(),
            Self::MineHit => "We've hit a mine, sir!".into(),
            Self::NetCaught => "We're caught in an anti-submarine net, sir!".into(),
            Self::Survivors => "Survivors in the water, sir!".into(),
            Self::StarShell => "Star shell, sir!".into(),
            Self::GunMode { deck, fire } => {
                use crate::messages::id as mid;
                let (sid, fallback) = match (deck, fire) {
                    (true, true) => (mid::DECK_FIRING_AT_WILL, "Firing at will"),
                    (true, false) => (mid::DECK_HOLDING_FIRE, "Holding fire"),
                    (false, true) => (mid::FLAK_FIRING_AT_WILL, "Firing at will"),
                    (false, false) => (mid::FLAK_HOLDING_FIRE, "Holding fire"),
                };
                m.text(sid, fallback).into()
            }
            Self::ShallowWaters => m
                .text(
                    crate::seabed::SHALLOW_WATERS,
                    "We've touched the bottom, sir!",
                )
                .into(),
            Self::DepthUnderKeel(d) => m.line(
                crate::messages::id::DEPTH_UNDER_KEEL,
                "Depth under keel is %d meters, sir!",
                &[&d.to_string()],
            ),
            Self::Hedgehog => "Splashes close by, sir! Hedgehog!".into(),
            Self::WeatherChange { worse: false } => m
                .text(text::WEATHER_IMPROVING, "The weather is improving!")
                .into(),
            Self::WeatherChange { worse: true } => m
                .text(
                    text::WEATHER_IMPROVING + 1,
                    "The weather is changing for the worse!",
                )
                .into(),
            Self::WeatherSummary {
                fog,
                clouds,
                precip,
                wind,
                heading,
            } => m.weather_summary(fog, clouds, precip, wind, heading),
            Self::Equipment { slot, destroyed } => {
                let (template, fallback) = if destroyed {
                    (id::NAMED_DESTROYED, "%s destroyed, sir!")
                } else {
                    (id::NAMED_DAMAGED, "%s damaged, sir!")
                };
                m.line(template, fallback, &[&equipment_name(m, slot)])
            }
            Self::EquipmentRepaired(slot) => m.line(
                id::NAMED_REPAIRED,
                "%s repaired, sir!",
                &[&equipment_name(m, slot)],
            ),
            Self::FloodingUncontrolled => m
                .text(id::FLOODING_UNCONTROLLED, "We cannot stop the flooding!!!")
                .into(),
            Self::TubeReady(t) => m.line(
                id::TUBE_READY,
                "Tube %d ready, sir!",
                &[&(u32::from(t) + 1).to_string()],
            ),
            Self::Spotted {
                kind,
                bearing: b,
                range,
            } => {
                let (id, fallback) = match kind {
                    Sighting::Ship => (
                        id::SHIP_SPOTTED,
                        "Ship spotted, sir! Bearing %03d! %s range!",
                    ),
                    Sighting::Submarine => (
                        id::SUBMARINE_SPOTTED,
                        "Submarine spotted, sir! Bearing %03d! %s range!",
                    ),
                    Sighting::Aircraft => (
                        id::AIRCRAFT_SPOTTED,
                        "Aircraft spotted, sir! Bearing %03d! %s range!",
                    ),
                };
                m.line(id, fallback, &[&bearing(b), m.range_class_word(range)])
            }
            Self::AircraftAttacking => m
                .text(id::AIRCRAFT_ATTACKING, "Enemy aircraft engaging us, sir!")
                .into(),
            // fallback: the data has no report for an aircraft shot down.
            Self::AircraftShotDown => "Aircraft shot down, sir!".into(),
            // fallback: the data has no report for clearing the deck before a dive.
            Self::DeckClearing(s) => {
                format!("Clear the deck! Gun crews below, diving in {s} seconds!")
            }
            Self::DeckWork(w) => {
                let (line, fallback) = match w {
                    DeckWork::Reloading => (id::DECK_RELOADING, "Reloading external torpedoes."),
                    DeckWork::Reloaded => (id::DECK_RELOADED, "External torpedoes reloaded."),
                    DeckWork::BadWeather => (
                        id::DECK_BAD_WEATHER,
                        "Bad weather. Cannot reload external torpedoes.",
                    ),
                    DeckWork::CanDive => (id::DECK_CAN_DIVE, "We can dive now."),
                };
                m.text(line, fallback).into()
            }
            // fallback: the data has no line for an aircraft's homing torpedo.
            Self::HomingTorpedoDropped => "Enemy aircraft dropped a homing torpedo, sir!".into(),
            Self::TransferNotPossible => m
                .text(id::TRANSFER_NOT_POSSIBLE, "Transfer not possible!")
                .into(),
            Self::DiveWait { minutes, alarm } => {
                let (line, fallback) = if alarm {
                    (
                        id::DIVE_WAIT_ALARM,
                        "Alaaaarm! We must wait %2.0f minutes to dive.",
                    )
                } else {
                    (id::DIVE_WAIT, "We must wait %2.0f minutes to dive.")
                };
                m.line(line, fallback, &[&minutes.to_string()])
            }
            Self::PeriscopeStopped {
                scope,
                reason,
                refused,
            } => periscope_stopped(scope, reason, refused),
            // fallback: the data has no "ship sinking" string (the voice line exists).
            Self::ShipSinking => "Ship sinking, sir!".into(),
            Self::UnitDestroyed(a) => {
                let (k, fallback) = match a {
                    Allegiance::Enemy => (0, "Enemy Unit Destroyed"),
                    Allegiance::Friendly => (1, "Friendly Unit Destroyed"),
                    Allegiance::Neutral => (2, "Neutral Unit Destroyed"),
                };
                m.text(id::UNIT_DESTROYED + k, fallback).into()
            }
            Self::SoundContact(c) => m.sound_contact(&c),
            // fallback: the data has no sonar echo report.
            Self::SonarEcho { bearing: b, range } => {
                format!("Sonar echo! Bearing {}, range {range} meters!", bearing(b))
            }
            Self::Pinging => m.text(id::PINGING, "Enemy is pinging us, sir!").into(),
            Self::RadarContact { bearing: b, range } => m.line(
                id::RADAR_CONTACT,
                "Radar contact, sir! Bearing %03d! %s range!",
                &[&bearing(b), m.range_class_word(range)],
            ),
            Self::RadarSignals { stronger: false } => {
                m.text(id::RADAR_SIGNALS, "Detecting radar signals!").into()
            }
            // fallback: the data has no "growing stronger" string.
            Self::RadarSignals { stronger: true } => format!(
                "{} Growing stronger!",
                m.text(id::RADAR_SIGNALS, "Detecting radar signals!")
                    .trim_end()
            ),
            Self::DeployingDecoys => m.text(id::DEPLOYING_DECOYS, "Deploying decoys!").into(),
            Self::DecoysNotAvailable => m
                .text(id::DECOYS_NOT_AVAILABLE, "Decoys not available!")
                .into(),
            Self::DepthCharges => m
                .text(id::DEPTH_CHARGES, "Depth charges in the water, sir!")
                .into(),
            Self::EnemyEngaging => m
                .text(text::ENEMY_ENGAGING, "Enemy ship engaging us, sir!")
                .into(),
            Self::Ramming => m
                .text(text::RAMMING, "Enemy ship is ramming us, sir!")
                .into(),
            Self::SpottedUs => m.text(text::SPOTTED_US, "We've been spotted, sir!").into(),
            Self::UnderAttack => m
                .text(text::UNDER_ATTACK, "We're under attack, sir!")
                .into(),
            // fallback: the data has no string for the mod-added lines.
            Self::IncomingTorpedo => "Incoming torpedo, sir!".into(),
            Self::SmokeOnHorizon => "Smoke on the horizon, sir!".into(),
            Self::HullDamaged => m.text(id::HULL_DAMAGED, "Hull damaged, sir!").into(),
            Self::TakingDamage => m
                .text(id::TAKING_DAMAGE, "We're taking damage, sir!")
                .into(),
            Self::Flooding(level) => {
                let slot = level.min(2);
                let fallback = [
                    "We have flooding, sir!",
                    "We have heavy flooding, sir!",
                    "We have critical flooding, sir!",
                ][usize::from(slot)];
                m.text(id::FLOODING + u32::from(slot), fallback).into()
            }
            // The location's name (`636 + id`) where the hull compartment has one, so the
            // leak and the flooding level of one place read the same (and are said once).
            Self::FloodingIn(z) => {
                let name = opensh_sim::damage::equipment::location_of_hull(usize::from(z))
                    .map_or_else(|| zone_name(m, z), |c| m.compartment(c).to_string());
                m.line(id::FLOODING_IN, "Flooding in %s, sir!", &[&name])
            }
            Self::CompartmentDestroyed(z) => m.line(
                id::NAMED_DESTROYED,
                "%s destroyed, sir!",
                &[&zone_name(m, z)],
            ),
            Self::System { system, destroyed } => {
                let (template, fallback) = if destroyed {
                    (id::NAMED_DESTROYED, "%s destroyed, sir!")
                } else {
                    (id::NAMED_DAMAGED, "%s damaged, sir!")
                };
                m.line(template, fallback, &[m.system(system)])
            }
            Self::CriticalDepth => m
                .text(id::CRITICAL_DEPTH, "We are closing to critical depth, sir!")
                .into(),
            Self::TooDeep => m
                .text(text::TOO_DEEP, "We are diving too deep, sir!")
                .into(),
            Self::BatteryLow(p) => m.line(
                text::BATTERY_DOWN,
                "Battery down to %d%%, sir!",
                &[&p.to_string()],
            ),
            Self::BatteryEmpty => m
                .text(text::BATTERY_DOWN + 1, "Batteries empty, sir!")
                .into(),
            Self::Fuel { percent, range_nm } => {
                let mut line = m.line(
                    text::FUEL_DOWN,
                    "Diesel fuel reserve down to %d%%, sir!",
                    &[&percent.to_string()],
                );
                if let Some(nm) = range_nm {
                    line = format!(
                        "{} {} {nm} nm",
                        line.trim_end(),
                        m.text(text::RANGE, "Range:").trim()
                    );
                }
                line
            }
            Self::FuelEmpty => m
                .text(text::FUEL_DOWN + 1, "We're out of diesel fuel sir!")
                .into(),
            Self::OxygenLow(p) => m.line(
                text::OXYGEN_DOWN,
                "Oxygen down to %d%%, sir!",
                &[&p.to_string()],
            ),
            Self::OxygenOut => m
                .text(
                    text::OXYGEN_DOWN + 1,
                    "We're out of oxygen! We must surface, sir!",
                )
                .into(),
            Self::OxygenReserve(p) => m.line(
                text::OXYGEN_RESERVE,
                "Oxygen reserve %d%%, sir!",
                &[&p.to_string()],
            ),
            Self::AirLow(p) => m.line(
                text::AIR_DOWN,
                "Compressed air down to %d%%, sir!",
                &[&p.to_string()],
            ),
            Self::AirEmpty => m
                .text(text::AIR_DOWN + 1, "We're out of compressed air, sir!")
                .into(),
            Self::AirReserve(p) => m.line(
                text::OXYGEN_RESERVE + 1,
                "Compressed air reserve %d%%, sir!",
                &[&p.to_string()],
            ),
            Self::BoatDestroyed => m.text(id::BOAT_DESTROYED, "U-Boat destroyed.").into(),
            Self::Refusal(r) => m.refusal(r),
        }
    }

    /// The voice form, or `None` if the data has no voice line for it.
    pub fn utterance(&self) -> Option<Utterance> {
        use Part::Phrase as P;
        let role = self.role()?;
        let parts = match *self {
            Self::Telegraph(t) => vec![P(match t {
                EngineOrder::Stop => "All_Stop",
                EngineOrder::Slow => "Ahead_Slow",
                EngineOrder::OneThird => "Ahead_One_Third",
                EngineOrder::Standard => "Ahead_Standard",
                EngineOrder::Full => "Ahead_Full",
                EngineOrder::Flank => "Ahead_Flank",
                EngineOrder::SlowAstern => "Back_Slow",
                EngineOrder::HalfAstern => "Back_Standard",
                EngineOrder::FullAstern => "Back_Full",
            })],
            // No phrase for these orders: the plain acknowledgement.
            Self::SetSpeed(_) | Self::Snorkel(_) | Self::SecureSilent | Self::Rudder(0) => {
                vec![P("Yes_Sir")]
            }
            Self::CrashDive => vec![P("Crash_dive")],
            Self::BlowBallast => vec![P("Blow_ballast")],
            Self::NewCourse(deg) => {
                vec![P("New_course"), number(None, deg % 360, 3, Some("degrees"))]
            }
            Self::Rudder(d) if is_hard_over(d) => vec![P(if d < 0 {
                "Hard_to_port"
            } else {
                "Hard_to_starboard"
            })],
            Self::Rudder(d) => vec![number(
                Some("Rudder"),
                d.unsigned_abs(),
                2,
                Some(if d < 0 {
                    "degrees_to_port"
                } else {
                    "degrees_to_starboard"
                }),
            )],
            Self::NewDepth(m) => vec![P("New_depth"), number(None, m, 1, Some("meters"))],
            Self::PeriscopeDepth => vec![P("Periscope_depth")],
            Self::SnorkelDepth => vec![P("Snorkel_depth")],
            Self::Surface => vec![P("Surface_the_boat")],
            Self::CurrentDepth(m) => {
                vec![P("Current_depth"), number(None, m, 1, Some("meters"))]
            }
            Self::RigSilent => vec![P("Rig_for_silent_running")],
            Self::FiringTube(t) => vec![P(TUBE_FIRING.get(usize::from(t))?)],
            Self::TorpedoRunning => vec![P("Torpedo_in_the_water")],
            Self::TorpedoImpact => vec![P("Torpedo_impact")],
            Self::TorpedoDud => vec![P("Torpedo_is_a_dud_sir")],
            Self::TorpedoMissed => vec![P("Torpedo_missed_sir")],
            Self::TubeReady(t) => vec![P(TUBE_READY.get(usize::from(t))?)],
            Self::Spotted {
                kind,
                bearing,
                range,
            } => vec![
                P(match kind {
                    Sighting::Ship => "Ship_spotted",
                    Sighting::Aircraft => "Aircraft_spotted",
                    // No submarine phrase.
                    Sighting::Submarine => return None,
                }),
                number(Some("Bearing"), bearing % 360, 3, None),
                P(range_phrase(range)),
            ],
            Self::AircraftAttacking => vec![P("Enemy_aircraft_engaging_us_sir")],
            Self::ShipSinking => vec![P("Ship_sinking")],
            Self::SoundContact(c) => vec![
                P("Contact"),
                P(match c.class {
                    ContactClass::Warship => "Warship",
                    ContactClass::Merchant => "Merchant",
                }),
                P(if c.closing { "Closing" } else { "Moving_away" }),
                number(Some("Bearing"), whole_degrees(c.bearing), 3, None),
                P(range_phrase(c.range)),
            ],
            Self::Pinging => vec![P("Enemy_is_pinging_us_sir")],
            Self::DeployingDecoys => vec![P("Deploying_decoys")],
            // The radio man's message 0 (`Message_RA.cfg`): `Single_contact`, the bearing,
            // the range word (one contact per report here).
            Self::RadarContact { bearing, range } => vec![
                P("Single_contact"),
                number(Some("Bearing"), bearing % 360, 3, None),
                P(range_phrase(range)),
            ],
            // No voice lines in the data.
            Self::RadarSignals { .. } | Self::DecoysNotAvailable => return None,
            // "... We must surface, sir!": the chief's `We_have_to_surface_sir` (*Likely*
            // the line for it; no message entry names it).
            Self::OxygenOut => vec![P("We_have_to_surface_sir")],
            Self::DepthCharges => vec![P("Depth_charges_in_the_water_sir")],
            Self::EnemyEngaging => vec![P("Enemy_ship_engaging_us_sir")],
            Self::Ramming => vec![P("Enemy_ship_is_ramming_us_sir")],
            Self::SpottedUs => vec![P("We've_been_spotted_sir")],
            Self::UnderAttack => vec![P("We're_under_attack_sir")],
            // Lines at the speech folder's root (OAE, GWX; `SHARED_SET`).
            Self::IncomingTorpedo => vec![P("IncomingTorpedo")],
            Self::SmokeOnHorizon => vec![P("Smoke_Horizon")],
            Self::HullDamaged => vec![P("Hull_damaged_sir")],
            Self::TakingDamage => vec![P("We're_taking_damage_sir")],
            Self::Flooding(level) => vec![P(match level {
                0 => "We_have_flooding_sir",
                1 => "We_have_heavy_flooding_sir",
                _ => "We_have_critical_flooding_sir",
            })],
            Self::System { system, destroyed } => vec![P(system_phrase(system, destroyed)?.1)],
            Self::Equipment { slot, destroyed } => vec![P(equipment_phrase(
                slot,
                if destroyed {
                    EquipmentState::Destroyed
                } else {
                    EquipmentState::Damaged
                },
            )?
            .1)],
            Self::EquipmentRepaired(slot) => {
                vec![P(equipment_phrase(slot, EquipmentState::Repaired)?.1)]
            }
            Self::FloodingUncontrolled => vec![P("We_cannot_stop_the_flooding")],
            Self::Refusal(r) => vec![P(refusal_phrase(r)?.1)],
            Self::CriticalDepth => vec![P("We_are_closing_to_critical_depth_sir")],
            Self::TooDeep => vec![P("We_are_diving_too_deep_sir")],
            Self::GunMode { fire: true, .. } => vec![P("Firing_at_will")],
            Self::GunMode { fire: false, .. } => vec![P("Holding_fire")],
            Self::ShallowWaters => vec![P("We_are_in_shallow_waters_sir")],
            // The navigator has no digit lines: the phrase alone is spoken.
            Self::DepthUnderKeel(d) => vec![
                P("Depth_under_keel_is"),
                Part::Number {
                    label: None,
                    digits: d.to_string(),
                    unit: None,
                },
            ],
            Self::WeatherChange { worse: false } => vec![P("The_weather_is_improving")],
            Self::WeatherChange { worse: true } => {
                vec![P("The_weather_is_changing_for_the_worse")]
            }
            Self::AircraftShotDown
            | Self::WeatherSummary { .. }
            | Self::DeckClearing(_)
            | Self::DeckWork(_)
            | Self::HomingTorpedoDropped
            | Self::TransferNotPossible
            | Self::DiveWait { .. }
            | Self::PeriscopeStopped { .. }
            | Self::SonarEcho { .. }
            | Self::FloodingIn(_)
            | Self::CompartmentDestroyed(_)
            | Self::BatteryLow(_)
            | Self::BatteryEmpty
            | Self::Fuel { .. }
            | Self::FuelEmpty
            | Self::OxygenLow(_)
            | Self::OxygenReserve(_)
            | Self::AirLow(_)
            | Self::AirEmpty
            | Self::AirReserve(_)
            | Self::BoatDestroyed
            | Self::UnitDestroyed(_)
            | Self::TorpedoPremature
            | Self::TorpedoUnderKeel
            | Self::TorpedoCircling
            // No mine or net line in any set's speech files (checked 2026-12-13).
            | Self::MineHit
            | Self::NetCaught
            | Self::Survivors
            | Self::StarShell
            | Self::Hedgehog => return None,
        };
        Some(Utterance { role, parts })
    }

    /// Priority (1 = most urgent) and timeout (seconds): from the officer's message file
    /// entry offering the utterance's first phrase, else our defaults.
    pub fn priority(&self, table: &MessageTable) -> (u8, f32) {
        let found = self
            .utterance()
            .and_then(|u| table.find(u.role.message_file(), u.first_phrase()?));
        match found {
            Some(m) => (m.priority, m.timeout),
            None if self.is_order() => (ORDER_PRIORITY, ORDER_TIMEOUT),
            None => (OTHER_PRIORITY, OTHER_TIMEOUT),
        }
    }

    /// The speech request for this report: the files ([`resolve`]) in the mood, with the
    /// priority from the message table and the channel the listener hears it on. `None` if
    /// it has no voice form or the files are missing.
    pub fn request(
        &self,
        index: &SpeechIndex,
        table: &MessageTable,
        cast: &VoiceCast,
        mood: Mood,
        channel: Channel,
    ) -> Option<SpeechRequest> {
        let u = self.utterance()?;
        let (_, files) = resolve_any(index, cast, &u, mood)?;
        let (priority, timeout) = self.priority(table);
        Some(SpeechRequest {
            speaker: u.role.speaker(),
            priority,
            timeout,
            channel,
            files,
        })
    }

    /// One report of every kind, with every tube, telegraph step, flooding level, system
    /// state, sighting kind and range class (tests and coverage tables).
    pub fn samples() -> Vec<Report> {
        let mut v = Vec::new();
        for t in [
            EngineOrder::Stop,
            EngineOrder::Slow,
            EngineOrder::OneThird,
            EngineOrder::Standard,
            EngineOrder::Full,
            EngineOrder::Flank,
            EngineOrder::SlowAstern,
            EngineOrder::HalfAstern,
            EngineOrder::FullAstern,
        ] {
            v.push(Self::Telegraph(t));
        }
        v.extend([
            Self::SetSpeed(7),
            Self::CrashDive,
            Self::BlowBallast,
            Self::NewCourse(275),
            Self::Rudder(-40),
            Self::Rudder(40),
            Self::Rudder(0),
            Self::Rudder(-15),
            Self::Rudder(5),
            Self::NewDepth(120),
            Self::PeriscopeDepth,
            Self::SnorkelDepth,
            Self::Surface,
            Self::Snorkel(true),
            Self::Snorkel(false),
            Self::CurrentDepth(48),
            Self::RigSilent,
            Self::SecureSilent,
        ]);
        for t in 0..6 {
            v.push(Self::FiringTube(t));
            v.push(Self::TubeReady(t));
        }
        v.extend([
            Self::TorpedoRunning,
            Self::TorpedoImpact,
            Self::TorpedoDud,
            Self::TorpedoMissed,
            Self::TorpedoPremature,
            Self::TorpedoUnderKeel,
            Self::TorpedoCircling,
            Self::MineHit,
            Self::NetCaught,
            Self::Survivors,
            Self::StarShell,
            Self::Hedgehog,
            Self::Equipment {
                slot: 3,
                destroyed: false,
            },
            Self::Equipment {
                slot: 3,
                destroyed: true,
            },
            Self::EquipmentRepaired(3),
            Self::FloodingUncontrolled,
            Self::GunMode {
                deck: true,
                fire: true,
            },
            Self::GunMode {
                deck: false,
                fire: false,
            },
            Self::ShallowWaters,
            Self::DepthUnderKeel(18),
            Self::WeatherChange { worse: false },
            Self::WeatherChange { worse: true },
            Self::WeatherSummary {
                fog: 1,
                clouds: 2,
                precip: 1,
                wind: 11,
                heading: 135,
            },
        ]);
        for kind in [Sighting::Ship, Sighting::Submarine, Sighting::Aircraft] {
            for range in [RangeClass::Short, RangeClass::Medium, RangeClass::Long] {
                v.push(Self::Spotted {
                    kind,
                    bearing: 5,
                    range,
                });
            }
        }
        for (class, closing) in [
            (ContactClass::Warship, true),
            (ContactClass::Merchant, false),
        ] {
            v.push(Self::SoundContact(SoundContactView {
                target: opensh_sim::UnitId(1),
                bearing: 113f64.to_radians(),
                class,
                speed: opensh_sim::sensors::acoustic::SpeedClass::Fast,
                closing,
                range: RangeClass::Long,
            }));
        }
        v.extend([
            Self::AircraftAttacking,
            Self::AircraftShotDown,
            Self::DeckClearing(25),
            Self::DeckWork(DeckWork::Reloading),
            Self::DeckWork(DeckWork::CanDive),
            Self::HomingTorpedoDropped,
            Self::TransferNotPossible,
            Self::DiveWait {
                minutes: 7,
                alarm: false,
            },
            Self::DiveWait {
                minutes: 3,
                alarm: true,
            },
            Self::PeriscopeStopped {
                scope: Scope::Attack,
                reason: StopReason::TooFast { limit: 3.858 },
                refused: true,
            },
            Self::PeriscopeStopped {
                scope: Scope::Observation,
                reason: StopReason::Diving,
                refused: false,
            },
            Self::PeriscopeStopped {
                scope: Scope::Attack,
                reason: StopReason::Damaged,
                refused: true,
            },
            Self::ShipSinking,
            Self::UnitDestroyed(Allegiance::Enemy),
            Self::UnitDestroyed(Allegiance::Friendly),
            Self::UnitDestroyed(Allegiance::Neutral),
            Self::SonarEcho {
                bearing: 90,
                range: 1200,
            },
            Self::Pinging,
            Self::RadarContact {
                bearing: 12,
                range: RangeClass::Medium,
            },
            Self::RadarSignals { stronger: false },
            Self::RadarSignals { stronger: true },
            Self::DeployingDecoys,
            Self::DecoysNotAvailable,
            Self::DepthCharges,
            Self::EnemyEngaging,
            Self::Ramming,
            Self::SpottedUs,
            Self::UnderAttack,
            Self::IncomingTorpedo,
            Self::SmokeOnHorizon,
            Self::HullDamaged,
            Self::TakingDamage,
            Self::Flooding(0),
            Self::Flooding(1),
            Self::Flooding(2),
            Self::FloodingIn(1),
            Self::CompartmentDestroyed(2),
        ]);
        use BoatSystem as S;
        for system in [
            S::Hydrophone,
            S::Sonar,
            S::Diesels,
            S::ElectricMotors,
            S::Batteries,
            S::Pumps,
            S::BowPlanes,
            S::SternPlanes,
            S::Rudder,
            S::Propellers,
            S::BowTubes,
            S::SternTubes,
        ] {
            for destroyed in [false, true] {
                v.push(Self::System { system, destroyed });
            }
        }
        v.extend([
            Self::CriticalDepth,
            Self::TooDeep,
            Self::BatteryLow(20),
            Self::BatteryEmpty,
            Self::Fuel {
                percent: 50,
                range_nm: Some(3250),
            },
            Self::FuelEmpty,
            Self::OxygenLow(25),
            Self::OxygenOut,
            Self::OxygenReserve(80),
            Self::AirLow(25),
            Self::AirEmpty,
            Self::AirReserve(90),
            Self::BoatDestroyed,
            Self::Refusal(CrewRefusal::NoCrewAvailable),
            Self::Refusal(CrewRefusal::DeckGunRoughSea),
            Self::Equipment {
                slot: 4,
                destroyed: false,
            },
            Self::Equipment {
                slot: 29,
                destroyed: true,
            },
            Self::EquipmentRepaired(9),
            Self::FloodingUncontrolled,
        ]);
        v
    }
}

/// The digit phrases of a number: `"045"` → `0`, `4`, `5_end`.
pub fn digit_phrases(digits: &str) -> Vec<String> {
    let n = digits.chars().count();
    digits
        .chars()
        .enumerate()
        .map(|(i, c)| {
            if i + 1 == n {
                format!("{c}_end")
            } else {
                c.to_string()
            }
        })
        .collect()
}

/// The files to play for an utterance: the officer's own voice set first, then the
/// others; within a set every phrase in `mood` or, failing that, another mood. A set that
/// lacks a phrase is skipped; a number whose digits are missing is left out. `None` if no
/// set has every phrase.
pub fn resolve(
    index: &SpeechIndex,
    cast: &VoiceCast,
    u: &Utterance,
    mood: Mood,
) -> Option<Vec<String>> {
    let role = u.role.code();
    let own = cast.set(u.role);
    let mut sets = index.sets();
    sets.sort_by_key(|s| (*s != own, *s));
    // The lines at the folder's root come last.
    sets.push(SHARED_SET);
    let find = |set: u32, phrase: &str| {
        mood.order()
            .iter()
            .find_map(|m| index.path(set, role, m.letter(), phrase))
            .map(str::to_string)
    };
    'sets: for set in sets {
        let mut files = Vec::new();
        for part in &u.parts {
            match part {
                Part::Phrase(p) => match find(set, p) {
                    Some(f) => files.push(f),
                    None => continue 'sets,
                },
                Part::Number {
                    label,
                    digits,
                    unit,
                } => {
                    let spoken: Option<Vec<String>> = label
                        .iter()
                        .map(|l| l.to_string())
                        .chain(digit_phrases(digits))
                        .chain(unit.iter().map(|u| u.to_string()))
                        .map(|p| find(set, &p))
                        .collect();
                    files.extend(spoken.unwrap_or_default());
                }
            }
        }
        if files.is_empty() {
            continue;
        }
        return Some(files);
    }
    None
}

/// Like [`resolve`], and if the officer has no recording of a phrase in any voice set, the
/// same words from another officer (the German stock folders, for one, give "Enemy ship
/// engaging us" to the weapons officer only). Returns the officer whose voice is used.
pub fn resolve_any(
    index: &SpeechIndex,
    cast: &VoiceCast,
    u: &Utterance,
    mood: Mood,
) -> Option<(Role, Vec<String>)> {
    std::iter::once(u.role)
        .chain(Role::ALL.into_iter().filter(|r| *r != u.role))
        .find_map(|role| {
            let other = Utterance {
                role,
                parts: u.parts.clone(),
            };
            resolve(index, cast, &other, mood).map(|f| (role, f))
        })
}

/// How the listener hears an officer: in the same room directly, from another compartment
/// over the intercom (our model: the watch officer is on the bridge when the boat is
/// surfaced, everyone else below; an outside camera hears the crew over the intercom).
pub fn channel(role: Role, listening: Listening, surfaced: bool) -> Channel {
    let on_bridge = role == Role::WatchOfficer && surfaced;
    match listening {
        Listening::Interior if on_bridge => Channel::Intercom,
        Listening::Interior => Channel::Direct,
        Listening::Deck if on_bridge => Channel::Direct,
        Listening::Deck | Listening::AboveWater | Listening::BelowWater => Channel::Intercom,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn index() -> SpeechIndex {
        let files = [
            "data/Sound/Speech_En/1/ChE_K_New_course.ogg",
            "data/Sound/Speech_En/1/ChE_K_0.ogg",
            "data/Sound/Speech_En/1/ChE_K_9.ogg",
            "data/Sound/Speech_En/1/ChE_K_0_end.ogg",
            "data/Sound/Speech_En/1/ChE_K_degrees.ogg",
            "data/Sound/Speech_En/1/ChE_P_Crash_dive.ogg",
            "data/Sound/Speech_En/2/ChE_K_Crash_dive.ogg",
            "data/Sound/Speech_En/4/WaO_K_Ship_spotted.ogg",
            "data/Sound/Speech_En/4/WaO_K_Bearing.ogg",
            "data/Sound/Speech_En/4/WaO_K_Long_range.ogg",
            "data/Sound/Speech_En/2/SoM_S_Enemy_is_pinging_us_sir.ogg",
        ];
        SpeechIndex::build("data/Sound/Speech_En", files)
    }

    #[test]
    fn utterances_follow_the_message_slots() {
        let c = SoundContactView {
            target: opensh_sim::UnitId(1),
            bearing: 14f64.to_radians(),
            class: ContactClass::Warship,
            speed: opensh_sim::sensors::acoustic::SpeedClass::Fast,
            closing: true,
            range: RangeClass::Long,
        };
        let u = Report::SoundContact(c).utterance().unwrap();
        assert_eq!(u.role, Role::SoundMan);
        assert_eq!(
            u.parts,
            vec![
                Part::Phrase("Contact"),
                Part::Phrase("Warship"),
                Part::Phrase("Closing"),
                Part::Number {
                    label: Some("Bearing"),
                    digits: "014".into(),
                    unit: None
                },
                Part::Phrase("Long_range"),
            ]
        );
        assert_eq!(
            Report::Telegraph(EngineOrder::OneThird)
                .utterance()
                .unwrap()
                .parts,
            vec![Part::Phrase("Ahead_One_Third")]
        );
        assert_eq!(
            Report::FiringTube(2).utterance().unwrap().parts,
            vec![Part::Phrase("Firing_tube_3")]
        );
        assert!(Report::FiringTube(9).utterance().is_none());
        assert!(
            Report::System {
                system: BoatSystem::Sonar,
                destroyed: false
            }
            .utterance()
            .is_none()
        );
        assert_eq!(
            Report::Rudder(-15).utterance().unwrap().parts,
            vec![Part::Number {
                label: Some("Rudder"),
                digits: "15".into(),
                unit: Some("degrees_to_port")
            }]
        );
        assert_eq!(
            Report::Rudder(40).utterance().unwrap().parts,
            vec![Part::Phrase("Hard_to_starboard")]
        );
        assert_eq!(digit_phrases("045"), vec!["0", "4", "5_end"]);
    }

    #[test]
    fn equipment_and_refusals_speak_the_data_lines() {
        let u = Report::Equipment {
            slot: 4,
            destroyed: true,
        }
        .utterance()
        .unwrap();
        assert_eq!(u.role, Role::SoundMan);
        assert_eq!(u.first_phrase(), Some("Hydrophones_destroyed"));
        let u = Report::EquipmentRepaired(10).utterance().unwrap();
        assert_eq!(
            (u.role, u.first_phrase()),
            (Role::ChiefEngineer, Some("Diesel_engines_ready"))
        );
        // No line for the active sonar: text only, the chief's.
        let sonar = Report::Equipment {
            slot: 29,
            destroyed: false,
        };
        assert!(sonar.utterance().is_none());
        assert_eq!(sonar.role(), Some(Role::ChiefEngineer));
        let u = Report::Refusal(CrewRefusal::FlakRoughSea)
            .utterance()
            .unwrap();
        assert_eq!(u.role, Role::WatchOfficer);
        assert!(
            Report::Refusal(CrewRefusal::QuartersFull)
                .utterance()
                .is_none()
        );
        assert_eq!(
            Report::FloodingUncontrolled
                .utterance()
                .unwrap()
                .first_phrase(),
            Some("We_cannot_stop_the_flooding")
        );
    }

    #[test]
    fn text_and_voice_name_the_same_officer() {
        let m = Messages::default();
        for r in Report::samples() {
            let text = r.text(&m);
            assert!(!text.is_empty() && !text.ends_with(' '), "{r:?}");
            match (r.role(), r.utterance()) {
                (Some(role), Some(u)) => {
                    assert_eq!(role, u.role, "{r:?}");
                    assert!(
                        text.starts_with(&format!("{}: ", role.log_code())),
                        "{text}"
                    );
                }
                (None, u) => assert!(u.is_none(), "{r:?}"),
                (Some(_), None) => {}
            }
        }
        assert_eq!(
            Report::Rudder(-15).text(&m),
            "CE: Rudder 15 degrees to port!"
        );
        assert_eq!(Report::Rudder(-40).text(&m), "CE: Hard to port");
        assert_eq!(
            Report::PeriscopeStopped {
                scope: Scope::Attack,
                reason: StopReason::TooFast { limit: 3.8583 },
                refused: true,
            }
            .text(&m),
            "WO: Cannot raise the attack periscope, we are too fast, sir! Slow to 7.5 knots or less."
        );
        assert_eq!(
            Report::BatteryLow(20).text(&m),
            "CE: Battery down to 20%, sir!"
        );
        assert_eq!(
            Report::Fuel {
                percent: 50,
                range_nm: Some(3250)
            }
            .text(&m),
            "CE: Diesel fuel reserve down to 50%, sir! Range: 3250 nm"
        );
        assert_eq!(
            Report::Spotted {
                kind: Sighting::Aircraft,
                bearing: 5,
                range: RangeClass::Medium
            }
            .text(&m),
            "WO: Aircraft spotted, sir! Bearing 005! Medium range!"
        );
    }

    #[test]
    fn priorities_come_from_the_message_files() {
        let mut bytes = b"[Msg3]\nMsgId=3\nPriority=1\nTimeout=20\nParam0=1\n".to_vec();
        bytes.extend_from_slice(b"MsgOgg00=We_have_critical_flooding_sir\n");
        let mut files = opensh_audio::MemoryFiles::default();
        files.insert("data/Cfg/Message_CH.cfg", bytes);
        let table = MessageTable::load(&files);
        assert_eq!(Report::Flooding(2).priority(&table), (1, 20.0));
        assert_eq!(
            Report::Telegraph(EngineOrder::Full).priority(&table),
            (ORDER_PRIORITY, ORDER_TIMEOUT)
        );
        assert_eq!(
            Report::Flooding(0).priority(&table),
            (OTHER_PRIORITY, OTHER_TIMEOUT)
        );
    }

    #[test]
    fn resolution_falls_back_over_moods_sets_and_numbers() {
        let idx = index();
        let cast = VoiceCast::default();
        let course = Report::NewCourse(90).utterance().unwrap();
        assert_eq!(
            resolve(&idx, &cast, &course, Mood::Calm).unwrap(),
            ["New_course", "0", "9", "0_end", "degrees"]
                .map(|p| format!("data/Sound/Speech_En/1/ChE_K_{p}.ogg"))
        );
        // Own set 1 has the pressed recording only; the calm mood falls back to it.
        let crash = Report::CrashDive.utterance().unwrap();
        assert_eq!(
            resolve(&idx, &cast, &crash, Mood::Calm).unwrap(),
            ["data/Sound/Speech_En/1/ChE_P_Crash_dive.ogg"]
        );
        // The watch officer has no digits: the bearing is left out.
        let spotted = Report::Spotted {
            kind: Sighting::Ship,
            bearing: 5,
            range: RangeClass::Long,
        }
        .utterance()
        .unwrap();
        assert_eq!(
            resolve(&idx, &cast, &spotted, Mood::Calm).unwrap(),
            [
                "data/Sound/Speech_En/4/WaO_K_Ship_spotted.ogg",
                "data/Sound/Speech_En/4/WaO_K_Long_range.ogg"
            ]
        );
        // Another set's speaker when the own set lacks the line.
        let ping = Report::Pinging.utterance().unwrap();
        assert_eq!(
            resolve(&idx, &cast, &ping, Mood::Calm).unwrap(),
            ["data/Sound/Speech_En/2/SoM_S_Enemy_is_pinging_us_sir.ogg"]
        );
        let dud = Report::TorpedoDud.utterance().unwrap();
        assert!(resolve(&idx, &cast, &dud, Mood::Calm).is_none());
        // Another officer's recording of the same words.
        let course_by_sonar = Utterance {
            role: Role::SoundMan,
            parts: vec![Part::Phrase("New_course")],
        };
        assert!(resolve(&idx, &cast, &course_by_sonar, Mood::Calm).is_none());
        assert_eq!(
            resolve_any(&idx, &cast, &course_by_sonar, Mood::Calm),
            Some((
                Role::ChiefEngineer,
                vec!["data/Sound/Speech_En/1/ChE_K_New_course.ogg".to_string()]
            ))
        );
    }

    #[test]
    fn intercom_when_in_another_compartment() {
        use Listening::*;
        assert_eq!(channel(Role::SoundMan, Interior, true), Channel::Direct);
        assert_eq!(
            channel(Role::WatchOfficer, Interior, true),
            Channel::Intercom
        );
        assert_eq!(
            channel(Role::WatchOfficer, Interior, false),
            Channel::Direct
        );
        assert_eq!(channel(Role::WatchOfficer, Deck, true), Channel::Direct);
        assert_eq!(channel(Role::ChiefEngineer, Deck, true), Channel::Intercom);
        assert_eq!(
            channel(Role::ChiefEngineer, AboveWater, true),
            Channel::Intercom
        );
    }
}
