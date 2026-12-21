//! The log text of a report ([`Report::text`]), by report family.

use super::*;

/// Water under the keel (metres) from which the echo sounder finds no bottom: the data's own
/// line says it is deeper than this (*reference*).
const SOUNDING_LIMIT: u32 = 1000;

impl Report {
    /// The log line: the line's text with the officer's code; empty if the set has no
    /// such line (nothing is shown or said then).
    pub fn text(&self, m: &Messages) -> String {
        let body = self.body(m);
        let body = body.trim_end();
        if body.is_empty() {
            return String::new();
        }
        match self.role() {
            Some(r) => format!("{}: {body}", r.log_code()),
            None => body.to_string(),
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
            Self::Telegraph(t) => m.text(telegraph_id(t)).into(),
            Self::SetSpeed(kn) => m.line(text::SET_SPEED, &[&kn.to_string()]),
            Self::CrashDive => m.text(id::CRASH_DIVE).into(),
            Self::BlowBallast => m.text(id::BLOW_BALLAST).into(),
            Self::NewCourse(c) => m.line(id::NEW_COURSE, &[&bearing(c)]),
            Self::Rudder(d) if is_hard_over(d) => {
                m.text(text::HARD_TO_PORT + u32::from(d > 0)).into()
            }
            Self::Rudder(0) => m.text(text::HARD_TO_PORT + 2).into(),
            Self::Rudder(d) => {
                let n = format!("{:02}", d.unsigned_abs());
                m.line(text::RUDDER_PORT + u32::from(d > 0), &[&n])
            }
            Self::NewDepth(d) => m.line(id::NEW_DEPTH, &[&d.to_string()]),
            Self::PeriscopeDepth => m.text(id::PERISCOPE_DEPTH).into(),
            Self::SnorkelDepth => m.text(text::SNORKEL_DEPTH).into(),
            Self::Surface => m.text(id::SURFACE).into(),
            Self::Snorkel(up) => m.text(text::RAISING_SNORKEL + u32::from(!up)).into(),
            Self::CurrentDepth(d) => m.line(id::CURRENT_DEPTH, &[&d.to_string()]),
            Self::RigSilent => m.text(id::RIG_SILENT).into(),
            Self::SecureSilent => m.text(id::SECURE_SILENT).into(),
            Self::Refusal(r) => m.refusal(r),
            Self::CrewShort(c) => m.line(id::CREW_SHORT, &[m.compartment(c)]),
            Self::AirSpent => m.text(id::AIR_SPENT).into(),
            _ => unreachable!("{self:?} is in another family"),
        }
    }

