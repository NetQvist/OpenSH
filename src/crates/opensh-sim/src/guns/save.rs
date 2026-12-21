//! Patrol-save of the gun table (`crate::save`).
//!
//! Saved, per unit: every mount's rounds left per magazine slot, rounds in the clip and
//! volley, health, cooldown, target, land-site target, laying time, training,
//! elevation, range-estimate bias, rounds fired, volleys at the target, the kind
//! loaded and the last round's and reload's ticks; the stations' fire modes, ordered
//! targets and sites, chosen ammunition and manned flags; the player flag; and the shells
//! in flight (a round flown as a real shell, at aircraft or an AI ship's round at a ship
//! or boat, with its flight: position, velocity, drag, fuse and range).
//!
//! Left out: the gun parameters (`Mount::gun`, `Arc` data from the library), the library,
//! the AI gunnery constants and the storm limit (read from the data by `equip`).
//! `AmmoKind` saves by its snake-case name.

use glam::DVec3;
use serde::{Deserialize, Serialize};

use super::data::{AmmoDamage, AmmoKind};
use super::{FireMode, Mount, Row, Shell, ShellOutcome};
use crate::state::UnitId;
use crate::time::Tick;

/// A mount as saved (the gun parameters and the station come from the fit).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SavedMount {
    ammo: Vec<u32>,
    in_clip: u32,
    volley_left: u32,
    health: f64,
    cooldown: f64,
    target: Option<UnitId>,
    site: Option<u32>,
    laid_at: Tick,
    train: f64,
    elevation: f64,
    bias: f64,
    fired: u32,
    volleys: u32,
    ranged: u32,
    loaded_kind: Option<AmmoKind>,
    clock: super::MotionClock,
}

impl Mount {
    fn saved(&self) -> SavedMount {
        SavedMount {
            ammo: self.ammo.clone(),
            in_clip: self.in_clip,
            volley_left: self.volley_left,
            health: self.health,
            cooldown: self.cooldown,
            target: self.target,
            site: self.site,
            laid_at: self.laid_at,
            train: self.train,
            elevation: self.elevation,
            bias: self.bias,
            fired: self.fired,
            volleys: self.volleys,
            ranged: self.ranged,
            loaded_kind: self.loaded_kind,
            clock: self.clock,
        }
    }

    fn load_saved(&mut self, s: SavedMount) {
        self.ammo = s.ammo;
        self.in_clip = s.in_clip;
        self.volley_left = s.volley_left;
        self.health = s.health;
        self.cooldown = s.cooldown;
        self.target = s.target;
        self.site = s.site;
        self.laid_at = s.laid_at;
        self.train = s.train;
        self.elevation = s.elevation;
        self.bias = s.bias;
        self.fired = s.fired;
        self.volleys = s.volleys;
        self.ranged = s.ranged;
        self.loaded_kind = s.loaded_kind;
        self.clock = s.clock;
    }
}

/// A unit's guns as saved: per station (deck, flak) the fire mode, ordered target and
/// site, chosen ammunition and manned flag.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SavedRow {
    mounts: Vec<SavedMount>,
    mode: [FireMode; 2],
    ordered: [Option<UnitId>; 2],
    site: [Option<u32>; 2],
    ammo: [Option<AmmoKind>; 2],
    manned: [bool; 2],
    player: bool,
}

impl opensh_save::Mirror for Row {
    type Saved = SavedRow;

    fn to_saved(&self) -> SavedRow {
        SavedRow {
            mounts: self.mounts.iter().map(Mount::saved).collect(),
            mode: self.mode,
            ordered: self.ordered,
            site: self.site,
            ammo: self.ammo,
            manned: self.manned,
            player: self.player,
        }
    }

    fn load_saved(&mut self, s: SavedRow) -> Result<(), String> {
        // A released unit's row has no mounts (`SimState::release_unit`); otherwise the
        // saved mounts load into the rebuilt fit's.
        if s.mounts.is_empty() {
            self.mounts.clear();
        } else if s.mounts.len() != self.mounts.len() {
            return Err(format!(
                "mounts: the save has {}, the scenario {}",
                s.mounts.len(),
                self.mounts.len()
            ));
        }
        for (m, saved) in self.mounts.iter_mut().zip(s.mounts) {
            m.load_saved(saved);
        }
        self.mode = s.mode;
        self.ordered = s.ordered;
        self.site = s.site;
        self.ammo = s.ammo;
        self.manned = s.manned;
        self.player = s.player;
        Ok(())
    }

    fn blank() -> Row {
        Row::default()
    }
}

opensh_save::mirror_serde!(Row);

impl Default for Shell {
    fn default() -> Self {
        Self {
            shooter: UnitId(0),
            mount: 0,
            target: None,
            ammo: AmmoKind::ArmourPiercing,
            origin: DVec3::ZERO,
            end: DVec3::ZERO,
            fired: Tick(0),
            impact: Tick(0),
            outcome: ShellOutcome::Water,
            damage: AmmoDamage::SMALL,
            effect: 0.0,
            flight: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::GunState;
    use super::super::*;
    #[allow(unused_imports)]
    use super::*;
    use crate::save::round_trip;

    #[test]
    fn shells_and_rows_round_trip() {
        let mut a = GunState {
            rows: vec![Row::default(), Row::default()],
            ..GunState::default()
        };
        a.rows[1].mode = [FireMode::FireAtWill, FireMode::Hold];
        a.rows[1].ordered = [Some(UnitId(3)), None];
        a.rows[1].site = [None, Some(4)];
        a.rows[1].ammo = [None, Some(AmmoKind::Star)];
        a.rows[1].manned = [true, false];
        a.rows[1].player = true;
        a.shells = vec![
            Shell {
                shooter: UnitId(1),
                target: Some(UnitId(2)),
                ammo: AmmoKind::HighExplosive,
                outcome: ShellOutcome::Hull {
                    local: DVec3::new(1.5, 2.5, -3.5),
                },
                effect: 1.25,
                ..Shell::default()
            },
            Shell {
                outcome: ShellOutcome::Site { site: 4, hit: true },
                ..Shell::default()
            },
            Shell {
                outcome: ShellOutcome::Flak,
                flight: Some(Flight {
                    at: DVec3::new(1.0, 250.5, -3.0),
                    velocity: DVec3::new(10.0, 400.25, -600.0),
                    drag: 1.5e-4,
                    fuse: 3.75,
                    reach: 3000.0,
                }),
                ..Shell::default()
            },
            Shell::default(),
        ];
        let mut b = GunState {
            rows: vec![Row::default(), Row::default()],
            ..GunState::default()
        };
        assert_eq!(round_trip(&a, &mut b).unwrap(), None);
    }
}
