//! The phrase tables: voice lines of ranges, tubes, systems, equipment and refusals, and
//! the names and texts the log lines use.

use super::*;

pub(super) fn range_phrase(r: RangeClass) -> &'static str {
    match r {
        RangeClass::Short => "Short_range",
        RangeClass::Medium => "Medium_range",
        RangeClass::Long => "Long_range",
    }
}

/// The sound man's aspect word (the voice lines of 840–842).
pub(super) fn aspect_phrase(a: Aspect) -> &'static str {
    match a {
        Aspect::Closing => "Closing",
        Aspect::MovingAway => "Moving_away",
        Aspect::Constant => "Constant_distance",
    }
}

/// The sound man's class word (`Message_SO.cfg` message 1).
pub(super) fn contact_class_phrase(c: ContactClass) -> &'static str {
    match c {
        ContactClass::Warship => "Warship",
        ContactClass::Merchant => "Merchant",
    }
}

pub(super) fn number(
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

pub(super) const TUBE_FIRING: [&str; 6] = [
    "Firing_tube_1",
    "Firing_tube_2",
    "Firing_tube_3",
    "Firing_tube_4",
    "Firing_tube_5",
    "Firing_tube_6",
];
pub(super) const TUBE_READY: [&str; 6] = [
    "Tube_1_ready_sir",
    "Tube_2_ready_sir",
    "Tube_3_ready_sir",
    "Tube_4_ready_sir",
    "Tube_5_ready_sir",
    "Tube_6_ready_sir",
];

/// The voice line of a tube's state in the tube report: the numbered lines of tubes 1–6,
/// the data's unnumbered one beyond (the message files' `MsgOgg00`, `Message_WE.cfg`
/// messages 2, 4 and 5).
pub(super) fn tube_state_phrase(tube: u8, state: TubeState) -> &'static str {
    const LOADING: [&str; 7] = [
        "Tube_1_loading_sir",
        "Tube_2_loading_sir",
        "Tube_3_loading_sir",
        "Tube_4_loading_sir",
        "Tube_5_loading_sir",
        "Tube_6_loading_sir",
        "Tube_loading_sir",
    ];
    const EMPTY: [&str; 7] = [
        "Tube_1_empty_sir",
        "Tube_2_empty_sir",
        "Tube_3_empty_sir",
        "Tube_4_empty_sir",
        "Tube_5_empty_sir",
        "Tube_6_empty_sir",
        "Tube_empty_sir",
    ];
    let i = usize::from(tube).min(6);
    match state {
        TubeState::Ready => TUBE_READY.get(i).copied().unwrap_or("Tube_ready_sir"),
        TubeState::Loading => LOADING[i],
        TubeState::Empty => EMPTY[i],
    }
}

/// The officer who reports a piece of equipment by damage slot and its "damaged" voice
/// line, which also names its group (the bow tubes' slots share one, the two diesels do
/// not): `equipment_phrase` of a damaged item. `None` where the data has no line.
pub fn equipment_group(slot: u16) -> Option<(Role, &'static str)> {
    equipment_phrase(slot, EquipmentState::Damaged)
}

/// The officer and phrase of a system report, if the data has a phrase.
pub(super) fn system_phrase(system: BoatSystem, destroyed: bool) -> Option<(Role, &'static str)> {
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

/// What became of a piece of equipment, for its voice line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum EquipmentState {
    Damaged,
    Destroyed,
    Repaired,
}

/// The officer and voice line for a piece of equipment by damage slot (named `451 + slot`
/// in the menu strings): the data's lines for the system (`…_damaged`, `…_destroyed`, and
/// `…_repaired`, `…_ready` or `…_intact` when it works again). `None` where the data has
/// none (the radio antenna's own, the active sonar, unnamed tubes).
pub(super) fn equipment_phrase(slot: u16, state: EquipmentState) -> Option<(Role, &'static str)> {
    sensor_phrase(slot, state)
        .or_else(|| engineering_phrase(slot, state))
        .or_else(|| weapon_phrase(slot, state))
}

