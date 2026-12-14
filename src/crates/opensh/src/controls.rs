//! Player actions and how they become simulation [`Command`]s.
//!
//! Keyboard input (window mode) and the `--script` syntax (headless) both produce
//! [`Action`]s; [`to_command`] turns one into a command using what the player's instruments
//! show (the newest snapshot), the [`FireControl`] settings and the view bearing. The key
//! list follows the original's default keys where they exist (`notes/manual/controls.md`);
//! deviations are listed in `documentation/game/README.md`.

use std::f64::consts::TAU;

use opensh_sim::sensors::periscope::Scope;
use opensh_sim::sensors::radar::{RadarCommand, RadarMode};
use opensh_sim::snapshot::PlayerView;
use opensh_sim::{Command, EngineOrder, TdcCommand};

/// Telegraph positions from emergency astern to flank.
pub const TELEGRAPH_STEPS: [EngineOrder; 10] = [
    EngineOrder::EmergencyAstern,
    EngineOrder::FullAstern,
    EngineOrder::HalfAstern,
    EngineOrder::SlowAstern,
    EngineOrder::Stop,
    EngineOrder::Slow,
    EngineOrder::OneThird,
    EngineOrder::Standard,
    EngineOrder::Full,
    EngineOrder::Flank,
];

/// Depth change of one "deeper"/"shallower" step in metres.
pub const DEPTH_STEP: f64 = 10.0;
/// One periscope step (Page Up / Page Down) as a share of the travel. The original raises
/// one step or the whole way (`Commands_en.cfg` `Rise_periscope`, `Rise_whole_periscope`);
/// the step's size is a guess.
pub const PERISCOPE_STEP: f64 = 0.25;

/// Torpedo running depth limits in metres.
pub const TORPEDO_DEPTH_RANGE: (f64, f64) = (1.0, 25.0);

/// What the player can order the boat to do.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Action {
    /// Set the telegraph.
    Telegraph(EngineOrder),
    /// Move the telegraph `n` steps (positive = ahead).
    TelegraphStep(i32),
    /// Hold the rudder at an angle in degrees (positive = starboard, 0 = amidships).
    Rudder(f64),
    /// Steer to a compass course in degrees.
    Course(f64),
    /// Change the ordered course (or the heading, if none) by degrees (positive = right).
    CourseStep(f64),
    /// Steer to the view's compass bearing (the data's `Heading_to_view`).
    CourseToView,
    /// Go to a keel depth in metres.
    Depth(f64),
    /// Change the ordered depth by metres (positive = deeper).
    DepthStep(f64),
    /// Hold the current depth.
    MaintainDepth,
    /// Surface.
    Surface,
    /// Periscope depth.
    PeriscopeDepth,
    /// Crash dive.
    CrashDive,
    /// Blow ballast (emergency surface).
    BlowBallast,
    /// Fire a torpedo.
    Fire(FireSpec),
    /// Toggle silent running (`Some`: rig or secure explicitly).
    SilentRunning(Option<bool>),
    /// One active sonar ping along the view bearing (boats with a sonar; the simulation
    /// ignores it otherwise).
    SonarPing,
    /// Radar on (`Some(true)`), off, or toggled (`None`); boats without a radar ignore it.
    Radar(Option<bool>),
    /// Radar: rotate all round (the sweep) or rest the beam on the view bearing (focus);
    /// the data's `Radar_toggle_sweep_focus`.
    RadarFocus(bool),
    /// Radar: sweep if resting on a bearing, else rest the beam where it points (the data's
    /// `Radar_toggle_sweep_focus`, the radio room's switch).
    RadarFocusToggle,
    /// Radar: rest the beam this many radians clockwise of where it rests or points (the
    /// radio room's `Radar_rotate_left` / `_right` buttons; one click one step).
    RadarTurn(f64),
    /// Open or close a tube's outer door by its present order (the close-ups' tube switches,
    /// `Toggle_open_close_torpedo_tube` with the tube as its `Param`).
    TubeDoorToggle(u8),
    /// Launch a sonar decoy (the data's `Deploy_decoys`, Ctrl+J).
    LaunchDecoy,
    /// A crew order (F7 screen).
    Crew(opensh_sim::crew::CrewCommand),
    /// An attack-station action (notepad, lock, TDC, recognition manual); applied by
    /// [`crate::tdc_panel::AttackUi::apply`], not by [`to_command`].
    Attack(crate::tdc_panel::AttackAction),
    /// Hold an exact speed in knots (the HUD's speed dial).
    Speed(f64),
    /// Raise (true) or lower the snorkel; `None` toggles.
    Snorkel(Option<bool>),
    /// Move a periscope by `step` of its travel from its ordered height (±1: all the way,
    /// [`PERISCOPE_STEP`]: one step; Page Up / Page Down, the HUD lever).
    Periscope {
        /// Which periscope.
        scope: Scope,
        /// Share of the travel (positive = up).
        step: f64,
    },
    /// Stop a periscope where it is (`Commands_en.cfg` `Stop_periscope`): the order
    /// becomes its present height.
    PeriscopeStop(Scope),
    /// A TDC dial or switch set directly (the attack map's TDC page).
    Tdc(TdcCommand),
    /// The TDC's target bearing relative to the bow in degrees (the TDC page's bearing
    /// dial); hand-set, so the optic input is switched off.
    TdcRelativeBearing(f64),
    /// A gun order; resolved against the gun stations and contacts by
    /// [`crate::guns_ui::command`], not by [`to_command`].
    Gun(crate::guns_ui::GunAction),
    /// A weapons-page order: the "Auto Loading" switch, moving a torpedo.
    Weapons(opensh_sim::weapons::WeaponsCommand),
    /// The TDC's auto update on (`Some(true)`), off, or toggled (`None`; the data's
    /// `Toggle_TDC_autoupdate`, the TDC page's switch).
    TdcAutoUpdate(Option<bool>),
    /// Raise (true) or take in a deck fitting: the radio aerial, the hatches, the flag,
    /// the crew on deck (the packs' officer keys; `opensh_sim::fittings`).
    Fitting(opensh_sim::fittings::Fitting, bool),
}

