//! Animated textures: the `AnimatedTexture` controller's flip-book over a sheet of tiles
//! (`notes/formats/controllers/dat-rendering.md`, "`AnimatedTexture`";
//! `documentation/rendering/texture-animation.md`).
//!
//! A node carrying the controller steps its materials' texture through the first
//! `Tiles_number` tiles of an `XTiles` × `YTiles` grid, row by row from the top left, at
//! `Speed` tiles a second (*reference*). [`TextureAnimation::frame_at`] gives the tile shown
//! at a world-clock time and [`TextureAnimation::uv_transform`] the shift the renderer adds
//! to the texture's UVs: a translation by (column / `XTiles`, row / `YTiles`) only, the
//! mesh's own UVs spanning one tile (*reference*). Both are pure functions of the time
//! (deterministic, paused with the clock that drives them).
//!
//! The packs' flag library carries the controller over a single picture of the flag whose
//! UVs cover the whole picture: at its `Speed` (about 0.0009 tiles a second) the flag shows
//! its picture shifted by half a tile once the first step comes, about 1,111 s into the
//! game. [`TextureAnimation::is_sheet`] tells a real sheet from such a picture, for
//! inspection only.
//!
//! The caustics picture (`crate::caustics`) uses the same clock as a flip-book whose bands
//! are scaled into view ([`TextureAnimation::sheet_transform`]).

use glam::Vec4;
use opensh_formats::controllers::{self, Value};
use opensh_formats::scene::Controller;

use crate::textures::TextureAsset;

/// Most a tile may differ from the next one, on average per channel (0..1) over an
/// 8 × 8 box-filtered copy, for the texture to count as a sheet of frames
/// ([`TextureAnimation::is_sheet`], an inspection aid). Measured: the caustics sheet's four
/// frames 0.003–0.004, the packs' flag pictures' quarters 0.13–0.26 (*ours*).
pub const SHEET_TILE_DIFFERENCE: f32 = 0.08;

/// The controller class.
pub const CLASS: &str = "AnimatedTexture";

/// The identity UV transform (scale 1, offset 0): what a material without an animation uses.
pub const IDENTITY: Vec4 = Vec4::new(1.0, 1.0, 0.0, 0.0);

/// How the tiles follow each other (`PlayMode`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlayMode {
    /// `0`: first to last, then again from the first.
    Loop,
    /// `1`: the first tile held `StartDelay`, first to last, the last held `ReverseDelay`,
    /// back to the first, and again (time mirrored about the sweep; *reference*; every body
    /// in the data has it).
    PingPong,
}

/// Which texture of the material the tiles step through (`TexUnit`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TexUnit {
    /// `0`: the base texture (first UV set).
    Base,
    /// `1`: the second texture stage: the light map (second UV set). A material without
    /// one shows no change.
    Second,
}

/// One `AnimatedTexture` controller, decoded.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TextureAnimation {
    /// Tile columns and rows of the sheet (`XTiles`, `YTiles`), at least 1.
    pub tiles: [u32; 2],
    /// Tiles played (`Tiles_number`), 1 ..= columns × rows.
    pub frames: u32,
    /// Tiles a second (`Speed`, *reference* unit).
    pub speed: f64,
    /// Order of the tiles.
    pub mode: PlayMode,
    /// The first tile is held this long (`StartDelay`, seconds, *reference* unit): before
    /// a loop starts, and at the start of every ping-pong cycle.
    pub start_delay_s: f64,
    /// Ping-pong only: how long the last tile is held (`ReverseDelay`, seconds).
    pub reverse_delay_s: f64,
    /// The texture animated.
    pub unit: TexUnit,
}

impl TextureAnimation {
    /// Decodes an `AnimatedTexture` controller; `None` for another class, an undecodable
    /// body or one that animates nothing (fewer than two tiles or no speed).
    pub fn from_controller(c: &Controller) -> Option<Self> {
        if c.class != CLASS {
            return None;
        }
        let body = controllers::decode(c).ok()?;
        let tree = body.tree()?;
        let number = |key: &str| tree.get(key).and_then(Value::as_number).unwrap_or(0.0);
        let tiles = [
            number("XTiles").max(1.0) as u32,
            number("YTiles").max(1.0) as u32,
        ];
        let frames = (number("Tiles_number").max(0.0) as u32).min(tiles[0] * tiles[1]);
        let speed = number("Speed");
        if frames < 2 || speed <= 0.0 || !speed.is_finite() {
            return None;
        }
        Some(Self {
            tiles,
            frames,
            speed,
            mode: if number("PlayMode") as i32 == 1 {
                PlayMode::PingPong
            } else {
                PlayMode::Loop
            },
            start_delay_s: number("StartDelay").max(0.0),
            reverse_delay_s: number("ReverseDelay").max(0.0),
            unit: if number("TexUnit") as i32 == 1 {
                TexUnit::Second
            } else {
                TexUnit::Base
            },
        })
    }

