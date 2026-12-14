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

mod classify;
mod log_text;
mod phrases;
mod samples;
mod voice;

use classify::Family;
pub use phrases::equipment_group;
use phrases::*;
pub use voice::{channel, digit_phrases, resolve, resolve_any};

/// Menu text ids used here that `crate::messages::id` does not name (from the English
/// string table, `notes/formats/txt.md`).
mod text {
    /// "The weather is improving!" (+1: "The weather is changing for the worse!").
    pub const WEATHER_IMPROVING: u32 = 4714;
    /// "We are diving too deep, sir!"
    pub const TOO_DEEP: u32 = 515;
    /// "We've been spotted, sir!"
    pub const SPOTTED_US: u32 = 596;
    /// "We have been detected, sir!"
    pub const DETECTED: u32 = 601;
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
    /// The packs' oxygen model: the oxygen content in whole percent, then back to normal
    /// (21 %), then the limit (17 %, the bottles; OAE asks whether to surface or use the
    /// breathing cartridges, GWX says the supply is in use). Not in stock's file.
    pub const OXYGEN_PERCENT: u32 = 4815;
    /// "Range:" (the boat panel's label).
    pub const RANGE: u32 = 113;
    /// "Set speed %.0f knots!"
    pub const SET_SPEED: u32 = 4426;
    /// "Tube %d empty, sir!", then "Tube %d loading, sir!".
    pub const TUBE_EMPTY: u32 = 648;
    /// "Computing solution for forward tubes!" (+2: "... for aft tubes!").
    pub const COMPUTING_SOLUTION: u32 = 4501;
    /// "Solution ready, sir!"
    pub const SOLUTION_READY: u32 = 4504;
    /// "Cannot compute solution for forward tubes!" (+1: "... for aft tubes!").
    pub const CANNOT_COMPUTE: u32 = 4511;
    /// "No damage to repair" (the damage page's line; the officers' damage report with
    /// nothing damaged).
    pub const NO_DAMAGE: u32 = 41;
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

/// A gun crew's answer to a watch-officer order ([`Report::GunOrder`]; the menu strings
/// 1056–1062 deck, 1065–1072 flak, and the watch officer's voice files).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GunOrderLine {
    /// "Firing at short / medium / long range" (0, 1, 2) by the deck gun or the flak.
    Range {
        /// The deck gun (else the flak).
        deck: bool,
        /// 0 short, 1 medium, 2 long.
        step: u8,
    },
    /// "Aiming for hull / command deck / weapons / waterline" (0..3, the data's order).
    Aim(u8),
    /// The flak's "Targeting fighters / bombers / at will / closing targets" (0..3).
    Air(u8),
}

impl GunOrderLine {
    /// The menu string and its English fallback.
    pub fn text(self) -> (u32, &'static str) {
        const RANGES: [&str; 3] = [
            "Firing at short range",
            "Firing at medium range",
            "Firing at long range",
        ];
        const AIMS: [&str; 4] = [
            "Aiming for hull",
            "Aiming for command deck",
            "Aiming for weapons",
            "Aiming for waterline",
        ];
        const AIR: [&str; 4] = [
            "Targeting fighters",
            "Targeting bombers",
            "Targeting at will",
            "Targeting closing targets",
        ];
        match self {
            Self::Range { deck, step } => {
                let s = usize::from(step.min(2));
                (if deck { 1056 } else { 1065 } + s as u32, RANGES[s])
            }
            Self::Aim(a) => {
                let a = usize::from(a.min(3));
                (1059 + a as u32, AIMS[a])
            }
            Self::Air(a) => {
                let a = usize::from(a.min(3));
                (1068 + a as u32, AIR[a])
            }
        }
    }

    /// The watch officer's voice phrase.
    pub fn phrase(self) -> &'static str {
        match self {
            Self::Range { step: 0, .. } => "Firing_at_short_range",
            Self::Range { step: 1, .. } => "Firing_at_medium_range",
            Self::Range { .. } => "Firing_at_long_range",
            Self::Aim(0) => "Aiming_for_hull",
            Self::Aim(1) => "Aiming_for_command_deck",
            Self::Aim(2) => "Aiming_for_weapons",
            Self::Aim(_) => "Aiming_for_waterline",
            Self::Air(0) => "Targeting_fighters",
            Self::Air(1) => "Targeting_bombers",
            Self::Air(2) => "Targeting_at_will",
            Self::Air(_) => "Targeting_closing_targets",
        }
    }
}

/// A tube's state in the weapons officer's tube report (`WP_Report_tubes_status`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TubeState {
    /// Loaded and ready to fire.
    Ready,
    /// A reload under way.
    Loading,
    /// Empty, no reload under way.
    Empty,
}

/// The weapons officer's lines of a solution he computes (`WP_Compute_solution`; strings
/// 4501, 4503, 4504, 4511, 4512 and their voice lines).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SolutionLine {
    /// "Computing solution for forward / aft tubes!" (`aft`).
    Computing {
        /// For the stern tubes.
        aft: bool,
    },
    /// "Solution ready, sir!"
    Ready,
    /// "Cannot compute solution for forward / aft tubes!" (`aft`).
    Cannot {
        /// For the stern tubes.
        aft: bool,
    },
}

