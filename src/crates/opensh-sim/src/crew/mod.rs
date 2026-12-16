//! The boat's crew (design: `documentation/simulation/crew.md`, "Crew"; data:
//! `notes/content/rules/crew.md`; manual: `notes/manual/crew-and-damage.md`).
//!
//! The player's boat carries a [`Crew`]: men with rank, qualifications, morale, fatigue and
//! health, each in one compartment. A compartment's efficiency comes from the sum of its
//! men's effect compared with the `[COMPARTMENT]` thresholds (None / Minimal / Normal /
//! High); other systems read it through [`efficiency`] (1.0 = normal, 1.0 for units without
//! a crew). Fatigue follows `[FATIGUE_COEF]`; the manual's automatic moves (watch on the
//! bridge when surfaced, watch below while the guns are manned, engine crew to the electric
//! room on diving) run in [`update`]; the player moves men with [`CrewCommand`]s.
//!
//! - [`data`]: rules, boat layout and roster loading.
//! - [`model`]: effect sums, fatigue, moves.

pub mod arrange;
pub mod data;
pub mod model;
pub mod posts;
mod save;

use opensh_vfs::Vfs;

use crate::data::DataError;
use crate::event::SimEvent;
use crate::physics::SubmarineParams;
use crate::state::{ClassParams, SimState, UnitClass, UnitId};

pub use arrange::Arrangement;
pub use posts::Post;

pub use data::{
    BoatLayout, CrewRules, EfficiencyRow, FatigueRates, RankParams, load_crew, tier_for_crew_rating,
};

/// Number of compartment ids (`[FATIGUE_COEF]` blocks 0..11, menu strings 245..256).
pub const COMPARTMENTS: usize = 12;

/// A crew location. The ids are those of the rosters (`NrComp`), the `[SUBMARINEn]`
/// equipment tables and `[FATIGUE_COEF]` (one numbering; `notes/content/rules/crew.md`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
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
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CrewType {
    /// 0: seaman (grades 0..2).
    Sailor,
    /// 1: petty officer (grades 3..5).
    PettyOfficer,
    /// 2: officer (grades 6..8).
    Officer,
}

/// Health (roster `HealthStatus`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Health {
    /// 0.
    Healthy,
    /// 1: works at reduced effect, recovers in the quarters.
    Wounded,
    /// 2: occupies his slot until buried.
    Dead,
}

/// One man.
#[derive(Debug, Clone, PartialEq)]
pub struct CrewMember {
    /// Name (from the roster; never recorded in notes).
    pub name: String,
    /// Rank group.
    pub crew_type: CrewType,
    /// Grade: index of the `[CREW_n]` rank row.
    pub grade: u8,
    qualifications: u16,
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
    /// Hit points (the rank's `Hp` when healthy).
    pub hit_points: f64,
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
    /// His fatigue ceiling lies this far below the rank's `FatigueMax` (decorations:
    /// `Basic.cfg [MEDALS_CREW] DecreaseFatigueMax` per medal, *data*).
    pub fatigue_ceiling_cut: f64,
    /// He no longer tires (the packs' decoration rule, `tuning::CrewTuning`).
    pub fatigue_immune: bool,
    /// While he is alive in a compartment, its effect sum × (1 + this) (GWX's Knight's
    /// Cross, `tuning::CrewTuning::knights_cross_boost`; 0: none). Several holders in one
    /// compartment: the largest counts.
    pub compartment_boost: f64,
}

impl CrewMember {
    /// A man of a rank: rested, full morale and hit points, no qualification, no place.
    pub fn new(name: impl Into<String>, crew_type: CrewType, grade: u8, rank: &RankParams) -> Self {
        Self {
            name: name.into(),
            crew_type,
            grade,
            qualifications: 0,
            experience: rank.experience,
            renown: 0.0,
            patrols: 0,
            morale: rank.morale_max,
            fatigue: rank.fatigue_min,
            health: Health::Healthy,
            hit_points: rank.hit_points,
            compartment: None,
            post: 0,
            roster_slot: 0,
            voice: 0,
            fatigue_ceiling_cut: 0.0,
            fatigue_immune: false,
            compartment_boost: 0.0,
        }
    }

    /// Adds a qualification.
    pub fn add_qualification(&mut self, q: Qualification) {
        self.qualifications |= q.bit();
    }

