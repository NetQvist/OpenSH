use super::*;
use crate::officer_targets::TargetOrder;

/// A request from the interface to a career patrol (radio room, dock prompt).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PatrolRequest {
    /// Ask headquarters for a new patrol grid (packs).
    NewGrid,
    /// Abandon (scuttle) the boat (packs; irreversible).
    AbandonShip,
    /// "Return to base" at the dock prompt: end the patrol at the port docked at.
    EndAtPort,
    /// Leave the patrol at sea (the pause menu's Exit Patrol): below 100 % realism the boat returns
    /// home (the patrol is not completed), at 100 % realism the career ends.
    LeaveAtSea,
    /// Report the convoy in sight to headquarters (a pack may gather on it).
    ContactReport,
    /// A status (patrol) report to headquarters: sent surfaced, answered once and late
    /// (`opensh_campaign::career::hq::StatusReplies`).
    StatusReport,
    /// A weather report to headquarters (the radio man's "Send weather report"): sent
    /// surfaced, acknowledged in the packs (`opensh_campaign::career::hq::weather_reply`).
    WeatherReport,
    /// Stock's "Report contacts": the radio man names the nearest radio contact heard
    /// (`opensh_campaign::world::nearest_radio_contact`; the world's).
    NearestContact,
    /// The end page's "Continue mission": the patrol goes on, and a U-tanker that is the
    /// end page's base supplies the boat or says why not.
    ContinueMission,
}

