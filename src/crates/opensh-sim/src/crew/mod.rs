//! The boat's crew (design: `documentation/simulation/crew.md`, "Crew"; data:
//! `notes/content/rules/crew.md`).
//!
//! The player's boat carries a [`Crew`]: men with rank, qualifications, morale, fatigue and
//! health, each in one compartment. A compartment's efficiency comes from the sum of its
//! men's effect compared with the `[COMPARTMENT]` thresholds (None / Minimal / Normal /
//! High); other systems read it through [`efficiency`] (1.0 = normal, 1.0 for units without
//! a crew). Fatigue follows `[FATIGUE_COEF]`; the automatic moves (watch on the
//! bridge when surfaced, watch below while the guns are manned, engine crew to the electric
//! room on diving) run in [`update`]; the player moves men with [`CrewCommand`]s.
//!
//! - [`data`]: rules, boat layout and roster loading.
//! - [`model`]: effect sums, fatigue, moves.

pub mod arrange;
pub mod data;
pub mod model;
pub mod posts;
mod roster;
mod save;
mod tick;
mod view;

pub use tick::*;
pub use view::*;

use opensh_vfs::Vfs;

use crate::data::DataError;
use crate::event::SimEvent;
use crate::physics::SubmarineParams;
use crate::state::{ClassParams, SimState, UnitClass, UnitId};

pub use arrange::Arrangement;
pub use posts::Post;

pub use data::{
    BoatLayout, CrewRules, CrewSensorSwitches, EfficiencyRow, Exposure, FatigueRates, RankParams,
    load_crew, load_crew_for_year, tier_for_crew_rating, tier_for_year,
};

/// Number of compartment ids (`[FATIGUE_COEF]` blocks 0..11, menu strings 245..256).
pub const COMPARTMENTS: usize = 12;

/// A crew location. The ids are those of the rosters (`NrComp`), the `[SUBMARINEn]`
/// equipment tables and `[FATIGUE_COEF]` (one numbering; `notes/content/rules/crew.md`).
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
pub enum Compartment {
    /// 0: the bridge (tower watch, lookouts).
    Bridge,
    /// 1: radio and sonar room (radio, hydrophone).
    RadioRoom,
    /// 2: command room.
    CommandRoom,
    /// 3: diesel engines.
    DieselEngines,
    /// 4: electric engines.
    ElectricEngines,
    /// 5: bow torpedo room.
    BowTorpedo,
    /// 6: bow quarters.
    BowQuarters,
    /// 7: stern quarters.
    SternQuarters,
    /// 8: stern torpedo room.
    SternTorpedo,
    /// 9: deck gun ("deck casing").
    DeckGun,
    /// 10: flak guns.
    Flak,
    /// 11: damage-control (repair) team.
    DamageControl,
}

impl Compartment {
    /// All compartments in id order.
    pub const ALL: [Compartment; COMPARTMENTS] = [
        Compartment::Bridge,
        Compartment::RadioRoom,
        Compartment::CommandRoom,
        Compartment::DieselEngines,
        Compartment::ElectricEngines,
        Compartment::BowTorpedo,
        Compartment::BowQuarters,
        Compartment::SternQuarters,
        Compartment::SternTorpedo,
        Compartment::DeckGun,
        Compartment::Flak,
        Compartment::DamageControl,
    ];

    /// The data id.
    pub fn id(self) -> usize {
        self as usize
    }

    /// From a data id.
    pub fn from_id(id: i64) -> Option<Self> {
        usize::try_from(id)
            .ok()
            .and_then(|i| Self::ALL.get(i).copied())
    }

    /// The two quarters (rest and recovery).
    pub fn is_quarters(self) -> bool {
        matches!(self, Compartment::BowQuarters | Compartment::SternQuarters)
    }

    /// Outside the pressure hull: only manned when surfaced.
    pub fn is_outside(self) -> bool {
        matches!(
            self,
            Compartment::Bridge | Compartment::DeckGun | Compartment::Flak
        )
    }

