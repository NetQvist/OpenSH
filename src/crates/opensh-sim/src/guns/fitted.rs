//! The player's guns from the boat fit (`documentation/campaign/careers.md`, "Boat fit"): a
//! career's tower and gun choices replace the guns the class's `.eqp` gives. Each mount
//! position of the fit (`M01`, `A01`, `A02`, `S01`..`S03`) holds an `[AMMO_TYPE<i>]` index;
//! the position's `Basic.cfg` section (`[M01]`, `[A01]`, ...) names the mount of that index
//! (`Idx<k>` → `Dummy<k>`), which is the gun library's node of the same name (the `.eqp`
//! links use the same names, `notes/content/rules/boats.md`). The rounds come from the
//! index's `[AMMO_TYPE<i>]` ([`super::stock`]).

use std::sync::Arc;

use opensh_formats::ini::Ini;

use super::stock::{self, GunStock};
use super::{GunParams, GunStation};
use crate::fit::{BoatFit, GunPos};
use crate::state::{SimState, UnitId};

/// The mount name (`Dummy<k>`) of gun `gun` (an `[AMMO_TYPE]` index) on position `pos`:
/// from the position's own section, else from the first section of its kind (`[A01]` for
/// `A02`, `[S01]` for `S02`/`S03`).
pub fn mount_name(basic: &Ini, pos: GunPos, gun: u32) -> Option<String> {
    let family = match pos {
        GunPos::M01 => GunPos::M01,
        GunPos::A01 | GunPos::A02 => GunPos::A01,
        _ => GunPos::S01,
    };
    [pos, family].into_iter().find_map(|p| {
        let s = basic.section(p.key())?;
        let n = s.get_i64("NbGuns").unwrap_or(16).clamp(0, 64);
        (0..n).find_map(|k| {
            (s.get_i64(&format!("Idx{k}")) == Some(i64::from(gun)))
                .then(|| s.get(&format!("Dummy{k}")).map(|d| d.trim().to_string()))
                .flatten()
        })
    })
}

/// Gives the player's boat `id` the guns of `fit` (deck gun first, then the flak in
/// position order) from the gun library already loaded by [`super::equip`], stocked from
/// their `[AMMO_TYPE]`s. A fit without guns, or whose guns the library does not have,
/// leaves the class's guns. Returns the number of mounts fitted.
pub fn fit_player(state: &mut SimState, id: UnitId, basic: &Ini, fit: &BoatFit) -> usize {
    let Some(lib) = state.guns.library.clone() else {
        return 0;
    };
    let mut guns: Vec<(Arc<GunParams>, u32)> = Vec::new();
    for pos in GunPos::ALL {
        let Some(&gun) = fit.guns.get(&pos) else {
            continue;
        };
        let Some(name) = mount_name(basic, pos, gun) else {
            tracing::warn!(?pos, gun, "fit: no mount for the gun");
            continue;
        };
        match lib.guns.get(&name.to_ascii_lowercase()) {
            Some(g) => guns.push((g.clone(), gun)),
            None => tracing::warn!(%name, "fit: gun not in the library"),
        }
    }
    if guns.is_empty() {
        return 0;
    }
    let types = |station: GunStation| {
        guns.iter()
            .filter(|(g, _)| GunStation::of(g.role) == station)
            .filter_map(|(_, i)| stock::ammo_type(basic, i64::from(*i)))
            .collect::<Vec<_>>()
    };
    let gun_stock = GunStock {
        deck: types(GunStation::Deck).into_iter().next(),
        flak: types(GunStation::Flak),
    };
    // The deck mounts first (the stock fills the first deck mount from `deck`).
    let mut ordered: Vec<Arc<GunParams>> = guns.iter().map(|(g, _)| g.clone()).collect();
    ordered.sort_by_key(|g| GunStation::of(g.role) != GunStation::Deck);
    let n = ordered.len();
    state.guns.set_mounts(id, ordered);
    if let Some(r) = state.guns.rows.get_mut(id.index()) {
        stock::apply(&mut r.mounts, &gun_stock);
    }
    n
}

#[cfg(test)]
mod tests {
    use super::*;
    use opensh_formats::ini::Comments;

    #[test]
    fn mounts_by_position_and_index() {
        let ini = Ini::parse_str(
            "[M01]\nNbGuns=2\nIdx0=0\nDummy0=105mm_gun\nIdx1=1\nDummy1=88mm_gun\n\
             [A01]\nNbGuns=2\nIdx0=6\nDummy0=twin\nIdx1=8\nDummy1=single\n",
            Comments::Inline,
        );
        assert_eq!(
            mount_name(&ini, GunPos::M01, 1).as_deref(),
            Some("88mm_gun")
        );
        // A02 has no section: the A01 choices.
        assert_eq!(mount_name(&ini, GunPos::A02, 8).as_deref(), Some("single"));
        assert_eq!(mount_name(&ini, GunPos::S01, 2), None);
    }
}
