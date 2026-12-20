//! Gun tuning constants and small pure aiming helpers (part of [`super`]; numbers and
//! sources: `documentation/simulation/guns.md`).

use super::*;

/// A volley is never more than this many rounds, however many the ready-use load holds; a
/// long flak magazine fires in bursts of it with the crew's pause between (the observer,
/// 2026-12-13: "about 10 shots").
pub const VOLLEY_MAX: u32 = 10;

/// A mount at or below this health is out of action: it fires what is in its ready-use
/// load and falls silent, reloading no more (the observer, 2026-12-13). The threshold, about
/// 60 % damage, is twoteam/behaviour_spec_two_team.md 6.10 (A) (no data key holds it).
pub const MOUNT_DISABLED: f64 = 0.4;

/// Whether a ship's gun mounts are under water, so out of action
/// (twoteam/behaviour_spec_two_team.md 6.10 (A)): she has settled until a mount's height
/// above her waterline ([`MUZZLE_HEIGHT`]; ships carry no mount positions) is below the sea,
/// or she has rolled past her beam ends.
pub fn mounts_awash(body: &crate::state::Body) -> bool {
    body.position.y + MUZZLE_HEIGHT <= 0.0 || body.roll.abs() >= std::f64::consts::FRAC_PI_2
}

/// Chance that a shell striking a ship's hull hits one of its gun mounts (*guess*: the
/// mounts are a small share of the hull's side).
pub const MOUNT_HIT_CHANCE: f64 = 0.15;

/// Charge (damage-model units) that wrecks a ship's gun mount (*guess*: about two 4-inch
/// HE hits, the hull's `REFERENCE_CHARGE` 2000 being one torpedo).
pub const MOUNT_HIT_POINTS: f64 = 500.0;

/// The health of a unit's mount 0..1: a boat's deck gun or flak takes the lowest health of
/// its station's equipment (`damage` items located at the deck gun or the flak), other
/// units the mount's own ([`Mount::health`]).
pub fn mount_health(state: &SimState, id: UnitId, mi: usize) -> f64 {
    let Some(m) = state.guns.mounts(id).get(mi) else {
        return 1.0;
    };
    if state.units[id.index()].kind != UnitKind::Submarine {
        return m.health;
    }
    let c = m.station.compartment();
    state
        .damage
        .equipment(id)
        .iter()
        .filter(|e| e.location == c)
        .map(|e| state.damage.equipment_health(id, e.slot))
        .fold(1.0, f64::min)
}

/// Rough-sea limit for manning the guns when the boat's storm limit or the wind is not
/// known ([`guns_too_rough`]): at or above this WMO sea state (the crew rule's
/// `crew::model::ROUGH_SEA_STATE`; manual: guns only in good weather).
pub const GUN_SEA_LIMIT: f64 = crate::crew::model::ROUGH_SEA_STATE;
/// Laying time on a new target, on top of training the mount (s). *Guess.*
pub const LAY_TIME: f64 = 5.0;
/// First-round range error as a share of the range (σ; the range estimated by eye or
/// rangefinder), halved by each round's fall of shot. *Guess.*
pub const RANGE_ESTIMATE_ERROR: f64 = 0.05;
/// Height above the waterline aimed at (m; gunners aimed at the waterline). *Guess.*
pub const AIM_HEIGHT: f64 = 0.5;
/// The factor on an AI surface gun's laying errors after `volleys` volleys at its current
/// target, with the extra `ai_gunnery_warmup` on (`documentation/simulation/fidelity.md`):
/// `start` at the first, falling linearly to 1 at `settled` volleys (the tunables
/// `guns.ai_ranging_start` and `guns.ai_ranging_volleys`). Without the extra the factor is 1.
pub fn ranging_factor(volleys: u32, start: f64, settled: f64) -> f64 {
    let left = 1.0 - f64::from(volleys) / settled.max(1.0);
    1.0 + (start - 1.0) * left.max(0.0)
}

/// The skill of the default `CrewRating` 3 ([`crate::asw::Skill::from_rating`]): the crew the
/// extra `ai_gunnery_warmup`'s vertical error (the tunable `guns.ai_elevation_error`) is
/// set for (the rating scales it in proportion to [`skill_error_factor`]: green 4 ×, elite
/// none).
pub const DEFAULT_SKILL: f64 = 0.8;