    /// A gun position.
    pub fn is_gun(self) -> bool {
        matches!(self, Compartment::DeckGun | Compartment::Flak)
    }

    /// The qualification that counts here (data: roster petty officers and officers carry
    /// the matching one; `notes/content/rules/crew.md`).
    pub fn qualification(self) -> Qualification {
        match self {
            Compartment::Bridge => Qualification::Watch,
            Compartment::RadioRoom => Qualification::Radio,
            Compartment::CommandRoom => Qualification::Helmsman,
            Compartment::DieselEngines | Compartment::ElectricEngines => Qualification::Machinist,
            Compartment::BowTorpedo | Compartment::SternTorpedo => Qualification::Torpedoman,
            Compartment::BowQuarters | Compartment::SternQuarters => Qualification::Medic,
            Compartment::DeckGun => Qualification::Gunner,
            Compartment::Flak => Qualification::FlakGunner,
            Compartment::DamageControl => Qualification::Repair,
        }
    }
}

/// A qualification (roster `Qualification0..2` values 0..8; names from the menu strings).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Qualification {
    /// 0: watchman.
    Watch,
    /// 1: deck gunner.
    Gunner,
    /// 2: flak gunner.
    FlakGunner,
    /// 3: radioman (radio and sensors).
    Radio,
    /// 4: helmsman (command).
    Helmsman,
    /// 5: machinist (engines).
    Machinist,
    /// 6: torpedoman.
    Torpedoman,
    /// 7: medic.
    Medic,
    /// 8: repair (damage control).
    Repair,
}

impl Qualification {
    /// All, in id order.
    pub const ALL: [Qualification; 9] = [
        Qualification::Watch,
        Qualification::Gunner,
        Qualification::FlakGunner,
        Qualification::Radio,
        Qualification::Helmsman,
        Qualification::Machinist,
        Qualification::Torpedoman,
        Qualification::Medic,
        Qualification::Repair,
    ];

    /// From a data id.
    pub fn from_id(id: i64) -> Option<Self> {
        usize::try_from(id)
            .ok()
            .and_then(|i| Self::ALL.get(i).copied())
    }

    fn bit(self) -> u16 {
        1 << (self as u16)
    }

    /// The qualification a man's crew figure shows (one badge per figure, observed on the
    /// crew pages): the one his compartment counts when he holds it, else his first
    /// (*ours*: the observed badges match the compartment where they can).
    pub fn badge(held: &[Qualification], at: Option<Compartment>) -> Option<Qualification> {
        at.map(Compartment::qualification)
            .filter(|q| held.contains(q))
            .or_else(|| held.iter().min().copied())
    }
}

/// Rank group (roster `Type`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum CrewType {
    /// 0: seaman (grades 0..2).
    Sailor,
    /// 1: petty officer (grades 3..5).
    PettyOfficer,
    /// 2: officer (grades 6..8).
    Officer,
}

/// Health (roster `HealthStatus`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Health {
    /// 0.
    Healthy,
    /// 1: works at reduced effect, recovers in the quarters.
    Wounded,
    /// 2: occupies his slot until buried.
    Dead,
}

