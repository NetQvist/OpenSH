//! Images, bitmap fonts and strings of the 2D interface, loaded through the VFS.
//!
//! Textures are decoded once ([`opensh_formats::tga`]) and get a full sRGB-correct,
//! alpha-weighted mip chain ([`opensh_gfx::mipmap`]) for downscaling. Fonts are the
//! `.off` glyph table plus its same-stem `.tga` atlas (`notes/formats/off.md`).

use std::collections::HashMap;

use opensh_formats::menu::{MenuLayout, StringTable};
use opensh_formats::off;
use opensh_formats::tga;
use opensh_gfx::ColorSpace;
use opensh_gfx::mipmap::{self, MipLevel};
use opensh_vfs::Vfs;

use crate::field::{ShapeField, TexelRect};

/// Handle of a texture in a [`TextureStore`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TextureId(pub u32);

/// A decoded texture with its mip chain (level 0 first). RGBA8, sRGB, straight alpha.
#[derive(Debug, Clone)]
pub struct Texture {
    /// Path it was loaded from (normalised).
    pub path: String,
    /// Levels, level 0 = the image.
    pub levels: Vec<MipLevel>,
}

impl Texture {
    /// A texture from RGBA8 pixels (sRGB, straight alpha); builds the mip chain.
    pub fn from_rgba(path: &str, width: u32, height: u32, pixels: Vec<u8>) -> Texture {
        let rest = mipmap::generate(width, height, &pixels, ColorSpace::Srgb);
        let mut levels = Vec::with_capacity(rest.len() + 1);
        levels.push(MipLevel {
            width,
            height,
            pixels,
        });
        levels.extend(rest);
        Texture {
            path: path.to_string(),
            levels,
        }
    }

    /// Bytes of all levels.
    pub fn bytes(&self) -> usize {
        self.levels.iter().map(|l| l.pixels.len()).sum()
    }

    /// Bytes of all levels at their sizes, held or released.
    pub fn size_bytes(&self) -> usize {
        self.levels
            .iter()
            .map(|l| l.width as usize * l.height as usize * 4)
            .sum()
    }

    /// Width of level 0.
    pub fn width(&self) -> u32 {
        self.levels[0].width
    }

    /// Height of level 0.
    pub fn height(&self) -> u32 {
        self.levels[0].height
    }
}

/// All textures loaded so far, by normalised path. Turning items (`Display=5`) are drawn
/// from their texture as is (`DrawCmd::Rotated`): no rotated copies are kept.
#[derive(Debug, Default)]
pub struct TextureStore {
    textures: Vec<Texture>,
    by_path: HashMap<String, Option<TextureId>>,
    /// Font atlases of opaque, anti-aliased glyphs ([`TextureStore::is_text`]).
    text: std::collections::HashSet<TextureId>,
    /// Source rectangles to give shape fields, by texture key ([`crate::field::requests`]),
    /// built when the texture is added.
    field_requests: std::sync::Arc<HashMap<String, Vec<[f32; 4]>>>,
    /// Shape fields by texture ([`TextureStore::field`]).
    fields: HashMap<TextureId, ShapeField>,
    /// Bounds of the art measured so far ([`TextureStore::art_bounds`]), by texture key and
    /// the crop's bits.
    art: HashMap<(String, [u32; 4]), Option<crate::tree::Rect>>,
}

