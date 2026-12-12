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

    /// Width of level 0.
    pub fn width(&self) -> u32 {
        self.levels[0].width
    }

    /// Height of level 0.
    pub fn height(&self) -> u32 {
        self.levels[0].height
    }
}

/// All textures loaded so far, by normalised path, and the rotated sprites made from them.
#[derive(Debug, Default)]
pub struct TextureStore {
    textures: Vec<Texture>,
    /// Per texture: bumped when its slot gets a new image (a rotated sprite replaced), so a
    /// GPU copy knows to upload it again.
    generations: Vec<u32>,
    by_path: HashMap<String, Option<TextureId>>,
    /// Rotated sprites: their slot and when they were last asked for.
    rotated: HashMap<RotationKey, (TextureId, u64)>,
    /// Textures below this id were offered to [`TextureStore::release_pixels`].
    released_upto: usize,
    /// Bytes of the rotated sprites (all levels).
    rotated_bytes: usize,
    tick: u64,
}

/// Cache key of a rotated sprite: base texture, crop and size bits, angle in quarter degrees.
type RotationKey = (TextureId, [u32; 4], [u32; 2], i32);

/// Angle step of the rotated-sprite cache in degrees.
pub const ROTATION_STEP_DEG: f32 = 0.25;
/// Most bytes of rotated sprites kept (all mip levels): beyond it the least recently used
/// sprite's slot takes the new one. *Our choice*: every needle on a page at a few angles;
/// without a cap a gauge sweeping its dial left up to 1440 sprites behind
/// (`documentation/architecture.md`, "Memory").
pub const ROTATED_BYTES: usize = 16 << 20;

impl TextureStore {
    /// Loads (once) the TGA at `path`; `None` if missing or undecodable (logged once).
    pub fn load(&mut self, vfs: &Vfs, path: &str) -> Option<TextureId> {
        let key = opensh_vfs::normalise(path);
        if let Some(id) = self.by_path.get(&key) {
            return *id;
        }
        let id = match vfs
            .read(&key)
            .map_err(|e| e.to_string())
            .and_then(|bytes| tga::decode(&bytes).map_err(|e| e.to_string()))
        {
            Ok(img) => Some(self.insert(Texture::from_rgba(&key, img.width, img.height, img.rgba))),
            Err(err) => {
                tracing::warn!(path = %key, %err, "ui: texture not loaded");
                None
            }
        };
        self.by_path.insert(key, id);
        id
    }

    /// Adds a texture and returns its id.
    pub fn insert(&mut self, texture: Texture) -> TextureId {
        self.textures.push(texture);
        self.generations.push(0);
        TextureId(self.textures.len() as u32 - 1)
    }

    /// A texture by id.
    pub fn get(&self, id: TextureId) -> Option<&Texture> {
        self.textures.get(id.0 as usize)
    }

    /// A sprite for `Display=5` items (needles, knobs): the `src` crop of `base` (texels,
    /// negative sizes mirror) stretched to `size` (canvas pixels) and turned by `degrees`
    /// clockwise about its centre, in a square texture whose side is the size's diagonal
    /// (so nothing is cut at any angle). Draw it centred on the item, scaled like the
    /// item. Cached per angle step ([`ROTATION_STEP_DEG`]); the renderer neutral draw list
    /// has no rotation, so both backends draw the cached sprite axis-aligned.
    pub fn rotated(
        &mut self,
        base: TextureId,
        src: [f32; 4],
        size: [f32; 2],
        degrees: f32,
    ) -> Option<TextureId> {
        let q = (degrees.rem_euclid(360.0) / ROTATION_STEP_DEG).round() as i32;
        let key = (base, src.map(f32::to_bits), size.map(f32::to_bits), q);
        self.tick += 1;
        let tick = self.tick;
        if let Some((id, used)) = self.rotated.get_mut(&key) {
            *used = tick;
            return Some(*id);
        }
        let tex = self.get(base)?;
        let (w, h) = (size[0].max(1.0), size[1].max(1.0));
        let side = (w.hypot(h).ceil() as u32).clamp(1, 4096);
        let pixels = rotate_sprite(
            &tex.levels[0],
            src,
            w,
            h,
            side,
            q as f32 * ROTATION_STEP_DEG,
        );
        let sprite = Texture::from_rgba(&tex.path, side, side, pixels);
        let bytes = sprite.bytes();
        // Over the cap: the least recently used sprite gives up its slot.
        let reuse = if self.rotated_bytes + bytes > ROTATED_BYTES {
            self.rotated
                .iter()
                .min_by_key(|(_, (_, used))| *used)
                .map(|(k, (id, _))| (*k, *id))
        } else {
            None
        };
        let id = match reuse {
            Some((old, id)) => {
                self.rotated.remove(&old);
                let slot = id.0 as usize;
                self.rotated_bytes -= self.textures[slot].bytes();
                self.textures[slot] = sprite;
                self.generations[slot] += 1;
                id
            }
            None => self.insert(sprite),
        };
        self.rotated_bytes += bytes;
        self.rotated.insert(key, (id, tick));
        Some(id)
    }

