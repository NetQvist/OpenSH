//! The voice form of a report ([`Report::utterance`], by report family), its priority and
//! speech request, and the voice files that say it ([`resolve`]).

use super::*;

impl Report {
    /// The voice form, or `None` if the data has no voice line for it.
    pub fn utterance(&self) -> Option<Utterance> {
        let role = self.role()?;
        let parts = match self.family() {
            Family::Orders => self.order_parts(),
            Family::Weapons => self.weapon_parts(),
            Family::Contacts => self.contact_parts(),
            Family::Damage => self.damage_parts(),
            Family::Supplies => self.supply_parts(),
        }?;
        Some(Utterance { role, parts })
    }

    /// The voice parts of order echoes and refused orders (`None`: no voice line).
    fn order_parts(&self) -> Option<Vec<Part>> {
        use Part::Phrase as P;
        Some(match *self {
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
                EngineOrder::EmergencyAstern => "Back_Emergency",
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
            Self::Refusal(r) => vec![P(refusal_phrase(r)?.1)],
            _ => unreachable!("{self:?} is in another family"),
        })
    }

    /// The voice parts of the weapons, the deck and the periscopes (`None`: no voice line).
    fn weapon_parts(&self) -> Option<Vec<Part>> {
        use Part::Phrase as P;
        Some(match *self {
            Self::FiringTube(t) => vec![P(TUBE_FIRING.get(usize::from(t))?)],
            Self::TorpedoRunning => vec![P("Torpedo_in_the_water")],
            Self::TorpedoImpact => vec![P("Torpedo_impact")],
            Self::TorpedoDud => vec![P("Torpedo_is_a_dud_sir")],
            Self::TorpedoMissed => vec![P("Torpedo_missed_sir")],
            Self::TubeReady(t) => vec![P(TUBE_READY.get(usize::from(t))?)],
            Self::TubeStatus { tube, state } => vec![P(tube_state_phrase(tube, state))],
            // The single-tube line (`Computing_solution_for_aft_tube`) is not used: both
            // packs' message files give that file to other messages (their "detected" and
            // "spotted" lines), so it may not say this; the plural line serves.
            Self::Solution(SolutionLine::Computing { aft: false }) => {
                vec![P("Computing_solution_for_forward_tubes")]
            }
            Self::Solution(SolutionLine::Computing { aft: true }) => {
                vec![P("Computing_solution_for_aft_tubes")]
            }
            Self::Solution(SolutionLine::Ready) => vec![P("Solution_ready_sir")],
            Self::Solution(SolutionLine::Cannot { aft: false }) => {
                vec![P("Cannot_compute_solution_for_forward_tubes")]
            }
            Self::Solution(SolutionLine::Cannot { aft: true }) => {
                vec![P("Cannot_compute_solution_for_aft_tubes")]
            }
            Self::DeployingDecoys => vec![P("Deploying_decoys")],
            Self::Propulsion { recharge: false } => vec![P("Standard_propulsion")],
            Self::Propulsion { recharge: true } => vec![P("Recharging_batteries")],
            Self::IdentifyingTarget => vec![P("Identifying_target")],
            Self::GunMode { fire: true, .. } => vec![P("Firing_at_will")],
            Self::GunMode { fire: false, .. } => vec![P("Holding_fire")],
            Self::GunOrder(line) => vec![P(line.phrase())],
            Self::DecoysNotAvailable
            | Self::Fitting { .. }
            | Self::FittingRefused(_)
            | Self::DeckWork(_)
            | Self::TransferNotPossible
            | Self::DiveWait { .. }
            | Self::PeriscopeStopped { .. }
            | Self::TorpedoPremature
            | Self::TorpedoUnderKeel
            | Self::TorpedoCircling => return None,
            _ => unreachable!("{self:?} is in another family"),
        })
    }

