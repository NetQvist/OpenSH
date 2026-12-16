use super::*;

/// Parses a station name for `--station` (`command-room`, `attack-periscope`,
/// `obs-periscope`, `bridge`, `uzo`, `binoculars`, `nav-map`, `attack-map`, `crew`,
/// `orders`, `captains-log`, `radio-messages`, `radio-room`, `deck-gun`, `flak-gun`,
/// `free-camera`).
pub fn parse_station(s: &str) -> Option<Station> {
    Some(match s.to_ascii_lowercase().replace('_', "-").as_str() {
        // `command-free` (`command-aft`): the command room's free camera (Shift+F2;
        // `opensh::interior`).
        "command-room" | "command" | "command-free" | "command-aft" | "command-room-aft" => {
            Station::CommandRoom
        }
        "attack-periscope" | "periscope" => Station::AttackPeriscope,
        "obs-periscope" | "observation" => Station::ObsPeriscope,
        "bridge" => Station::Bridge,
        "uzo" => Station::Uzo,
        "binoculars" => Station::Binoculars,
        "nav-map" | "navigation-map" => Station::NavigationMap,
        "attack-map" | "tdc" => Station::AttackMap,
        "crew" => Station::Crew,
        "orders" | "mission-orders" => Station::MissionOrders,
        "captains-log" | "log" => Station::CaptainsLog,
        "radio-messages" => Station::RadioMessages,
        "radio-room" => Station::RadioRoom,
        "deck-gun" => Station::DeckGun,
        "flak-gun" => Station::FlakGun,
        "free-camera" | "external" => Station::FreeCamera,
        _ => return None,
    })
}

/// The station of a key (the original's default keys, `notes/manual/controls.md`).
pub fn station_key(code: winit::keyboard::KeyCode) -> Option<Station> {
    use winit::keyboard::KeyCode as K;
    Some(match code {
        K::F2 => Station::CommandRoom,
        K::F3 => Station::AttackPeriscope,
        K::F4 => Station::Bridge,
        K::F5 => Station::NavigationMap,
        K::F6 => Station::AttackMap,
        K::F7 => Station::Crew,
        K::F8 => Station::MissionOrders,
        K::F9 => Station::RadioRoom,
        K::F10 => Station::DeckGun,
        K::F11 => Station::FlakGun,
        K::F12 => Station::FreeCamera,
        K::KeyU => Station::Uzo,
        K::KeyO => Station::ObsPeriscope,
        K::KeyB => Station::Binoculars,
        K::KeyM => Station::RadioMessages,
        K::KeyK => Station::CaptainsLog,
        _ => return None,
    })
}

/// The periscope a station looks through (the observation periscope at its station, else
/// the attack periscope: Page Up / Page Down and the HUD lever move it).
pub fn station_scope(station: Station) -> Scope {
    match station {
        Station::ObsPeriscope => Scope::Observation,
        _ => Scope::Attack,
    }
}

/// Whether the station's optic shows the world: at a periscope station while that
/// periscope is working and out of its well (any share raised; lowered it is black, as
/// observed by an agent playing the original stock game, `notes/observed/ui/stations.md`). A
/// raised head under the water still shows the world, seen from the head's real height
/// under the surface (`periscope::awash_note`; *open value*); the other optics always (the
/// UZO's own blind reason is drawn by `periscope::blind_reason`).
pub fn optic_open(station: Station, player: Option<&PlayerView>) -> bool {
    match (station, player) {
        (Station::AttackPeriscope | Station::ObsPeriscope, Some(p)) => {
            mast_shows(&p.periscopes[station_scope(station).index()])
        }
        _ => true,
    }
}

/// Whether a periscope's optic shows the world ([`optic_open`]): working and not lowered,
/// whatever its head's height (under the water: the under-water view, not black).
pub fn mast_shows(mast: &opensh_sim::sensors::periscope::PeriscopeView) -> bool {
    mast.working && mast.extension > 0.0
}

/// The camera of a 3D station (`None` for the 2D screens). F12 is the free camera
/// ([`ViewMode::Free`]). The command room and the radio room have no interior in OpenSH
/// yet: the external camera orbiting the boat.
pub fn station_view(station: Station) -> Option<(ViewMode, bool)> {
    Some(match station {
        Station::AttackPeriscope => (ViewMode::Periscope, false),
        Station::ObsPeriscope => (ViewMode::ObsPeriscope, false),
        Station::Uzo => (ViewMode::Uzo, false),
        Station::Bridge => (ViewMode::Bridge, false),
        Station::Binoculars => (ViewMode::Bridge, true),
        // At the gun: its camera dummy (`opensh_present::station_eye`).
        Station::DeckGun => (ViewMode::DeckGun, false),
        Station::FlakGun => (ViewMode::Flak, false),
        Station::FreeCamera => (ViewMode::Free, false),
        Station::CommandRoom | Station::RadioRoom => (ViewMode::External, false),
        _ => return None,
    })
}

