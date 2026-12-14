# Shared code: reuse before writing

Where the shared building blocks live. Load before adding a helper. **Keep this file
current**: add a row when a shared building block appears, change it when one moves.

## Reuse before writing
- Before adding a helper, search the workspace (`Grep` for the concept, read the crate's
  `lib.rs` docs and `documentation/architecture.md`) and this table. Extend the existing
  helper rather than writing a second one.
- Something needed by two crates moves down to the lowest layer that both may depend on
  (ADR 0006). Never copy code between crates; if a lower crate lacks it, add it there.

## Shared building blocks

| Need | Use | Crate |
|------|-----|-------|
| Bounds-checked little-endian reading, `FormatError` | `reader::Reader` (crate-private), `FormatError` | `opensh-formats` |
| cp1252 text (every data text file; never `from_utf8_lossy` or a byte-to-`char` map) | `text::decode_cp1252` | `opensh-formats` |
| Searching raw file bytes for a name (class names, set names; never a hand-rolled `windows()` scan) | `search::{find, contains, contains_ignore_case}` | `opensh-formats` |
| A scene file's node names only (no meshes, materials or controllers), for name lookups | `scene::Scene::parse_names` | `opensh-formats` |
| INI dialect, value parsing (`parse_bool/f64/i64`, `parse_f64_comma` for a decimal comma, `split_list`) | `ini` | `opensh-formats` |
| A section's value before any `;`, as a number, integer/float with a default, owned text | `ini::Section::{value, num, int_or, float_or, text}` | `opensh-formats` |
| Images | `tga::decode` → RGBA8 top-left | `opensh-formats` |
| 2D layout file, menu strings, colours `0xRRGGBBAA` | `menu::{MenuLayout, StringTable, Rgba}` | `opensh-formats` |
| Message and UI lines by id (the set's string over OpenSH's own table `strings/en_opensh.txt`, shown part before `;`, nothing when missing); never player-visible text in code | `lines::{LineTable, display_part, own_line, OWN_FIRST}`, loaded in a language by `opensh_assets::language::load_lines`; per crate `opensh_gamesound::messages::Messages`, `opensh_campaign::world::WorldTexts`, `opensh_ui::Ui::menu_string`; ids in `opensh::text_ids`, `opensh_ui::screens::own` | `opensh-formats` |
| A language's texts and what a set offers (never a hand-built `<lang>_menu.txt` path or `en`/`de` match): codes, menu table with English fallback, own lines, offered text/voice/keyboard languages, the data's defaults | `opensh_formats::language::{code, CODES, ENGLISH, menu_path}`; `opensh_assets::language::{load_menu_table, load_own, load_lines, text_language, text_languages, voice_languages, keyboard_languages, data_text_language, data_voice_language}` (`documentation/game/languages.md`) | `opensh-formats`, `opensh-assets` |
| Original 2D screens: page lookup, canvas, ADR 0008 placement, bitmap fonts, draw list, CPU 2D raster, hit-testing | `Ui`, `tree::UiTree`, `placement::PagePlacement`, `draw::DrawList`, `raster::rasterize`, `state::UiState` | `opensh-ui` |
| Interface item lookup by layout name (trimmed, case-insensitive; the only name compare): under a node, a direct child, across a screen's pages | `hud::find::{is_named, node, id, path, child, children, in_pages}`; screens use `ScreenCtx::{item_named, items_named, is_named}` (built on `find::in_pages`, no per-call `Vec`) | `opensh-ui` |
| Menu string as shown (first `;` alternative, trailing blanks trimmed); the first alternative of any `;` value | `Ui::menu_string`, `format::first_alternative` (never re-split `;` by hand) | `opensh-ui` |
| Officer face pictures (`Off0<a><b>`: photo, portrait strip) | `assets::officer_face_stem` | `opensh-ui` |
| Save files: header, upgrade steps, end marker, atomic write, fields with named errors (ADR 0021) | `opensh_save::{Schema, load, compose, write_atomic, SaveDoc, SaveProfile}`; kinds define their own save types (`opensh_campaign::save`) | `opensh-save` |
| Saving running state field by field (each subsystem its own section; how to add one: `documentation/saves.md`, "Saving a subsystem's state") | `opensh_save::{Persist, persist_struct!` (field modes `[option ..]`, `[vec ..]`, `[rows]`, `[if_saved]`)`, persist_enum!, persist_variants!` (enums with data)`, persist_newtype!}`, `persist::{save_slice, load_slice, save_option, load_option_with, load_vec_with}`; the simulation's sections and restore `opensh_sim::save::{save, restore, subsystems!, round_trip, differences, save_block}` | `opensh-save`, `opensh-sim` |
| Whether a death is the player's (the player's torpedo, shell or ram hit it; mission script and career kills alike) | `opensh_sim::credit::PlayerCredit` (`documentation/simulation/missions.md`, Credit) | `opensh-sim` |
| The player's boat fit (tower, guns, systems by `Basic.cfg` slot; the year's standard fit) that the career buys and the simulation and sensors read | `opensh_sim::fit::{BoatFit, Slot, GunPos}` (`opensh_campaign::refit` re-exports) | `opensh-sim` |
| The boat rules file `Basic.cfg` read and parsed in the simulation (one path, one reader); a torpedo class by name or type index, the library read once per catalogue | `opensh_sim::weapons::load::{BASIC_CFG, read_basic, find_torpedo_class}`, `UnitCatalog::torpedo_class` | `opensh-sim` |
| The boats' radar, warning-receiver and decoy sets by name, the `[EQUIP4..6]` purchase tables, fitting a boat from a `BoatFit` (fit ids → set names) | `opensh_sim::sensors::library::{ElectronicsLibrary, EquipmentTable, fit_unit, equip, refit}` (`documentation/simulation/sensors.md`, "Radar, warning receivers and decoys") | `opensh-sim` |
| Career pages' data for the interface (career starts, saved careers, dockyard, barracks, logs); the interface never parses campaign files or saves itself | `opensh_ui::screens::career_desk::CareerDesk` (the game's `campaign::desk::GameDesk`, lists from `campaign::listing`) | `opensh-ui`, `opensh` |
| A list kept between frames and handed to each frame's model by pointer, with a revision to redo its layout only on change (HUD logs) | `opensh_ui::hud::SharedList` (`push`, `edit`, `revision`) | `opensh-ui` |
| Container records, object ids | `container::{Container, Record, ObjectId}` | `opensh-formats` |
| File lookup, overlays, listing | `Vfs` | `opensh-vfs` |
| World positions, lat/long, mission coordinates, origin rebasing, distance/bearing | `coords::{WorldPos, GeoPos, LocalFrame}` (ADR 0014) | `opensh-core` |
| Angles: wrap to (−π, π] / [0, 2π), signed difference, bearing of a vector, heading → unit vector, horizontal length | `angle::{wrap_pi, wrap_pi_shifted, wrap_tau, angle_diff, bearing_of, heading_vector, horizontal, horizontal_hypot}` (`coords::bearing_vector` for degrees) | `opensh-core` |
| Knots, nautical miles | `units::{KNOT, KNOT_F32, MS_TO_KNOTS, NAUTICAL_MILE}` | `opensh-core` |
| Deterministic random building blocks (keep the exact mixing: results and saves depend on it) | `rng::{splitmix64, finalize, GOLDEN, unit_f64, xorshift64, xorshift64_star}` | `opensh-core` |
| The simulation's random draws: seed, tick, unit and a salt from a named stream (add a `Stream` variant for a new kind of draw, never an inline hex salt) | `rng::{unit_random, Stream, seed_key}` (crate-private) | `opensh-sim` |
| Units near a point or near each other in the simulation (any pairwise query: sensors, collisions, avoidance, hulls near minefields and nets; never a loop over every pair): a superset within a radius, then the caller's exact test; ids gathered in id order so results match the full loop | `broad::{SweepIndex, IdSet}` (crate-private; rebuilt per tick into a `scratch` buffer); `SimState::set_brute_force_pairs` runs every pair for comparison tests | `opensh-sim` |
| Gregorian dates ↔ day counts from 1970-01-01, days in a month | `calendar::{days_from_civil, civil_from_days, days_in_month, is_leap_year}` | `opensh-core` |
| Sun/moon position, moon phase, twilight from UTC and place | `astro::{UtcDateTime, sky_state, sun_events}`; `Horizontal::direction()` gives the engine-frame vector | `opensh-core` |
| Mission weather → render weather (fog visibility, clouds, rain/snow), effective visibility for sensors, moon and stars | `weather::{Weather::from_mission, Weather::effective_visibility_m, NightSky::new}`, `Renderer::{set_weather, set_night_sky}` | `opensh-render` |
| Sea surface: height, normal, velocity at a point; GPU wave grids | `WaveField`, `SurfaceSampler`, `FieldGrids` (one field from `(SeaState, seed)`) | `opensh-ocean` |
| Terrain heights, land mask, coastlines, sea regions | `TerrainDatabase`, `CellCache`, `TerrainCell::{height_at, coastlines}`, `SeaRegions` | `opensh-world` |
| Vector/matrix math | `glam` (no hand-written matrix code); world positions `DVec3`, local hot math `f32` SIMD types, no fast-math (ADR 0013) | workspace dep |
| Original → engine frame/units conversion | `frame::{point, direction, local_transform}` (ADR 0011) — nowhere else | `opensh-assets` |
| Controller bodies → typed values; a number whether float or integer (never `as_f32` alone, which drops integers) | `controllers::decode` (`PropertyTree::get("A.B")`, `Value::as_*`); `PropertyTree::number`, `Value::as_number` | `opensh-formats` |
| Bounding boxes | `bounds::Aabb` (still in the renderer; move to `opensh-core` when a lower crate needs it) | `opensh-render` |
| Camera, orbit, framing a box | `camera::{Camera, Orbit}` | `opensh-render` |
| Box against a view or shadow volume; projected size of a box | `cull::{Frustum, ViewCull}` (crate-private; `Frustum::from_matrix` for any clip volume with depth 0..w) | `opensh-render` |
| Keeping a moving eye inside a model's triangles (grid, sphere clearance, sliding) | `interior::RoomCollider` | `opensh-assets` |
| Renderer's per-frame copies refilled in place (flat lists, lists of entries with their own lists) | `refill::{copy_filtered, rebuild, refilled}` (crate-private); a frame's working lists in `renderer::prepare::FrameScratch` | `opensh-render` |
| Particle groups built each frame into lists kept between frames (start, fill, finish; empty groups dropped); the sea's height along a line read every few centimetres and interpolated | `effects::particles::ParticleGroups`, `effects::wake::SeaTrack` (crate-private) | `opensh-render` |
| The hull map: laid out on the CPU, built on the GPU; the CPU's exact reads of it without building it | `hullwater::{MapLayout, HullField}`, `pass::ocean::hull_map::HullMapBuilder` (crate-private; `hullwater::build_map` is the tests' CPU reference) | `opensh-render` |
| The simulation's per-tick buffers, refilled in place (not saved; a cloned state starts empty): a system `mem::take`s its buffers from the state, refills them, puts them back; one struct per system (`ai::AiScratch`, `asw::AswScratch`, `damage::HitScratch`, ...) | `scratch::{Scratch, refill}` (crate-private, `SimState::scratch`) | `opensh-sim` |
| Generational resource handles | `handle::{Handle<K>, Slots<K, V>}` (move to `opensh-core` later) | `opensh-render` |
| sRGB-correct mip chains | `mipmap::generate` | `opensh-render` |
| Test meshes | `primitives::{quad, cuboid, uv_sphere}` | `opensh-render` |
| Debug/tool text and panels over a frame | `overlay::OverlayCanvas` + `Renderer::set_overlay` | `opensh-render` |
| 2D interface on the GPU (textured quads, fills, side extension over the tonemapped frame); textures uploaded with level 0, mip chains made on the GPU when first drawn minified | `ui2d::{UiCommand, UiFrame}` + `Renderer::{add_ui_texture, add_ui_mips, write_ui_texture, set_ui}`; from a `DrawList` via `opensh_ui::gpu::GpuUi` (`upload_ids`, `add_mips`, `release_all`) | `opensh-render`, `opensh-ui` |
| Interface textures decoded ahead on all cores (a worker thread may decode, the store adds): the paths pages and fonts need, decode, add | `Ui::{preload_paths, add_preloaded}`, `Hud::preload_paths`, `assets::decode_textures`, `TextureStore::{missing, add_decoded, load_many}` (`documentation/ui/gpu-backend.md`, "Preloading the stations") | `opensh-ui` |
| Everything a mission's stations show loaded behind the loading screen (HUD pages, rooms, deck crews, pipeline variants) | `opensh::preload::{Preload, boat_stations}`, `Interiors::{prepare, add_prepared}`, `GameHud::{preload_paths, finish_preload}`, `Renderer::prepare_secondary_view` | `opensh`, `opensh-render` |
| CPU 2D plotting (anti-aliased lines, circles, polygons, text) into an overlay image | `map::draw::Canvas` (the game's chart canvas; `opensh-render` `overlay::OverlayCanvas` and `opensh-ui` `raster` are separate CPU blenders, to merge into one) | `opensh` |
| Map plane ↔ latitude/longitude, map camera, scale bars, grid steps | `map::view::{MapFrame, MapCamera}` | `opensh` |
| First-person camera | `camera::FlyCamera` (`from_orbit`/`to_orbit`) | `opensh-render` |
| Engine-neutral render input, screenshot image | `scene::SceneDesc`, `RgbaImage` | `opensh-render` |
| Sun/sky lighting, sky radiance, sun direction from degrees | `Lighting::daylight`, `sky::{radiance, sun_at, sun_direction}` (one atmosphere model; `atmosphere.wgsl` mirrors it) | `opensh-render` |
| Sea surface on screen (wave grids in, world-anchored); grid sets prepared off the render thread (written into mapped upload buffers, `ocean::set::Staging`) and blended on the GPU | `ocean::{OceanFrame, OceanSettings}` + `Renderer::set_ocean`; `ocean::{OceanSet, OceanBlend}` + `Renderer::set_ocean_blend` | `opensh-render` |
| Wakes, torpedo tracks, explosions, water columns, smoke and fire on screen | `effects::EffectsFrame` + `Renderer::set_effects` | `opensh-render` |
| Sun shadow quality | `shadow::ShadowSettings` (`Renderer::set_shadow_settings`) | `opensh-render` |
| Exposure (auto from a luminance histogram, or manual) | `exposure::ExposureSettings` (`Renderer::set_exposure_settings`, `reset_exposure`), `FrameDesc::delta_time` for adaptation | `opensh-render` |
| Glare around bright pixels | `bloom::BloomSettings` (`Renderer::set_bloom_settings`) | `opensh-render` |
| Display quality: FXAA, TAA, upscaling, motion blur, render scale, gamma, anisotropy (the compose pass); live MSAA; vertical sync and HDR output of a window | `graphics::{GraphicsSettings, VSync, PostAa, Upscaling}` (`Renderer::set_graphics`, `set_msaa_samples`, `msaa_supported`, `WindowSurface::{set_vsync_mode, set_hdr}`); the Graphics page's options as these `opensh::graphics` | `opensh-render`, `opensh` |
| Motion vectors and temporal history (anything that needs the previous frame) | `temporal::TemporalView` + `pass::velocity` (the motion target, the temporal mask: shadow change, reactive coverage); `Renderer::{set_view_origin, reset_temporal}` | `opensh-render` |
| A particle pass's colour targets and attachments (HDR "over", optional reactive mask) | `pass::{particle_targets, particle_attachments}` | `opensh-render` |
| A page of our own on the options page (a list, a status line, button copies) | `screens::controls::{ListPage, add_list_page, enter_list_page, add_button_under_video}` (the Controls and Graphics pages) | `opensh-ui` |
| Background loading with one observer thread, newest request wins | `worker::{LoadWorker, Done}` (generic over the request key; the viewer's models and the game's museum models) | `opensh-app` |
| Logging setup in a binary | `logging::init_logging` | `opensh-app` |
| Open data roots and mod layers from flags / `OPENSH_DATA` / `OPENSH_MODS` | `data::{open_layers, try_open_layers, open_vfs, try_open_vfs}` | `opensh-app` |
| Which layer a file comes from, what a layer replaces | `Vfs::{provenance, files_from_layer, overrides_of_layer}` | `opensh-vfs` |
| Per-set differences (ADR 0019): data first, then detection from the data, then profile settings | `profile::{detect, choose, Profile, ProfileId, ProfileSettings, Resolved, Source}` (layering rule: `code-conventions.md`) | `opensh-app` |
| Write a screenshot (PNG/JPG) | `image_io::save_image` (the game's `headless::save_image` re-exports it) | `opensh-app` |
| A TGA from the data as a renderer texture (sRGB or linear, logged when missing or bad) | `textures::load_tga` (`clouds`, `foam` and the viewer's wake frames use it) | `opensh-app` |
| The data's cloud map and foam frames read without the renderer (a worker while it starts) | `clouds::load_map` → `Renderer::set_cloud_map`, `foam::load` → `Renderer::set_wake_foam_frames`; `clouds::apply`, `foam::apply` do both | `opensh-app` |
| A unit's wake strip (`ShipWake` of its `.val`): time, start width, opacity speeds, foam frames; the renderer's `HullStrip` | `wake_strip::read` (from the vfs), `wake_strip::from_scene`, `WakeData::hull_strip` | `opensh-app` |
| A unit's spray generators (`FastParticleGenerator`s of its `.val` placed on the `.dat`'s nodes) and its bow's (the renderer's `BowSpray`) | `ship_spray::read`, `ship_spray::from_scenes`, `ship_spray::bow_spray`, `BowSpray::forward_of` | `opensh-app` |
| Wave grids for the ocean pass: worker thread (window; prepares `OceanSet`s, shows two blended; heights via `SeaGrids::sample_reference`/`height`; displacement and height alone, at half the cost, via `SeaGrids::displacement_reference`) or synchronous (stills), handed over once per (time, origin) | `sea::{SeaWorker, evaluate, SeaGrids, SeaUpload}` (the game's `sea.rs` re-exports it and adds the mission weather → sea state mapping) | `opensh-app` |
| Unit to render scene | `scene::load_unit_scene` | `opensh-app` |
| F1 controls panel | `help::draw_help` | `opensh-app` |
| Renderer options from flags | `options::renderer_options` | `opensh-app` |
| Terrain in a frame: ground textures of a date, streamed tiles → renderer with an upload cap and ancestor fallback | `coast::{terrain_look, TerrainStream, UploadCap, tile_desc, apply_events}` | `opensh-app` |
| Harbours and settlements from the library pieces; terrain heights for placing | `harbour::{HarbourKit, build, TerrainGround, BuildingRules}` | `opensh-app` |
| The data's cloud textures for the renderer | `clouds::apply` | `opensh-app` |
| Keyframe clips, poses, binding to model nodes | `anim::{Clip, ClipBinding, Pose}`, `AssetCache::clips` | `opensh-assets` |
| Part → instance map for moving parts | `import::ModelInstances` | `opensh-render` |
| A sinking ship's data: hull halves, the debris library's kinds and the men in the water each kind puts out (both with the library read once: `debris_kinds`), the particle sprites | `sinking::{load_halves, break_z, debris_kinds, debris_models, debris_swimmers, data_sprites}` | `opensh-app` |
| A particle-library generator's `LifeTime`; handing the simulation values from files it does not read (the burning oil's life) once per loaded scenario | `sinking::generator_life`; `opensh::session::hand_over_data` | `opensh-app`; `opensh` |
| A model's turning radar aerials (a revolving tower set's aerial on the beam, a ship's radar keyframe loop) | `aerials::{radar_aerials, Aerial, AerialDrive}`; turning them in the game `world::aerials::AerialRig` | `opensh-assets`, `opensh` |
| State graphs by name (any `data/Library` file, indexed once); a model's graph nodes; the fittings a graph moves (aerial, flag, deck crew, hatches, pennant line) with their clips; OAE's pennant models and points | `AssetCache::state_graph`, `Model::graphs`; `fittings::{fitting_rigs, FittingRig, FittingPart, GraphClips, GraphTriggers}`; the simulation's trigger rules `opensh_sim::fittings::{FittingRules, FittingCue}`; `pennants::{pennant_names, choose, pennant_model, pennant_points}`; posing in the game `world::fittings::FittingRigs`, `world::pennants::PennantModels`, the rooms `InteriorState::hatches` | `opensh-assets`, `opensh` |
| Vertex morphs of meshes (decode, cache, remap to the built mesh), a subtree posed by node locals, deck figures replaying their graph; GPU blending into a mesh's vertices | `morph::{MorphBase, MorphData, MeshMorph, PartMorph}`, `AssetCache::morph_data`, `fittings::subtree_motions`, `deck_crew::{deck_figures, DeckFigure, DeckRun}`, `tower_crew::tower_crews`; `Renderer::{share_morph, bind_morph, pose_morph, apply_morphs}`, `import::{morph_desc, morph_vertex_map}`; game side `world::morphs::MorphRigs` | `opensh-assets`, `opensh-render`, `opensh` |
| A model's rudders and diving planes with their hinges (from the `.sim` lists, else node names) | `surfaces::{control_surfaces, surface_names, ControlSurface}`; turning them in the game `world::surfaces::SurfaceRig` | `opensh-assets`, `opensh` |
| Keyframe tracks on scene nodes (no `AnimationObject`); a boat's torpedo-tube doors, mouths and axes; the torpedo launch's bubbles | `anim::node_tracks_from_scene`; `doors::{tube_doors, torpedo_system, TubeDoor}`; posing in the game `world::doors::DoorRig`, `World::tube_mouth`; `opensh_render::launch`, the game's `launch` | `opensh-assets`, `opensh`, `opensh-render` |
| Building models/units, texture lookup | `ModelBuilder`, `load_unit`, one shared `AssetCache` per data set | `opensh-assets` |
| Models built on several threads at once: one cache per worker sharing the indexes (library, clips), the library index built once first; the embedded-texture index and the textures someone holds are shared by every cache of the process | `AssetCache::fork`, `unit::warm_library`; the game's batch `world::batch::build_all` (jobs in a fixed order, results by index) | `opensh-assets`, `opensh` |
| One model's many textures read and decoded on all cores before it is built (a boat's room) | `ModelBuilder::prefetch_textures`, `TextureLibrary::prefetch` | `opensh-assets` |
| The sea's height scale by position (weather fronts) on a world-anchored lattice, the same in the simulation and the renderer (never a camera- or origin-relative blend) | `opensh_core::sea_scale::{SeaScale, interpolate}`; the simulation's `weather::local_sea` (a unit's sea: `unit_significant_height`, `unit_sea_state`, from the hull's reviewed scale) | `opensh-core` |
| Work over the cores with results in index order (any thread count gives the same result), on the shared worker pool (threads started once; never start threads per tick or frame) | `opensh_core::parallel::{map, for_each, for_each_mut, run, all_cores}` | `opensh-core` |
| The CPU half of a scene upload on any thread (mip chains, spread over the cores for texture-heavy scenes; vertices), the GPU half in budgeted steps | `SceneUpload::prepare`, `Renderer::step_scene_upload` (`Duration::MAX`: all at once) | `opensh-render` |
| Sound table, sound files and playback | `opensh_formats::sdl::SoundTable`, `SoundBank`, `Audio` (`play`, `set_listener`, buses), `spatial` (attenuation, pan, Doppler), `SpeechIndex` | `opensh-audio` |
| Campaign traffic at a time and place, streaming around the player | `Campaign::load`, `spawns_in`, `Area`, `CampaignTime`, `Streamer`, `SpawnGroup::to_mis_group` | `opensh-campaign` |
| Menu string lines by id with printf-like filling (`%s`, `%d`, `%1.0f`), fallback text | `world::{WorldTexts, fill}` | `opensh-campaign` |
| Resupply a boat: torpedoes into empty reserve places, part or all of the hull damage repaired | `WeaponsState::restock`, `DamageState::repair_hull` (with `supplies::replenish`) | `opensh-sim` |
| How much of a shell gets through a boat's hull (its `AP` against armour × factor, threshold share) | `DamageState::hull_share` (equipment: `equipment::Penetration::share`) | `opensh-sim` |
| A data effect (`AmmoDamageInfo`: shells, mines, depth charges) as a damage-model charge and back, on the set's own torpedo record (never a copied 150) | `damage::EffectScale` (`state.damage.scale`, read with the keel zones) | `opensh-sim` |
| Searchlights burning now (ships' and shore, swept), for the picture | `searchlight::beams` → `CombatView::searchlights` → `opensh_render::SearchBeam` | `opensh-sim`, `opensh`, `opensh-render` |
| A unit model's sound sources (`.dsd`: `SoundSource`, `AmbientVolume`, `ShipSound`) | `unit_sounds::parse_dsd` (move to `opensh-assets` when a second crate needs it) | `opensh-gamesound` |
| A unit's shown pose (position, heading, pitch, roll), its rotation, a model point carried by it | `pose::{UnitPose, pose_rotation, pose_point}` (interpolation between snapshots: `opensh::interp`) | `opensh-sim` |
| What standard orders stand for: hard over, periscope depth (the class's or the default) | `orders::{HARD_RUDDER_DEG, PERISCOPE_DEPTH, periscope_depth}` | `opensh-sim` |
| The data's officer strings by menu text id, the event log text; an asked report said even if just said; the officers' tube and damage reports from the player view | `messages::{Messages, id}`, `events::EventLog` (`report_asked`), `events::status_reports` | `opensh-gamesound` |
| What the game plays for an event, place, depth band; officers' voice lines for reports | `sound_map`, `speech::{Report, resolve, channel}`, `audio::GameAudio`; the queue and intercom `opensh_audio::speaker` | `opensh-gamesound` |
| Memory accounting: heap by subsystem (`scope(Tag::…)` at loading sites, worker threads tag themselves), private bytes; GPU memory | `opensh_memtrack::{Tracking, scope, with_tag, report, private_bytes}` (the one crate with `unsafe`), `Renderer::{gpu_memory, gpu_allocations}`, `opensh::memory::log_report` | `opensh-memtrack` |
| A cache capped by bytes (least recently used out first); every long-lived cache uses one (`code-conventions.md`) | `lru::ByteLru` | `opensh-assets` |
| Land or sea of an overview raster in one bit per sample, read from a file in chunks | `overview::LandBits` | `opensh-world` |
| Real-data test roots, data sets indexed once per process, per-process cache of expensive loads, data sets or items checked in parallel | `opensh_testkit::{data_sets, first_set, stock_root, data_root, shared, repo_root, par_sets, par_map}` (dev-dependency only; never copy a `data_sets()` helper into a test file) | `opensh-testkit` |