    /// The voice parts of contacts, the enemy's attacks, the sea and the weather (`None`: no
    /// voice line).
    fn contact_parts(&self) -> Option<Vec<Part>> {
        use Part::Phrase as P;
        Some(match *self {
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
                P(aspect_phrase(c.aspect)),
                number(Some("Bearing"), whole_degrees(c.bearing), 3, None),
                P(range_phrase(c.range)),
            ],
            // The nearest contact as the contact report (message 1); following it as
            // message 5 (class, aspect, bearing; *our reading* of that message's use).
            Self::Hydrophone(HydrophoneReport::Nearest { contact: c, .. }) => vec![
                P("Contact"),
                P(contact_class_phrase(c.class)),
                P(aspect_phrase(c.aspect)),
                number(Some("Bearing"), whole_degrees(c.bearing), 3, None),
                P(range_phrase(c.range)),
            ],
            Self::Hydrophone(
                HydrophoneReport::Following(c, _) | HydrophoneReport::NowOn(c),
            ) => {
                vec![
                    P(contact_class_phrase(c.class)),
                    P(aspect_phrase(c.aspect)),
                    number(Some("Bearing"), whole_degrees(c.bearing), 3, None),
                ]
            }
            Self::Hydrophone(_) => return None,
            Self::Pinging => vec![P("Enemy_is_pinging_us_sir")],
            // The radio man's message 0 (`Message_RA.cfg`): `Single_contact`, the bearing,
            // the range word (one contact per report here).
            Self::RadarContact { bearing, range } => vec![
                P("Single_contact"),
                number(Some("Bearing"), bearing % 360, 3, None),
                P(range_phrase(range)),
            ],
            Self::DepthCharges => vec![P("Depth_charges_in_the_water_sir")],
            Self::EnemyEngaging => vec![P("Enemy_ship_engaging_us_sir")],
            Self::Ramming => vec![P("Enemy_ship_is_ramming_us_sir")],
            Self::SpottedUs => vec![P("We've_been_spotted_sir")],
            Self::RadarDetected => vec![P("We_have_been_detected_sir")],
            Self::UnderAttack => vec![P("We're_under_attack_sir")],
            // Lines at the speech folder's root (OAE, GWX; `SHARED_SET`).
            Self::IncomingTorpedo => vec![P("IncomingTorpedo")],
            Self::SmokeOnHorizon => vec![P("Smoke_Horizon")],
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
            // No voice lines in the data.
            Self::RadarSignals { .. }
            | Self::AircraftShotDown
            | Self::WeatherSummary { .. }
            | Self::NearestVisual(_)
            | Self::HomingTorpedoDropped
            | Self::SonarEcho { .. }
            | Self::UnitDestroyed(_)
            // No mine or net line in any set's speech files (checked 2026-12-13).
            | Self::MineHit
            | Self::NetCaught
            | Self::Survivors
            | Self::StarShell
            | Self::Hedgehog
            // No set ships a voice line for the packs' own lines.
            | Self::Pack(_) => return None,
            _ => unreachable!("{self:?} is in another family"),
        })
    }

    /// The voice parts of damage and losses (`None`: no voice line).
    fn damage_parts(&self) -> Option<Vec<Part>> {
        use Part::Phrase as P;
        Some(match *self {
            Self::HullDamaged => vec![P("Hull_damaged_sir")],
            Self::TakingDamage => vec![P("We're_taking_damage_sir")],
            Self::Medic => vec![P("Meediiiiiic")],
            Self::MenDown => vec![P("Men_down_on_the_deck")],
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
            Self::CriticalDepth => vec![P("We_are_closing_to_critical_depth_sir")],
            Self::TooDeep => vec![P("We_are_diving_too_deep_sir")],
            Self::FloodingIn(_)
            | Self::NoDamage { .. }
            | Self::CompartmentDestroyed(_)
            | Self::CompartmentRepaired(_)
            | Self::CompartmentDamaged(_)
            // The packs' overload warning has no voice line in the data (text only).
            | Self::OverloadWarning
            | Self::BoatDestroyed => {
                return None;
            }
            _ => unreachable!("{self:?} is in another family"),
        })
    }

    /// The voice parts of the battery, fuel and air (`None`: no voice line).
    fn supply_parts(&self) -> Option<Vec<Part>> {
        use Part::Phrase as P;
        Some(match *self {
            // "... We must surface, sir!": the chief's `We_have_to_surface_sir` (*Likely*
            // the line for it; no message entry names it).
            Self::OxygenOut => vec![P("We_have_to_surface_sir")],
            Self::BatteryLow(_)
            | Self::BatteryEmpty
            | Self::BatteryRecharged(_)
            | Self::Fuel { .. }
            | Self::FuelEmpty
            | Self::OxygenLow(_)
            | Self::OxygenReserve(_)
            | Self::OxygenPercent(_)
            | Self::OxygenNormal
            | Self::OxygenLimit
            | Self::AirLow(_)
            | Self::AirEmpty
            | Self::AirReserve(_) => return None,
            _ => unreachable!("{self:?} is in another family"),
        })
    }

    /// Priority (1 = most urgent) and timeout (game seconds): from the officer's message
    /// file entry offering the utterance's first phrase (its `Timeout` is in game minutes),
    /// else our defaults (the alarm orders, crash dive and blow, the most urgent: they cut
    /// through chatter and go first).
    pub fn priority(&self, table: &MessageTable) -> (u8, f32) {
        let found = self
            .utterance()
            .and_then(|u| table.find(u.role.message_file(), u.first_phrase()?));
        match found {
            Some(m) => (m.priority, m.timeout * 60.0),
            None if matches!(self, Self::CrashDive | Self::BlowBallast) => {
                (ALARM_PRIORITY, ORDER_TIMEOUT)
            }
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