    /// Holds a qualification.
    pub fn has(&self, q: Qualification) -> bool {
        self.qualifications & q.bit() != 0
    }

    /// His qualifications in id order.
    pub fn qualifications(&self) -> Vec<Qualification> {
        Qualification::ALL
            .into_iter()
            .filter(|q| self.has(*q))
            .collect()
    }

    /// Alive (wounded or healthy).
    pub fn alive(&self) -> bool {
        self.health != Health::Dead
    }
}

/// The four efficiency states of the manual.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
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
    /// Multiplier for the compartment's systems (1.0 = normal). *(guess: the manual names
    /// the states only; None stops the system.)*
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
    /// times are the fresh-crew times): None 0, Minimal 1/3, Normal 2/3, High 1. *(Fitted:
    /// the observer, 2026-12-12, from play: fresh crew 8 min, a tired room 12, a badly
    /// undermanned one 24 with realistic reload on; and the observation of 120 s at the
    /// default crew with it off, a fresh crew taking 80 s.)*
    pub fn reload_speed(self) -> f64 {
        match self {
            EfficiencyLevel::None => 0.0,
            EfficiencyLevel::Minimal => 1.0 / 3.0,
            EfficiencyLevel::Normal => 2.0 / 3.0,
            EfficiencyLevel::High => 1.0,
        }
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
    /// boat silhouette, manual p. 24); `None` lets it go where it is needed most
    /// (`damage::repair::assign`).
    Repair(Option<Compartment>),
    /// One of the crew page's six squares: the whole crew moves into the rooms the
    /// situation needs ([`Arrangement`]); one of the other state does nothing, silently.
    Arrange(Arrangement),
}

/// Why a crew order was refused (the game's messages).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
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
#[derive(Debug, Clone, Copy, PartialEq)]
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
#[derive(Debug, Clone, PartialEq)]
pub struct Crew {
    /// Rules of the data set.
    pub rules: CrewRules,
    /// The boat's compartments.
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
    /// The men up on deck with the crew on deck ([`Crew::on_deck`]).
    on_deck: Vec<u16>,
    /// When the crew on deck last came up (the fitting's change tick) for the men in
    /// `on_deck`; `None` while they are below.
    deck_since: Option<crate::time::Tick>,
}

impl Crew {
    /// Places roster men: each in his `NrComp` compartment while it has a free slot; men of
    /// a compartment the boat lacks, or of a full one, go to the quarters (bow first);
    /// `NrComp = -1` men stay ashore.
    pub fn new(rules: CrewRules, layout: BoatLayout, roster: Vec<data::RosterEntry>) -> Self {
        let mut crew = Self {
            rules,
            layout,
            members: Vec::new(),
            ashore: 0,
            status: [CompartmentStatus::default(); COMPARTMENTS],
            surfaced: None,
            guns_manned: false,
            watch_below: Vec::new(),
            engine_moved: Vec::new(),
            guns_firing: [false; 2],
            repairing: false,
            torpedoes: Vec::new(),
            hit: Vec::new(),
            last_refusal: None,
            full: [0.0; COMPARTMENTS],
            on_deck: Vec::new(),
            deck_since: None,
        };
        for entry in roster {
            if entry.compartment < 0 {
                crew.ashore += 1;
                continue;
            }
            let mut m = entry.member;
            let wanted = Compartment::from_id(entry.compartment)
                .filter(|c| crew.layout.has(*c) && crew.free(*c) > 0);
            let place = wanted.or_else(|| crew.free_quarters()).unwrap_or_else(|| {
                tracing::warn!(
                    slot = m.roster_slot,
                    "no free slot for a crewman: bow quarters"
                );
                Compartment::BowQuarters
            });
            m.compartment = Some(place);
            crew.members.push(m);
            crew.recount();
        }
        // Gun crews placed by the roster are the start state, not an order to man the guns:
        // the watch stays on the bridge (stock rosters man bridge and guns together).
        crew.guns_manned =
            crew.status(Compartment::DeckGun).men + crew.status(Compartment::Flak).men > 0;
        crew.recompute();
        for m in &crew.members {
            if let Some(c) = m.compartment {
                let fresh = CrewMember {
                    fatigue: crew.rules.rank(m.grade).fatigue_min,
                    health: Health::Healthy,
                    ..m.clone()
                };
                crew.full[c.id()] += crew.effect(&fresh, c);
            }
        }
        crew
    }