/// One man.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default = "CrewMember::blank")]
pub struct CrewMember {
    /// Name (from the roster; never recorded in notes).
    pub name: String,
    /// Rank group.
    pub crew_type: CrewType,
    /// Grade: index of the `[CREW_n]` rank row.
    pub grade: u8,
    qualifications: u16,
    /// The order the qualifications were stored in (roster `Qualification0..`, then those
    /// gained, added at the end; twoteam/crew_spec_two_team.md 3.2 (A)): ids as numbers. A
    /// save without it lists them in id order.
    qualification_order: Vec<u8>,
    /// Experience points.
    pub experience: f64,
    /// Renown (career).
    pub renown: f64,
    /// Patrols made.
    pub patrols: u32,
    /// Morale, within the rank's `MoraleMin..MoraleMax`.
    pub morale: f64,
    /// Fatigue, within the rank's `FatigueMin..FatigueMax`.
    pub fatigue: f64,
    /// Health.
    pub health: Health,
    /// Hit points: the rank's `Hp` plus [`CrewMember::hp_bonus`] when whole; one hit takes
    /// one ([`Crew::wound`]): wounded at [`WOUNDED_AT`] or below, dead at [`DEAD_AT`].
    pub hit_points: f64,
    /// Hit points his decorations add above the rank's `Hp` (`Basic.cfg [MEDALS_CREW]
    /// HpStep` / `HpStep1stClass`, *data*; the career's medals): his ceiling is
    /// [`CrewMember::max_hit_points`], kept through the bunks' healing.
    pub hp_bonus: f64,
    /// Where he is; `None` once buried.
    pub compartment: Option<Compartment>,
    /// Roster `Index`: the officer's post (non-zero for the officers of the bridge and the
    /// command room; meaning of the values unknown).
    pub post: u8,
    /// Roster slot number (`[CREW_MEMBER_n]`).
    pub roster_slot: u32,
    /// His voice: the roster's `VoiceIdx`, the numbered speech folder his reports are said
    /// in (0: none given).
    pub voice: u8,
    /// His fatigue ceiling is the rank's `FatigueMax` × (1 − this): a share (the Wound
    /// Badge's `Basic.cfg [MEDALS_CREW] DecreaseFatigueMax`, *data*; twoteam/
    /// crew_spec_two_team.md 5.3 (A)).
    pub fatigue_ceiling_cut: f64,
    /// His morale floor is the rank's `MoraleMin` × (1 + this): a share (the U-Boat War
    /// Badge's `IncreaseMoraleMin`, *data*; 5.3 (A)); morale found below it is raised to it.
    pub morale_floor_raise: f64,
    /// He holds the German Cross or the Knight's Cross: fatigue 0 and morale 1.0 whatever
    /// his rank (twoteam/crew_spec_two_team.md 5.3 (A)).
    pub fatigue_immune: bool,
}

impl CrewMember {
    /// A man of a rank: rested, full morale and hit points, no qualification, no place.
    pub fn new(name: impl Into<String>, crew_type: CrewType, grade: u8, rank: &RankParams) -> Self {
        Self {
            name: name.into(),
            crew_type,
            grade,
            qualifications: 0,
            qualification_order: Vec::new(),
            experience: rank.experience,
            renown: 0.0,
            patrols: 0,
            morale: rank.morale_max,
            fatigue: rank.fatigue_min,
            health: Health::Healthy,
            hit_points: rank.hit_points,
            hp_bonus: 0.0,
            compartment: None,
            post: 0,
            roster_slot: 0,
            voice: 0,
            fatigue_ceiling_cut: 0.0,
            morale_floor_raise: 0.0,
            fatigue_immune: false,
        }
    }

    /// Adds a qualification.
    pub fn add_qualification(&mut self, q: Qualification) {
        if !self.has(q) {
            self.qualification_order.push(q as u8);
        }
        self.qualifications |= q.bit();
    }

    /// Holds a qualification.
    pub fn has(&self, q: Qualification) -> bool {
        self.qualifications & q.bit() != 0
    }

    /// His qualifications as his own list stores them, the first entry first (a save that
    /// lacks the order gives them in id order).
    pub fn qualifications(&self) -> Vec<Qualification> {
        let mut out: Vec<Qualification> = self
            .qualification_order
            .iter()
            .filter_map(|&i| Qualification::from_id(i64::from(i)))
            .filter(|q| self.has(*q))
            .collect();
        for q in Qualification::ALL {
            if self.has(q) && !out.contains(&q) {
                out.push(q);
            }
        }
        out
    }

