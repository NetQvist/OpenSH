//! The player's boat as the career fitted it (`documentation/rendering/moving-parts.md`,
//! "Fitted conning tower"): the bought conning tower's model on the boat's `Z01` mount
//! point and the fitted guns on their positions, in place of the class's dated `.eqp`
//! entries. The model of the player's boat loads in its own slot (other boats of the class
//! keep the class's equipment); everything taken from the model follows the tower: the
//! gun mounts, the periscope and aerial masts, the station cameras (bridge, UZO, flak) and
//! the bridge crew's sockets. Without a fit (a single mission) the boat keeps the
//! mission's dated tower.

use opensh_assets::unit::EquipmentEntry;
use opensh_formats::ini::{Comments, Ini};
use opensh_sim::{SimState, UnitId};
use opensh_vfs::Vfs;

/// The fitted equipment of the player's boat.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayerFit {
    /// The player's boat.
    pub id: UnitId,
    /// Entries replacing the `.eqp`'s (`opensh_sim::fit::BoatFit::model_links`).
    pub links: Vec<EquipmentEntry>,
}

impl PlayerFit {
    /// The fit of `state`'s player boat (`SimState::fit`, a career patrol), read against
    /// the data's `Basic.cfg`; `None` without a fit or when it changes nothing.
    pub fn of(vfs: &Vfs, state: &SimState) -> Option<PlayerFit> {
        let (id, fit) = (state.player()?, state.fit.as_ref()?);
        let basic = vfs
            .read(opensh_sim::weapons::load::BASIC_CFG)
            .inspect_err(|e| tracing::warn!("fitted tower: {e}"))
            .ok()?;
        let links = fit.model_links(&Ini::parse(&basic, Comments::Inline));
        tracing::info!(
            "fitted boat model: {}",
            links
                .iter()
                .map(|e| format!("{}={}", e.node, e.link))
                .collect::<Vec<_>>()
                .join(", ")
        );
        (!links.is_empty()).then_some(PlayerFit { id, links })
    }

    /// The model slot key of the fitted boat of model `path` (its own slot, so other boats
    /// of the class keep the class's equipment).
    pub fn key(&self, path: &str) -> String {
        let mut key = format!("{path}#fit");
        for e in &self.links {
            key.push_str(&format!(";{}={}", e.node, e.link));
        }
        key
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fitted_slot_key_names_the_tower() {
        let fit = PlayerFit {
            id: UnitId(0),
            links: vec![EquipmentEntry {
                node: "Z01".into(),
                link: "data/objects/Turm7c_4_hd".into(),
            }],
        };
        assert_eq!(
            fit.key("data/Submarine/X/X.dat"),
            "data/Submarine/X/X.dat#fit;Z01=data/objects/Turm7c_4_hd"
        );
    }
}
