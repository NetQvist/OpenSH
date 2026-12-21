//! The player's guns from the boat fit (`documentation/campaign/careers/dockyard.md`, "Boat fit"): a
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
    let guns = fitted_guns(state, basic, fit);
    if guns.is_empty() {
        return 0;
    }
    let n = guns.len();
    let stock = fitted_stock(basic, &guns);
    state
        .guns
        .set_mounts(id, guns.into_iter().map(|(g, _)| g).collect());
    if let Some(r) = state.guns.rows.get_mut(id.index()) {
        stock::apply(&mut r.mounts, &stock);
    }
    n
}

/// Fills the magazines of the guns [`fit_player`] gave the player's boat `id` again, from
/// the same `[AMMO_TYPE]`s; the mounts stay as they are. `false` (nothing done) where it
/// leaves the class's guns: those are stocked by the class ([`stock::stock_player`]).
pub(crate) fn restock_player(state: &mut SimState, id: UnitId, basic: &Ini, fit: &BoatFit) -> bool {
    let guns = fitted_guns(state, basic, fit);
    if guns.is_empty() {
        return false;
    }
    let stock = fitted_stock(basic, &guns);
    if let Some(r) = state.guns.rows.get_mut(id.index()) {
        stock::apply(&mut r.mounts, &stock);
    }
    true
}

/// The guns of `fit` the library has, with their `[AMMO_TYPE]` indices, as they are mounted:
/// the deck gun first (the stock fills the first deck mount), then in position order.
fn fitted_guns(state: &SimState, basic: &Ini, fit: &BoatFit) -> Vec<(Arc<GunParams>, u32)> {
    let mut guns: Vec<(Arc<GunParams>, u32)> = Vec::new();
    let Some(lib) = &state.guns.library else {
        return guns;
    };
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
    guns.sort_by_key(|(g, _)| GunStation::of(g.role) != GunStation::Deck);
    guns
}

/// The rounds of fitted `guns` ([`fitted_guns`]), from their `[AMMO_TYPE]`s.
fn fitted_stock(basic: &Ini, guns: &[(Arc<GunParams>, u32)]) -> GunStock {
    let types = |station: GunStation| {
        guns.iter()
            .filter(|(g, _)| GunStation::of(g.role) == station)
            .filter_map(|(_, i)| stock::ammo_type(basic, i64::from(*i)))
            .collect::<Vec<_>>()
    };
    GunStock {
        deck: types(GunStation::Deck).into_iter().next(),
        flak: types(GunStation::Flak),
    }
}

/// Flak crew places of a fitted flak gun on position `pos`: one on a light flak position
/// (`A01`, `A02`), two on a heavy one (`S01`..`S03`). *(guess, fitted to the crew screens of
/// the eight stock boats in the observer's screenshots, 2026-12-15: IID, VIIB, VIIC 1941 with
/// one `A` gun 1 place; IXC 1941 and XXI 1945 with two `A` guns 2; IXB 1941 with one `A` gun
/// and a 3.7 cm on `S01` 3; IXD2 1943 with two `A` guns and a quadruple 2 cm on `S01` 4; the
/// IIA without flak none. No data file gives a gun's crew.)*
pub fn flak_places(pos: GunPos) -> u32 {
    match pos {
        GunPos::M01 => 0,
        GunPos::A01 | GunPos::A02 => 1,
        _ => 2,
    }
}

/// The deck casing's and the flak's crew places of the boat's fit `fit` (`None` for a fit
/// without guns: the class's places stay): the casing keeps the boat type's places
/// (`deck_places`) when a deck gun is fitted, else none; the flak the sum of
/// [`flak_places`] over the fitted flak guns (observed: the IIA without flak shows no flak
/// places, the XXI's two twin guns two, a boat without a deck gun no casing box).
pub fn gun_places(fit: &BoatFit, deck_places: u32) -> Option<(u32, u32)> {
    if fit.guns.is_empty() {
        return None;
    }
    let deck = if fit.guns.contains_key(&GunPos::M01) {
        deck_places
    } else {
        0
    };
    let flak = fit.guns.keys().map(|&p| flak_places(p)).sum();
    Some((deck, flak))
}

