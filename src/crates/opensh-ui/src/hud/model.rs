//! The HUD's input and output as plain data: [`HudModel`] (what the instruments show, filled
//! by the game once per frame) and [`HudCommand`] (what the player asked for). No game or
//! simulation types: the game maps them to its orders (`documentation/ui/hud/model.md`,
//! "Model and commands").

pub use super::shared_list::SharedList;

mod commands;
mod panels;
mod station;

pub use commands::*;
pub use panels::*;
pub use station::*;

/// Where the locked target lies in an optic's view and how far a torpedo must turn to it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TargetMark {
    /// Right of the view's centre (negative: left), in radii of the optic's field.
    pub x: f32,
    /// Above the view's centre line.
    pub above: bool,
    /// Gyro angle of the torpedo, either way (degrees, 0–180): the mark's colour.
    pub gyro: f32,
}

/// What the HUD and the station screens show. The game fills it once per frame from the
/// simulation snapshot; every value is in the units the instruments use. `None` hides an
/// instrument's needle or readout.
#[derive(Debug, Clone, PartialEq)]
pub struct HudModel {
    /// The current station (selects the pages under the HUD).
    pub station: Station,
    /// The HUD clock, seconds since midnight: the time of day at the boat's longitude (the
    /// game fills it, `opensh_hud::game_hud::hud_clock`). The strip's hour and minute
    /// readouts and the packs' clock hands (dial types 8 and 9) show it; the log, the
    /// chronometer and every rule keep the game's own clock.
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
    /// The fore and aft batteries' charge 0..1 (dial types 37 and 38); `None` hides
    /// their needles.
    pub battery_banks: Option<[f32; 2]>,
    /// Port and starboard shaft revolutions per minute, signed (negative astern; dial
    /// types 2 and 3); `None` hides their needles.
    pub shaft_rpm: Option<[f32; 2]>,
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
    /// How far each tube's outer door is open, 0 shut ..= 1 open, in the order of `tubes`
    /// (dial types 48–53); a tube without an entry hides its indicator.
    pub tube_doors: Vec<f32>,
    /// Selected tube (index into `tubes`).
    pub selected_tube: usize,
    /// Torpedoes running (the launched-torpedo icons).
    pub torpedoes_running: usize,
    /// The launched-torpedo icon (index, top first) whose time the chronometer's red needle
    /// shows (`None`: the TDC's estimate for the next shot).
    pub torpedo_selected: Option<usize>,
    /// The notepad page's targeting button: expert (the player measures; the realism option
    /// `ManualTargetingSystem`) or casual (the crew's estimate).
    pub expert_targeting: bool,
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
    /// The stopwatch runs: the optic pages' stopwatch items show their second frame
    /// (`Hud::bind_stopwatch_items`).
    pub stopwatch_running: bool,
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
    /// The locked target's mark on the optic pages ([`TargetMark`]); `None` without a lock,
    /// under manual targeting or away from an optic.
    pub target_mark: Option<TargetMark>,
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
            battery_banks: None,
            shaft_rpm: None,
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
            tube_doors: Vec::new(),
            selected_tube: 0,
            torpedoes_running: 0,
            torpedo_selected: None,
            expert_targeting: false,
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
            stopwatch_running: false,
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
            target_mark: None,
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
