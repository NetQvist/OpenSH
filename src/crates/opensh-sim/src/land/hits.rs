//! Land sites under fire (`documentation/simulation/land-defences.md`, "Shooting at
//! sites"): a site's strength from the data's damage zones, the rounds that fall on it, its
//! destruction.
//!
//! - **Strength** ([`site_strength`]): the `ColisionableObject` of the class's `.zon`
//!   (`Hit_Points`, `ArmorLevel`; *data*, the packs' larger sites) where it has one; else its
//!   `ZonesCtrl` boxes' zones in `Zones.cfg` (*data*): their `HitPoints` summed, the highest
//!   `Armor Level`, the `Multiplier` weighted by the hit points; else [`SITE_HIT_POINTS`].
//! - **A hit** ([`shell_on_site`]): the round's effect (its `MinEF`..`MaxEF` draw, the same
//!   effect units as the hit points) × the multiplier × the share that gets through the
//!   armour (`Zones.cfg` `[Global Params]`, the rule of the boat's hull:
//!   [`Penetration::share`] of the round's `AP`). Past the hit points the site is destroyed.
//! - **A near miss** ([`near_miss`]): a round bursting on the ground beside a site, beyond
//!   its footprint and full-damage radius but within the round's `MaxRadius` of the
//!   footprint, does its effect × [`near_miss_share`] (linear from `MinRadius` to
//!   `MaxRadius`, *data* radii, *our* taper) through the same armour rule.

use glam::DVec3;
use opensh_core::angle::horizontal;
use opensh_vfs::Vfs;

use super::LandSite;
use crate::damage::equipment::{HullArmour, Penetration};
use crate::event::{SimEvent, SimEventKind};
use crate::fire::data::{ZoneTable, all_zones_of};
use crate::guns::AmmoDamage;
use crate::state::{SimState, UnitId};

/// Hit points of a site whose `.zon` names no zone the zones table knows (effect units).
/// *Guess*: the commonest `HitPoints` of `Zones.cfg` (100).
pub const SITE_HIT_POINTS: f64 = 100.0;
/// Smallest footprint radius (m) of a site whose cfg gives no `Length`/`Width`. *Guess*.
pub const MIN_FOOTPRINT_M: f64 = 5.0;

/// What a site takes before it is destroyed.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct SiteStrength {
    /// Hit points (effect units: one torpedo = 150).
    pub hit_points: f64,
    /// Armour level (`None`: none).
    pub armour: Option<f64>,
    /// Damage multiplier on hits.
    pub multiplier: f64,
    /// `Armor Level Factor` of `Zones.cfg`.
    pub armour_factor: f64,
    /// `Penetration Threshold` of `Zones.cfg`.
    pub threshold: f64,
}

impl Default for SiteStrength {
    fn default() -> Self {
        let p = Penetration::default();
        Self {
            hit_points: SITE_HIT_POINTS,
            armour: None,
            multiplier: 1.0,
            armour_factor: p.factor,
            threshold: p.threshold,
        }
    }
}

impl SiteStrength {
    /// Damage (effect units) a round of `effect` and penetration `ap` does.
    pub fn damage(&self, effect: f64, ap: f64) -> f64 {
        let rule = Penetration {
            factor: self.armour_factor,
            threshold: self.threshold,
        };
        effect.max(0.0) * self.multiplier * rule.share(self.armour, ap)
    }
}

/// The strength of the land class whose model is `model` (`.dat` path; the `.zon` beside
/// it), with the zones table and armour rule of the data set.
pub fn site_strength(
    vfs: &Vfs,
    zones: &ZoneTable,
    penetration: Penetration,
    model: &str,
) -> SiteStrength {
    let mut s = SiteStrength {
        armour_factor: penetration.factor,
        threshold: penetration.threshold,
        ..SiteStrength::default()
    };
    if let Some(object) = HullArmour::load(vfs, model) {
        s.hit_points = object.hit_points;
        s.armour = Some(object.level).filter(|a| *a > 0.0);
        return s;
    }
    let boxes = all_zones_of(vfs, zones, model);
    let total: f64 = boxes.iter().map(|z| z.hit_points).sum();
    if total > 0.0 {
        s.hit_points = total;
        s.multiplier = boxes
            .iter()
            .map(|z| z.hit_points * z.multiplier)
            .sum::<f64>()
            / total;
        s.armour = boxes
            .iter()
            .filter_map(|z| zones.zones.get(&z.zone?)?.armour)
            .reduce(f64::max);
    }
    s
}

