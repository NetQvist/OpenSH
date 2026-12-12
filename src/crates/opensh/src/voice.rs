//! The officers' voice lines for the reports the event log prints
//! (`notes/content/sound-and-voice.md`, `documentation/audio.md`).
//!
//! A report becomes an utterance: a role and a sequence of phrase names, the parts of the
//! voice-line file names `<Role>_<Mood>_<Phrase>.ogg`. The sequences follow the slot lists
//! of the data's `Cfg/Message_*.cfg` (e.g. the sound man's contact report: `Contact`, the
//! type, `Closing`/`Moving_away`, `Bearing`, the digits, the range word); order echoes use
//! the phrase named like the order (`Ahead_Full`). Numbers are read digit by digit, the
//! last digit's `_end` file closing the number. Reports without a matching file stay text
//! only.
//!
//! Which recording is used: one voice set per role (our choice, the crew configs' voice
//! index is not read yet), the mood letter from the situation (`K` calm, `P` under attack,
//! `S` silent running; meaning Likely), falling back to the other moods and then the other
//! voice sets when a phrase is missing.

use opensh_audio::SpeechIndex;
use opensh_sim::EngineOrder;
use opensh_sim::damage::BoatSystem;
use opensh_sim::sensors::acoustic::{ContactClass, RangeClass};

/// An officer who speaks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Role {
    /// Chief engineer (`ChE`; `CE` in the log).
    ChiefEngineer,
    /// Weapons officer (`WeO`; `WE`).
    WeaponsOfficer,
    /// Sound man (`SoM`; `SO`).
    SoundMan,
    /// Watch officer (`WaO`; `WO`).
    WatchOfficer,
}

impl Role {
    /// The role code in the file names.
    pub fn code(self) -> &'static str {
        match self {
            Self::ChiefEngineer => "ChE",
            Self::WeaponsOfficer => "WeO",
            Self::SoundMan => "SoM",
            Self::WatchOfficer => "WaO",
        }
    }

    /// The voice set (numbered speech folder) of this officer (our choice: one actor each).
    pub fn voice_set(self) -> u32 {
        match self {
            Self::ChiefEngineer => 1,
            Self::WeaponsOfficer => 2,
            Self::SoundMan => 3,
            Self::WatchOfficer => 4,
        }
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

/// A spoken report (what the event log said, in structured form).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Report {
    /// Telegraph echo ("Ahead full").
    Telegraph(EngineOrder),
    /// "Crash dive".
    CrashDive,
    /// "New course NNN degrees!"
    NewCourse(u32),
    /// "New depth NN meters!"
    NewDepth(u32),
    /// "Periscope depth".
    PeriscopeDepth,
    /// "Surface the boat".
    Surface,
    /// "Current depth NN meters".
    CurrentDepth(u32),
    /// "Firing tube N, sir!" (tube index from 0).
    FiringTube(u8),
    /// "Torpedo Impact!"
    TorpedoImpact,
    /// "Torpedo is a dud, sir!"
    TorpedoDud,
    /// "Torpedo missed, sir!"
    TorpedoMissed,
    /// "Hull damaged, sir!"
    HullDamaged,
    /// "We're taking damage, sir!"
    TakingDamage,
    /// "Ship spotted, sir! Bearing NNN! <range> range!"
    ShipSpotted {
        /// Bearing, whole degrees.
        bearing: u32,
        /// Range class.
        range: RangeClass,
    },
    /// "Sound contact, sir! <type> <speed> <closing>! Bearing NNN! <range> range!"
    SoundContact {
        /// Warship or merchant.
        class: ContactClass,
        /// Range falling.
        closing: bool,
        /// Bearing, whole degrees.
        bearing: u32,
        /// Range class.
        range: RangeClass,
    },
    /// "Enemy is pinging us, sir!"
    Pinging,
    /// "Depth charges in the water, sir!"
    DepthCharges,
    /// "We have (heavy/critical) flooding, sir!" (0, 1, 2).
    Flooding(u8),
    /// "We are closing to critical depth, sir!"
    CriticalDepth,
    /// "Tube N ready, sir!" (tube index from 0).
    TubeReady(u8),
    /// "Rig for silent running".
    RigSilent,
    /// "<system> damaged/destroyed, sir!"
    System {
        /// The system.
        system: BoatSystem,
        /// Destroyed rather than damaged.
        destroyed: bool,
    },
    /// A ship is sinking (the log's "Target sunk").
    ShipSinking,
}