/// Sets the player's crew places at the guns (`id`'s crew) from the state's fit
/// ([`gun_places`]; the casing's places from the boat type's crew layout).
pub fn fit_crew_places(state: &mut SimState, id: UnitId) {
    let Some(fit) = state.fit.clone() else {
        return;
    };
    let Some(crew) = state.crew.get_mut(id) else {
        return;
    };
    let full = crate::crew::data::BoatLayout::full(crew.layout.type_index);
    let deck = full.capacity(crate::crew::Compartment::DeckGun);
    if let Some((deck, flak)) = gun_places(&fit, deck) {
        crew.set_gun_places(deck, flak);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use opensh_formats::ini::Comments;

    #[test]
    fn gun_places_follow_the_fit() {
        let fit = |guns: &[(GunPos, u32)]| BoatFit {
            guns: guns.iter().copied().collect(),
            ..BoatFit::default()
        };
        // IXD2 1943: deck gun, two light flak and a quadruple on S01.
        let ixd2 = fit(&[
            (GunPos::M01, 0),
            (GunPos::A01, 10),
            (GunPos::A02, 10),
            (GunPos::S01, 5),
        ]);
        assert_eq!(gun_places(&ixd2, 3), Some((3, 4)));
        // XXI: two twins, no deck gun.
        assert_eq!(
            gun_places(&fit(&[(GunPos::A01, 9), (GunPos::A02, 9)]), 0),
            Some((0, 2))
        );
        assert_eq!(gun_places(&BoatFit::default(), 3), None);
    }

    /// A resupply fills the guns the boat carries: a heavy flak gun fitted on `S01` gets its
    /// own type's rounds back, whatever the class's year row lists, and the mounts stay.
    #[test]
    fn a_resupply_restocks_the_fitted_guns() {
        use super::super::data::{AmmoKind, GunLibrary};
        use crate::state::{ClassParams, Side, UnitClass, UnitKind};
        let ini = Ini::parse_str(
            "[M01]\nNbGuns=1\nIdx0=1\nDummy0=Deck\n\
             [S01]\nNbGuns=1\nIdx0=4\nDummy0=Heavy\n\
             [AMMO_TYPE1]\nIdx=1\nAP=40\nAA=20\n\
             [AMMO_TYPE4]\nIdx=4\nAP=700\n",
            Comments::Inline,
        );
        let mut state = SimState::new(1);
        let class = state.add_class(UnitClass {
            name: "boat".into(),
            model: String::new(),
            params: ClassParams::Submarine(Default::default()),
        });
        let boat = state.spawn(
            "boat",
            UnitKind::Submarine,
            Side::Axis,
            class,
            true,
            crate::Body::default(),
        );
        let fit = BoatFit {
            guns: [(GunPos::S01, 4), (GunPos::M01, 1)].into_iter().collect(),
            ..BoatFit::default()
        };
        assert!(!restock_player(&mut state, boat, &ini, &fit), "no library");
        state.guns.library = Some(Arc::new(GunLibrary {
            guns: [
                ("deck".to_string(), Arc::new(GunParams::stand_in_deck_gun())),
                ("heavy".to_string(), Arc::new(GunParams::stand_in_flak())),
            ]
            .into_iter()
            .collect(),
            ..GunLibrary::default()
        }));
        assert_eq!(fit_player(&mut state, boat, &ini, &fit), 2);
        let full = state.guns.mounts(boat).to_vec();
        assert_eq!(full[0].gun.ammo[1].kind, AmmoKind::AntiAircraft);
        assert_eq!(full[0].ammo, [40, 20]);
        assert_eq!(full[1].ammo, [700]);
        let row = &mut state.guns.rows[boat.index()];
        for m in &mut row.mounts {
            m.ammo.fill(0);
            m.fired = 9;
        }
        assert!(restock_player(&mut state, boat, &ini, &fit));
        for (m, full) in state.guns.mounts(boat).iter().zip(&full) {
            assert_eq!(m.ammo, full.ammo);
            assert_eq!(m.fired, 9, "the mount itself stays");
        }
        assert!(!restock_player(&mut state, boat, &ini, &BoatFit::default()));
    }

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
