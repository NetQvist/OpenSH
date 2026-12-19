//! Under-water light on a model: the `Caustics` controller
//! (`notes/formats/controllers/dat-water.md`, "`Caustics`";
//! `documentation/rendering/under-water/surfaces-and-caustics.md`, "Caustics").
//!
//! A node carrying the controller shows the data's caustics picture
//! ([`TEXTURE`], a 1 × 4 flip-book of four alike frames) on its meshes while under water,
//! stepping through the frames at `FPS`, projected from above along the node's own axes
//! and scaled by `ScaleX` / `ScaleY` / `ScaleZ` and moved by `OffsetY` (our reading of the
//! names, [`Caustics`]).

use opensh_formats::controllers::{self, Value};
use opensh_formats::scene::Controller;

use crate::texanim::{PlayMode, TexUnit, TextureAnimation};

/// The controller class.
pub const CLASS: &str = "Caustics";

/// The data's caustics picture (every set).
pub const TEXTURE: &str = "data/Misc/caustics.tga";

/// Frames of [`TEXTURE`], stacked top to bottom (512 × 256: four 512 × 64 bands that
/// differ by 0.003–0.004 per channel from band to band; `notes/formats/controllers/dat-rendering.md`).
pub const FRAMES: u32 = 4;

/// One `Caustics` controller, decoded.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Caustics {
    /// `ScaleX`, `ScaleY`, `ScaleZ`.
    pub scale: [f32; 3],
    /// `OffsetY`.
    pub offset_y: f32,
    /// Frames a second (`FPS`); 0 holds the first frame.
    pub fps: f32,
}

impl Caustics {
    /// Decodes a `Caustics` controller; `None` for another class or an undecodable body.
    pub fn from_controller(c: &Controller) -> Option<Self> {
        if c.class != CLASS {
            return None;
        }
        let body = controllers::decode(c).ok()?;
        let tree = body.tree()?;
        let number = |key: &str| {
            tree.get(key)
                .and_then(Value::as_number)
                .filter(|v| v.is_finite())
                .unwrap_or(0.0) as f32
        };
        Some(Self {
            scale: [number("ScaleX"), number("ScaleY"), number("ScaleZ")],
            offset_y: number("OffsetY"),
            fps: number("FPS").max(0.0),
        })
    }

    /// The flip-book over [`TEXTURE`]'s frames at [`Caustics::fps`], looping, as a texture
    /// animation (`crate::texanim`): its tile transform picks the frame's band. A still
    /// pattern (`FPS` 0) shows the first frame.
    pub fn flip_book(&self) -> TextureAnimation {
        TextureAnimation {
            tiles: [1, FRAMES],
            frames: FRAMES,
            speed_per_ms: f64::from(self.fps) / 1000.0,
            mode: PlayMode::Loop,
            start_delay_ms: 0.0,
            reverse_delay_ms: 0.0,
            unit: TexUnit::Base,
        }
    }

    /// The frame shown at `seconds` of the world clock.
    pub fn frame_at(&self, seconds: f64) -> u32 {
        if self.fps <= 0.0 {
            return 0;
        }
        self.flip_book().frame_at(seconds)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_loop_at_the_rate() {
        let c = Caustics {
            scale: [1.0, 1.0, 1.0],
            offset_y: 0.0,
            fps: 16.0,
        };
        assert_eq!(c.frame_at(0.0), 0);
        assert_eq!(c.frame_at(1.0 / 16.0 + 1e-6), 1);
        assert_eq!(c.frame_at(3.5 / 16.0), 3);
        assert_eq!(c.frame_at(4.5 / 16.0), 0);
        assert_eq!(c.frame_at(-1.0), 0);
        let still = Caustics { fps: 0.0, ..c };
        assert_eq!(still.frame_at(10.0), 0);
        // The third frame is the third band from the top.
        let t = c.flip_book().uv_transform(2.5 / 16.0);
        assert_eq!(t.to_array(), [1.0, 0.25, 0.0, 0.5]);
    }
}
