//! What the periscope's eyepiece shows while the scope rises and goes down, besides the 3D
//! view: the height scale's marker, the cover over the view, bubbles under water and the
//! water running off the lens after it breaks the surface. Observed by an agent playing the
//! original stock game (2026-12-13, `notes/observed/handling/periscope-raise.md`); the look of the
//! effects is ours (`documentation/rendering/periscope.md`, "Periscope eyepiece").
//!
//! - The height scale's red marker stands at the keel depth at which the head would be at
//!   the water ([`scale_mark`]): it climbs with the scope and the view breaks the surface
//!   when it passes the top of the yellow column (the keel depth).
//! - The layout's cover slides off the view from the top while the scope leaves its well
//!   and comes back from the bottom when it is lowered ([`cover_open`]).
//! - Under water small bubbles rise through the view; just after the head breaks the
//!   surface a sheet of water runs down the lens and clears in about a second
//!   ([`WET_SECONDS`]). Drawn under the page (its cover and reticle stay on top) and inside
//!   the optic's opening ([`Eyepiece::commands`]).

use opensh_render::mipmap::MipLevel;
use opensh_render::{Renderer, UiCommand, UiRect, UiTextureHandle};
use opensh_sim::snapshot::PlayerView;
use opensh_ui::hud::Station;

/// Raised travel (m) below which the cover closes the view. Fitted to the observation:
/// at about 0.65 m/s of travel the view was black for the first 0.4 s of the raise and went
/// black 3.4 s into lowering from 2.6 m (about 0.4 m left). *Fitted.*
pub const COVER_SHUT: f64 = 0.3;
/// Raised travel (m) from which the cover is off the view: the view was clear 1.2 s into
/// the raise and began to darken 2.8 s into lowering from 2.6 m (about 0.8 m). *Fitted.*
pub const COVER_CLEAR: f64 = 0.8;
/// Seconds the water runs off the lens after the head breaks the surface (observed: the
/// waterline over the lens settled and cleared over about 1 s).
pub const WET_SECONDS: f64 = 1.0;
/// The head deeper than this (m) shows no bubbles (*ours*: observed only near the surface).
pub const BUBBLE_DEPTH: f64 = 4.0;
/// Bubbles in the view at once (*ours*; observed: a few small ones).
const BUBBLES: u32 = 10;

/// The scale's marker (m of keel depth) for a boat at `keel_depth` whose periscope head is
/// `head_height` above the water (negative: under): the keel depth at which the head would
/// stand at the water.
pub fn scale_mark(keel_depth: f64, head_height: f64) -> f64 {
    keel_depth + head_height
}

/// Share of the cover slid off the view (0 closed ..= 1 open) for a periscope raised
/// `raised` metres of its travel; closed whenever it does not work.
pub fn cover_open(raised: f64, working: bool) -> f32 {
    if !working {
        return 0.0;
    }
    ((raised - COVER_SHUT) / (COVER_CLEAR - COVER_SHUT)).clamp(0.0, 1.0) as f32
}

/// The station's periscope as the eyepiece needs it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EyepieceInput {
    /// Head height above the calm water (m; negative under).
    pub head: f64,
    /// Climb of the head (m/s; positive rising, 0 still).
    pub climb: f64,
    /// The optic shows anything (working, out of its well).
    pub shows: bool,
    /// Simulation time (s) for the effects' motion.
    pub time: f64,
}

impl EyepieceInput {
    /// The periscope a periscope station looks through, at simulation time `time`;
    /// `None` at other stations or without a boat.
    pub fn of(station: Station, player: Option<&PlayerView>, time: f64) -> Option<Self> {
        if !matches!(station, Station::AttackPeriscope | Station::ObsPeriscope) {
            return None;
        }
        let p = player?;
        let v = p.periscopes[crate::game_hud::station_scope(station).index()];
        let speed = if v.ext_time > 0.0 {
            v.travel / v.ext_time
        } else {
            0.0
        };
        let climb = if v.ordered > v.extension + 1e-6 {
            speed
        } else if v.ordered < v.extension - 1e-6 {
            -speed
        } else {
            0.0
        };
        Some(EyepieceInput {
            head: v.head_height,
            climb,
            shows: crate::game_hud::mast_shows(&v),
            time,
        })
    }
}

