//! The reports of simulation events and mission script events.

use super::*;

impl EventLog {
    /// The reports of an event, in order (empty for events the player is not told about).
    pub fn reports_of(&self, event: &SimEvent, snapshot: &Snapshot) -> Vec<Report> {
        self.weapon_reports(event, snapshot)
            .or_else(|| self.contact_reports(event, snapshot))
            .or_else(|| self.damage_reports(event, snapshot))
            .or_else(|| self.pack_reports(event, snapshot))
            .unwrap_or_default()
    }

    /// The reports of the packs' own rules (`None`: not one of them): the watch's fog
    /// warning, an aircraft's homing torpedo hitting the boat, the escorts out of charges
    /// (each the set's line, only where the set has it), and the chief's line when the boat
    /// opens her oxygen bottles (the oxygen limit's line, once per opening).
    fn pack_reports(&self, event: &SimEvent, snapshot: &Snapshot) -> Option<Vec<Report>> {
        let player = |id: UnitId| is_player(snapshot, id);
        Some(match &event.kind {
            SimEventKind::FogWarning { unit, setting_in } if player(*unit) => self
                .pack(crate::speech::PackLine::Fog {
                    setting_in: *setting_in,
                })
                .into_iter()
                .collect(),
            SimEventKind::HomingTorpedoHit { target, .. } if player(*target) => self
                .pack(crate::speech::PackLine::HomingTorpedoHit)
                .into_iter()
                .collect(),
            SimEventKind::EscortsOutOfCharges { message }
                if *message != 0 && snapshot.player.is_some() =>
            {
                self.pack(crate::speech::PackLine::EscortsOutOfCharges(*message))
                    .into_iter()
                    .collect()
            }
            SimEventKind::BottlesOpened { unit } if player(*unit) => vec![Report::OxygenLimit],
            _ => return None,
        })
    }

    /// The report of a pack line, if the set has its string (`Messages::has`).
    pub(super) fn pack(&self, line: crate::speech::PackLine) -> Option<Report> {
        self.messages
            .has(line.text_id())
            .then_some(Report::Pack(line))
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
            // Too few men at the engines (string 716; the message log only, no speaker).
            SimEventKind::CrewShort { unit, compartment } if player(*unit) => {
                one(Report::CrewShort(*compartment))
            }
            // The air spent, the crew lost (string 1950; the message log only).
            SimEventKind::AirSpent { unit, .. } if player(*unit) => one(Report::AirSpent),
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
            SimEventKind::DiveRefused {
                unit,
                seconds,
                crash,
            } if player(*unit) => one(Report::DiveWait {
                minutes: crate::speech::dive_wait_minutes(*seconds, *crash),
                alarm: *crash,
            }),
            // A drop on a loaded tube just springs back (observed by an agent playing the
            // original stock game, 2026-12-12); other refusals: string 721.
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
            // Ships and aircraft only (twoteam/crew_reports_spec_two_team.md 4.1 (A)).
            SimEventKind::RadarContact { observer, contact } if player(*observer) => {
                if matches!(contact.kind, UnitKind::Ship | UnitKind::Aircraft) {
                    one(Report::RadarContact {
                        bearing: whole_degrees(contact.bearing),
                        range: self.messages.first_range_class(contact.range),
                    })
                } else {
                    Vec::new()
                }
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
                // Not rounded: only the watch officer's nearest contact and the weapons
                // officer's range are (twoteam/behaviour_spec_two_team.md 3.7 (A)).
                range: range.max(0.0).round() as u32,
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
            // The packs warn of an aircraft's homing torpedo only; a ship's torpedo gives no
            // warning (twoteam/crew_reports_spec_two_team.md 10.2 (A)).
            SimEventKind::HomingTorpedoDropped { target, .. } if player(*target) => {
                one(if self.rules.incoming_torpedo {
                    Report::IncomingTorpedo
                } else {
                    Report::HomingTorpedoDropped
                })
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
            // the taking-damage line after the hull line; a gentle touch says nothing.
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
            SimEventKind::DieselOverloadWarning { unit } if player(*unit) => {
                one(Report::OverloadWarning)
            }
            SimEventKind::CrushDepth { unit, .. } if player(*unit) => one(Report::TakingDamage),
            SimEventKind::StoreHit { target, .. } if player(*target) => one(Report::TakingDamage),
            SimEventKind::ShellHit { target, .. } if player(*target) => one(Report::UnderAttack),
            _ => return None,
        })
    }

    /// The crew's echo of an acknowledged order. A crash dive the boat does not take (at or
    /// below the class's `CrashDepth`, [`opensh_sim::physics::vertical::crash_allowed`]) is
    /// ignored without an echo.
    fn order_report(&self, command: &Command, snapshot: &Snapshot) -> Option<Report> {
        Some(match *command {
            Command::Telegraph(t) => Report::Telegraph(t),
            Command::Speed(v) => Report::SetSpeed((v.abs() * KNOTS_PER_MS).round() as u32),
            Command::Course(c) => Report::NewCourse(whole_degrees(c)),
            Command::Rudder(r) => Report::Rudder(r.to_degrees().round() as i32),
            Command::Depth(d) => depth_order(d, snapshot.player.as_ref()?),
            Command::CrashDive => {
                let p = snapshot.player.as_ref()?;
                if !opensh_sim::physics::vertical::crash_allowed(&p.depths, p.keel_depth) {
                    return None;
                }
                Report::CrashDive
            }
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
            range: self.messages.first_range_class(c.range),
        })
    }

    /// The log lines of a mission script's event (`documentation/game/patrols.md`, "Debriefing"):
    /// a mission message is the radio man's received-message line (string 4191, the
    /// observed line) followed by its text, also from the radio man (*ours*); an objective
    /// shown is "Mission objectives: `<name>`" (2719), one completed or failed
    /// "`<name>` - Complete|Failed" (580, 581, as the debriefing lists it); the mission
    /// accomplished is string 4215, failed OpenSH's own line (no data string). Objective
    /// and status lines carry no officer.
    pub fn mission_lines(&self, event: &SimEvent) -> Vec<String> {
        use opensh_sim::mission::script::{MissionStatus, ObjectiveStatus};
        let m = &self.messages;
        match &event.kind {
            SimEventKind::MissionMessage { text, .. } => {
                let received = m.text(id::RADIO_MESSAGE_RECEIVED);
                let mut lines = Vec::new();
                if !received.is_empty() {
                    lines.push(format!("RA: {received}"));
                }
                lines.push(format!("RA: {}", text.trim()));
                lines
            }
            SimEventKind::ObjectiveChanged {
                name,
                status,
                shown: true,
                ..
            } => {
                let state = |i: u32| m.text(id::OBJECTIVE_STATES + i).trim().to_string();
                vec![match status {
                    ObjectiveStatus::Incomplete => {
                        format!("{}: {name}", m.text(id::MISSION_OBJECTIVES).trim())
                    }
                    ObjectiveStatus::Complete => format!("{name} - {}", state(1)),
                    ObjectiveStatus::Failed => format!("{name} - {}", state(2)),
                }]
            }
            SimEventKind::MissionStatusChanged { status } => {
                let line = match status {
                    MissionStatus::Accomplished => m.text(id::PRIMARY_COMPLETED),
                    MissionStatus::Failed => m.text(crate::messages::own::MISSION_FAILED),
                    MissionStatus::InProgress | MissionStatus::BoatLost => "",
                };
                let line = line.trim();
                if line.is_empty() {
                    Vec::new()
                } else {
                    vec![line.to_string()]
                }
            }
            _ => Vec::new(),
        }
    }
}
