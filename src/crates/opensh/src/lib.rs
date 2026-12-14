//! OpenSH game executable library: everything `main.rs` wires together to play the
//! vertical slice (`documentation/game/README.md`).
//!
//! The simulation (`opensh-sim`) runs on its own thread at 20 Hz × time compression and
//! publishes snapshots ([`sim_thread`], ADR 0010); the main thread renders the newest two
//! interpolated ([`interp`]), turns keys into orders ([`controls`]) and draws a text HUD
//! ([`hud`]). Headless runs ([`headless`]) step the same simulation directly from a scripted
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
//! | [`controls`] | Player actions → simulation commands, fire control, key list |
//! | [`script`] | The `--script` order syntax |
//! | [`interp`] | Pose interpolation between two snapshots |
//! | [`event_cam`] | The event camera: the torpedo picture-in-picture and torpedo icons |
//! | [`game_hud`] | The original's HUD and station pages bound to the game (the default) |
//! | [`hud`] | The interim text HUD and help drawn with the overlay canvas (`--overlay-hud`) |
//! | [`interior`] | The boat's rooms: the station's room and eye point, mouse look, the gauges from the boat |
//! | [`view`] | External, bridge, gun, periscope and UZO cameras (camera-relative `f64` origin) |
//! | [`bridge_pick`] | Clicking the tower's instruments in the bridge view (the UZO): pick by ray, the data's hover cursor |
//! | [`room_pick`] | Clicking the rooms' objects (maps, periscopes, officers, the next room, tube and radar switches): targets and tooltips from the data, pick by ray |
//! | [`station_eye`] | The bridge, deck gun and flak eyes from the boat model and the camera library |
//! | [`preload`] | What the stations show, loaded behind the mission's loading screen |
//! | [`periscope`] | Optics (zoom levels from the data), reticle, bearing scale, lock pick, stadimeter maths, optic mask |
//! | [`tdc_panel`] | Attack-station notepad, actions → TDC commands, the TDC panel with per-tube solutions |
//! | [`recognition_ui`] | Recognition manual: ship pages with silhouettes from the data |
//! | [`world`] | Unit models, hull shapes, propellers, placeholders, draw lists |
//! | [`land`] | Terrain tiles streamed around the eye, harbour areas built on a worker |
//! | [`effects`] | Wakes, torpedo tracks, bursts and funnel smoke from the simulation |
//! | [`sinking`] | Damaged, burning and sinking ships for the renderer (broken hulls, debris, oil) |
//! | [`hazards`] | The campaign's minefields and nets in a patrol; mines, nets, lifeboats and men in the water drawn |
//! | [`combat`] | Guns and aircraft: the sim's gun and air tables per publish, flashes, tracers, bursts, stores, crashes |
//! | [`guns_ui`] | The gun stations: orders, the gun page, gun messages |
//! | [`crew_ui`] | Crew and damage screen (F7) |
//! | [`sea`] | Sea state from the weather, wave grids (worker thread), cosmetic wave motion |
//! | [`seabed`] | The world relief as the simulation's sea floor; the officers' line for a contact |
//! | [`sky`] | Sun and sky from the mission date, time and place |
//! | [`map`] | Navigation map (F5) and attack map (F6); [`map::course`] the navigator, [`map::tools`] the plotting tools, [`map::view`] map geometry, [`map::terrain`] the chart, [`map::grid`] the naval grid and graticule, [`map::contacts`] the crew's contacts, [`map::style`] `Maps.cfg` and the map art, [`map::font`] the bitmap fonts, [`map::draw`] the 2D raster |
//! | [`campaign`] | Campaign patrol: the boat among the campaign's traffic at a place and date |
//! | [`memory`] | Memory reports: private bytes, the heap by subsystem (`memtrack` feature) |
//! | [`bench`] | Load benchmark (`--bench`): time marks of start-up and loads, scripted launches, saves and returns to the menu |
//! | [`perf`] | Performance overlay (Ctrl+Shift+F12, `--perf-overlay`) and CSV log (`--perf-log`): stage timers, frame statistics, GPU pass times |
//! | [`graphics`] | The Graphics page's options as renderer settings, vsync, frame cap, field of view |
//! | [`window`] | Window mode (winit): menus, loading screen, game |
//! | [`headless`] | Headless runs, screenshots and state dumps |

pub mod bench;
pub mod bridge_pick;
pub mod campaign;
pub mod cli;
pub mod combat;
pub mod config;
pub mod controls;
pub mod crew_ui;
pub mod debug_weather;
pub mod effects;
pub mod event_cam;
pub mod eyepiece;
pub mod game_hud;
pub mod graphics;
pub mod gun_hand;
pub mod guns_ui;
pub mod hazards;
pub mod headless;
pub mod hud;
pub mod hull_marks;
pub mod hydrophone;
pub mod interior;
pub mod interp;
pub mod keymap;
pub mod land;
pub mod launch;
pub mod loading;
pub mod map;
pub mod memory;
pub mod menu;
pub mod modes;
pub mod museum_world;
pub mod officer_gate;
pub mod perf;
pub mod periscope;
pub mod preload;
pub mod profile;
pub mod radar_page;
pub mod recognition_ui;
pub mod remote_cam;
pub mod room_pick;
pub mod saves;
pub mod script;
pub mod sea;
pub mod seabed;
pub mod session;
pub mod sim_thread;
pub mod sinking;
pub mod sky;
pub mod sonar_watch;
pub mod spotting;
pub mod station_eye;
pub mod tdc_panel;
pub mod text_ids;
pub mod view;
pub mod window;
pub mod world;
