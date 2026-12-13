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
//! | [`events`] | Event log text |
//! | [`event_cam`] | The event camera: the torpedo picture-in-picture and torpedo icons |
//! | [`messages`] | Officer message strings from the data |
//! | [`game_hud`] | The original's HUD and station pages bound to the game (the default) |
//! | [`hud`] | The interim text HUD and help drawn with the overlay canvas (`--overlay-hud`) |
//! | [`interior`] | The boat's rooms: the station's room and eye point, mouse look, the gauges from the boat |
//! | [`view`] | External, bridge, gun, periscope and UZO cameras (camera-relative `f64` origin) |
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
//! | [`map`] | Navigation map (F5) and attack map (F6); [`map_course`] the navigator, [`map_tools`] the plotting tools, [`map_view`] map geometry, [`map_terrain`] the chart, [`map_grid`] the naval grid and graticule, [`map_contacts`] the crew's contacts, [`map_style`] `Maps.cfg` and the map art, [`map_font`] the bitmap fonts, [`map_draw`] the 2D raster |
//! | [`campaign`] | Campaign patrol: the boat among the campaign's traffic at a place and date |
//! | [`audio`] | Sound: output, listener, unit loops, event one-shots, beds, creaks, voice lines, music; [`sound_map`] what plays when, [`unit_sounds`] a model's sound sources, [`speech`] the crew's reports as text and voice, [`music`] the music situation |
//! | [`memory`] | Memory reports: private bytes, the heap by subsystem (`memtrack` feature) |
//! | [`perf`] | Performance overlay (Ctrl+Shift+F12, `--perf-overlay`) and CSV log (`--perf-log`): stage timers, frame statistics, GPU pass times |
//! | [`window`] | Window mode (winit): menus, loading screen, game |
//! | [`headless`] | Headless runs, screenshots and state dumps |

pub mod audio;
pub mod campaign;
pub mod cli;
pub mod combat;
pub mod config;
pub mod controls;
pub mod crew_ui;
pub mod effects;
pub mod event_cam;
pub mod events;
pub mod eyepiece;
pub mod game_hud;
pub mod guns_ui;
pub mod hazards;
pub mod headless;
pub mod hud;
pub mod interior;
pub mod interp;
pub mod keymap;
pub mod land;
pub mod launch;
pub mod loading;
pub mod map;
pub mod map_contacts;
pub mod map_course;
pub mod map_draw;
pub mod map_font;
pub mod map_grid;
pub mod map_style;
pub mod map_terrain;
pub mod map_tools;
pub mod map_view;
pub mod memory;
pub mod menu;
pub mod messages;
pub mod modes;
pub mod museum_world;
pub mod music;
pub mod perf;
pub mod periscope;
pub mod preload;
pub mod profile;
pub mod radar_page;
pub mod recognition_ui;
pub mod saves;
pub mod script;
pub mod sea;
pub mod seabed;
pub mod session;
pub mod sim_thread;
pub mod sinking;
pub mod sky;
pub mod sound_map;
pub mod speech;
pub mod spotting;
pub mod station_eye;
pub mod tdc_panel;
pub mod unit_sounds;
pub mod view;
pub mod window;
pub mod world;
