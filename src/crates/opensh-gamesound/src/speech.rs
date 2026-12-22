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
//! Which recording is used: one voice set per officer ([`VoiceCast`]: the voice of the man
//! at the officer's post, the crew configs' `VoiceIdx`; our cast where none is given), the mood letter from the situation ([`Mood`]:
//! `K` calm, `P` under attack, `S` silent running; meaning Likely), falling back to the other
//! moods and then the other voice sets when a phrase is missing. A voice from another
//! compartment comes over the intercom ([`channel`]).

use opensh_audio::speaker::{Channel, SpeechRequest};
use opensh_audio::{MessageTable, SHARED_SET, SpeechIndex};
use opensh_core::angle::compass_degrees;
use opensh_sim::EngineOrder;
use opensh_sim::crew::{Compartment, CrewRefusal, CrewView, Post};
use opensh_sim::damage::BoatSystem;
use opensh_sim::sensors::acoustic::{
    Aspect, ContactClass, RangeClass, SoundContactView, SpeedChange,
};
use opensh_sim::sensors::periscope::{Scope, StopReason};
use opensh_sim::snapshot::{PlayerView, Snapshot};

use crate::messages::{Messages, id, telegraph_id};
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
    /// The weather improving (+1: worsening).
    pub const WEATHER_IMPROVING: u32 = 4714;
    /// Below crush depth.
    pub const TOO_DEEP: u32 = 515;
    /// The enemy has seen the boat.
    pub const SPOTTED_US: u32 = 596;
    /// The boat has been detected.
    pub const DETECTED: u32 = 601;
    /// The call for the medic (591 is `id::MEN_DOWN`).
    pub const MEDIC: u32 = 590;
    /// An enemy ship firing on the boat.
    pub const ENEMY_ENGAGING: u32 = 599;
    /// The boat under attack.
    pub const UNDER_ATTACK: u32 = 602;
    /// An enemy ship ramming.
    pub const RAMMING: u32 = 606;
    /// A fired torpedo running.
    pub const TORPEDO_IN_WATER: u32 = 706;
    /// Rudder hard to port (+1 hard to starboard, +2 amidships).
    pub const HARD_TO_PORT: u32 = 1026;
    /// Snorkel depth order echo.
    pub const SNORKEL_DEPTH: u32 = 1033;
    /// Rudder degrees to port (+1: to starboard).
    pub const RUDDER_PORT: u32 = 4400;
    /// Snorkel up (+1: down).
    pub const RAISING_SNORKEL: u32 = 4415;
    /// Battery charge percent (+1: battery empty).
    pub const BATTERY_DOWN: u32 = 4420;
    /// Fuel percent (+1: fuel gone).
    pub const FUEL_DOWN: u32 = 4418;
    /// Oxygen percent (+1: none left; OAE words both as its breathing cartridges).
    pub const OXYGEN_DOWN: u32 = 4422;
    /// Compressed air percent (+1: none left).
    pub const AIR_DOWN: u32 = 4424;
    /// Oxygen reserve percent (+1: compressed air reserve).
    pub const OXYGEN_RESERVE: u32 = 4430;
    /// The battery recharged to a step.
    pub const BATTERY_RECHARGED: u32 = 4429;
    /// The packs' oxygen model: the oxygen content in whole percent, then back to normal
    /// (21 %), then the limit (17.5 %, the bottles; OAE asks whether to surface or use the
    /// breathing cartridges, GWX says the supply is in use). Not in stock's file.
    pub const OXYGEN_PERCENT: u32 = 4815;
    /// The boat panel's range label.
    pub const RANGE: u32 = 113;
    /// Set speed order echo (knots).
    pub const SET_SPEED: u32 = 4426;
    /// A tube empty (+1: loading; tube number).
    pub const TUBE_EMPTY: u32 = 648;
    /// Working out a solution, bow tubes (+2: stern tubes).
    pub const COMPUTING_SOLUTION: u32 = 4501;
    /// Firing solution ready.
    pub const SOLUTION_READY: u32 = 4504;
    /// No solution possible, bow tubes (+1: stern tubes).
    pub const CANNOT_COMPUTE: u32 = 4511;
    /// Nothing to repair (the damage page's line; the officers' damage report with
    /// nothing damaged).
    pub const NO_DAMAGE: u32 = 41;
}

