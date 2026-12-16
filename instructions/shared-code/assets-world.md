# Shared code: assets, world, ocean, audio

Building blocks of layer 1: `opensh-assets`, `opensh-world`, `opensh-ocean`, `opensh-audio`. Rules and the crate index: `README.md`.

### opensh-assets

| Need | Use | Crate |
|------|-----|-------|
| A table or file derived from a data set that several users need during a load (the gun, ASW, air and electronics libraries; large scene files; a unit class's `.dat`, `.zon`, `.val`, `.sim` parsed light): made once, shared while held | `opensh_assets::shared::{Shared, hold, scene, unit_scene, light, live_scene}` (never `Scene::parse(&vfs.read(..))` of a library or unit file); `GunLibrary::shared`, `AswLibrary::shared`, `AirLibrary::shared`, `Equipment::shared`; `AssetCache::scene` | `opensh-assets`, `opensh-sim` |
| Finding the library files that hold a controller class (instead of reading every library file for a byte search) | `opensh_assets::library_scan::{LibraryScan, Mark}` (`LibraryScan::shared(vfs).may_hold(path, &[Mark::..])`; add a `Mark` for a new class) | `opensh-assets` |
| Reading many files on all cores with a bounded number of bytes in flight | `library_scan::read_in_runs` (crate-private; the library scan, the embedded-texture index) | `opensh-assets` |
| Library nodes by name, a node id's library file (instead of scanning the library's `.dat` files) | `unit::library_index` → `LibraryIndex::{find, nodes_named, file_of, name_of}` | `opensh-assets` |
| Original → engine frame/units conversion | `frame::{point, direction, local_transform}` (ADR 0011) — nowhere else | `opensh-assets` |
| Keeping a moving eye inside a model's triangles (grid, sphere clearance, sliding) | `interior::RoomCollider` | `opensh-assets` |
| Keyframe clips, poses, binding to model nodes | `anim::{Clip, ClipBinding, Pose}`, `AssetCache::clips` | `opensh-assets` |
| The particle library's generators as typed values (curves, bitmaps, `GlobalScale`) and an effect's generators below its node; whether an effect is seen under water | `particle_gen::{ParticleGen, effect, effect_by_name, under_water}` | `opensh-assets` |
| A model's turning radar aerials (a revolving tower set's aerial on the beam, a ship's radar keyframe loop) | `aerials::{radar_aerials, Aerial, AerialDrive}`; in the game `world::aerials::AerialRig` | `opensh-assets`, `opensh` |
| State graphs by name; a model's graph nodes; the fittings a graph moves (aerial, flag, deck crew, hatches, pennant line) with their clips; OAE's pennant models and points | `AssetCache::state_graph`, `Model::graphs`; `fittings::{fitting_rigs, FittingRig, ..}`; `opensh_sim::fittings::{FittingRules, FittingCue}`; `pennants::{pennant_names, choose, ..}`; in the game `world::fittings::FittingRigs`, `world::pennants::PennantModels`, `InteriorState::hatches` | `opensh-assets`, `opensh` |
| Vertex morphs of meshes (decode, cache, remap to the built mesh), a subtree posed by node locals, deck figures replaying their graph; GPU blending into a mesh's vertices | `morph::{MorphBase, MorphData, MeshMorph, PartMorph}`, `AssetCache::morph_data`, `fittings::subtree_motions`, `deck_crew::deck_figures`, `tower_crew::tower_crews`; `Renderer::{share_morph, bind_morph, pose_morph, apply_morphs}`; game side `world::morphs::MorphRigs` | `opensh-assets`, `opensh-render`, `opensh` |
| State-driven materials: decoding `SelfColor` / `TextureChanger` / `CityLights`; a room part drawn with a material per state; lit windows in the shader | `statetex::{SelfColor, TextureChange, CityLights}`, `interior::{MaterialSwitch, SwitchDrive}`, `MaterialAsset::{uv_offset, emissive_untinted, city_lights}` (the same on `MaterialDesc`); `InteriorView::bind` | `opensh-assets`, `opensh-render` |
| Animated material textures: a tile sheet stepped by the world clock (decode, tile at a time, UV transform, sheet check); the renderer's animated materials and their clock | `texanim::TextureAnimation`, `MaterialAsset::animation`, `MaterialDesc::animation`; `Renderer::set_material_clock` | `opensh-assets`, `opensh-render` |
| A model's rudders and diving planes with their hinges (from the `.sim` lists, else node names) | `surfaces::{control_surfaces, surface_names, ControlSurface}`; in the game `world::surfaces::SurfaceRig` | `opensh-assets`, `opensh` |
| Keyframe tracks on scene nodes (no `AnimationObject`); a boat's torpedo-tube doors, mouths and axes; the torpedo launch's bubbles | `anim::node_tracks_from_scene`; `doors::{tube_doors, torpedo_system, TubeDoor}`; in the game `world::doors::DoorRig`, `World::tube_mouth`; `opensh_render::launch` | `opensh-assets`, `opensh`, `opensh-render` |
| Building models/units, texture lookup | `ModelBuilder`, `load_unit`, one shared `AssetCache` per data set | `opensh-assets` |
| Models built on several threads at once: one cache per worker sharing the indexes (library, clips); the indexes and the textures someone holds are shared by every cache of the process (`model::shared_cell`) | `AssetCache::fork`, `unit::warm_library`; the game's `world::batch::build_all` (jobs in a fixed order, results by index) | `opensh-assets`, `opensh` |
| One model's many textures read and decoded on all cores before it is built (a boat's room) | `ModelBuilder::prefetch_textures`, `TextureLibrary::prefetch` | `opensh-assets` |
| A unit model's sound sources (`.dsd`: `SoundSource`, `AmbientVolume`, `ShipSound`) | `opensh_assets::dsd::parse_dsd`, `resolve_offsets` (re-exported by `opensh_gamesound::unit_sounds`) | `opensh-assets` |
| A cache capped by bytes (least recently used out first); every long-lived cache uses one (`instructions/code-conventions.md`) | `lru::ByteLru` | `opensh-assets` |

