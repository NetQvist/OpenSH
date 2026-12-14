//! The log text of a report ([`Report::text`]), by report family.

use super::*;

impl Report {
    /// The log line: the data's text (or its fallback) with the officer's code.
    pub fn text(&self, m: &Messages) -> String {
        let body = self.body(m);
        match self.role() {
            Some(r) => format!("{}: {}", r.log_code(), body.trim_end()),
            None => body.trim_end().to_string(),
        }
    }

    /// The text without the officer's code.
    fn body(&self, m: &Messages) -> String {
        match self.family() {
            Family::Orders => self.order_text(m),
            Family::Weapons => self.weapon_text(m),
            Family::Contacts => self.contact_text(m),
            Family::Damage => self.damage_text(m),
            Family::Supplies => self.supply_text(m),
        }
    }

    /// The text of order echoes and refused orders.
    fn order_text(&self, m: &Messages) -> String {
        let bearing = |b: u32| format!("{:03}", b % 360);
        match *self {
            Self::Telegraph(t) => {
                let (id, fallback) = match t {
                    EngineOrder::Stop => (id::ALL_STOP, "All stop"),
                    EngineOrder::Slow => (id::ALL_STOP + 1, "Ahead slow"),
                    EngineOrder::OneThird => (id::ALL_STOP + 2, "Ahead one third"),
                    EngineOrder::Standard => (id::ALL_STOP + 3, "Ahead standard"),
                    EngineOrder::Full => (id::ALL_STOP + 4, "Ahead full"),
                    EngineOrder::Flank => (id::ALL_STOP + 5, "Ahead flank"),
                    EngineOrder::SlowAstern => (id::BACK_SLOW, "Back slow"),
                    EngineOrder::HalfAstern => (id::BACK_SLOW + 1, "Back standard"),
                    EngineOrder::FullAstern => (id::BACK_SLOW + 2, "Back full"),
                    EngineOrder::EmergencyAstern => (id::BACK_SLOW + 3, "Back emergency"),
                };
                m.text(id, fallback).into()
            }
            Self::SetSpeed(kn) => {
                m.line(text::SET_SPEED, "Set speed %.0f knots!", &[&kn.to_string()])
            }
            Self::CrashDive => m.text(id::CRASH_DIVE, "Crash dive").into(),
            Self::BlowBallast => m.text(id::BLOW_BALLAST, "Blow ballast").into(),
            Self::NewCourse(c) => {
                m.line(id::NEW_COURSE, "New course %03.0f degrees!", &[&bearing(c)])
            }
            Self::Rudder(d) if is_hard_over(d) => {
                if d < 0 {
                    m.text(text::HARD_TO_PORT, "Hard to port").into()
                } else {
                    m.text(text::HARD_TO_PORT + 1, "Hard to starboard").into()
                }
            }
            Self::Rudder(0) => m.text(text::HARD_TO_PORT + 2, "Rudder amidships").into(),
            Self::Rudder(d) => {
                let n = format!("{:02}", d.unsigned_abs());
                if d < 0 {
                    m.line(text::RUDDER_PORT, "Rudder %02.0f degrees to port!", &[&n])
                } else {
                    m.line(
                        text::RUDDER_PORT + 1,
                        "Rudder %02.0f degrees to starboard!",
                        &[&n],
                    )
                }
            }
            Self::NewDepth(d) => m.line(id::NEW_DEPTH, "New depth %.0f meters!", &[&d.to_string()]),
            Self::PeriscopeDepth => m.text(id::PERISCOPE_DEPTH, "Periscope depth").into(),
            Self::SnorkelDepth => m.text(text::SNORKEL_DEPTH, "Snorkel depth").into(),
            Self::Surface => m.text(id::SURFACE, "Surface the boat").into(),
            Self::Snorkel(true) => m.text(text::RAISING_SNORKEL, "Rising snorkel!").into(),
            Self::Snorkel(false) => m
                .text(text::RAISING_SNORKEL + 1, "Lowering snorkel!")
                .into(),
            Self::CurrentDepth(d) => m.line(
                id::CURRENT_DEPTH,
                "Current depth %.0f meters",
                &[&d.to_string()],
            ),
            Self::RigSilent => m.text(id::RIG_SILENT, "Rig for silent running").into(),
            Self::SecureSilent => m
                .text(id::SECURE_SILENT, "Secure from silent running")
                .into(),
            Self::Refusal(r) => m.refusal(r),
            _ => unreachable!("{self:?} is in another family"),
        }
    }