    /// The text of the weapons, the deck and the periscopes.
    fn weapon_text(&self, m: &Messages) -> String {
        use crate::messages::own;
        match *self {
            Self::FiringTube(t) => m.line(id::FIRING_TUBE, &[&(u32::from(t) + 1).to_string()]),
            Self::TorpedoRunning => m.text(text::TORPEDO_IN_WATER).into(),
            Self::TorpedoImpact => m.text(id::TORPEDO_IMPACT).into(),
            Self::TorpedoDud => m.text(id::TORPEDO_DUD).into(),
            Self::TorpedoMissed => m.text(id::TORPEDO_MISSED).into(),
            Self::TorpedoPremature => m.text(own::TORPEDO_PREMATURE).into(),
            Self::TorpedoUnderKeel => m.text(own::TORPEDO_UNDER_KEEL).into(),
            Self::TorpedoCircling => m.text(own::TORPEDO_CIRCLING).into(),
            Self::GunOrder(line) => m.text(line.text()).into(),
            Self::GunMode { deck, fire } => {
                use crate::messages::id as mid;
                m.text(match (deck, fire) {
                    (true, true) => mid::DECK_FIRING_AT_WILL,
                    (true, false) => mid::DECK_HOLDING_FIRE,
                    (false, true) => mid::FLAK_FIRING_AT_WILL,
                    (false, false) => mid::FLAK_HOLDING_FIRE,
                })
                .into()
            }
            Self::TubeReady(t) => m.line(id::TUBE_READY, &[&(u32::from(t) + 1).to_string()]),
            Self::TubeStatus { tube, state } => {
                let line = match state {
                    TubeState::Ready => id::TUBE_READY,
                    TubeState::Loading => text::TUBE_EMPTY + 1,
                    TubeState::Empty => text::TUBE_EMPTY,
                };
                m.line(line, &[&(u32::from(tube) + 1).to_string()])
            }
            Self::Solution(s) => m
                .text(match s {
                    SolutionLine::Computing { aft } => {
                        text::COMPUTING_SOLUTION + 2 * u32::from(aft)
                    }
                    SolutionLine::Ready => text::SOLUTION_READY,
                    SolutionLine::Cannot { aft } => text::CANNOT_COMPUTE + u32::from(aft),
                })
                .into(),
            Self::DeckWork(w) => m
                .text(match w {
                    DeckWork::Reloading => id::DECK_RELOADING,
                    DeckWork::Reloaded => id::DECK_RELOADED,
                    DeckWork::BadWeather => id::DECK_BAD_WEATHER,
                    DeckWork::CanDive => id::DECK_CAN_DIVE,
                })
                .into(),
            Self::TransferNotPossible => m.text(id::TRANSFER_NOT_POSSIBLE).into(),
            Self::DiveWait { minutes, alarm } => {
                let line = if alarm {
                    id::DIVE_WAIT_ALARM
                } else {
                    id::DIVE_WAIT
                };
                m.line(line, &[&minutes.to_string()])
            }
            Self::PeriscopeStopped {
                scope,
                reason,
                refused,
            } => periscope_stopped(m, scope, reason, refused),
            Self::DeployingDecoys => m.text(id::DEPLOYING_DECOYS).into(),
            Self::Propulsion { recharge } => {
                m.text(id::STANDARD_PROPULSION + u32::from(recharge)).into()
            }
            Self::IdentifyingTarget => m.text(id::IDENTIFYING_TARGET).into(),
            Self::DecoysNotAvailable => m.text(id::DECOYS_NOT_AVAILABLE).into(),
            // OpenSH's own lines: no set has a line for the deck fittings.
            Self::Fitting { fitting, up } => m
                .text(own::FITTINGS + 2 * fitting_slot(fitting) + u32::from(!up))
                .into(),
            Self::FittingRefused(f) => m.text(own::FITTING_REFUSED + fitting_slot(f)).into(),
            _ => unreachable!("{self:?} is in another family"),
        }
    }