/// One click of the radio room's radar rotate buttons (radians; *ours*: the original's
/// buttons are not observed).
pub const RADAR_TURN_STEP: f64 = std::f64::consts::PI / 18.0;

/// A fire order; unset fields come from the [`FireControl`] and the view.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct FireSpec {
    /// Tube index (0-based); default: the selected tube.
    pub tube: Option<u8>,
    /// Torpedo course in compass degrees; default: the view bearing.
    pub bearing_deg: Option<f64>,
    /// Running depth in metres; default: the fire control setting.
    pub depth: Option<f64>,
    /// Speed setting index; default: the fire control setting.
    pub speed: Option<u8>,
}

/// Torpedo settings the player chooses before firing.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FireControl {
    /// Selected tube (0-based).
    pub tube: u8,
    /// Running depth in metres.
    pub depth: f64,
    /// Speed setting index.
    pub speed: u8,
}

impl Default for FireControl {
    fn default() -> Self {
        Self {
            tube: 0,
            depth: 3.0,
            speed: 0,
        }
    }
}

impl FireControl {
    /// Selects the next tube of `count` (wraps).
    pub fn next_tube(&mut self, count: usize) {
        self.tube = if count == 0 {
            0
        } else {
            ((self.tube as usize + 1) % count) as u8
        };
    }

    /// Selects the next tube after the current one (wraps) among the tubes whose stern
    /// flag (`sterns[i]`) matches `only` (`None`: every tube; `Some(false)`: bow tubes,
    /// `Some(true)`: stern tubes). The original's `Y`, Shift+`Y`, Ctrl+`Y`
    /// (`Cycle_torp_tube`, `Cycle_fore_torp_tube`, `Cycle_aft_torp_tube`). Unchanged when no
    /// tube matches.
    pub fn cycle_tube(&mut self, sterns: &[bool], only: Option<bool>) {
        let n = sterns.len();
        if let Some(t) = (1..=n)
            .map(|k| (self.tube as usize + k) % n)
            .find(|&i| only.is_none_or(|s| sterns[i] == s))
        {
            self.tube = t as u8;
        }
    }

    /// Changes the running depth by `delta` metres (clamped).
    pub fn change_depth(&mut self, delta: f64) {
        self.depth = (self.depth + delta).clamp(TORPEDO_DEPTH_RANGE.0, TORPEDO_DEPTH_RANGE.1);
    }