/// The site in action (in play, not destroyed) whose footprint, widened by `margin`
/// metres, holds the horizontal point `p` (the nearest if several).
pub fn site_at(state: &SimState, p: DVec3, margin: f64) -> Option<usize> {
    state
        .land
        .sites
        .iter()
        .enumerate()
        .filter(|(_, s)| s.in_action())
        .map(|(i, s)| (i, horizontal(s.position - p), footprint(s) + margin))
        .filter(|&(_, d, r)| d <= r)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(i, _, _)| i)
}

/// Footprint radius of a site (m).
pub(crate) fn footprint(site: &LandSite) -> f64 {
    site.radius().max(MIN_FOOTPRINT_M)
}

/// A round from `shooter` of `effect` with record `damage` strikes site `si` at `point`:
/// `LandSiteHit`, the damage, and past the hit points `LandSiteDestroyed` (guns and light
/// out). Nothing for a site out of play or already destroyed.
pub fn shell_on_site(
    state: &mut SimState,
    si: usize,
    shooter: UnitId,
    point: DVec3,
    effect: f64,
    damage: &AmmoDamage,
    events: &mut Vec<SimEvent>,
) {
    let tick = state.tick;
    let Some(site) = state.land.sites.get(si).filter(|s| s.in_action()) else {
        return;
    };
    let amount = site.strength.damage(effect, damage.penetration);
    events.push(SimEvent {
        tick,
        kind: SimEventKind::LandSiteHit {
            site: si as u32,
            shooter,
            position: point,
        },
    });
    wear(state, si, amount, events);
}

/// Share of a round's effect a site `gap` metres beyond its footprint takes: all within
/// the record's `MinRadius`, falling linearly to nothing at its `MaxRadius`.
pub fn near_miss_share(damage: &AmmoDamage, gap: f64) -> f64 {
    let (r0, r1) = (damage.min_radius.max(0.0), damage.max_radius);
    if gap <= r0 {
        1.0
    } else if r1 > r0 {
        ((r1 - gap) / (r1 - r0)).clamp(0.0, 1.0)
    } else {
        0.0
    }
}

/// A round of `effect` with record `damage` bursts on the ground at `point` without
/// striking a site: every site in action whose footprint lies within the round's
/// `MaxRadius` takes its share ([`near_miss_share`]) through its armour, and past its hit
/// points is destroyed (`LandSiteDestroyed`). No `LandSiteHit`: the round struck nothing.
pub fn near_miss(
    state: &mut SimState,
    point: DVec3,
    effect: f64,
    damage: &AmmoDamage,
    events: &mut Vec<SimEvent>,
) {
    let near: Vec<(usize, f64)> = state
        .land
        .sites
        .iter()
        .enumerate()
        .filter(|(_, s)| s.in_action())
        .filter_map(|(i, s)| {
            let gap = (horizontal(s.position - point) - footprint(s)).max(0.0);
            let share = near_miss_share(damage, gap);
            (share > 0.0).then(|| (i, s.strength.damage(effect * share, damage.penetration)))
        })
        .collect();
    for (si, amount) in near {
        wear(state, si, amount, events);
    }
}

