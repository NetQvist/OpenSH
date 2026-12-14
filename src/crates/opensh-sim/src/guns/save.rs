//! Patrol-save of the gun table (ADR 0021; `crate::save`).
//!
//! Saved, per unit: every mount's rounds left per magazine slot, rounds in the clip and
//! volley, health, cooldown, target, land-site target, laying time, training,
//! range-estimate bias, rounds fired, volleys at the target and the kind loaded; the stations' fire modes, ordered
//! targets and sites, chosen ammunition and manned flags; a dive waiting for the gun crews
//! to get below; the player flag; and the shells in flight.
//!
//! Left out: the gun parameters (`Mount::gun`, `Arc` data from the library), the library,
//! the AI gunnery constants and the storm limit (read from the data by `equip`).
//! `AmmoKind` saves by name, `AmmoDamage` field by field (both `Persist` here, shared with
//! the other subsystems that keep them).

use glam::DVec3;
use opensh_save::persist::{join, load_option_with, load_slice, raw, save_option, save_slice};
use opensh_save::{DocSection, Persist, SaveError, persist_enum, persist_struct, persist_variants};

use super::data::{AmmoDamage, AmmoKind};
use super::{FireMode, GunState, GunStation, Mount, Row, Shell, ShellOutcome};
use crate::command::Command;
use crate::state::UnitId;
use crate::time::Tick;

persist_enum!(FireMode { Hold, FireAtWill });
persist_enum!(GunStation { Deck, Flak });

persist_enum!(AmmoKind {
    ArmourPiercing as "armour_piercing",
    HighExplosive as "high_explosive",
    AntiAircraft as "anti_aircraft",
    Star as "star",
});
persist_struct!(AmmoDamage {
    min_effect,
    max_effect,
    penetration,
    min_radius,
    max_radius,
});
/// The kind a saved `Some` loads into (an `AmmoKind` has no default).
const ANY_KIND: AmmoKind = AmmoKind::ArmourPiercing;

persist_struct!(Mount {
    ammo,
    in_clip,
    volley_left,
    health,
    cooldown,
    target [option UnitId(0)],
    site,
    laid_at,
    train,
    bias,
    fired,
    volleys,
    ranged [if_saved],
    loaded_kind [option ANY_KIND],
});

persist_variants!(ShellOutcome {
    Hull { local } as "hull",
    Aircraft as "aircraft",
    Water as "water",
    Site { site, hit } as "site",
    Air as "air",
});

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
        }
    }
}

persist_struct!(Shell {
    shooter,
    mount,
    target [option UnitId(0)],
    ammo,
    origin,
    end,
    fired,
    impact,
    outcome,
    damage,
    effect,
});

/// Saves the dive orders waiting for the gun crews (only dive orders are ever held: a
/// depth order or a crash dive).
fn save_clearing(s: &mut DocSection, key: &str, clearing: &Option<(Tick, Vec<Command>)>) {
    let Some((until, cmds)) = clearing else {
        s.set(key, "");
        return;
    };
    s.set(key, "1");
    until.save(s, &join(key, "until"));
    s.set(&join(key, "n"), cmds.len());
    for (i, c) in cmds.iter().enumerate() {
        let at = join(key, &i.to_string());
        match *c {
            Command::Depth(d) => {
                s.set(&at, "depth");
                d.save(s, &join(&at, "value"));
            }
            Command::CrashDive => {
                s.set(&at, "crash_dive");
            }
            _ => {
                s.set(&at, "other");
            }
        }
    }
}

fn load_clearing(
    s: &DocSection,
    key: &str,
    clearing: &mut Option<(Tick, Vec<Command>)>,
) -> Result<(), SaveError> {
    if raw(s, key)?.is_empty() {
        *clearing = None;
        return Ok(());
    }
    let mut until = Tick(0);
    until.load(s, &join(key, "until"))?;
    let n: usize = opensh_save::persist::parse_key(s, &join(key, "n"))?;
    let mut cmds = Vec::with_capacity(n);
    for i in 0..n {
        let at = join(key, &i.to_string());
        cmds.push(match raw(s, &at)? {
            "depth" => {
                let mut d = 0.0f64;
                d.load(s, &join(&at, "value"))?;
                Command::Depth(d)
            }
            "crash_dive" => Command::CrashDive,
            other => return Err(s.bad(&at, other)),
        });
    }
    *clearing = Some((until, cmds));
    Ok(())
}

impl Persist for Row {
    fn save(&self, s: &mut DocSection, key: &str) {
        let k = |f: &str| join(key, f);
        save_slice(s, &k("mounts"), &self.mounts);
        for i in 0..2 {
            let i_s = i.to_string();
            self.mode[i].save(s, &join(&k("mode"), &i_s));
            save_option(s, &join(&k("ordered"), &i_s), &self.ordered[i]);
            save_option(s, &join(&k("site"), &i_s), &self.site[i]);
            save_option(s, &join(&k("ammo"), &i_s), &self.ammo[i]);
            self.manned[i].save(s, &join(&k("manned"), &i_s));
        }
        save_clearing(s, &k("clearing"), &self.clearing);
        self.player.save(s, &k("player"));
    }

    fn load(&mut self, s: &DocSection, key: &str) -> Result<(), SaveError> {
        let k = |f: &str| join(key, f);
        load_slice(s, &k("mounts"), &mut self.mounts)?;
        for i in 0..2 {
            let i_s = i.to_string();
            self.mode[i].load(s, &join(&k("mode"), &i_s))?;
            load_option_with(s, &join(&k("ordered"), &i_s), &mut self.ordered[i], || {
                UnitId(0)
            })?;
            self.site[i].load(s, &join(&k("site"), &i_s))?;
            load_option_with(s, &join(&k("ammo"), &i_s), &mut self.ammo[i], || ANY_KIND)?;
            self.manned[i].load(s, &join(&k("manned"), &i_s))?;
        }
        load_clearing(s, &k("clearing"), &mut self.clearing)?;
        self.player.load(s, &k("player"))
    }
}

impl Persist for GunState {
    fn save(&self, s: &mut DocSection, key: &str) {
        save_slice(s, &join(key, "rows"), &self.rows);
        self.shells.save(s, &join(key, "shells"));
    }

    fn load(&mut self, s: &DocSection, key: &str) -> Result<(), SaveError> {
        load_slice(s, &join(key, "rows"), &mut self.rows)?;
        self.shells.load(s, &join(key, "shells"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::save::round_trip;

    #[test]
    fn shells_and_clearing_round_trip() {
        let mut a = GunState {
            rows: vec![Row::default(), Row::default()],
            ..GunState::default()
        };
        a.rows[1].mode = [FireMode::FireAtWill, FireMode::Hold];
        a.rows[1].ordered = [Some(UnitId(3)), None];
        a.rows[1].site = [None, Some(4)];
        a.rows[1].ammo = [None, Some(AmmoKind::Star)];
        a.rows[1].manned = [true, false];
        a.rows[1].clearing = Some((Tick(40), vec![Command::Depth(30.5), Command::CrashDive]));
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
            Shell::default(),
        ];
        let mut b = GunState {
            rows: vec![Row::default(), Row::default()],
            ..GunState::default()
        };
        assert_eq!(round_trip(&a, &mut b).unwrap(), None);
    }
}
