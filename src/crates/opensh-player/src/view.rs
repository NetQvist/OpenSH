//! Which camera is active ([`ViewMode`]) and where its listener is ([`Vantage`]). The
//! cameras themselves are the game's (`opensh::view`).

use opensh_sim::sensors::periscope::Scope;

/// Where the camera is, as far as sound goes (`opensh_gamesound::sound_map::listening`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Vantage {
    /// Inside the hull at a station: a periscope, or a station screen covering the view
    /// (maps, TDC, crew screen).
    Station,
    /// On the boat's deck: the bridge, the UZO, the guns.
    Deck,
    /// An outside camera (external, free, ship camera).
    Outside,
}

/// Which camera is active.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum ViewMode {
    /// Orbit around the focused unit.
    #[default]
    External,
    /// On the bridge of the player's boat (zoomed: the binoculars).
    Bridge,
    /// Through the attack periscope of the player's boat.
    Periscope,
    /// Through the observation periscope.
    ObsPeriscope,
    /// Through the UZO on the bridge.
    Uzo,
    /// At the deck gun (F10): behind the breech, its sight when zoomed.
    DeckGun,
    /// At a flak gun (F11; which one: the game's `View::flak_index`).
    Flak,
    /// The free camera: flies through the scene (arrows, Home/End, mouse look).
    Free,
    /// The ship camera (F12, then `,`): fixed on the player's boat, moving with it;
    /// a drag swings it round and over the boat, Home moves it away.
    Ship,
    /// The remote camera (the data's `Remote_camera`): rides behind one of the player's
    /// weapons in flight (`opensh::remote_cam`); its shot is the game's `View::remote_shot`.
    Remote,
}

impl ViewMode {
    /// Parses `external`, `bridge`, `periscope` (or `attack`), `observation` (or
    /// `obs-periscope`), `uzo`, `deck-gun`, `flak`, `free` or `ship`.
    pub fn parse(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "external" => Some(Self::External),
            "bridge" => Some(Self::Bridge),
            "periscope" | "attack" => Some(Self::Periscope),
            "observation" | "obs-periscope" => Some(Self::ObsPeriscope),
            "uzo" => Some(Self::Uzo),
            "deck-gun" | "deckgun" => Some(Self::DeckGun),
            "flak" | "flak-gun" => Some(Self::Flak),
            "free" | "free-camera" => Some(Self::Free),
            "ship" | "ship-camera" => Some(Self::Ship),
            "remote" | "remote-camera" => Some(Self::Remote),
            _ => None,
        }
    }

    /// The line naming the view on the HUD (the data's camera names, the orbit and the free
    /// camera both `EXTERNAL VIEW` as in the game's `View::title_string`; OpenSH's own for
    /// the remote camera).
    pub fn text_id(self) -> u32 {
        use crate::text_ids as t;
        match self {
            Self::External => t::EXTERNAL_VIEW,
            Self::Bridge => t::BRIDGE_VIEW,
            Self::Periscope => t::ATTACK_PERISCOPE_VIEW,
            Self::ObsPeriscope => t::OBS_PERISCOPE_VIEW,
            Self::Uzo => t::UZO_VIEW,
            Self::DeckGun => t::DECK_GUN_VIEW,
            Self::Flak => t::FLAK_VIEW,
            Self::Free => t::EXTERNAL_VIEW,
            Self::Ship => t::SHIP_CAMERA_VIEW,
            Self::Remote => t::REMOTE_CAMERA,
        }
    }

    /// A first-person view from the player's boat.
    pub fn first_person(self) -> bool {
        !matches!(
            self,
            Self::External | Self::Free | Self::Ship | Self::Remote
        )
    }

    /// Looks through a periscope (eye at the periscope head; the own boat is drawn).
    pub fn periscope(self) -> bool {
        matches!(self, Self::Periscope | Self::ObsPeriscope)
    }

    /// The periscope this view looks through, if it is one.
    pub fn scope(self) -> Option<Scope> {
        match self {
            Self::Periscope => Some(Scope::Attack),
            Self::ObsPeriscope => Some(Scope::Observation),
            _ => None,
        }
    }

    /// At a gun (deck gun or flak).
    pub fn gun(self) -> bool {
        matches!(self, Self::DeckGun | Self::Flak)
    }

    /// The camera library's camera behind the view (its dummy's name without
    /// `_Dummy_Cam_`), for the listening place; `None` for OpenSH's own cameras (the orbit,
    /// the free camera, the remote camera), which keep the views' own places. The flak
    /// guns' cameras all carry the same `Environment` (every set), so the 2 cm port gun's
    /// stands for them.
    pub fn library_camera(self) -> Option<&'static str> {
        match self {
            Self::Bridge => Some("ConningDeck"),
            Self::Periscope => Some("Periscope"),
            Self::ObsPeriscope => Some("Obs_Periscope"),
            Self::Uzo => Some("UZO"),
            Self::DeckGun => Some("DeckGun"),
            Self::Flak => Some("AA20mmPortGun"),
            Self::Ship => Some("ObjectView"),
            Self::External | Self::Free | Self::Remote => None,
        }
    }

    /// Where this camera hears from: inside the hull at a periscope or when a station
    /// screen covers the view (`station_open`: maps, crew screen, recognition manual, the
    /// 2D pages such as the briefing, or one of the boat's rooms), on deck at the bridge,
    /// UZO and guns, else outside.
    pub fn vantage(self, station_open: bool) -> Vantage {
        if station_open || self.periscope() {
            Vantage::Station
        } else if matches!(
            self,
            Self::External | Self::Free | Self::Ship | Self::Remote
        ) {
            Vantage::Outside
        } else {
            Vantage::Deck
        }
    }
}