/// Adds `amount` of damage to site `si`; past its hit points it is destroyed
/// (`LandSiteDestroyed`; guns and light out).
fn wear(state: &mut SimState, si: usize, amount: f64, events: &mut Vec<SimEvent>) {
    let tick = state.tick;
    let Some(site) = state.land.sites.get_mut(si).filter(|s| s.in_action()) else {
        return;
    };
    site.damage += amount;
    if site.damage >= site.strength.hit_points {
        site.destroyed = true;
        site.target = None;
        tracing::debug!(site = %site.name, "land site destroyed");
        events.push(SimEvent {
            tick,
            kind: SimEventKind::LandSiteDestroyed {
                site: si as u32,
                position: site.position,
            },
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hits_wear_a_site_down_and_armour_turns_light_rounds() {
        let mut state = SimState::default();
        state.land.sites.push(LandSite {
            active: true,
            size: [12.0, 14.0],
            strength: SiteStrength {
                hit_points: 50.0,
                armour: Some(5.0),
                ..SiteStrength::default()
            },
            ..LandSite::default()
        });
        let mut events = Vec::new();
        let at = DVec3::new(3.0, 0.0, 4.0);
        assert_eq!(
            site_at(&state, at, 0.0),
            Some(0),
            "inside the 7 m footprint"
        );
        assert_eq!(site_at(&state, DVec3::new(30.0, 0.0, 0.0), 0.0), None);
        // AP 2 against armour 5 x 4 = 20: a share of 0.1, under the 0.2 threshold.
        let light = AmmoDamage {
            penetration: 2.0,
            ..AmmoDamage::SMALL
        };
        shell_on_site(&mut state, 0, UnitId(0), at, 30.0, &light, &mut events);
        assert_eq!(state.land.sites[0].damage, 0.0);
        let heavy = AmmoDamage {
            penetration: 40.0,
            ..AmmoDamage::SMALL
        };
        shell_on_site(&mut state, 0, UnitId(0), at, 30.0, &heavy, &mut events);
        assert!(!state.land.sites[0].destroyed);
        shell_on_site(&mut state, 0, UnitId(0), at, 30.0, &heavy, &mut events);
        assert!(state.land.sites[0].destroyed && !state.land.sites[0].in_action());
        assert!(
            events
                .iter()
                .any(|e| matches!(e.kind, SimEventKind::LandSiteDestroyed { site: 0, .. }))
        );
        assert_eq!(
            site_at(&state, at, 0.0),
            None,
            "a destroyed site is no target"
        );
    }

    #[test]
    fn near_misses_wear_a_site_by_the_rounds_radii() {
        let record = AmmoDamage {
            min_radius: 2.0,
            max_radius: 12.0,
            penetration: 40.0,
            ..AmmoDamage::SMALL
        };
        assert_eq!(near_miss_share(&record, 1.0), 1.0);
        assert!((near_miss_share(&record, 7.0) - 0.5).abs() < 1e-12);
        assert_eq!(near_miss_share(&record, 12.0), 0.0);
        let mut state = SimState::default();
        state.land.sites.push(LandSite {
            active: true,
            size: [12.0, 14.0],
            strength: SiteStrength {
                hit_points: 50.0,
                ..SiteStrength::default()
            },
            ..LandSite::default()
        });
        let mut events = Vec::new();
        // 14 m from the centre: 7 m beyond the 7 m footprint, half the effect.
        near_miss(
            &mut state,
            DVec3::new(14.0, 0.0, 0.0),
            40.0,
            &record,
            &mut events,
        );
        assert!((state.land.sites[0].damage - 20.0).abs() < 1e-9);
        assert!(
            !events
                .iter()
                .any(|e| matches!(e.kind, SimEventKind::LandSiteHit { .. })),
            "a near miss strikes nothing"
        );
        // Out of reach: nothing.
        near_miss(
            &mut state,
            DVec3::new(40.0, 0.0, 0.0),
            40.0,
            &record,
            &mut events,
        );
        assert!((state.land.sites[0].damage - 20.0).abs() < 1e-9);
        // Close bursts wear it down to destruction.
        for _ in 0..2 {
            near_miss(
                &mut state,
                DVec3::new(8.0, 0.0, 0.0),
                40.0,
                &record,
                &mut events,
            );
        }
        assert!(state.land.sites[0].destroyed);
        assert!(
            events
                .iter()
                .any(|e| matches!(e.kind, SimEventKind::LandSiteDestroyed { site: 0, .. }))
        );
    }
}
