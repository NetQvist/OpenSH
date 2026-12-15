//! The HUD's input and output as plain data: [`HudModel`] (what the instruments show, filled
//! by the game once per frame) and [`HudCommand`] (what the player asked for). No game or
//! simulation types: the game maps them to its orders (`documentation/ui/README.md`, "HUD and
//! stations").

pub use super::shared_list::SharedList;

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
            "periscope" => Station::AttackPeriscope,
            "obsscope" => Station::ObsPeriscope,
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

/// A torpedo tube's lamp.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TubeLamp {
    /// Loaded and ready (green).
    #[default]
    Ready,
    /// Reloading (red).
    Loading,
    /// Empty, nothing to load (dark).
    Empty,
}

/// One torpedo tube.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TubeModel {
    /// Stern tube.
    pub stern: bool,
    /// Lamp state.
    pub lamp: TubeLamp,
    /// Torpedo loaded: its class (the attack map's tube list shows it when the type has no
    /// card name).
    pub torpedo: Option<String>,
    /// The loaded torpedo's type (the weapons card's index): the tube list shows the card's
    /// title, e.g. `T I (G7a)`.
    pub torpedo_type: Option<u8>,
}

/// One line of the message log.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct LogLine {
    /// Game clock (hours, minutes).
    pub time: (u8, u8),
    /// Role code (`CE`, `WE`, `SO`, `WO`, ...).
    pub role: String,
    /// The report.
    pub text: String,
}

/// The torpedo data computer's dials (attack map station; also the periscope notepad).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TdcModel {
    /// Target bearing (degrees, relative to the bow, 0..360).
    pub bearing: f32,
    /// Target range (metres).
    pub range: f32,
    /// Angle on bow (degrees, -180..180, positive = starboard).
    pub angle_on_bow: f32,
    /// Target speed (knots).
    pub target_speed: f32,
    /// Gyro angle of the solution (degrees 0..360).
    pub gyro_angle: f32,
    /// No solution (the selected tube is empty): `gyro_angle` means nothing.
    pub unsolved: bool,
    /// Torpedo running depth (metres).
    pub torpedo_depth: f32,
    /// Torpedo speed setting (0 slow, 1 medium, 2 fast).
    pub torpedo_speed_setting: u8,
    /// Torpedo speed at that setting (knots), for the inner speed scale.
    pub torpedo_speed: f32,
    /// Magnetic pistol (false = impact).
    pub magnetic: bool,
    /// Salvo (false = single shot).
    pub salvo: bool,
    /// The salvo's tubes (bit n = tube n), lit on the lamp board in salvo mode.
    pub salvo_tubes: u16,
    /// The salvo knob's position (1-based boat preset) of the salvo tubes, if a preset.
    pub salvo_preset: Option<u8>,
    /// The salvo knob's face, one label per position ("I, III, II, IV"; empty: none).
    pub salvo_labels: Vec<String>,
    /// Spread angle of a salvo (degrees, 0..20).
    pub spread: f32,
    /// Dead-reckon the target data (`Autoupdate` switch).
    pub auto_update: bool,
    /// Locked on a target.
    pub locked: bool,
    /// The target's name for the notepad, if identified.
    pub target_name: Option<String>,
    /// Estimated torpedo run time to the target (seconds), for the chronometer.
    pub run_time: Option<f32>,
}

/// The optics' target card (the notepad sheet `SolParams`: SHIP, RANGE, ANGLE ON BOW,
/// SPEED). With assisted targeting it is the crew's estimate of the ship under the
/// crosshair, or of the locked one, filled before any lock (observed by an agent playing the
/// original stock game, 2026-12-12); its tick sends it to the TDC. Under manual targeting
/// it shows the player's own notepad figures.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TargetCard {
    /// Class name (the recognition manual's display name), if known.
    pub ship: Option<String>,
    /// Range (metres).
    pub range: Option<f32>,
    /// Angle on bow (degrees, -180..180, positive = starboard).
    pub angle_on_bow: Option<f32>,
    /// Target speed (knots).
    pub speed: Option<f32>,
}

/// One tube on the weapons screen.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct WeaponsTube {
    /// `[TORPEDO_TYPEn]` index of the loaded torpedo (the picture cell and the card).
    pub torpedo: Option<u8>,
    /// The lamp beside it (grey, red, green as on the optics' panels).
    pub lamp: TubeLamp,
}

