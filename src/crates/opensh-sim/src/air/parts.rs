//! Aircraft damaged part by part (twoteam/behaviour_spec_two_team.md 11.4 (A)): the
//! aircraft's `.zon` damage boxes (`notes/formats/zon.md`, placed through the model's node
//! chain as the ships' zones, `fire::data::placed_boxes`) with their `Zones.cfg` zones
//! (`HitPoints`, `Multiplier`, `Armor Level`; the `[Global Params]` armour rule), shell
//! bursts falling off within the round's `AmmoDamageInfo` radii, and the crash rules.
//! Numbers and sources: `documentation/simulation/aircraft.md`, "Damage".

use glam::DVec3;
use opensh_vfs::Vfs;

use crate::damage::equipment::Penetration;
use crate::fire::data::{ZoneTable, placed_boxes};
use crate::guns::data::AmmoDamage;

/// A wing more than this share destroyed, or the tail as a whole, brings the aircraft
/// down (twoteam/behaviour_spec_two_team.md 11.4 (A): "more than half destroyed").
pub const WING_CRASH_SHARE: f64 = 0.5;
/// The engines and propellers together this share destroyed bring it down (11.4 (A):
/// "half gone").
pub const POWER_CRASH_SHARE: f64 = 0.5;
/// An aircraft flying lower than this (m) and still descending strikes the sea (11.4
/// (A): "below about 2 m").
pub const CRASH_HEIGHT: f64 = 2.0;
/// The angle a downed aircraft glides at with its engines off (rad). *Guess* (a glide of
/// about 1 in 7 for the era's aircraft; 11.4 (A) gives the glide, not its angle).
pub const GLIDE_ANGLE: f64 = 0.14;

/// What a damage box of an aircraft is, by its `Zones.cfg` zone name (*data*: the
/// aircraft zones `<F|LB|MB|HB>_WingsFront`, `_WingsBack`, `_PlaneEngine`,
/// `_PlanePropeller`, `_PlaneFuelBunker`, `PlaneRudder`; the rest: smoke, fire and debris
/// markers and the packs' odd boxes).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PartKind {
    /// A wing (`WingsFront`).
    Wing,
    /// The tail: tailplane (`WingsBack`) and rudder (`Rudder`).
    Tail,
    /// An engine (`Engine`).
    Engine,
    /// A propeller (`Propeller`).
    Propeller,
    /// A fuel tank (`FuelBunker`).
    FuelTank,
    /// Any other zone (smoke, fire, debris markers ...).
    Other,
}

impl PartKind {
    /// The kind a zone name stands for (case-insensitive).
    pub fn of_zone(name: &str) -> Self {
        let n = name.to_ascii_lowercase();
        if n.contains("wingsfront") {
            PartKind::Wing
        } else if n.contains("wingsback") || n.contains("rudder") {
            PartKind::Tail
        } else if n.contains("propeller") {
            PartKind::Propeller
        } else if n.contains("engine") {
            PartKind::Engine
        } else if n.contains("fuelbunker") {
            PartKind::FuelTank
        } else {
            PartKind::Other
        }
    }
}

/// One damage box of an aircraft (model space: +X starboard, +Y up, −Z forward).
#[derive(Debug, Clone, PartialEq)]
pub struct AirPart {
    /// What it is.
    pub kind: PartKind,
    /// Its zone (`Zones.cfg` `[Zones List]` id).
    pub zone: u32,
    /// Box centre (m).
    pub centre: DVec3,
    /// Box half extents (m).
    pub half: DVec3,
    /// The zone's `HitPoints` (effect units of the rounds' `AmmoDamageInfo`).
    pub hit_points: f64,
    /// The zone's `Multiplier` on the damage it takes.
    pub multiplier: f64,
    /// The zone's `Armor Level` (`None`: none).
    pub armour: Option<f64>,
}

/// The parts of the aircraft model `model` (`.dat` path; the `.zon` beside it): every box
/// whose zone `zones` lists, in the data's order; empty without boxes.
pub fn load_parts(vfs: &Vfs, model: &str, zones: &ZoneTable) -> Vec<AirPart> {
    placed_boxes(vfs, model)
        .into_iter()
        .filter(|b| b.lo.is_finite() && b.hi.is_finite())
        .filter_map(|b| {
            let id = u32::try_from(b.zone).ok()?;
            let z = zones.zones.get(&id)?;
            Some(AirPart {
                kind: PartKind::of_zone(&z.name),
                zone: id,
                centre: (b.lo + b.hi) / 2.0,
                half: ((b.hi - b.lo) / 2.0).abs(),
                hit_points: z.hit_points.max(1e-3),
                multiplier: z.multiplier,
                armour: z.armour,
            })
        })
        .collect()
}