/// An AI gun lays on a random point within this share of the target's length either side of
/// the middle of her box (*reference*), at a random height between the waterline (or the
/// box's bottom, if higher) and its top ([`ai_aim_point`]).
pub const AI_AIM_LENGTH_SHARE: f64 = 0.45;

/// Where an AI gun lays on a target's box for one volley: `centre` (m forward of the unit's
/// reference point) and `length` of the box along her, `bottom` and `top` its heights above
/// the sea (m); `u`, `v` uniform in 0..1. Returns the point's place along her (m forward)
/// and its height above the sea: within [`AI_AIM_LENGTH_SHARE`] × `length` of `centre`,
/// between the waterline (or `bottom`, if higher) and `top`; a box wholly under the water
/// is laid on at its top, her highest point.
pub fn ai_aim_point(centre: f64, length: f64, bottom: f64, top: f64, u: f64, v: f64) -> (f64, f64) {
    let along = centre + (2.0 * u - 1.0) * AI_AIM_LENGTH_SHARE * length;
    let low = bottom.max(0.0);
    let height = if top <= low {
        top
    } else {
        low + v * (top - low)
    };
    (along, height)
}

/// An AI gun's laying error for one volley (rad, training and elevation): each drawn evenly
/// (`train`, `elevate` uniform in 0..1) within ± `max_error_deg` (the data's `Max error
/// angle`) × the crew's spread factor ([`skill_error_factor`]: 1 − skill) × `scale` (1; the
/// extra `ai_gunnery_warmup`'s [`ranging_factor`] while a gun finds the range).
pub fn ai_laying_error(
    max_error_deg: f64,
    skill: f64,
    scale: f64,
    [train, elevate]: [f64; 2],
) -> (f64, f64) {
    let max = max_error_deg.to_radians() * skill_error_factor(skill) * scale;
    ((2.0 * train - 1.0) * max, (2.0 * elevate - 1.0) * max)
}

/// An AI crew's pause before its next volley (s; *reference*): ((1 − skill) + 0.2) × a
/// random part `u` (uniform 0..1) of the data's `Max fire wait` ([`skill_pause_factor`]); the
/// gun's own round time or reload (*data*) comes on top ([`after_round`]).
pub fn ai_pause(max_fire_wait: f64, skill: f64, u: f64) -> f64 {
    u * max_fire_wait * skill_pause_factor(skill)
}

/// Hits down to this depth below the waterline count (m): the low end of the spread
/// strikes at or just below the waterline, a round falling well short splashes (the
/// observer, 2026-12-13). *Guess* (was 1 m, unsupported).
pub const UNDERWATER_HIT: f64 = 0.2;
/// Height of a boat's casing above the waterline (m; *historical*: VIIC deck 1.3 m).
pub const BOAT_DECK: f64 = 1.3;
/// Half length of the tower seen from the side (m). *Guess.*
pub const TOWER_HALF: f64 = 4.0;
/// Half the tower's width seen from ahead (m). *Guess.*
pub const TOWER_BEAM_HALF: f64 = 1.0;

/// Where a gunner lays on a surfaced boat for one volley (the observer, 2026-12-13): a
/// random point on the part of her above the water, the conning tower with its platforms
/// (2 × [`TOWER_HALF`] long, from the casing at [`BOAT_DECK`] to `tower_height`) or the
/// deck casing and the strip of upper hull (her `length`, from the waterline to the
/// casing), each by its area seen from the side. `u`, `v`, `w` uniform in 0..1. Returns
/// the point's place along the hull (m forward of midships) and its height above the
/// waterline (m).
pub fn silhouette_aim(length: f64, tower_height: f64, u: f64, v: f64, w: f64) -> (f64, f64) {
    let rise = (tower_height - BOAT_DECK).max(0.0);
    let hull = length * BOAT_DECK;
    let tower = 2.0 * TOWER_HALF * rise;
    if u * (hull + tower) < tower {
        ((2.0 * v - 1.0) * TOWER_HALF, BOAT_DECK + w * rise)
    } else {
        ((2.0 * v - 1.0) * 0.5 * length, w * BOAT_DECK)
    }
}

