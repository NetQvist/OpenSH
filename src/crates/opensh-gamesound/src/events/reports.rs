//! The reports of simulation events and mission script events.

use super::*;

impl EventLog {
    /// The reports of an event, in order (empty for events the player is not told about).
    pub fn reports_of(&self, event: &SimEvent, snapshot: &Snapshot) -> Vec<Report> {
        self.weapon_reports(event, snapshot)
            .or_else(|| self.contact_reports(event, snapshot))
            .or_else(|| self.damage_reports(event, snapshot))
            .unwrap_or_default()
    }

    /// The reports of the boat's weapons and orders: torpedoes fired and their ends, decoys,
    /// refused orders, the deck and the periscopes, acknowledged orders (`None`: not one of
    /// them).
    fn weapon_reports(&self, event: &SimEvent, snapshot: &Snapshot) -> Option<Vec<Report>> {
        let player = |id: UnitId| is_player(snapshot, id);
        let one = |r: Report| vec![r];
        Some(match &event.kind {
            SimEventKind::TorpedoFired { tube, shooter, .. } if player(*shooter) => {
                vec![Report::FiringTube(*tube), Report::TorpedoRunning]
            }
            SimEventKind::TorpedoHit { .. } => one(Report::TorpedoImpact),
            SimEventKind::TorpedoDud { .. } => one(Report::TorpedoDud),
            SimEventKind::TorpedoRanOut { .. } => one(Report::TorpedoMissed),
            // Our own torpedoes' failures (the launcher is the boat).
            SimEventKind::TorpedoPremature { torpedo, .. } if own_torpedo(snapshot, *torpedo) => {
                one(Report::TorpedoPremature)
            }
            SimEventKind::TorpedoUnderKeel { torpedo, .. } if own_torpedo(snapshot, *torpedo) => {
                one(Report::TorpedoUnderKeel)
            }
            SimEventKind::TorpedoCircling { torpedo } if own_torpedo(snapshot, *torpedo) => {
                one(Report::TorpedoCircling)
            }
            SimEventKind::TorpedoFired {
                shooter, torpedo, ..
            } if !player(*shooter)
                && is_enemy(snapshot, *shooter)
                && torpedo_incoming(snapshot, *torpedo) =>
            {
                one(Report::IncomingTorpedo)
            }
            SimEventKind::DecoyLaunched { unit, .. } if player(*unit) => {
                one(Report::DeployingDecoys)
            }
            SimEventKind::FittingSet { unit, fitting, up } if player(*unit) => {
                one(Report::Fitting {
                    fitting: *fitting,
                    up: *up,
                })
            }
            SimEventKind::FittingRefused { unit, fitting } if player(*unit) => {
                one(Report::FittingRefused(*fitting))
            }
            // An order the crew cannot carry out (`opensh_sim::crew::posts`).
            SimEventKind::OrderRefused { unit, reason } if player(*unit) => {
                one(Report::Refusal(*reason))
            }
            SimEventKind::DecoyRefused { unit, reason } if player(*unit) => match reason {
                DecoyRefusal::NotFitted | DecoyRefusal::NoneLeft | DecoyRefusal::Damaged => {
                    one(Report::DecoysNotAvailable)
                }
                // Surfaced or reloading: the order is not taken, nothing said.
                DecoyRefusal::Surfaced | DecoyRefusal::Reloading => Vec::new(),
            },
            SimEventKind::DeckClearing { unit, seconds } if player(*unit) => {
                one(Report::DeckClearing(seconds.max(0.0).round() as u32))
            }
            SimEventKind::DiveRefused {
                unit,
                seconds,
                crash,
            } if player(*unit) => one(Report::DiveWait {
                minutes: (seconds.max(0.0) / 60.0).ceil() as u32,
                alarm: *crash,
            }),
            // A drop on a loaded tube just springs back (observed by an agent playing the
            // original stock game, 2026-12-12); other refusals: "Transfer not possible!".
            SimEventKind::TorpedoMoveRefused { unit, reason }
                if player(*unit) && *reason != opensh_sim::weapons::TransferRefusal::Occupied =>
            {
                if *reason == opensh_sim::weapons::TransferRefusal::RoughSea
                    && self.messages.has(id::DECK_BAD_WEATHER)
                {
                    one(Report::DeckWork(DeckWork::BadWeather))
                } else {
                    one(Report::TransferNotPossible)
                }
            }
            SimEventKind::PeriscopeStopped {
                unit,
                scope,
                reason,
                refused,
            } if player(*unit) => one(Report::PeriscopeStopped {
                scope: *scope,
                reason: *reason,
                refused: *refused,
            }),
            SimEventKind::OrderAcknowledged { unit, command } if player(*unit) => {
                self.order_report(command, snapshot).into_iter().collect()
            }
            _ => return None,
        })
    }