/// The eyepiece's state: when the head last broke the surface, and the effects' textures.
#[derive(Debug, Default)]
pub struct Eyepiece {
    input: Option<EyepieceInput>,
    /// Simulation time the head came out of the water (`None`: under or unknown).
    emerged: Option<f64>,
    textures: Option<[UiTextureHandle; 3]>,
}

impl Eyepiece {
    /// The station's periscope this frame (`None` away from the periscopes).
    pub fn observe(&mut self, input: Option<EyepieceInput>) {
        let Some(now) = input else {
            self.input = None;
            self.emerged = None;
            return;
        };
        self.emerged = match (self.input, self.emerged) {
            _ if now.head < 0.0 || !now.shows => None,
            // Just out of the water.
            (Some(prev), _) if prev.head < 0.0 || !prev.shows => Some(now.time),
            (Some(_), e) => e,
            // No earlier frame (a still): out of the water since the climb brought it up.
            (None, _) if now.climb > 0.0 => Some(now.time - now.head / now.climb),
            (None, _) => None,
        };
        self.input = Some(now);
    }

    /// Seconds since the head broke the surface, if it is out of the water.
    pub fn since_emerged(&self) -> Option<f64> {
        Some(self.input?.time - self.emerged?)
    }

    /// The effects over the optic's opening `area` (screen pixels): bubbles under water,
    /// the water running off the lens just after the head breaks the surface.
    pub fn commands(&mut self, renderer: &mut Renderer, area: UiRect) -> Vec<UiCommand> {
        let mut out = Vec::new();
        let Some(input) = self.input.filter(|i| i.shows) else {
            return out;
        };
        let bubbles = input.head < 0.0 && input.head > -BUBBLE_DEPTH;
        let wet = self
            .since_emerged()
            .map(|s| (s / WET_SECONDS) as f32)
            .filter(|p| (0.0..1.0).contains(p));
        if !bubbles && wet.is_none() {
            return out;
        }
        let Some([bubble, streaks, front]) = self.textures(renderer) else {
            return out;
        };
        let d = area.w.min(area.h);
        let lens = UiRect::new(
            area.x + (area.w - d) / 2.0,
            area.y + (area.h - d) / 2.0,
            d,
            d,
        );
        if bubbles {
            for b in bubble_spots(input.time) {
                let r = b.size * d;
                out.push(UiCommand::Image {
                    texture: bubble,
                    src: UiRect::new(0.0, 0.0, BUBBLE_TEX as f32, BUBBLE_TEX as f32),
                    dst: UiRect::new(lens.x + b.x * d - r, lens.y + b.y * d - r, 2.0 * r, 2.0 * r),
                    tint: [200, 225, 238, 95],
                    clip: Some(lens),
                });
            }
        }
        if let Some(p) = wet {
            let fade = 1.0 - p;
            // The lens milky with water, clearing.
            out.push(UiCommand::Fill {
                dst: lens,
                color: [205, 218, 226, (120.0 * fade) as u8],
            });
            // Runnels sliding down the glass.
            let slide = (0.15 + 0.6 * p) * d;
            out.push(UiCommand::Image {
                texture: streaks,
                src: UiRect::new(0.0, 0.0, STREAK_W as f32, STREAK_H as f32),
                dst: UiRect::new(lens.x, lens.y - 0.5 * d + slide, d, d),
                tint: [235, 242, 248, (110.0 * fade) as u8],
                clip: Some(lens),
            });
            // The white front of the sheet running down.
            let y = lens.y + (0.3 + 0.7 * p) * d;
            out.push(UiCommand::Image {
                texture: front,
                src: UiRect::new(0.0, 0.0, FRONT_W as f32, FRONT_H as f32),
                dst: UiRect::new(lens.x, y - 0.06 * d, d, 0.12 * d),
                tint: [250, 252, 255, (150.0 * fade) as u8],
                clip: Some(lens),
            });
        }
        out
    }