    /// The first of [`Self::qualifications`] without building the list (the crew's effect
    /// sums ask for it every tick).
    pub fn first_qualification(&self) -> Option<Qualification> {
        self.qualification_order
            .iter()
            .filter_map(|&i| Qualification::from_id(i64::from(i)))
            .find(|q| self.has(*q))
            .or_else(|| Qualification::ALL.into_iter().find(|q| self.has(*q)))
    }

    /// Alive (wounded or healthy).
    pub fn alive(&self) -> bool {
        self.health != Health::Dead
    }

    /// His hit points when whole: the rank's `Hp` plus his decorations' [`Self::hp_bonus`].
    pub fn max_hit_points(&self, rank: &RankParams) -> f64 {
        rank.hit_points + self.hp_bonus.max(0.0)
    }

    /// Whether a hit in his room still reaches him: alive and not yet below
    /// [`WOUNDED_AT`] (a man below it takes no more, [`Crew::hit_by_damage`]).
    pub fn takes_hits(&self) -> bool {
        self.alive() && self.hit_points >= WOUNDED_AT
    }
}

/// The four efficiency states of the manual.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
pub enum EfficiencyLevel {
    /// No crew, or below `Interval1`.
    None,
    /// `Interval1..Interval2`.
    Minimal,
    /// `Interval2..Interval3`.
    Normal,
    /// `Interval3` and above.
    High,
}

impl EfficiencyLevel {
    /// The level's value in play: None 0, Minimal 0.33, Normal 0.66, High 1.0
    /// (twoteam/crew_spec_two_team.md 3.4 (A)); the torpedo rooms' reload pace (7.1) and the
    /// radio room's single men's sensor factors (7.3).
    pub fn value(self) -> f64 {
        match self {
            EfficiencyLevel::None => 0.0,
            EfficiencyLevel::Minimal => 1.0 / 3.0,
            EfficiencyLevel::Normal => 2.0 / 3.0,
            EfficiencyLevel::High => 1.0,
        }
    }

    /// OpenSH's older multiplier, kept where the specification finds no crew effect yet to
    /// observe (diving and steering, twoteam/crew_spec_two_team.md 7.6 (A?)) and for the
    /// damage code's local crews: None 0, Minimal 0.5, Normal 1, High 1.25. *(guess)*
    pub fn factor(self) -> f64 {
        match self {
            EfficiencyLevel::None => 0.0,
            EfficiencyLevel::Minimal => 0.5,
            EfficiencyLevel::Normal => 1.0,
            EfficiencyLevel::High => 1.25,
        }
    }
}

impl EfficiencyLevel {
    /// Speed of the torpedo room's reloads and transfers relative to a High crew (the work
    /// times are the fresh-crew times): the level's [`EfficiencyLevel::value`], None 0,
    /// Minimal 1/3, Normal 2/3, High 1 (twoteam/crew_spec_two_team.md 7.1 (A); the same as
    /// fitted to the observer's play, 2026-12-12: fresh crew 8 min, a tired room 12, a badly
    /// undermanned one 24 with realistic reload on; 120 s at the default crew with it off,
    /// a fresh crew taking 80 s).
    pub fn reload_speed(self) -> f64 {
        self.value()
    }
}

/// A boat system whose performance depends on a compartment's crew.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum System {
    /// Propulsion now: the diesel room surfaced, the electric room submerged.
    Propulsion,
    /// Diesel engines.
    DieselEngines,
    /// Electric motors.
    ElectricEngines,
    /// Diving and depth keeping (planes, ballast, pumps): command room.
    Diving,
    /// Steering: command room.
    Steering,
    /// Bow tube reloading: bow torpedo room.
    BowReload,
    /// Stern tube reloading: stern torpedo room.
    SternReload,
    /// Visual search: the bridge watch when surfaced, the command room (periscope) when
    /// submerged.
    Lookouts,
    /// Hydrophone and sonar: radio room.
    Hydrophone,
    /// Radio: radio room.
    Radio,
    /// Deck gun.
    DeckGun,
    /// Flak guns.
    Flak,
    /// Repairs by the damage-control team.
    Repair,
}