    /// The reports of what the crew sees and hears of others: contacts, pings, the escorts'
    /// attacks, aircraft, the weather (`None`: not one of them).
    fn contact_reports(&self, event: &SimEvent, snapshot: &Snapshot) -> Option<Vec<Report>> {
        let player = |id: UnitId| is_player(snapshot, id);
        let one = |r: Report| vec![r];
        Some(match &event.kind {
            SimEventKind::ContactGained { observer, target } if player(*observer) => {
                self.sighting(snapshot, *target).into_iter().collect()
            }
            SimEventKind::ContactGained { observer, target }
                if player(*target) && is_enemy(snapshot, *observer) =>
            {
                one(Report::SpottedUs)
            }
            SimEventKind::SoundContact { observer, contact } if player(*observer) => {
                if self.player_listening() {
                    Vec::new()
                } else {
                    one(Report::SoundContact(*contact))
                }
            }
            SimEventKind::Pinged { target, .. } if player(*target) => one(Report::Pinging),
            SimEventKind::RadarContact { observer, contact } if player(*observer) => {
                one(Report::RadarContact {
                    bearing: whole_degrees(contact.bearing),
                    range: self.messages.range_class(contact.range),
                })
            }
            SimEventKind::RadarIntercepted { boat, .. } if player(*boat) => {
                one(Report::RadarDetected)
            }
            SimEventKind::RadarSignal { observer, signal } if player(*observer) => {
                one(Report::RadarSignals {
                    stronger: signal.trend == SignalTrend::Stronger,
                })
            }
            SimEventKind::DepthChargesInWater { .. } if snapshot.player.is_some() => {
                one(Report::DepthCharges)
            }
            SimEventKind::SonarEcho {
                observer,
                bearing,
                range,
                ..
            } if player(*observer) => one(Report::SonarEcho {
                bearing: whole_degrees(*bearing),
                range: self.rules.round_range(*range),
            }),
            SimEventKind::SurvivorsLaunched { seen: true, .. } if snapshot.player.is_some() => {
                one(Report::Survivors)
            }
            SimEventKind::WeatherChanged { worse, levels } if snapshot.player.is_some() => {
                let lv = |v: i64| v.clamp(0, 3) as u8;
                vec![
                    Report::WeatherChange { worse: *worse },
                    Report::WeatherSummary {
                        fog: lv(levels.fog),
                        clouds: lv(levels.clouds),
                        precip: lv(levels.precip),
                        wind: levels.wind_speed.max(0.0).round() as u32,
                        heading: levels.wind_heading_deg.rem_euclid(360.0).round() as u32 % 360,
                    },
                ]
            }
            // What the boat can see or hear of the escorts' work.
            SimEventKind::StarShell { position, .. }
                if in_sight(snapshot, *position, STAR_SHELL_SEEN) =>
            {
                one(Report::StarShell)
            }
            SimEventKind::HedgehogFired { position, .. }
                if near(snapshot, *position, HEDGEHOG_HEARD) =>
            {
                one(Report::Hedgehog)
            }
            // The escorts' and convoys' own decisions: nobody aboard knows them.
            SimEventKind::EscortCalled { .. }
            | SimEventKind::EscortGaveUp { .. }
            | SimEventKind::ConvoyEmergencyTurn { .. }
            | SimEventKind::ConvoyScattered { .. }
            | SimEventKind::ConvoyStraggler { .. } => {
                tracing::debug!(kind = ?event.kind, "escort or convoy event");
                Vec::new()
            }
            SimEventKind::AircraftAttacking { target, .. } if player(*target) => {
                one(Report::AircraftAttacking)
            }
            SimEventKind::HomingTorpedoDropped { target, .. } if player(*target) => {
                one(Report::HomingTorpedoDropped)
            }
            SimEventKind::AircraftDestroyed { by, .. } if by.is_some_and(player) => {
                one(Report::AircraftShotDown)
            }
            SimEventKind::GunFired {
                unit: shooter,
                target: Some(target),
                ..
            } if player(*target)
                && unit(snapshot, *shooter).is_some_and(|u| u.kind == UnitKind::Ship) =>
            {
                one(Report::EnemyEngaging)
            }
            SimEventKind::Collision { a, b, .. } if player(*a) || player(*b) => {
                let other = if player(*a) { *b } else { *a };
                if unit(snapshot, other).is_some_and(|u| u.kind == UnitKind::Ship)
                    && is_enemy(snapshot, other)
                {
                    one(Report::Ramming)
                } else {
                    Vec::new()
                }
            }
            _ => return None,
        })
    }