/// The bounds of the opaque texels (alpha at least half) of `t` within `crop` (shares of the
/// picture), in texels from the crop's corner. `None` without any, or without the pixels.
fn opaque_bounds(t: &Texture, crop: [f32; 4]) -> Option<crate::tree::Rect> {
    let level = &t.levels[0];
    let (tw, th) = (level.width as usize, level.height as usize);
    if level.pixels.len() < tw * th * 4 {
        return None;
    }
    let (cx, cy) = (crop[0] * tw as f32, crop[1] * th as f32);
    let (cw, ch) = (crop[2] * tw as f32, crop[3] * th as f32);
    let span = |from: f32, len: f32, max: usize| {
        (from.max(0.0).floor() as usize).min(max)..((from + len).max(0.0).ceil() as usize).min(max)
    };
    let (mut x0, mut y0, mut x1, mut y1) = (tw, th, 0, 0);
    for y in span(cy, ch, th) {
        for x in span(cx, cw, tw) {
            if level.pixels[(y * tw + x) * 4 + 3] >= 128 {
                x0 = x0.min(x);
                y0 = y0.min(y);
                x1 = x1.max(x + 1);
                y1 = y1.max(y + 1);
            }
        }
    }
    if x1 <= x0 || y1 <= y0 {
        return None;
    }
    let left = (x0 as f32 - cx).max(0.0);
    let top = (y0 as f32 - cy).max(0.0);
    let right = (x1 as f32 - cx).min(cw);
    let foot = (y1 as f32 - cy).min(ch);
    Some(crate::tree::Rect::new(left, top, right - left, foot - top))
}

/// Decodes an interface TGA. A 32-bit image whose header declares no alpha bits still uses
/// its fourth byte as alpha: the only such interface panels (GWX `BarBkgrTransp.tga`, OAE
/// `BkgrDepthRudder.tga`, all texels alpha 0) are transparent backings of the dial bar,
/// observed so in the observer's side-by-side screenshot with GWX (2026-12-12), and stock's
/// two (`LineExt`, `SquareExt`) carry graded alpha (census: `notes/formats/menu-ini/README.md`).
pub fn decode_tga(mut bytes: Vec<u8>) -> Result<tga::Image, opensh_formats::FormatError> {
    if bytes.len() > 17 && bytes[16] == 32 && bytes[17] & 0x0F == 0 {
        bytes[17] |= 8;
    }
    tga::decode(&bytes)
}

/// Reads and decodes one interface texture (normalised `key`) with its mip chain; a key
/// with [`OPAQUE_PREFIX`] reads the file after it with every texel's alpha at 255, one with
/// [`RGBA4_PREFIX`] with every channel rounded to 4 bits ([`to_rgba4`]); the prefixes stack.
fn read_texture(vfs: &Vfs, key: &str) -> Result<Texture, String> {
    let (file, opaque, rgba4) = key_parts(key);
    let bytes = vfs.read(file).map_err(|e| e.to_string())?;
    let mut img = decode_tga(bytes).map_err(|e| e.to_string())?;
    if rgba4 {
        to_rgba4(&mut img.rgba);
    }
    if opaque {
        for px in img.rgba.chunks_exact_mut(4) {
            px[3] = 255;
        }
    }
    Ok(Texture::from_rgba(key, img.width, img.height, img.rgba))
}

/// Texture key prefix of a picture drawn without its alpha ([`mark_material_blends`]).
pub const OPAQUE_PREFIX: &str = "opaque:";

/// Texture key prefix of a picture loaded with 4 bits per channel ([`mark_material_blends`]).
pub const RGBA4_PREFIX: &str = "rgba4:";

/// `MatFlags` bit of an item whose pictures blend by their alpha.
pub const MAT_FLAG_ALPHA: u32 = 0x1;

/// `TexFmt` of items whose pictures the original holds with 4 bits per channel
/// (`notes/formats/menu-ini/items.md`).
pub const TEX_FMT_RGBA4: u32 = 0x5;

/// (file, opaque, 4 bits per channel) of a texture key with its prefixes.
fn key_parts(key: &str) -> (&str, bool, bool) {
    let (mut file, mut opaque, mut rgba4) = (key, false, false);
    loop {
        if let Some(rest) = file.strip_prefix(OPAQUE_PREFIX) {
            (file, opaque) = (rest, true);
        } else if let Some(rest) = file.strip_prefix(RGBA4_PREFIX) {
            (file, rgba4) = (rest, true);
        } else {
            return (file, opaque, rgba4);
        }
    }
}