/// What the game does besides the boat's orders.
#[derive(Debug, Clone, PartialEq)]
pub enum GameOp {
    /// Switch to a station.
    Station(Station),
    /// Time compression one step up (+1) or down (-1).
    Compression(i32),
    /// Pause or resume.
    TogglePause,
    /// Raise or lower the periscope.
    TogglePeriscope,
    /// The periscope lever held up (1), down (-1) or let go (0): raise or lower the
    /// station's periscope while held, stop it where it is when let go.
    PeriscopeLever(i8),
    /// The navigator returns to the plotted course.
    ReturnToCourse,
    /// The navigator reports the water under the keel.
    DepthUnderKeel,
    /// The radio man sends a weather report (string 2907, "Send weather report").
    WeatherReport,
    /// An officer reports the weather (the data's `Report_weather`, the menus' "Weather",
    /// string 2851): the weather summary (string 4128).
    ReportWeather,
    /// The watch officer reports the nearest visual contact (the data's
    /// `Report_nearest_visual_contact`, "Nearest visual contact", string 2968).
    NearestVisual,
    /// The chief puts the diesels on recharge (`true`) or standard propulsion (the data's
    /// `Propulsion_recharge` / `Propulsion_standard`, his menu's "Recharge" / "Standard").
    Propulsion(bool),
    /// The weapons officer identifies the target in the recognition manual (the data's
    /// `WP_Identify_target`, "Identify target", string 1073; refused with the realism
    /// switch `NoWeaponOfficerAssist`).
    IdentifyTarget,
    /// The chief engineer reports a supply (his menu's "Fuel Level", "CO2 Level",
    /// "Compressed Air Level", strings 2819, 2821, 2822).
    EngineerReport(opensh_gamesound::events::SupplyReport),
    /// A request to headquarters or an outcome of a career patrol (the radio man's menu);
    /// `order` is the menu entry, done as itself where the set's switch does not offer
    /// the request (stock's "Report contacts" on the button the packs relabel "Abandon").
    Request {
        /// What is asked.
        request: PatrolRequest,
        /// The menu entry (layout name).
        order: String,
    },
    /// The weapons officer sends his solution to the TDC ("Solution to target"; refused
    /// with the realism switch `NoWeaponOfficerAssist`).
    OfficerSolution,
    /// The weapons officer finds a target and locks the TDC on it.
    TorpedoTarget(TargetOrder),
    /// The watch officer finds the deck gun's target.
    GunTarget(TargetOrder),
    /// An order to the sound man (`opensh::sonar_watch`): report, follow, sweep, repeat.
    Sonar(opensh_player::reports::SonarOrder),
    /// A map tool button.
    MapTool(opensh_ui::hud::MapTool),
    /// The torpedo speed setting (index).
    SpeedSetting(u8),
    /// A command of the data's key table (lower-case name), done as its key does: an
    /// officer's menu entry whose order is a keyed command (`heading_to_view`, ...).
    Command(&'static str),
    /// A navigator's report of the plotted course or the fuel (his "Reports" menu).
    Navigator(opensh_map::NavAsk),
    /// The navigator plots a search pattern (1-based: the data's `Menu/Patterns`).
    SearchPattern(u8),
    /// The navigator's "Plot course": the navigation map with the course tool in hand.
    PlotCourse,
    /// The sound man's range to the locked target by an active ping (his "Sonar" menu:
    /// "Estimate range to contact", `precise`: "Precise range to contact").
    SonarRange {
        /// The precise range (else the range word).
        precise: bool,
    },
    /// The radio man's gramophone.
    Gramophone(opensh_gamesound::gramophone::GramophoneOrder),
    /// Something OpenSH does not do yet (an order or a button), for the log.
    Unavailable(String),
}

/// One effect of a HUD command: a player action (boat orders, attack stations) or a
/// game operation.
#[derive(Debug, Clone, PartialEq)]
pub enum HudOp {
    /// Through the same path as the keys (`controls::to_commands`, `AttackUi::apply`).
    Order(Action),
    /// The game's own.
    Game(GameOp),
}

/// The officers off their posts (the bottom bar's portraits disabled; the observer,
/// 2026-12-13, screenshot: CE, NO and WP moved off the command room; 2026-12-14: an empty
/// post or its man out of action, the sound man's and radioman's places included).
pub fn officers_away(player: Option<&PlayerView>) -> Vec<Officer> {
    let Some(crew) = player.and_then(|p| p.crew.as_ref()) else {
        return Vec::new();
    };
    crew.away
        .iter()
        .map(|p| crate::officer_gate::officer(*p))
        .collect()
}

/// An officer order without a command of its own in the HUD, by layout name (without
/// `&`).
pub(super) fn officer_order(officer: Officer, order: &str) -> Vec<HudOp> {
    let n = order.to_ascii_lowercase();
    let n = n.as_str();
    let order_op = |a| vec![HudOp::Order(a)];
    let engineer = |r| vec![HudOp::Game(GameOp::EngineerReport(r))];
    let request = |request| {
        vec![HudOp::Game(GameOp::Request {
            request,
            order: order.to_string(),
        })]
    };
    let guns = crate::guns_ui::officer_order(n);
    if !guns.is_empty() {
        return guns
            .into_iter()
            .map(|g| HudOp::Order(Action::Gun(g)))
            .collect();
    }
    if let Some(op) = menu_op(officer, n) {
        return vec![HudOp::Game(op)];
    }
    match n {
        "rise snorkel" | "raise snorkel" => order_op(Action::Snorkel(Some(true))),
        // The watch to the bridge (the crew model's men from the quarters).
        "watch crew" => order_op(Action::Crew(opensh_sim::crew::CrewCommand::Station(
            opensh_sim::crew::Compartment::Bridge,
        ))),
        "lower snorkel" => order_op(Action::Snorkel(Some(false))),
        "knuckle port" | "double knuckle port" => order_op(Action::Rudder(-HARD_RUDDER_DEG)),
        "knuckle starboard" | "double knuckle starboard" => {
            order_op(Action::Rudder(HARD_RUDDER_DEG))
        }
        "no return to course" => vec![HudOp::Game(GameOp::ReturnToCourse)],
        _ if n.contains("keel") => vec![HudOp::Game(GameOp::DepthUnderKeel)],
        "send weather report" => vec![HudOp::Game(GameOp::WeatherReport)],
        "weather" | "weather report" => vec![HudOp::Game(GameOp::ReportWeather)],
        "wa nearest visual contact" | "nearest visual contact" => {
            vec![HudOp::Game(GameOp::NearestVisual)]
        }
        "wp identify target" | "identify target" => vec![HudOp::Game(GameOp::IdentifyTarget)],
        // The chief's propulsion menu (`Propulsion_standard` / `Propulsion_recharge`).
        "standard" => vec![HudOp::Game(GameOp::Propulsion(false))],
        "recharge" => vec![HudOp::Game(GameOp::Propulsion(true))],
        "fuel level" => engineer(SupplyReport::Fuel),
        "co2 level" => engineer(SupplyReport::Oxygen),
        "compressed air level" => engineer(SupplyReport::CompressedAir),
        "send contact report" => request(PatrolRequest::ContactReport),
        "send patrol report" => request(PatrolRequest::StatusReport),
        // The packs relabel stock's "Report contacts" (2905) "Abandon U-boat!".
        "report contacts" | "abandon" => request(PatrolRequest::AbandonShip),
        "request_new_grid" | "request new grid" => request(PatrolRequest::NewGrid),
        "wp fire torpedo" | "fire torpedo" => order_op(Action::Fire(FireSpec::default())),
        // The weapons officer finds a torpedo target, the watch officer the deck gun's.
        _ if TargetOrder::parse(n).is_some() => TargetOrder::parse(n)
            .map(|target| match officer {
                Officer::Watch => vec![HudOp::Game(GameOp::GunTarget(target))],
                _ => vec![HudOp::Game(GameOp::TorpedoTarget(target))],
            })
            .unwrap_or_default(),
        // The weapons officer's own solution (realism may refuse it).
        _ if officer == Officer::Weapons && n.contains("solution to target") => {
            vec![HudOp::Game(GameOp::OfficerSolution)]
        }
        "one sweep" | "continuous sweep" if officer == Officer::Sonar => {
            order_op(Action::SonarPing)
        }
        // The sound man's hydrophone orders (strings 2883-2890).
        _ if sonar_order(n).is_some() => sonar_order(n)
            .map(|o| vec![HudOp::Game(GameOp::Sonar(o))])
            .unwrap_or_default(),
        _ => vec![HudOp::Game(GameOp::Unavailable(order.to_string()))],
    }
}

/// The menu entries that are the data's keyed commands or the navigator's, sound man's and
/// radio man's own operations (layout name, lower case, without `&`; all three sets'
/// menus).
pub(super) fn menu_op(officer: Officer, n: &str) -> Option<GameOp> {
    use opensh_gamesound::gramophone::GramophoneOrder as G;
    let command = |c| Some(GameOp::Command(c));
    match (officer, n) {
        // The chief's maneuvers (GWX's "CE NEW Maneuvers": its rudder entries are the
        // stock keys' hard rudder, *our reading*), decoys, the view's heading.
        (_, "leave decoys") => command("deploy_decoys"),
        (_, "heading to view") => command("heading_to_view"),
        (_, "rudder left") => command("rudder_hard_to_port"),
        (_, "rudder right") => command("rudder_hard_to_starboard"),
        (_, "rudder amidship") => command("rudder_amidship"),
        (_, "ce maintain depth") => command("order_maintain_depth"),
        (_, "ce dive") => command("dive"),
        (_, "ce surface") => command("surface"),
        (_, "ce snorkel depth") => command("snorkel_depth"),
        (_, "ce captains bed view") => command("captains_bed_view"),
        // GWX's "use periscope": each scope all the way up or down.
        (_, "rise obs periscope") => command("rise_whole_obs_periscope"),
        (_, "lower obs periscope") => command("lower_whole_obs_periscope"),
        (_, "rise atk periscope") => command("rise_whole_periscope"),
        (_, "lower atk periscope") => command("lower_whole_periscope"),
        // The packs' tube doors (OAE "Open tube", GWX "WP Open tube").
        (_, "open tube" | "wp open tube") => command("open_sel_torpedo_tube"),
        (_, "close tube" | "wp close tube") => command("close_sel_torpedo_tube"),
        // The weapons officer's solution on the attack map.
        (_, "solution on map" | "wp solution on map") => Some(GameOp::Station(Station::AttackMap)),
        // The radio man's radar.
        (Officer::Radio, "one sweep") => command("radar_one_sweep"),
        (Officer::Radio, "continuous sweep") => command("radar_continuous_sweep"),
        (Officer::Radio, "turn off") => command("radar_turn_off"),
        (Officer::Radio, "play") => Some(GameOp::Gramophone(G::Play)),
        (Officer::Radio, "stop") => Some(GameOp::Gramophone(G::Stop)),
        (Officer::Radio, "next") => Some(GameOp::Gramophone(G::Next)),
        (Officer::Radio, "prev") => Some(GameOp::Gramophone(G::Prev)),
        // The navigator.
        (_, "no plot course" | "plot course") => Some(GameOp::PlotCourse),
        (_, "pattern 1") => Some(GameOp::SearchPattern(1)),
        (_, "pattern 2") => Some(GameOp::SearchPattern(2)),
        (_, "pattern 3") => Some(GameOp::SearchPattern(3)),
        // The stock layout names this entry "Time to turn"; its tooltip and the manual
        // make it the maximum range at the current speed (string 2847).
        (_, "time to turn" | "maximum range at current speed") => {
            Some(GameOp::Navigator(opensh_map::NavAsk::MaxRange))
        }
        (_, "time to course end") => Some(GameOp::Navigator(opensh_map::NavAsk::TimeToEnd)),
        (_, "range to course end") => Some(GameOp::Navigator(opensh_map::NavAsk::RangeToEnd)),
        // The sound man's active sonar.
        (_, "estimate range to contact") => Some(GameOp::SonarRange { precise: false }),
        (_, "precise range to contact") => Some(GameOp::SonarRange { precise: true }),
        _ => None,
    }
}

/// The sound man's order of a sonar-menu entry (layout name, lower case, without `&`).
pub(super) fn sonar_order(n: &str) -> Option<opensh_player::reports::SonarOrder> {
    use opensh_player::reports::SonarOrder as S;
    Some(match n {
        "normal sweep" => S::Sweep,
        "follow nearest sound contact" => S::Follow { warship: false },
        "follow nearest sound warship contact" | "follow nearest warship sound contact" => {
            S::Follow { warship: true }
        }
        "report on nearest contact" | "report on nearest sound contact" => {
            S::Report { warship: false }
        }
        "report on nearest warship contact" => S::Report { warship: true },
        "repeat last report" => S::Repeat,
        _ => return None,
    })
}

/// A stations-column button that is not a station (OAE's "DF Antenna Up", "Flag Down",
/// "Radar Up"; the buttons carry the menu ids of the officer commands the pack's keys
/// use).
pub(super) fn shortcut(name: &str) -> Vec<HudOp> {
    use opensh_sim::fittings::Fitting;
    let n = name.trim().to_ascii_lowercase();
    let fit = |f, up| vec![HudOp::Order(Action::Fitting(f, up))];
    match n.as_str() {
        "df antenna up" => fit(Fitting::Aerial, true),
        "df antenna down" => fit(Fitting::Aerial, false),
        "flag up" => fit(Fitting::Flag, true),
        "flag down" => fit(Fitting::Flag, false),
        // The pack's radar keys: Shift+R a continuous sweep, Ctrl+R off.
        "radar up" => vec![
            HudOp::Order(Action::Radar(Some(true))),
            HudOp::Order(Action::RadarFocus(false)),
        ],
        "radar down" => vec![HudOp::Order(Action::Radar(Some(false)))],
        // The pack's UZO buttons: as its keys `Rise_UZO` and `Lower_whole_UZO` (the UZO
        // view, and back to the bridge).
        "uzo up" => vec![HudOp::Game(GameOp::Command("rise_uzo"))],
        "uzo down" => vec![HudOp::Game(GameOp::Command("lower_whole_uzo"))],
        // The pack's periscope buttons beside the periscope stations: down all the way, as
        // the captain's own orders.
        "lower attack periscope" => vec![HudOp::Game(GameOp::Command("lower_whole_periscope"))],
        "lower obs periscope" => vec![HudOp::Game(GameOp::Command("lower_whole_obs_periscope"))],
        _ => vec![HudOp::Game(GameOp::Unavailable(name.to_string()))],
    }
}

/// What a HUD command does in the game (`documentation/ui/README.md`, the HudCommand table).
pub fn ops(cmd: &HudCommand) -> Vec<HudOp> {
    let order = |a| vec![HudOp::Order(a)];
    let attack = |a| vec![HudOp::Order(Action::Attack(a))];
    let game = |g| vec![HudOp::Game(g)];
    let tdc = |c| vec![HudOp::Order(Action::Tdc(c))];
    match cmd {
        HudCommand::Telegraph(t) => order(Action::Telegraph(engine_order(*t))),
        HudCommand::Speed(kn) => order(Action::Speed(f64::from(*kn))),
        HudCommand::Course(deg) => order(Action::Course(f64::from(*deg))),
        HudCommand::Rudder(deg) => order(Action::Rudder(f64::from(*deg))),
        HudCommand::Depth(m) => order(Action::Depth(f64::from(*m))),
        // The simulation has no ballast blowing yet: surface (`documentation/ui/README.md`).
        HudCommand::Surface => order(Action::Surface),
        HudCommand::EmergencySurface => order(Action::BlowBallast),
        HudCommand::PeriscopeDepth => order(Action::PeriscopeDepth),
        HudCommand::CrashDive => order(Action::CrashDive),
        HudCommand::SilentRunning(on) => order(Action::SilentRunning(Some(*on))),
        HudCommand::Station(s) => game(GameOp::Station(*s)),
        HudCommand::Shortcut(name) => shortcut(name),
        HudCommand::TimeCompression(d) => game(GameOp::Compression(*d)),
        HudCommand::TogglePause => game(GameOp::TogglePause),
        HudCommand::OfficerOrder { officer, order } => officer_order(*officer, order),
        // The weapons officer's and the watch officer's "Weapons management" (the manual:
        // one screen for torpedoes, deck gun and flak ammunition).
        HudCommand::OpenPage(page)
            if same_name(page, "page torpedo") || same_name(page, "page shell") =>
        {
            attack(AttackAction::WeaponsScreen(Some(true)))
        }
        HudCommand::OpenPage(page) => game(GameOp::Unavailable(page.clone())),
        HudCommand::SelectTube(t) => attack(AttackAction::Tube(*t)),
        HudCommand::Fire => order(Action::Fire(FireSpec::default())),
        HudCommand::ToggleLock => attack(AttackAction::ToggleLock),
        HudCommand::TogglePeriscope => game(GameOp::TogglePeriscope),
        HudCommand::PeriscopeLever(d) => game(GameOp::PeriscopeLever(*d)),
        HudCommand::ToggleRecognitionManual => attack(AttackAction::BookToggle),
        HudCommand::NotepadAccept => attack(AttackAction::Send),
        HudCommand::NotepadReject => attack(AttackAction::Reset),
        HudCommand::MapTool(tool) => game(GameOp::MapTool(*tool)),
        HudCommand::UnknownMapButton(name) => game(GameOp::Unavailable(name.clone())),
        HudCommand::Tdc(s) => match *s {
            TdcSetting::Bearing(deg) => order(Action::TdcRelativeBearing(f64::from(deg))),
            TdcSetting::Range(m) => tdc(TdcCommand::Range(f64::from(m).max(0.0))),
            TdcSetting::AngleOnBow(deg) => tdc(TdcCommand::AngleOnBow(f64::from(deg).to_radians())),
            TdcSetting::TargetSpeed(kn) => tdc(TdcCommand::TargetSpeed(
                f64::from(kn).max(0.0) / MS_TO_KNOTS,
            )),
            TdcSetting::TorpedoDepth(m) => attack(AttackAction::SetDepth(f64::from(m))),
            TdcSetting::TorpedoSpeed(i) => game(GameOp::SpeedSetting(i)),
            TdcSetting::Magnetic(on) => tdc(TdcCommand::Pistol(if on {
                Pistol::Magnetic
            } else {
                Pistol::Impact
            })),
            TdcSetting::Salvo(on) => attack(AttackAction::Salvo(on)),
            TdcSetting::SalvoPreset(n) => attack(AttackAction::SalvoPreset(n)),
            TdcSetting::Tube(t) => attack(AttackAction::Tube(t)),
            TdcSetting::Spread(deg) => attack(AttackAction::SetSpread(f64::from(deg).to_radians())),
            TdcSetting::AutoUpdate(on) => tdc(TdcCommand::ManualInput(!on)),
        },
    }
}

/// The simulation order of a TDC pattern dial (`documentation/ui/README.md`, `AttackCommand`):
/// straight run and leg in metres, the second gyro angle signed, the pattern angle's size
/// (the dial's sign has no known meaning).
pub fn attack_command(c: AttackCommand) -> TdcCommand {
    match c {
        AttackCommand::StraightRun(m) => TdcCommand::StraightRun(Some(f64::from(m.max(0.0)))),
        AttackCommand::SecondGyro(deg) => TdcCommand::SecondGyro(f64::from(deg).to_radians()),
        AttackCommand::PatternLeg(m) => TdcCommand::PatternLeg(Some(f64::from(m.max(0.0)))),
        AttackCommand::PatternAngle(deg) => {
            TdcCommand::PatternAngle(f64::from(deg.abs()).to_radians())
        }
    }
}

/// The boat has men in its damage-control team (a boat without a crew model: yes).
pub fn has_repair_team(p: &opensh_sim::snapshot::PlayerView) -> bool {
    p.crew.as_ref().is_none_or(|c| {
        c.compartments
            .iter()
            .find(|v| v.compartment == opensh_sim::crew::Compartment::DamageControl)
            .is_some_and(|v| !v.crew.is_empty())
    })
}

/// Why a damage-page order cannot be carried out (the menu string's id),
/// checked before it is sent: no damage-control team (504), or a location outside the
/// pressure hull while submerged (109).
pub fn repair_refusal(
    p: &opensh_sim::snapshot::PlayerView,
    target: Option<opensh_sim::crew::Compartment>,
) -> Option<u32> {
    p.damage.as_ref()?;
    if target.is_some() && !has_repair_team(p) {
        return Some(504);
    }
    if target.is_some_and(|t| t.is_outside()) && !p.surfaced {
        return Some(109);
    }
    None
}

/// The mission orders page of a single mission (its briefing), by the mission's virtual
/// path; `None` for the built-in scenarios and missions without a briefing.
pub fn orders_for(vfs: &Vfs, lang: &str, mission: &str) -> Option<OrdersModel> {
    let norm = |p: &str| p.replace('\\', "/").to_ascii_lowercase();
    opensh_ui::missions::list_single_missions(vfs, lang)
        .into_iter()
        .find(|m| norm(&m.path) == norm(mission))
        .and_then(|m| orders_of_briefing(&m.briefing))
}

/// The orders page of a briefing text.
pub fn orders_of_briefing(briefing: &str) -> Option<OrdersModel> {
    (!briefing.trim().is_empty()).then(|| OrdersModel {
        briefing: briefing.to_string(),
        ..OrdersModel::default()
    })
}