    /// The reports of hits, damage and losses: the boat's hull, flooding, equipment and
    /// systems, sunk ships (`None`: not one of them).
    fn damage_reports(&self, event: &SimEvent, snapshot: &Snapshot) -> Option<Vec<Report>> {
        let player = |id: UnitId| is_player(snapshot, id);
        let one = |r: Report| vec![r];
        Some(match &event.kind {
            SimEventKind::Damaged { unit, .. } if player(*unit) => one(Report::HullDamaged),
            SimEventKind::Sunk { unit } if player(*unit) => one(Report::BoatDestroyed),
            SimEventKind::Sunk { unit } => one(Report::UnitDestroyed(allegiance(snapshot, *unit))),
            SimEventKind::Leak { unit, compartment } if player(*unit) => {
                one(Report::FloodingIn(*compartment))
            }
            // A compartment's flooding rose: the same line as its leak (said once).
            SimEventKind::FloodingChanged {
                unit, compartment, ..
            } if player(*unit) => one(Report::FloodingIn(*compartment)),
            // The boat struck the sea floor hard enough to damage her (`opensh_sim::seabed`):
            // "We're taking damage" after the hull line, as in the original; a gentle touch
            // says nothing (observed by an agent playing the original stock game,
            // 2026-12-12, `notes/observed/handling/sea-floor.md`).
            SimEventKind::SeabedContact {
                unit,
                damaged: true,
                ..
            } if player(*unit) => one(Report::TakingDamage),
            SimEventKind::MineDetonated { unit, .. } if player(*unit) => one(Report::MineHit),
            SimEventKind::NetContact { unit, .. } if player(*unit) => one(Report::NetCaught),
            SimEventKind::FloodingUncontrolled { unit } if player(*unit) => {
                one(Report::FloodingUncontrolled)
            }
            SimEventKind::EquipmentDamaged {
                unit, slot, status, ..
            } if player(*unit) && *status != SystemStatus::Functional => one(Report::Equipment {
                slot: *slot,
                destroyed: *status == SystemStatus::Destroyed,
            }),
            SimEventKind::EquipmentRepaired { unit, slot } if player(*unit) => {
                one(Report::EquipmentRepaired(*slot))
            }
            SimEventKind::CompartmentDestroyed { unit, compartment } if player(*unit) => {
                one(Report::CompartmentDestroyed(*compartment))
            }
            SimEventKind::CompartmentDamaged { unit, compartment } if player(*unit) => {
                one(Report::CompartmentDamaged(*compartment))
            }
            SimEventKind::CompartmentRepaired { unit, compartment } if player(*unit) => {
                one(Report::CompartmentRepaired(*compartment))
            }
            SimEventKind::SystemDamaged {
                unit,
                system,
                health,
            } if player(*unit) => one(Report::System {
                system: *system,
                destroyed: *health <= 0.0,
            }),
            SimEventKind::CrushDepth { unit, .. } if player(*unit) => one(Report::TakingDamage),
            SimEventKind::StoreHit { target, .. } if player(*target) => one(Report::TakingDamage),
            SimEventKind::ShellHit { target, .. } if player(*target) => one(Report::UnderAttack),
            _ => return None,
        })
    }