/// The weapons screen (`Page torpedo`, key `I` in the command room; observed by an agent
/// playing the original stock game, 2026-12-12): the boat's side view, the tubes with
/// their lamps, the internal and external reserves drawn as the torpedo type's picture,
/// a torpedo's card on a click, the "Auto Loading" tick.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct WeaponsModel {
    /// The side view's boat (cell of `Submarine`: 0 type II, 1 VII, 2 IX, 3 XXI).
    pub boat_type: usize,
    /// Tubes reload by themselves (the tick).
    pub auto_loading: bool,
    /// Bow tubes in order.
    pub fore_tubes: Vec<WeaponsTube>,
    /// Stern tubes in order.
    pub aft_tubes: Vec<WeaponsTube>,
    /// Bow room store, place by place (types; `None` = empty place): the reserve places,
    /// then the extra places (the last [`WeaponsModel::fore_extra`]).
    pub fore_reserve: Vec<Option<u8>>,
    /// Stern room store.
    pub aft_reserve: Vec<Option<u8>>,
    /// External containers, bow group.
    pub fore_external: Vec<Option<u8>>,
    /// External containers, stern group.
    pub aft_external: Vec<Option<u8>>,
    /// The bow room's extra places (`ForeResExtra`, the red "Extra Reserves" plates), the
    /// last of `fore_reserve`.
    pub fore_extra: usize,
    /// The torpedo type whose card is open.
    pub card: Option<u8>,
}

/// Mission orders texts (orders station).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct OrdersModel {
    /// Briefing.
    pub briefing: String,
    /// Objectives, one per line.
    pub objectives: Vec<String>,
    /// Their states (`Incomplete`, `Complete`), one per objective.
    pub states: Vec<String>,
}

/// One class of the recognition manual (a page of the book): the unit's data from its
/// `.cfg` and its `_sil.tga` side view ([`crate::recognition`]).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct RecognitionEntry {
    /// Display name (the type's `EnglishNames.cfg` etc.).
    pub name: String,
    /// Virtual path of the silhouette picture, if the unit has one.
    pub silhouette: Option<String>,
    /// Length (metres).
    pub length: Option<f32>,
    /// Beam (metres).
    pub beam: Option<f32>,
    /// Displacement (tonnes).
    pub tonnage: Option<f32>,
    /// Maximum speed (knots).
    pub speed: Option<f32>,
    /// Draft (metres).
    pub draft: Option<f32>,
    /// Mast height (metres).
    pub mast: Option<f32>,
}

/// The recognition manual as the game shows it: the page open and whether it is ticked
/// as the target's class.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct RecognitionModel {
    /// The class on the open page.
    pub entry: RecognitionEntry,
    /// The page is ticked (identified as the target, the `Selected` check box).
    pub selected: bool,
}

/// A gun station's page (deck gun F10, flak F11; `Page deckgun`, `Page 37mm gun`,
/// `Page 20mm gun`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct GunPanel {
    /// The shells AP, HE, AA, SS: the cell of the shell sheet, 0 none aboard for this gun
    /// (dark; also a kind it has with no rounds left), 1 aboard, 2 chosen (bright)
    /// (observed by an agent playing the original stock game (2026-12-12): the chosen
    /// shell bright, a kind with none aboard dark).
    pub shells: [u8; 4],
    /// Rounds ready at the gun (the white number left under the shells).
    pub ready: u32,
    /// Rounds of the chosen kind aboard (the grey number at the right).
    pub stock: u32,
    /// Loading of the next round, 0..1 (the bar above the numbers; 1 = full).
    pub loaded: f32,
    /// Looking through the deck gun's sight: the page's frame shows.
    pub sight: bool,
    /// The aim mark at the screen centre (the deck gun's small red cross).
    pub aim_mark: bool,
    /// A 3.7 cm flak gun (`Page 37mm gun`); else the 2 cm page.
    pub heavy: bool,
    /// The range the crew lays the gun at (metres to its target; `None` without one): the
    /// deck gun page's `Range` item (tooltip string 2216).
    pub range: Option<f32>,
}

/// The notepad's range sheet (stadimeter): the target's mast height, the measured angle
/// and the range worked out from them.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct StadimeterModel {
    /// Mast height of the identified class (metres).
    pub mast: Option<f32>,
    /// Angle between waterline and masthead, in reticle marks.
    pub angle: Option<f32>,
    /// The resulting range (metres).
    pub range: Option<f32>,
    /// A measurement is in progress (the `Get angle` button lit).
    pub measuring: bool,
}