    /// Strength of a compartment's crew against its full fresh crew, for work that scales
    /// in proportion (repairs, `damage::repair`): the men's effect now (fatigue, morale,
    /// wounds, deaths and moves count) over the effect of the men placed there at the start,
    /// fresh and healthy; a compartment manned by nobody at the start is measured against
    /// its slots filled with unit-effect men. 0 = unmanned. Can exceed 1 with extra men.
    pub fn strength(&self, c: Compartment) -> f64 {
        let reference = if self.full[c.id()] > 0.0 {
            self.full[c.id()]
        } else {
            f64::from(self.layout.capacity(c))
        };
        if reference > 0.0 {
            (self.status(c).effect / reference).max(0.0)
        } else {
            0.0
        }
    }

    /// Cached state of a compartment.
    pub fn status(&self, c: Compartment) -> CompartmentStatus {
        self.status[c.id()]
    }

    /// Efficiency multiplier of a compartment (1.0 = Normal).
    pub fn factor(&self, c: Compartment) -> f64 {
        self.status(c).level.factor()
    }

    /// Indices of the men in a compartment, in roster order.
    pub fn members_in(&self, c: Compartment) -> Vec<u16> {
        self.members
            .iter()
            .enumerate()
            .filter(|(_, m)| m.compartment == Some(c))
            .map(|(i, _)| i as u16)
            .collect()
    }

    /// Free slots of a compartment.
    pub fn free(&self, c: Compartment) -> u32 {
        self.layout.capacity(c).saturating_sub(self.status(c).men)
    }

    /// The reason the last crew order was refused, if it was.
    pub fn last_refusal(&self) -> Option<CrewRefusal> {
        self.last_refusal
    }

    /// The men up on deck with the crew on deck (`fittings`), indices into
    /// [`Crew::members`]: men of the quarters, who keep their places there.
    pub fn on_deck(&self) -> &[u16] {
        &self.on_deck
    }

    /// Follows the boat's crew on deck: `up` the tick they last came up (`None`: below).
    /// Coming up takes `men` (officers, men) healthy men from the quarters, in roster
    /// order, as many as are there; a man ordered out of the quarters leaves the deck; the
    /// wounded and the dead stay on it until the crew goes below.
    pub(crate) fn follow_deck(&mut self, up: Option<crate::time::Tick>, men: [u8; 2]) {
        let Some(since) = up else {
            self.on_deck.clear();
            self.deck_since = None;
            return;
        };
        if self.deck_since != Some(since) {
            self.deck_since = Some(since);
            self.on_deck.clear();
            for (want, officer) in [(men[0], true), (men[1], false)] {
                let picks: Vec<u16> = self
                    .members
                    .iter()
                    .enumerate()
                    .filter(|(_, m)| {
                        m.compartment.is_some_and(Compartment::is_quarters)
                            && m.health == Health::Healthy
                            && (m.crew_type == CrewType::Officer) == officer
                    })
                    .map(|(i, _)| i as u16)
                    .take(usize::from(want))
                    .collect();
                self.on_deck.extend(picks);
            }
        }
        let members = &self.members;
        self.on_deck.retain(|&m| {
            members
                .get(usize::from(m))
                .and_then(|m| m.compartment)
                .is_some_and(Compartment::is_quarters)
        });
    }

    /// The thresholds of a compartment.
    pub fn row(&self, c: Compartment) -> Option<EfficiencyRow> {
        self.rules.row(self.layout.capacity(c))
    }

    /// Effect of one man in a compartment. A man holding the compartment's qualification
    /// counts with his rank's `QualEffect`, any other man 1 *(guess: the name; the manual:
    /// specialists raise the efficiency)*; times `1 − CoefFatigue·fatigue` and
    /// `1 − CoefMorale·(MoraleMax − morale)` *(guess: the keys' names)*; a wounded man
    /// counts half *(guess)*, a dead one not at all.
    pub fn effect(&self, m: &CrewMember, c: Compartment) -> f64 {
        let rank = self.rules.rank(m.grade);
        let base = if m.has(c.qualification()) {
            rank.qual_effect.max(0.0)
        } else {
            1.0
        };
        let health = match m.health {
            Health::Healthy => 1.0,
            Health::Wounded => WOUNDED_EFFECT,
            Health::Dead => 0.0,
        };
        let fatigue = (1.0 - rank.coef_fatigue * m.fatigue).max(0.0);
        let morale = (1.0 - rank.coef_morale * (rank.morale_max - m.morale).max(0.0)).max(0.0);
        base * health * fatigue * morale
    }