    /// The text of contacts, the enemy's attacks, the sea and the weather.
    fn contact_text(&self, m: &Messages) -> String {
        use crate::messages::own;
        let bearing = |b: u32| format!("{:03}", b % 360);
        match *self {
            Self::MineHit => m.text(own::MINE_HIT).into(),
            Self::NetCaught => m.text(own::NET_CAUGHT).into(),
            Self::Survivors => m.text(own::SURVIVORS).into(),
            Self::StarShell => m.text(own::STAR_SHELL).into(),
            Self::ShallowWaters => m.text(id::SHALLOW_WATERS).into(),
            Self::DepthUnderKeel(d) if d >= SOUNDING_LIMIT => {
                m.line(id::DEPTH_UNDER_KEEL + 1, &[&SOUNDING_LIMIT.to_string()])
            }
            Self::DepthUnderKeel(d) => m.line(id::DEPTH_UNDER_KEEL, &[&d.to_string()]),
            Self::Hedgehog => m.text(own::HEDGEHOG).into(),
            Self::NearestVisual(Some((b, range))) => m.line(
                id::NEAREST_VISUAL_CONTACT,
                &[&bearing(b), &range.to_string()],
            ),
            Self::NearestVisual(None) => m.text(id::NEAREST_VISUAL_CONTACT + 1).into(),
            Self::WeatherChange { worse } => {
                m.text(text::WEATHER_IMPROVING + u32::from(worse)).into()
            }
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
                let id = match kind {
                    Sighting::Ship => id::SHIP_SPOTTED,
                    Sighting::Submarine => id::SUBMARINE_SPOTTED,
                    Sighting::Aircraft => id::AIRCRAFT_SPOTTED,
                };
                m.line(id, &[&bearing(b), m.range_class_word(range)])
            }
            Self::AircraftAttacking => m.text(id::AIRCRAFT_ATTACKING).into(),
            // OpenSH's own lines: the data has none for these.
            Self::AircraftShotDown => m.text(own::AIRCRAFT_SHOT_DOWN).into(),
            Self::HomingTorpedoDropped => m.text(own::HOMING_TORPEDO).into(),
            // The data has no "ship sinking" string (the voice line exists).
            Self::ShipSinking => m.text(own::SHIP_SINKING).into(),
            Self::UnitDestroyed(a) => {
                let k = match a {
                    Allegiance::Enemy => 0,
                    Allegiance::Friendly => 1,
                    Allegiance::Neutral => 2,
                };
                m.text(id::UNIT_DESTROYED + k).into()
            }
            Self::SoundContact(c) => m.sound_contact(&c),
            Self::Hydrophone(r) => hydrophone_text(m, r),
            Self::SonarEcho { bearing: b, range } => {
                m.line(own::SONAR_ECHO, &[&bearing(b), &range.to_string()])
            }
            Self::Pinging => m.text(id::PINGING).into(),
            Self::RadarContact { bearing: b, range } => {
                m.line(id::RADAR_CONTACT, &[&bearing(b), m.range_class_word(range)])
            }
            Self::RadarSignals { stronger: false } => m.text(id::RADAR_SIGNALS).into(),
            // The data has no "growing stronger" string: OpenSH's own line around it.
            Self::RadarSignals { stronger: true } => {
                let signals = m.text(id::RADAR_SIGNALS);
                if signals.is_empty() {
                    String::new()
                } else {
                    m.line(own::RADAR_STRONGER, &[signals])
                }
            }
            Self::DepthCharges => m.text(id::DEPTH_CHARGES).into(),
            Self::EnemyEngaging => m.text(text::ENEMY_ENGAGING).into(),
            Self::Ramming => m.text(text::RAMMING).into(),
            Self::SpottedUs => m.text(text::SPOTTED_US).into(),
            Self::RadarDetected => m.text(text::DETECTED).into(),
            Self::UnderAttack => m.text(text::UNDER_ATTACK).into(),
            // OpenSH's own lines for the mod-added reports.
            Self::IncomingTorpedo => m.text(own::INCOMING_TORPEDO).into(),
            Self::SmokeOnHorizon => m.text(own::SMOKE_ON_HORIZON).into(),
            // The packs' own lines: the set's string (the log asks for them only where the
            // set has the line, `Messages::has`).
            Self::Pack(line) => m.text(line.text_id()).into(),
            _ => unreachable!("{self:?} is in another family"),
        }
    }

    /// The text of damage and losses.
    fn damage_text(&self, m: &Messages) -> String {
        let named = |destroyed: bool| {
            if destroyed {
                id::NAMED_DESTROYED
            } else {
                id::NAMED_DAMAGED
            }
        };
        match *self {
            Self::Equipment { slot, destroyed } => {
                m.line(named(destroyed), &[&equipment_name(m, slot)])
            }
            Self::EquipmentRepaired(slot) => {
                m.line(repaired_template(slot), &[&equipment_name(m, slot)])
            }
            Self::FloodingUncontrolled => m.text(id::FLOODING_UNCONTROLLED).into(),
            Self::NoDamage { .. } => m.text(text::NO_DAMAGE).into(),
            Self::HullDamaged => m.text(id::HULL_DAMAGED).into(),
            Self::TakingDamage => m.text(id::TAKING_DAMAGE).into(),
            Self::Medic => m.text(text::MEDIC).into(),
            Self::MenDown => m.text(id::MEN_DOWN).into(),
            Self::Flooding(level) => m.text(id::FLOODING + u32::from(level.min(2))).into(),
            // The location's name (`636 + id`) where the hull compartment has one, so the
            // leak and the flooding level of one place read the same (and are said once).
            Self::FloodingIn(z) => m.line(id::FLOODING_IN, &[&location_name(m, z)]),
            // The location's name (`636 + id`), as the flooding lines (observed: the
            // engine room repaired, the bow torpedo room damaged).
            Self::CompartmentRepaired(z) => m.line(id::NAMED_REPAIRED, &[&location_name(m, z)]),
            Self::CompartmentDamaged(z) => m.line(id::NAMED_DAMAGED, &[&location_name(m, z)]),
            Self::CompartmentDestroyed(z) => m.line(id::NAMED_DESTROYED, &[&zone_name(m, z)]),
            Self::System { system, destroyed } => m.line(named(destroyed), &[m.system(system)]),
            Self::CriticalDepth => m.text(id::CRITICAL_DEPTH).into(),
            Self::TooDeep => m.text(text::TOO_DEEP).into(),
            Self::OverloadWarning => m.text(id::DIESEL_OVERLOAD_WARNING).into(),
            Self::BoatDestroyed => m.text(id::BOAT_DESTROYED).into(),
            _ => unreachable!("{self:?} is in another family"),
        }
    }

    /// The text of the battery, fuel and air.
    fn supply_text(&self, m: &Messages) -> String {
        let percent = |line: u32, p: u32| m.line(line, &[&p.to_string()]);
        match *self {
            Self::BatteryLow(p) => percent(text::BATTERY_DOWN, p),
            Self::BatteryEmpty => m.text(text::BATTERY_DOWN + 1).into(),
            Self::BatteryRecharged(p) => percent(text::BATTERY_RECHARGED, p),
            Self::Fuel {
                percent: p,
                range_nm,
            } => {
                let mut line = percent(text::FUEL_DOWN, p);
                if let Some(nm) = range_nm
                    && !line.is_empty()
                {
                    line = format!("{} {} {nm} nm", line.trim_end(), m.text(text::RANGE).trim());
                }
                line
            }
            Self::FuelEmpty => m.text(text::FUEL_DOWN + 1).into(),
            Self::OxygenLow(p) => percent(text::OXYGEN_DOWN, p),
            Self::OxygenOut => m.text(text::OXYGEN_DOWN + 1).into(),
            Self::OxygenReserve(p) => percent(text::OXYGEN_RESERVE, p),
            Self::OxygenPercent(p) => m.line(text::OXYGEN_PERCENT, &[&format!("{p:02}")]),
            Self::OxygenNormal => m.text(text::OXYGEN_PERCENT + 1).into(),
            Self::OxygenLimit => m.text(text::OXYGEN_PERCENT + 2).into(),
            Self::AirLow(p) => percent(text::AIR_DOWN, p),
            Self::AirEmpty => m.text(text::AIR_DOWN + 1).into(),
            Self::AirReserve(p) => percent(text::OXYGEN_RESERVE + 1, p),
            _ => unreachable!("{self:?} is in another family"),
        }
    }
}