    /// Cycles the speed setting through `count` settings (at least 1).
    pub fn next_speed(&mut self, count: usize) {
        self.speed = ((self.speed as usize + 1) % count.max(1)) as u8;
    }
}

/// What a command is relative to: the player's boat as the instruments show it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Instruments<'a> {
    /// The player's helm and tubes.
    pub player: &'a PlayerView,
    /// Current heading (compass radians).
    pub heading: f64,
    /// Current keel depth in metres.
    pub depth: f64,
    /// The boat's periscope depth (keel depth, metres).
    pub periscope_depth: f64,
    /// Compass bearing of the view (radians), the default torpedo course.
    pub view_bearing: f64,
}

/// Normalises a compass angle to `0..2π`.
pub fn wrap_bearing(radians: f64) -> f64 {
    radians.rem_euclid(TAU)
}

/// The telegraph `steps` positions from `current` (clamped at the ends).
pub fn step_telegraph(current: EngineOrder, steps: i32) -> EngineOrder {
    let i = TELEGRAPH_STEPS
        .iter()
        .position(|&t| t == current)
        .unwrap_or(3) as i32;
    TELEGRAPH_STEPS[(i + steps).clamp(0, TELEGRAPH_STEPS.len() as i32 - 1) as usize]
}

/// The command for `action`, or `None` when it has no effect.
pub fn to_command(action: Action, at: &Instruments<'_>, fire: &FireControl) -> Option<Command> {
    let ordered_depth = at.player.ordered_depth;
    Some(match action {
        Action::Telegraph(t) => Command::Telegraph(t),
        Action::TelegraphStep(n) => Command::Telegraph(step_telegraph(at.player.telegraph, n)),
        Action::Rudder(deg) => Command::Rudder(
            deg.clamp(
                -opensh_sim::orders::HARD_RUDDER_DEG,
                opensh_sim::orders::HARD_RUDDER_DEG,
            )
            .to_radians(),
        ),
        Action::Course(deg) => Command::Course(wrap_bearing(deg.to_radians())),
        Action::CourseToView => Command::Course(wrap_bearing(at.view_bearing)),
        Action::CourseStep(deg) => {
            let base = at.player.ordered_course.unwrap_or(at.heading);
            Command::Course(wrap_bearing(base + deg.to_radians()))
        }
        Action::Depth(m) => Command::Depth(m.max(0.0)),
        Action::DepthStep(m) => Command::Depth((ordered_depth + m).max(0.0)),
        Action::MaintainDepth => Command::Depth(at.depth.max(0.0)),
        Action::Surface => Command::Depth(0.0),
        Action::PeriscopeDepth => Command::Depth(at.periscope_depth),
        Action::CrashDive => Command::CrashDive,
        Action::BlowBallast => Command::BlowBallast,
        Action::Fire(spec) => {
            let tube = spec.tube.unwrap_or(fire.tube);
            if !at.player.tubes.is_empty() && tube as usize >= at.player.tubes.len() {
                return None;
            }
            Command::Fire {
                tube,
                course: spec
                    .bearing_deg
                    .map_or(at.view_bearing, |d| wrap_bearing(d.to_radians())),
                depth: spec
                    .depth
                    .unwrap_or(fire.depth)
                    .clamp(TORPEDO_DEPTH_RANGE.0, TORPEDO_DEPTH_RANGE.1),
                speed_setting: spec.speed.unwrap_or(fire.speed),
            }
        }
        Action::SilentRunning(set) => {
            Command::SilentRunning(set.unwrap_or(!at.player.silent_running))
        }
        Action::SonarPing => Command::SonarPing {
            bearing: at.view_bearing,
        },
        Action::Radar(set) => {
            let on = at.player.radar.as_ref().is_some_and(|r| r.on);
            Command::Radar(RadarCommand::Power(set.unwrap_or(!on)))
        }
        Action::RadarFocus(true) => Command::Radar(RadarCommand::Focus {
            bearing: wrap_bearing(at.view_bearing - at.heading),
        }),
        Action::RadarFocus(false) => Command::Radar(RadarCommand::Sweep),
        Action::RadarFocusToggle => {
            let radar = at.player.radar.as_ref()?;
            match radar.mode {
                RadarMode::Sweep => Command::Radar(RadarCommand::Focus {
                    bearing: wrap_bearing(radar.beam),
                }),
                RadarMode::Focus { .. } => Command::Radar(RadarCommand::Sweep),
            }
        }
        Action::RadarTurn(step) => {
            let radar = at.player.radar.as_ref()?;
            let from = match radar.mode {
                RadarMode::Focus { bearing } => bearing,
                RadarMode::Sweep => radar.beam,
            };
            Command::Radar(RadarCommand::Focus {
                bearing: wrap_bearing(from + step),
            })
        }
        Action::TubeDoorToggle(tube) => {
            let t = at.player.tubes.get(usize::from(tube))?;
            Command::Weapons(opensh_sim::weapons::WeaponsCommand::TubeDoor {
                tube,
                open: !t.door_open,
            })
        }
        Action::LaunchDecoy => Command::LaunchDecoy,
        Action::Crew(c) => Command::Crew(c),
        Action::Speed(knots) => Command::Speed(knots / crate::session::MS_TO_KNOTS),
        Action::Snorkel(set) => Command::Snorkel(set.unwrap_or(!at.player.snorkel_ordered)),
        Action::Periscope { scope, step } => Command::Periscope {
            scope,
            extension: (at.player.periscopes[scope.index()].ordered + step).clamp(0.0, 1.0),
        },
        Action::PeriscopeStop(scope) => Command::Periscope {
            scope,
            extension: at.player.periscopes[scope.index()].extension,
        },
        Action::Tdc(c) => Command::Tdc(c),
        Action::TdcAutoUpdate(set) => {
            let on = at.player.tdc.as_ref().is_some_and(|t| t.tdc.auto_update);
            Command::Tdc(TdcCommand::AutoUpdate(set.unwrap_or(!on)))
        }
        Action::Fitting(fitting, up) => Command::Fitting { fitting, up },
        Action::Weapons(c) => Command::Weapons(c),
        Action::TdcRelativeBearing(deg) => Command::Tdc(TdcCommand::Bearing(wrap_bearing(
            at.heading + deg.to_radians(),
        ))),
        Action::Attack(_) | Action::Gun(_) => return None,
    })
}