    /// Sets whether the guns are firing (fatigue of the gun crews; the gun system's hook).
    pub fn set_guns_firing(&mut self, deck: bool, flak: bool) {
        self.guns_firing = [deck, flak];
    }

    /// Sets whether the damage-control team is repairing (its fatigue; the damage hook).
    pub fn set_repairing(&mut self, repairing: bool) {
        self.repairing = repairing;
    }

    /// Wounds a man by `damage` hit points; at 0 he dies. The crew's morale changes by the
    /// rank's `Wounded` / `Dead`. Returns his health afterwards (`None`: no such man).
    pub fn wound(&mut self, member: u16, damage: f64) -> Option<Health> {
        let m = self.members.get_mut(usize::from(member))?;
        if !m.alive() {
            return Some(Health::Dead);
        }
        m.hit_points = (m.hit_points - damage.max(0.0)).max(0.0);
        m.health = if m.hit_points <= 0.0 {
            Health::Dead
        } else {
            Health::Wounded
        };
        let health = m.health;
        let dead = health == Health::Dead;
        self.change_morale(|r| if dead { r.dead } else { r.wounded });
        self.recompute();
        Some(health)
    }

    /// Kills a man (a hit point loss of all he has).
    pub fn kill(&mut self, member: u16) -> Option<Health> {
        let hp = self.members.get(usize::from(member))?.hit_points;
        self.wound(member, hp.max(1.0))
    }

    /// Changes every living man's morale by his rank's value, clamped to the rank.
    fn change_morale(&mut self, by: impl Fn(&RankParams) -> f64) {
        for m in &mut self.members {
            if m.alive() && m.compartment.is_some() {
                let r = self.rules.rank(m.grade);
                m.morale = (m.morale + by(&r)).clamp(r.morale_min, r.morale_max.max(r.morale_min));
            }
        }
    }
}

/// Effect of a wounded man relative to a healthy one. *(guess)*
pub const WOUNDED_EFFECT: f64 = 0.5;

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

/// Loads the player's crew from the roster of its boat type and the tier of its mission
/// `CrewRating` ([`tier_for_crew_rating`]) and assigns it. `Ok(None)` if there is no player
/// submarine.
pub fn load_player_crew(
    vfs: &Vfs,
    state: &mut SimState,
    crew_rating: i64,
) -> Result<Option<UnitId>, DataError> {
    let Some(player) = state.player() else {
        return Ok(None);
    };
    let class = state.class_of(player);
    if !matches!(class.params, ClassParams::Submarine(_)) {
        return Ok(None);
    }
    // The boat's equipment comes from the same `[SUBMARINEn]` section (damage control).
    if let Err(e) = crate::damage::load_equipment(vfs, state, player) {
        tracing::warn!(error = %e, "boat equipment not loaded; stock Type VII table");
    }
    let class = state.class_of(player);
    let crew = load_crew(vfs, &class.name.clone(), tier_for_crew_rating(crew_rating))?;
    state.crew.assign(player, crew);
    Ok(Some(player))
}

/// Efficiency of the unit's crew for a system: 1.0 = normal; 0 = not manned; 1.0 for a
/// unit without a crew. Multiply the system's rate by it (see `documentation/simulation/crew.md`, "Crew").
pub fn efficiency(state: &SimState, unit: UnitId, system: System) -> f64 {
    let Some(crew) = state.crew.get(unit) else {
        return 1.0;
    };
    let surfaced = state
        .bodies
        .get(unit.index())
        .is_none_or(SubmarineParams::surfaced);
    let c = system.compartment(surfaced);
    if !crew.layout.has(c) {
        return 1.0;
    }
    crew.factor(c)
}

