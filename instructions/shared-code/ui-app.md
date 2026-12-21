# Shared code: interface, application and game layers

Building blocks of `opensh-ui`, `opensh-app`, `opensh-fxdata`, `opensh-present`, `opensh-map`, `opensh-player`, `opensh-gamesound` and `opensh-hud` (layers 3 and 4; the game crate `opensh` has no row of its own: its rows sit under the lower crate they share with). Rules and the crate index: `README.md`.

### opensh-ui

| Need | Use | Crate |
|------|-----|-------|
| Original 2D screens: page lookup, canvas, placement, bitmap fonts, draw list, CPU 2D raster, hit-testing | `Ui`, `tree::UiTree`, `placement::PagePlacement`, `draw::DrawList`, `raster::rasterize`, `state::UiState`; on the GPU `gpu::GpuUi` (generic over `opensh_gfx::ui2d::UiBackend`, which the renderer implements) | `opensh-ui` |
| Interface item lookup by layout name (trimmed, case-insensitive; the only name compare): under a node, a direct child, across a screen's pages | `hud::find::{is_named, same_name (two names held as text), node, id, path, child, children, in_pages}`; screens use `ScreenCtx::{item_named, items_named, is_named}` | `opensh-ui` |
| Menu string as shown (first `;` alternative, trailing blanks trimmed); the first alternative of any `;` value | `Ui::menu_string`, `format::first_alternative` (never re-split `;` by hand) | `opensh-ui` |
| A line's width in a layout font; the pointer tooltip box (the layout's `Tool tip` group; front-end hotspots; a screen opts in with `Screen::cursor_tooltips`) | `Ui::text_width`, `Ui::cursor_tooltip`, `Ui::tooltip_font`, `tooltip::TipLook` | `opensh-ui` |
| Officer face pictures (`Off0<a><b>`: photo, portrait strip) | `assets::officer_face_stem` | `opensh-ui` |
| The file behind a layout material's path (items drawn opaque or in 4 bits per channel carry key prefixes: never `vfs.read(&mat.path)`) | `assets::material_file`; the blend and format rule `assets::mark_material_blends` | `opensh-ui` |
| Career pages' data for the interface (career starts, saved careers, dockyard, barracks, logs, importing a career saved in the stock data set's format); the interface never parses campaign files or saves itself | `opensh_ui::screens::career_desk::CareerDesk` (the game's `campaign::desk::GameDesk`, lists from `campaign::listing`) | `opensh-ui`, `opensh` |
| A list kept between frames and handed to each frame's model by pointer, with a revision to redo its layout only on change (HUD logs) | `opensh_ui::hud::SharedList` (`push`, `edit`, `revision`) | `opensh-ui` |
| Interface textures decoded ahead on all cores (a worker thread may decode, the store adds) (`documentation/ui/gpu-backend.md`, "Preloading the stations") | `Ui::{preload_paths, add_preloaded}`, `Hud::preload_paths`, `assets::decode_textures`, `TextureStore::{missing, add_decoded, load_many}` | `opensh-ui` |
| A page of our own on the options page (a list, a status line, button copies) | `screens::controls::{ListPage, add_list_page, enter_list_page, add_button_under_video}` (the Controls and Graphics pages) | `opensh-ui` |

### opensh-app

| Need | Use | Crate |
|------|-----|-------|
| Mouse-look drags: cursor hidden and held at the drag's start, raw motion turns the view, a click without travel stays a click (never grab the cursor by hand) | `drag_look::DragLook` (`press`, `raw_motion`, `cursor_moved`, `release`, `cancel`, `apply`) | `opensh-app` |
| Key bindings: the data's keyboard command files, chords with mouse flags, key names, the `keys.ini` overrides (read, written), the profile's pack keys | `keys::{file_commands, parse_binding, binding_name, read_overrides, write_overrides, aliases, Binding, Chord}` (`opensh_present::keymap` re-exports them and adds what each command does) | `opensh-app` |
| Background loading with one observer thread, newest request wins | `worker::{LoadWorker, Done}` (generic over the request key; the viewer's models and the game's museum models) | `opensh-app` |
| Logging setup in a binary | `logging::init_logging` | `opensh-app` |
| Open data roots and mod layers from flags / `OPENSH_DATA` / `OPENSH_MODS` | `data::{open_layers, try_open_layers, open_vfs, try_open_vfs}` | `opensh-app` |
| Per-set differences: data first, then detection from the data, then profile settings | `profile::{detect, choose, Profile, ProfileId, ProfileSettings, Resolved, Source}` (layering rule: `instructions/code-conventions.md`) | `opensh-app` |
| Write a screenshot (PNG/JPG) | `image_io::save_image` (the game's `headless::save_image` re-exports it) | `opensh-app` |
| The data's cloud map and foam frames, and its cloud textures, read without the renderer (a worker while it starts) | `clouds::load_map` → `CloudMaps::apply` (`Renderer::set_cloud_map`, `set_cloud_layers`), `foam::load` → `WakeFoam::apply` (→ `Renderer::set_wake_foam_frames`, `set_wake_foam_layers`); `clouds::apply`, `foam::apply` do both | `opensh-app` |
| Wave grids for the ocean pass: worker thread (window; prepares `OceanSet`s, shows two blended) or synchronous (stills), handed over once per (time, origin) | `sea::{SeaWorker, evaluate, SeaGrids, SeaUpload}` (`SeaGrids::sample_reference`/`height`, `displacement_reference`; the game's `sea.rs` re-exports it and adds the mission weather → sea state mapping) | `opensh-app` |
| Unit to render scene | `scene::load_unit_scene` | `opensh-app` |
| F1 controls panel | `help::draw_help` | `opensh-app` |
| Renderer options from flags | `options::renderer_options` | `opensh-app` |
| Terrain in a frame: ground textures of a date, streamed tiles → renderer with an upload cap and ancestor fallback | `coast::{terrain_look, TerrainStream, UploadCap, tile_desc, apply_events}` | `opensh-app` |
| Harbours and settlements from the library pieces; terrain heights for placing | `harbour::{HarbourKit, build, TerrainGround, BuildingRules}` | `opensh-app` |

### opensh-fxdata

| Need | Use | Crate |
|------|-----|-------|
| A TGA from the data as a renderer texture (sRGB or linear, logged when missing or bad) | `textures::load_tga` (`clouds`, `foam` and the viewer's wake frames use it) | `opensh-fxdata` |
| A unit's wake strip (`ShipWake` of its `.val`): time, start width, opacity speeds, height band, fades, foam layers and frames (in metres via `units::WAKE_DATA_UNIT`); the renderer's `HullStrip` | `wake_strip::read`, `wake_strip::read_unit` (hull `.val` and the `.eqp`'s tower), `wake_strip::from_scene`, `WakeData::hull_strip`, `lays_at`, `on_mast` | `opensh-fxdata` |
| A unit's spray generators (`FastParticleGenerator`s of its `.val` placed on the `.dat`'s nodes) and its bow's (the renderer's `BowSpray`) | `ship_spray::read`, `ship_spray::from_scenes`, `ship_spray::bow_spray`, `BowSpray::forward_of` | `opensh-fxdata` |
| A unit's hull damage marks (`VisualDamage` of its `.val`): textures, ranges by damage, a mark's radius and opacity at a damage | `visual_damage::read`, `VisualDamage::from_val`, `VisualDamage::look`, `visual_damage::load_texture` | `opensh-fxdata` |
| A sinking ship's data: hull halves, the debris library's kinds and the men in the water each kind puts out, the particle sprites | `sinking::{load_halves, break_z, debris_kinds, debris_models, debris_swimmers, data_sprites}` | `opensh-fxdata` |
| The propeller wash generator of the particle library for the renderer (`PropWash`; its textures are data sprites) | `prop_wash::{read, apply}` | `opensh-fxdata` |
| The weapons' data effects (charges, shells by bore, guns' fire) for the renderer and the trackers; a depth charge's bursts over time (data or our own) | `data_effects::{DataEffectSet, WeaponEffects, ChargeEffects}`, `charge_bursts::depth_charge_bursts` | `opensh-fxdata` |
| A particle-library generator's `LifeTime`; handing the simulation values from files it does not read (the burning oil's life) once per loaded scenario | `sinking::generator_life`; `opensh::session::hand_over_data` | `opensh-fxdata`; `opensh` |
| A unit model's hull extent (waterplane centre, length, beam, top, keel) and funnel outlets (the data's, else by node name), for the game and the viewer | `hull::{HullExtent, funnel_outlets, is_funnel_name}` | `opensh-fxdata` |