### opensh-world

| Need | Use | Crate |
|------|-----|-------|
| Terrain heights, land mask, coastlines, sea regions | `TerrainDatabase`, `CellCache`, `TerrainCell::{height_at, coastlines}`, `SeaRegions` | `opensh-world` |
| Lightning schedule (pure: seed, clock, storm strength), the storm's data (rain, flash effects, lens drops) | `opensh_world::storm::{LightningData::strike, strike_at, strikes_between}`, `opensh_app::storm::StormLook` | `opensh-world`, `opensh-app` |
| The data's sky: sky scene keys (picture tile and sun size by sun height), dome picture and fisheye mapping, haze band, cloud layers; to the renderer | `opensh_world::{SkyScene, SkyDome, CloudLayers}`; `sky_data::{DataSky, look}` → `Renderer::{set_sky_images, set_sky_look, set_cloud_tile}`; `clouds::texture_paths` | `opensh-world`, `opensh-app` |
| Land or sea of an overview raster in one bit per sample, read from a file in chunks | `overview::LandBits` | `opensh-world` |

### opensh-ocean

| Need | Use | Crate |
|------|-----|-------|
| Sea surface: height, normal, velocity at a point; GPU wave grids | `WaveField`, `SurfaceSampler`, `FieldGrids` (one field from `(SeaState, seed)`) | `opensh-ocean` |

### opensh-audio

| Need | Use | Crate |
|------|-----|-------|
| Sound table, sound files and playback | `opensh_formats::sdl::SoundTable`, `SoundBank`, `Audio` (`play`, `set_listener`, buses), `spatial` (attenuation, pan, Doppler), `SpeechIndex` | `opensh-audio` |
