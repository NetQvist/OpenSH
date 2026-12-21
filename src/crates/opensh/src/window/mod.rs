//! Window mode: the winit event loop on the main thread with three screens: the original's
//! menus ([`crate::menu`]), the loading screen ([`crate::loading`]) and the game. In the
//! game the simulation runs on its own thread ([`crate::sim_thread`]), frames are rendered
//! interpolated, and keyboard/mouse input turns into orders
//! (`crate::controls::CONTROLS` lists every key); Escape opens the menu over the paused
//! game (`documentation/game/front-end.md`, "Front end").
//!
//! The module's parts: `shell` (the window: menus, loading, saves), `Game` (one mission)
//! with its owned parts `SimLink` (`sim_link.rs`: the simulation thread and time),
//! `Scene3d` (`scene.rs`: the 3D world of a frame), `HudLayer` (`hud_layer.rs`,
//! `hud_ops.rs`: the HUD and its pages) and `Input` (`input.rs`, `keys.rs`: keys and
//! pointer); `frame.rs` draws a game frame, `stations.rs` switches stations,
//! `lifecycle.rs` starts, loads and ends a mission.

use std::path::PathBuf;
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use opensh_app::coast::UploadCap;
use opensh_ocean::SeaState;
use opensh_render::{DrawInstance, FrameDesc, Renderer, WindowSurface};
use opensh_sim::sensors::periscope::Scope;
use opensh_sim::{EngineOrder, Order, Snapshot, TdcCommand, UnitKind};
use opensh_ui::gpu::GpuUi;
use opensh_ui::hud::{HudCommand, OrdersModel, Station};
use opensh_ui::screens::frontend::MainMenu;
use opensh_ui::screens::{Action as UiAction, Screen};
use opensh_ui::settings::{RealismModel, Settings};
use opensh_ui::state::Key as UiKey;
use opensh_vfs::Vfs;
use winit::application::ApplicationHandler;
use winit::dpi::{PhysicalPosition, PhysicalSize};
use winit::event::{ElementState, KeyEvent, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::keyboard::{Key as WKey, KeyCode, NamedKey, PhysicalKey};
use winit::window::{Fullscreen, Window, WindowId};

use crate::cli::{Args, audio_options_over, audio_output, start_view};
use crate::controls::{Action, DEPTH_STEP, FireControl, FireSpec, Instruments, to_commands};
use crate::effects::{EffectsInput, EffectsTracker};
use crate::headless::renderer_options;
use crate::interp::Interpolator;
use crate::land::{Land, LandData};
use crate::map::{MapOutput, MapScreen, MapState};
use crate::menu::{FrontEnd, LoadingView};
use crate::sea::{self, SeaUpload, SeaWorker};
use crate::session::{Loaded, MissionInfo, load_from_args};
use crate::sim_thread::{SimControl, SimThread, level_at_least, step_compression};
use crate::sky::{MissionSky, mission_weather};
use crate::view::{View, ViewMode, cycle};
use crate::world::{DrawOptions, PropellerPhases, World};
use opensh_gamesound::audio::{AudioFrame, GameAudio, VOLUME_STEP};
use opensh_gamesound::events::EventLog;
use opensh_gamesound::messages::Messages;
use opensh_hud::crew_ui::{CrewAction, CrewScreen};
use opensh_hud::game_hud::{GameHud, GameOp, HudContext, HudOp, Under};
use opensh_hud::overlay_hud::{self as hud, HudInput};
use opensh_hud::periscope::OpticGeometry;
use opensh_hud::recognition_ui::RecognitionBook;
use opensh_hud::tdc_panel::{AttackAction, AttackContext, AttackUi, TargetPick, hit};

mod command_keys;
mod debug_weather;
mod frame;
mod go_back;
mod gun_hand;
mod hud_layer;
mod hud_ops;
mod hydrophone;
mod input;
mod keys;
mod lifecycle;
mod officer_keys;
pub(crate) mod scene;
mod sea_log;
mod shell;
mod sim_link;
mod stations;
mod unit_debug;

use hud_layer::HudLayer;
use input::Input;
#[cfg(test)]
use keys::key_action;
use keys::{gun_refusal, gun_station, periscope_key};
use scene::Scene3d;
pub use shell::run;
#[cfg(test)]
use shell::{Mode, Shell, german_voice};
use sim_link::SimLink;
use stations::StationTrail;

/// HUD refresh interval when nothing else changes it.
const HUD_INTERVAL: Duration = Duration::from_millis(100);
/// Speed settings cycled by `Insert` until the simulation publishes the torpedo's table.
const SPEED_SETTINGS: usize = 3;
/// Chart cell loading per map redraw (the rest loads on the next redraws).
const MAP_LOAD_BUDGET: Duration = Duration::from_millis(12);
/// Longest the loading screen waits for the land around the start (terrain tiles and
/// harbours); what is missing then streams in while playing.
const LAND_LOAD_TIMEOUT: Duration = Duration::from_secs(30);
/// Share of the loading bar for the land after the models (ours).
const LAND_SHARE: f32 = 0.1;
/// Wall time between two memory reports while a game runs (`crate::memory`).
const MEMORY_REPORT_INTERVAL: Duration = Duration::from_secs(60);
/// Wall time from the boat's loss to its debriefing page (*ours*: time to see it go).
const LOST_DEBRIEF_DELAY: Duration = Duration::from_secs(8);

struct Running {
    window: Arc<Window>,
    surface: WindowSurface,
    /// The data's mouse cursors (`shell/cursors.rs`).
    cursors: shell::cursors::CursorSet,
}

/// What a key in the game asks of the shell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum GameSignal {
    /// Nothing for the shell.
    None,
    /// Open the menu (Escape with nothing else to close).
    Menu,
    /// The mission's debriefing page over the paused game (the key table's `Final_page`).
    Debrief,
    /// A multiplayer battle's final page (`Net_Final_page`, `shell/net.rs`).
    NetFinal,
    /// A multiplayer battle's spectator page (`Net_Spectator_page`, `shell/net.rs`).
    NetSpectator,
    /// Save to the quick save (the `Quick_save` key; `lifecycle/autosave.rs`).
    QuickSave,
    /// Load the quick save (the `Quick_load` key).
    QuickLoad,
}