/// One compartment of the crew and damage screen.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct CompartmentModel {
    /// Compartment name as the menu strings spell it (`diesel engines`, `command room`,
    /// `bow torpedo`, ...; case-insensitive). Compartments of the layout that are not
    /// listed are hidden.
    pub name: String,
    /// Efficiency 0..1 (the green bar).
    pub efficiency: f32,
    /// The crew in it, one figure each: the figure's picture index (0..12 in the stock
    /// sheet; the game's choice of look, e.g. by rank and health, [`crew_look`]).
    pub crew: Vec<usize>,
    /// Per figure: a commissioned officer (the portrait seats take only them; petty
    /// officers and sailors are figures, observed). Empty: the officer looks take the
    /// seats.
    pub officers: Vec<bool>,
    /// Per figure the man (the game's index, sent back in
    /// [`PageCommand::MoveCrewman`]); empty: the figures cannot be dragged.
    pub members: Vec<u16>,
    /// Per figure: the man is dead (a click on him asks to bury the dead,
    /// [`PageCommand::BuryDead`]).
    pub dead: Vec<bool>,
    /// Per figure: the qualification badge at his feet (the `QSmall` cell: 0 watchman ..
    /// 8 repair, the menu strings 365.. order); empty or `None`: no badge. Portrait seats
    /// show none (observed).
    pub badges: Vec<Option<usize>>,
    /// Places in the box: the ones beyond the crew show the empty silhouette
    /// ([`LOOK_EMPTY`]); 0 shows none.
    pub capacity: usize,
}

/// The crew figure sheet (`PetSea01`, 16 × 40 px cells; our reading of the picture, Likely):
/// cell 0 the officer's figure, 2 the sailor's; +1 the same with a light outline (the man
/// under the pointer or being dragged), +4 wounded (red outline), +8 dead (all red); cell
/// 12 the empty place's dark silhouette.
pub const LOOK_OFFICER: usize = 0;
/// The sailor's figure (see [`LOOK_OFFICER`]).
pub const LOOK_SAILOR: usize = 2;
/// Added for the light outline of the man under the pointer.
pub const LOOK_HIGHLIGHT: usize = 1;
/// Added for a wounded man.
pub const LOOK_WOUNDED: usize = 4;
/// Added for a dead man.
pub const LOOK_DEAD: usize = 8;
/// The empty place.
pub const LOOK_EMPTY: usize = 12;

/// A man's figure on the crew page: officer or sailor, wounded or dead.
pub fn crew_look(officer: bool, wounded: bool, dead: bool) -> usize {
    let base = if officer { LOOK_OFFICER } else { LOOK_SAILOR };
    base + if dead {
        LOOK_DEAD
    } else if wounded {
        LOOK_WOUNDED
    } else {
        0
    }
}

/// The crew and damage screen.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct CrewModel {
    /// The mission date as shown (`September 1, 1939`).
    pub date: String,
    /// The boat line (`U-2 TypeIIA`).
    pub boat: String,
    /// Hull integrity 0..1.
    pub hull_integrity: f32,
    /// Cutaway picture index of the boat type (0 Type II, 1 VII, 2 IX, 3 XXI in stock).
    pub boat_type: usize,
    /// The fitted conning tower (`[CONING_TYPE<i>]`; its picture over the cutaway from
    /// `conning_barracks_<i>.cfg`), `None`: none drawn.
    pub tower: Option<u32>,
    /// The fitted guns: (mount position key `M01`.., `[AMMO_TYPE]` index), drawn over the
    /// cutaway from the tower's file.
    pub guns: Vec<(String, u32)>,
    /// Compartments shown by their title alone (names as [`CompartmentModel::name`]: the
    /// boat lists them without places, e.g. the Type II's flak without a gun).
    pub labels: Vec<String>,
    /// Compartments.
    pub compartments: Vec<CompartmentModel>,
}

