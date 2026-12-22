//! One report of every kind ([`Report::samples`]).

use super::*;

impl Report {
    /// One report of every kind, with every tube, telegraph step, flooding level, system
    /// state, sighting kind and range class (tests and coverage tables).
    pub fn samples() -> Vec<Report> {
        let mut v = Vec::new();
        Self::order_samples(&mut v);
        Self::weapon_samples(&mut v);
        Self::contact_samples(&mut v);
        Self::deck_samples(&mut v);
        Self::damage_samples(&mut v);
        v
    }

    /// Order echoes.
    fn order_samples(v: &mut Vec<Report>) {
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
            EngineOrder::EmergencyAstern,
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
    }

    /// Tubes, torpedoes, hazards, guns and the weather.
    fn weapon_samples(v: &mut Vec<Report>) {
        for t in 0..7 {
            if t < 6 {
                v.push(Self::FiringTube(t));
                v.push(Self::TubeReady(t));
            }
            for state in [TubeState::Ready, TubeState::Loading, TubeState::Empty] {
                v.push(Self::TubeStatus { tube: t, state });
            }
        }
        for aft in [false, true] {
            v.push(Self::Solution(SolutionLine::Computing { aft }));
            v.push(Self::Solution(SolutionLine::Cannot { aft }));
        }
        v.push(Self::Solution(SolutionLine::Ready));
        v.push(Self::NoDamage { watch: false });
        v.push(Self::NoDamage { watch: true });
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
            Self::GunOrder(GunOrderLine::Range {
                deck: true,
                step: 1,
            }),
            Self::GunOrder(GunOrderLine::Aim(3)),
            Self::GunOrder(GunOrderLine::Air(0)),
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
    }

    /// Sightings, sound contacts and the hydrophone.
    fn contact_samples(v: &mut Vec<Report>) {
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
                aspect: if closing {
                    opensh_sim::sensors::acoustic::Aspect::Closing
                } else {
                    opensh_sim::sensors::acoustic::Aspect::MovingAway
                },
                range: RangeClass::Long,
            }));
        }
        let c = SoundContactView {
            target: opensh_sim::UnitId(1),
            bearing: 14f64.to_radians(),
            class: ContactClass::Warship,
            speed: opensh_sim::sensors::acoustic::SpeedClass::Fast,
            closing: true,
            aspect: opensh_sim::sensors::acoustic::Aspect::Closing,
            range: RangeClass::Medium,
        };
        for warship in [false, true] {
            v.push(Self::Hydrophone(HydrophoneReport::Nearest {
                contact: c,
                warship,
            }));
            v.push(Self::Hydrophone(HydrophoneReport::NoContact { warship }));
        }
        v.extend([
            Self::Hydrophone(HydrophoneReport::Sweeping),
            Self::Hydrophone(HydrophoneReport::Following(c, SpeedChange::Constant)),
            Self::Hydrophone(HydrophoneReport::NowOn(c)),
            Self::Hydrophone(HydrophoneReport::Lost {
                class: ContactClass::Merchant,
                bearing: 0.5,
            }),
        ]);
    }

    /// Fittings, the deck, the enemy's attacks and flooding.
    fn deck_samples(v: &mut Vec<Report>) {
        {
            use opensh_sim::fittings::Fitting as F;
            for f in [F::Aerial, F::Hatches, F::Flag, F::CrewOnDeck] {
                v.push(Self::Fitting {
                    fitting: f,
                    up: true,
                });
                v.push(Self::Fitting {
                    fitting: f,
                    up: false,
                });
                v.push(Self::FittingRefused(f));
            }
        }
        v.extend([
            Self::AircraftAttacking,
            Self::AircraftShotDown,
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
            Self::Propulsion { recharge: false },
            Self::Propulsion { recharge: true },
            Self::IdentifyingTarget,
            Self::NearestVisual(Some((45, 2400))),
            Self::NearestVisual(None),
            Self::DepthCharges,
            Self::EnemyEngaging,
            Self::Ramming,
            Self::SpottedUs,
            Self::Medic,
            Self::MenDown,
            Self::RadarDetected,
            Self::UnderAttack,
            Self::IncomingTorpedo,
            Self::SmokeOnHorizon,
            // The escorts' out-of-charges line has no sample: its id is the data set's
            // tuning file's, read at run time.
            Self::Pack(PackLine::Fog { setting_in: true }),
            Self::Pack(PackLine::Fog { setting_in: false }),
            Self::Pack(PackLine::StormReload { held: true }),
            Self::Pack(PackLine::StormReload { held: false }),
            Self::Pack(PackLine::HomingTorpedoHit),
            Self::HullDamaged,
            Self::TakingDamage,
            Self::Flooding(0),
            Self::Flooding(1),
            Self::Flooding(2),
            Self::FloodingIn(1),
            Self::CompartmentDestroyed(2),
            Self::CompartmentRepaired(2),
            Self::CompartmentDamaged(6),
        ]);
    }

    /// Systems, depth, supplies, refusals and equipment.
    fn damage_samples(v: &mut Vec<Report>) {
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
            Self::OverloadWarning,
            Self::BatteryLow(20),
            Self::BatteryEmpty,
            Self::BatteryRecharged(75),
            Self::Fuel {
                percent: 50,
                range_nm: Some(3250),
            },
            Self::FuelEmpty,
            Self::OxygenLow(25),
            Self::OxygenOut,
            Self::OxygenReserve(80),
            Self::OxygenPercent(19),
            Self::OxygenNormal,
            Self::OxygenLimit,
            Self::AirLow(25),
            Self::AirEmpty,
            Self::AirReserve(90),
            Self::BoatDestroyed,
            Self::CrewShort(Compartment::DieselEngines),
            Self::AirSpent,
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
            Self::EquipmentRepaired(8),
            Self::EquipmentRepaired(4),
            Self::FloodingUncontrolled,
        ]);
    }
}