    /// The text of the weapons, the deck and the periscopes.
    fn weapon_text(&self, m: &Messages) -> String {
        match *self {
            Self::FiringTube(t) => m.line(
                id::FIRING_TUBE,
                "Firing tube %d, sir!",
                &[&(u32::from(t) + 1).to_string()],
            ),
            Self::TorpedoRunning => m
                .text(text::TORPEDO_IN_WATER, "Torpedo in the water")
                .into(),
            Self::TorpedoImpact => m.text(id::TORPEDO_IMPACT, "Torpedo Impact!").into(),
            Self::TorpedoDud => m.text(id::TORPEDO_DUD, "Torpedo is a dud, sir!").into(),
            Self::TorpedoMissed => m.text(id::TORPEDO_MISSED, "Torpedo missed, sir!").into(),
            // Our texts: the data has no lines for these.
            Self::TorpedoPremature => "Torpedo detonated prematurely, sir!".into(),
            Self::TorpedoUnderKeel => "Detonation under the keel!".into(),
            Self::TorpedoCircling => "Torpedo running in circles, sir!".into(),
            Self::GunOrder(line) => {
                let (sid, fallback) = line.text();
                m.text(sid, fallback).into()
            }
            Self::GunMode { deck, fire } => {
                use crate::messages::id as mid;
                let (sid, fallback) = match (deck, fire) {
                    (true, true) => (mid::DECK_FIRING_AT_WILL, "Firing at will"),
                    (true, false) => (mid::DECK_HOLDING_FIRE, "Holding fire"),
                    (false, true) => (mid::FLAK_FIRING_AT_WILL, "Firing at will"),
                    (false, false) => (mid::FLAK_HOLDING_FIRE, "Holding fire"),
                };
                m.text(sid, fallback).into()
            }
            Self::TubeReady(t) => m.line(
                id::TUBE_READY,
                "Tube %d ready, sir!",
                &[&(u32::from(t) + 1).to_string()],
            ),
            Self::TubeStatus { tube, state } => {
                let (line, fallback) = match state {
                    TubeState::Ready => (id::TUBE_READY, "Tube %d ready, sir!"),
                    TubeState::Loading => (text::TUBE_EMPTY + 1, "Tube %d loading, sir!"),
                    TubeState::Empty => (text::TUBE_EMPTY, "Tube %d empty, sir!"),
                };
                m.line(line, fallback, &[&(u32::from(tube) + 1).to_string()])
            }
            Self::Solution(s) => {
                let (line, fallback) = match s {
                    SolutionLine::Computing { aft: false } => (
                        text::COMPUTING_SOLUTION,
                        "Computing solution for forward tubes!",
                    ),
                    SolutionLine::Computing { aft: true } => (
                        text::COMPUTING_SOLUTION + 2,
                        "Computing solution for aft tubes!",
                    ),
                    SolutionLine::Ready => (text::SOLUTION_READY, "Solution ready, sir!"),
                    SolutionLine::Cannot { aft: false } => (
                        text::CANNOT_COMPUTE,
                        "Cannot compute solution for forward tubes!",
                    ),
                    SolutionLine::Cannot { aft: true } => (
                        text::CANNOT_COMPUTE + 1,
                        "Cannot compute solution for aft tubes!",
                    ),
                };
                m.text(line, fallback).into()
            }
            // fallback: the data has no report for clearing the deck before a dive.
            Self::DeckClearing(s) => {
                format!("Clear the deck! Gun crews below, diving in {s} seconds!")
            }
            Self::DeckWork(w) => {
                let (line, fallback) = match w {
                    DeckWork::Reloading => (id::DECK_RELOADING, "Reloading external torpedoes."),
                    DeckWork::Reloaded => (id::DECK_RELOADED, "External torpedoes reloaded."),
                    DeckWork::BadWeather => (
                        id::DECK_BAD_WEATHER,
                        "Bad weather. Cannot reload external torpedoes.",
                    ),
                    DeckWork::CanDive => (id::DECK_CAN_DIVE, "We can dive now."),
                };
                m.text(line, fallback).into()
            }
            Self::TransferNotPossible => m
                .text(id::TRANSFER_NOT_POSSIBLE, "Transfer not possible!")
                .into(),
            Self::DiveWait { minutes, alarm } => {
                let (line, fallback) = if alarm {
                    (
                        id::DIVE_WAIT_ALARM,
                        "Alaaaarm! We must wait %2.0f minutes to dive.",
                    )
                } else {
                    (id::DIVE_WAIT, "We must wait %2.0f minutes to dive.")
                };
                m.line(line, fallback, &[&minutes.to_string()])
            }
            Self::PeriscopeStopped {
                scope,
                reason,
                refused,
            } => periscope_stopped(scope, reason, refused),
            Self::DeployingDecoys => m.text(id::DEPLOYING_DECOYS, "Deploying decoys!").into(),
            Self::Propulsion { recharge: false } => m
                .text(id::STANDARD_PROPULSION, "Standard propulsion!")
                .into(),
            Self::Propulsion { recharge: true } => m
                .text(id::STANDARD_PROPULSION + 1, "Recharging batteries!")
                .into(),
            Self::IdentifyingTarget => m.text(id::IDENTIFYING_TARGET, "Identifying target!").into(),
            Self::DecoysNotAvailable => m
                .text(id::DECOYS_NOT_AVAILABLE, "Decoys not available!")
                .into(),
            Self::Fitting { fitting, up } => fitting_text(fitting, up).into(),
            // fallback: no set has a line for these refusals.
            Self::FittingRefused(f) => format!("Cannot {} while submerged!", fitting_verb(f)),
            _ => unreachable!("{self:?} is in another family"),
        }
    }