/// The commands of an action: [`to_command`]'s, except that a hand-set TDC bearing first
/// switches the optic input off (else the optic would overwrite it).
pub fn to_commands(action: Action, at: &Instruments<'_>, fire: &FireControl) -> Vec<Command> {
    let mut out = Vec::new();
    if matches!(action, Action::TdcRelativeBearing(_)) {
        out.push(Command::Tdc(TdcCommand::OpticInput(false)));
    }
    out.extend(to_command(action, at, fire));
    out
}

/// The TDC orders of a plain fire key press: the fire control's tube, depth and speed
/// setting, the view bearing as the optic input (unless the TDC is locked on a contact,
/// which then gives the bearing), then fire along the TDC's solution. Empty if the boat
/// has no TDC.
pub fn tdc_fire_commands(at: &Instruments<'_>, fire: &FireControl) -> Vec<Command> {
    let Some(tdc) = at.player.tdc.as_ref() else {
        return Vec::new();
    };
    let mut commands = vec![
        Command::Tdc(TdcCommand::Tube(fire.tube)),
        Command::Tdc(TdcCommand::Depth(fire.depth)),
        Command::Tdc(TdcCommand::SpeedSetting(fire.speed)),
    ];
    if tdc.tdc.lock.is_none() {
        commands.push(Command::Tdc(TdcCommand::Bearing(at.view_bearing)));
    }
    commands.push(Command::Tdc(TdcCommand::Fire));
    commands
}

/// The TDC orders of a fire order without a set course (the fire key, the script's `fire
/// [tube] [depth=] [speed=]`): [`tdc_fire_commands`] with the order's tube, depth and speed
/// over the fire control's. `None` when the order sets a course (`bearing=`: fired straight
/// on it, bypassing the TDC) or the boat has no TDC.
pub fn fire_through_tdc(
    spec: &FireSpec,
    at: &Instruments<'_>,
    fire: &FireControl,
) -> Option<Vec<Command>> {
    if spec.bearing_deg.is_some() || at.player.tdc.is_none() {
        return None;
    }
    let fc = FireControl {
        tube: spec.tube.unwrap_or(fire.tube),
        depth: spec
            .depth
            .unwrap_or(fire.depth)
            .clamp(TORPEDO_DEPTH_RANGE.0, TORPEDO_DEPTH_RANGE.1),
        speed: spec.speed.unwrap_or(fire.speed),
    };
    Some(tdc_fire_commands(at, &fc))
}