/// Speed of a torpedo-room system (reload) of the unit's crew: see
/// [`EfficiencyLevel::reload_speed`] and [`under_manned_reload_speed`]; 1.0 for a unit
/// without a crew.
pub fn reload_speed(state: &SimState, unit: UnitId, system: System) -> f64 {
    let Some(crew) = state.crew.get(unit) else {
        return 1.0;
    };
    let surfaced = state
        .bodies
        .get(unit.index())
        .is_none_or(SubmarineParams::surfaced);
    let c = system.compartment(surfaced);
    if !crew.layout.has(c) {
        return 1.0;
    }
    let status = crew.status(c);
    match status.level {
        EfficiencyLevel::None => {
            under_manned_reload_speed(status.effect, crew.row(c).map(|r| r.intervals[0]))
        }
        level => level.reload_speed(),
    }
}

/// Reload speed of a torpedo room below the data's `Interval1` (the None state) but with
/// men in it: the Minimal speed scaled by the room's effect over `Interval1`, so the time
/// grows with how many men are short; 0 with nobody working there (or no threshold).
/// *Our choice*: the data gives the thresholds of the four states, no minimum crew for a
/// reload; the original's Type IIA starts its careers with 5 men in an 11-place bow room
/// (effect about 5 against `Interval1` 6.1, `notes/observed/crew/crew-screen.md`), which
/// a game where None stopped the reload would leave unable to reload at all.
pub fn under_manned_reload_speed(effect: f64, interval1: Option<f64>) -> f64 {
    match interval1 {
        Some(a) if a > 0.0 && effect > 0.0 => {
            EfficiencyLevel::Minimal.reload_speed() * (effect / a).min(1.0)
        }
        _ => 0.0,
    }
}

/// Applies a crew order to a unit's crew, between ticks (the refusal is also kept for the
/// view). Crew orders are not yet a [`crate::Command`] variant: that needs a no-op arm in
/// the physics order match (`documentation/simulation/crew.md`, "Crew", integration).
pub fn apply_command(
    state: &mut SimState,
    unit: UnitId,
    command: CrewCommand,
) -> Result<(), CrewRefusal> {
    if let CrewCommand::Repair(target) = command {
        let result = crate::damage::repair::assign(state, unit, target);
        if let Some(crew) = state.crew.get_mut(unit) {
            crew.last_refusal = result.err();
        }
        return result;
    }
    let env = model::Env::of(state, unit);
    // An arrangement skips a room practically destroyed or full of water (silently).
    if let CrewCommand::Arrange(a) = command {
        let skip = arrange::ruined_rooms(state, unit);
        if let Some(crew) = state.crew.get_mut(unit) {
            crew.arrange(a, &env, &skip);
            crew.last_refusal = None;
        }
        return Ok(());
    }
    // Men are not sent into a destroyed or flooded compartment (`damage::repair::blocked`).
    let into = match command {
        CrewCommand::Man(c) | CrewCommand::Station(c) => Some(c),
        CrewCommand::MoveCompartment { to, .. } | CrewCommand::MoveMember { to, .. } => Some(to),
        _ => None,
    };
    let blocked = into.and_then(|c| crate::damage::repair::blocked(state, unit, c));
    let Some(crew) = state.crew.get_mut(unit) else {
        return Err(CrewRefusal::NotAccessible);
    };
    let result = match blocked {
        Some(r) => Err(r),
        None => crew.command(command, &env),
    };
    if let Err(r) = result {
        tracing::debug!(?command, refusal = ?r, "crew order refused");
    }
    crew.last_refusal = result.err();
    result
}

/// Automatic moves, fatigue, recovery and morale for every crew (after physics and
/// weapons: reads the boat's depth and the tick's torpedo events from `first` on).
pub fn update(state: &mut SimState, first: usize, events: &[SimEvent]) {
    for unit in state.live_ids() {
        if state.crew.get(unit).is_none() || !state.units[unit.index()].alive {
            continue;
        }
        let env = model::Env::of(state, unit);
        let fittings = state.fittings.get(unit);
        let deck = fittings.crew_on_deck.then(|| {
            fittings.changed[crate::fittings::Fitting::CrewOnDeck.index()]
                .unwrap_or(crate::time::Tick(0))
        });
        let men = match &state.class_of(unit).params {
            crate::state::ClassParams::Submarine(p) => p.fittings.deck_men(),
            _ => [0, 0],
        };
        if let Some(crew) = state.crew.get_mut(unit) {
            crew.tick(&env, unit, events.get(first..).unwrap_or(&[]));
            crew.follow_deck(deck, men);
        }
    }
}