    /// Frees the effects' textures.
    pub fn release(&mut self, renderer: &mut Renderer) {
        for t in self.textures.take().into_iter().flatten() {
            renderer.remove_ui_texture(t);
        }
        self.input = None;
        self.emerged = None;
    }

    fn textures(&mut self, renderer: &mut Renderer) -> Option<[UiTextureHandle; 3]> {
        if self.textures.is_none() {
            let made = [bubble_texture(), streak_texture(), front_texture()]
                .map(|level| renderer.add_ui_texture(&[level]));
            match made {
                [Ok(a), Ok(b), Ok(c)] => self.textures = Some([a, b, c]),
                made => {
                    for t in made.into_iter().flatten() {
                        renderer.remove_ui_texture(t);
                    }
                    tracing::warn!("eyepiece: could not make the effect textures");
                }
            }
        }
        self.textures
    }
}

/// One bubble: centre as a fraction of the lens, radius as a fraction of its diameter.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BubbleSpot {
    /// Centre across the lens (0 left ..= 1 right).
    pub x: f32,
    /// Centre down the lens (0 top ..= 1 bottom).
    pub y: f32,
    /// Radius over the lens diameter.
    pub size: f32,
}

/// The bubbles at simulation time `t`: each rises at its own pace (0.06–0.14 of the lens
/// a second), wobbling a little, and comes back in at the bottom.
pub fn bubble_spots(t: f64) -> Vec<BubbleSpot> {
    (0..BUBBLES)
        .map(|i| {
            let h = |k: u32| hash01(i * 7 + k);
            let rise = 0.06 + 0.08 * h(1);
            let y = 1.0 - (h(2) as f64 + t * f64::from(rise)).rem_euclid(1.0) as f32;
            let wobble = 0.01 * (t as f32 * (1.5 + h(3)) + 6.0 * h(4)).sin();
            BubbleSpot {
                x: 0.15 + 0.7 * h(0) + wobble,
                y,
                size: 0.003 + 0.006 * h(5),
            }
        })
        .collect()
}

/// A fixed pseudo-random number in `[0, 1)` for `n`.
fn hash01(n: u32) -> f32 {
    let mut x = n.wrapping_mul(0x9E37_79B9) ^ 0x85EB_CA6B;
    x ^= x >> 15;
    x = x.wrapping_mul(0x2C1B_3C6D);
    x ^= x >> 12;
    x = x.wrapping_mul(0x297A_2D39);
    x ^= x >> 15;
    (x >> 8) as f32 / (1u32 << 24) as f32
}

const BUBBLE_TEX: u32 = 32;
const STREAK_W: u32 = 128;
const STREAK_H: u32 = 256;
const FRONT_W: u32 = 256;
const FRONT_H: u32 = 32;

fn level(width: u32, height: u32, f: impl Fn(f32, f32) -> [u8; 4]) -> MipLevel {
    let mut pixels = Vec::with_capacity((width * height * 4) as usize);
    for y in 0..height {
        for x in 0..width {
            let u = (x as f32 + 0.5) / width as f32;
            let v = (y as f32 + 0.5) / height as f32;
            pixels.extend_from_slice(&f(u, v));
        }
    }
    MipLevel {
        width,
        height,
        pixels,
    }
}

/// A bubble: a bright rim, a clear inside and a highlight up left.
fn bubble_texture() -> MipLevel {
    level(BUBBLE_TEX, BUBBLE_TEX, |u, v| {
        let (dx, dy) = (u - 0.5, v - 0.5);
        let r = (dx * dx + dy * dy).sqrt() / 0.5;
        let rim = (1.0 - ((r - 0.85) / 0.15).abs()).clamp(0.0, 1.0);
        let inside = if r < 0.85 { 0.15 } else { 0.0 };
        let (hx, hy) = (dx + 0.18, dy + 0.18);
        let spot = (1.0 - (hx * hx + hy * hy).sqrt() / 0.12).clamp(0.0, 1.0);
        let a = (rim * 0.9 + inside + spot).min(1.0);
        [255, 255, 255, (a * 255.0) as u8]
    })
}