impl System {
    /// The compartment that runs this system on a boat that is (not) surfaced.
    pub fn compartment(self, surfaced: bool) -> Compartment {
        match self {
            System::Propulsion if surfaced => Compartment::DieselEngines,
            System::Propulsion => Compartment::ElectricEngines,
            System::DieselEngines => Compartment::DieselEngines,
            System::ElectricEngines => Compartment::ElectricEngines,
            System::Diving | System::Steering => Compartment::CommandRoom,
            System::BowReload => Compartment::BowTorpedo,
            System::SternReload => Compartment::SternTorpedo,
            System::Lookouts if surfaced => Compartment::Bridge,
            System::Lookouts => Compartment::CommandRoom,
            System::Hydrophone | System::Radio => Compartment::RadioRoom,
            System::DeckGun => Compartment::DeckGun,
            System::Flak => Compartment::Flak,
            System::Repair => Compartment::DamageControl,
        }
    }
}

/// A crew order ([`apply_command`]): the crew-management screen's methods
/// (manual p. 23) and the watch officer's crew orders.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CrewCommand {
    /// Take enough men from the quarters to make the compartment work (double-click its
    /// name; also "man the deck gun / flak", "watch crew").
    Man(Compartment),
    /// Man a deck station from the quarters, every place, qualified men first (a
    /// double-click on the bridge, deck casing or flak title of the crew page; the observer,
    /// 2026-12-13, screenshots): the bridge sends the gun crews below, a gun the watch
    /// (its officer stays). Officers are not taken. Other compartments: as [`Self::Man`].
    Station(Compartment),
    /// Send the compartment's crew to the quarters (right-click its name).
    ToQuarters(Compartment),
    /// Move men from one compartment to another: as many as needed to make `to` work, or
    /// all of them (select `to`, right-click `from`).
    MoveCompartment {
        /// Where they come from.
        from: Compartment,
        /// Where they go.
        to: Compartment,
    },
    /// Move one man (by index into the crew list) to a compartment with a free slot.
    MoveMember {
        /// Index into [`Crew::members`].
        member: u16,
        /// Destination.
        to: Compartment,
    },
    /// Bury the dead (surfaced only).
    BuryDead,
    /// Send the damage-control team to a location (a click on the damage page's small
    /// boat silhouette, manual p. 24); `None` withdraws the order: the team stays idle (with
    /// the extra `auto_repair_team` it goes where it is needed most,
    /// `damage::repair::assign`).
    Repair(Option<Compartment>),
    /// One of the crew page's six squares: the whole crew moves into the rooms the
    /// situation needs ([`Arrangement`]); one of the other state does nothing, silently.
    Arrange(Arrangement),
}

