/// A station (camera position or 2D screen) of the stations column.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Station {
    /// The command room (3D).
    CommandRoom,
    /// The attack periscope.
    AttackPeriscope,
    /// The observation periscope.
    ObsPeriscope,
    /// The bridge (3D).
    Bridge,
    /// The UZO (surface target bearing transmitter).
    Uzo,
    /// The bridge binoculars.
    Binoculars,
    /// The navigation map.
    NavigationMap,
    /// The attack map with the torpedo data computer (the station titled ATTACK MAP).
    AttackMap,
    /// Crew and damage management.
    Crew,
    /// The mission orders.
    MissionOrders,
    /// The captain's log.
    CaptainsLog,
    /// The radio messages.
    RadioMessages,
    /// The radio room (3D).
    RadioRoom,
    /// The deck gun.
    DeckGun,
    /// The flak gun(s).
    FlakGun,
    /// The free (external) camera.
    FreeCamera,
}

impl Station {
    /// Every station.
    pub const ALL: [Station; 16] = [
        Station::CommandRoom,
        Station::AttackPeriscope,
        Station::ObsPeriscope,
        Station::Bridge,
        Station::Uzo,
        Station::Binoculars,
        Station::NavigationMap,
        Station::AttackMap,
        Station::Crew,
        Station::MissionOrders,
        Station::CaptainsLog,
        Station::RadioMessages,
        Station::RadioRoom,
        Station::DeckGun,
        Station::FlakGun,
        Station::FreeCamera,
    ];

    /// The station of a stations-column button, by the button's layout name without the
    /// leading `&` (stock and mods).
    pub fn from_button(name: &str) -> Option<Station> {
        Some(match name.trim().to_ascii_lowercase().as_str() {
            "command room" => Station::CommandRoom,
            // GWX names the same two buttons `AtkScope` and `NightScope`.
            "periscope" | "atkscope" => Station::AttackPeriscope,
            "obsscope" | "nightscope" => Station::ObsPeriscope,
            "bridge" => Station::Bridge,
            "uzo" => Station::Uzo,
            "navigation map" => Station::NavigationMap,
            "tdc" => Station::AttackMap,
            "crew control" => Station::Crew,
            "mission orders" => Station::MissionOrders,
            "captains log" => Station::CaptainsLog,
            "radio messages" => Station::RadioMessages,
            "radio room" => Station::RadioRoom,
            "deckgun camera" => Station::DeckGun,
            "cycle flak cameras" => Station::FlakGun,
            "free camera" => Station::FreeCamera,
            _ => return None,
        })
    }

    /// The menu string of the station title (the `Title` label at the top left; the
    /// strings' "Ingame 3D/2D station names" blocks).
    pub fn title_string(self) -> u32 {
        match self {
            Station::CommandRoom => 3700,
            Station::FreeCamera => 3701,
            Station::AttackPeriscope => 3702,
            Station::Bridge => 3705,
            Station::Binoculars => 3706,
            Station::DeckGun => 3707,
            Station::RadioRoom => 3708,
            Station::FlakGun => 3709,
            Station::Uzo => 3718,
            Station::ObsPeriscope => 3727,
            Station::NavigationMap => 3740,
            Station::AttackMap => 3741,
            Station::Crew => 3742,
            Station::MissionOrders => 3743,
            Station::CaptainsLog => 3744,
            Station::RadioMessages => 3745,
        }
    }
}

/// Engine telegraph positions (the simulation's `EngineOrder` steps).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Telegraph {
    /// Emergency astern.
    EmergencyAstern,
    /// Full astern.
    FullAstern,
    /// Half astern.
    HalfAstern,
    /// Slow astern.
    SlowAstern,
    /// All stop.
    Stop,
    /// Ahead slow.
    Slow,
    /// Ahead one third.
    OneThird,
    /// Ahead standard.
    Standard,
    /// Ahead full.
    Full,
    /// Ahead flank.
    Flank,
}

impl Telegraph {
    /// Astern to ahead.
    pub const ALL: [Telegraph; 10] = [
        Telegraph::EmergencyAstern,
        Telegraph::FullAstern,
        Telegraph::HalfAstern,
        Telegraph::SlowAstern,
        Telegraph::Stop,
        Telegraph::Slow,
        Telegraph::OneThird,
        Telegraph::Standard,
        Telegraph::Full,
        Telegraph::Flank,
    ];
}

/// The officers of the officers panel, left to right.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Officer {
    /// Chief engineer (helmsman orders).
    ChiefEngineer,
    /// Navigator.
    Navigator,
    /// Weapons officer.
    Weapons,
    /// Sonar man.
    Sonar,
    /// Radio man.
    Radio,
    /// Watch officer.
    Watch,
}

impl Officer {
    /// The officer of a portrait button, by its layout name (`&>Helmsman orders`, ...).
    pub fn from_button(name: &str) -> Option<Officer> {
        let n = name.trim_start_matches(['&', '>']).to_ascii_lowercase();
        Some(match n.split_whitespace().next()? {
            "helmsman" => Officer::ChiefEngineer,
            "navigator" => Officer::Navigator,
            "weapons" => Officer::Weapons,
            "sonar" => Officer::Sonar,
            "radio" => Officer::Radio,
            "watch" => Officer::Watch,
            _ => return None,
        })
    }
}
