//! OpenSH renderer: wgpu (Vulkan first), headless-capable, growing
//! towards a modern HDR/PBR renderer. Design and conventions:
//! `documentation/rendering/README.md`.
//!
//! Inputs are engine-neutral CPU types in the engine frame (right-handed, +Y up,
//! metres, CCW front faces); the renderer knows nothing about the original game's data.
//!
//! | Module | Content |
//! |--------|---------|
//! | [`scene`] | GPU-agnostic scene description: meshes, textures, materials, lighting, instances |
//! | [`sky`] | Atmosphere model: sky radiance, [`Lighting::daylight`], sun direction |
//! | [`data_sky`] | The data's sky: picture tiles by sun height, haze band, sun and halo ([`SkyImages`], [`SkyLook`]) |
//! | [`bloom`] | Bloom settings |
//! | [`ocean`] | Sea surface input ([`OceanFrame`]) and quality settings |
//! | [`terrain`] | Terrain height tiles ([`TerrainTileDesc`]), ground textures ([`TerrainLook`]), draw list ([`TerrainFrame`]) |
//! | [`effects`] | Wakes, explosions, water columns, smoke and fire ([`EffectsFrame`]) |
//! | [`forest`] | Forests: tree models drawn as instances with distance thinning ([`ForestBatch`]) |
//! | [`combat`] | Gunfire and air combat: muzzle flashes, tracers, splashes, flak, falling bombs, propeller discs, crashes ([`CombatFrame`]) |
//! | [`interior`] | Submarine interiors: interior frames ([`InteriorFrame`]), the room adapter ([`InteriorView`]) and look-around ([`InteriorCamera`]) |
//! | [`sinking`] | Damaged, burning and sinking ships: hull halves, fire light, foam, bubbles, oil, debris ([`ShipsFrame`]) |
//! | [`weather`] | Fog, clouds, rain and snow ([`Weather`]), moon and stars ([`NightSky`]), mission weather mapping |
//! | [`exposure`] | Exposure settings (manual / auto) and the auto-exposure math |
//! | [`shadow`] | Sun shadow settings and the cascade fit |
//! | [`graphics`] | Display quality: post anti-aliasing, render scale, sharpening, gamma, anisotropy, the interface's filter and crisp text ([`GraphicsSettings`]) |
//! | [`capture`] | The buffers behind a frame read back, and their statistics ([`FrameCapture`], [`BufferStats`]) |
//! | [`camera`] | Reverse-Z perspective camera, orbit helper, bounding-box framing |
//! | [`bounds`] | Axis-aligned bounding boxes |
//! | [`cull`] | Instance culling settings: view frustum, shadow cascades, small parts far away ([`CullSettings`]) |
//! | [`primitives`] | Procedural quad, box and sphere meshes |
//! | [`mipmap`] | CPU mip-chain generation (sRGB-correct) |
//! | [`ui2d`] | 2D interface layer input ([`UiFrame`], [`UiCommand`]) drawn over the tonemapped frame |
//! | [`demo`] | Procedural test scene |
//! | [`handle`] | Generational resource handles |
//! | `renderer` | [`Renderer`]: uploads, frame passes, offscreen readback, window surfaces, the secondary view ([`SecondaryView`]) |
//!
//! Typical use:
//! ```no_run
//! use opensh_render::{Renderer, RendererOptions, camera::{Orbit, DEFAULT_FOV_Y}, demo};
//! let mut r = Renderer::new(RendererOptions::default())?;
//! let scene = r.upload_scene(&demo::demo_scene())?;
//! let cam = Orbit::frame(scene.bounds, 0.5, 0.4, DEFAULT_FOV_Y, 16.0 / 9.0)
//!     .camera(scene.bounds.radius());
//! let image = r.render_image(&scene.frame(cam), 1280, 720)?;
//! # Ok::<(), opensh_render::RenderError>(())
//! ```
#![cfg_attr(test, allow(clippy::float_cmp))]

mod batch;
mod context;
mod error;
mod frame_queue;
mod gpu;
mod gpu_timer;
mod mesh_pool;
mod pass;
mod refill;
mod reflection;
mod renderer;
mod resources;
mod surface;
mod targets;
mod temporal;
mod texanim;
mod upload;

pub mod bloom;
pub mod bounds;
pub mod camera;
pub mod capture;
pub mod combat;
pub mod cull;
pub mod data_sky;
pub mod demo;
pub mod effects;
pub mod exposure;
pub mod forest;
pub mod graphics;
pub mod hull_marks;
pub mod hullwater;
pub mod import;
pub mod interior;
pub mod launch;
pub mod ocean;
pub mod overlay;
pub mod primitives;
pub mod scene;
pub mod screws;
pub mod shadow;
pub mod sinking;
pub mod sky;
pub mod sky_banks;
pub mod storm;
pub mod terrain;
pub mod ui2d;
pub mod weather;

