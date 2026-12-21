//! The player's boat as the career fitted it (`documentation/rendering/moving-parts.md`,
//! "Fitted conning tower"): the bought conning tower's model on the boat's `Z01` mount
//! point and the fitted guns on their positions, in place of the class's dated `.eqp`
//! entries. The model of the player's boat loads in its own slot (other boats of the class
//! keep the class's equipment); everything taken from the model follows the tower: the
//! gun mounts, the periscope and aerial masts, the station cameras (bridge, UZO, flak) and
//! the bridge crew's sockets, and the career's tower emblem on the tower's emblem faces
//! (`cfg#E01`; other boats leave those faces out). The `SNK` point carries the snorkel when
//! the fit has one and the casing's cover when it does not, whatever the dates
//! (`opensh_sim::fit::snorkel_mount`). A single mission's boat carries her year's fit
//! (`opensh_sim::sensors::library::equip`); without any fit (a boat `Basic.cfg` does not
//! know) she keeps the dated tower and snorkel point.
//!
//! The boat's radar sets (the simulation's fit, `opensh_sim::sensors::radar`: the bought
//! or the year's set, and OAE's fixed forward set beside a rotating one) hang on the
//! tower's radar mount points (`cfg#R0n_…`; the set's model is its root node in the
//! library, as for any equipment). The mount numbers differ between the sets, so the
//! place decides (*our reading* of the towers' geometry): a fixed forward set on the mount
//! at the tower's front on the centre line, a rotating or all-round set on a mount off to
//! the side (the mast); a tower with one radar mount carries the main set there.

use glam::Vec3;
use opensh_assets::unit::EquipmentEntry;
use opensh_assets::{AssetCache, MountPoint, UnitOptions};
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
    /// The career's tower emblem (`BoatFit::emblem`), drawn on the tower's emblem faces.
    pub emblem: Option<String>,
}

impl PlayerFit {
    /// The fit of `state`'s player boat (`SimState::fit`, a career patrol), read against
    /// the data's `Basic.cfg`, and its radar sets on the tower; `None` when it changes
    /// nothing.
    pub fn of(vfs: &Vfs, state: &SimState) -> Option<PlayerFit> {
        let id = state.player()?;
        let mut links = state
            .fit
            .as_ref()
            .and_then(|fit| {
                let basic = vfs
                    .read(opensh_sim::weapons::load::BASIC_CFG)
                    .inspect_err(|e| tracing::warn!("fitted tower: {e}"))
                    .ok()?;
                Some(fit.model_links(&Ini::parse(&basic, Comments::Inline)))
            })
            .unwrap_or_default();
        // The `SNK` point as the fit has it (the snorkel bought or not), not by its dates:
        // the drawn snorkel is the one the simulation raises (`SimState::snorkel_fitted`).
        if let Some(fit) = &state.fit
            && let Some(mount) = vfs
                .read(&opensh_vfs::sibling(&state.class_of(id).model, "eqp"))
                .ok()
                .and_then(|b| opensh_sim::fit::snorkel_mount(&b))
        {
            links.push(mount.link(fit.has(opensh_sim::fit::Slot::Snorkel)));
        }
        let radars = radar_links(vfs, state, id, &links);
        links.extend(radars);
        tracing::info!(
            "fitted boat model: {}",
            links
                .iter()
                .map(|e| format!("{}={}", e.node, e.link))
                .collect::<Vec<_>>()
                .join(", ")
        );
        let emblem = state.fit.as_ref().and_then(|f| f.emblem.clone());
        (!links.is_empty() || emblem.is_some()).then_some(PlayerFit { id, links, emblem })
    }

    /// The model slot key of the fitted boat of model `path` (its own slot, so other boats
    /// of the class keep the class's equipment).
    pub fn key(&self, path: &str) -> String {
        let mut key = format!("{path}#fit");
        for e in &self.links {
            key.push_str(&format!(";{}={}", e.node, e.link));
        }
        if let Some(e) = &self.emblem {
            key.push_str(&format!(";emblem={e}"));
        }
        key
    }
}

/// A boat radar to place: its set name and whether it looks ahead only (not all round).
#[derive(Debug, Clone, PartialEq)]
pub struct RadarToPlace {
    /// The set's name (its model's root node in the library).
    pub name: String,
    /// A fixed forward array (GEMA).
    pub forward_only: bool,
}

/// Half-width (m) of the tower's centre line: a radar mount closer to it is a front mount.
/// *Our choice* (the front mounts sit on it, the masts' 1.0–1.3 m off it).
const CENTRE_LINE: f32 = 0.3;

/// Places the main radar set and the fixed forward one (`front`) on the radar mounts
/// (node `R0n` and model-space place): a forward-only set on the foremost mount on the
/// centre line, any other set on a mount off it; without the right kind, the main set
/// takes any mount, the fixed forward one only a centre mount. Each mount carries one set.
pub fn place_radars(
    mounts: &[(String, Vec3)],
    main: Option<&RadarToPlace>,
    front: Option<&RadarToPlace>,
) -> Vec<EquipmentEntry> {
    let mut free: Vec<&(String, Vec3)> = mounts.iter().collect();
    // Foremost first (the model's bow is towards −z).
    free.sort_by(|a, b| a.1.z.total_cmp(&b.1.z));
    let mut out = Vec::new();
    let mut take = |want_centre: Option<bool>, name: &str, out: &mut Vec<EquipmentEntry>| {
        let pick = free
            .iter()
            .position(|(_, p)| want_centre.is_none_or(|c| (p.x.abs() < CENTRE_LINE) == c));
        if let Some(i) = pick {
            let (node, _) = free.remove(i);
            out.push(EquipmentEntry {
                node: node.clone(),
                link: name.to_string(),
            });
            true
        } else {
            false
        }
    };
    if let Some(m) = main
        && !take(Some(m.forward_only), &m.name, &mut out)
    {
        take(None, &m.name, &mut out);
    }
    if let Some(f) = front {
        take(Some(true), &f.name, &mut out);
    }
    out
}