/// Rounds every channel of RGBA8 texels to the nearest of 16 levels (`v * 15 / 255`
/// rounded, widened back by 17): the pictures of `TexFmt=0x5` items as the original shows
/// them. Observed on the eight stock crew screens (the observer, 2026-12-15): the crew page's
/// `BB00` boxes (black, alpha 127 -> 7/15) let 0.533 of the background through, not 0.502,
/// and `CrewIcon.tga`'s light frame (texels 199) reads 204 (12 x 17).
pub fn to_rgba4(rgba: &mut [u8]) {
    for v in rgba {
        *v = ((u32::from(*v) * 15 + 127) / 255 * 17) as u8;
    }
}

/// The file of a material path (without [`mark_material_blends`] prefixes), for reading it
/// through the VFS.
pub fn material_file(path: &str) -> &str {
    key_parts(path).0
}

/// Marks the pictures of items whose `MatFlags` lack [`MAT_FLAG_ALPHA`] as opaque (their
/// texture keys get [`OPAQUE_PREFIX`]): such an item shows its texels' colour where their
/// alpha is 0. Observed: the damage team's silhouette panel (`Repar*.tga`, `MatFlags=0x0`,
/// transparent ground of colour (192, 193, 195)) shows a light, opaque ground on the
/// original's crew screens (the observer, 2026-12-15); GWX sets the bit on that item. Items
/// without `MatFlags` and videos keep their alpha. The pictures of `TexFmt=0x5` items get
/// [`RGBA4_PREFIX`] ([`to_rgba4`]); one file can serve both kinds of item (`BB00.tga`).
pub fn mark_material_blends(layout: &mut opensh_formats::menu::MenuLayout) {
    for item in &mut layout.items {
        if item.kind == opensh_formats::menu::ItemKind::Movie {
            continue;
        }
        let opaque = item.mat_flags.is_some_and(|f| f & MAT_FLAG_ALPHA == 0);
        let rgba4 = item.tex_fmt == Some(TEX_FMT_RGBA4);
        for m in item.materials.iter_mut().flatten() {
            let (file, was_opaque, was_rgba4) = key_parts(&m.path);
            if (opaque && !was_opaque) || (rgba4 && !was_rgba4) {
                let o = if opaque || was_opaque {
                    OPAQUE_PREFIX
                } else {
                    ""
                };
                let f = if rgba4 || was_rgba4 { RGBA4_PREFIX } else { "" };
                m.path = format!("{o}{f}{file}");
            }
        }
    }
}

/// Reads and decodes the interface textures at the normalised paths `keys` (with their mip
/// chains) on all cores (`opensh_core::parallel`); results in key order (an error as
/// text). Needs no store, so it can run on a worker thread while the store is in
/// use; [`TextureStore::add_decoded`] takes the result. For preloading the station pages
/// behind the loading screen (`documentation/ui/gpu-backend.md`, "Preloading").
pub fn decode_textures(vfs: &Vfs, keys: &[String]) -> Vec<Result<Texture, String>> {
    decode_textures_on(vfs, keys, opensh_core::parallel::all_cores())
}

/// [`decode_textures`] on at most `threads` threads.
pub fn decode_textures_on(
    vfs: &Vfs,
    keys: &[String],
    threads: usize,
) -> Vec<Result<Texture, String>> {
    // On the shared pool; its threads charge the pixels to the caller's subsystem.
    let tag = opensh_memtrack::current();
    opensh_core::parallel::map(keys.len(), threads, |i| {
        let _tag = opensh_memtrack::scope(tag);
        read_texture(vfs, &keys[i])
    })
}

impl TextureStore {
    /// An empty store that gives the textures under `requests`' keys shape fields of those
    /// crops when they are added ([`crate::field::requests`]).
    pub fn with_field_requests(requests: HashMap<String, Vec<[f32; 4]>>) -> TextureStore {
        TextureStore {
            field_requests: std::sync::Arc::new(requests),
            ..TextureStore::default()
        }
    }

    /// An empty store with the same field requests.
    pub fn fresh(&self) -> TextureStore {
        TextureStore {
            field_requests: self.field_requests.clone(),
            ..TextureStore::default()
        }
    }