/// What the HUD and the station screens show. The game fills it once per frame from the
/// simulation snapshot; every value is in the units the instruments use. `None` hides an
/// instrument's needle or readout.
#[derive(Debug, Clone, PartialEq)]
pub struct HudModel {
    /// The current station (selects the pages under the HUD).
    pub station: Station,
    /// Game clock, seconds since midnight (local time of the mission).
    pub clock: f64,
    /// Time compression factor.
    pub compression: u32,
    /// The achieved compression is below the requested one (readout turns red).
    pub compression_limited: bool,
    /// The factor is at the highest the data set and the situation allow (the readout
    /// turns from green to the red item).
    pub compression_at_max: bool,
    /// Paused.
    pub paused: bool,
    /// Heading (degrees 0..360).
    pub heading: f32,
    /// Ordered course (degrees), if steering to one.
    pub ordered_course: Option<f32>,
    /// Speed through the water (knots).
    pub speed: f32,
    /// Ordered speed (knots), if one was ordered instead of a telegraph step.
    pub ordered_speed: Option<f32>,
    /// Engine telegraph (the order: the ordered needle, at once).
    pub telegraph: Telegraph,
    /// The telegraph as the engine room has answered it (the current needle; follows the
    /// order once the crew answers).
    pub answered_telegraph: Telegraph,
    /// Rudder angle (degrees, positive = starboard).
    pub rudder: f32,
    /// Ordered rudder angle (degrees, positive = starboard), shown at once; `None` while a
    /// course is ordered.
    pub ordered_rudder: Option<f32>,
    /// Keel depth (metres).
    pub depth: f32,
    /// Ordered depth (metres).
    pub ordered_depth: f32,
    /// The periscope height scale's red marker (metres of keel depth): the keel depth at
    /// which the station's periscope head would stand at the water, i.e. the keel depth plus
    /// the head's height above the water; the class's periscope depth elsewhere. The scope
    /// breaks the surface when the marker passes the top of the yellow column (`depth`).
    pub periscope_depth: f32,
    /// Crush depth (metres), if known.
    pub crush_depth: Option<f32>,
    /// Battery charge 0..1.
    pub battery: Option<f32>,
    /// Fuel 0..1.
    pub fuel: Option<f32>,
    /// Compressed air, share of the capacity 0..1 (the dial shows it on its own kg/cm²
    /// scale).
    pub compressed_air: Option<f32>,
    /// The type-39 air dial 0..1: stock the CO₂ level, the packs the bottled oxygen used
    /// (`opensh_sim::supplies::Atmosphere::gauge`).
    pub co2: Option<f32>,
    /// Rigged for silent running.
    pub silent_running: bool,
    /// Radiated noise / detectability 0..1 (1 = loudest).
    pub noise: f32,
    /// Seconds until an enemy detects the boat (the stealth meter, whose levels are named
    /// by minutes to detection): 0 detected, `None` no enemy in reach.
    pub detection_time: Option<f32>,
    /// The noise meter is hidden (the realism switch `NoNoiseMeter`).
    pub noise_meter_hidden: bool,
    /// Visibility in metres for the mods' visibility report (`Fog_*` levels in the stealth
    /// meter's place); `None` shows "no fog".
    pub visibility: Option<f32>,
    /// Wind speed (m/s) for the visibility report's high-winds level; `None`: calm.
    pub wind_speed: Option<f32>,
    /// The visibility report is hidden (GWX's, below about periscope depth).
    pub visibility_hidden: bool,
    /// Held contacts (for the game's own markers; not shown by the layout).
    pub contacts: usize,
    /// Torpedo tubes, bow tubes first.
    pub tubes: Vec<TubeModel>,
    /// Selected tube (index into `tubes`).
    pub selected_tube: usize,
    /// Torpedoes running (the launched-torpedo icons).
    pub torpedoes_running: usize,
    /// The attack map's scale bar: its length in layout pixels and the metres it spans
    /// (`None`: the layout's bar and text unchanged).
    pub attack_scale: Option<(f32, f32)>,
    /// The attack map's target symbol (`Target`, `maptarget.tga`): where the TDC believes
    /// its target is (screen pixels of the game's chart) and its believed course (degrees
    /// clockwise from north); `None`: no target data, the symbol hidden.
    pub attack_target: Option<AttackTarget>,
    /// The TDC, for boats with one.
    pub tdc: Option<TdcModel>,
    /// The optics' target card (empty: dashes).
    pub card: TargetCard,
    /// The weapons screen, shown over the station while `Some`.
    pub weapons: Option<WeaponsModel>,
    /// The sound station's notepad (`Page interior`), shown while the player mans the
    /// hydrophone.
    pub hydrophone: Option<HydrophoneNotes>,
    /// The periscope (or UZO) is up and shows the view; false = covered.
    pub periscope_raised: bool,
    /// The periscope page's cover (`Cover`: a black sheet with a soft top edge) slid off
    /// the view by this share, 0 closed (lowered) ..= 1 open; `None`: shown or hidden by
    /// [`HudModel::periscope_raised`].
    pub periscope_cover: Option<f32>,
    /// Optic magnification label (`1.5`, `6`).
    pub zoom: f32,
    /// Night lighting (red light in the optics, night filter on the maps).
    pub night: bool,
    /// Stopwatch on the chronometer (seconds).
    pub chronometer: f32,
    /// The recognition manual is open.
    pub recognition_manual: bool,
    /// Message log, oldest first (shared between frames, [`SharedList`]).
    pub log: SharedList<LogLine>,
    /// Mission orders.
    pub orders: Option<OrdersModel>,
    /// Captain's log entries, oldest first (`|` breaks lines).
    pub captains_log: SharedList<String>,
    /// Radio messages, oldest first (`role` = sender, may be empty).
    pub radio_messages: SharedList<LogLine>,
    /// The recognition manual's open page (shown when `recognition_manual` is set;
    /// `None` shows the closed cover).
    pub recognition: Option<RecognitionModel>,
    /// The notepad's range sheet.
    pub stadimeter: Option<StadimeterModel>,
    /// The crew and damage screen.
    pub crew: Option<CrewModel>,
    /// The TDC page's pattern dials and FaT/LuT buttons, the attack map's target (beyond
    /// [`TdcModel`]); `None` hides the pattern buttons.
    pub attack: Option<AttackModel>,
    /// The damage page over the crew screen (`Page barracks`): compartment states,
    /// flooding, damaged equipment, the damage-control team; `None` leaves the overlays
    /// hidden.
    pub damage: Option<DamageModel>,
    /// The gun page (deck gun, flak); `None` leaves its items as the layout has them.
    pub gun: Option<GunPanel>,
    /// The title's string id when it is not the station's (the flak gun's position:
    /// 3709–3711).
    pub title: Option<u32>,
    /// The optic's aim, degrees relative to the bow (the UZO's bearing strip); `None`
    /// away from an optic.
    pub optic_look: Option<f32>,
    /// Stations that cannot be manned now (the bridge and the guns while submerged): their
    /// stations-column buttons are disabled (the layout's disabled look, not clickable).
    pub unavailable: Vec<Station>,
    /// Officers off their posts: their portrait buttons show the layout's disabled
    /// picture (a silhouette) and their orders do not open (the observer, 2026-12-13,
    /// screenshot).
    pub officers_away: Vec<Officer>,
}