/// Runnels of water: thin bright streaks down the glass, thicker and brighter at the
/// bottom of each drop.
fn streak_texture() -> MipLevel {
    level(STREAK_W, STREAK_H, |u, v| {
        let mut a: f32 = 0.0;
        for i in 0..24u32 {
            let x = hash01(100 + i);
            let top = 0.6 * hash01(200 + i);
            let len = 0.2 + 0.4 * hash01(300 + i);
            let w = 0.008 + 0.012 * hash01(400 + i);
            let along = (v - top) / len;
            if !(0.0..=1.0).contains(&along) {
                continue;
            }
            // A drop's trail: thin and faint above, the drop itself at the bottom.
            let width = w * (0.3 + 0.7 * along * along);
            let d = ((u - x).abs() / width).min(1.0);
            let edge = (1.0 - d) * (1.0 - d);
            a = a.max(edge * (0.15 + 0.85 * along * along));
        }
        [255, 255, 255, (a * 255.0) as u8]
    })
}

/// The sheet's front: a wavy white band, soft above and below.
fn front_texture() -> MipLevel {
    level(FRONT_W, FRONT_H, |u, v| {
        let centre = 0.5 + 0.18 * (u * 23.0).sin() * (u * 7.0 + 1.0).cos();
        let d = ((v - centre) / 0.35).abs();
        let a = 0.8 * (1.0 - d).clamp(0.0, 1.0).powf(2.0);
        [255, 255, 255, (a * 255.0) as u8]
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(head: f64, climb: f64, time: f64) -> Option<EyepieceInput> {
        Some(EyepieceInput {
            head,
            climb,
            shows: true,
            time,
        })
    }

    #[test]
    fn marker_is_the_keel_depth_where_the_head_meets_the_water() {
        // Stock VIIC at 11.3 m with the scope housed (head 1.3 m under): marker at 10.
        assert!((scale_mark(11.3, -1.3) - 10.0).abs() < 1e-9);
        // Raised 2.6 m: the marker at 12.6, past the column: the view is above water.
        assert!(scale_mark(11.3, 1.3) > 11.3);
    }

    #[test]
    fn cover_opens_between_the_fitted_heights() {
        assert_eq!(cover_open(0.0, true), 0.0);
        assert_eq!(cover_open(COVER_SHUT, true), 0.0);
        assert!((cover_open(0.55, true) - 0.5).abs() < 1e-6);
        assert_eq!(cover_open(COVER_CLEAR, true), 1.0);
        assert_eq!(cover_open(5.0, true), 1.0);
        assert_eq!(cover_open(5.0, false), 0.0);
    }

    #[test]
    fn lens_is_wet_for_a_second_after_breaking_the_surface() {
        let mut e = Eyepiece::default();
        e.observe(input(-0.2, 0.5, 10.0));
        assert_eq!(e.since_emerged(), None);
        e.observe(input(0.05, 0.5, 10.4));
        assert_eq!(e.since_emerged(), Some(0.0));
        e.observe(input(0.3, 0.5, 10.9));
        assert!((e.since_emerged().unwrap() - 0.5).abs() < 1e-9);
        // Back under: dry again on the next emergence only.
        e.observe(input(-0.1, -0.5, 11.0));
        assert_eq!(e.since_emerged(), None);
        // A still while rising: out of the water since the climb brought it up.
        let mut s = Eyepiece::default();
        s.observe(input(0.25, 0.5, 20.0));
        assert!((s.since_emerged().unwrap() - 0.5).abs() < 1e-9);
        // A still of a scope standing up: long dry.
        let mut s = Eyepiece::default();
        s.observe(input(1.0, 0.0, 20.0));
        assert_eq!(s.since_emerged(), None);
        s.observe(None);
        assert_eq!(s.since_emerged(), None);
    }

    #[test]
    fn bubbles_rise_and_stay_in_the_lens() {
        let a = bubble_spots(3.0);
        let b = bubble_spots(3.1);
        assert_eq!(a.len(), BUBBLES as usize);
        for (p, q) in a.iter().zip(&b) {
            assert!((0.0..=1.0).contains(&p.x) && (0.0..=1.0).contains(&p.y));
            // Up, unless it wrapped round to the bottom.
            assert!(q.y < p.y || q.y > 0.9);
        }
    }
}
