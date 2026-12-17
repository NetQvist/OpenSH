//! The enemy AI's kinds of unit and the main-target preference between them
//! (twoteam/ai_escorts_spec_two_team.md 1.1 (D for the keys, A for the rule), 3.2 (A);
//! `documentation/simulation/ai.md`, "Kinds of unit").
//!
//! Every unit is sorted by `UnitType` in its own `.cfg` (*data*): 0–4 escorts, 5–13 heavy
//! warships (the packs' docks and special ships of 5 and 12 included), 100–104 merchants,
//! 200–203 submarines (the packs' whales, dolphins and `BARR`, 203, included: their side in
//! the placement, neutral, keeps them out of every hunt), 300–306 aircraft, 400–408 shore;
//! any other (14, 15, 16, 105, ...) none. Only escorts hunt, and only submarines.

use crate::state::{ClassParams, SimState, UnitId, UnitKind};

/// A unit's kind to the enemy AI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AiKind {
    /// `UnitType` 0–4: patrol boats, corvettes, sloops, destroyer escorts, destroyers.
    Escort,
    /// 5–13: cruisers, carriers, battleships; the packs' docks and special ships.
    HeavyWarship,
    /// 100–104: merchants, tankers, troopships, small craft.
    Merchant,
    /// 200–203: submarines.
    Submarine,
    /// 300–306: aircraft.
    Aircraft,
    /// 400–408: shore batteries, bases, flak platforms.
    Shore,
    /// Any other type (icebergs, buoys, mines placed as units).
    None,
}

impl AiKind {
    /// The kind of `UnitType` `t` (1.1).
    pub fn of_type(t: i32) -> Self {
        match t {
            0..=4 => Self::Escort,
            5..=13 => Self::HeavyWarship,
            100..=104 => Self::Merchant,
            200..=203 => Self::Submarine,
            300..=306 => Self::Aircraft,
            400..=408 => Self::Shore,
            _ => Self::None,
        }
    }

    /// The kind of unit `id`: its class's `UnitType`; a class without one (test stand-ins)
    /// by the unit's own kind.
    pub fn of(state: &SimState, id: UnitId) -> Self {
        let t = match &state.class_of(id).params {
            ClassParams::Ship(p) => p.unit_type,
            ClassParams::Submarine(p) => p.ship.unit_type,
            ClassParams::Aircraft(p) => p.unit_type,
            _ => -1,
        };
        if t >= 0 {
            return Self::of_type(t);
        }
        match state.units.get(id.index()).map(|u| u.kind) {
            Some(UnitKind::Ship) => Self::Escort,
            Some(UnitKind::Submarine) => Self::Submarine,
            Some(UnitKind::Aircraft) => Self::Aircraft,
            _ => Self::None,
        }
    }

    fn column(self) -> usize {
        match self {
            Self::Submarine => 0,
            Self::Escort => 1,
            Self::Merchant => 2,
            Self::HeavyWarship => 3,
            Self::Aircraft => 4,
            Self::Shore | Self::None => 5,
        }
    }
}

/// How much a unit of kind `own` prefers a contact of kind `other` as its main target,
/// higher wins (twoteam/ai_escorts_spec_two_team.md 3.2 (A), the same in all sets): for an
/// escort a submarine, then an escort, then a merchant or an aircraft alike, then a heavy
/// warship. Shore units and units of no kind choose none (0).
pub fn target_preference(own: AiKind, other: AiKind) -> u8 {
    // Columns: submarine, escort, merchant, heavy warship, aircraft, shore or none.
    const TABLE: [[u8; 6]; 5] = [
        [4, 3, 2, 1, 2, 0], // escort
        [4, 3, 2, 1, 4, 0], // merchant
        [1, 3, 2, 4, 0, 0], // heavy warship
        [4, 1, 4, 3, 1, 0], // aircraft
        [2, 2, 3, 4, 0, 0], // submarine
    ];
    let row = match own {
        AiKind::Escort => 0,
        AiKind::Merchant => 1,
        AiKind::HeavyWarship => 2,
        AiKind::Aircraft => 3,
        AiKind::Submarine => 4,
        AiKind::Shore | AiKind::None => return 0,
    };
    TABLE[row][other.column()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unit_types_sort_into_kinds_and_escorts_prefer_submarines() {
        // 1.1 (A): 5 and 12 heavy warships; 14, 15, 16 and 105 none; 203 a submarine.
        assert_eq!(AiKind::of_type(5), AiKind::HeavyWarship);
        assert_eq!(AiKind::of_type(12), AiKind::HeavyWarship);
        for t in [14, 15, 16, 105] {
            assert_eq!(AiKind::of_type(t), AiKind::None);
        }
        assert_eq!(AiKind::of_type(203), AiKind::Submarine);
        // 3.2 (A): an escort prefers a submarine, then an escort, then a merchant or an
        // aircraft alike, then a heavy warship.
        let e = |k| target_preference(AiKind::Escort, k);
        assert!(e(AiKind::Submarine) > e(AiKind::Escort));
        assert!(e(AiKind::Escort) > e(AiKind::Merchant));
        assert_eq!(e(AiKind::Merchant), e(AiKind::Aircraft));
        assert!(e(AiKind::Merchant) > e(AiKind::HeavyWarship));
        assert_eq!(
            target_preference(AiKind::HeavyWarship, AiKind::HeavyWarship),
            4
        );
        assert_eq!(target_preference(AiKind::Shore, AiKind::Submarine), 0);
    }
}