impl Default for HudModel {
    fn default() -> Self {
        HudModel {
            station: Station::CommandRoom,
            clock: 12.0 * 3600.0,
            compression: 1,
            compression_limited: false,
            compression_at_max: false,
            paused: false,
            heading: 0.0,
            ordered_course: None,
            speed: 0.0,
            ordered_speed: None,
            telegraph: Telegraph::Stop,
            answered_telegraph: Telegraph::Stop,
            rudder: 0.0,
            ordered_rudder: None,
            depth: 0.0,
            ordered_depth: 0.0,
            periscope_depth: 11.0,
            crush_depth: None,
            battery: None,
            fuel: None,
            compressed_air: None,
            co2: None,
            silent_running: false,
            noise: 0.0,
            detection_time: None,
            noise_meter_hidden: false,
            visibility: None,
            wind_speed: None,
            visibility_hidden: false,
            contacts: 0,
            tubes: Vec::new(),
            selected_tube: 0,
            torpedoes_running: 0,
            attack_scale: None,
            attack_target: None,
            tdc: None,
            card: TargetCard::default(),
            weapons: None,
            hydrophone: None,
            periscope_raised: true,
            periscope_cover: None,
            zoom: 1.5,
            night: false,
            chronometer: 0.0,
            recognition_manual: false,
            log: SharedList::default(),
            orders: None,
            captains_log: SharedList::default(),
            radio_messages: SharedList::default(),
            recognition: None,
            stadimeter: None,
            crew: None,
            attack: None,
            damage: None,
            gun: None,
            optic_look: None,
            title: None,
            unavailable: Vec::new(),
            officers_away: Vec::new(),
        }
    }
}