/// The radar mount points of a model: node (`R01`…) and model-space place.
fn radar_mounts(mounts: &[MountPoint]) -> Vec<(String, Vec3)> {
    mounts
        .iter()
        .filter_map(|m| {
            let rest = m.name.strip_prefix("cfg#")?;
            let (node, tail) = rest.split_at_checked(3)?;
            let radar = node.as_bytes()[0].eq_ignore_ascii_case(&b'R')
                && node[1..].bytes().all(|b| b.is_ascii_digit())
                && (tail.is_empty() || tail.starts_with('_'));
            radar.then(|| (node.to_ascii_uppercase(), m.transform.w_axis.truncate()))
        })
        .collect()
}

/// The equipment entries that hang the boat's radar sets on its tower ([`place_radars`];
/// the tower and guns of `fitted` in place, the equipment of the scenario's date).
fn radar_links(
    vfs: &Vfs,
    state: &SimState,
    id: UnitId,
    fitted: &[EquipmentEntry],
) -> Vec<EquipmentEntry> {
    let radar = &state.sensors.radar;
    let to_place = |s: &opensh_sim::sensors::library::ElectronicSet| RadarToPlace {
        name: s.name.clone(),
        forward_only: !s.all_round(),
    };
    let (main, front) = (
        radar.radar(id).map(to_place),
        radar.front_radar(id).map(to_place),
    );
    if main.is_none() && front.is_none() {
        return Vec::new();
    }
    let date = state.sensors.warning.date;
    let options = UnitOptions {
        date: (date > 0).then_some(date),
        geometry_only: true,
        fitted: fitted.to_vec(),
        ..UnitOptions::default()
    };
    let path = &state.class_of(id).model;
    let model = match opensh_assets::load_unit(vfs, &mut AssetCache::new(), path, &options) {
        Ok(m) => m,
        Err(e) => {
            tracing::warn!("{path}: radar mounts: {e}");
            return Vec::new();
        }
    };
    let placed = place_radars(
        &radar_mounts(&model.mount_points),
        main.as_ref(),
        front.as_ref(),
    );
    if placed.is_empty() {
        tracing::debug!("{path}: no radar mount for {main:?} / {front:?}");
    }
    placed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn radars_go_to_the_front_or_the_mast_by_kind() {
        let front = ("R01".to_string(), Vec3::new(0.0, 4.1, -4.4));
        let mast = ("R02".to_string(), Vec3::new(-1.2, 5.1, -1.5));
        let gema = RadarToPlace {
            name: "GEMA".into(),
            forward_only: true,
        };
        let rotating = RadarToPlace {
            name: "Rot".into(),
            forward_only: false,
        };
        let entry = |node: &str, link: &str| EquipmentEntry {
            node: node.into(),
            link: link.into(),
        };
        let both = [mast.clone(), front.clone()];
        // A fixed forward set on the front mount, a rotating one on the mast.
        assert_eq!(
            place_radars(&both, Some(&gema), None),
            [entry("R01", "GEMA")]
        );
        assert_eq!(
            place_radars(&both, Some(&rotating), Some(&gema)),
            [entry("R02", "Rot"), entry("R01", "GEMA")]
        );
        // One mount: the main set there; the fixed forward one only on a front mount.
        assert_eq!(
            place_radars(std::slice::from_ref(&mast), Some(&gema), None),
            [entry("R02", "GEMA")]
        );
        assert_eq!(
            place_radars(std::slice::from_ref(&front), Some(&rotating), Some(&gema)),
            [entry("R01", "Rot")]
        );
        assert!(place_radars(&[], Some(&rotating), None).is_empty());
    }

    #[test]
    fn radar_mounts_by_name() {
        let m = |name: &str, x: f32| MountPoint {
            name: name.into(),
            node: 0,
            transform: glam::Mat4::from_translation(Vec3::new(x, 0.0, 0.0)),
        };
        let found = radar_mounts(&[
            m("cfg#R01_Turm7c_4_coning7c_High", 0.0),
            m("cfg#R02_Turm7c_4_High", -1.2),
            m("cfg#O01_Turm7c_4_High", 0.0),
            m("cfg#RA1_x", 0.0),
        ]);
        let nodes: Vec<&str> = found.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(nodes, ["R01", "R02"]);
        assert_eq!(found[1].1.x, -1.2);
    }

    #[test]
    fn fitted_slot_key_names_the_tower() {
        let fit = PlayerFit {
            id: UnitId(0),
            links: vec![EquipmentEntry {
                node: "Z01".into(),
                link: "data/objects/Turm7c_4_hd".into(),
            }],
            emblem: None,
        };
        assert_eq!(
            fit.key("data/Submarine/X/X.dat"),
            "data/Submarine/X/X.dat#fit;Z01=data/objects/Turm7c_4_hd"
        );
        // The emblem has its own slot.
        let with = PlayerFit {
            emblem: Some("data/Emblems/SubEmblems/Hahn.tga".into()),
            ..fit
        };
        assert!(
            with.key("x.dat")
                .ends_with(";emblem=data/Emblems/SubEmblems/Hahn.tga")
        );
    }
}