/// Free camera movement held this frame (each −1, 0 or 1) and the speed factor.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct FreeMove {
    /// Forward (+) / back (−).
    pub forward: f64,
    /// Right (+) / left (−) sideways.
    pub strafe: f64,
    /// Up (+) / down (−).
    pub rise: f64,
    /// Turn right (+) / left (−).
    pub turn: f64,
    /// Look up (+) / down (−).
    pub tilt: f64,
    /// Speed factor (the data's `_fast` movement commands 5, else 1;
    /// `opensh_present::keymap::KeyMap::free_move`).
    pub speed: f64,
}

/// The library camera of the conning tower's main eye.
pub const CAMERA_CONNING_TOWER: i32 = 15;
/// The library camera at the conning tower's attack periscope.
pub const CAMERA_CONNING_PERISCOPE: i32 = 16;
/// The library camera of the command room's aft spot.
pub const CAMERA_INTERIOR_AFT: i32 = 4;
/// The library camera at the captain's bunk.
pub const CAMERA_CAPTAINS_BED: i32 = 24;

/// The fixed eye point of the boat's rooms a command goes to, by its library camera
/// (the command room's aft spot, the conning tower and its periscope, the captain's bunk,
/// the packs' station views; `_` and ` ` alike, any case). The packs' `Radar_view` is not
/// here: its key is the radar page (`opensh_present::keymap`); a click on its object goes to the
/// radar's eye point (`opensh::room_pick::target_of_command`).
pub fn eye_point_of_command(command: &str) -> Option<i32> {
    let name = command.trim().to_ascii_lowercase().replace('_', " ");
    Some(match name.as_str() {
        "interior aft camera" => CAMERA_INTERIOR_AFT,
        "conning tower camera" => CAMERA_CONNING_TOWER,
        "conning tower periscope" => CAMERA_CONNING_PERISCOPE,
        "captains bed view" => CAMERA_CAPTAINS_BED,
        // The packs' station views (the library's camera names).
        "navigator view" => 12,
        "weapons officer view" => 13,
        "helmsman view" => 21,
        "hydrophone view" => 22,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modes_parse_and_name_their_lines() {
        assert_eq!(ViewMode::parse("ship"), Some(ViewMode::Ship));
        assert_eq!(ViewMode::Ship.text_id(), crate::text_ids::SHIP_CAMERA_VIEW);
        assert_eq!(ViewMode::Bridge.vantage(false), Vantage::Deck);
        assert_eq!(ViewMode::Bridge.vantage(true), Vantage::Station);
        assert_eq!(ViewMode::Free.vantage(false), Vantage::Outside);
    }
}
