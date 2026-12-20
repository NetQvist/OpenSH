//! OpenSH 2D interface (layer 4 of the crate layering): menus, HUD panels and station screens drawn
//! from the game's layout file (`data/Menu/menu_1024_768.ini`), bitmaps and bitmap
//! fonts, placed on modern screens. Design: `documentation/ui/README.md`.
//!
//! | Module | Content |
//! |--------|---------|
//! | [`tree`] | item tree, one canvas per layout, y-up `Pos` → top-down canvas rectangles |
//! | [`placement`] | canvas → screen: uniform scale, centred screen pages, anchored HUD pieces |
//! | [`assets`] | textures with mip chains, bitmap fonts, string tables |
//! | [`draw`] | draw list (textured quads, fills) from pages and state; text layout |
//! | [`field`] | shape fields: distance fields of glyph and needle outlines for sharp magnification |
//! | [`raster`] | CPU backend: linear-light premultiplied blending, trilinear/bicubic sampling |
//! | [`gpu`] | GPU backend glue: texture upload, draw list → `Renderer::set_ui` |
//! | [`state`] | runtime item state (visibility, values, texts, lists, sliders, angles), input → `UiEvent` |
//! | [`widgets`] | `Display` modes and check box / list / slider geometry |
//! | [`format`](mod@format) | printf subset for string placeholders |
//! | [`dials`] | `cfg/Dials.cfg` needles: value ↔ angle |
//! | [`missions`], [`settings`] | single-mission list; front-end settings model |
//! | [`hud`] | the in-game HUD and station pages bound to a `HudModel`; `HudCommand`s out |
//! | [`recognition`] | the recognition manual's pages (sea units with a silhouette) |
//! | [`screens`] | screen stack, message box and the front-end menu flow |
//!
//! Typical use:
//! ```no_run
//! # fn main() -> Result<(), opensh_ui::UiError> {
//! use opensh_ui::{Ui, placement::Viewport, state::UiState, tree::CanvasPolicy};
//! let vfs = opensh_vfs::Vfs::new(["../assets/stock"]).unwrap();
//! let mut ui = Ui::load(vfs, "en", CanvasPolicy::Auto)?;
//! let page = ui.tree.find_page("main").unwrap();
//! let list = ui.draw(&[page], Viewport::new(1920, 1080), &UiState::default(), &Default::default());
//! let image = opensh_ui::raster::rasterize(&list, &ui.textures, 1920, 1080, [0, 0, 0, 255]);
//! # Ok(()) }
//! ```
#![cfg_attr(test, allow(clippy::float_cmp))]

pub mod assets;
pub mod dials;
pub mod draw;
pub mod field;
pub mod format;
pub mod gpu;
pub mod hud;
pub mod missions;
pub mod placement;
pub mod raster;
pub mod recognition;
pub mod screens;
pub mod settings;
pub mod sound;
pub mod state;
pub mod tooltip;
pub mod tree;
pub mod widgets;

use opensh_formats::menu::{MenuLayout, StringTable};
use opensh_vfs::Vfs;

use crate::assets::{FontStore, TextureStore};
use crate::tree::{CanvasPolicy, UiTree};

/// Path of the layout file (the only one in every data set; the name is historical).
pub const LAYOUT_PATH: &str = "data/Menu/menu_1024_768.ini";