/// Snapshot of a crew for the crew-management (F7) screen.
#[derive(Debug, Clone, PartialEq)]
pub struct CrewView {
    /// Compartments of the boat, in id order.
    pub compartments: Vec<CompartmentView>,
    /// Every man aboard (indices as in [`CrewCommand::MoveMember`]).
    pub members: Vec<CrewMemberView>,
    /// Roster men not aboard.
    pub ashore: u32,
    /// The reason the last crew order was refused.
    pub refusal: Option<CrewRefusal>,
    /// Officers' posts not held (the officer moved elsewhere or dead; [`Crew::at_post`]).
    pub away: Vec<Post>,
    /// Compartments the boat lists without places (shown by their title alone;
    /// [`data::BoatLayout::labels`]).
    pub labels: Vec<Compartment>,
    /// The voice of each post's man ([`Crew::post_holder`], his roster `VoiceIdx`), in
    /// [`Post::ALL`] order (`None`: nobody, or no voice given).
    pub voices: [Option<u8>; 6],
}

/// One compartment on the F7 screen.
#[derive(Debug, Clone, PartialEq)]
pub struct CompartmentView {
    /// Which.
    pub compartment: Compartment,
    /// Slots.
    pub capacity: u32,
    /// Men in it (indices into [`CrewView::members`]).
    pub crew: Vec<u16>,
    /// Efficiency state.
    pub level: EfficiencyLevel,
    /// Efficiency multiplier (1.0 = Normal).
    pub efficiency: f64,
    /// The green bar: effect sum / `Interval3`, 0..1 *(guess: the observed bars are
    /// continuous)*.
    pub bar: f64,
    /// Mean fatigue of the living men as a fraction of their maximum, 0..1.
    pub fatigue: f64,
}

/// One man on the F7 screen.
#[derive(Debug, Clone, PartialEq)]
pub struct CrewMemberView {
    /// Name.
    pub name: String,
    /// Rank group.
    pub crew_type: CrewType,
    /// Grade 0..8.
    pub grade: u8,
    /// Qualifications.
    pub qualifications: Vec<Qualification>,
    /// Morale as a fraction of the rank's maximum, 0..1 (blue bar).
    pub morale: f64,
    /// Fatigue as a fraction of the rank's maximum, 0..1 (yellow/red bar).
    pub fatigue: f64,
    /// Health.
    pub health: Health,
    /// Where he is (`None`: buried).
    pub compartment: Option<Compartment>,
}

/// The crew view of a unit (`None` without a crew).
pub fn view(state: &SimState, unit: UnitId) -> Option<CrewView> {
    let crew = state.crew.get(unit)?;
    let frac = |v: f64, max: f64| {
        if max > 0.0 {
            (v / max).clamp(0.0, 1.0)
        } else {
            0.0
        }
    };
    let members = crew
        .members
        .iter()
        .map(|m| {
            let r = crew.rules.rank(m.grade);
            CrewMemberView {
                name: m.name.clone(),
                crew_type: m.crew_type,
                grade: m.grade,
                qualifications: m.qualifications(),
                morale: frac(m.morale, r.morale_max),
                fatigue: frac(m.fatigue, r.fatigue_max),
                health: m.health,
                compartment: m.compartment,
            }
        })
        .collect::<Vec<_>>();
    let compartments = Compartment::ALL
        .into_iter()
        .filter(|c| crew.layout.has(*c))
        .map(|c| {
            let s = crew.status(c);
            let ids = crew.members_in(c);
            let living: Vec<&CrewMemberView> = ids
                .iter()
                .map(|&i| &members[usize::from(i)])
                .filter(|m| m.health != Health::Dead)
                .collect();
            let fatigue = if living.is_empty() {
                0.0
            } else {
                living.iter().map(|m| m.fatigue).sum::<f64>() / living.len() as f64
            };
            CompartmentView {
                compartment: c,
                capacity: crew.layout.capacity(c),
                crew: ids,
                level: s.level,
                efficiency: s.level.factor(),
                bar: crew.row(c).map_or(0.0, |r| frac(s.effect, r.intervals[2])),
                fatigue,
            }
        })
        .collect();
    Some(CrewView {
        compartments,
        members,
        ashore: crew.ashore,
        refusal: crew.last_refusal,
        away: Post::ALL
            .into_iter()
            .filter(|p| !crew.at_post(*p))
            .collect(),
        labels: crew.layout.labels.clone(),
        voices: crew.post_voices(),
    })
}
