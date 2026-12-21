//! OpenSH game executable library: everything `main.rs` wires together to play the
//! game (`documentation/game/README.md`).
//!
//! The simulation (`opensh-sim`) runs on its own thread at 20 Hz × time compression and
//! publishes snapshots ([`sim_thread`]); the main thread renders the newest two
//! interpolated ([`interp`]), turns keys into orders ([`controls`]) and draws the data's
//! stations and HUD (`opensh_hud::game_hud`, its GPU layer `GameHud` and the event camera `opensh_hud::event_cam`; the interim text HUD of `--overlay-hud` is `opensh_hud::overlay_hud`; what
//! they show is built in `opensh_hud`, whose modules (`periscope`, `tdc_panel`, `guns_ui`, `crew_ui`, ...) are used from there). Headless runs ([`headless`]) step the same simulation directly from a scripted
//! order list ([`script`]) for deterministic screenshots and state dumps.
//!
//! | Module | Content |
//! |--------|---------|
//! | [`cli`] | Command-line arguments |
//! | [`config`] | The user settings file |
//! | [`menu`] | The front end: the original's menus, mission launch, `--menu-script` |
//! | [`loading`] | The loading screen |
//! | [`modes`] | The academy's exam scoring and the museum's 3D view |
//! | [`museum_world`] | The museum mission's live scene under the museum's model |
//! | [`session`] | Data roots and mod layers, scenario loading, mission info, the scripted tick loop |
//! | [`profile`] | The data set's profile: time-compression limits, the optics from the camera library |
//! | [`sim_thread`] | The simulation thread: pacing, time compression, snapshots |
//! | [`controls`] | `opensh_player::controls` re-exported: player actions → simulation commands, fire control, key list |
//! | [`keymap`] | `opensh_present::keymap` re-exported: key bindings from the data set's keyboard command file |
//! | [`script`] | The `--script` order syntax |
//! | [`interp`] | Pose interpolation between two snapshots |
//! | [`remote_cam`] | The remote camera riding behind the player's weapons in flight |
//! | [`spotting`] | When the contact dialog opens and what its answers do |
//! | [`unit_debug`] | The units' debug views: labels, unit list, map reveal; their keys and settings |
//! | [`text_ids`] | `opensh_player::text_ids` re-exported: ids of the lines the game and the maps show (the data's, else our own) |
//! | [`interior`] | The boat's rooms: the station's room and eye point, mouse look, the gauges from the boat |
//! | [`view`] | External, bridge, gun, periscope and UZO cameras (camera-relative `f64` origin) |
//! | [`bridge_pick`] | Clicking the tower's instruments in the bridge view (the UZO): pick by ray, the data's hover cursor |
//! | [`room_pick`] | Clicking the rooms' objects (maps, periscopes, officers, the next room, tube and radar switches): targets and tooltips from the data, pick by ray |
//! | [`station_eye`] | `opensh_present::station_eye` re-exported: the bridge, deck gun and flak eyes from the boat model and the camera library |
//! | [`preload`] | What the stations show, loaded behind the mission's loading screen |
//! | [`hydrophone`] | The sound station: listening bearing, volume, notepad contact type |
//! | [`sonar_watch`] | The hydrophone operator's orders |
//! | [`world`] | Unit models, hull shapes, propellers, placeholders, draw lists |
//! | [`land`] | Terrain tiles streamed around the eye, harbour areas built on a worker |
//! | [`effects`] | `opensh_present::effects` re-exported: wakes, torpedo tracks, bursts and funnel smoke from the simulation |
//! | [`sinking`] | `opensh_present::sinking` re-exported: damaged, burning and sinking ships for the renderer (broken hulls, debris, oil) |
//! | [`hull_marks`] | `opensh_present::hull_marks` re-exported: hull damage marks where shells and torpedoes struck |
//! | [`launch`] | Torpedo launches: what is drawn while a torpedo leaves its tube |
//! | [`hazards`] | The campaign's minefields and nets in a patrol; mines, nets, lifeboats and men in the water drawn |
//! | [`combat`] | `opensh_present::combat` re-exported: guns and aircraft: the sim's gun and air tables per publish, flashes, tracers, bursts, stores, crashes |
//! | [`gun_hand`] | The player's hand on a gun: laying and firing it himself |
//! | [`sea`] | Sea state from the weather, wave grids (worker thread), cosmetic wave motion |
//! | [`seabed`] | The world relief as the simulation's sea floor; the officers' line for a contact |
//! | [`sky`] | Sun and sky from the mission date, time and place |
//! | [`debug_weather`] | The debug panel for weather and time (Ctrl+F9 with `--debug`) |
//! | [`hot_reload`] | The debug mode's hot reload of the data while paused: the watcher, the tables, the refusals |
//! | [`map`] | `opensh_map` re-exported: navigation map (F5) and attack map (F6); [`map::course`] the navigator, [`map::tools`] the plotting tools, [`map::view`] map geometry, [`map::terrain`] the chart, [`map::grid`] the naval grid and graticule, [`map::contacts`] the crew's contacts, [`map::style`] `Maps.cfg` and the map art, [`map::font`] the bitmap fonts, [`map::draw`] the 2D raster |
//! | [`campaign`] | Campaign patrol: the boat among the campaign's traffic at a place and date |
//! | [`saves`] | Patrol saves of the running game: save, load, the later saves a load discards |
//! | [`crash`] | Crash and freeze reports: the panic hook, the log ring, the frame watchdog, the emergency save |
//! | [`replay`] | Replays: recording the start and the orders, playback, the in-step check |
//! | [`net_game`] | Multiplayer: the session, the battle's start, lockstep on the simulation thread, results |
//! | [`loss`] | The boat lost: the results page's cause line, the camera circling the wreck |
//! | [`memory`] | Memory reports: private bytes, the heap by subsystem (`memtrack` feature) |
//! | [`mod@bench`] | Load benchmark (`--bench`): time marks of start-up and loads, scripted launches, saves and returns to the menu |
//! | [`perf`] | Performance overlay (Ctrl+Shift+F12, `--perf-overlay`) and CSV log (`--perf-log`): stage timers, frame statistics, GPU pass times |
//! | [`graphics`] | The Graphics page's options as renderer settings, vsync, frame cap, field of view |
//! | [`window`] | Window mode (winit): menus, loading screen, game |
//! | [`headless`] | Headless runs, screenshots and state dumps |
//! | [`trace`] | `--trace`: a headless run's typed trace (JSON Lines: header, unit samples, events) |
#![cfg_attr(test, allow(clippy::float_cmp))]