    /// True when `texture` is a sheet of this animation's tiles: every tile looks like the
    /// next ([`SHEET_TILE_DIFFERENCE`]), as frames of one picture do; the quarters of one
    /// picture do not. For inspection: playback does not depend on it.
    pub fn is_sheet(&self, texture: &TextureAsset) -> bool {
        let [cols, rows] = self.tiles;
        let (w, h) = (texture.width / cols, texture.height / rows);
        if w == 0 || h == 0 || texture.rgba.len() < (texture.width * texture.height * 4) as usize {
            return false;
        }
        const N: u32 = 8;
        // 8 × 8 box-filtered RGB of tile `k`.
        let thumb = |k: u32| -> Vec<f32> {
            let (x0, y0) = ((k % cols) * w, (k / cols) * h);
            let mut out = vec![0.0f32; (N * N * 3) as usize];
            let mut count = vec![0u32; (N * N) as usize];
            for y in 0..h {
                for x in 0..w {
                    let cell = ((y * N / h) * N + x * N / w) as usize;
                    let p = (((y0 + y) * texture.width + x0 + x) * 4) as usize;
                    for c in 0..3 {
                        out[cell * 3 + c] += f32::from(texture.rgba[p + c]) / 255.0;
                    }
                    count[cell] += 1;
                }
            }
            for (i, v) in out.iter_mut().enumerate() {
                *v /= count[i / 3].max(1) as f32;
            }
            out
        };
        let mut previous = thumb(0);
        for k in 1..self.frames {
            let next = thumb(k);
            let diff = previous
                .iter()
                .zip(&next)
                .map(|(a, b)| (a - b).abs())
                .sum::<f32>()
                / previous.len() as f32;
            if diff > SHEET_TILE_DIFFERENCE {
                return false;
            }
            previous = next;
        }
        true
    }

    /// The tile shown `seconds` into the world clock (any origin; times before the start
    /// show the first tile). The sweep lasts `Tiles_number / Speed`; within it the tile is
    /// `floor(time × Speed)`, held at the last.
    pub fn frame_at(&self, seconds: f64) -> u32 {
        if !seconds.is_finite() || seconds <= 0.0 {
            return 0;
        }
        let last = self.frames - 1;
        let sweep = f64::from(self.frames) / self.speed;
        let step = |t: f64| ((t * self.speed).floor().max(0.0) as u32).min(last);
        match self.mode {
            PlayMode::Loop => {
                let t = seconds - self.start_delay_s;
                if t <= 0.0 {
                    return 0;
                }
                step(t % sweep)
            }
            PlayMode::PingPong => {
                // A cycle: the first tile held, a sweep up, the last held, the sweep
                // mirrored back down.
                let (hold_first, hold_last) = (self.start_delay_s, self.reverse_delay_s);
                let cycle = hold_first + 2.0 * sweep + hold_last;
                let phase = seconds % cycle;
                if phase < hold_first {
                    0
                } else if phase < hold_first + sweep {
                    step(phase - hold_first)
                } else if phase < hold_first + sweep + hold_last {
                    last
                } else {
                    step(cycle - phase)
                }
            }
        }
    }

    /// The shift (xy = 1, 1; zw = offset) of the animated texture's UVs at `seconds`: tile
    /// `k` moves the UVs by (column / `XTiles`, row / `YTiles`), UV (0, 0) being the top left
    /// of the image. Translation only: the mesh's UVs are taken to span one tile.
    pub fn uv_transform(&self, seconds: f64) -> Vec4 {
        let offset = self.tile_offset(seconds);
        Vec4::new(1.0, 1.0, offset[0], offset[1])
    }

    /// Scale (xy) and offset (zw) that show tile `k` of a sheet on UVs spanning the whole
    /// image: the caustics flip-book's bands (`crate::caustics`).
    pub fn sheet_transform(&self, seconds: f64) -> Vec4 {
        let [cols, rows] = self.tiles;
        let offset = self.tile_offset(seconds);
        Vec4::new(1.0 / cols as f32, 1.0 / rows as f32, offset[0], offset[1])
    }