/// Priority of order echoes and other reports the message files do not list (our choice;
/// the files' priorities run 1 = most urgent .. 10).
const ORDER_PRIORITY: u8 = 3;
/// Game seconds an order echo may wait (our choice: a late echo is confusing).
const ORDER_TIMEOUT: f32 = 6.0;
/// Priority of the alarm orders' echoes, crash dive and blow ballast (our choice; the
/// message files do not list them): the most urgent, so the alarm call cuts chatter short
/// and goes before anything waiting (`opensh_audio::speaker`, urgent up to 2). The observer,
/// 2026-12-14: the alarm call was heard very late.
const ALARM_PRIORITY: u8 = 1;
/// Priority and timeout (game seconds: 20 game minutes, the message files' common value)
/// of other reports without a message entry (our choice).
const OTHER_PRIORITY: u8 = 5;
const OTHER_TIMEOUT: f32 = 20.0 * 60.0;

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

    /// The officer's code in the event log.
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

    /// The officer's post in the boat (`opensh_sim::crew::posts`): the man holding it says
    /// the role's reports.
    pub fn post(self) -> Post {
        match self {
            Self::ChiefEngineer => Post::Helm,
            Self::Navigator => Post::Navigation,
            Self::RadioMan => Post::Radio,
            Self::SoundMan => Post::Sonar,
            Self::WatchOfficer => Post::Watch,
            Self::WeaponsOfficer => Post::Weapons,
        }
    }
}

/// Which voice set (numbered speech folder) each officer uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VoiceCast {
    /// Voice set per role, in [`Role::ALL`] order.
    pub sets: [u32; 6],
}

impl Default for VoiceCast {
    /// Six different voices for a crew whose rosters give none (our choice; sets 1-6 are
    /// the ones the stock crew configs use).
    fn default() -> Self {
        Self {
            sets: [1, 5, 6, 3, 4, 2],
        }
    }
}

impl VoiceCast {
    /// The cast of a crew (`CrewView::voices`): each officer the voice of the man at his
    /// post (the roster's `VoiceIdx`, *data*), else this cast's set for the role.
    pub fn with_crew(self, crew: &CrewView) -> Self {
        let mut sets = self.sets;
        for (i, role) in Role::ALL.into_iter().enumerate() {
            let post = Post::ALL.iter().position(|p| *p == role.post());
            if let Some(v) = post.and_then(|p| crew.voices[p]) {
                sets[i] = u32::from(v);
            }
        }
        Self { sets }
    }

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

/// A line of the packs' own rules that the set's menu text carries ([`Report::Pack`]):
/// text only (no set ships a voice line for them), shown only where the set has the line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PackLine {
    /// The watch reports the heaviest fog setting in (string 4818) or lifting (4814;
    /// `SimEventKind::FogWarning`).
    Fog {
        /// The fog sets in (else it lifts).
        setting_in: bool,
    },
    /// The sea holds the tube work near the surface (4827), or the work goes on again
    /// (4826; `StoresView::reload_held_by_sea`).
    StormReload {
        /// The sea holds the work (else it goes on).
        held: bool,
    },
    /// An aircraft's homing torpedo hit the boat (4995; `SimEventKind::HomingTorpedoHit`).
    HomingTorpedoHit,
    /// The escorts are out of depth charges: the line of this id, which the data set's
    /// tuning file names (`SimEventKind::EscortsOutOfCharges`).
    EscortsOutOfCharges(u32),
}

impl PackLine {
    /// The menu text's id of the line.
    pub fn text_id(self) -> u32 {
        match self {
            Self::Fog { setting_in: true } => id::FOG_SIGHTED,
            Self::Fog { setting_in: false } => id::FOG_LIFTING,
            Self::StormReload { held: true } => id::RELOAD_HELD_BY_SEA,
            Self::StormReload { held: false } => id::RELOAD_RESUMED,
            Self::HomingTorpedoHit => id::HOMING_TORPEDO_HIT,
            Self::EscortsOutOfCharges(message) => message,
        }
    }

    /// Who says it: the watch officer the fog (*reference*); the weapons officer the tube
    /// work and the chief the damage (*ours*); the escorts' line is a message of the game,
    /// no officer's (*ours*).
    pub fn role(self) -> Option<Role> {
        match self {
            Self::Fog { .. } => Some(Role::WatchOfficer),
            Self::StormReload { .. } => Some(Role::WeaponsOfficer),
            Self::HomingTorpedoHit => Some(Role::ChiefEngineer),
            Self::EscortsOutOfCharges(_) => None,
        }
    }
}

/// A gun crew's answer to a watch-officer order ([`Report::GunOrder`]; the menu strings
/// 1056–1062 deck, 1065–1072 flak, and the watch officer's voice files).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GunOrderLine {
    /// The engagement range ordered, short, medium, long (0, 1, 2), by the deck gun or the flak.
    Range {
        /// The deck gun (else the flak).
        deck: bool,
        /// 0 short, 1 medium, 2 long.
        step: u8,
    },
    /// The aim point ordered: hull, bridge, weapons, waterline (0..3, the data's order).
    Aim(u8),
    /// The flak's air targets: fighters, bombers, any, closing (0..3).
    Air(u8),
}