    /// The text of contacts, the enemy's attacks, the sea and the weather.
    fn contact_text(&self, m: &Messages) -> String {
        let bearing = |b: u32| format!("{:03}", b % 360);
        match *self {
            Self::MineHit => "We've hit a mine, sir!".into(),
            Self::NetCaught => "We're caught in an anti-submarine net, sir!".into(),
            Self::Survivors => "Survivors in the water, sir!".into(),
            Self::StarShell => "Star shell, sir!".into(),
            Self::ShallowWaters => m
                .text(
                    crate::messages::id::SHALLOW_WATERS,
                    "We've touched the bottom, sir!",
                )
                .into(),
            Self::DepthUnderKeel(d) => m.line(
                crate::messages::id::DEPTH_UNDER_KEEL,
                "Depth under keel is %d meters, sir!",
                &[&d.to_string()],
            ),
            Self::Hedgehog => "Splashes close by, sir! Hedgehog!".into(),
            Self::NearestVisual(Some((b, range))) => m.line(
                id::NEAREST_VISUAL_CONTACT,
                "Nearest visual contact at bearing %03.0f, range %.0f meters!",
                &[&bearing(b), &range.to_string()],
            ),
            Self::NearestVisual(None) => m
                .text(id::NEAREST_VISUAL_CONTACT + 1, "No visual contact!")
                .into(),
            Self::WeatherChange { worse: false } => m
                .text(text::WEATHER_IMPROVING, "The weather is improving!")
                .into(),
            Self::WeatherChange { worse: true } => m
                .text(
                    text::WEATHER_IMPROVING + 1,
                    "The weather is changing for the worse!",
                )
                .into(),
            Self::WeatherSummary {
                fog,
                clouds,
                precip,
                wind,
                heading,
            } => m.weather_summary(fog, clouds, precip, wind, heading),
            Self::Spotted {
                kind,
                bearing: b,
                range,
            } => {
                let (id, fallback) = match kind {
                    Sighting::Ship => (
                        id::SHIP_SPOTTED,
                        "Ship spotted, sir! Bearing %03d! %s range!",
                    ),
                    Sighting::Submarine => (
                        id::SUBMARINE_SPOTTED,
                        "Submarine spotted, sir! Bearing %03d! %s range!",
                    ),
                    Sighting::Aircraft => (
                        id::AIRCRAFT_SPOTTED,
                        "Aircraft spotted, sir! Bearing %03d! %s range!",
                    ),
                };
                m.line(id, fallback, &[&bearing(b), m.range_class_word(range)])
            }
            Self::AircraftAttacking => m
                .text(id::AIRCRAFT_ATTACKING, "Enemy aircraft engaging us, sir!")
                .into(),
            // fallback: the data has no report for an aircraft shot down.
            Self::AircraftShotDown => "Aircraft shot down, sir!".into(),
            // fallback: the data has no line for an aircraft's homing torpedo.
            Self::HomingTorpedoDropped => "Enemy aircraft dropped a homing torpedo, sir!".into(),
            // fallback: the data has no "ship sinking" string (the voice line exists).
            Self::ShipSinking => "Ship sinking, sir!".into(),
            Self::UnitDestroyed(a) => {
                let (k, fallback) = match a {
                    Allegiance::Enemy => (0, "Enemy Unit Destroyed"),
                    Allegiance::Friendly => (1, "Friendly Unit Destroyed"),
                    Allegiance::Neutral => (2, "Neutral Unit Destroyed"),
                };
                m.text(id::UNIT_DESTROYED + k, fallback).into()
            }
            Self::SoundContact(c) => m.sound_contact(&c),
            Self::Hydrophone(r) => hydrophone_text(m, r),
            // fallback: the data has no sonar echo report.
            Self::SonarEcho { bearing: b, range } => {
                format!("Sonar echo! Bearing {}, range {range} meters!", bearing(b))
            }
            Self::Pinging => m.text(id::PINGING, "Enemy is pinging us, sir!").into(),
            Self::RadarContact { bearing: b, range } => m.line(
                id::RADAR_CONTACT,
                "Radar contact, sir! Bearing %03d! %s range!",
                &[&bearing(b), m.range_class_word(range)],
            ),
            Self::RadarSignals { stronger: false } => {
                m.text(id::RADAR_SIGNALS, "Detecting radar signals!").into()
            }
            // fallback: the data has no "growing stronger" string.
            Self::RadarSignals { stronger: true } => format!(
                "{} Growing stronger!",
                m.text(id::RADAR_SIGNALS, "Detecting radar signals!")
                    .trim_end()
            ),
            Self::DepthCharges => m
                .text(id::DEPTH_CHARGES, "Depth charges in the water, sir!")
                .into(),
            Self::EnemyEngaging => m
                .text(text::ENEMY_ENGAGING, "Enemy ship engaging us, sir!")
                .into(),
            Self::Ramming => m
                .text(text::RAMMING, "Enemy ship is ramming us, sir!")
                .into(),
            Self::SpottedUs => m.text(text::SPOTTED_US, "We've been spotted, sir!").into(),
            Self::RadarDetected => m.text(text::DETECTED, "We have been detected, sir!").into(),
            Self::UnderAttack => m
                .text(text::UNDER_ATTACK, "We're under attack, sir!")
                .into(),
            // fallback: the data has no string for the mod-added lines.
            Self::IncomingTorpedo => "Incoming torpedo, sir!".into(),
            Self::SmokeOnHorizon => "Smoke on the horizon, sir!".into(),
            _ => unreachable!("{self:?} is in another family"),
        }
    }