impl HudModel {
    /// The keel is within 10 % of the crush depth (or below it).
    pub fn crush_warning(&self) -> bool {
        self.crush_depth
            .is_some_and(|c| c > 0.0 && self.depth >= 0.9 * c)
    }
}

/// The pattern dials of a FaT or LuT torpedo (`Page TDC`, `FaT/LuT settings`; data dial
/// types 20–23 of `cfg/Dials.cfg`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct PatternModel {
    /// Straight (first) run in metres (`None` = automatic: the dial shows `auto_run`).
    pub straight_run: Option<f32>,
    /// The automatic straight run (the solution's run distance), metres.
    pub auto_run: f32,
    /// Second gyro angle (degrees, −180..180; LuT).
    pub second_gyro: f32,
    /// Pattern leg (metres).
    pub leg: f32,
    /// Pattern angle (degrees, −180..180 on the dial; LuT).
    pub angle: f32,
}

/// TDC and attack-map data beyond [`TdcModel`] (that struct is filled by the game field by
/// field; new values go here).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct AttackModel {
    /// Per tube (bow tubes first): the loaded torpedo runs a pattern (FaT or LuT): its
    /// green button shows above the tube lamp (manual p. 20).
    pub pattern_tubes: Vec<bool>,
    /// The pattern dials' values (for the selected tube's torpedo).
    pub pattern: PatternModel,
    /// The selected tube's solution is valid (gyro and range within limits); `None` = no
    /// solution.
    pub solution_valid: Option<bool>,
}

/// Orders of the TDC page's pattern dials and buttons, taken with
/// [`crate::hud::Hud::take_attack_commands`] (a third list, so the game's matches over
/// [`HudCommand`] and [`TdcSetting`] stay complete).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum AttackCommand {
    /// Straight run (metres; the game sends `TdcCommand::StraightRun(Some(m))`).
    StraightRun(f32),
    /// Second gyro angle (degrees; `TdcCommand::SecondGyro`).
    SecondGyro(f32),
    /// Pattern leg (metres; `TdcCommand::PatternLeg(Some(m))`).
    PatternLeg(f32),
    /// Pattern angle (degrees as on the dial, −180..180; `TdcCommand::PatternAngle` takes
    /// its size, the side is Unknown).
    PatternAngle(f32),
}

/// The TDC's believed target on the attack map ([`HudModel::attack_target`]).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct AttackTarget {
    /// Screen x (pixels).
    pub x: f32,
    /// Screen y (pixels, top-down).
    pub y: f32,
    /// Believed course (degrees clockwise from north): the symbol's 0 mark points along it.
    pub course: f32,
}

/// A TDC dial or switch the player set (values in the dial's units).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TdcSetting {
    /// Target bearing (degrees).
    Bearing(f32),
    /// Target range (metres).
    Range(f32),
    /// Angle on bow (degrees, positive = starboard).
    AngleOnBow(f32),
    /// Target speed (knots).
    TargetSpeed(f32),
    /// Torpedo running depth (metres).
    TorpedoDepth(f32),
    /// Torpedo speed setting (0..2).
    TorpedoSpeed(u8),
    /// Magnetic pistol (false = impact).
    Magnetic(bool),
    /// Salvo (false = single shot).
    Salvo(bool),
    /// The salvo knob: the boat's salvo preset at this position (1-based).
    SalvoPreset(u8),
    /// Tube for single shots (0-based).
    Tube(u8),
    /// Spread angle (degrees).
    Spread(f32),
    /// Dead-reckon the target data.
    AutoUpdate(bool),
}