impl Report {
    /// True for reports said under attack (they pick the pressed mood).
    pub fn is_alarm(&self) -> bool {
        matches!(
            self,
            Self::HullDamaged
                | Self::TakingDamage
                | Self::DepthCharges
                | Self::Flooding(_)
                | Self::CriticalDepth
                | Self::CrashDive
                | Self::System { .. }
        )
    }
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

/// The phrase of a system report, if the data has one.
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

/// The utterance for a report, or `None` if no voice line matches it.
pub fn utterance(report: &Report) -> Option<Utterance> {
    use Part::Phrase as P;
    use Role::*;
    let (role, parts) = match *report {
        Report::Telegraph(t) => {
            let phrase = match t {
                EngineOrder::Stop => "All_Stop",
                EngineOrder::Slow => "Ahead_Slow",
                EngineOrder::OneThird => "Ahead_One_Third",
                EngineOrder::Standard => "Ahead_Standard",
                EngineOrder::Full => "Ahead_Full",
                EngineOrder::Flank => "Ahead_Flank",
                EngineOrder::SlowAstern => "Back_Slow",
                EngineOrder::HalfAstern => "Back_Standard",
                EngineOrder::FullAstern => "Back_Full",
            };
            (ChiefEngineer, vec![P(phrase)])
        }
        Report::CrashDive => (ChiefEngineer, vec![P("Crash_dive")]),
        Report::NewCourse(deg) => (
            ChiefEngineer,
            vec![P("New_course"), number(None, deg % 360, 3, Some("degrees"))],
        ),
        Report::NewDepth(m) => (
            ChiefEngineer,
            vec![P("New_depth"), number(None, m, 1, Some("meters"))],
        ),
        Report::PeriscopeDepth => (ChiefEngineer, vec![P("Periscope_depth")]),
        Report::Surface => (ChiefEngineer, vec![P("Surface_the_boat")]),
        Report::CurrentDepth(m) => (
            ChiefEngineer,
            vec![P("Current_depth"), number(None, m, 1, Some("meters"))],
        ),
        Report::FiringTube(t) => (WeaponsOfficer, vec![P(TUBE_FIRING.get(usize::from(t))?)]),
        Report::TorpedoImpact => (WeaponsOfficer, vec![P("Torpedo_impact")]),
        Report::TorpedoDud => (WeaponsOfficer, vec![P("Torpedo_is_a_dud_sir")]),
        Report::TorpedoMissed => (WeaponsOfficer, vec![P("Torpedo_missed_sir")]),
        Report::HullDamaged => (ChiefEngineer, vec![P("Hull_damaged_sir")]),
        Report::TakingDamage => (ChiefEngineer, vec![P("We're_taking_damage_sir")]),
        Report::ShipSpotted { bearing, range } => (
            WatchOfficer,
            vec![
                P("Ship_spotted"),
                number(Some("Bearing"), bearing % 360, 3, None),
                P(range_phrase(range)),
            ],
        ),
        Report::SoundContact {
            class,
            closing,
            bearing,
            range,
        } => (
            SoundMan,
            vec![
                P("Contact"),
                P(match class {
                    ContactClass::Warship => "Warship",
                    ContactClass::Merchant => "Merchant",
                }),
                P(if closing { "Closing" } else { "Moving_away" }),
                number(Some("Bearing"), bearing % 360, 3, None),
                P(range_phrase(range)),
            ],
        ),
        Report::Pinging => (SoundMan, vec![P("Enemy_is_pinging_us_sir")]),
        Report::DepthCharges => (SoundMan, vec![P("Depth_charges_in_the_water_sir")]),
        Report::Flooding(level) => (
            ChiefEngineer,
            vec![P(match level {
                0 => "We_have_flooding_sir",
                1 => "We_have_heavy_flooding_sir",
                _ => "We_have_critical_flooding_sir",
            })],
        ),
        Report::CriticalDepth => (
            ChiefEngineer,
            vec![P("We_are_closing_to_critical_depth_sir")],
        ),
        Report::TubeReady(t) => (WeaponsOfficer, vec![P(TUBE_READY.get(usize::from(t))?)]),
        Report::RigSilent => (ChiefEngineer, vec![P("Rig_for_silent_running")]),
        Report::System { system, destroyed } => {
            let (role, phrase) = system_phrase(system, destroyed)?;
            (role, vec![P(phrase)])
        }
        Report::ShipSinking => (SoundMan, vec![P("Ship_sinking")]),
    };
    Some(Utterance { role, parts })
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

/// The files to play for an utterance: the role's own voice set first, then the others;
/// within a set every phrase in `mood` or, failing that, another mood. A set that lacks a
/// phrase is skipped; a number whose digits are missing is left out. `None` if no set has
/// every phrase.
pub fn resolve(index: &SpeechIndex, u: &Utterance, mood: Mood) -> Option<Vec<String>> {
    let role = u.role.code();
    let own = u.role.voice_set();
    let mut sets = index.sets();
    sets.sort_by_key(|s| (*s != own, *s));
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
        return Some(files);
    }
    None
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
        let u = utterance(&Report::SoundContact {
            class: ContactClass::Warship,
            closing: true,
            bearing: 14,
            range: RangeClass::Long,
        })
        .unwrap();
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
            utterance(&Report::Telegraph(EngineOrder::OneThird))
                .unwrap()
                .parts,
            vec![Part::Phrase("Ahead_One_Third")]
        );
        assert_eq!(
            utterance(&Report::FiringTube(2)).unwrap().parts,
            vec![Part::Phrase("Firing_tube_3")]
        );
        assert!(utterance(&Report::FiringTube(9)).is_none());
        assert!(
            utterance(&Report::System {
                system: BoatSystem::Sonar,
                destroyed: false
            })
            .is_none()
        );
        assert_eq!(digit_phrases("045"), vec!["0", "4", "5_end"]);
    }

    #[test]
    fn resolution_falls_back_over_moods_sets_and_numbers() {
        let idx = index();
        let course = utterance(&Report::NewCourse(90)).unwrap();
        assert_eq!(
            resolve(&idx, &course, Mood::Calm).unwrap(),
            ["New_course", "0", "9", "0_end", "degrees"]
                .map(|p| format!("data/Sound/Speech_En/1/ChE_K_{p}.ogg"))
        );
        // Own set 1 has the pressed recording only; the calm mood falls back to it.
        let crash = utterance(&Report::CrashDive).unwrap();
        assert_eq!(
            resolve(&idx, &crash, Mood::Calm).unwrap(),
            ["data/Sound/Speech_En/1/ChE_P_Crash_dive.ogg"]
        );
        // The watch officer has no digits: the bearing is left out.
        let spotted = utterance(&Report::ShipSpotted {
            bearing: 5,
            range: RangeClass::Long,
        })
        .unwrap();
        assert_eq!(
            resolve(&idx, &spotted, Mood::Calm).unwrap(),
            [
                "data/Sound/Speech_En/4/WaO_K_Ship_spotted.ogg",
                "data/Sound/Speech_En/4/WaO_K_Long_range.ogg"
            ]
        );
        // Another set's speaker when the own set lacks the line.
        let ping = utterance(&Report::Pinging).unwrap();
        assert_eq!(
            resolve(&idx, &ping, Mood::Calm).unwrap(),
            ["data/Sound/Speech_En/2/SoM_S_Enemy_is_pinging_us_sir.ogg"]
        );
        assert!(resolve(&idx, &utterance(&Report::TorpedoDud).unwrap(), Mood::Calm).is_none());
    }
}