    /// Tries shape fields for the source rectangles `rects` of texture `id` (level-0
    /// texels; [`crate::field`]); those that pass are drawn with one on the GPU when
    /// magnified. Needs the texture's pixels (before [`Self::release_pixels`]); fills the
    /// colour of the empty texels inside those rectangles ([`ShapeField::add`]).
    pub fn add_fields(&mut self, id: TextureId, rects: &[TexelRect]) {
        let Some(t) = self.textures.get_mut(id.0 as usize) else {
            return;
        };
        let width = t.width();
        let Some(level) = t.levels.first_mut().filter(|l| !l.pixels.is_empty()) else {
            return;
        };
        self.fields
            .entry(id)
            .or_default()
            .add(&mut level.pixels, width, rects);
    }

    /// The shape fields of texture `id`, if any were tried.
    pub fn field(&self, id: TextureId) -> Option<&ShapeField> {
        self.fields.get(&id)
    }

    /// Loads (once) the TGA at `path`; `None` if missing or undecodable (logged once).
    pub fn load(&mut self, vfs: &Vfs, path: &str) -> Option<TextureId> {
        let key = opensh_vfs::normalise(path);
        if let Some(id) = self.by_path.get(&key) {
            return *id;
        }
        let id = match read_texture(vfs, &key) {
            Ok(t) => Some(self.insert(t)),
            Err(err) => {
                tracing::warn!(path = %key, %err, "ui: texture not loaded");
                None
            }
        };
        self.by_path.insert(key, id);
        id
    }