/// What the player asked for through the HUD and the station pages.
#[derive(Debug, Clone, PartialEq)]
pub enum HudCommand {
    /// Set the engine telegraph.
    Telegraph(Telegraph),
    /// Hold an exact speed (knots).
    Speed(f32),
    /// Steer to a course (degrees).
    Course(f32),
    /// Hold the rudder (degrees, positive = starboard).
    Rudder(f32),
    /// Go to a keel depth (metres).
    Depth(f32),
    /// Surface.
    Surface,
    /// Periscope depth.
    PeriscopeDepth,
    /// Crash dive.
    CrashDive,
    /// Emergency surface (blow ballast).
    EmergencySurface,
    /// Rig for (true) or secure from silent running.
    SilentRunning(bool),
    /// Switch to a station.
    Station(Station),
    /// A stations-column button that is not a station (mods: raise/lower masts, flags).
    Shortcut(String),
    /// Time compression one step up (+1) or down (-1).
    TimeCompression(i32),
    /// Pause or resume.
    TogglePause,
    /// An officer order without its own command, by the layout's button name without
    /// `&` (e.g. `Rise snorkel`, `NO Plot course`, `WP Target nearest ship`).
    OfficerOrder {
        /// Who.
        officer: Officer,
        /// The order.
        order: String,
    },
    /// Open another page (officer menus: `Page torpedo`, `Page shell`).
    OpenPage(String),
    /// Select a torpedo tube (0-based).
    SelectTube(u8),
    /// Fire the selected tube (or the salvo) along the solution.
    Fire,
    /// Lock on the target in the view, or unlock.
    ToggleLock,
    /// Raise or lower the periscope.
    TogglePeriscope,
    /// The periscope lever: held up (`1`: raise while held), held down (`-1`: lower), or
    /// let go (`0`: the periscope stops where it is).
    PeriscopeLever(i8),
    /// Open or close the recognition manual.
    ToggleRecognitionManual,
    /// A TDC dial or switch changed.
    Tdc(TdcSetting),
    /// Notepad: accept the data (send to the TDC).
    NotepadAccept,
    /// Notepad: reject (clear) the data.
    NotepadReject,
    /// A map tool button (resolved from its layout name when the page binds).
    MapTool(super::MapTool),
    /// A map page button without a tool in OpenSH (layout name), for the log.
    UnknownMapButton(String),
}

/// Orders of the 2D pages that the game handles besides [`HudCommand`] (taken with
/// [`crate::hud::Hud::take_page_commands`]; a separate list so that the game's match
/// over `HudCommand` stays complete).
#[derive(Debug, Clone, PartialEq)]
pub enum PageCommand {
    /// Recognition manual: previous (-1) or next (+1) class.
    RecognitionPage(i32),
    /// Recognition manual: tick (or untick) the open class as the target's.
    RecognitionSelect,
    /// Notepad range sheet: start a stadimeter measurement (`Get angle`).
    Stadimeter,
    /// Captain's log: a new entry written by the player.
    LogEntry(String),
    /// Radio messages: send a status report.
    SendStatusReport,
    /// Radio messages: send a contact report.
    SendContactReport,
    /// Weapons screen: show the card of a torpedo type (`[TORPEDO_TYPEn]` index), or
    /// close it.
    TorpedoCard(Option<u8>),
    /// Weapons screen: the "Auto Loading" tick was clicked (switch it over).
    ToggleAutoLoading,
    /// Weapons screen: a torpedo dragged from one place and dropped on another
    /// (group, place in the group).
    MoveTorpedo {
        /// Place dragged from.
        from: (super::weapons::WeaponGroup, u8),
        /// Place dropped on.
        to: (super::weapons::WeaponGroup, u8),
    },
    /// Gun page: a shell of the sheet was clicked (0 AP, 1 HE, 2 AA, 3 SS); `flak` for a
    /// flak page.
    GunShell {
        /// A flak gun's page (else the deck gun's).
        flak: bool,
        /// The shell.
        shell: u8,
    },
    /// Gun page: the range dial was set (metres).
    GunRange {
        /// A flak gun's page (else the deck gun's).
        flak: bool,
        /// The range laid.
        range: f32,
    },
    /// Crew page: a man dragged from his compartment and dropped on another one's box.
    MoveCrewman {
        /// The man ([`CompartmentModel::members`]).
        member: u16,
        /// The compartment dropped on ([`CompartmentModel::name`]).
        to: String,
    },
    /// Crew page: a dead man was clicked: bury the dead ("Bury dead crew?", string 400).
    BuryDead,
    /// Hydrophone notepad: the next contact type (`Next type`).
    HydrophoneNextType,
    /// Hydrophone notepad: plot the bearing with its type on the map (`Accept`).
    HydrophoneAccept,
    /// Crew page: a compartment's title was double-clicked: man it from the quarters
    /// ([`CompartmentModel::name`]; the observer, 2026-12-13, screenshots).
    ManStation(String),
    /// Crew page: an enabled arrangement square was clicked: the whole crew rearranges
    /// itself (the square's menu string, 423 Damage Control .. 428 Surface Anti-Air Cruise
    /// Mode).
    ArrangeCrew(u32),
}

