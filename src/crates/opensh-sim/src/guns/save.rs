//! Patrol-save of the gun table (ADR 0021; `crate::save`).
//!
//! Saved, per unit: every mount's rounds left per magazine slot, rounds in the clip and
//! volley, health, cooldown, target, land-site target, laying time, training,
//! range-estimate bias, rounds fired and the kind loaded; the stations' fire modes, ordered
//! targets and sites, chosen ammunition and manned flags; a dive waiting for the gun crews
//! to get below; the player flag; and the shells in flight.
//!
//! Left out: the gun parameters (`Mount::gun`, `Arc` data from the library), the library,
//! the AI gunnery constants and the storm limit (read from the data by `equip`).
//! `AmmoKind` and `AmmoDamage` are written by local helpers (no `Persist` impl for them
//! here, so other subsystems may write their own).

use glam::DVec3;
use opensh_save::persist::{join, load_option_with, load_slice, raw, save_option, save_slice};
use opensh_save::{DocSection, Persist, SaveError, persist_enum};

use super::data::{AmmoDamage, AmmoKind};
use super::{FireMode, GunState, GunStation, Mount, Row, Shell, ShellOutcome};
use crate::command::Command;
use crate::state::UnitId;
use crate::time::Tick;

persist_enum!(FireMode { Hold, FireAtWill });
persist_enum!(GunStation { Deck, Flak });

const KINDS: [(AmmoKind, &str); 4] = [
    (AmmoKind::ArmourPiercing, "armour_piercing"),
    (AmmoKind::HighExplosive, "high_explosive"),
    (AmmoKind::AntiAircraft, "anti_aircraft"),
    (AmmoKind::Star, "star"),
];

fn save_kind(s: &mut DocSection, key: &str, kind: AmmoKind) {
    let name = KINDS
        .iter()
        .find(|(k, _)| *k == kind)
        .map_or("", |(_, n)| n);
    s.set(key, name);
}

fn load_kind(s: &DocSection, key: &str) -> Result<AmmoKind, SaveError> {
    let v = raw(s, key)?;
    KINDS
        .iter()
        .find(|(_, n)| *n == v)
        .map(|(k, _)| *k)
        .ok_or_else(|| s.bad(key, v))
}

fn save_kind_opt(s: &mut DocSection, key: &str, kind: Option<AmmoKind>) {
    match kind {
        Some(k) => save_kind(s, key, k),
        None => {
            s.set(key, "");
        }
    }
}

fn load_kind_opt(s: &DocSection, key: &str) -> Result<Option<AmmoKind>, SaveError> {
    if raw(s, key)?.is_empty() {
        return Ok(None);
    }
    load_kind(s, key).map(Some)
}

fn save_damage(s: &mut DocSection, key: &str, d: &AmmoDamage) {
    d.min_effect.save(s, &join(key, "min_effect"));
    d.max_effect.save(s, &join(key, "max_effect"));
    d.penetration.save(s, &join(key, "penetration"));
    d.min_radius.save(s, &join(key, "min_radius"));
    d.max_radius.save(s, &join(key, "max_radius"));
}

fn load_damage(s: &DocSection, key: &str, d: &mut AmmoDamage) -> Result<(), SaveError> {
    d.min_effect.load(s, &join(key, "min_effect"))?;
    d.max_effect.load(s, &join(key, "max_effect"))?;
    d.penetration.load(s, &join(key, "penetration"))?;
    d.min_radius.load(s, &join(key, "min_radius"))?;
    d.max_radius.load(s, &join(key, "max_radius"))
}

impl Persist for Mount {
    fn save(&self, s: &mut DocSection, key: &str) {
        let k = |f: &str| join(key, f);
        self.ammo.save(s, &k("ammo"));
        self.in_clip.save(s, &k("in_clip"));
        self.volley_left.save(s, &k("volley_left"));
        self.health.save(s, &k("health"));
        self.cooldown.save(s, &k("cooldown"));
        save_option(s, &k("target"), &self.target);
        save_option(s, &k("site"), &self.site);
        self.laid_at.save(s, &k("laid_at"));
        self.train.save(s, &k("train"));
        self.bias.save(s, &k("bias"));
        self.fired.save(s, &k("fired"));
        self.volleys.save(s, &k("volleys"));
        save_kind_opt(s, &k("loaded_kind"), self.loaded_kind);
    }