/// Why a crew order was refused (the game's messages).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum CrewRefusal {
    /// The compartment is full (string 107).
    CompartmentFull,
    /// The quarters are full (401).
    QuartersFull,
    /// Nobody is free (402).
    NoCrewAvailable,
    /// A move within one compartment (403).
    SameCompartment,
    /// The man is in the quarters already (413).
    AlreadyInQuarters,
    /// Bridge or gun posts manned while submerged (715).
    Submerged,
    /// Guns manned in rough sea (404; moving men to the guns on the crew
    /// page).
    RoughWater,
    /// The sea is too rough for the deck gun (712; the order to man it).
    DeckGunRoughSea,
    /// The sea is too rough for the flak (713; the order to man it).
    FlakRoughSea,
    /// Bridge watch and gun crews at once (507); no longer given: by hand the original
    /// allows both (the observer, 2026-12-15).
    WatchAndGuns,
    /// A burial while submerged (405).
    BuryWhileSubmerged,
    /// The place cannot be reached (399; the boat has no such compartment, or no such man).
    NotAccessible,
    /// An extra order while its man is off his post ([`posts`]): the post's own line,
    /// 4970–4975 (helm, charts, weapon officer, radioman, sound station, watch officer).
    PostEmpty(Post),
    /// Recharge mode ordered submerged without the snorkel ("We have to surface, sir!",
    /// 4408; [`posts`]).
    RechargeSubmerged,
    /// The snorkel ordered on a boat without one, or raised too deep ("Snorkel not
    /// available!", 4417; [`posts`]).
    SnorkelNotAvailable,
    /// Too few men at the deck gun (647): fire at will with the deck gun not
    /// crewed ([`posts`]).
    DeckGunNotCrewed,
    /// The flak not manned (655): fire at will with the flak not crewed ([`posts`]).
    FlakNotActive,
    /// Too few men at the flak to work it (661): fire at will with men at the flak but
    /// not enough ([`posts`]; the observer, 2026-12-14).
    FlakCrewShort,
    /// A deck-gun order on a boat without a deck gun ("No deck gun available!", 4522; the
    /// observer, 2026-12-14).
    NoDeckGun,
    /// A flak order on a boat without flak ("No flak gun available!", 4523).
    NoFlakGun,
    /// An active-sonar order on a boat without one ("Sonar is off!", 4909; the observer,
    /// 2026-12-14: his best match).
    SonarOff,
    /// Too deep to launch (4527): a shot or a tube door opened with the keel
    /// below the boat's `TorpLaunchMaxDepth` (`weapons`; the observer, 2026-12-13,
    /// screenshot).
    TooDeepToLaunch,
    /// The damage-control team sent with no live man in it ("No repair team available",
    /// 504).
    NoRepairTeam,
    /// Nothing to repair where the damage-control team is sent ("No damage to repair", 41):
    /// no damage there, or only destroyed items, which are not repaired at sea.
    NoDamageToRepair,
    /// Men or the damage-control team sent into a flooded compartment ("Compartment
    /// flooded!", 381; [`crate::damage::repair::INACCESSIBLE_FLOODING`] full).
    CompartmentFlooded,
    /// The same into flooded quarters ("Quarters flooded!", 380).
    QuartersFlooded,
    /// Men or the damage-control team sent into a destroyed compartment
    /// ("Compartment destroyed!", 416).
    CompartmentDestroyed,
    /// The same into destroyed quarters ("Quarters destroyed!", 415).
    QuartersDestroyed,
    /// A dead man moved to the damage-control team ("Cannot assign dead crew to the
    /// repair team!", 409).
    DeadToRepairTeam,
    /// A wounded man moved to the damage-control team ("Cannot assign wounded crew to
    /// the repair team!", 410).
    WoundedToRepairTeam,
    /// The water under the keel (4705): a crash dive refused for too little water under
    /// the keel (`physics::refuse_dives`, `Tuning::crash_dive_keel`; the packs' text).
    ShallowCrashDive {
        /// Water under the keel (whole metres).
        under_keel: u32,
    },
}

/// Cached state of one compartment.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct CompartmentStatus {
    /// Men in it (dead included: they hold a slot).
    pub men: u32,
    /// Sum of the men's effect.
    pub effect: f64,
    /// Efficiency state.
    pub level: EfficiencyLevel,
}

impl Default for CompartmentStatus {
    fn default() -> Self {
        Self {
            men: 0,
            effect: 0.0,
            level: EfficiencyLevel::None,
        }
    }
}