    /// The crew's echo of an acknowledged order.
    fn order_report(&self, command: &Command, snapshot: &Snapshot) -> Option<Report> {
        Some(match *command {
            Command::Telegraph(t) => Report::Telegraph(t),
            Command::Speed(v) => Report::SetSpeed((v.abs() * KNOTS_PER_MS).round() as u32),
            Command::Course(c) => Report::NewCourse(whole_degrees(c)),
            Command::Rudder(r) => Report::Rudder(r.to_degrees().round() as i32),
            Command::Depth(d) => depth_order(d, snapshot.player.as_ref()?),
            Command::CrashDive => Report::CrashDive,
            Command::BlowBallast => Report::BlowBallast,
            Command::Snorkel(up) => Report::Snorkel(up),
            _ => return None,
        })
    }

    /// The watch officer's report of a newly gained contact.
    fn sighting(&self, snapshot: &Snapshot, target: UnitId) -> Option<Report> {
        let kind = match unit(snapshot, target)?.kind {
            UnitKind::Ship => Sighting::Ship,
            UnitKind::Submarine => Sighting::Submarine,
            UnitKind::Aircraft => Sighting::Aircraft,
            UnitKind::Torpedo => return None,
        };
        let c = snapshot.contacts.iter().find(|c| c.target == target)?;
        Some(Report::Spotted {
            kind,
            bearing: whole_degrees(c.bearing),
            range: self.messages.range_class(c.range),
        })
    }

    /// The log lines of a mission script's event (`documentation/game/patrols.md`, "Debriefing"):
    /// a mission message is the radio man's "Radio Message Received" (string 4191, the
    /// observed line) followed by its text, also from the radio man (*ours*); an objective
    /// shown is "Mission objectives: <name>" (2719), one completed or failed
    /// "<name> - Complete|Failed" (580, 581, as the debriefing lists it); the mission
    /// accomplished is "Primary Objectives Completed" (4215), failed "Mission failed" (no
    /// data string). Objective and status lines carry no officer.
    pub fn mission_lines(&self, event: &SimEvent) -> Vec<String> {
        use opensh_sim::mission::script::{MissionStatus, ObjectiveStatus};
        let m = &self.messages;
        match &event.kind {
            SimEventKind::MissionMessage { text, .. } => vec![
                format!(
                    "RA: {}",
                    m.text(id::RADIO_MESSAGE_RECEIVED, "Radio Message Received")
                ),
                format!("RA: {}", text.trim()),
            ],
            SimEventKind::ObjectiveChanged {
                name,
                status,
                shown: true,
                ..
            } => {
                let state = |i: u32, fallback: &'static str| {
                    m.text(id::OBJECTIVE_STATES + i, fallback)
                        .trim()
                        .to_string()
                };
                vec![match status {
                    ObjectiveStatus::Incomplete => format!(
                        "{}: {name}",
                        m.text(id::MISSION_OBJECTIVES, "Mission objectives").trim()
                    ),
                    ObjectiveStatus::Complete => format!("{name} - {}", state(1, "Complete")),
                    ObjectiveStatus::Failed => format!("{name} - {}", state(2, "Failed")),
                }]
            }
            SimEventKind::MissionStatusChanged { status } => match status {
                MissionStatus::Accomplished => vec![
                    m.text(id::PRIMARY_COMPLETED, "Primary Objectives Completed")
                        .trim()
                        .to_string(),
                ],
                MissionStatus::Failed => vec!["Mission failed".to_string()],
                MissionStatus::InProgress | MissionStatus::BoatLost => Vec::new(),
            },
            _ => Vec::new(),
        }
    }
}