/// The line for a state: damaged, destroyed or back in service.
fn pick(state: EquipmentState, d: &'static str, x: &'static str, r: &'static str) -> &'static str {
    match state {
        EquipmentState::Damaged => d,
        EquipmentState::Destroyed => x,
        EquipmentState::Repaired => r,
    }
}

/// The periscopes, radio, radar and hydrophones.
fn sensor_phrase(slot: u16, state: EquipmentState) -> Option<(Role, &'static str)> {
    use Role::{RadioMan as Ra, SoundMan as So, WeaponsOfficer as We};
    Some(match slot {
        0 => (
            We,
            pick(
                state,
                "Attack_periscope_damaged_sir",
                "Attack_periscope_destroyed_sir",
                "Attack_periscope_ready_sir",
            ),
        ),
        1 => (
            We,
            pick(
                state,
                "Observation_periscope_damaged_sir",
                "Observation_periscope_destroyed_sir",
                "Observation_periscope_ready_sir",
            ),
        ),
        2 | 5 => (
            Ra,
            pick(
                state,
                "Radio_damaged_sir",
                "Radio_destroyed_sir",
                "Radio_repaired_sir",
            ),
        ),
        3 | 6 => (
            Ra,
            pick(
                state,
                "Radar_damaged_sir",
                "Radar_destroyed_sir",
                "Radar_repaired_sir",
            ),
        ),
        4 => (
            So,
            pick(
                state,
                "Hydrophones_damaged",
                "Hydrophones_destroyed",
                "Hydrophones_repaired",
            ),
        ),
        _ => return None,
    })
}

/// The engines, pumps, tanks, batteries, planes, rudders and propellers.
fn engineering_phrase(slot: u16, state: EquipmentState) -> Option<(Role, &'static str)> {
    use Role::ChiefEngineer as Ce;
    Some(match slot {
        7 => (
            Ce,
            pick(state, "Pumps_damaged", "Pumps_destroyed", "Pumps_intact"),
        ),
        8 => (
            Ce,
            pick(
                state,
                "Fuel_Tanks_damaged",
                "Fuel_Tanks_heavily_damaged",
                "Fuel_Tanks_intact",
            ),
        ),
        9 => (
            Ce,
            pick(
                state,
                "Starboard_Diesel_engine_damaged",
                "Starboard_Diesel_engine_destroyed",
                "Diesel_engines_ready",
            ),
        ),
        10 => (
            Ce,
            pick(
                state,
                "Port_Diesel_engine_damaged",
                "Port_Diesel_engine_destroyed",
                "Diesel_engines_ready",
            ),
        ),
        11 | 30 => (
            Ce,
            pick(
                state,
                "Starboard_Electric_engine_damaged",
                "Starboard_Electric_engine_destroyed",
                "Electric_engines_ready",
            ),
        ),
        12 | 31 => (
            Ce,
            pick(
                state,
                "Port_Electric_engine_damaged",
                "Port_Electric_engine_destroyed",
                "Electric_engines_ready",
            ),
        ),
        13 => (
            Ce,
            pick(
                state,
                "Compressor_damaged",
                "Compressor_destroyed",
                "Compressor_intact",
            ),
        ),
        15 => (
            Ce,
            pick(
                state,
                "Bow_planes_damaged",
                "Dive_planes_destroyed",
                "Dive_planes_intact",
            ),
        ),
        16 | 17 => (
            Ce,
            pick(
                state,
                "Batteries_damaged",
                "Batteries_destroyed",
                "Batteries_intact",
            ),
        ),
        19 => (
            Ce,
            pick(
                state,
                "Stern_planes_damaged",
                "Dive_planes_destroyed",
                "Dive_planes_intact",
            ),
        ),
        20 | 21 => (
            Ce,
            pick(state, "Rudder_damaged", "Rudder_destroyed", "Rudder_intact"),
        ),
        22 | 23 => (
            Ce,
            pick(
                state,
                "Propeller_damaged",
                "Propeller_destroyed",
                "Propeller_ready",
            ),
        ),
        25 => (
            Ce,
            pick(
                state,
                "Snorkel_damaged",
                "Snorkel_destroyed",
                "Snorkel_intact",
            ),
        ),
        _ => return None,
    })
}

/// The tubes and guns.
fn weapon_phrase(slot: u16, state: EquipmentState) -> Option<(Role, &'static str)> {
    use Role::WeaponsOfficer as We;
    Some(match slot {
        14 | 35..=38 => (
            We,
            pick(
                state,
                "Bow_tubes_damaged_sir",
                "Bow_tubes_destroyed_sir",
                "Bow_tubes_ready_sir",
            ),
        ),
        18 => (
            We,
            pick(
                state,
                "Stern_tube_damaged_sir",
                "Stern_tube_destroyed_sir",
                "Stern_tube_ready_sir",
            ),
        ),
        24 => (
            We,
            pick(
                state,
                "Deck_gun_damaged_sir",
                "Deck_gun_destroyed_sir",
                "Deck_gun_ready_sir",
            ),
        ),
        26..=28 => (
            We,
            pick(
                state,
                "Flak_gun_damaged_sir",
                "Flak_gun_destroyed_sir",
                "Flak_gun_ready_sir",
            ),
        ),
        _ => return None,
    })
}

/// The log template of an item back in service (`707` "%s repaired", `708` "%s ready",
/// `709` "%s intact"): the word its voice line in the data ends with
/// ([`equipment_phrase`]: the engines, tubes, guns and periscopes are "ready", the pumps,
/// fuel tanks, compressor, batteries, planes, rudders and snorkel "intact", the radio,
/// radar and hydrophones "repaired"); "repaired" where the data has no line (*our
/// reading*, matching the observed ready and intact lines for a diesel engine and a fuel
/// tank, `notes/observed/crew/repair.md`).
pub(super) fn repaired_template(slot: u16) -> u32 {
    use crate::messages::id;
    let word = equipment_phrase(slot, EquipmentState::Repaired)
        .map(|(_, p)| p.trim_end_matches("_sir").rsplit('_').next().unwrap_or(""));
    match word {
        Some("ready") => id::NAMED_READY,
        Some("intact") => id::NAMED_INTACT,
        _ => id::NAMED_REPAIRED,
    }
}

/// The voice line of a crew refusal the data has one for (the watch officer's rough-sea
/// lines).
pub(super) fn refusal_phrase(r: CrewRefusal) -> Option<(Role, &'static str)> {
    match r {
        CrewRefusal::DeckGunRoughSea => Some((
            Role::WatchOfficer,
            "Cannot_man_the_deck_gun_Sea_is_too_rough_sir",
        )),
        CrewRefusal::FlakRoughSea => Some((
            Role::WatchOfficer,
            "Cannot_man_the_flak_gun_Sea_is_too_rough_sir",
        )),
        // The weapons officer's clip of the line (its text is 4510; 4527 is shown, the
        // observer, 2026-12-13, screenshot).
        CrewRefusal::TooDeepToLaunch => {
            Some((Role::WeaponsOfficer, "We_are_too_deep_to_launch_sir"))
        }
        // The chief's line of the same words (4408).
        CrewRefusal::RechargeSubmerged => Some((Role::ChiefEngineer, "We_have_to_surface_sir")),
        // The sound man's clip of the line (4909).
        CrewRefusal::SonarOff => Some((Role::SoundMan, "Sonar_is_off")),
        _ => None,
    }
}

/// Who reports a refusal: the voiced ones' speaker; the guns' crew reports by the weapons
/// officer (the observer, 2026-12-13, screenshot: the flak-not-manned line with `WE:`); the helm
/// refusal has no speaker (observed: string 4970 without a prefix).
pub(super) fn refusal_role(r: CrewRefusal) -> Option<Role> {
    match r {
        // The gun lines of the weapons officer's blocks (645–661, 4500–4527; *ours*:
        // 4522, 4523 and 661 are not observed in the log).
        CrewRefusal::DeckGunNotCrewed
        | CrewRefusal::FlakNotActive
        | CrewRefusal::FlakCrewShort
        | CrewRefusal::NoDeckGun
        | CrewRefusal::NoFlakGun => Some(Role::WeaponsOfficer),
        // The chief's line without a voice clip (4417, his block of the strings).
        CrewRefusal::SnorkelNotAvailable => Some(Role::ChiefEngineer),
        _ => refusal_phrase(r).map(|(role, _)| role),
    }
}

/// The rudder angle (degrees) at or beyond which an order is "hard over".
pub(super) fn is_hard_over(degrees: i32) -> bool {
    f64::from(degrees.unsigned_abs()) >= opensh_sim::orders::HARD_RUDDER_DEG - 0.5
}

/// The name of the equipment in damage slot `slot` (`451 + slot`).
pub(super) fn equipment_name(m: &Messages, slot: u16) -> String {
    m.text(crate::messages::id::EQUIPMENT_NAMES + u32::from(slot))
        .to_string()
}

/// The location's name (`636 + id`) of damage location `index` (the hull compartments,
/// then the tower "Watch Tower", the casing "Forward Deck" and the flak "Flak Gun":
/// `damage::equipment::location_of_index`) where it has one, else the zone's name
/// ([`zone_name`]).
pub(super) fn location_name(m: &Messages, index: u8) -> String {
    opensh_sim::damage::equipment::location_of_index(usize::from(index))
        .map_or_else(|| zone_name(m, index), |c| m.compartment(c).to_string())
}

/// The name of a boat damage zone by location index (`damage::BOAT_COMPARTMENTS`, then
/// `damage::OUTER_ZONES`).
pub(super) fn zone_name(m: &Messages, index: u8) -> String {
    let i = usize::from(index);
    let hull = opensh_sim::damage::BOAT_COMPARTMENTS.len();
    opensh_sim::damage::BOAT_COMPARTMENTS
        .get(i)
        .map(|z| z.name)
        .or_else(|| {
            opensh_sim::damage::OUTER_ZONES
                .get(i.checked_sub(hull)?)
                .map(|z| z.name)
        })
        .map_or_else(|| format!("compartment {index}"), |name| m.zone(name))
}

/// The log text of a cancelled periscope order (OpenSH's own lines: the data has no string
/// for it). A speed limit is named in knots, so the player knows how slow to go.
pub(super) fn periscope_stopped(
    m: &Messages,
    scope: Scope,
    reason: StopReason,
    refused: bool,
) -> String {
    use crate::messages::own;
    let name = m.text(match scope {
        Scope::Attack => own::PERISCOPE_NAMES,
        Scope::Observation => own::PERISCOPE_NAMES + 1,
    });
    let first = if refused {
        own::PERISCOPE_REFUSED
    } else {
        own::PERISCOPE_LOWERED
    };
    match reason {
        StopReason::TooFast { limit } => {
            let knots = (limit * opensh_core::units::MS_TO_KNOTS * 10.0).round() / 10.0;
            m.line(first, &[name, &knots.to_string()])
        }
        StopReason::Diving => m.line(first + 1, &[name]),
        StopReason::Damaged => m.line(first + 2, &[name]),
    }
}