    /// The text of damage and losses.
    fn damage_text(&self, m: &Messages) -> String {
        match *self {
            Self::Equipment { slot, destroyed } => {
                let (template, fallback) = if destroyed {
                    (id::NAMED_DESTROYED, "%s destroyed, sir!")
                } else {
                    (id::NAMED_DAMAGED, "%s damaged, sir!")
                };
                m.line(template, fallback, &[&equipment_name(m, slot)])
            }
            Self::EquipmentRepaired(slot) => {
                let (template, fallback) = repaired_template(slot);
                m.line(template, fallback, &[&equipment_name(m, slot)])
            }
            Self::FloodingUncontrolled => m
                .text(id::FLOODING_UNCONTROLLED, "We cannot stop the flooding!!!")
                .into(),
            Self::NoDamage { .. } => m.text(text::NO_DAMAGE, "No damage to repair").into(),
            Self::HullDamaged => m.text(id::HULL_DAMAGED, "Hull damaged, sir!").into(),
            Self::TakingDamage => m
                .text(id::TAKING_DAMAGE, "We're taking damage, sir!")
                .into(),
            Self::Flooding(level) => {
                let slot = level.min(2);
                let fallback = [
                    "We have flooding, sir!",
                    "We have heavy flooding, sir!",
                    "We have critical flooding, sir!",
                ][usize::from(slot)];
                m.text(id::FLOODING + u32::from(slot), fallback).into()
            }
            // The location's name (`636 + id`) where the hull compartment has one, so the
            // leak and the flooding level of one place read the same (and are said once).
            Self::FloodingIn(z) => m.line(
                id::FLOODING_IN,
                "Flooding in %s, sir!",
                &[&location_name(m, z)],
            ),
            // The location's name (`636 + id`), as the flooding lines (observed: "Diesel
            // Engines repaired", "Bow Torpedo damaged").
            Self::CompartmentRepaired(z) => m.line(
                id::NAMED_REPAIRED,
                "%s repaired, sir!",
                &[&location_name(m, z)],
            ),
            Self::CompartmentDamaged(z) => m.line(
                id::NAMED_DAMAGED,
                "%s damaged, sir!",
                &[&location_name(m, z)],
            ),
            Self::CompartmentDestroyed(z) => m.line(
                id::NAMED_DESTROYED,
                "%s destroyed, sir!",
                &[&zone_name(m, z)],
            ),
            Self::System { system, destroyed } => {
                let (template, fallback) = if destroyed {
                    (id::NAMED_DESTROYED, "%s destroyed, sir!")
                } else {
                    (id::NAMED_DAMAGED, "%s damaged, sir!")
                };
                m.line(template, fallback, &[m.system(system)])
            }
            Self::CriticalDepth => m
                .text(id::CRITICAL_DEPTH, "We are closing to critical depth, sir!")
                .into(),
            Self::TooDeep => m
                .text(text::TOO_DEEP, "We are diving too deep, sir!")
                .into(),
            Self::BoatDestroyed => m.text(id::BOAT_DESTROYED, "U-Boat destroyed.").into(),
            _ => unreachable!("{self:?} is in another family"),
        }
    }

