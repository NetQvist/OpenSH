//! Images, bitmap fonts and strings of the 2D interface, loaded through the VFS.
//!
//! Textures are decoded once ([`opensh_formats::tga`]) and get a full sRGB-correct,
//! alpha-weighted mip chain ([`opensh_render::mipmap`]) for downscaling. Fonts are the
//! `.off` glyph table plus its same-stem `.tga` atlas (`notes/formats/off.md`).

use std::collections::HashMap;

use opensh_formats::menu::{MenuLayout, StringTable};
use opensh_formats::off;
use opensh_formats::tga;
use opensh_render::ColorSpace;
use opensh_render::mipmap::{self, MipLevel};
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
    /// `documentation/architecture.md`, "Memory"). Sizes stay; nothing on the GPU path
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
/// Metrics not stored in the file (`notes/formats/off.md`): line height = the tallest
/// glyph; advance = the glyph's rectangle width, with no letter spacing (the original's
/// station titles measure exactly their glyphs' widths, `BRIDGE` 44 px; the rectangles are
/// cut tight to the ink, and the one face with a built-in gap carries it in its
/// rectangles); space = the common width of a fixed-pitch face, else the width of the
/// digit `0` (fitted: 8 px in the titles' face, as observed between words), else 40 % of
/// the line height.
#[derive(Debug, Clone)]
pub struct BitmapFont {
    /// The atlas.
    pub texture: TextureId,
    glyphs: Box<[Option<GlyphRect>; 256]>,
    /// Line height in font pixels.
    pub line_height: f32,
    /// Width of a space in font pixels.
    pub space: f32,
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
        let line_height = table.line_height() as f32;
        let mut widths: HashMap<u32, usize> = HashMap::new();
        for g in &table.glyphs {
            *widths.entry(g.width).or_default() += 1;
        }
        let (common, count) = widths
            .iter()
            .max_by_key(|(w, n)| (**n, **w))
            .map_or((0, 0), |(w, n)| (*w, *n));
        let fixed = !table.glyphs.is_empty() && count * 10 >= table.glyphs.len() * 9;
        let space = if fixed {
            common as f32
        } else if let Some(zero) = table.glyphs.iter().find(|g| g.code == b'0' && g.width > 0) {
            zero.width as f32
        } else {
            (line_height * 0.4).round().max(2.0)
        };
        BitmapFont {
            texture,
            glyphs,
            line_height,
            space,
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

    /// Advance of a code in font pixels (space or unknown codes advance by `space`).
    pub fn advance(&self, code: u8) -> f32 {
        match self.glyph(code) {
            Some(g) => g.w,
            None => self.space,
        }
    }

    /// Width of one line of cp1252 codes in font pixels.
    pub fn line_width(&self, codes: &[u8]) -> f32 {
        codes.iter().map(|&c| self.advance(c)).sum()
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
mod tests {
    use super::*;
    use opensh_formats::off::Glyph;

    /// `TexFmt=0x5` pictures: 4 bits per channel, rounded (the crew boxes' alpha 127 to
    /// 7/15, the squares' frame 199 to 204, as on the observer's crew screens).
    #[test]
    fn rgba4_rounds_to_sixteen_levels() {
        let mut px = [0, 127, 199, 255, 8, 9, 247, 128];
        to_rgba4(&mut px);
        assert_eq!(px, [0, 119, 204, 255, 0, 17, 255, 136]);
    }

    #[test]
    fn texture_key_prefixes_stack() {
        assert_eq!(key_parts("a/b.tga"), ("a/b.tga", false, false));
        assert_eq!(key_parts("rgba4:a/b.tga"), ("a/b.tga", false, true));
        assert_eq!(key_parts("opaque:rgba4:a/b.tga"), ("a/b.tga", true, true));
        assert_eq!(material_file("rgba4:opaque:a/b.tga"), "a/b.tga");
    }

    fn font(glyphs: Vec<Glyph>) -> BitmapFont {
        BitmapFont::new(&off::Font { flag: 0, glyphs }, TextureId(0), 64, 32)
    }

    fn g(code: u8, x: u32, w: u32, h: u32) -> Glyph {
        Glyph {
            code,
            x,
            y: 0,
            width: w,
            height: h,
        }
    }

    /// A 32-bit TGA declaring no alpha bits keeps its fourth byte as alpha; 24-bit stays
    /// opaque.
    #[test]
    fn interface_tga_fourth_byte_is_alpha() {
        let tga = |depth: u8, px: &[u8]| {
            let mut b = vec![
                0u8, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 1, 0, depth, 0x20,
            ];
            b.extend_from_slice(px);
            b
        };
        let img = decode_tga(tga(32, &[1, 2, 3, 0])).expect("decodes");
        assert_eq!(img.rgba, vec![3, 2, 1, 0]);
        let img = decode_tga(tga(24, &[1, 2, 3])).expect("decodes");
        assert_eq!(img.rgba, vec![3, 2, 1, 255]);
    }

    #[test]
    fn typographic_quotes_borrow_the_plain_marks() {
        let f = font(vec![g(b'"', 0, 3, 8), g(b'\'', 4, 1, 8), g(0x93, 6, 4, 8)]);
        assert_eq!(f.glyph(0x84), f.glyph(b'"'));
        assert_eq!(f.glyph(0x92), f.glyph(b'\''));
        assert_ne!(f.glyph(0x93), f.glyph(b'"'), "a face's own glyph stays");
    }

    #[test]
    fn proportional_metrics() {
        let f = font(vec![
            g(b'A', 0, 7, 10),
            g(b'i', 8, 3, 8),
            g(b'0', 60, 6, 10),
        ]);
        assert_eq!(f.line_height, 10.0);
        // The space is as wide as the digit 0 (its rectangle, not the clamped one).
        assert_eq!(f.space, 6.0);
        // No letter spacing: the advance is the rectangle's width.
        assert_eq!(f.advance(b'A'), 7.0);
        assert_eq!(f.line_width(b"Ai"), 10.0);
        assert_eq!(f.line_width(b"A "), 13.0);
        // Clamped to the atlas: x 60 + 6 > 64.
        assert_eq!(f.glyph(b'0').unwrap().w, 4.0);
        assert_eq!(f.glyph(b'z'), None);
        let f = font(vec![
            g(b'A', 0, 7, 10),
            g(b'i', 8, 3, 8),
            g(b'B', 12, 6, 10),
        ]);
        assert_eq!(f.space, 4.0);
    }

    #[test]
    fn fixed_pitch_metrics() {
        let f = font(
            (0..20)
                .map(|i| g(b'A' + i, u32::from(i) * 3, 3, 5))
                .collect(),
        );
        assert_eq!(f.space, 3.0);
        assert_eq!(f.line_width(b"AB C"), 12.0);
    }

    /// A 32-bit uncompressed top-left TGA of one colour (synthetic fixture).
    fn tga_bytes(w: u16, h: u16) -> Vec<u8> {
        let mut b = vec![0u8, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        b.extend_from_slice(&w.to_le_bytes());
        b.extend_from_slice(&h.to_le_bytes());
        b.extend_from_slice(&[32, 0x28]);
        for _ in 0..u32::from(w) * u32::from(h) {
            b.extend_from_slice(&[0, 0, 255, 255]);
        }
        b
    }

    /// Many textures decode in parallel into the ids a one-by-one load gives; repeats,
    /// loaded and missing paths are handled as by `load`.
    #[test]
    fn load_many_matches_one_by_one() {
        let dir = std::env::temp_dir().join(format!("opensh-ui-many-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let names: Vec<String> = (0..12).map(|i| format!("t{i}.tga")).collect();
        for (i, n) in names.iter().enumerate() {
            std::fs::write(dir.join(n), tga_bytes(4 + i as u16, 2)).unwrap();
        }
        let vfs = Vfs::new([&dir]).unwrap();
        let mut one = TextureStore::default();
        for n in &names {
            one.load(&vfs, n);
        }
        let mut many = TextureStore::default();
        let first = many.load(&vfs, &names[3]).unwrap();
        let mut paths: Vec<&str> = names.iter().map(String::as_str).collect();
        paths.push("T5.TGA");
        paths.push("missing.tga");
        assert_eq!(
            many.missing(paths.iter().copied()).len(),
            12,
            "11 new and the missing one"
        );
        assert_eq!(many.load_many(&vfs, paths.iter().copied()), 11);
        assert!(many.is_loaded("missing.tga"), "a failure is remembered");
        assert_eq!(many.load(&vfs, &names[3]), Some(first));
        for n in &names {
            let a = {
                let id = one.load(&vfs, n).unwrap();
                one.get(id).unwrap()
            };
            let b = {
                let id = many.load(&vfs, n).unwrap();
                many.get(id).unwrap()
            };
            assert_eq!(
                (a.width(), a.levels.len()),
                (b.width(), b.levels.len()),
                "{n}"
            );
        }
        assert_eq!(many.load_many(&vfs, paths.iter().copied()), 0, "all loaded");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn released_pixels_of_uploaded_files() {
        let dir = std::env::temp_dir().join(format!("opensh-ui-release-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("needle.tga"), tga_bytes(64, 4)).unwrap();
        std::fs::write(dir.join("panel.tga"), tga_bytes(32, 32)).unwrap();
        let vfs = Vfs::new([&dir]).unwrap();
        let mut store = TextureStore::default();
        let needle = store.load(&vfs, "needle.tga").unwrap();
        let panel = store.load(&vfs, "panel.tga").unwrap();
        let made = store.insert(Texture::from_rgba("made", 2, 2, vec![255; 16]));
        let full = store.bytes();
        store.release_pixels(|_| false);
        assert_eq!(store.bytes(), full, "nothing uploaded, nothing freed");
        store.release_pixels(|id| id == needle);
        assert!(!store.has_pixels(needle));
        assert!(store.has_pixels(panel));
        // All levels go, sizes stay; textures not from files keep their pixels.
        store.release_pixels(|_| true);
        assert_eq!(store.bytes(), store.get(made).unwrap().bytes());
        assert_eq!(store.get(needle).unwrap().width(), 64);
        assert_eq!(store.get(needle).unwrap().levels.len(), 7);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn texture_mips() {
        let t = Texture::from_rgba("x", 4, 2, vec![255; 32]);
        assert_eq!(t.levels.len(), 3);
        assert_eq!((t.width(), t.height()), (4, 2));
        let mut store = TextureStore::default();
        let id = store.insert(t);
        assert_eq!(store.get(id).unwrap().levels[2].width, 1);
    }

    #[test]
    fn crisp_text_only_for_atlases_of_opaque_glyphs() {
        // Texels by alpha: empty ones, an anti-aliased rim and opaque cores.
        let atlas = |rim: u8, core: u8, cores: usize| {
            let mut px = vec![[255, 255, 255, 0]; 100];
            px.extend(std::iter::repeat_n([255, 255, 255, rim], 40));
            px.extend(std::iter::repeat_n([255, 255, 255, core], cores));
            px.concat()
        };
        assert!(crisp_text_atlas(&atlas(128, 255, 10)));
        // See-through strokes: the cores are only half covered.
        assert!(!crisp_text_atlas(&atlas(60, 140, 60)));
        // Hardly any opaque texel (under 5 % of the covered ones).
        assert!(!crisp_text_atlas(&atlas(128, 255, 2)));
        assert!(!crisp_text_atlas(&[0; 64]));
        let mut store = TextureStore::default();
        let id = store.insert(Texture::from_rgba("f.tga", 1, 1, vec![255; 4]));
        assert!(!store.is_text(id));
        store.mark_text(id);
        assert!(store.is_text(id));
    }
}