/// One mission being played: the simulation thread, its view and the 3D world.
struct Game {
    info: MissionInfo,
    /// The window size (kept by the shell).
    size: PhysicalSize<u32>,
    /// The simulation thread, the interpolated display clock and time compression.
    link: SimLink,
    /// The 3D world, land, sky, sea, effects and rooms.
    scene: Scene3d,
    /// The original HUD (or the text HUD) and its pages.
    hud: HudLayer,
    /// Keys and pointer.
    input: Input,
    /// Frame time statistics of the game frames (CPU time of `redraw`).
    frame_stats: FrameStats,
    log: EventLog,
    /// What the captain's log's own entries need in a mission without a career.
    mission_log: sea_log::MissionLog,
    fire: FireControl,
    view: View,
    /// Navigation and attack maps (F5, F6), the plotted course and its navigator.
    map: MapState,
    /// Attack stations: notepad, stadimeter, recognition manual.
    attack: AttackUi,
    /// Crew and damage screen (F7).
    crew: CrewScreen,
    last_frame: Option<Instant>,
    /// The camera mode of the last rendered frame: a change is a cut for the temporal
    /// history (`Renderer::reset_temporal`).
    last_view_mode: Option<crate::view::ViewMode>,
    /// The station shown and the one before (`Go_back_to_prev_cam`).
    stations: StationTrail,
    /// A career patrol's board (objectives, headquarters radio, the end of the patrol).
    board: Option<crate::campaign::career::BoardReader>,
    /// A single mission's radio (the campaign's world around it; a career patrol has its
    /// board).
    radio: Option<crate::campaign::mission_world::RadioReader>,
    /// The career patrol ended (the shell then shows the report).
    patrol_end: Option<crate::campaign::career::PatrolEnd>,
    /// The mission's debriefing as last published (missions with a script).
    mission: Option<Arc<opensh_sim::mission::debrief::Debriefing>>,
    /// An enemy had the boat detected at the last publish: leaving now is a surrender.
    detected: bool,
    /// When the boat's loss was first seen (the debriefing opens [`LOST_DEBRIEF_DELAY`]
    /// later); `Some` also once the page has opened.
    lost_seen: Option<(Instant, bool)>,
    /// What damaged the boat last: the results page's line on its loss (`crate::loss`).
    loss: crate::loss::LossWatch,
    /// The game is drawn behind the boat-lost results page: no HUD, the ship camera
    /// circling the wreck (`crate::loss`).
    behind_page: bool,
    /// The contact dialog: contacts asked about, default answers (`crate::spotting`).
    spotting: crate::spotting::Spotting,
    /// The sound man's standing order (follow a contact or sweep; `crate::sonar_watch`).
    sonar: crate::sonar_watch::SonarWatch,
    /// The sound station: the dial, the knob and the notepad (`crate::hydrophone`).
    hydrophone: crate::hydrophone::HydrophoneStation,
    /// The player's hand on a gun at the gun stations (`crate::gun_hand`).
    gun_hand: crate::gun_hand::GunHand,
    /// Memory reports while the game runs (`crate::memory`).
    memory: crate::memory::Periodic,
    /// The debug panel of weather and time (`--debug`, Ctrl+F9; `crate::debug_weather`).
    debug: crate::debug_weather::DebugPanel,
    /// The units' debug views: labels, list, map reveal (`crate::unit_debug`).
    unit_debug: crate::unit_debug::UnitDebugState,
    /// The labels placed for the last frame's camera (`window/unit_debug.rs`).
    unit_labels: Option<unit_debug::LabelFrame>,
    /// The last gramophone order with its number, handed to the sound every frame
    /// (`opensh_gamesound::gramophone`).
    gramophone: (u32, Option<opensh_gamesound::gramophone::GramophoneOrder>),
    /// When the game writes its autosaves (`lifecycle/autosave.rs`).
    autosave: lifecycle::AutosaveWatch,
}