/// Generational resource handles (`opensh_gfx::handle`).
pub use opensh_gfx::handle;
/// CPU mip-chain generation (`opensh_gfx::mipmap`).
pub use opensh_gfx::mipmap;

pub use bloom::BloomSettings;
pub use bounds::Aabb;
pub use camera::{Camera, FlyCamera, Orbit};
pub use capture::{BufferKind, BufferStats, CapturedBuffer, ChannelStats, FrameCapture};
pub use combat::{
    Burst, BurstKind, CombatFrame, Crash, FallingStore, MuzzleFlash, PropDisc, SearchBeam,
    ShellTrace, ShellVisual, SmokeTrail, StarShell, StoreKind, TRACE_POINTS,
};
pub use context::{AdapterSummary, BackendChoice, ContextOptions};
pub use cull::CullSettings;
pub use data_sky::{SkyImages, SkyLook};
pub use effects::HullStream;
pub use effects::data_effect::{DATA_SPRITES, ShipFireEffects};
pub use effects::hull_bubbles::HullBubble;
pub use effects::{
    BowSpray, DataBitmap, DataEffect, DataEffectId, DataEmitter, EffectChoice, EffectSprite,
    EffectsFrame, EffectsSettings, FUNNEL_CURVE_KEYS, FunnelSmokeLook, HullStrip, LENS_DROPS_PER_S,
    LensSprayReach, NodeChoice, PointEffect, PointEffectKind, RootChoices, SmokeEmitter, SmokeKind,
    SplashLook, SpriteAlpha, StripFoam, SurfaceMark, TrailPoint, Wake, WakeFoamLayers, WakeKind,
    WakeStrip,
};
pub use effects::{HULL_SPRITES, HullEmitter, HullPart, HullSpray, HullSprayId, SprayScales};
pub use error::RenderError;
pub use exposure::{ExposureMode, ExposureReading, ExposureSettings, LocalTone};
pub use forest::{ForestBatch, ForestSettings, ForestTree};
pub use gpu_timer::{GpuTimes, PASSES as GPU_PASSES};
pub use graphics::{
    DEFAULT_PAPER_WHITE, GraphicsSettings, PAPER_WHITE_RANGE, PostAa, Reflections, UiFilter,
    Upscaling, VSync,
};
pub use hull_marks::{HullMark, HullMarkSet, HullMarksFrame, MarkStyle};
pub use hullwater::{
    HullCutStations, HullProfile, HullStation, HullWater, HullWaterFrame, hull_water_height,
};
pub use interior::{
    Drip, InteriorCamera, InteriorFog, InteriorFrame, InteriorInput, InteriorLamp, InteriorLook,
    InteriorView, MAX_DRIPS, PreparedInterior, RoomFlood, RoomWater,
};
pub use launch::{LaunchFrame, LaunchVisual};
pub use ocean::{
    OceanBlend, OceanCascade, OceanFrame, OceanInputError, OceanSet, OceanSettings, OceanTexels,
    OceanUploader, UnderwaterLook, WaterLook, WhitecapFoam,
};
pub use pass::sun_shafts::SunShaftSettings;
pub use renderer::CloudMaps;
pub use renderer::{
    DrawInstance, FrameDesc, FrameStats, MAX_OUTPUT_SIZE, MaterialHandle, MaterialKind, MeshHandle,
    MeshKind, Renderer, RendererOptions, RgbaImage, TextureHandle, TextureKind, UploadedScene,
};
pub use renderer::{MAX_SECONDARY_SIZE, SecondaryView, SecondaryWorld};
pub use renderer::{
    MorphDesc, MorphHandle, MorphKind, MorphPoseDesc, MorphTarget, MorphTargetKind,
};
pub use scene::{
    AddressMode, AlphaMode, Background, ColorSpace, InstanceDesc, Lighting, MaterialDesc, MeshData,
    SceneDesc, SceneError, TextureData, TextureRef,
};
pub use screws::{PropWash, ScrewVisual, ScrewsFrame, WASH_BITMAPS, WashBitmap, WashFade};
pub use shadow::ShadowSettings;
pub use sinking::{
    DebrisPiece, FireSpot, HalfPoses, HullBox, HullHalf, ShipLoss, ShipVisual, ShipsFrame,
};
pub use sky::SkyDesc;
pub use sky_banks::{SkyBank, SkyBanks};
pub use storm::{FlashFacing, FlashSprite, LensDroplets, LightningFrame, MAX_FLASH_SPRITES};
pub use surface::WindowSurface;
pub use terrain::{TerrainFrame, TerrainLook, TerrainSettings, TerrainTileDesc, TerrainTypeLook};
pub use ui2d::{UiCommand, UiFrame, UiRect, UiTextureHandle};
pub use upload::{SceneUpload, UploadStep};
pub use weather::{
    CloudKind, CloudQuality, MissionWeather, NightSky, PrecipitationKind, Weather, WeatherPreset,
    WeatherSettings,
};