/// The sound station's notepad.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HydrophoneNotes {
    /// The dial's bearing, whole degrees relative to the bow.
    pub bearing_deg: i64,
    /// The contact type picked: a menu string id (820 Unknown .. 823 Submarine).
    pub type_string: u32,
}

/// The damage page (the crew screen's cutaway overlays, `data/Menu/cfg/game/damage_<n>.cfg`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct DamageModel {
    /// The boat's type index (0 Type II, 1 VII, 2 IX, 3 XXI in stock; picks
    /// `damage_<n>.cfg` and the small repair silhouette).
    pub boat_type: usize,
    /// Per location (crew compartment ids: 0 bridge .. 10 flak).
    pub compartments: Vec<DamageCompartmentModel>,
    /// Damaged equipment (by `Basic.cfg` slot).
    pub systems: Vec<DamageSystemModel>,
    /// Where the damage-control team works (crew compartment id).
    pub team: Option<u8>,
    /// Where the player sent it (`None`: automatic).
    pub team_order: Option<u8>,
    /// The boat has a damage-control team (else the panel shows "No repair team
    /// available", string 504).
    pub team_available: bool,
    /// The team's working rate (its efficiency, 0..).
    pub team_power: f32,
    /// The repair estimates are whole hours, shown as `hh:mm` (the packs; stock shows
    /// the estimate as it is, `mm:ss`).
    pub estimate_hours: bool,
}

/// One location of the damage page.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct DamageCompartmentModel {
    /// Crew compartment id (1 radio room .. 8 stern torpedo room for the hull).
    pub id: u8,
    /// Colour of the overlay: 0 none, 1 yellow, 2 orange, 3 red.
    pub level: u8,
    /// Water in it, 0..1 of its volume.
    pub flooding: f32,
    /// Seconds until the damage is down to 30 % (the "clock damage till 30 %" position;
    /// `None`: no damage or nobody working), as the page shows it (the packs: rounded up to
    /// whole hours, `DamageModel::estimate_hours`).
    pub repair_time: Option<f32>,
    /// Seconds until it is full of water (the "clock floodingmax" position).
    pub flood_time: Option<f32>,
    /// Destroyed (red, not repairable).
    pub destroyed: bool,
    /// The damage level's index 0..5 (strings 550 Normal .. 555 Critical).
    pub state: u8,
    /// Seconds its crew needs to clear the water in it (the description's flooding
    /// recovery line); `None`: no time shown.
    pub recovery_time: Option<f32>,
}

/// One damaged piece of equipment.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct DamageSystemModel {
    /// `Basic.cfg` slot (the `[SUBS<slot>]` sprite of the damage cfg; menu string
    /// 451 + slot names it).
    pub slot: u16,
    /// 0 functional, 1 damaged, 2 not working, 3 destroyed (strings 556..559).
    pub status: u8,
    /// Health 0..1.
    pub health: f32,
    /// The fitted set's menu string for a sensor slot (hydrophone, sonar, radar, decoy
    /// launcher): the page draws the cfg's variant (`Nb`) whose `NameIdx` it is, else the
    /// first; `None` for other items.
    pub fitted: Option<u32>,
    /// The crew compartment id it sits in (that location's description lists it).
    pub location: u8,
    /// Seconds to repair it at the team's rate (`None`: nobody can work on it).
    pub repair_time: Option<f32>,
}

/// Orders of the damage page, taken with [`crate::hud::Hud::take_damage_commands`] (a
/// separate list, so the game's matches over [`HudCommand`] stay complete).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DamageCommand {
    /// Send the damage-control team to a location (crew compartment id; `None` =
    /// automatic). The game sends `Command::Crew(CrewCommand::Repair(..))`.
    AssignTeam(Option<u8>),
}

/// A countdown the damage page shows at a position of the damage cfg; the game draws the
/// text (the layout has no text items for them).
#[derive(Debug, Clone, PartialEq)]
pub struct DamageClock {
    /// Screen rectangle.
    pub rect: crate::tree::Rect,
    /// `mm:ss` (or `h:mm:ss`).
    pub text: String,
    /// A flooding clock (else a repair clock).
    pub flooding: bool,
}