    /// Frees the CPU pixels of the textures loaded from files with ids below `upto` (for a
    /// GPU-only interface once they are uploaded; `documentation/architecture.md`,
    /// "Memory"). Sizes stay; [`TextureStore::restore_pixels`] reads one again when it is
    /// needed on the CPU (a needle's base for [`TextureStore::rotated`]). Rotated sprites
    /// keep theirs (they are made, not read).
    pub fn release_pixels(&mut self, upto: usize) {
        let upto = upto.min(self.textures.len());
        for i in self.released_upto..upto {
            let t = &self.textures[i];
            if self.by_path.get(&t.path) == Some(&Some(TextureId(i as u32))) {
                for level in &mut self.textures[i].levels {
                    level.pixels = Vec::new();
                }
            }
        }
        self.released_upto = self.released_upto.max(upto);
    }

    /// True if the texture's pixels are in memory.
    pub fn has_pixels(&self, id: TextureId) -> bool {
        self.get(id)
            .is_some_and(|t| t.levels.first().is_some_and(|l| !l.pixels.is_empty()))
    }

    /// Reads a texture released by [`TextureStore::release_pixels`] again from its file;
    /// false if it cannot.
    pub fn restore_pixels(&mut self, vfs: &Vfs, id: TextureId) -> bool {
        if self.has_pixels(id) {
            return true;
        }
        let Some(path) = self.get(id).map(|t| t.path.clone()) else {
            return false;
        };
        match vfs
            .read(&path)
            .map_err(|e| e.to_string())
            .and_then(|bytes| tga::decode(&bytes).map_err(|e| e.to_string()))
        {
            Ok(img) => {
                self.textures[id.0 as usize] =
                    Texture::from_rgba(&path, img.width, img.height, img.rgba);
                true
            }
            Err(err) => {
                tracing::warn!(%path, %err, "ui: texture not read again");
                false
            }
        }
    }

    /// The generation of a texture's slot: it changes when the slot gets a new image.
    pub fn generation(&self, id: TextureId) -> u32 {
        self.generations.get(id.0 as usize).copied().unwrap_or(0)
    }