    /// The text of the battery, fuel and air.
    fn supply_text(&self, m: &Messages) -> String {
        match *self {
            Self::BatteryLow(p) => m.line(
                text::BATTERY_DOWN,
                "Battery down to %d%%, sir!",
                &[&p.to_string()],
            ),
            Self::BatteryEmpty => m
                .text(text::BATTERY_DOWN + 1, "Batteries empty, sir!")
                .into(),
            Self::Fuel { percent, range_nm } => {
                let mut line = m.line(
                    text::FUEL_DOWN,
                    "Diesel fuel reserve down to %d%%, sir!",
                    &[&percent.to_string()],
                );
                if let Some(nm) = range_nm {
                    line = format!(
                        "{} {} {nm} nm",
                        line.trim_end(),
                        m.text(text::RANGE, "Range:").trim()
                    );
                }
                line
            }
            Self::FuelEmpty => m
                .text(text::FUEL_DOWN + 1, "We're out of diesel fuel sir!")
                .into(),
            Self::OxygenLow(p) => m.line(
                text::OXYGEN_DOWN,
                "Oxygen down to %d%%, sir!",
                &[&p.to_string()],
            ),
            Self::OxygenOut => m
                .text(
                    text::OXYGEN_DOWN + 1,
                    "We're out of oxygen! We must surface, sir!",
                )
                .into(),
            Self::OxygenReserve(p) => m.line(
                text::OXYGEN_RESERVE,
                "Oxygen reserve %d%%, sir!",
                &[&p.to_string()],
            ),
            Self::OxygenPercent(p) => m.line(
                text::OXYGEN_PERCENT,
                "Oxygen at %02.0f percent.",
                &[&format!("{p:02}")],
            ),
            Self::OxygenNormal => m
                .text(text::OXYGEN_PERCENT + 1, "Oxygen back to 21 percent.")
                .into(),
            Self::OxygenLimit => m
                .text(
                    text::OXYGEN_PERCENT + 2,
                    "Oxygen at the limit; going on the bottles.",
                )
                .into(),
            Self::AirLow(p) => m.line(
                text::AIR_DOWN,
                "Compressed air down to %d%%, sir!",
                &[&p.to_string()],
            ),
            Self::AirEmpty => m
                .text(text::AIR_DOWN + 1, "We're out of compressed air, sir!")
                .into(),
            Self::AirReserve(p) => m.line(
                text::OXYGEN_RESERVE + 1,
                "Compressed air reserve %d%%, sir!",
                &[&p.to_string()],
            ),
            _ => unreachable!("{self:?} is in another family"),
        }
    }
}