/// A station on the bridge or the deck (the bridge, its binoculars, the UZO, the deck and
/// flak guns): manned only while the bridge is above water ([`station_available`]).
pub fn on_deck(station: Station) -> bool {
    matches!(
        station,
        Station::Bridge | Station::Binoculars | Station::Uzo | Station::DeckGun | Station::FlakGun
    )
}

/// Whether the boat's bridge is above water: the reference point (the surfaced waterline,
/// `Depths::reference_depth` of the gauge's keel depth) at most the simulation's surfaced
/// tolerance under the sea, the same rule that sends the bridge watch and the gun crews
/// below (`crew` `on_dive`). A dived boat's bridge is under: an agent playing the original
/// stock game found the bridge, deck gun and flak keys doing nothing at 12 m
/// (`notes/observed/ui/stations.md`, 2026-12-12). The sea's waves are not counted (the
/// simulation has none).
pub fn bridge_above_water(p: &PlayerView) -> bool {
    p.depths.reference_depth(p.keel_depth) <= opensh_sim::sensors::SURFACED_MAX_DEPTH
}

/// Whether a station can be manned now: the deck stations ([`on_deck`]) only while the
/// bridge is above water; every station without a player boat.
pub fn station_available(station: Station, player: Option<&PlayerView>) -> bool {
    !on_deck(station) || player.is_none_or(bridge_above_water)
}

/// The station shown for `station`: itself while it can be manned, else the command room
/// (a deck station when the boat dives, or a start station the dived boat cannot man).
pub fn available_station(station: Station, player: Option<&PlayerView>) -> Station {
    if station_available(station, player) {
        station
    } else {
        Station::CommandRoom
    }
}

/// The station a camera mode shows: `chosen` (the last camera station picked) while the
/// camera is still the one it set, else the station of the camera mode (the external
/// camera: `chosen` if external, else the command room).
pub fn station_of_view(view: &dyn CameraView, chosen: Station) -> Station {
    if station_view(chosen) == Some((view.mode(), view.zoomed())) {
        return chosen;
    }
    match view.mode() {
        ViewMode::Periscope => Station::AttackPeriscope,
        ViewMode::ObsPeriscope => Station::ObsPeriscope,
        ViewMode::Uzo => Station::Uzo,
        ViewMode::Bridge if view.zoomed() => Station::Binoculars,
        ViewMode::Bridge => Station::Bridge,
        ViewMode::DeckGun => Station::DeckGun,
        ViewMode::Flak => Station::FlakGun,
        ViewMode::External => Station::CommandRoom,
        ViewMode::Free | ViewMode::Ship | ViewMode::Remote => Station::FreeCamera,
    }
}

pub use opensh_present::keymap::{free_camera_move, is_free_camera_key};

/// The station's own pages are replaced by an OpenSH screen drawn under the HUD: the crew
/// page (`Page barracks`) shows only with a crew model; a boat without one gets OpenSH's
/// crew screen instead.
pub fn replaces_pages(station: Station, crew_bound: bool) -> bool {
    station == Station::Crew && !crew_bound
}

/// The optic's radius as a fraction of the screen height for a view opening: the circle
/// its field fills (`ViewArea::field`; the camera's field of view follows,
/// `periscope::fov_y`).
pub fn optic_radius_of(area: &ViewArea, height: u32) -> f64 {
    f64::from(area.field) / f64::from(height.max(1))
}

/// Turns `camera` so that its view direction shows at the centre of `area` instead of
/// the screen centre (the optic's opening is off-centre on the page). The projection
/// stays centred, so the picture is rotated, not shifted: exact at the centre, a slight
/// tilt towards the edges of an opening far off-centre.
pub fn aim_camera(camera: &mut Camera, area: Rect, width: u32, height: u32) {
    let (w, h) = (width.max(1) as f32, height.max(1) as f32);
    let f = (h / 2.0) / (camera.fov_y / 2.0).tan();
    let x = (area.x + area.w / 2.0 - w / 2.0) / f;
    let y = -(area.y + area.h / 2.0 - h / 2.0) / f;
    let yaw = x.atan();
    let pitch = (y / (1.0 + x * x).sqrt()).atan();
    let offset = Quat::from_rotation_y(-yaw) * Quat::from_rotation_x(pitch);
    camera.rotation = (camera.rotation * offset.inverse()).normalize();
}