/// Errors loading the interface.
#[derive(Debug, thiserror::Error)]
pub enum UiError {
    /// The layout file could not be read.
    #[error("reading the menu layout: {0}")]
    Layout(#[from] opensh_vfs::VfsError),
}

/// The loaded interface of one data set: layout tree, strings, and lazily loaded
/// textures and fonts.
#[derive(Debug)]
pub struct Ui {
    /// The data set.
    pub vfs: Vfs,
    /// The item tree.
    pub tree: UiTree,
    /// Menu strings of the chosen language.
    pub strings: StringTable,
    /// OpenSH's own lines of the chosen language with a data or mod layer's overrides
    /// (`opensh_assets::language::load_own`).
    pub own: StringTable,
    /// Textures loaded so far (also the atlases of fonts).
    pub textures: TextureStore,
    /// Fonts loaded so far.
    pub fonts: FontStore,
    /// The help page's text in the chosen language (`data/Menu/<lang>_help.txt`,
    /// `screens::help`).
    pub help: opensh_formats::help::HelpText,
}

impl Ui {
    /// Loads the layout and the `lang` string table (falls back to `en`).
    pub fn load(vfs: Vfs, lang: &str, policy: CanvasPolicy) -> Result<Ui, UiError> {
        let mut layout = MenuLayout::parse(&vfs.read(LAYOUT_PATH)?);
        assets::mark_material_blends(&mut layout);
        let fields = field::requests(&layout);
        let strings = assets::load_strings(&vfs, lang);
        let own = opensh_assets::language::load_own(&vfs, lang);
        let help = opensh_assets::language::load_help(&vfs, lang);
        let mut ui = Ui {
            tree: UiTree::new(layout, policy),
            strings,
            own,
            vfs,
            textures: TextureStore::with_field_requests(fields),
            fonts: FontStore::default(),
            help,
        };
        hud::help::ensure_buttons(&mut ui);
        Ok(ui)
    }

    /// Drops every texture and font loaded (both stores start anew; what is drawn next loads
    /// again). Pair it with [`gpu::GpuUi::release_all`]: the old texture ids are void.
    pub fn unload_textures(&mut self) {
        self.textures = self.textures.fresh();
        self.fonts = FontStore::default();
    }

    /// Menu string `id` as the interface shows it: its first `;` alternative
    /// ([`format::first_alternative`]) without trailing blanks, else OpenSH's own line
    /// (`opensh_formats::lines`, ids from 90000); empty when neither has it.
    pub fn menu_string(&self, id: u32) -> String {
        match self.strings.get(id) {
            Some(s) => format::first_alternative(s).trim_end().to_string(),
            None => opensh_formats::lines::own_line(&self.own, id)
                .unwrap_or("")
                .to_string(),
        }
    }

    /// The bitmaps not loaded yet that the items under `pages` can show (each material
    /// slot: every button state, check mark and dial needle; videos are not decoded), the
    /// `extra` images (run-time pictures such as the damage page's sprites) and the atlases
    /// of every font of the layout: normalised paths for [`assets::decode_textures`], which
    /// can run on a worker; [`Self::add_preloaded`] takes the result. Drawing those pages
    /// then loads nothing (`documentation/ui/gpu-backend.md`, "Preloading").
    pub fn preload_paths<'a>(
        &self,
        pages: &[tree::NodeIndex],
        extra: impl IntoIterator<Item = &'a str>,
    ) -> Vec<String> {
        let items = &self.tree.layout.items;
        let mut paths: Vec<&str> = pages
            .iter()
            .flat_map(|&p| self.tree.subtree(p))
            .filter_map(|n| items.get(n))
            .filter(|item| item.kind != opensh_formats::menu::ItemKind::Movie)
            .flat_map(|item| item.materials.iter().flatten())
            .map(|m| m.path.as_str())
            .filter(|p| !p.to_ascii_lowercase().ends_with(".bik"))
            .collect();
        for p in extra {
            paths.push(p);
        }
        paths.extend(self.tree.layout.fonts.iter().map(|f| f.path.as_str()));
        self.textures.missing(paths)
    }

    /// Adds the textures [`assets::decode_textures`] decoded for `keys` (from
    /// [`Self::preload_paths`]) and loads every font of the layout (their atlases among
    /// them). Returns the number of textures added.
    pub fn add_preloaded(
        &mut self,
        keys: Vec<String>,
        decoded: Vec<Result<assets::Texture, String>>,
    ) -> usize {
        let added = self.textures.add_decoded(keys, decoded);
        self.fonts
            .load_all(&self.vfs, &self.tree.layout, &mut self.textures);
        added
    }
}