/// The sound man's answer to a hydrophone order (strings 4900, 4912–4923).
fn hydrophone_text(m: &Messages, r: HydrophoneReport) -> String {
    use crate::messages::bearing_digits;
    match r {
        HydrophoneReport::Sweeping => m.text(id::SWEEPING, "Sweeping!").into(),
        HydrophoneReport::Nearest {
            contact: c,
            warship,
        } => {
            let (sid, fallback) = if warship {
                (
                    id::NEAREST_WARSHIP_CONTACT,
                    "Nearest warship sound contact: %s %s! %s Bearing %03.0f! %s",
                )
            } else {
                (
                    id::NEAREST_SOUND_CONTACT,
                    "Nearest sound contact: %s %s! %s Bearing %03.0f! %s",
                )
            };
            m.line(
                sid,
                fallback,
                &[
                    m.contact_class(c.class),
                    m.contact_speed(c.speed),
                    m.contact_aspect(c.closing),
                    &bearing_digits(c.bearing),
                    m.sonar_range(c.range),
                ],
            )
        }
        HydrophoneReport::NoContact { warship: false } => {
            m.text(id::NO_SOUND_CONTACT, "No sound contact!").into()
        }
        HydrophoneReport::NoContact { warship: true } => m
            .text(id::NO_WARSHIP_CONTACT, "No warship sound contact!")
            .into(),
        HydrophoneReport::Following(c) => m.line(
            id::FOLLOWING_CONTACT,
            "Following contact %s! Bearing %03.0f! %s! %s",
            &[
                m.contact_class(c.class),
                &bearing_digits(c.bearing),
                m.contact_speed(c.speed),
                m.contact_aspect(c.closing),
            ],
        ),
        HydrophoneReport::NowOn(c) => m.line(
            id::CONTACT_NOW_ON,
            "%s now on Bearing %03.0f, %s! %s",
            &[
                m.contact_class(c.class),
                &bearing_digits(c.bearing),
                m.contact_speed(c.speed),
                m.contact_aspect(c.closing),
            ],
        ),
        HydrophoneReport::Lost { class, bearing } => m.line(
            id::CONTACT_LOST,
            "%s lost on Bearing %03.0f!",
            &[m.contact_class(class), &bearing_digits(bearing)],
        ),
    }
}

/// fallback: no set has a line for the deck fittings (the packs' layout names their
/// buttons "DF Antenna Up", "Flag Up").
fn fitting_text(f: opensh_sim::fittings::Fitting, up: bool) -> &'static str {
    use opensh_sim::fittings::Fitting as F;
    match (f, up) {
        (F::Aerial, true) => "Radio aerial raised!",
        (F::Aerial, false) => "Radio aerial lowered!",
        (F::Hatches, true) => "Hatches open!",
        (F::Hatches, false) => "Hatches closed!",
        (F::Flag, true) => "Flag raised!",
        (F::Flag, false) => "Flag lowered!",
        (F::CrewOnDeck, true) => "Crew on deck!",
        (F::CrewOnDeck, false) => "Crew below deck!",
    }
}

/// What a refused fitting order would have done ("open the hatches").
fn fitting_verb(f: opensh_sim::fittings::Fitting) -> &'static str {
    use opensh_sim::fittings::Fitting as F;
    match f {
        F::Aerial => "raise the aerial",
        F::Hatches => "open the hatches",
        F::Flag => "raise the flag",
        F::CrewOnDeck => "send the crew on deck",
    }
}
