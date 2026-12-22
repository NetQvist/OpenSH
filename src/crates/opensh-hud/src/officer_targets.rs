//! The officers' target orders (`documentation/ui/officer-orders.md`): "Target nearest
//! merchant / warship / ship" and "Target recommended". The weapons officer finds a target
//! for the torpedoes, the watch officer one for the deck gun. Both take only enemies the
//! boat holds or has in plain sight, whatever the view looks at.

use std::f64::consts::{FRAC_PI_2, PI};

use opensh_core::angle::wrap_pi;
use opensh_sim::guns::{GunStation, StationView, in_sector};
use opensh_sim::sensors::ContactView;
use opensh_sim::sensors::acoustic::hostile;
use opensh_sim::snapshot::UnitView;
use opensh_sim::tdc::solve::{self, Launch, Track};
use opensh_sim::{ShipCategory, Snapshot, UnitId};

/// The "nearest" orders look this far (m; *reference*).
pub const NEAREST_RANGE: f64 = 8000.0;

/// Speed of the torpedo the recommendation is reckoned with (m/s, 30 knots; *reference*).
const RECOMMENDED_TORPEDO_SPEED: f64 = 15.45;

/// Largest gyro angle a recommendation may need (the torpedoes' own limit, 135°).
const MAX_GYRO: f64 = 0.75 * PI;

/// Which target an officer is told to take.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetOrder {
    /// The nearest merchant.
    NearestMerchant,
    /// The nearest warship.
    NearestWarship,
    /// The nearest merchant or warship.
    NearestShip,
    /// The officer's own choice.
    Recommended,
}

impl TargetOrder {
    /// The order of a menu entry (lower-case layout name).
    pub fn parse(n: &str) -> Option<Self> {
        if n.contains("target recommended") {
            return Some(Self::Recommended);
        }
        let (_, kind) = n.split_once("target nearest ")?;
        Some(match kind.trim() {
            "merchant" => Self::NearestMerchant,
            "warship" => Self::NearestWarship,
            _ => Self::NearestShip,
        })
    }

    /// The officer's answer when he has found one (all sets).
    pub fn answer(self) -> u32 {
        use opensh_player::text_ids as tx;
        match self {
            Self::NearestShip => tx::MARKING_NEAREST_SHIP,
            Self::NearestWarship => tx::MARKING_NEAREST_SHIP + 1,
            Self::NearestMerchant => tx::MARKING_NEAREST_SHIP + 2,
            Self::Recommended => tx::TARGET_RECOMMENDED,
        }
    }

    /// The answer when there is none: he cannot recommend one, or no target is selected
    /// (the latter for the nearest is *ours*).
    pub fn none_found(self) -> u32 {
        use opensh_player::text_ids as tx;
        match self {
            Self::Recommended => tx::CANNOT_RECOMMEND,
            _ => tx::NO_TARGET_SELECTED,
        }
    }

    fn takes(self, category: ShipCategory) -> bool {
        use ShipCategory::{Merchant, Submarine, Warship};
        match self {
            Self::NearestMerchant => category == Merchant,
            Self::NearestWarship => category == Warship,
            Self::NearestShip => matches!(category, Merchant | Warship),
            Self::Recommended => matches!(category, Merchant | Warship | Submarine),
        }
    }
}

/// The enemies within `range` the order may take, with the boat's own view.
fn enemies(
    snap: &Snapshot,
    order: TargetOrder,
    range: f64,
) -> impl Iterator<Item = (&ContactView, &UnitView, &UnitView)> {
    let own = snap.player.as_ref().and_then(|p| snap.unit(p.id));
    own.into_iter().flat_map(move |own| {
        crate::periscope::lockable(snap).filter_map(move |c| {
            let unit = snap.unit(c.target)?;
            let wanted = unit.alive
                && hostile(own.side, unit.side)
                && order.takes(unit.category)
                && c.range < range;
            wanted.then_some((c, own, unit))
        })
    })
}

fn least<'a>(of: impl Iterator<Item = (&'a ContactView, f64)>) -> Option<UnitId> {
    of.min_by(|a, b| a.1.total_cmp(&b.1)).map(|(c, _)| c.target)
}

/// The weapons officer's target. Recommended: within `recommended` metres (the data's
/// `Recomended Torpedo Range`) the one that needs the smallest gyro angle from the tube
/// chosen on the TDC.
pub fn torpedo_target(snap: &Snapshot, order: TargetOrder, recommended: f64) -> Option<UnitId> {
    if order != TargetOrder::Recommended {
        return least(enemies(snap, order, NEAREST_RANGE).map(|(c, ..)| (c, c.range)));
    }
    let player = snap.player.as_ref()?;
    let tube = *player.tdc?.tdc.firing_tubes(player.tubes.len()).first()?;
    let stern = player.tubes.iter().find(|t| t.index == tube)?.stern;
    least(
        enemies(snap, order, recommended).filter_map(|(c, own, unit)| {
            let launch = Launch {
                origin: solve::plane(own.position),
                heading: own.heading + if stern { PI } else { 0.0 },
                turn_radius: 0.0,
                speed: RECOMMENDED_TORPEDO_SPEED,
                range: f64::INFINITY,
                max_gyro: MAX_GYRO,
            };
            let track = Track {
                position: solve::plane(unit.position),
                velocity: solve::direction(unit.heading) * unit.speed,
            };
            let s = solve::solve(&launch, &track).filter(|s| s.gyro_ok)?;
            Some((c, s.gyro.abs()))
        }),
    )
}

/// The watch officer's target for the deck gun (`stations`: the boat's guns). Recommended:
/// within `recommended` metres (the data's `Recomended Deck Guns Range`), in the gun's
/// traverse, the one lying closest to beam on.
pub fn gun_target(
    snap: &Snapshot,
    order: TargetOrder,
    recommended: f64,
    stations: &[StationView],
) -> Option<UnitId> {
    if order != TargetOrder::Recommended {
        return least(enemies(snap, order, NEAREST_RANGE).map(|(c, ..)| (c, c.range)));
    }
    let mounts = || {
        stations
            .iter()
            .filter(|s| s.station == GunStation::Deck)
            .flat_map(|s| &s.mounts)
    };
    least(
        enemies(snap, order, recommended).filter_map(|(c, own, unit)| {
            let relative = (c.bearing - own.heading).to_degrees().rem_euclid(360.0);
            mounts()
                .any(|m| in_sector(m.traverse.0, m.traverse.1, relative))
                .then(|| {
                    let aob = wrap_pi(c.bearing + PI - unit.heading).abs();
                    (c, (aob - FRAC_PI_2).abs())
                })
        }),
    )
}

#[cfg(test)]
mod tests;