impl GunOrderLine {
    /// The menu string's id.
    pub fn text(self) -> u32 {
        match self {
            Self::Range { deck, step } => (if deck { 1056 } else { 1065 }) + u32::from(step.min(2)),
            Self::Aim(a) => 1059 + u32::from(a.min(3)),
            Self::Air(a) => 1068 + u32::from(a.min(3)),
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
    /// Working out a solution for the bow or stern tubes (`aft`).
    Computing {
        /// For the stern tubes.
        aft: bool,
    },
    /// The solution is ready.
    Ready,
    /// No solution possible for the bow or stern tubes (`aft`).
    Cannot {
        /// For the stern tubes.
        aft: bool,
    },
}

/// The sound man's answers to the hydrophone orders (the sonar operator's menu and the
/// packs' keys; strings 4900, 4912–4923).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum HydrophoneReport {
    /// Back on the all-round sweep (4900).
    Sweeping,
    /// The nearest sound contact: type, speed, aspect, bearing, range (4912; the nearest
    /// warship: 4922).
    Nearest {
        /// The contact.
        contact: SoundContactView,
        /// Asked for the nearest warship.
        warship: bool,
    },
    /// Nothing heard (4913; no warship heard: 4923).
    NoContact {
        /// Asked for a warship.
        warship: bool,
    },
    /// Tracking a contact: type, bearing, change word, aspect (4919).
    Following(SoundContactView, SpeedChange),
    /// The followed contact moved: type, bearing, speed, aspect (4920).
    NowOn(SoundContactView),
    /// The followed contact is no longer heard: type, last bearing (4921).
    Lost {
        /// Its class.
        class: ContactClass,
        /// Its last bearing (radians off the bow).
        bearing: f64,
    },
}

/// One report of the crew.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Report {
    // Order echoes (the crew acknowledges the captain's order).
    /// A telegraph step echoed.
    Telegraph(EngineOrder),
    /// A set speed echoed (knots).
    SetSpeed(u32),
    /// The crash dive echoed.
    CrashDive,
    /// The blow order echoed.
    BlowBallast,
    /// A new course echoed (degrees).
    NewCourse(u32),
    /// Rudder order, whole degrees, positive to starboard: hard over, a number of degrees
    /// to a side, or amidships.
    Rudder(i32),
    /// A new depth echoed (metres).
    NewDepth(u32),
    /// The periscope depth order echoed.
    PeriscopeDepth,
    /// The snorkel depth order echoed.
    SnorkelDepth,
    /// The surface order echoed.
    Surface,
    /// The snorkel raised (true) or lowered.
    Snorkel(bool),
    /// An ordered depth was reached (metres).
    CurrentDepth(u32),
    /// Silent running ordered.
    RigSilent,
    /// Silent running ended.
    SecureSilent,
    // Weapons.
    /// A tube fired (tube index from 0).
    FiringTube(u8),
    /// The fired torpedo runs (our reading of string 706).
    TorpedoRunning,
    /// A torpedo hit.
    TorpedoImpact,
    /// A dud torpedo.
    TorpedoDud,
    /// A torpedo missed.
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
    /// A tube ready (tube index from 0).
    TubeReady(u8),
    /// One tube's state in the asked tube report: ready, loading or empty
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
    /// A ship, submarine or aircraft sighted, with bearing and range word.
    Spotted {
        /// What.
        kind: Sighting,
        /// Bearing, whole degrees.
        bearing: u32,
        /// Range class.
        range: RangeClass,
    },
    /// An aircraft attacks the boat.
    AircraftAttacking,
    /// An aircraft shot down (no data string).
    AircraftShotDown,
    /// The packs' deck-container lines (no voice); only said where the data has the string.
    DeckWork(DeckWork),
    /// An aircraft dropped a homing torpedo (no data string; ours, watch officer).
    HomingTorpedoDropped,
    /// A refused move on the weapons page (string 721).
    TransferNotPossible,
    /// "Not enough crew in %s compartment, sir!" (716) for the diesel or electric room: the
    /// message log only, no speaker and no voice line.
    CrewShort(Compartment),
    /// The breathing air is spent and the crew lost (1950): the message log only, no speaker.
    AirSpent,
    /// The minutes to wait before a dive (strings 4823, with the alarm 4822; the packs): a
    /// dive refused while torpedoes come in from the deck containers ([`dive_wait_minutes`]).
    DiveWait {
        /// Whole minutes until the transfer is done.
        minutes: u32,
        /// A crash dive (the alarm form).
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
    /// A unit destroyed (enemy, friendly, neutral; string 4140): the navigator's log line when a ship is
    /// lost (observed by an agent playing the original stock game, 2026-12-12: the
    /// navigator's line about 2 s after the torpedo impact that broke a merchant in two).
    UnitDestroyed(Allegiance),
    // Sound room.
    /// A sound contact: type, speed, aspect, bearing off the bow, range word (string 815).
    SoundContact(SoundContactView),
    /// The sound man answers a hydrophone order or reports the contact he follows.
    Hydrophone(HydrophoneReport),
    /// Active sonar echo with bearing and range (no data string).
    SonarEcho {
        /// Bearing off the bow, whole degrees.
        bearing: u32,
        /// Range, metres.
        range: u32,
    },
    /// The enemy's sonar pings the boat.
    Pinging,
    // Radar room (the radio man works the sets).
    /// A radar contact with bearing and range word (string 814; voiced by the radio
    /// man as `Message_RA.cfg` message 0, the bearing and the range word).
    RadarContact {
        /// Bearing off the bow, whole degrees.
        bearing: u32,
        /// Range class.
        range: RangeClass,
    },
    /// Radar emissions detected (string 817; no voice line): the warning receiver hears
    /// enemy radar, new or growing stronger. No bearing (the observer, 2026-12-13).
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
    /// A decoy launched (string 4413; the chief's voice line).
    DeployingDecoys,
    /// Diesels to propulsion or to charging (strings 4406, 4407; the chief's
    /// voice lines): the propulsion mode ordered (`recharge`).
    Propulsion {
        /// Recharge mode (else standard).
        recharge: bool,
    },
    /// Target identification begun (string 4500; the weapons officer's voice line).
    IdentifyingTarget,
    /// The nearest visual contact's bearing and range (string 4616) or nothing in
    /// sight (4617): the watch officer's answer, bearing off the bow (whole degrees)
    /// and range (m, rounded as the set's officers round). No voice line in the data.
    NearestVisual(Option<(u32, u32)>),
    /// No decoys aboard (string 4414; no voice line).
    DecoysNotAvailable,
    /// Depth charges dropped.
    DepthCharges,
    /// A warship fires its guns at the boat.
    EnemyEngaging,
    /// A collision with another ship.
    Ramming,
    /// An enemy unit gained contact on the boat.
    SpottedUs,
    /// A man of the crew wounded or killed: the call for the medic (string 590; the
    /// weapons officer's file's message 7, `Meediiiiiic`).
    Medic,
    /// A man of the crew wounded or killed: "Men down on the deck!" (string 591; the
    /// weapons officer's file's message 6).
    MenDown,
    /// The boat detected (string 601; OAE words it as a possibility;
    /// the weapons officer's voice line): the enemy noticed the boat's radar
    /// (`SimEventKind::RadarIntercepted`; *our choice* to tell the player).
    RadarDetected,
    /// Shells or bombs hit the boat.
    UnderAttack,
    /// A torpedo of the enemy runs towards the boat (the sound man's mod-added line; no
    /// data string).
    IncomingTorpedo,
    /// Smoke of a convoy on the horizon (the watch officer's mod-added line; no data
    /// string).
    SmokeOnHorizon,
    /// A line of the packs' own rules from the set's menu text (fog warning, the sea
    /// holding the tube work, an aircraft torpedo hit, the escorts out of charges).
    Pack(PackLine),
    // Damage.
    /// The hull hit.
    HullDamaged,
    /// The boat taking damage.
    TakingDamage,
    /// Flooding: some, heavy, critical (0, 1, 2).
    Flooding(u8),
    /// Flooding in a compartment (damage zone index).
    FloodingIn(u8),
    /// A compartment destroyed (damage zone index).
    CompartmentDestroyed(u8),
    /// A hull compartment's structure is whole again (damage
    /// zone index; the location's name, `636 + id`).
    CompartmentRepaired(u8),
    /// A hull compartment's structure took damage (damage zone
    /// index; the location's name).
    CompartmentDamaged(u8),
    /// A piece of equipment damaged or destroyed (by damage slot, the
    /// name `451 + slot`).
    Equipment {
        /// Damage slot.
        slot: u16,
        /// Destroyed rather than damaged.
        destroyed: bool,
    },
    /// A piece of equipment back in service (repaired, ready or intact by the data's voice line for
    /// the slot, `speech::phrases::repaired_template`).
    EquipmentRepaired(u16),
    /// The flooding cannot be stopped.
    FloodingUncontrolled,
    /// An asked damage report with nothing damaged (string 41; no
    /// voice line): the weapons officer's (`WP_Report_damage`) or the watch officer's
    /// (`watch`, `WA_Report_damage`).
    NoDamage {
        /// The watch officer's report (else the weapons officer's).
        watch: bool,
    },
    /// A star shell lit the sea in sight (no data string).
    StarShell,
    /// The gunners answer a gun order: fire at will or hold fire (deck gun or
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
    /// The boat touched the sea floor (the navigator's shallow-water
    /// voice line; the data has no line for touching the bottom).
    ShallowWaters,
    /// The water under the keel in metres: asked for, or little water under a submerged boat.
    DepthUnderKeel(u32),
    /// The weather getting better or worse (the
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
    /// A boat system damaged or destroyed.
    System {
        /// The system.
        system: BoatSystem,
        /// Destroyed rather than damaged.
        destroyed: bool,
    },
    /// Approaching crush depth.
    CriticalDepth,
    /// Below crush depth.
    TooDeep,
    /// Flank ordered with the diesels running under the packs' overload rule: the chief
    /// engineer's warning (text only).
    OverloadWarning,
    /// The battery charge fell to a step (percent).
    BatteryLow(u32),
    /// The battery is flat.
    BatteryEmpty,
    /// The battery charge rose to a step (percent).
    BatteryRecharged(u32),
    /// The fuel left (percent), with the range in nautical miles at the current
    /// speed when the captain asked (`range_nm`).
    Fuel {
        /// Fuel left, percent.
        percent: u32,
        /// Range left at the current speed (nautical miles), when asked.
        range_nm: Option<u32>,
    },
    /// The fuel is gone.
    FuelEmpty,
    /// The oxygen fell to a step (percent; `supplies::Atmosphere::reserve`).
    OxygenLow(u32),
    /// The oxygen is gone; the boat must surface.
    OxygenOut,
    /// The oxygen reserve (percent; asked, or restored to a step).
    OxygenReserve(u32),
    /// The packs' oxygen model: the oxygen content fell to NN % (whole percent).
    OxygenPercent(u32),
    /// The packs' oxygen model: the oxygen is back to normal (21 %) after venting.
    OxygenNormal,
    /// The packs' oxygen model: the oxygen is down to the limit (17.5 %); the bottles take
    /// over.
    OxygenLimit,
    /// The compressed air fell to a step (percent).
    AirLow(u32),
    /// The compressed air is gone.
    AirEmpty,
    /// The compressed air reserve (percent; asked, or restored to a step).
    AirReserve(u32),
    // Not said by an officer.
    /// The player's boat lost.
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

/// The bearing off the boat's bow (radians clockwise, 0 to a full turn) of what lies at the
/// compass bearing `bearing`: how the crew reports every contact, and how the optics, the
/// hydrophone's dial and the guns are turned. Without a player's boat in `snap` the bearing
/// as it is.
pub fn off_bow(snap: &Snapshot, bearing: f64) -> f64 {
    let own = snap.player.as_ref().and_then(|p| snap.unit(p.id));
    (bearing - own.map_or(0.0, |u| u.heading)).rem_euclid(std::f64::consts::TAU)
}

/// A sound contact as the sound man reports it: its bearing [`off_bow`].
pub fn heard_off_bow(snap: &Snapshot, contact: SoundContactView) -> SoundContactView {
    SoundContactView {
        bearing: off_bow(snap, contact.bearing),
        ..contact
    }
}

/// Whole degrees from radians (360 reads as 0): a course, or a bearing.
pub fn whole_degrees(radians: f64) -> u32 {
    compass_degrees(radians).round() as u32 % 360
}

/// The whole minutes a refused dive announces for a wait of `seconds`: the alarm line of a
/// crash dive (4822) gives the started minutes plus one, `floor(s / 60) + 1` (125 s read
/// 3; *reference*); the plain dive's line (4823) the minutes rounded up.
pub fn dive_wait_minutes(seconds: f64, alarm: bool) -> u32 {
    let minutes = seconds.max(0.0) / 60.0;
    if alarm {
        minutes.floor() as u32 + 1
    } else {
        minutes.ceil() as u32
    }
}

/// The report for a depth order: surface, periscope depth, snorkel depth or a new depth.
///
/// The periscope-depth report only for the periscope-depth order itself, which orders exactly the
/// boat's `PeriscopeDepth`; a depth clicked on the dial near it (11.6, 12.4 m) is repeated
/// as a depth in metres.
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
