//! The data's foam for the renderer's animated wake foam
//! (`documentation/rendering/effects/wakes.md`, "Effects", "Cut foam"): the frames a wake
//! strip names (`notes/formats/val.md`, `ShipWake.LayerAnimation`, in `data/Misc`) and the
//! layers it plays them in (`LayerNTextureSize`, `LayerNSpeed`, the `Speed[]` scroll).
//! The foam is one field for every wake, so the game takes one strip's: the first that
//! names frames among the boats' and then the ships' `.val` files. Without one the renderer
//! keeps its procedural foam.

use anyhow::Result;
use opensh_render::Renderer;
use opensh_render::WakeFoamLayers;
use opensh_render::scene::{ColorSpace, TextureData};
use opensh_vfs::Vfs;

use opensh_fxdata::textures::load_tga;
use opensh_fxdata::wake_strip::{self, WakeData};

/// Folder of the foam frames the wake strips name.
pub const FOAM_FOLDER: &str = "data/Misc";

/// Folders whose units' `.val` files are searched for a wake strip, in order.
const STRIP_FOLDERS: [&str; 2] = ["data/submarine/", "data/sea/"];

/// The wake foam of the data: its frames and layers.
#[derive(Debug, Clone, Default)]
pub struct WakeFoam {
    /// The frames, in the strip's order (empty: none found).
    pub frames: Vec<TextureData>,
    /// The layers they play in (`None`: the renderer's default).
    pub layers: Option<WakeFoamLayers>,
}

impl WakeFoam {
    /// Hands the foam to `renderer` (nothing without frames). Returns whether it did.
    pub fn apply(&self, renderer: &mut Renderer) -> Result<bool> {
        if self.frames.is_empty() {
            return Ok(false);
        }
        renderer.set_wake_foam_frames(&self.frames)?;
        if let Some(layers) = self.layers {
            renderer.set_wake_foam_layers(layers);
        }
        Ok(true)
    }
}

/// Loads the data's foam and hands it to `renderer` (once per data set). Returns whether
/// any frames were set.
pub fn apply(vfs: &Vfs, renderer: &mut Renderer) -> Result<bool> {
    renderer.set_whitecap_foam(whitecap(vfs));
    load(vfs).apply(renderer)
}

/// The sea's whitecap foam constants of the data (`EnvSim.SeaFoam` of the sky scene;
/// `notes/formats/env.md`, "`SeaFoam`"); the renderer's default (folds alone) without them.
pub fn whitecap(vfs: &Vfs) -> opensh_render::WhitecapFoam {
    opensh_world::SeaFoam::load(vfs)
        .map(|f| opensh_render::WhitecapFoam {
            use_slope: f.use_slope,
            angle_min: f.increase_angle_min,
            angle_max: f.increase_angle_max,
            texture_scale: f.texture_scale,
            frame_rate: f.animation_speed,
        })
        .unwrap_or_default()
}

/// The data's wake foam ([`strip`]'s frames and layers), without the renderer.
pub fn load(vfs: &Vfs) -> WakeFoam {
    let Some(strip) = strip(vfs) else {
        tracing::debug!("no wake strip naming foam frames in the data");
        return WakeFoam::default();
    };
    of_strip(vfs, &strip)
}

/// The foam of one wake strip: the frames it names (`LayerAnimation`) and its layers.
pub fn of_strip(vfs: &Vfs, strip: &WakeData) -> WakeFoam {
    WakeFoam {
        frames: load_frames(vfs, strip.foam.iter().map(|n| format!("{FOAM_FOLDER}/{n}"))),
        layers: strip.foam_layers(),
    }
}

/// The first hull wake strip that names foam frames among the `.val` files of the boats
/// and then the ships (each folder in path order).
pub fn strip(vfs: &Vfs) -> Option<WakeData> {
    let mut vals = vfs.files_with_extension("val");
    vals.sort_by(|a, b| a.path.cmp(&b.path));
    STRIP_FOLDERS.iter().find_map(|folder| {
        vals.iter()
            .filter(|e| e.path.to_ascii_lowercase().starts_with(folder))
            .find_map(|e| {
                let bytes = vfs.read(&e.path).ok()?;
                let scene = opensh_formats::scene::Scene::parse(&bytes).ok()?;
                // A hull's strip (laid at the waterline), not a tower's or a mast's.
                wake_strip::all_from_scenes(&scene, None, None)
                    .into_iter()
                    .find(|s| !s.foam.is_empty() && s.lays_at(0.0))
            })
    })
}

/// The frames at `paths` in order, up to the first missing or bad one or one of another
/// size than the first (the renderer keeps them in one array).
pub fn load_frames(vfs: &Vfs, paths: impl IntoIterator<Item = String>) -> Vec<TextureData> {
    let mut frames: Vec<TextureData> = Vec::new();
    for path in paths {
        let Some(t) = load_texture(vfs, &path) else {
            break;
        };
        if frames
            .first()
            .is_some_and(|f| (f.width, f.height) != (t.width, t.height))
        {
            tracing::warn!("{path}: foam frame of another size, frames after it skipped");
            break;
        }
        frames.push(t);
    }
    frames
}

/// A TGA from the data as linear RGBA (the foam pattern is coverage, not colour); `None`
/// (logged) if missing or bad.
pub fn load_texture(vfs: &Vfs, path: &str) -> Option<TextureData> {
    load_tga(vfs, path, ColorSpace::Linear, "foam texture")
}
