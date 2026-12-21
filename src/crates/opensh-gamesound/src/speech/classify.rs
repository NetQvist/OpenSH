//! Who says a report, what kind of report it is, and its family.

use super::*;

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
            | Self::CompartmentRepaired(_)
            | Self::CompartmentDamaged(_)
            | Self::CriticalDepth
            | Self::TooDeep
            | Self::OverloadWarning
            | Self::BatteryLow(_)
            | Self::BatteryEmpty
            | Self::BatteryRecharged(_)
            | Self::Fuel { .. }
            | Self::FuelEmpty
            | Self::OxygenLow(_)
            | Self::OxygenOut
            | Self::OxygenReserve(_)
            | Self::OxygenPercent(_)
            | Self::OxygenNormal
            | Self::OxygenLimit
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
            | Self::TubeStatus { .. }
            | Self::Solution(_)
            | Self::MineHit
            | Self::NetCaught
            | Self::Ramming
            | Self::SpottedUs
            | Self::RadarDetected
            | Self::TransferNotPossible
            | Self::Medic
            | Self::MenDown
            | Self::UnderAttack => WeaponsOfficer,
            Self::Spotted { .. }
            | Self::AircraftAttacking
            | Self::AircraftShotDown
            | Self::DeckWork(_)
            | Self::HomingTorpedoDropped
            | Self::DiveWait { .. }
            | Self::PeriscopeStopped { .. }
            | Self::StarShell
            | Self::GunMode { .. }
            | Self::GunOrder(_)
            | Self::Survivors
            | Self::SmokeOnHorizon
            | Self::NearestVisual(_) => WatchOfficer,
            Self::ShallowWaters
            | Self::DepthUnderKeel(_)
            | Self::UnitDestroyed(_)
            | Self::WeatherChange { .. }
            | Self::WeatherSummary { .. } => Navigator,
            Self::ShipSinking
            | Self::SoundContact(_)
            | Self::Hydrophone(_)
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
            Self::DeployingDecoys | Self::DecoysNotAvailable | Self::Propulsion { .. } => {
                ChiefEngineer
            }
            Self::IdentifyingTarget => WeaponsOfficer,
            Self::NoDamage { watch: false } => WeaponsOfficer,
            Self::NoDamage { watch: true } => WatchOfficer,
            Self::Fitting { fitting, .. } | Self::FittingRefused(fitting) => match fitting {
                opensh_sim::fittings::Fitting::Aerial => RadioMan,
                opensh_sim::fittings::Fitting::Hatches => ChiefEngineer,
                opensh_sim::fittings::Fitting::Flag | opensh_sim::fittings::Fitting::CrewOnDeck => {
                    WatchOfficer
                }
            },
            Self::Refusal(r) => return refusal_role(*r),
            Self::Pack(line) => return line.role(),
            Self::CrewShort(_) | Self::AirSpent => return None,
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
                | Self::Medic
                | Self::MenDown
        )
    }

    /// The same report is not repeated within this many seconds (situation reports that
    /// would otherwise come with every shot or ping wait longer; our choice).
    pub fn repeat_seconds(&self) -> u64 {
        match self {
            Self::EnemyEngaging | Self::UnderAttack | Self::SpottedUs | Self::Pinging => 60,
            Self::RadarDetected => 60,
            // The receiver reports each rise; a minute between (`sensors::warning`).
            Self::RadarSignals { .. } => 60,
            Self::StarShell | Self::Hedgehog | Self::FloodingUncontrolled => 30,
            // Every further casualty within a minute is the same call.
            Self::Medic | Self::MenDown => 60,
            _ => 10,
        }
    }

    /// The family a report belongs to (which part of [`Report::text`] and
    /// [`Report::utterance`] makes it).
    pub(super) fn family(&self) -> Family {
        use Family::*;
        match self {
            Self::Telegraph(..)
            | Self::SetSpeed(..)
            | Self::CrashDive
            | Self::BlowBallast
            | Self::NewCourse(..)
            | Self::Rudder(..)
            | Self::NewDepth(..)
            | Self::PeriscopeDepth
            | Self::SnorkelDepth
            | Self::Surface
            | Self::Snorkel(..)
            | Self::CurrentDepth(..)
            | Self::RigSilent
            | Self::SecureSilent
            | Self::Refusal(..)
            | Self::CrewShort(_)
            | Self::AirSpent => Orders,
            Self::FiringTube(..)
            | Self::TorpedoRunning
            | Self::TorpedoImpact
            | Self::TorpedoDud
            | Self::TorpedoMissed
            | Self::TorpedoPremature
            | Self::TorpedoUnderKeel
            | Self::TorpedoCircling
            | Self::TubeReady(..)
            | Self::TubeStatus { .. }
            | Self::Solution(_)
            | Self::GunMode { .. }
            | Self::GunOrder(_)
            | Self::DeckWork(..)
            | Self::TransferNotPossible
            | Self::DiveWait { .. }
            | Self::PeriscopeStopped { .. }
            | Self::DeployingDecoys
            | Self::DecoysNotAvailable
            | Self::Propulsion { .. }
            | Self::IdentifyingTarget
            | Self::Fitting { .. }
            | Self::FittingRefused(_) => Weapons,
            Self::Spotted { .. }
            | Self::AircraftAttacking
            | Self::AircraftShotDown
            | Self::HomingTorpedoDropped
            | Self::ShipSinking
            | Self::UnitDestroyed(..)
            | Self::SoundContact(..)
            | Self::Hydrophone(..)
            | Self::SonarEcho { .. }
            | Self::Pinging
            | Self::RadarContact { .. }
            | Self::RadarSignals { .. }
            | Self::DepthCharges
            | Self::EnemyEngaging
            | Self::Ramming
            | Self::SpottedUs
            | Self::RadarDetected
            | Self::UnderAttack
            | Self::IncomingTorpedo
            | Self::SmokeOnHorizon
            | Self::Pack(_)
            | Self::StarShell
            | Self::Hedgehog
            | Self::MineHit
            | Self::NetCaught
            | Self::Survivors
            | Self::ShallowWaters
            | Self::DepthUnderKeel(..)
            | Self::WeatherChange { .. }
            | Self::WeatherSummary { .. }
            | Self::NearestVisual(_) => Contacts,
            Self::HullDamaged
            | Self::TakingDamage
            | Self::Medic
            | Self::MenDown
            | Self::Flooding(..)
            | Self::FloodingIn(..)
            | Self::CompartmentDestroyed(..)
            | Self::CompartmentRepaired(..)
            | Self::CompartmentDamaged(..)
            | Self::Equipment { .. }
            | Self::EquipmentRepaired(..)
            | Self::FloodingUncontrolled
            | Self::NoDamage { .. }
            | Self::System { .. }
            | Self::CriticalDepth
            | Self::TooDeep
            | Self::OverloadWarning
            | Self::BoatDestroyed => Damage,
            Self::BatteryLow(..)
            | Self::BatteryEmpty
            | Self::BatteryRecharged(_)
            | Self::Fuel { .. }
            | Self::FuelEmpty
            | Self::OxygenLow(..)
            | Self::OxygenOut
            | Self::OxygenReserve(..)
            | Self::OxygenPercent(..)
            | Self::OxygenNormal
            | Self::OxygenLimit
            | Self::AirLow(..)
            | Self::AirEmpty
            | Self::AirReserve(..) => Supplies,
        }
    }
}

/// The families of [`Report`]: the groups its text and voice forms are made in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Family {
    /// Order echoes and refused orders.
    Orders,
    /// The weapons, the deck and the periscopes.
    Weapons,
    /// Contacts, the enemy's attacks, the sea and the weather.
    Contacts,
    /// Damage and losses.
    Damage,
    /// The battery, fuel and air.
    Supplies,
}