    /// Bytes of all textures held (all levels).
    pub fn bytes(&self) -> usize {
        self.textures.iter().map(Texture::bytes).sum()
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

/// Renders the rotated sprite of [`TextureStore::rotated`]: bilinear, premultiplied, inside
/// the crop window only; output straight-alpha RGBA8.
fn rotate_sprite(level: &MipLevel, src: [f32; 4], w: f32, h: f32, side: u32, deg: f32) -> Vec<u8> {
    let [sx, sy, sw, sh] = src;
    let (lw, lh) = (level.width as f32, level.height as f32);
    // Sampling window in texels (mirrored crops have negative sizes).
    let (wx0, wx1) = (sx.min(sx + sw).max(0.0), sx.max(sx + sw).min(lw));
    let (wy0, wy1) = (sy.min(sy + sh).max(0.0), sy.max(sy + sh).min(lh));
    let texel = |x: i64, y: i64| -> [f32; 4] {
        let x = x.clamp(wx0 as i64, (wx1 as i64 - 1).max(wx0 as i64)) as usize;
        let y = y.clamp(wy0 as i64, (wy1 as i64 - 1).max(wy0 as i64)) as usize;
        let i = (y * level.width as usize + x) * 4;
        let p = &level.pixels[i..i + 4];
        let a = f32::from(p[3]) / 255.0;
        [
            f32::from(p[0]) * a,
            f32::from(p[1]) * a,
            f32::from(p[2]) * a,
            a,
        ]
    };
    let (sin, cos) = (-deg.to_radians()).sin_cos();
    let c = side as f32 * 0.5;
    let mut out = vec![0u8; side as usize * side as usize * 4];
    for oy in 0..side {
        for ox in 0..side {
            let (dx, dy) = (ox as f32 + 0.5 - c, oy as f32 + 0.5 - c);
            // Back-rotate into the unrotated item (origin top-left).
            let ix = dx * cos - dy * sin + w * 0.5;
            let iy = dx * sin + dy * cos + h * 0.5;
            if ix < 0.0 || iy < 0.0 || ix >= w || iy >= h {
                continue;
            }
            let u = sx + ix / w * sw - 0.5;
            let v = sy + iy / h * sh - 0.5;
            let (x0, y0) = (u.floor(), v.floor());
            let (fx, fy) = (u - x0, v - y0);
            let (x0, y0) = (x0 as i64, y0 as i64);
            let p00 = texel(x0, y0);
            let p10 = texel(x0 + 1, y0);
            let p01 = texel(x0, y0 + 1);
            let p11 = texel(x0 + 1, y0 + 1);
            let px: [f32; 4] = std::array::from_fn(|k| {
                let top = p00[k] + (p10[k] - p00[k]) * fx;
                let bottom = p01[k] + (p11[k] - p01[k]) * fx;
                top + (bottom - top) * fy
            });
            let i = (oy as usize * side as usize + ox as usize) * 4;
            if px[3] > 0.0 {
                for k in 0..3 {
                    out[i + k] = (px[k] / px[3]).round().clamp(0.0, 255.0) as u8;
                }
                out[i + 3] = (px[3] * 255.0).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
    out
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
/// Metrics not stored in the file are ours (`off.md`, open questions): line height = the
/// tallest glyph; advance = glyph width, plus 1 px letter spacing for proportional faces
/// (their atlas packs glyphs with a 1 px gap); space = the common width of a fixed-pitch
/// face, else 40 % of the line height.
#[derive(Debug, Clone)]
pub struct BitmapFont {
    /// The atlas.
    pub texture: TextureId,
    glyphs: Box<[Option<GlyphRect>; 256]>,
    /// Line height in font pixels.
    pub line_height: f32,
    /// Width of a space in font pixels.
    pub space: f32,
    /// Extra advance after each glyph.
    pub spacing: f32,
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
        let (space, spacing) = if fixed {
            (common as f32, 0.0)
        } else {
            ((line_height * 0.4).round().max(2.0), 1.0)
        };
        BitmapFont {
            texture,
            glyphs,
            line_height,
            space,
            spacing,
        }
    }

    /// The glyph for a cp1252 code.
    pub fn glyph(&self, code: u8) -> Option<GlyphRect> {
        self.glyphs[code as usize]
    }

    /// Advance of a code in font pixels (space or unknown codes advance by `space`).
    pub fn advance(&self, code: u8) -> f32 {
        match self.glyph(code) {
            Some(g) => g.w + self.spacing,
            None => self.space,
        }
    }

    /// Width of one line of cp1252 codes in font pixels.
    pub fn line_width(&self, codes: &[u8]) -> f32 {
        let w: f32 = codes.iter().map(|&c| self.advance(c)).sum();
        // No spacing after the last glyph.
        if codes.last().is_some_and(|&c| self.glyph(c).is_some()) {
            w - self.spacing
        } else {
            w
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
        Some(BitmapFont::new(&table, tex, t.width(), t.height()))
    }
}

/// Loads the string table for `lang` (`data/Menu/<lang>_menu.txt`), falling back to `en`;
/// empty if neither exists.
pub fn load_strings(vfs: &Vfs, lang: &str) -> StringTable {
    for l in [lang, "en"] {
        if let Ok(bytes) = vfs.read(&format!("data/Menu/{l}_menu.txt")) {
            return StringTable::parse(&bytes);
        }
    }
    tracing::warn!(lang, "ui: no menu string table");
    StringTable::default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use opensh_formats::off::Glyph;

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

    #[test]
    fn proportional_metrics() {
        let f = font(vec![
            g(b'A', 0, 7, 10),
            g(b'i', 8, 3, 8),
            g(b'0', 60, 6, 10),
        ]);
        assert_eq!(f.line_height, 10.0);
        assert_eq!(f.space, 4.0);
        assert_eq!(f.advance(b'A'), 8.0);
        assert_eq!(f.line_width(b"Ai"), 11.0);
        assert_eq!(f.line_width(b"A "), 12.0);
        // Clamped to the atlas: x 60 + 6 > 64.
        assert_eq!(f.glyph(b'0').unwrap().w, 4.0);
        assert_eq!(f.glyph(b'z'), None);
    }

    #[test]
    fn fixed_pitch_metrics() {
        let f = font(
            (0..20)
                .map(|i| g(b'A' + i, u32::from(i) * 3, 3, 5))
                .collect(),
        );
        assert_eq!(f.space, 3.0);
        assert_eq!(f.spacing, 0.0);
        assert_eq!(f.line_width(b"AB C"), 12.0);
    }

    #[test]
    fn rotated_sprites_turn_clockwise_and_cache() {
        // A 4x1 bar: left half red, right half blue.
        let mut px = Vec::new();
        for x in 0..4 {
            px.extend_from_slice(if x < 2 {
                &[255, 0, 0, 255]
            } else {
                &[0, 0, 255, 255]
            });
        }
        let mut store = TextureStore::default();
        let base = store.insert(Texture::from_rgba("bar", 4, 1, px));
        let id = store
            .rotated(base, [0.0, 0.0, 4.0, 1.0], [4.0, 1.0], 90.0)
            .unwrap();
        let t = store.get(id).unwrap();
        assert_eq!(t.width(), 5, "diagonal of 4x1, rounded up");
        let at = |x: usize, y: usize| {
            let i = (y * 5 + x) * 4;
            t.levels[0].pixels[i..i + 4].to_vec()
        };
        // Turned 90 degrees clockwise: the left (red) end now points up.
        assert_eq!(at(2, 1)[0], 255);
        assert_eq!(at(2, 3)[2], 255);
        assert_eq!(at(0, 0)[3], 0, "corners stay empty");
        let again = store.rotated(base, [0.0, 0.0, 4.0, 1.0], [4.0, 1.0], 90.1);
        assert_eq!(again, Some(id), "same angle step");
    }

    #[test]
    fn rotated_sprites_reuse_slots_beyond_the_cap() {
        let mut store = TextureStore::default();
        let base = store.insert(Texture::from_rgba("needle", 64, 4, vec![255; 64 * 4 * 4]));
        // A 400 x 400 needle sprite (~0.85 MB with mips): a full sweep would hold 1440.
        let mut slots = std::collections::HashSet::new();
        for step in 0..400 {
            let id = store
                .rotated(base, [0.0, 0.0, 64.0, 4.0], [280.0, 280.0], step as f32)
                .unwrap();
            slots.insert(id);
        }
        assert!(store.rotated_bytes <= ROTATED_BYTES);
        assert!(store.len() < 40, "{} textures", store.len());
        // A reused slot has a new generation; the base keeps its own.
        assert!(slots.iter().any(|&id| store.generation(id) > 0));
        assert_eq!(store.generation(base), 0);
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
}