/// Short telegraph name for the HUD.
pub fn telegraph_name(t: EngineOrder) -> &'static str {
    match t {
        EngineOrder::EmergencyAstern => "Emergency astern",
        EngineOrder::FullAstern => "Full astern",
        EngineOrder::HalfAstern => "Half astern",
        EngineOrder::SlowAstern => "Slow astern",
        EngineOrder::Stop => "All stop",
        EngineOrder::Slow => "Ahead slow",
        EngineOrder::OneThird => "Ahead 1/3",
        EngineOrder::Standard => "Ahead standard",
        EngineOrder::Full => "Ahead full",
        EngineOrder::Flank => "Ahead flank",
    }
}

/// Every control in window mode, shown by F1 (key, action). An empty key is a section title.
pub const CONTROLS: &[(&str, &str)] = &[
    ("", "Helm and engines"),
    ("` (or ~)", "all stop"),
    ("1 2 3 4 5", "ahead slow, 1/3, standard, full, flank"),
    (
        "6 7 8 9",
        "slow astern, half astern, full astern, emergency astern",
    ),
    ("Up / Down", "telegraph one step ahead / astern"),
    ("[ / ]", "hard to port / hard to starboard"),
    ("'", "rudder amidships"),
    (
        "Left / Right",
        "ordered course 10 deg port / starboard (Shift: 1 deg)",
    ),
    ("", "Depth"),
    ("S or E", "surface"),
    ("P", "periscope depth"),
    ("D / Shift+D", "10 m deeper / shallower"),
    ("A", "maintain current depth"),
    ("C", "crash dive"),
    ("", "Sensors and crew"),
    ("Z", "rig for / secure from silent running"),
    ("X", "raise / lower the snorkel (boats with one)"),
    (
        "PgUp / PgDn",
        "raise / lower the periscope one step (Ctrl: all the way; the observation periscope at its station)",
    ),
    ("Del", "stop the periscope where it is"),
    (
        "Shift+H",
        "sonar ping along the view bearing (boats with a sonar)",
    ),
    ("Shift+R", "radar on / off (boats with a radar)"),
    (
        "Ctrl+J",
        "deploy a sonar decoy (submerged, boats with a launcher)",
    ),
    (
        "F7",
        "crew and damage (Up/Down or click: select, Enter: man, Del: rest)",
    ),
    ("", "Torpedoes"),
    (
        "Enter",
        "fire along the TDC's solution (selected tube or salvo)",
    ),
    ("Y", "select the next tube"),
    ("Home / End", "torpedo running depth +1 m / -1 m"),
    ("Insert", "next torpedo speed setting"),
    (
        "L",
        "lock the TDC on the target in the crosshair (again: unlock)",
    ),
    (
        "N",
        "recognition manual (Left/Right: page, Space: identify)",
    ),
    (
        "Panel buttons",
        "notepad, stadimeter, clock, send, TDC dials, tubes",
    ),
    ("", "Guns (at the deck gun F10 / flak F11)"),
    (
        "Space",
        "engage the locked contact (else the one in view) and fire / hold fire",
    ),
    ("Shift+G", "man the gun / send the crew below"),
    ("V", "next ammunition"),
    ("Tab, wheel", "gun zoom (deck gun: its sight above 1x)"),
    (
        "F11 again; F / T / G",
        "next flak gun; the flak gun / A01 / A02 position",
    ),
    ("", "Views"),
    (
        "F2",
        "command room (no interior yet: camera around the focused unit)",
    ),
    (
        "F12",
        "free camera: arrows/numpad 8 2 4 6 move and turn, 7/1 or Home/End rise and sink, 9/3 tilt, Shift fast, Ctrl slow",
    ),
    (
        "F3 / O",
        "attack periscope 1.5x/6x / observation periscope 1x/4x",
    ),
    ("U", "UZO (bridge target optic, 7x; surfaced only)"),
    ("F4 / B", "bridge / bridge binoculars"),
    ("Left / Right", "in an optic: turn 1 deg (Shift: 10 deg)"),
    (
        "Tab",
        "zoom (periscope low / high power, bridge binoculars, the ship camera's steps)",
    ),
    (
        "= / -",
        "course to the view's bearing / look along the boat's heading",
    ),
    (", / .", "focus the previous / next unit (external camera)"),
    ("Left drag", "orbit / turn the view"),
    (
        "Mouse wheel",
        "orbit distance; in bridge/periscope and the ship camera: zoom",
    ),
    ("", "Maps"),
    ("F5 / F6", "navigation map / attack map (again: close)"),
    (
        "Left drag, wheel, Tab",
        "pan, zoom at the cursor, zoom steps",
    ),
    ("Left click", "use the tool (tool strip at the top right)"),
    (
        "Right click or Esc",
        "cancel the drawing, drop the tool, close",
    ),
    (
        "Ctrl+W",
        "plot course: click waypoints, the navigator follows",
    ),
    ("Ctrl+R", "return to the plotted course"),
    ("Ctrl+M / L / K", "mark / line (range, bearing) / circle"),
    ("Ctrl+P / T", "AOB protractor / timed speed (two fixes)"),
    (
        "Ctrl+E / Z / X",
        "eraser / remove the last / clear drawings",
    ),
    (
        "Ctrl+C / S",
        "centre on the boat / send the measurement to the TDC",
    ),
    ("", "Time"),
    (
        "Numpad + / -",
        "time compression up / down (above x32 on the F5 map only)",
    ),
    ("Backspace or Pause", "pause / resume"),
    ("", "Sound"),
    ("\\ or Numpad *", "sound off / on"),
    ("Shift+PgUp / PgDn", "master volume up / down"),
    ("", "Debug"),
    (
        "Shift+F12",
        "marker poles over submerged boats and torpedoes",
    ),
    ("", "General"),
    ("F1", "show / hide this list"),
    ("Esc", "close this list, quit"),
];