    fn load(&mut self, s: &DocSection, key: &str) -> Result<(), SaveError> {
        let k = |f: &str| join(key, f);
        self.ammo.load(s, &k("ammo"))?;
        self.in_clip.load(s, &k("in_clip"))?;
        self.volley_left.load(s, &k("volley_left"))?;
        self.health.load(s, &k("health"))?;
        self.cooldown.load(s, &k("cooldown"))?;
        load_option_with(s, &k("target"), &mut self.target, || UnitId(0))?;
        self.site.load(s, &k("site"))?;
        self.laid_at.load(s, &k("laid_at"))?;
        self.train.load(s, &k("train"))?;
        self.bias.load(s, &k("bias"))?;
        self.fired.load(s, &k("fired"))?;
        self.volleys.load(s, &k("volleys"))?;
        self.loaded_kind = load_kind_opt(s, &k("loaded_kind"))?;
        Ok(())
    }
}

impl Persist for ShellOutcome {
    fn save(&self, s: &mut DocSection, key: &str) {
        match self {
            ShellOutcome::Hull { local } => {
                s.set(key, "hull");
                local.save(s, &join(key, "local"));
            }
            ShellOutcome::Aircraft => {
                s.set(key, "aircraft");
            }
            ShellOutcome::Water => {
                s.set(key, "water");
            }
            ShellOutcome::Site { site, hit } => {
                s.set(key, "site");
                site.save(s, &join(key, "site"));
                hit.save(s, &join(key, "hit"));
            }
            ShellOutcome::Air => {
                s.set(key, "air");
            }
        }
    }

    fn load(&mut self, s: &DocSection, key: &str) -> Result<(), SaveError> {
        *self = match raw(s, key)? {
            "hull" => {
                let mut local = DVec3::ZERO;
                local.load(s, &join(key, "local"))?;
                ShellOutcome::Hull { local }
            }
            "aircraft" => ShellOutcome::Aircraft,
            "water" => ShellOutcome::Water,
            "site" => {
                let (mut site, mut hit) = (0u32, false);
                site.load(s, &join(key, "site"))?;
                hit.load(s, &join(key, "hit"))?;
                ShellOutcome::Site { site, hit }
            }
            "air" => ShellOutcome::Air,
            other => return Err(s.bad(key, other)),
        };
        Ok(())
    }
}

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

impl Persist for Shell {
    fn save(&self, s: &mut DocSection, key: &str) {
        let k = |f: &str| join(key, f);
        self.shooter.save(s, &k("shooter"));
        self.mount.save(s, &k("mount"));
        save_option(s, &k("target"), &self.target);
        save_kind(s, &k("ammo"), self.ammo);
        self.origin.save(s, &k("origin"));
        self.end.save(s, &k("end"));
        self.fired.save(s, &k("fired"));
        self.impact.save(s, &k("impact"));
        self.outcome.save(s, &k("outcome"));
        save_damage(s, &k("damage"), &self.damage);
        self.effect.save(s, &k("effect"));
    }

    fn load(&mut self, s: &DocSection, key: &str) -> Result<(), SaveError> {
        let k = |f: &str| join(key, f);
        self.shooter.load(s, &k("shooter"))?;
        self.mount.load(s, &k("mount"))?;
        load_option_with(s, &k("target"), &mut self.target, || UnitId(0))?;
        self.ammo = load_kind(s, &k("ammo"))?;
        self.origin.load(s, &k("origin"))?;
        self.end.load(s, &k("end"))?;
        self.fired.load(s, &k("fired"))?;
        self.impact.load(s, &k("impact"))?;
        self.outcome.load(s, &k("outcome"))?;
        load_damage(s, &k("damage"), &mut self.damage)?;
        self.effect.load(s, &k("effect"))
    }
}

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
            save_kind_opt(s, &join(&k("ammo"), &i_s), self.ammo[i]);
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
            self.ammo[i] = load_kind_opt(s, &join(&k("ammo"), &i_s))?;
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