    /// The top-left corner of the tile shown at `seconds` (UV units).
    fn tile_offset(&self, seconds: f64) -> [f32; 2] {
        let frame = self.frame_at(seconds);
        let [cols, rows] = self.tiles;
        let (col, row) = (frame % cols, frame / cols);
        [col as f32 / cols as f32, row as f32 / rows as f32]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sheet(mode: PlayMode, speed: f64, reverse_delay_s: f64) -> TextureAnimation {
        TextureAnimation {
            tiles: [2, 2],
            frames: 4,
            speed,
            mode,
            start_delay_s: 0.0,
            reverse_delay_s,
            unit: TexUnit::Base,
        }
    }

    #[test]
    fn loop_steps_and_wraps() {
        // 0.9 tiles a second: a new tile every 1.11 s.
        let a = sheet(PlayMode::Loop, 0.9, 0.0);
        let at = |s: f64| a.frame_at(s);
        assert_eq!(at(0.0), 0);
        assert_eq!(at(1.0), 0);
        assert_eq!(at(1.2), 1);
        assert_eq!(at(2.3), 2);
        assert_eq!(at(3.4), 3);
        assert_eq!(at(4.5), 0);
        assert_eq!(at(-5.0), 0);
    }

    #[test]
    fn ping_pong_holds_the_ends() {
        // A tile a second, the first tile held a second, the last two:
        // 0 | 0 1 2 3 | 3 3 | 3 2 1 0 | 0 | 0 1 2 …
        let mut a = sheet(PlayMode::PingPong, 1.0, 2.0);
        a.start_delay_s = 1.0;
        let frames: Vec<u32> = (0..15).map(|s| a.frame_at(s as f64 + 0.5)).collect();
        assert_eq!(frames, [0, 0, 1, 2, 3, 3, 3, 3, 2, 1, 0, 0, 0, 1, 2]);
    }

    #[test]
    fn start_delay_holds_the_first_tile() {
        let mut a = sheet(PlayMode::Loop, 1.0, 0.0);
        a.start_delay_s = 3.0;
        assert_eq!(a.frame_at(2.9), 0);
        assert_eq!(a.frame_at(4.5), 1);
    }

    #[test]
    fn uv_transform_shifts_without_scaling() {
        let a = sheet(PlayMode::Loop, 1.0, 0.0);
        assert_eq!(a.uv_transform(0.5), Vec4::new(1.0, 1.0, 0.0, 0.0));
        assert_eq!(a.uv_transform(1.5), Vec4::new(1.0, 1.0, 0.5, 0.0));
        assert_eq!(a.uv_transform(2.5), Vec4::new(1.0, 1.0, 0.0, 0.5));
        assert_eq!(a.uv_transform(3.5), Vec4::new(1.0, 1.0, 0.5, 0.5));
        // The caustics' sheet transform scales the band into view as well.
        assert_eq!(a.sheet_transform(3.5), Vec4::new(0.5, 0.5, 0.5, 0.5));
    }

    /// The packs' flag (2 × 2 tiles, ping-pong, about 0.0009 tiles a second): the picture
    /// holds for about 1,111 s of game time, then shifts by half a tile.
    #[test]
    fn slow_flags_shift_after_about_1111_seconds() {
        let a = sheet(PlayMode::PingPong, 0.0009, 0.0);
        let first_step = 1.0 / a.speed;
        assert!((first_step - 1111.1).abs() < 0.1);
        assert_eq!(a.uv_transform(0.0), Vec4::new(1.0, 1.0, 0.0, 0.0));
        assert_eq!(a.uv_transform(1111.0), Vec4::new(1.0, 1.0, 0.0, 0.0));
        assert_eq!(a.uv_transform(1112.0), Vec4::new(1.0, 1.0, 0.5, 0.0));
        assert_eq!(a.frame_at(2223.0), 2);
        assert_eq!(a.frame_at(3334.0), 3);
        // The sweep back down: the last tile again just after the top, the first at the end.
        let sweep = 4.0 / a.speed;
        assert_eq!(a.frame_at(sweep + 1.0), 3);
        assert_eq!(a.frame_at(2.0 * sweep - 1.0), 0);
    }

    /// A 2 × 2 texture of flat tiles.
    fn tiles(colours: [[u8; 3]; 4]) -> TextureAsset {
        let (w, h) = (16u32, 16u32);
        let mut rgba = Vec::new();
        for y in 0..h {
            for x in 0..w {
                let c = colours[((y / 8) * 2 + x / 8) as usize];
                rgba.extend_from_slice(&[c[0], c[1], c[2], 255]);
            }
        }
        TextureAsset {
            name: "t.tga".into(),
            width: w,
            height: h,
            rgba,
        }
    }

    #[test]
    fn sheets_have_alike_tiles() {
        let a = sheet(PlayMode::Loop, 1.0, 0.0);
        let g = [120, 120, 120];
        assert!(a.is_sheet(&tiles([g, [125, 118, 121], g, [118, 122, 120]])));
        // Quarters of one picture (red, white, black, red).
        assert!(!a.is_sheet(&tiles([[200, 0, 0], [255; 3], [0; 3], [200, 0, 0]])));
    }

    #[test]
    fn deterministic_over_long_clocks() {
        // Two months of world time: still a valid tile, the same on every call.
        let a = sheet(PlayMode::PingPong, 0.3, 5.0e3);
        let t = 61.0 * 86_400.0 + 0.123;
        assert!(a.frame_at(t) < 4);
        assert_eq!(a.frame_at(t), a.frame_at(t));
    }
}