### opensh-present

| Need | Use | Crate |
|------|-----|-------|
| A class's strips by role (hull, tower awash, masts) and whether one is laid at a depth | `effects::ClassStrips::of`, `StripRule::lays_at` | `opensh-present` |
| What effects, cameras and clicks need of a unit model (bounds, funnels, UZO, the stations' eyes, click boxes, waterline masts); a pose as a render transform | `shape::{HullShape, pose_transform, uzo_bounds}` (re-exported by `opensh::world`) | `opensh-present` |

### opensh-map

| Need | Use | Crate |
|------|-----|-------|
| CPU 2D plotting (anti-aliased lines, circles, polygons, text) into an overlay image | `draw::Canvas` (the maps' chart canvas, the game's `map::draw`; the glyph walk is shared with the renderer's `overlay::OverlayCanvas` (`opensh_render::overlay::text_pixels`); the blends stay separate: the overlay's is f32, this canvas's is f64 with coverage and an early exit; `opensh-ui` `raster` is premultiplied linear) | `opensh-map` |
| Map plane ↔ latitude/longitude, map camera, scale bars, grid steps | `view::{MapFrame, MapCamera}` | `opensh-map` |

### opensh-player

| Need | Use | Crate |
|------|-----|-------|
| The player's actions and their simulation commands (keys, scripts, HUD), the attack-station and gun orders, the view modes and where each listens from | `controls::{Action, to_command, FireControl}`, `attack::AttackAction`, `guns::GunAction`, `view::{ViewMode, Vantage}` | `opensh-player` |

### opensh-hud

| Need | Use | Crate |
|------|-----|-------|
| What the interface reads of the camera (the view mode, position, angles, zoom) | `camera::CameraView` (the game's `opensh::view::View` implements it) | `opensh-hud` |
| The HUD model from a snapshot; the telegraph and engine order both ways; the weapons, attack, damage and target-card models; a store's place, a move command | `game_hud::{HudContext, model, telegraph_of, engine_order, weapons_model, attack_model, damage_model, target_card, store_place, move_command}`; the event log's lines `game_hud::LogLines`; the crew screen image `game_hud::crew_image` | `opensh-hud` |
| HUD clicks as orders (a HUD command → simulation commands and game operations; patrol requests; the orders text of a briefing; a repair team's refusal) | `game_hud::{ops, HudOp, GameOp, PatrolRequest, attack_command, orders_for, orders_of_briefing, officers_away, has_repair_team, repair_refusal}`; `officer_gate::{refusal, Refusal, Boat}` | `opensh-hud` |
| Stations and their cameras (a station by name or key, its scope and view mode, whether it is available now, the optic's radius, the camera aimed at the page area) | `game_hud::{parse_station, station_key, station_scope, station_view, station_available, available_station, station_of_view, optic_open, optic_radius_of, aim_camera, replaces_pages, on_deck}` | `opensh-hud` |
| The clock's text (UTC time, elapsed time) | `clock::{format_utc, format_elapsed}` | `opensh-hud` |
| Optics and the attack notepad (zoom levels, reticle, bearing scale, lock pick, the TDC panel with its actions) | `periscope`, `eyepiece`, `tdc_panel::AttackUi` | `opensh-hud` |
| The HUD's GPU layer (texture upload and preload, the image under the pages, the optic mask, the event camera on screen; the renderer is passed in as a parameter) | `game_hud::{GameHud, Under, EventCamHud}` (`game_hud/gpu.rs`) | `opensh-hud` |
| The event camera's logic and layout (which torpedo is followed, the shots, the impact shake, the window and icons) | `event_cam::{shake, shots, window}` (the game's `Scene3d::update_event_cam` renders the secondary view and fills `EventCamHud`) | `opensh-hud` |

### opensh-gamesound

| Need | Use | Crate |
|------|-----|-------|
| The data's officer strings by menu text id, the event log text; an asked report said even if just said; the officers' tube and damage reports from the player view | `messages::{Messages, id}`, `events::EventLog` (`report_asked`), `events::status_reports` | `opensh-gamesound` |
| What the game plays for an event, place, depth band; officers' voice lines for reports | `sound_map`, `speech::{Report, resolve, channel}`, `audio::GameAudio`; the queue and intercom `opensh_audio::speaker` | `opensh-gamesound` |