pub mod bench;
pub mod bridge_pick;
pub mod campaign;
pub mod cli;
pub use opensh_present::combat;
pub mod compression_watch;
pub mod config;
mod supply_cut;
pub use opensh_player::controls;
pub mod crash;
pub mod debug_weather;
pub mod dump;
pub use opensh_present::effects;
pub mod graphics;
pub mod gun_hand;
pub mod hazards;
pub mod headless;
pub mod hot_reload;
pub use opensh_present::hull_marks;
pub mod hydrophone;
pub mod interior;
pub mod interp;
pub use opensh_present::keymap;
pub mod land;
pub mod launch;
pub mod loading;
pub mod loss;
pub use opensh_map as map;
pub mod memory;
pub mod menu;
pub mod modes;
pub mod museum_world;
pub mod net_game;
pub mod perf;
pub mod preload;
pub mod profile;
pub mod quays;
pub mod remote_cam;
pub mod replay;
pub mod room_pick;
pub mod saves;
pub mod scenario_file;
pub mod script;
pub mod sea;
pub mod seabed;
pub mod session;
pub mod sim_thread;
pub use opensh_present::sinking;
pub mod sky;
pub mod sonar_watch;
pub mod spotting;
pub mod trace;
pub mod unit_debug;
pub use opensh_player::text_ids;
pub use opensh_present::station_eye;
pub mod view;
pub mod window;
pub mod world;