#[cfg(test)]
mod tests {
    use super::*;

    fn player() -> PlayerView {
        PlayerView {
            id: opensh_sim::UnitId(0),
            telegraph: EngineOrder::Stop,
            ordered_course: None,
            ordered_depth: 20.0,
            rudder: 0.0,
            tubes: Vec::new(),
            ..PlayerView::default()
        }
    }

    #[test]
    fn cycle_tube_selects_next_bow_or_stern() {
        // Four bow tubes and one stern tube.
        let sterns = [false, false, false, false, true];
        let mut f = FireControl::default();
        let seq: Vec<u8> = (0..6)
            .map(|_| {
                f.cycle_tube(&sterns, None);
                f.tube
            })
            .collect();
        assert_eq!(seq, vec![1, 2, 3, 4, 0, 1]);
        f.cycle_tube(&sterns, Some(true));
        assert_eq!(f.tube, 4, "Ctrl+Y: the stern tube");
        f.cycle_tube(&sterns, Some(true));
        assert_eq!(f.tube, 4, "only one stern tube");
        f.cycle_tube(&sterns, Some(false));
        assert_eq!(f.tube, 0, "Shift+Y: next bow tube, wrapping");
        f.cycle_tube(&[false; 4], Some(true));
        assert_eq!(f.tube, 0, "no stern tube: unchanged");
    }

    #[test]
    fn tdc_fire_sends_settings_bearing_then_fire() {
        use opensh_sim::tdc::{Tdc, TdcView};
        let view = |lock| TdcView {
            tdc: Tdc {
                lock,
                ..Tdc::default()
            },
            aob: 0.0,
            solution: None,
            torpedo_speed: None,
            salvo_presets: Default::default(),
        };
        let mut p = player();
        let fc = FireControl::default();
        let at = |p: &PlayerView| {
            tdc_fire_commands(
                &Instruments {
                    player: p,
                    heading: 0.0,
                    depth: 0.0,
                    periscope_depth: opensh_sim::orders::PERISCOPE_DEPTH,
                    view_bearing: 1.0,
                },
                &fc,
            )
        };
        assert!(at(&p).is_empty(), "no TDC, no orders");
        p.tdc = Some(view(None));
        let c = at(&p);
        assert_eq!(c.len(), 5);
        assert_eq!(c[3], Command::Tdc(TdcCommand::Bearing(1.0)));
        assert_eq!(c[4], Command::Tdc(TdcCommand::Fire));
        p.tdc = Some(view(Some(opensh_sim::UnitId(1))));
        assert!(
            !at(&p).contains(&Command::Tdc(TdcCommand::Bearing(1.0))),
            "lock aims"
        );
    }