/// Half the span across the line of fire that the tower covers (m); `k` is the boat's
/// heading vector dotted with the unit vector across the line of fire (1 broadside, 0
/// bow-on).
pub fn tower_half_span(k: f64) -> f64 {
    TOWER_HALF * k.abs() + TOWER_BEAM_HALF
}
/// Visible share of a ship's highest point that shells can hit (as `sensors`' silhouette).
pub const SHIP_TARGET_HEIGHT: f64 = 0.4;
/// The engagement ranges of the officer orders (m): deck gun short / medium /
/// long. The interface names the orders by these; the
/// ranges set are the data's (`CrewAI.cfg`, [`super::CrewGunnery::engage_range`]).
pub const DECK_ENGAGE_RANGES: [f64; 3] = [1000.0, 3000.0, 8000.0];
/// The same for the flak: short / medium / long (m).
pub const FLAK_ENGAGE_RANGES: [f64; 3] = [500.0, 1000.0, 2000.0];
/// The command-deck aim point as a share of a ship's hull height. *Guess*: it must stay
/// below the share shells can hit ([`SHIP_TARGET_HEIGHT`], 0.4) so the round can still
/// strike the hull.
pub const COMMAND_DECK_AIM: f64 = 0.3;
/// Factor on [`MOUNT_HIT_CHANCE`] for a deck gun ordered to aim for the weapons. *Guess.*
pub const WEAPONS_AIM_MOUNT_FACTOR: f64 = 3.0;

/// Height above the waterline a player's deck-gun round is laid at on a ship of `hull_height`
/// (m) for the station's aim point (*our choice*).
pub fn aim_height(aim: AimPoint, hull_height: f64) -> f64 {
    match aim {
        AimPoint::Hull | AimPoint::Weapons => AIM_HEIGHT,
        AimPoint::Waterline => 0.0,
        AimPoint::CommandDeck => COMMAND_DECK_AIM * hull_height,
    }
}

/// A round's muzzle speed varies by an even draw of up to this either way along the barrel
/// (m/s; *reference*; twoteam/behaviour_spec_two_team.md 6.10 (A), round 5). Applied to the
/// rounds flown as real shells ([`super::flak::launch`]: every round at an aircraft and an AI
/// ship's rounds at ships and boats); the player's rounds at a surface target keep the range
/// table's dispersion.
pub const MUZZLE_SPEED_SPREAD: f64 = 20.0;
/// Muzzle height of a boat's or ship's gun above the sea (m). *Guess.*
pub const MUZZLE_HEIGHT: f64 = 3.0;
/// Hole diameter as a share of the round's `MinRadius` ×2 (the full-effect radius; reading
/// *guess*), for rounds whose gun names no calibre.
pub const HOLE_DIAMETER_SHARE: f64 = 0.5;
/// Hole of a solid (AP) round, in calibres: it punches through about its own bore.
/// *Guess* (history: a 20 mm round holes about 0.0003 m² of plating).
pub const SOLID_HOLE_CALIBRES: f64 = 1.0;
/// Hole of a bursting round (HE, AA, star) in plating, in calibres. *Guess* (a burst
/// tears plating a few calibres wide).
pub const BURST_HOLE_CALIBRES: f64 = 3.0;

/// Diameter (m) of the hole a round makes: from the gun's calibre (*data*: the library
/// name) × [`SOLID_HOLE_CALIBRES`] for AP, × [`BURST_HOLE_CALIBRES`] otherwise; without a
/// calibre [`HOLE_DIAMETER_SHARE`] × 2 `MinRadius`. 8.8 cm AP 0.006 m², HE 0.055 m²;
/// 20 mm AP 0.0003 m²; 5-inch AP 0.013 m².
pub fn hole_diameter(calibre: Option<f64>, ammo: AmmoKind, damage: &AmmoDamage) -> f64 {
    match calibre {
        Some(c) if ammo == AmmoKind::ArmourPiercing => SOLID_HOLE_CALIBRES * c,
        Some(c) => BURST_HOLE_CALIBRES * c,
        None => HOLE_DIAMETER_SHARE * 2.0 * damage.min_radius,
    }
}
/// Dispersion of aircraft guns against surface targets as a multiple of a steady mount's.
/// *Guess* (a few per cent of strafing rounds hit a boat).
pub const AIRCRAFT_GUN_SPREAD: f64 = 10.0;