    /// The normalised paths of `paths` not loaded (nor tried) yet, each once, in order.
    pub fn missing<'a>(&self, paths: impl IntoIterator<Item = &'a str>) -> Vec<String> {
        let mut seen = std::collections::HashSet::new();
        paths
            .into_iter()
            .map(opensh_vfs::normalise)
            .filter(|k| !self.by_path.contains_key(k) && seen.insert(k.clone()))
            .collect()
    }

    /// Adds textures decoded elsewhere ([`decode_textures`] of `keys`, possibly on a
    /// worker thread), in key order; a key already loaded meanwhile is skipped, a failed one
    /// is logged and remembered as for [`Self::load`]. Returns the number added.
    pub fn add_decoded(
        &mut self,
        keys: Vec<String>,
        decoded: Vec<Result<Texture, String>>,
    ) -> usize {
        let mut added = 0;
        for (key, result) in keys.into_iter().zip(decoded) {
            if self.by_path.contains_key(&key) {
                continue;
            }
            let id = match result {
                Ok(t) => {
                    added += 1;
                    Some(self.insert(t))
                }
                Err(err) => {
                    tracing::warn!(path = %key, %err, "ui: texture not loaded");
                    None
                }
            };
            self.by_path.insert(key, id);
        }
        added
    }

    /// Loads (once) every TGA of `paths` not loaded yet, decoding on all cores
    /// ([`decode_textures`]); the ids follow the order of `paths`, so the result does not
    /// depend on the thread count. Returns the number of textures added.
    pub fn load_many<'a>(&mut self, vfs: &Vfs, paths: impl IntoIterator<Item = &'a str>) -> usize {
        let keys = self.missing(paths);
        let decoded = decode_textures(vfs, &keys);
        self.add_decoded(keys, decoded)
    }

    /// True if the texture at `path` was loaded (or tried and failed).
    pub fn is_loaded(&self, path: &str) -> bool {
        self.by_path.contains_key(&opensh_vfs::normalise(path))
    }

    /// Adds a texture and returns its id.
    pub fn insert(&mut self, texture: Texture) -> TextureId {
        let crops = self.field_requests.get(&texture.path).cloned();
        let (tw, th) = (texture.width(), texture.height());
        self.textures.push(texture);
        let id = TextureId(self.textures.len() as u32 - 1);
        if let Some(crops) = crops {
            let rects: Vec<TexelRect> = crops
                .iter()
                .filter_map(|c| {
                    let (w, h) = (tw as f32, th as f32);
                    TexelRect::from_src(c[0] * w, c[1] * h, c[2] * w, c[3] * h, tw, th)
                })
                .collect();
            self.add_fields(id, &rects);
        }
        id
    }

    /// A texture by id.
    pub fn get(&self, id: TextureId) -> Option<&Texture> {
        self.textures.get(id.0 as usize)
    }

    /// Frees the CPU pixels of the textures loaded from files for which `uploaded` is true
    /// (for a GPU-only interface, once they are on the GPU, `GpuUi::is_uploaded`;
    /// `documentation/game/memory.md`). Sizes stay; nothing on the GPU path
    /// reads the pixels again (turning items are turned by the GPU).
    pub fn release_pixels(&mut self, uploaded: impl Fn(TextureId) -> bool) {
        for i in 0..self.textures.len() {
            let id = TextureId(i as u32);
            let t = &self.textures[i];
            let from_file = self.by_path.get(&t.path) == Some(&Some(id));
            if from_file && uploaded(id) {
                for level in &mut self.textures[i].levels {
                    level.pixels = Vec::new();
                }
            }
        }
    }

    /// The bounds of the opaque art of the TGA at `path` within `crop` (shares of the
    /// picture), in texels from the crop's corner; `None` without any. Measured once; the
    /// file is decoded again when its pixels are already freed ([`Self::release_pixels`]).
    pub fn art_bounds(
        &mut self,
        vfs: &Vfs,
        path: &str,
        crop: [f32; 4],
    ) -> Option<crate::tree::Rect> {
        let key = (opensh_vfs::normalise(path), crop.map(f32::to_bits));
        if let Some(known) = self.art.get(&key) {
            return *known;
        }
        let held = self.by_path.get(&key.0).copied().flatten();
        let bounds = match held.filter(|&id| self.has_pixels(id)) {
            Some(id) => self.get(id).and_then(|t| opaque_bounds(t, crop)),
            None => read_texture(vfs, &key.0)
                .ok()
                .and_then(|t| opaque_bounds(&t, crop)),
        };
        self.art.insert(key, bounds);
        bounds
    }

    /// Marks a texture as a font atlas fit for crisp text ([`crisp_text_atlas`]); the GPU
    /// backend tells the renderer when it uploads it.
    pub fn mark_text(&mut self, id: TextureId) {
        self.text.insert(id);
    }

    /// True if the texture is a font atlas fit for crisp text
    /// (`opensh_render::GraphicsSettings::crisp_text`).
    pub fn is_text(&self, id: TextureId) -> bool {
        self.text.contains(&id)
    }

    /// True if the texture's pixels are in memory.
    pub fn has_pixels(&self, id: TextureId) -> bool {
        self.get(id)
            .is_some_and(|t| t.levels.first().is_some_and(|l| !l.pixels.is_empty()))
    }

    /// Bytes of all textures held (all levels).
    pub fn bytes(&self) -> usize {
        self.textures.iter().map(Texture::bytes).sum::<usize>()
            + self.fields.values().map(ShapeField::bytes).sum::<usize>()
    }

    /// Number of textures loaded (ids are `0..len`).
    pub fn len(&self) -> usize {
        self.textures.len()
    }

    /// `true` when no texture is loaded.
    pub fn is_empty(&self) -> bool {
        self.textures.is_empty()
    }
}

/// One glyph: atlas rectangle in pixels (clamped to the atlas).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GlyphRect {
    /// Left.
    pub x: f32,
    /// Top (from the top of the displayed image).
    pub y: f32,
    /// Width.
    pub w: f32,
    /// Height.
    pub h: f32,
}

/// A bitmap font ready for layout.
///
/// Metrics from the glyph table (`notes/formats/off.md`): a glyph's advance is its
/// rectangle's width plus the header's letter spacing; line height = the tallest glyph
/// plus the header's line gap; the space (no face of the data has one) is as wide as glyph
/// 127, else the digit `0`, else half the widest glyph (*reference*); a code without a
/// glyph advances like a space (ours).
#[derive(Debug, Clone)]
pub struct BitmapFont {
    /// The atlas.
    pub texture: TextureId,
    glyphs: Box<[Option<GlyphRect>; 256]>,
    /// Line height in font pixels (tallest glyph + line gap).
    pub line_height: f32,
    /// Width of a space in font pixels (without the letter spacing).
    pub space: f32,
    /// Letter spacing in font pixels, added after every glyph (*data*: the glyph table's
    /// header).
    pub spacing: f32,
    /// Extra line gap in font pixels, part of [`BitmapFont::line_height`] (*data*: the
    /// glyph table's header).
    pub line_gap: f32,
}