    #[test]
    fn telegraph_steps_clamp() {
        assert_eq!(step_telegraph(EngineOrder::Stop, 1), EngineOrder::Slow);
        assert_eq!(step_telegraph(EngineOrder::Flank, 3), EngineOrder::Flank);
        assert_eq!(
            step_telegraph(EngineOrder::Slow, -9),
            EngineOrder::EmergencyAstern
        );
    }

    #[test]
    fn relative_orders_use_the_instruments() {
        let p = player();
        let at = Instruments {
            player: &p,
            heading: 350f64.to_radians(),
            depth: 18.0,
            periscope_depth: opensh_sim::orders::PERISCOPE_DEPTH,
            view_bearing: 1.0,
        };
        let fc = FireControl::default();
        let Some(Command::Course(c)) = to_command(Action::CourseStep(20.0), &at, &fc) else {
            panic!("course expected");
        };
        assert!((c.to_degrees() - 10.0).abs() < 1e-9);
        assert_eq!(
            to_command(Action::DepthStep(-30.0), &at, &fc),
            Some(Command::Depth(0.0))
        );
        assert_eq!(
            to_command(Action::MaintainDepth, &at, &fc),
            Some(Command::Depth(18.0))
        );
        assert_eq!(
            to_command(Action::Fire(FireSpec::default()), &at, &fc),
            Some(Command::Fire {
                tube: 0,
                course: 1.0,
                depth: 3.0,
                speed_setting: 0
            })
        );
    }

    #[test]
    fn the_room_switches_act_on_the_radar_and_the_tubes() {
        use opensh_sim::sensors::radar::RadarView;
        use opensh_sim::weapons::{TubeView, WeaponsCommand};
        let mut p = player();
        p.tubes = vec![
            TubeView::default(),
            TubeView {
                door_open: true,
                ..TubeView::default()
            },
        ];
        let fc = FireControl::default();
        let run = |p: &PlayerView, a: Action| {
            let at = Instruments {
                player: p,
                heading: 0.0,
                depth: 0.0,
                periscope_depth: opensh_sim::orders::PERISCOPE_DEPTH,
                view_bearing: 1.0,
            };
            to_command(a, &at, &fc)
        };
        let door = |tube, open| Some(Command::Weapons(WeaponsCommand::TubeDoor { tube, open }));
        assert_eq!(run(&p, Action::TubeDoorToggle(0)), door(0, true));
        assert_eq!(run(&p, Action::TubeDoorToggle(1)), door(1, false));
        assert_eq!(run(&p, Action::TubeDoorToggle(5)), None, "no such tube");
        // No radar: nothing.
        assert_eq!(run(&p, Action::RadarFocusToggle), None);
        p.radar = Some(RadarView {
            name: String::new(),
            on: true,
            working: true,
            beam: 0.5,
            beam_width: 0.1,
            mode: RadarMode::Sweep,
            max_range: 10_000.0,
            windows: Vec::new(),
            revolving: true,
            contacts: Vec::new(),
        });
        let focus = |bearing: f64| Some(Command::Radar(RadarCommand::Focus { bearing }));
        assert_eq!(run(&p, Action::RadarFocusToggle), focus(0.5));
        assert_eq!(run(&p, Action::RadarTurn(0.25)), focus(0.75));
        p.radar.as_mut().unwrap().mode = RadarMode::Focus { bearing: 2.0 };
        assert_eq!(
            run(&p, Action::RadarFocusToggle),
            Some(Command::Radar(RadarCommand::Sweep))
        );
        assert_eq!(run(&p, Action::RadarTurn(-0.5)), focus(1.5));
    }

    #[test]
    fn fire_control_cycles() {
        let mut fc = FireControl::default();
        fc.next_tube(4);
        fc.next_tube(4);
        assert_eq!(fc.tube, 2);
        fc.next_tube(0);
        assert_eq!(fc.tube, 0);
        fc.change_depth(-10.0);
        assert_eq!(fc.depth, TORPEDO_DEPTH_RANGE.0);
    }
}