/// Game frame times for the exit report: the latest [`FrameStats::WINDOW`] frames.
#[derive(Debug, Default)]
struct FrameStats {
    /// CPU time of each game frame (`Game::redraw`, presentation included), ms; a ring
    /// that overwrites the oldest once full.
    times: Vec<f32>,
    /// Where the next value goes once the ring is full.
    next: usize,
}

impl FrameStats {
    /// Frames kept (about 18 minutes at 60 frames per second).
    const WINDOW: usize = 65_536;

    /// Adds one frame's time (ms), dropping the oldest when the window is full.
    fn record(&mut self, ms: f32) {
        if self.times.len() < Self::WINDOW {
            self.times.push(ms);
        } else {
            self.times[self.next] = ms;
            self.next = (self.next + 1) % Self::WINDOW;
        }
    }

    fn report(&self, size: PhysicalSize<u32>) {
        if self.times.is_empty() {
            return;
        }
        let mut t = self.times.clone();
        t.sort_by(f32::total_cmp);
        let mean = t.iter().sum::<f32>() / t.len() as f32;
        let p95 = t[(t.len() * 95 / 100).min(t.len() - 1)];
        tracing::info!(
            "frames: {} at {}x{}: mean {mean:.2} ms, median {:.2} ms, 95th percentile {p95:.2} ms, worst {:.2} ms",
            t.len(),
            size.width,
            size.height,
            t[t.len() / 2],
            t[t.len() - 1]
        );
    }
}

#[cfg(test)]
mod tests;

/// First and later opens of every station (`documentation/ui/gpu-backend.md`, "Preloading").
#[cfg(test)]
mod station_tests;
