//! The clickable objects of a unit model that switch to a station (the fitted tower's
//! `Focusable3DObj` of its `.cam`, `notes/formats/cam.md`): what a click in the bridge view
//! can hit. The pick by ray and the hover cursor are the game's (`opensh::bridge_pick`).

use opensh_assets::Model;
use opensh_render::Aabb;
use opensh_ui::hud::Station;

/// A clickable object of a unit model that switches to a station.
#[derive(Debug, Clone, PartialEq)]
pub struct ClickBox {
    /// The station a click switches to.
    pub station: Station,
    /// The object's geometry bounds (model space, at rest).
    pub bounds: Aabb,
    /// The tooltip's string id (`Menu/<lang>_menu.txt`, 2166 "UZO"; 0: none).
    pub tooltip: u32,
}

/// The station a clickable object's data command switches to (stock and both packs, `_`
/// and ` ` alike; the tower's `UZO camera`: the UZO). The game's room clicks take their
/// stations from here too (`opensh::room_pick::target_of_command`).
pub fn station_of_command(command: &str) -> Option<Station> {
    let name = command.trim().to_ascii_lowercase().replace('_', " ");
    Some(match name.as_str() {
        "uzo camera" => Station::Uzo,
        "navigation map" => Station::NavigationMap,
        "attack map" => Station::AttackMap,
        "crew control" => Station::Crew,
        "captain log" | "captains log" => Station::CaptainsLog,
        "obs periscope camera" => Station::ObsPeriscope,
        "periscope camera" => Station::AttackPeriscope,
        "conning deck camera" => Station::Bridge,
        "interior fore camera" => Station::CommandRoom,
        "interior radio camera" => Station::RadioRoom,
        _ => return None,
    })
}

/// The model's clickable objects that switch to a station and have geometry (the tower's
/// `Watch officer` sockets are mesh-less and have none). A model with a drawn UZO but no
/// clickable one in its data (OAE's type IIB towers have no `.cam`; a target missing from
/// its tower file) gets the UZO's own bounds ([`crate::shape::uzo_bounds`]; *ours*, for
/// the observer's "click the UZO" on every boat).
pub fn click_boxes(model: &Model) -> Vec<ClickBox> {
    let mut boxes: Vec<ClickBox> = model
        .focusables
        .iter()
        .filter_map(|f| {
            let station = station_of_command(&f.command)?;
            let (min, max) = model.subtree_bounds(f.node)?;
            Some(ClickBox {
                station,
                bounds: Aabb::new(min, max),
                tooltip: u32::try_from(f.tooltip).unwrap_or(0),
            })
        })
        .collect();
    if !boxes.iter().any(|b| b.station == Station::Uzo)
        && let Some((min, max)) = crate::shape::uzo_bounds(model)
    {
        boxes.push(ClickBox {
            station: Station::Uzo,
            bounds: Aabb::new(min, max),
            tooltip: 0,
        });
    }
    boxes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_uzo_command_names_the_uzo_station() {
        assert_eq!(station_of_command("UZO camera"), Some(Station::Uzo));
        assert_eq!(station_of_command("Watch officer"), None);
        assert_eq!(station_of_command(""), None);
    }
}