/// The sound man's answers to the hydrophone orders (the sonar operator's menu and the
/// packs' keys; strings 4900, 4912–4923).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum HydrophoneReport {
    /// "Sweeping!": back on the all-round sweep.
    Sweeping,
    /// "Nearest sound contact: <type> <speed>! <aspect> Bearing NNN! <range>" (a warship
    /// only: "Nearest warship sound contact: …").
    Nearest {
        /// The contact.
        contact: SoundContactView,
        /// Asked for the nearest warship.
        warship: bool,
    },
    /// "No sound contact!" ("No warship sound contact!").
    NoContact {
        /// Asked for a warship.
        warship: bool,
    },
    /// "Following contact <type>! Bearing NNN! <speed>! <aspect>".
    Following(SoundContactView),
    /// "<type> now on Bearing NNN, <speed>! <aspect>": the followed contact moved.
    NowOn(SoundContactView),
    /// "<type> lost on Bearing NNN!": the followed contact is no longer heard.
    Lost {
        /// Its class.
        class: ContactClass,
        /// Its last bearing (compass radians).
        bearing: f64,
    },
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
    /// One tube's state in the asked tube report: "Tube N ready / loading / empty, sir!"
    /// (tube index from 0; strings 659, 649, 648).
    TubeStatus {
        /// Tube index from 0.
        tube: u8,
        /// Its state.
        state: TubeState,
    },
    /// The weapons officer computes a solution (`WP_Compute_solution`).
    Solution(SolutionLine),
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
    /// The sound man answers a hydrophone order or reports the contact he follows.
    Hydrophone(HydrophoneReport),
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
    /// A deck fitting raised or taken in by order: the radio aerial (the radio man), the
    /// hatches (the chief), the flag and the crew on deck (the watch officer). No set has
    /// a string or voice line for these (fallback texts).
    Fitting {
        /// Which.
        fitting: opensh_sim::fittings::Fitting,
        /// Raised, opened, mustered.
        up: bool,
    },
    /// A deck fitting cannot be raised while the boat is dived (fallback text).
    FittingRefused(opensh_sim::fittings::Fitting),
    /// "Deploying decoys!" (string 4413; the chief's voice line).
    DeployingDecoys,
    /// "Standard propulsion!" / "Recharging batteries!" (strings 4406, 4407; the chief's
    /// voice lines): the propulsion mode ordered (`recharge`).
    Propulsion {
        /// Recharge mode (else standard).
        recharge: bool,
    },
    /// "Identifying target!" (string 4500; the weapons officer's voice line).
    IdentifyingTarget,
    /// "Nearest visual contact at bearing NNN, range N meters!" (string 4616) or "No
    /// visual contact!" (4617): the watch officer's answer, true bearing (whole degrees)
    /// and range (m, rounded as the set's officers round). No voice line in the data.
    NearestVisual(Option<(u32, u32)>),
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
    /// "We have been detected, sir!" (string 601; OAE "We may have been detected, sir!";
    /// the weapons officer's voice line): the enemy noticed the boat's radar
    /// (`SimEventKind::RadarIntercepted`; *our choice* to tell the player).
    RadarDetected,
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
    /// "<location> repaired, sir!": a hull compartment's structure is whole again (damage
    /// zone index; the location's name, `636 + id`).
    CompartmentRepaired(u8),
    /// "<location> damaged, sir!": a hull compartment's structure took damage (damage zone
    /// index; the location's name).
    CompartmentDamaged(u8),
    /// "<equipment> damaged/destroyed, sir!" (one piece of equipment by damage slot, the
    /// name `451 + slot`).
    Equipment {
        /// Damage slot.
        slot: u16,
        /// Destroyed rather than damaged.
        destroyed: bool,
    },
    /// "<equipment> repaired / ready / intact, sir!" (the word of the data's voice line for
    /// the slot, `speech::phrases::repaired_template`).
    EquipmentRepaired(u16),
    /// "We cannot stop the flooding!!!"
    FloodingUncontrolled,
    /// An asked damage report with nothing damaged ("No damage to repair", string 41; no
    /// voice line): the weapons officer's (`WP_Report_damage`) or the watch officer's
    /// (`watch`, `WA_Report_damage`).
    NoDamage {
        /// The watch officer's report (else the weapons officer's).
        watch: bool,
    },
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
    /// The gunners answer a crew order of the watch officer's gun menus: the engagement
    /// range, the aim point, the flak's air targets (the data's lines and voice files).
    GunOrder(GunOrderLine),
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
    /// The packs' oxygen model: the oxygen content fell to NN % (whole percent).
    OxygenPercent(u32),
    /// The packs' oxygen model: the oxygen is back to normal (21 %) after venting.
    OxygenNormal,
    /// The packs' oxygen model: the oxygen is down to the limit (17 %); the bottles take
    /// over.
    OxygenLimit,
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
    /// The periscope-depth key orders the data's value exactly (the game's `controls`).
    const EXACT: f64 = 1e-6;
    let periscope = opensh_sim::orders::periscope_depth(p);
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

#[cfg(test)]
mod tests;
