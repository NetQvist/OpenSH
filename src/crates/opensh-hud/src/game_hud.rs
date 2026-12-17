//! The original's HUD and station pages bound to the game (`documentation/game/hud.md`,
//! "HUD"): the `opensh_ui::hud` model filled from the simulation snapshot each frame
//! ([`model`]) and the player's clicks turned into game actions ([`ops`]); the stations,
//! their cameras and the optic's opening ([`aim_camera`]); the HUD drawn on the GPU
//! ([`GameHud`], `gpu`).

use glam::Quat;
use opensh_render::{Camera, RgbaImage};
use opensh_sim::sensors::periscope::Scope;
use opensh_sim::snapshot::PlayerView;
use opensh_sim::tdc::Pistol;
use opensh_sim::{EngineOrder, Snapshot, TdcCommand, UnitKind};
use opensh_ui::hud::find::same_name;
use opensh_ui::hud::{
    AttackCommand, AttackModel, CompartmentModel, CrewModel, DamageCompartmentModel, DamageModel,
    DamageSystemModel, HudCommand, HudModel, LogLine, Officer, OrdersModel, PatternModel,
    RecognitionModel, SharedList, StadimeterModel, Station, TargetCard, TdcModel, TdcSetting,
    Telegraph, TubeLamp, TubeModel, ViewArea, WeaponsModel, WeaponsTube,
};
use opensh_ui::recognition::BookPage;
use opensh_ui::tree::Rect;
use opensh_vfs::Vfs;

use crate::camera::{CameraView, ViewMode};
use crate::tdc_panel::{AttackAction, AttackContext, AttackUi, TargetPick};
use opensh_core::units::MS_TO_KNOTS;
use opensh_gamesound::events::{EventLog, SupplyReport};
use opensh_player::controls::{Action, FireControl, FireSpec};
use opensh_sim::mission_info::MissionInfo;
use opensh_sim::orders::HARD_RUDDER_DEG;

mod log_lines;
pub use log_lines::LogLines;

mod crew_image;
mod gpu;
mod model;
mod ops;
mod stations;
pub use crew_image::*;
pub use gpu::{EventCamHud, GameHud, Under};
pub use model::*;
pub use ops::*;
pub use stations::*;

/// Log lines handed to the HUD (it shows the newest and scrolls back through these).
const LOG_LINES: usize = 40;
/// Sun elevation below which the optics and maps use the night lighting (degrees; civil
/// dusk, our choice).
pub const NIGHT_SUN_ELEVATION: f64 = -6.0;

/// Everything the HUD shows besides the snapshot.
#[derive(Debug, Clone, Copy)]
pub struct HudContext<'a> {
    /// Newest snapshot.
    pub snapshot: &'a Snapshot,
    /// Mission info (clock).
    pub info: &'a MissionInfo,
    /// The station shown.
    pub station: Station,
    /// Requested time compression.
    pub compression: u32,
    /// Achieved compression (simulated seconds per wall second).
    pub effective: f64,
    /// Paused.
    pub paused: bool,
    /// The camera (optic zoom).
    pub view: &'a dyn CameraView,
    /// Torpedo settings (the selected tube without a TDC).
    pub fire: &'a FireControl,
    /// Attack stations (identified ship, recognition manual).
    pub attack: &'a AttackUi,
    /// Message log (reports' wording, visibility).
    pub log: &'a EventLog,
    /// The message log's lines as the HUD shows them ([`LogLines`]).
    pub log_lines: &'a SharedList<LogLine>,
    /// Night lighting.
    pub night: bool,
    /// Chronometer stopwatch (seconds).
    pub chronometer: f32,
    /// Mission orders, if the mission has a briefing.
    pub orders: Option<&'a OrdersModel>,
    /// The original recognition manual's pages (`opensh_ui::recognition::load_book`).
    pub book: &'a [BookPage],
    /// The captain's log entries the player wrote.
    pub captains_log: &'a SharedList<String>,
    /// Radio messages, newest last.
    pub radio: &'a SharedList<LogLine>,
    /// The player's gun stations (the gun pages).
    pub guns: &'a [opensh_sim::guns::StationView],
    /// The attack map's scale bar (layout pixels, metres; `MapState::attack_scale_bar`).
    pub attack_scale: Option<(f64, f64)>,
    /// The TDC's target on the attack map (screen x, y, course in degrees;
    /// `MapState::attack_target_on_screen`).
    pub attack_target: Option<(f64, f64, f64)>,
}

/// A salvo preset as the knob's face shows it: the tubes in the data's order, in Roman
/// numerals ("I, III, II, IV"); empty for an empty position.
fn salvo_label(p: &opensh_sim::weapons::SalvoPreset) -> String {
    const ROMAN: [&str; 16] = [
        "I", "II", "III", "IV", "V", "VI", "VII", "VIII", "IX", "X", "XI", "XII", "XIII", "XIV",
        "XV", "XVI",
    ];
    p.tubes()
        .iter()
        .map(|&t| ROMAN[usize::from(t).min(15)])
        .collect::<Vec<_>>()
        .join(", ")
}

#[cfg(test)]
mod tests;