impl BitmapFont {
    /// Builds the font from its table and atlas size.
    pub fn new(table: &off::Font, texture: TextureId, atlas_w: u32, atlas_h: u32) -> BitmapFont {
        let mut glyphs: Box<[Option<GlyphRect>; 256]> = Box::new([None; 256]);
        for g in &table.glyphs {
            let x0 = g.x.min(atlas_w);
            let y0 = g.y.min(atlas_h);
            let x1 = (g.x + g.width).min(atlas_w);
            let y1 = (g.y + g.height).min(atlas_h);
            if x1 > x0 && y1 > y0 {
                glyphs[g.code as usize] = Some(GlyphRect {
                    x: x0 as f32,
                    y: y0 as f32,
                    w: (x1 - x0) as f32,
                    h: (y1 - y0) as f32,
                });
            }
        }
        // The typographic quotes of the data's texts (German „ “ ‘ ’, GWX's ”, French ’)
        // that no face of the data has: the plain marks (ours; a no-break space advances
        // like any code without a glyph, by a space).
        for (code, plain) in [
            (0x84, b'"'),
            (0x91, b'\''),
            (0x92, b'\''),
            (0x93, b'"'),
            (0x94, b'"'),
        ] {
            if glyphs[code].is_none() {
                glyphs[code] = glyphs[usize::from(plain)];
            }
        }
        // The space: glyph 127's width, else the digit 0's, else half the widest glyph's
        // (the table's rectangles, not the clamped ones; *reference*).
        let width_of = |code: u8| {
            table
                .glyphs
                .iter()
                .find(|g| g.code == code && g.width > 0)
                .map(|g| g.width as f32)
        };
        let widest = table.glyphs.iter().map(|g| g.width).max().unwrap_or(0);
        let space = width_of(0x7F)
            .or_else(|| width_of(b'0'))
            .unwrap_or(widest as f32 * 0.5);
        BitmapFont {
            texture,
            glyphs,
            line_height: table.line_height() as f32,
            space,
            spacing: table.spacing as f32,
            line_gap: table.line_gap as f32,
        }
    }

    /// The glyph for a cp1252 code.
    pub fn glyph(&self, code: u8) -> Option<GlyphRect> {
        self.glyphs[code as usize]
    }

    /// The atlas rectangles of the glyphs (each once), in level-0 texels.
    pub fn glyph_rects(&self) -> Vec<TexelRect> {
        let mut out: Vec<TexelRect> = Vec::new();
        for g in self.glyphs.iter().flatten() {
            let r = TexelRect {
                x: g.x as u32,
                y: g.y as u32,
                w: g.w as u32,
                h: g.h as u32,
            };
            if !out.contains(&r) {
                out.push(r);
            }
        }
        out
    }

    /// Width of a code's own cell in font pixels, without the letter spacing: the glyph's
    /// rectangle, the space's width for a space or a code without a glyph. A glyph whose
    /// pen position plus this passes a box's right edge does not fit.
    pub fn ink(&self, code: u8) -> f32 {
        match self.glyph(code) {
            Some(g) if code != b' ' => g.w,
            _ => self.space,
        }
    }

    /// Pen advance of a code in font pixels: [`BitmapFont::ink`] plus the letter spacing.
    pub fn advance(&self, code: u8) -> f32 {
        self.ink(code) + self.spacing
    }

    /// Width of one line of cp1252 codes in font pixels: the sum of the advances (the
    /// letter spacing after every glyph, the last one's too).
    pub fn line_width(&self, codes: &[u8]) -> f32 {
        codes.iter().map(|&c| self.advance(c)).sum()
    }

    /// Width a line is aligned by (centred or right-aligned): [`BitmapFont::line_width`]
    /// less one letter spacing (*reference*).
    pub fn align_width(&self, codes: &[u8]) -> f32 {
        if codes.is_empty() {
            0.0
        } else {
            self.line_width(codes) - self.spacing
        }
    }
}