/// A boat's crew.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default = "Crew::blank")]
pub struct Crew {
    /// Rules of the data set.
    #[serde(skip)]
    pub rules: CrewRules,
    /// The boat's compartments.
    #[serde(skip)]
    pub layout: BoatLayout,
    /// The men aboard, in roster order (indices are stable; the dead stay listed).
    pub members: Vec<CrewMember>,
    /// Roster men not aboard (`NrComp = -1`).
    pub ashore: u32,
    status: [CompartmentStatus; COMPARTMENTS],
    surfaced: Option<bool>,
    guns_manned: bool,
    watch_below: Vec<u16>,
    engine_moved: Vec<u16>,
    guns_firing: [bool; 2],
    repairing: bool,
    torpedoes: Vec<UnitId>,
    hit: Vec<UnitId>,
    last_refusal: Option<CrewRefusal>,
    /// Effect sum of each compartment's starting crew, fresh and healthy ([`Crew::strength`]).
    full: [f64; COMPARTMENTS],
    /// Men placed in each compartment at the start ([`Crew::started`]).
    started: [u32; COMPARTMENTS],
    /// The men up on deck with the crew on deck ([`Crew::on_deck`]).
    on_deck: Vec<u16>,
    /// When the crew on deck last came up (the fitting's change tick) for the men in
    /// `on_deck`; `None` while they are below.
    deck_since: Option<crate::time::Tick>,
    /// Rooms fully flooded or wrecked: zero efficiency whatever men stand in them
    /// (twoteam/behaviour_spec_two_team.md 1.4 (A)). Set each update from the damage state
    /// ([`Crew::set_ruined`]); not saved.
    #[serde(skip)]
    ruined: [bool; COMPARTMENTS],
    /// `Sensors.cfg`'s crew switches of the visual and sound senses (read with the crew;
    /// not saved).
    #[serde(skip)]
    pub sensor_switches: CrewSensorSwitches,
    /// The "not enough crew" warning (716) was given for the diesel / electric room and the
    /// level has not recovered since (saved).
    short_warned: [bool; 2],
    /// Each location's zone hit points (`Zones.cfg` `HitPoints` of the boat's compartment
    /// or outer zone, *data*; by compartment id, 0 for the team): the per-room count a
    /// rise in its damage share is multiplied by for the hits its men take
    /// ([`Crew::hit_by_damage`]). Read from the boat's damage row each update; saved.
    room_hit_points: [f64; COMPARTMENTS],
    /// Where the damage-control team works (`damage::RepairState::at`), read each update:
    /// its men share that room's hits ([`Crew::hit_by_damage`]). Saved.
    team_at: Option<Compartment>,
}

/// Hit points at or below which a man is wounded (while above [`DEAD_AT`]); one hit takes
/// one hit point, so a stock seaman (`Hp` 10) is wounded by his tenth hit (*reference*).
pub const WOUNDED_AT: f64 = 0.0;

/// Hit points at or below which a man is dead (*reference*); the dead are held there.
pub const DEAD_AT: f64 = -1.0;

/// Effect of a wounded man relative to a healthy one: none, a wounded man stops working
/// (twoteam/behaviour_spec_two_team.md 1.4 (A)).
pub const WOUNDED_EFFECT: f64 = 0.0;

/// Crews by unit (only the player's boat has one so far).
#[derive(Debug, Clone, Default)]
pub struct CrewState {
    rows: Vec<Option<Box<Crew>>>,
    /// Fatigue neither builds nor recovers ([`crate::Command::HoldFatigue`]: the game
    /// orders it above a data set's time compression, the GWX rule). Saved.
    pub fatigue_held: bool,
}

impl CrewState {
    /// Adds the unit's row (no crew).
    pub fn on_spawn(&mut self, _id: UnitId, _class: &UnitClass) {
        self.rows.push(None);
    }

    /// Gives a unit its crew.
    pub fn assign(&mut self, unit: UnitId, crew: Crew) {
        if let Some(row) = self.rows.get_mut(unit.index()) {
            *row = Some(Box::new(crew));
        }
    }

    /// The unit's crew.
    pub fn get(&self, unit: UnitId) -> Option<&Crew> {
        self.rows.get(unit.index()).and_then(|r| r.as_deref())
    }

    /// The unit's crew, mutable (damage and gun hooks).
    pub fn get_mut(&mut self, unit: UnitId) -> Option<&mut Crew> {
        self.rows
            .get_mut(unit.index())
            .and_then(|r| r.as_deref_mut())
    }
}