/// The zones table and its armour rule of a data set (`data/Zones.cfg`), read once.
pub fn zones_of(vfs: &Vfs) -> std::sync::Arc<(ZoneTable, Penetration)> {
    static SHARED: opensh_assets::shared::Shared<(ZoneTable, Penetration)> =
        opensh_assets::shared::Shared::new();
    SHARED.get_or_build(vfs, || {
        let bytes = vfs.read(crate::fire::data::ZONES_CFG).unwrap_or_default();
        let ini = opensh_formats::ini::Ini::parse(&bytes, opensh_formats::ini::Comments::Inline);
        (ZoneTable::parse(&bytes), Penetration::from_ini(&ini))
    })
}

/// The share (0..1) of a burst's effect that reaches a point `d` m from it: all within
/// the round's `MinRadius`, falling linearly to nothing at its `MaxRadius` (our reading of
/// the radii; 11.4 (A): "damage falls off within the burst radius").
pub fn falloff(d: f64, damage: &AmmoDamage) -> f64 {
    let (lo, hi) = (damage.min_radius.max(0.0), damage.max_radius.max(0.0));
    if d <= lo {
        1.0
    } else if d >= hi {
        0.0
    } else {
        (hi - d) / (hi - lo).max(1e-9)
    }
}

/// Distance (m) from `p` (model space) to the part's box (0 inside).
pub fn distance_to(part: &AirPart, p: DVec3) -> f64 {
    ((p - part.centre).abs() - part.half)
        .max(DVec3::ZERO)
        .length()
}

/// The damage each part takes from a burst of `effect` at `p` (model space): the part
/// struck by a contact (`contact`: the nearest box) all of it, the others by their
/// distance ([`falloff`]); × the zone's `Multiplier`, × the share through its armour
/// (`Penetration::share` of the effect reaching it, the equipment rule of `damage`).
pub fn burst_damage(
    parts: &[AirPart],
    rule: &Penetration,
    p: DVec3,
    effect: f64,
    damage: &AmmoDamage,
    contact: bool,
) -> Vec<f64> {
    let nearest = contact
        .then(|| {
            parts
                .iter()
                .enumerate()
                .min_by(|a, b| distance_to(a.1, p).total_cmp(&distance_to(b.1, p)))
                .map(|(k, _)| k)
        })
        .flatten();
    parts
        .iter()
        .enumerate()
        .map(|(k, part)| {
            let d = if Some(k) == nearest {
                0.0
            } else {
                distance_to(part, p)
            };
            let reaching = effect * falloff(d, damage);
            if reaching <= 0.0 {
                return 0.0;
            }
            reaching * part.multiplier * rule.share(part.armour, reaching)
        })
        .collect()
}

/// How near the parts' damage (`taken`, per part) is to bringing the aircraft down, 0..1
/// (1: down): the worst of a wing's share over [`WING_CRASH_SHARE`], the tail's over it,
/// and the engines' and propellers' together over [`POWER_CRASH_SHARE`]. `None` when the
/// aircraft has no part of those kinds.
pub fn crash_progress(parts: &[AirPart], taken: &[f64]) -> Option<f64> {
    let share = |k: usize| (taken.get(k).copied().unwrap_or(0.0) / parts[k].hit_points).min(1.0);
    let group = |kinds: &[PartKind]| {
        let (mut done, mut all) = (0.0, 0.0);
        for (k, p) in parts.iter().enumerate() {
            if kinds.contains(&p.kind) {
                done += share(k) * p.hit_points;
                all += p.hit_points;
            }
        }
        (all > 0.0).then(|| done / all)
    };
    let wing = parts
        .iter()
        .enumerate()
        .filter(|(_, p)| p.kind == PartKind::Wing)
        .map(|(k, _)| share(k))
        .reduce(f64::max);
    let tail = group(&[PartKind::Tail]);
    let power = group(&[PartKind::Engine, PartKind::Propeller]);
    let worst = [
        wing.map(|w| w / WING_CRASH_SHARE),
        tail.map(|t| t / WING_CRASH_SHARE),
        power.map(|p| p / POWER_CRASH_SHARE),
    ]
    .into_iter()
    .flatten()
    .reduce(f64::max)?;
    Some(worst.clamp(0.0, 1.0))
}