/// Fonts by layout font id, loaded on first use.
#[derive(Debug, Default)]
pub struct FontStore {
    fonts: HashMap<u32, Option<BitmapFont>>,
}

impl FontStore {
    /// The font with layout id `id` (`[Fonts]`), loading its table and atlas once.
    pub fn load(
        &mut self,
        vfs: &Vfs,
        layout: &MenuLayout,
        textures: &mut TextureStore,
        id: u32,
    ) -> Option<&BitmapFont> {
        self.fonts
            .entry(id)
            .or_insert_with(|| Self::read(vfs, layout, textures, id))
            .as_ref()
    }

    /// The font with layout id `id` if it is loaded (`None` before [`FontStore::load`]).
    pub fn get(&self, id: u32) -> Option<&BitmapFont> {
        self.fonts.get(&id).and_then(Option::as_ref)
    }

    /// Loads every font of the layout (`[Fonts]`) not loaded yet, the atlases decoded in
    /// parallel ([`TextureStore::load_many`]).
    pub fn load_all(&mut self, vfs: &Vfs, layout: &MenuLayout, textures: &mut TextureStore) {
        textures.load_many(vfs, layout.fonts.iter().map(|f| f.path.as_str()));
        for f in &layout.fonts {
            self.load(vfs, layout, textures, f.id);
        }
    }

    fn read(
        vfs: &Vfs,
        layout: &MenuLayout,
        textures: &mut TextureStore,
        id: u32,
    ) -> Option<BitmapFont> {
        let r = layout.font(id)?;
        let table = match vfs
            .read(&r.table_path())
            .map_err(|e| e.to_string())
            .and_then(|b| off::Font::parse(&b).map_err(|e| e.to_string()))
        {
            Ok(t) => t,
            Err(err) => {
                tracing::warn!(font = id, %err, "ui: font table not loaded");
                return None;
            }
        };
        let tex = textures.load(vfs, &r.path)?;
        let t = textures.get(tex)?;
        let font = BitmapFont::new(&table, tex, t.width(), t.height());
        if t.levels
            .first()
            .is_some_and(|l| crisp_text_atlas(&l.pixels))
        {
            textures.mark_text(tex);
            // Glyphs drawn sharp when magnified (`crate::field`).
            textures.add_fields(tex, &font.glyph_rects());
        }
        Some(font)
    }
}

/// True if a font atlas (RGBA8) holds opaque glyphs with anti-aliased edges, which crisp
/// text keeps as they are only sharper: of the texels with some coverage (alpha above
/// 0.1), the 95th percentile is at least 0.85. Faces drawn see-through (one stock face's
/// strokes are mostly half transparent) keep the soft filter: a cut at one half would
/// thin them out. `documentation/rendering/ui-scaling.md`.
pub fn crisp_text_atlas(pixels: &[u8]) -> bool {
    let mut counts = [0u32; 256];
    for p in pixels.chunks_exact(4) {
        counts[usize::from(p[3])] += 1;
    }
    let covered: u32 = counts[26..].iter().sum();
    if covered == 0 {
        return false;
    }
    // Texels at 0.85 (217) or above must be more than 5 % of the covered ones.
    let solid: u32 = counts[217..].iter().sum();
    solid * 20 > covered
}

/// Loads the string table for `lang` (`data/Menu/<lang>_menu.txt`, ids it lacks from the
/// English table; `opensh_assets::language::load_menu_table`).
pub fn load_strings(vfs: &Vfs, lang: &str) -> StringTable {
    opensh_assets::language::load_menu_table(vfs, lang)
}

/// The path stem of the data's officer face pictures `Off0<a><b>` (no extension; `a` 1..3
/// the face, `b` 1..4: brown or blue jacket, without or with the peaked cap; read from the
/// pictures). `<stem>.tga` is the photograph, `<stem>_0.tga` the portrait strip.
pub fn officer_face_stem(face: usize, kind: usize) -> String {
    format!("data/menu/data/ofaces/off0{face}{kind}")
}

#[cfg(test)]
mod tests;