/// The sound man's answer to a hydrophone order (strings 4900, 4912–4923).
fn hydrophone_text(m: &Messages, r: HydrophoneReport) -> String {
    use crate::messages::bearing_digits;
    match r {
        HydrophoneReport::Sweeping => m.text(id::SWEEPING).into(),
        HydrophoneReport::Nearest {
            contact: c,
            warship,
        } => {
            let sid = if warship {
                id::NEAREST_WARSHIP_CONTACT
            } else {
                id::NEAREST_SOUND_CONTACT
            };
            m.line(
                sid,
                &[
                    m.contact_class(c.class),
                    m.contact_speed(c.speed),
                    m.contact_aspect(c.aspect),
                    &bearing_digits(c.bearing),
                    m.sonar_range(c.range),
                ],
            )
        }
        HydrophoneReport::NoContact { warship } => m
            .text(if warship {
                id::NO_WARSHIP_CONTACT
            } else {
                id::NO_SOUND_CONTACT
            })
            .into(),
        HydrophoneReport::Following(c, change) => m.line(
            id::FOLLOWING_CONTACT,
            &[
                m.contact_class(c.class),
                &bearing_digits(c.bearing),
                m.contact_change(change),
                m.contact_aspect(c.aspect),
            ],
        ),
        HydrophoneReport::NowOn(c) => m.line(
            id::CONTACT_NOW_ON,
            &[
                m.contact_class(c.class),
                &bearing_digits(c.bearing),
                m.contact_speed(c.speed),
                m.contact_aspect(c.aspect),
            ],
        ),
        HydrophoneReport::Lost { class, bearing } => m.line(
            id::CONTACT_LOST,
            &[m.contact_class(class), &bearing_digits(bearing)],
        ),
    }
}

/// A deck fitting's slot in OpenSH's own fitting lines (aerial, hatches, flag, crew).
fn fitting_slot(f: opensh_sim::fittings::Fitting) -> u32 {
    use opensh_sim::fittings::Fitting as F;
    match f {
        F::Aerial => 0,
        F::Hatches => 1,
        F::Flag => 2,
        F::CrewOnDeck => 3,
    }
}