/// Whether the parts' damage brings the aircraft down: a wing or the tail more than
/// [`WING_CRASH_SHARE`] destroyed, or the engines and propellers together
/// [`POWER_CRASH_SHARE`].
pub fn crashes(parts: &[AirPart], taken: &[f64]) -> bool {
    let share = |k: usize| (taken.get(k).copied().unwrap_or(0.0) / parts[k].hit_points).min(1.0);
    let over = |kinds: &[PartKind], limit: f64, strict: bool| {
        let (mut done, mut all) = (0.0, 0.0);
        for (k, p) in parts.iter().enumerate() {
            if kinds.contains(&p.kind) {
                done += share(k) * p.hit_points;
                all += p.hit_points;
            }
        }
        all > 0.0
            && if strict {
                done / all > limit
            } else {
                done / all >= limit
            }
    };
    parts
        .iter()
        .enumerate()
        .any(|(k, p)| p.kind == PartKind::Wing && share(k) > WING_CRASH_SHARE)
        || over(&[PartKind::Tail], WING_CRASH_SHARE, true)
        || over(
            &[PartKind::Engine, PartKind::Propeller],
            POWER_CRASH_SHARE,
            false,
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn part(kind: PartKind, x: f64, hit_points: f64, armour: Option<f64>) -> AirPart {
        AirPart {
            kind,
            zone: 0,
            centre: DVec3::new(x, 0.0, 0.0),
            half: DVec3::splat(0.5),
            hit_points,
            multiplier: 1.0,
            armour,
        }
    }

    #[test]
    fn bursts_fall_off_and_wings_engines_or_the_tail_bring_it_down() {
        let parts = vec![
            part(PartKind::Wing, -4.0, 6.0, None),
            part(PartKind::Wing, 4.0, 6.0, None),
            part(PartKind::Engine, 0.0, 5.0, Some(11.0)),
            part(PartKind::Tail, 0.0, 30.0, None),
        ];
        let rule = Penetration::default();
        let shell = AmmoDamage {
            min_effect: 2.0,
            max_effect: 4.0,
            penetration: 5.0,
            min_radius: 1.0,
            max_radius: 3.0,
        };
        // A burst 2 m off the port wing's box: half the effect there, none elsewhere.
        let d = burst_damage(
            &parts,
            &rule,
            DVec3::new(-6.5, 0.0, 0.0),
            4.0,
            &shell,
            false,
        );
        assert!((d[0] - 2.0).abs() < 1e-9 && d[1] == 0.0, "{d:?}");
        // A contact strikes the nearest box with all of it; the engine's armour
        // (11 × 4) turns a light round away.
        let d = burst_damage(&parts, &rule, DVec3::new(0.2, 0.0, 0.0), 4.0, &shell, true);
        assert_eq!(d[2], 0.0, "{d:?}");
        let mut taken = vec![0.0; 4];
        assert!(!crashes(&parts, &taken));
        assert_eq!(crash_progress(&parts, &taken), Some(0.0));
        // Half a wing gone is not yet a crash; more is.
        taken[0] = 3.0;
        assert!(!crashes(&parts, &taken));
        taken[0] = 3.5;
        assert!(crashes(&parts, &taken));
        assert_eq!(crash_progress(&parts, &taken), Some(1.0));
        // Half the power gone brings it down too.
        let mut taken = vec![0.0; 4];
        taken[2] = 2.5;
        assert!(crashes(&parts, &taken));
        // A model of smoke markers only has no crash parts.
        assert_eq!(
            crash_progress(&[part(PartKind::Other, 0.0, 1.0, None)], &[0.5]),
            None
        );
        assert!((falloff(2.0, &shell) - 0.5).abs() < 1e-12);
        assert_eq!(PartKind::of_zone("HB_PlanePropeller"), PartKind::Propeller);
        assert_eq!(PartKind::of_zone("MB_PlaneEngine"), PartKind::Engine);
        assert_eq!(PartKind::of_zone("PlaneRudder"), PartKind::Tail);
        assert_eq!(PartKind::of_zone("LB_WingsBack"), PartKind::Tail);
        assert_eq!(PartKind::of_zone("PlaneSmoke"), PartKind::Other);
    }
}
