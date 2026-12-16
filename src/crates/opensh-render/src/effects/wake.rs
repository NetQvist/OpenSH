//! Wakes on the sea: the CPU side (`documentation/rendering/effects/wakes.md`, "Effects", "Wakes").
//!
//! Each wake becomes a small record for the ocean shader (`shaders/ocean.wgsl`,
//! `sample_wakes`): the bow position and heading for the analytic parts (Kelvin waves, bow
//! wave, side wash) and a polyline of stern positions with a half width and an intensity
//! per point for the foam trail. Positions are relative to the camera (the shader's
//! surface coordinates), so they stay exact far from the render origin.
//!
//! Trail model (our choice, tuned by eye against `notes/observed/presentation/environment.md` and
//! `notes/observed/presentation/exterior-rendering.md`: a white wash at the stern 2–3 beams wide fading into a long
//! narrow pale band): the turbulent wake widens slowly with distance behind the stern
//! (`∝ d^0.4`, between the `d^(1/5)` … `d^(1/2)` growth of far and near turbulent ship
//! wakes reported in the literature, e.g. Milgram, Peltzer and Griffin, "Turbulent ship
//! wakes", 1993) and its intensity decays exponentially with age.

use bytemuck::{Pod, Zeroable};
use glam::{DVec2, Vec2, Vec3};

use std::f32::consts::TAU;

use super::particles::{Particle, ParticleGroups, emitted};
use super::sprites::SpriteLayer;
use super::{
    HullStrip, OwnedWake, StripFoam, WakeKind, WakeStrip, hash_triple, heading_forward, rand3,
};
use crate::sinking::{MAX_PATCHES, Patch};
use opensh_core::math::smoothstep;

/// Most wakes drawn at once (the nearest are kept).
pub(crate) const MAX_WAKES: usize = 32;
/// Trail points of all wakes together.
pub(crate) const MAX_WAKE_POINTS: usize = 1024;
/// Points of the smoothed trail packed per wake (the curve through the stern's track,
/// resampled; [`curve_trail`]).
pub(crate) const MAX_POINTS_PER_WAKE: usize = 64;
/// Trail segments per chunk: the shader skips a chunk whose bounding circle is out of
/// reach of the pixel ([`WakeUniforms::chunks`]).
pub(crate) const CHUNK_SEGMENTS: usize = 8;
/// Chunks of all wakes together: each wake's trail starts a chunk of its own.
pub(crate) const MAX_WAKE_CHUNKS: usize = MAX_WAKE_POINTS / CHUNK_SEGMENTS + MAX_WAKES;
/// Track samples read per wake (the stern now, the history points and an interpolated end).
pub(crate) const MAX_TRACK_POINTS: usize = 130;
/// Largest change of direction between two packed trail points (rad, 6°): a turn keeps
/// its arc, not a polygon of long chords.
const MAX_STEP_TURN: f32 = 0.105;
/// Length of the after body that sheds foam, per hull length: swept sideways in a turn it
/// widens the band it lays ([`curve_trail`]).
const AFTER_BODY: f32 = 0.5;
/// Points of a synthesised straight trail.
const STRAIGHT_POINTS: usize = 12;
/// Standard gravity (m/s²).
const G: f32 = 9.81;
/// Kelvin wave height next to the hull per `U²/g` (low: the observed wakes show no wave
/// pattern in a moderate sea, `notes/observed/presentation/wake.md`).
const KELVIN_SCALE: f32 = 0.04;

/// `Wakes` uniform in `ocean.wgsl` (binding 4 of the ocean group).
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub(crate) struct WakeUniforms {
    /// x: wake count (0 = no wakes: the shader skips every wake term), y: 1 = Kelvin waves,
    /// z: patch count, w: the foam animation's clock ([`foam_clock`]).
    pub params: [f32; 4],
    /// Four vec4 per wake, see [`pack`].
    pub wakes: [[f32; 4]; 4 * MAX_WAKES],
    /// Trail points: (x, z) relative to the camera, half width (m), intensity.
    pub points: [[f32; 4]; MAX_WAKE_POINTS],
    /// The world-fixed coordinate along the trail of each point (m, [`along`]), four per
    /// vec4.
    pub along: [[f32; 4]; MAX_WAKE_POINTS / 4],
    /// The foam's texture drift at each point (s at the full scroll, [`drift_at`]), four
    /// per vec4.
    pub drift: [[f32; 4]; MAX_WAKE_POINTS / 4],
    /// Sea-surface patches of sinking ships (see [`pack_patches`]).
    pub patches: [[f32; 4]; 2 * MAX_PATCHES],
    /// Per wake, two per vec4: the bow's world coordinates along and across its heading
    /// modulo [`FLOW_PERIOD`] ([`flow_offset`]).
    pub flow: [[f32; 4]; MAX_WAKES / 2],
    /// Per wake, four per vec4: a surface hull's strip of foam, its half width (m) from the
    /// centre line ([`strip_half_width`]).
    pub skirt: [[f32; 4]; MAX_WAKES / 4],
    /// Per wake: the radius round the bow within which its Kelvin waves and hull foam
    /// reach, its first trail chunk, its number of chunks ([`chunks`](Self::chunks)) and
    /// the foam layers it draws (bit mask, [`StripFoam`]'s `DisplayLayerN`).
    pub reach: [[f32; 4]; MAX_WAKES],
    /// Per trail chunk ([`CHUNK_SEGMENTS`] segments): the bounding circle of its points
    /// (centre x, z relative to the camera, radius) and their largest half width. A pixel
    /// farther from the circle than the trail's foam can reach skips the chunk's segments,
    /// and the whole trail when no chunk is in reach (the trails' bounds span kilometres
    /// round a convoy, and every sea pixel inside them ran both loops over all the points).
    pub chunks: [[f32; 4]; MAX_WAKE_CHUNKS],
    /// The foam layers ([`WakeFoamLayers::uniform`]): sizes relative to the first, frame
    /// rates, drifts of layers 1–2 and 3–4; then the foam's hue (rgb,
    /// `ocean::WaterLook::wake_chroma`) and its brightness over the water body's
    /// (`ocean::WaterLook::wake_over_body`); then its colour seen from under the water
    /// (linear rgb, `ocean::WaterLook::wake_under`).
    pub foam: [[f32; 4]; 6],
}

/// The four layers of the animated wake foam from the data's wake strip
/// (`notes/formats/val.md`, `ShipWake`: `LayerNTextureSize`, `LayerNSpeed`, the
/// `Speed[]` table's texture scroll at its highest ship speed), shared by every wake: the
/// foam is one world-anchored field (`ocean.wgsl`, "Cut foam").
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WakeFoamLayers {
    /// Tile sizes (data units; only their ratios to the first are used).
    pub size: [f32; 4],
    /// Frames a second.
    pub rate: [f32; 4],
    /// Texture scroll (tiles a second) at full speed.
    pub scroll: [[f32; 2]; 4],
}

/// Share of the data's texture scroll the world-anchored layers drift at (*our choice*:
/// the strip's own frame is not known; the whole scroll read as tiles a second in world
/// axes slid the foam visibly over the sea).
const FOAM_DRIFT_SHARE: f32 = 0.35;

impl Default for WakeFoamLayers {
    /// The stock data's hull strips (the Type VIIC's and the warships' alike).
    fn default() -> Self {
        Self {
            size: [2.0, 2.5, 1.5, 3.0],
            rate: [12.0, 9.0, 10.0, 11.0],
            scroll: [[-0.07, -0.15], [0.1, -0.18], [0.07, -0.16], [-0.1, -0.13]],
        }
    }
}

impl WakeFoamLayers {
    /// Whether every value is finite and the sizes and rates positive.
    pub fn is_valid(&self) -> bool {
        self.size.iter().all(|v| v.is_finite() && *v > 0.0)
            && self.rate.iter().all(|v| v.is_finite() && *v >= 0.0)
            && self.scroll.iter().flatten().all(|v| v.is_finite())
    }

    /// The shader's rows: sizes relative to the first layer, rates, drifts. Rates and
    /// drifts are rounded to whole frames and tiles an hour, so the hour-long foam clock
    /// ([`foam_clock`]) wraps without a jump.
    pub(crate) fn uniform(&self) -> [[f32; 4]; 4] {
        let whole = |v: f32| (v * 3600.0).round() / 3600.0;
        let s0 = self.size[0];
        let d = |i: usize| self.scroll[i].map(|v| whole(FOAM_DRIFT_SHARE * v));
        let (d1, d2, d3, d4) = (d(0), d(1), d(2), d(3));
        [
            self.size.map(|s| s / s0),
            self.rate.map(whole),
            [d1[0], d1[1], d2[0], d2[1]],
            [d3[0], d3[1], d4[0], d4[1]],
        ]
    }
}

/// Mean and standard deviation of the wake foam pattern of `frames` as the shader reads it
/// (`ocean.wgsl`, `foam_layer`: the mean of linear RGB times alpha), over the first frame
/// (the frames are one animation of the same foam). The shader's lace stretches the pattern
/// to these (`wake_lace`), so each data set's frames give the same cover: the stock frames
/// average 0.44 (s.d. 0.25), the mods' 512² frames are much darker (0.18 in sRGB terms)
/// though the original draws both as a bright lace (`documentation/rendering/effects/wakes.md`,
/// "Soft foam"). `[0.5, 0.25]` without frames.
pub(crate) fn foam_frame_stats(frames: &[crate::scene::TextureData]) -> [f32; 2] {
    let Some(t) = frames.first() else {
        return [0.5, 0.25];
    };
    let srgb = t.color_space == crate::scene::ColorSpace::Srgb;
    let (mut sum, mut sum2, mut n) = (0.0f64, 0.0f64, 0usize);
    for px in t.pixels.chunks_exact(4) {
        let rgb = glam::Vec3::new(px[0] as f32, px[1] as f32, px[2] as f32) / 255.0;
        let rgb = if srgb {
            opensh_core::color::srgb_to_linear_rgb_clamped(rgb)
        } else {
            rgb
        };
        let v = f64::from((rgb.x + rgb.y + rgb.z) / 3.0 * px[3] as f32 / 255.0);
        sum += v;
        sum2 += v * v;
        n += 1;
    }
    if n == 0 {
        return [0.5, 0.25];
    }
    let mean = sum / n as f64;
    let sd = (sum2 / n as f64 - mean * mean).max(0.0).sqrt();
    [mean as f32, (sd as f32).max(0.02)]
}

/// Period (m, along and across the heading) of the noise breaking up a hull's foam in its
/// flow frame (`ocean.wgsl`, `wake_flow_streaks`): whole cells of every octave (7, 2.5 and
/// 26 m along; 1.6, 0.6 and 7 m across).
pub(crate) const FLOW_PERIOD: [f64; 2] = [910.0, 168.0];

/// The world coordinates of `bow` (render frame (x, z) of a wake's stem, the frame's origin
/// at world `origin`) along `forward` and across it, modulo [`FLOW_PERIOD`]: the shader adds
/// the camera-relative offset from the bow, so the breakup noise is a function of the world
/// point alone, whatever the camera or the render origin.
pub(crate) fn flow_offset(origin: DVec2, bow: Vec2, forward: Vec2) -> [f32; 2] {
    let f = forward.as_dvec2();
    let side = DVec2::new(-f.y, f.x);
    let w = origin + bow.as_dvec2();
    [
        w.dot(f).rem_euclid(FLOW_PERIOD[0]) as f32,
        w.dot(side).rem_euclid(FLOW_PERIOD[1]) as f32,
    ]
}

impl Default for WakeUniforms {
    fn default() -> Self {
        Self::zeroed()
    }
}

/// Seconds the white foam strip of a surface hull lasts. The data gives one time per class
/// in its wake strips (`notes/formats/val.md`, `ShipWake.TotalWakeTime`: 30 s for a 67 m
/// boat, 60 s for a 115 m destroyer, 120 s for a 190 m battleship); this power law runs
/// through those three (`documentation/rendering/effects/wakes.md`, "Wakes").
pub(crate) fn strip_time(length: f32) -> f32 {
    (30.0 * (length.max(1.0) / 67.0).powf(1.3)).clamp(15.0, 180.0)
}

/// Seconds a surface hull's white strip lasts: its data's `TotalWakeTime` (merchants
/// 120 s, destroyers 60 s, the boats 30 s in stock), else [`strip_time`] of its length.
pub(crate) fn hull_strip_time(w: &OwnedWake) -> f32 {
    w.hull_strip
        .map(|s| s.time)
        .filter(|t| *t > 0.0)
        .map_or_else(|| strip_time(w.length), |t| t.clamp(2.0, 400.0))
}

/// Start half width (m) of a surface hull's wake strip: its data's
/// (`StartParameters.RightVertex.StartPosition[0]` in 10 m units), else `1.82 beam^0.877`,
/// the power law through the stock Type VIIC (6.2 m beam, 9 m) and the battleships
/// (36–37 m, 42 m); the destroyers' 17–21 m at 9–11 m and the merchants' 25–28 m at
/// 18–20 m lie within 6 m of it.
pub(crate) fn strip_start(w: &OwnedWake) -> f32 {
    w.hull_strip
        .map(|s| s.half_width)
        .filter(|h| *h > 0.0)
        .unwrap_or_else(|| 1.82 * w.beam.max(0.1).powf(0.877))
}

/// How fast a surface hull's pale band spreads once the white has gone: start widths
/// ([`strip_start`], data units of 10 m) each side per strip time. *Our fit*: 0.3 data
/// start widths, i.e. 2.7 m for the Type VIIC and 7.5 m for a merchant per strip time, as
/// wide faint bands beside the new trail. (At 3, the start width's old 1 m units, a
/// merchant's old trail spread 375 m each side over its life: the pale bands covered the
/// sea round a convoy and every sea pixel inside the wakes' bounds ran the trail loops,
/// ten times the forward pass's GPU time.)
const PALE_SPREAD_PER_START: f32 = 0.3;

/// Half width (m, from the centre line) of a surface hull's strip of foam at `speed` (m/s):
/// its trail's, and the band along the hull's from the after body on (narrower along the
/// fore body: the shader's `WAKE_STRIP_WIDEN`). The data's start half
/// width ([`strip_start`]) times [`strip_width_share`], never inside the hull's side
/// (`0.5 beam + 0.3 m`). The data's start width is the observed width: the GWX Type VIIC's
/// 0.9 (9 m, as the stock boat's) is 1.45 of its 6.2 m beam, and in the original the boat
/// at speed lays one even band about three beams across, about a beam of white each side
/// of the hull, from the after body past the stern on into the trail
/// (`notes/observed/presentation/wake.md`, "External views at flank and a slow convoy").
pub(crate) fn strip_half_width(w: &OwnedWake, speed: f32) -> f32 {
    (strip_start(w) * strip_width_share(w, speed)).max(0.5 * w.beam + 0.3)
}

/// Share of the data's start width a hull's strip has at `speed` (m/s): `(0.35 + 0.65 r²)
/// (0.4 + 0.6 smoothstep(1, 8 m/s, U))` of the opacity `r` ([`hull_opacity`]): all of it
/// from about 15 kn, about half for a merchant at 5 kn, the hull's own breadth for the boat
/// at a few knots (*our fit*: in the original slow ships leave a narrow, faint, short
/// trail, the boat at flank the full band; the data gives one width for every speed).
fn strip_width_share(w: &OwnedWake, speed: f32) -> f32 {
    let r = hull_opacity(w, speed).min(1.0);
    (0.35 + 0.65 * r * r) * (0.4 + 0.6 * smoothstep(1.0, 8.0, speed))
}

/// Speed share of a surface hull's strip strength: `0.7 + 0.3 smoothstep(1, 8 m/s, U)`
/// (*our fit*: in the original a slow convoy's trails are a soft grey speckle where the
/// boat's at flank is a bright band, though the merchants' data opacity is full from
/// 2.7 m/s; `notes/observed/presentation/wake.md`, "External views at flank and a slow
/// convoy").
fn trail_speed_share(speed: f32) -> f32 {
    0.7 + 0.3 * smoothstep(1.0, 8.0, speed)
}

/// The white strip of a surface hull at `f` strip times old: full over its first 0.3, half
/// gone by 0.55, gone by 0.8 (*our fit*: the boat at flank leaves an even band about 0.6 of
/// its strip time long, fading softly over its last part, in the GWX set's 70 s strip; the
/// data's wake texture is likewise full over its first part and faded by about 0.9 of its
/// length; `notes/observed/presentation/wake.md`, "External views at flank and a slow
/// convoy").
fn white_strip(f: f32) -> f32 {
    1.0 - smoothstep(0.3, 0.8, f)
}

/// Opacity of a surface hull's foam at `speed` (m/s). With the data's opacity speeds
/// (`GlobalTransparency` in 10 m/s units: the Type VIIC from 0.1 to 5 m/s, full from
/// about 10 kn as observed at 5, 11 and 15 kn; a merchant full from 2.7 m/s, a destroyer
/// from 6 m/s) it rises linearly between them and up to a quarter more at twice the full
/// speed; else [`foam_opacity`].
pub(crate) fn hull_opacity(w: &OwnedWake, speed: f32) -> f32 {
    match w.hull_strip {
        Some(HullStrip {
            opacity: Some([lo, full]),
            ..
        }) if full > lo && full > 0.05 => {
            let u = speed.max(0.0);
            let r = ((u - lo) / (full - lo)).clamp(0.0, 1.0);
            r * (1.0 + 0.25 * ((u - full) / full).clamp(0.0, 1.0))
        }
        _ => foam_opacity(speed),
    }
}

/// Seconds a torpedo's bubble trail lasts: its oldest end has faded to nothing by then
/// ([`trail_intensity`]). *Open value*: observed only that the steam torpedo's trail is a
/// thin white line on the sea (`notes/observed/combat/torpedo-camera.md`), not how long it stays;
/// chosen so the line is plain for about half a minute and gone within a minute and a
/// half (was 180 s with a 45 s decay: the old track stood for minutes in play).
pub const BUBBLE_LIFETIME: f32 = 90.0;
/// Decay time (s) of a bubble trail's brightness with age (*open value*, see
/// [`BUBBLE_LIFETIME`]).
pub const BUBBLE_DECAY: f32 = 25.0;

/// Lifetime (s) of a surface hull's trail per strip time: the white strip lasts
/// [`strip_time`], then a broad pale band fades until this many strip times (observed by an
/// agent playing the original stock game (2026-12-13): after a hard turn and back the old
/// arcs lie beside the new trail as wide faint bands, slowly fading, still there two to
/// three minutes later; `notes/observed/presentation/wake.md`).
const HULL_LIFETIME_STRIPS: f32 = 6.0;
/// Longest life (s) of a surface hull's trail: the observed old arcs are of the stock set's
/// 30 s strips (gone by about three minutes); a set with longer strips (GWX's boat 70 s)
/// keeps that time, or a turn at flank left kilometres of band behind it (the observer,
/// 2026-12-16: far too long). *Our fit*.
const HULL_LIFETIME_MAX: f32 = 180.0;
/// Intensity of that pale band (per foam opacity; the white strip starts at 1): faint, a
/// trace of lace where the white was (*our fit*; 0.5 read as the white strip going on).
const PALE_BAND: f32 = 0.25;

/// Seconds a surface hull's trail lasts: [`HULL_LIFETIME_STRIPS`] strip times, at most
/// [`HULL_LIFETIME_MAX`] and at least the strip's own time and a half.
fn hull_lifetime(w: &OwnedWake) -> f32 {
    let t = hull_strip_time(w);
    (HULL_LIFETIME_STRIPS * t)
        .min(HULL_LIFETIME_MAX)
        .max(1.5 * t)
}

/// Share of the pale band left where the path curls by `curl` rad/m: a turn's band shows
/// (observed: the old arcs of a hard turn lie as broad pale bands), a straight run's
/// fades soon after the white (the observer's screenshots, 2026-12-13: at flank the white
/// trail fades into the sea within two hull lengths). The turn spreads the stirred water
/// sideways (the after body sweeps across), a straight run leaves it in a narrow lane.
/// *Guess* for the curvatures: full from a 300 m turn radius.
fn pale_share(curl: f32) -> f32 {
    0.2 + 0.8 * smoothstep(0.0008, 0.0033, curl)
}

/// Lifetime (s) of a wake's trail: points older than this are dropped.
fn lifetime(w: &OwnedWake) -> f32 {
    match w.kind {
        WakeKind::Hull => hull_lifetime(w),
        WakeKind::Submerged { .. } => 300.0,
        WakeKind::Bubbles { .. } => BUBBLE_LIFETIME,
    }
}

/// Opacity of a surface hull's foam at `speed` (m/s): none at rest, full from about 9 kn,
/// a little brighter still towards flank speed. The data's strips fade in linearly with
/// speed (`GlobalTransparency`, in a speed unit we do not know); the 4.6 m/s of full
/// opacity is fitted to the observed wakes at 5, 11 and 15 kn
/// (`notes/observed/presentation/wake.md`).
pub(crate) fn foam_opacity(speed: f32) -> f32 {
    let full = ((speed - 0.1) / 4.5).clamp(0.0, 1.0);
    full * (1.0 + 0.25 * ((speed - 4.6) / 3.0).clamp(0.0, 1.0))
}

/// Speed factor of the submerged and bubble trails: slow hulls leave little.
fn speed_factor(speed: f32) -> f32 {
    (speed / 7.0).clamp(0.0, 1.3)
}

/// Half width (m) of the trail at age `a` (s), `d` metres behind the stern, where the hull
/// passed at `speed` (m/s). A surface hull's strip keeps the width of its band along the
/// hull ([`strip_half_width`]) over its white life (observed in the original: one even band
/// from the stem on, no widening behind the stern; `notes/observed/presentation/wake.md`);
/// in a turn it is wider where the after body sweeps across ([`sweep_width`]). Once the white has gone the pale band goes on
/// spreading, [`PALE_SPREAD_PER_START`] start widths (each side) per strip time: the old
/// arcs of a turn lie as wide faint bands (observed 2026-12-13).
pub(crate) fn trail_half_width(w: &OwnedWake, a: f32, d: f32, speed: f32) -> f32 {
    let d = d.max(0.0);
    match w.kind {
        WakeKind::Hull => {
            let f = a.max(0.0) / hull_strip_time(w);
            strip_half_width(w, speed) + PALE_SPREAD_PER_START * strip_start(w) * (f - 1.0).max(0.0)
        }
        WakeKind::Submerged { .. } => 0.5 * w.beam * (1.5 + 1.2 * (d / w.length).powf(0.4)),
        WakeKind::Bubbles { .. } => 0.4 + 0.12 * d.sqrt(),
    }
}

/// Trail intensity at age `a` (s) where the hull passed at `speed` (m/s): for a surface
/// hull about 0 … 1.3, the white strip ([`white_strip`]: an even band over most of its
/// length, fading softly at its end) times the opacity and [`trail_speed_share`], then a
/// pale band ([`PALE_BAND`], broad and plain in a turn, faint on a straight run:
/// [`pale_share`]) fading out by the lifetime; for submerged hulls and bubbles see the
/// shader.
pub(crate) fn trail_intensity(w: &OwnedWake, a: f32, speed: f32, curl: f32) -> f32 {
    let a = a.max(0.0);
    match w.kind {
        WakeKind::Hull => {
            let f = a / hull_strip_time(w);
            // The pale band fades from the white strip's end to the trail's.
            let last = hull_lifetime(w) / hull_strip_time(w);
            let pale = PALE_BAND * pale_share(curl) * (1.0 - smoothstep(0.8, last, f));
            hull_opacity(w, speed) * trail_speed_share(speed) * white_strip(f).max(pale)
        }
        WakeKind::Submerged { depth } => {
            0.5 * speed_factor(speed) * (-depth.max(0.0) / 12.0).exp() * (-a / 90.0).exp()
        }
        WakeKind::Bubbles { visibility, .. } => {
            // The bubbles rise for a few seconds before they reach the surface.
            let rise = (a / 4.0).clamp(0.0, 1.0);
            // Then they fade, the oldest end first, gone by the lifetime.
            let end = 1.0 - smoothstep(0.65 * BUBBLE_LIFETIME, BUBBLE_LIFETIME, a);
            1.2 * visibility.clamp(0.0, 1.0)
                * rise
                * rise
                * (3.0 - 2.0 * rise)
                * (-a / BUBBLE_DECAY).exp()
                * end
        }
    }
}

/// Amplitude (m) of the Kelvin waves next to the hull, and their range (m).
pub(crate) fn kelvin_amplitude(w: &OwnedWake) -> (f32, f32) {
    let u2 = w.speed * w.speed;
    if u2 < 0.25 {
        return (0.0, 0.0);
    }
    let base = (KELVIN_SCALE * u2 / G * (w.beam / 8.0).sqrt()).min(1.5);
    let amp = match w.kind {
        WakeKind::Hull => base,
        // Waves of wavenumber k decay as e^(−k z) with depth; the transverse waves have
        // k0 = g / U², the shortest in the pattern decay faster still.
        WakeKind::Submerged { depth } => base * (-(G / u2) * depth.max(0.0)).exp(),
        WakeKind::Bubbles { .. } => 0.0,
    };
    (amp, (15.0 * w.length).min(800.0))
}

/// Strength of the foam along a surface hull (0 … 1.25): the strip's at the stern now, so
/// the band runs into its trail at the same brightness ([`trail_intensity`] at age 0).
fn bow_strength(w: &OwnedWake) -> f32 {
    match w.kind {
        WakeKind::Hull => hull_opacity(w, w.speed) * trail_speed_share(w.speed),
        _ => 0.0,
    }
}

/// Trail of stern positions with their age, distance behind the stern and the speed the
/// hull had there, newest first. The speed comes from the track itself (distance over
/// time between points), so a speed change shows at the stern first and the older trail
/// keeps the old speed's look.
#[cfg(test)]
fn stern_trail(w: &OwnedWake) -> Vec<(Vec2, f32, f32, f32)> {
    let mut out = Vec::with_capacity(MAX_TRACK_POINTS);
    stern_trail_into(w, &mut out);
    out
}

/// [`stern_trail`] into `out` (cleared first; its allocation reused from wake to wake).
fn stern_trail_into(w: &OwnedWake, out: &mut Vec<(Vec2, f32, f32, f32)>) {
    let forward = heading_forward(w.heading);
    let half = 0.5 * w.length;
    let stern = Vec2::new(w.position.x, w.position.z) - forward * half;
    let max_age = lifetime(w);
    out.clear();
    out.push((stern, 0.0, 0.0, w.speed));
    // A torpedo's track starts at its launch: without samples it has none yet.
    if w.trail.is_empty() && !matches!(w.kind, WakeKind::Bubbles { .. }) {
        let len = w.speed * max_age;
        if len < 0.5 {
            return;
        }
        for k in 1..=STRAIGHT_POINTS {
            let f = k as f32 / STRAIGHT_POINTS as f32;
            let d = len * f * f;
            out.push((stern - forward * d, max_age * f * f, d, w.speed));
        }
        return;
    }
    let centre = Vec2::new(w.position.x, w.position.z);
    let mut prev_centre = centre;
    let mut prev = (stern, 0.0f32, 0.0f32);
    for p in &w.trail {
        // A sample not astern of the hull's centre now (a frame drawn between two
        // simulation steps can be given the newer step's position, a track can be stale):
        // skipped, or its stern point would lie beside the hull or ahead of the bow.
        if out.len() == 1 && (p.position - centre).dot(forward) > -0.05 * half {
            continue;
        }
        // The hull pointed from this point towards the newer one.
        let dir = (prev_centre - p.position)
            .try_normalize()
            .unwrap_or(forward);
        let s = p.position - dir * half;
        let d = prev.2 + s.distance(prev.0);
        let dt = (p.age - prev.1).max(1e-3);
        let speed = (prev_centre.distance(p.position) / dt).min(4.0 * w.speed.max(1.0));
        if out.len() == 1 {
            // The stern now: the speed over the last stretch, not the newest order (the
            // wash takes some seconds to build up).
            out[0].3 = speed;
        }
        if p.age >= max_age {
            // Interpolated end at the lifetime.
            let t = ((max_age - prev.1) / (p.age - prev.1).max(1e-6)).clamp(0.0, 1.0);
            out.push((prev.0.lerp(s, t), max_age, prev.2 + (d - prev.2) * t, speed));
            break;
        }
        out.push((s, p.age, d, speed));
        prev = (s, p.age, d);
        prev_centre = p.position;
        if out.len() == MAX_TRACK_POINTS {
            break;
        }
    }
}

/// A point of a smoothed trail ([`curve_trail`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct CurvePoint {
    /// Position (render frame x, z).
    pub pos: Vec2,
    /// Seconds since the stern was there.
    pub age: f32,
    /// Distance from the stern now along the curve (m).
    pub dist: f32,
    /// The hull's speed there (m/s).
    pub speed: f32,
    /// Sine of the angle between the after body and its path there (the stern swinging
    /// across as the turn changes, [`curve_trail`]).
    pub sweep: f32,
    /// Signed curvature along the path from newest to oldest (rad/m, mean over a hull length).
    pub curl: f32,
}

/// Spread churned water outwards on a bend. Shift the centre by the added
/// half-width so the inside edge stays put. The stern itself stays attached.
fn turn_spread(path: &[CurvePoint], i: usize, beam: f32, half_width: f32) -> Vec2 {
    let c = &path[i];
    if i == 0 || c.curl.abs() <= 0.0008 {
        return Vec2::ZERO;
    }
    let tangent = path[(i + 1).min(path.len() - 1)].pos - path[i - 1].pos;
    let spread = (0.32 * beam).min(0.3 * half_width)
        * smoothstep(0.0008, 0.006, c.curl.abs())
        * smoothstep(3.0, 7.0, c.speed)
        * smoothstep(0.0, 8.0, c.age);
    tangent.normalize_or_zero().perp() * (-c.curl.signum() * spread)
}

/// Unit tangents of a polyline for a Hermite spline (Bessel tangents: the slope of the
/// parabola through each point and its two neighbours, parameterised by chord length, so
/// the nearer neighbour counts more: where a sparse straight run meets a densely sampled
/// turn the straight stays straight and the turn round, which a Catmull–Rom spline, even
/// a centripetal one, bulges by metres). The ends take the reflection of their neighbour's
/// tangent about the end chord (the end segment keeps its bend).
fn bessel_tangents(p: &[Vec2], m: &mut Vec<Vec2>) {
    let n = p.len();
    let chord = |i: usize| (p[i + 1] - p[i]) / p[i].distance(p[i + 1]).max(1e-4);
    m.clear();
    m.resize(n, Vec2::ZERO);
    for i in 1..n - 1 {
        let (d0, d1) = (p[i].distance(p[i - 1]), p[i].distance(p[i + 1]));
        let t = (chord(i - 1) * d1 + chord(i) * d0) / (d0 + d1).max(1e-4);
        m[i] = t.try_normalize().unwrap_or(chord(i));
    }
    let end = |c: Vec2, next: Vec2| (2.0 * c.dot(next) * c - next).try_normalize().unwrap_or(c);
    if n == 2 {
        m[0] = chord(0);
        m[1] = chord(0);
    } else {
        m[0] = end(chord(0), m[1]);
        m[n - 1] = end(chord(n - 2), m[n - 2]);
    }
}

/// Cubic Hermite point between `p1` and `p2` with unit tangents `m1`, `m2` at `t` ∈ [0, 1].
fn hermite(p1: Vec2, m1: Vec2, p2: Vec2, m2: Vec2, t: f32) -> Vec2 {
    let l = p1.distance(p2);
    let (t2, t3) = (t * t, t * t * t);
    p1 * (2.0 * t3 - 3.0 * t2 + 1.0)
        + m1 * (l * (t3 - 2.0 * t2 + t))
        + p2 * (-2.0 * t3 + 3.0 * t2)
        + m2 * (l * (t3 - t2))
}

/// The stern's track (`stern_trail`: newest first) as a smooth curve, resampled for the
/// shader (`documentation/rendering/effects/wakes.md`, "Wakes", "Trail curve"):
/// 1. a cubic Hermite spline through the track samples with Bessel tangents
///    ([`bessel_tangents`]), densified to about a metre;
/// 2. where the path's curvature changes, the hull's after body swings across its own
///    path (in a steady turn it follows it): with `κ₁`, `κ₂` the mean curvatures over half
///    a hull length before and after a point, `sin β = x / √(1 + x²)`, `x = |κ₁ − κ₂| L/2`
///    (the yaw rate the stern has to catch up, `Δω·(L/2)/U`); most where the rudder is
///    reversed (`κ₁ = −κ₂`), none in a steady turn or on a straight;
/// 3. resampled by arc length: a new point every `step` metres or every [`MAX_STEP_TURN`]
///    of turning, whichever comes first, at most `budget` points (the step grows until they
///    fit), so a fast and a slow hull, or a long and a short track, give the same curve and
///    an arc stays round. Age, speed and the distance along are carried along the curve.
#[cfg(test)]
pub(crate) fn curve_trail(
    track: &[(Vec2, f32, f32, f32)],
    length: f32,
    budget: usize,
) -> Vec<CurvePoint> {
    let mut scratch = TrailScratch::default();
    curve_trail_into(track, length, budget, &mut scratch);
    scratch.curve
}

/// The working buffers of [`curve_trail_into`] and [`pack`], kept from frame to frame (the
/// curves of 40 wakes made about 500 allocations a frame).
#[derive(Debug, Default)]
pub(crate) struct TrailScratch {
    /// The wakes nearest first.
    order: Vec<(f32, usize)>,
    /// The stern track ([`stern_trail_into`]).
    track: Vec<(Vec2, f32, f32, f32)>,
    raw: Vec<(Vec2, f32, f32)>,
    pts: Vec<Vec2>,
    tangents: Vec<Vec2>,
    dense: Vec<(Vec2, f32, f32)>,
    arc: Vec<f32>,
    turn: Vec<f32>,
    sweep: Vec<f32>,
    curl: Vec<f32>,
    keep: Vec<usize>,
    /// The curve made last.
    curve: Vec<CurvePoint>,
}

/// [`curve_trail`] into `scratch.curve`, with the scratch buffers reused.
fn curve_trail_into(
    track: &[(Vec2, f32, f32, f32)],
    length: f32,
    budget: usize,
    scratch: &mut TrailScratch,
) {
    let TrailScratch {
        raw,
        pts,
        tangents,
        dense,
        arc,
        turn,
        sweep,
        curl,
        keep,
        curve,
        ..
    } = scratch;
    curve.clear();
    let budget = budget.max(2);
    // Worked relative to the first sample (the stern), so the curve and its resampling do
    // not depend on where the render origin puts the track (rounding far from it once
    // moved the resampled points by metres, and the shader's interpolation between them
    // with them).
    let base = track.first().map_or(Vec2::ZERO, |t| t.0);
    // Samples closer than 5 cm merged (no zero-length knots).
    raw.clear();
    for &(p, age, _, speed) in track {
        let p = p - base;
        if raw.last().is_none_or(|q| q.0.distance(p) > 0.05) {
            raw.push((p, age, speed));
        }
    }
    if raw.len() < 2 {
        curve.extend(raw.iter().map(|&(pos, age, speed)| CurvePoint {
            pos: pos + base,
            age,
            dist: 0.0,
            speed,
            sweep: 0.0,
            curl: 0.0,
        }));
        return;
    }
    // 1. Dense points along the spline.
    let n = raw.len();
    pts.clear();
    pts.extend(raw.iter().map(|q| q.0));
    bessel_tangents(pts, tangents);
    dense.clear();
    dense.push(raw[0]);
    for i in 0..n - 1 {
        let (p1, p2) = (raw[i], raw[i + 1]);
        let chord = p1.0.distance(p2.0);
        let m = (chord / 1.0).ceil().clamp(1.0, 48.0) as usize;
        for k in 1..=m {
            let t = k as f32 / m as f32;
            let pos = if k == m {
                p2.0
            } else {
                hermite(p1.0, tangents[i], p2.0, tangents[i + 1], t)
            };
            dense.push((pos, p1.1 + (p2.1 - p1.1) * t, p1.2 + (p2.2 - p1.2) * t));
        }
    }
    // Arc length and accumulated turning at each dense point.
    let nd = dense.len();
    arc.clear();
    arc.resize(nd, 0.0);
    turn.clear();
    turn.resize(nd, 0.0);
    for j in 1..nd {
        arc[j] = arc[j - 1] + dense[j].0.distance(dense[j - 1].0);
        turn[j] = turn[j - 1];
        if j >= 2 {
            let (a, b) = (dense[j - 1].0 - dense[j - 2].0, dense[j].0 - dense[j - 1].0);
            if a.length_squared() > 1e-8 && b.length_squared() > 1e-8 {
                turn[j] += a.perp_dot(b).atan2(a.dot(b));
            }
        }
    }
    // 2. Mean curvature over half a length on either side (two moving bounds over the
    //    sorted arc lengths); the after body swings out where they differ.
    let h = 0.5 * length.max(1.0);
    sweep.clear();
    sweep.resize(nd, 0.0);
    curl.clear();
    curl.resize(nd, 0.0);
    let (mut lo, mut hi) = (0usize, 0usize);
    for j in 0..nd {
        while arc[lo] < arc[j] - h {
            lo += 1;
        }
        while hi + 1 < nd && arc[hi + 1] <= arc[j] + h {
            hi += 1;
        }
        let mean = |a: usize, b: usize| {
            let span = arc[b] - arc[a];
            if span > 1e-3 {
                (turn[b] - turn[a]) / span
            } else {
                0.0
            }
        };
        curl[j] = mean(lo, hi);
        // (At the curve's ends one side has no path to average: no sweep there. The
        // stern's own point compared a steady turn with nothing and laid a round patch
        // wider than the band behind the stern.)
        let known = ((arc[j] - arc[lo]).min(arc[hi] - arc[j]) / (0.5 * h)).clamp(0.0, 1.0);
        let k = (mean(lo, j) - mean(j, hi)).abs() * h * known * known * (3.0 - 2.0 * known);
        sweep[j] = k / (1.0 + k * k).sqrt();
    }
    // 3. Resample by arc length and turning.
    let total = arc[nd - 1];
    let mut step = (total / (budget - 1) as f32).max(total / 16.0).max(0.5);
    let mut max_turn = MAX_STEP_TURN;
    loop {
        keep.clear();
        keep.push(0);
        let (mut last_arc, mut last_turn) = (0.0f32, 0.0f32);
        for j in 1..nd - 1 {
            if arc[j] - last_arc >= step || (turn[j] - last_turn).abs() >= max_turn {
                keep.push(j);
                last_arc = arc[j];
                last_turn = turn[j];
            }
        }
        keep.push(nd - 1);
        if keep.len() <= budget {
            curve.extend(keep.iter().map(|&j| CurvePoint {
                pos: dense[j].0 + base,
                age: dense[j].1,
                dist: arc[j],
                speed: dense[j].2,
                sweep: sweep[j],
                curl: curl[j],
            }));
            return;
        }
        step *= 1.3;
        max_turn *= 1.3;
    }
}

/// Extra half width (m) of the band a hull lays where its after body swings sideways
/// (`sweep` = sine of the angle to its path): the after body, [`AFTER_BODY`] of the length,
/// sweeps a band that much wider (rudder hard over, and most where the stern swings across
/// as the rudder is reversed: observed, a broad smeared patch wider than the hull behind
/// the stern; `notes/observed/presentation/wake.md`). None for torpedoes.
fn sweep_width(w: &OwnedWake, sweep: f32) -> f32 {
    match w.kind {
        WakeKind::Bubbles { .. } => 0.0,
        _ => 0.5 * AFTER_BODY * w.length * sweep,
    }
}

/// Intensity of a torpedo's surface strip at age `a` (s) where the torpedo ran at `speed`
/// (m/s): white at the tail, fading like a hull's white strip ([`trail_intensity`]) to
/// nothing at the strip's time; faded in with speed between the data's opacity speeds
/// (`GlobalTransparency` Min 0.2, Full 5.0 in 10 m/s units in every set: a torpedo at 30
/// to 44 kn lays a third to half of full white, a faint line), so a spent torpedo, stopped,
/// lays none. Without them full from 5 m/s.
fn strip_intensity(strip: &WakeStrip, a: f32, speed: f32) -> f32 {
    let [lo, full] = strip
        .opacity
        .filter(|[lo, full]| full > lo)
        .unwrap_or([0.0, 5.0]);
    let laid = ((speed - lo) / (full - lo)).clamp(0.0, 1.0);
    laid * (1.0 - a.max(0.0) / strip.time.max(0.1)).max(0.0).powf(1.3)
}

/// The part of a trail curve a surface strip covers: the points younger than its time and
/// the first older one (where it has faded to nothing).
fn strip_points(trail: &[CurvePoint], strip: &WakeStrip) -> usize {
    trail
        .iter()
        .position(|c| c.age >= strip.time)
        .map_or(trail.len(), |k| k + 1)
}

/// World-fixed coordinate along a trail (m) for its streaks: the time the water was laid
/// (wrapped every hour) times the speed there. A parcel of water keeps it as the hull runs
/// on, so the streaks follow the curve and stay where the foam is.
fn along(time: f64, age: f32, speed: f32) -> f32 {
    ((time - f64::from(age)).rem_euclid(3600.0) as f32) * speed.max(1.0)
}

/// The foam's texture drift at a trail point of `w` laid `age` seconds ago at `speed` (m/s):
/// seconds of drift at the full scroll, the age times the share of the scroll its strip's
/// `Speed[]` table gives at that speed ([`StripFoam::scroll_share`]; a strip without the
/// table and the other kinds the full scroll). The foam was laid still and has drifted on
/// the water since, at the rate the ship's speed set, so a stopped ship's new foam stays
/// put and the old trail keeps its drift; along the trail the drift grows smoothly with
/// the age (no seam).
fn drift_at(w: &OwnedWake, age: f32, speed: f32) -> f32 {
    let share = match (w.kind, w.hull_strip) {
        (WakeKind::Hull, Some(strip)) => strip.foam.scroll_share(speed),
        _ => 1.0,
    };
    (share * age.max(0.0)).min(DRIFT_MAX)
}

/// Longest drift passed to the shader (s; an hour, the foam clock's wrap: whole tiles).
const DRIFT_MAX: f32 = 3600.0;

/// The foam layers wake `w` draws, as the shader's bit mask (its strip's `DisplayLayerN`;
/// all four without a strip).
fn layer_mask(w: &OwnedWake) -> f32 {
    let foam = match (w.kind, w.hull_strip) {
        (WakeKind::Hull, Some(strip)) => strip.foam,
        _ => StripFoam::default(),
    };
    foam.mask() as f32
}

/// The foam animation's clock (s): the effects time wrapped every hour (the layers' frame
/// rates and drifts fit whole loops and tiles into an hour, `ocean.wgsl`, so the wrap does
/// not show).
pub(crate) fn foam_clock(time: f64) -> f32 {
    time.rem_euclid(3600.0) as f32
}

/// Packs the wakes for the shader, relative to `camera` (render frame, its origin at world
/// `origin`) at simulation `time`. Wakes are taken nearest first until [`MAX_WAKES`] or the
/// point budget is used. `kelvin` switches the wave pattern. Returns the uniforms and the
/// number of wakes packed.
pub(crate) fn pack(
    wakes: &[OwnedWake],
    camera: Vec3,
    origin: DVec2,
    time: f64,
    kelvin: bool,
    scratch: &mut TrailScratch,
) -> (WakeUniforms, u32) {
    let mut u = WakeUniforms::default();
    let cam = Vec2::new(camera.x, camera.z);
    let mut order = std::mem::take(&mut scratch.order);
    order.clear();
    order.extend(
        wakes
            .iter()
            .enumerate()
            .map(|(i, w)| (Vec2::new(w.position.x, w.position.z).distance(cam), i)),
    );
    order.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    let mut track = std::mem::take(&mut scratch.track);
    let mut count = 0usize;
    let mut used = 0usize;
    let mut chunks = 0usize;
    for &(_, i) in &order {
        if count == MAX_WAKES {
            break;
        }
        let w = &wakes[i];
        stern_trail_into(w, &mut track);
        curve_trail_into(&track, w.length, MAX_POINTS_PER_WAKE, scratch);
        let trail = &scratch.curve;
        if used + trail.len() > MAX_WAKE_POINTS {
            break;
        }
        let forward = heading_forward(w.heading);
        let bow = Vec2::new(w.position.x, w.position.z) + forward * (0.5 * w.length) - cam;
        let (amp, range) = if kelvin {
            kelvin_amplitude(w)
        } else {
            (0.0, 0.0)
        };
        // Bounding circle of everything the wake draws (pattern, bow wave, trail); the
        // hull's own terms (Kelvin waves, hull foam) within the circle round its square
        // about the bow.
        let hull_half = if amp > 0.0 {
            range.max(w.length * 1.5)
        } else {
            w.length * 1.5 + w.beam * 3.0
        };
        let mut lo = bow - Vec2::splat(hull_half);
        let mut hi = bow + Vec2::splat(hull_half);
        for (k, c) in trail.iter().enumerate() {
            let mut rel = c.pos - cam;
            let mut hw = trail_half_width(w, c.age, c.dist, c.speed) + sweep_width(w, c.sweep);
            if w.kind == WakeKind::Hull {
                let offset = turn_spread(trail, k, w.beam, hw);
                rel += offset;
                hw += offset.length();
            }
            lo = lo.min(rel - Vec2::splat(2.0 * hw));
            hi = hi.max(rel + Vec2::splat(2.0 * hw));
            u.points[used + k] = [
                rel.x,
                rel.y,
                hw,
                trail_intensity(w, c.age, c.speed, c.curl.abs()),
            ];
            let j = used + k;
            u.along[j / 4][j % 4] = along(time, c.age, c.speed);
            u.drift[j / 4][j % 4] = drift_at(w, c.age, c.speed);
        }
        let centre = 0.5 * (lo + hi);
        let radius = 0.5 * (hi - lo).length();
        let kind = match w.kind {
            WakeKind::Hull => 0.0,
            WakeKind::Submerged { .. } => 1.0,
            WakeKind::Bubbles { .. } => 2.0,
        };
        let base = 4 * count;
        let flow = flow_offset(origin, bow + cam, forward);
        set_flow(&mut u, count, flow);
        if w.kind == WakeKind::Hull {
            u.skirt[count / 4][count % 4] = strip_half_width(w, w.speed);
        }
        u.wakes[base] = [bow.x, bow.y, forward.x, forward.y];
        u.wakes[base + 1] = [w.speed, w.length, w.beam, kind];
        u.wakes[base + 2] = [amp, range, bow_strength(w), trail.len() as f32];
        u.wakes[base + 3] = [used as f32, centre.x, centre.y, radius];
        let n = write_chunks(&mut u, used, trail.len(), chunks);
        u.reach[count] = [
            hull_half * std::f32::consts::SQRT_2,
            chunks as f32,
            n as f32,
            layer_mask(w),
        ];
        chunks += n;
        used += trail.len();
        count += 1;
        // A torpedo's surface strip: its own entry (kind 3) along the young part of the
        // same curve, a thin white line over the bubbles.
        if let WakeKind::Bubbles {
            strip: Some(strip), ..
        } = w.kind
        {
            let n = strip_points(trail, &strip);
            if count == MAX_WAKES || n < 2 || used + n > MAX_WAKE_POINTS {
                continue;
            }
            let mut lo = bow;
            let mut hi = bow;
            for (k, c) in trail[..n].iter().enumerate() {
                let rel = c.pos - cam;
                lo = lo.min(rel - Vec2::splat(4.0 * strip.half_width));
                hi = hi.max(rel + Vec2::splat(4.0 * strip.half_width));
                u.points[used + k] = [
                    rel.x,
                    rel.y,
                    strip.half_width,
                    strip_intensity(&strip, c.age, c.speed),
                ];
                let j = used + k;
                u.along[j / 4][j % 4] = along(time, c.age, c.speed);
                u.drift[j / 4][j % 4] = drift_at(w, c.age, c.speed);
            }
            // (Slack for the shader's widening of a line thinner than a pixel.)
            let radius = 0.5 * (hi - lo).length() + 4.0;
            let centre = 0.5 * (lo + hi);
            let base = 4 * count;
            set_flow(&mut u, count, flow);
            u.wakes[base] = [bow.x, bow.y, forward.x, forward.y];
            u.wakes[base + 1] = [w.speed, w.length, w.beam, 3.0];
            u.wakes[base + 2] = [0.0, 0.0, 0.0, n as f32];
            u.wakes[base + 3] = [used as f32, centre.x, centre.y, radius];
            // (No hull terms: the strip is only its trail.)
            let k = write_chunks(&mut u, used, n, chunks);
            u.reach[count] = [0.0, chunks as f32, k as f32, layer_mask(w)];
            chunks += k;
            used += n;
            count += 1;
        }
    }
    u.params = [
        count as f32,
        if kelvin { 1.0 } else { 0.0 },
        0.0,
        foam_clock(time),
    ];
    scratch.order = order;
    scratch.track = track;
    (u, count as u32)
}

/// Writes the chunks of the trail points `first..first + n` from chunk `at` on: per
/// [`CHUNK_SEGMENTS`] segments the bounding circle of their points (a little slack for the
/// shader's rounding) and their largest half width. Returns the number of chunks.
fn write_chunks(u: &mut WakeUniforms, first: usize, n: usize, at: usize) -> usize {
    let segments = n.saturating_sub(1);
    let count = segments.div_ceil(CHUNK_SEGMENTS);
    for k in 0..count {
        let a = first + k * CHUNK_SEGMENTS;
        let b = (a + CHUNK_SEGMENTS).min(first + n - 1);
        let pts = &u.points[a..=b];
        let (mut lo, mut hi) = (Vec2::splat(f32::MAX), Vec2::splat(f32::MIN));
        let mut hw = 0.0f32;
        for p in pts {
            let q = Vec2::new(p[0], p[1]);
            lo = lo.min(q);
            hi = hi.max(q);
            hw = hw.max(p[2]);
        }
        let centre = 0.5 * (lo + hi);
        let radius = pts
            .iter()
            .map(|p| Vec2::new(p[0], p[1]).distance(centre))
            .fold(0.0f32, f32::max);
        u.chunks[at + k] = [centre.x, centre.y, radius * 1.001 + 0.01, hw];
    }
    count
}

/// Stores wake `index`'s [`flow_offset`].
fn set_flow(u: &mut WakeUniforms, index: usize, flow: [f32; 2]) {
    let slot = &mut u.flow[index / 2];
    slot[2 * (index % 2)] = flow[0];
    slot[2 * (index % 2) + 1] = flow[1];
}

/// Writes the sea-surface patches of sinking ships (`sinking::derive`, at most
/// [`MAX_PATCHES`]) relative to `camera`: per patch the centre and long axis, then half
/// length, half width, kind and strength (`ocean.wgsl`, `sample_patches`).
pub(crate) fn pack_patches(u: &mut WakeUniforms, patches: &[Patch], camera: Vec3) {
    let cam = Vec2::new(camera.x, camera.z);
    let n = patches.len().min(MAX_PATCHES);
    for (i, p) in patches.iter().take(n).enumerate() {
        let c = p.centre - cam;
        u.patches[2 * i] = [c.x, c.y, p.axis.x, p.axis.y];
        u.patches[2 * i + 1] = [
            p.half_length,
            p.half_width,
            p.kind as u32 as f32,
            p.strength,
        ];
    }
    u.params[2] = n as f32;
}

/// Hulls whose stem spray is drawn as particles (the nearest).
const MAX_WASH_HULLS: usize = 8;
/// No stem spray beyond this distance from the camera (m): a 2 m puff is about a pixel
/// there at 1080 lines.
const WASH_RANGE: f32 = 1500.0;

/// The working lists of [`wash`], kept between frames.
#[derive(Debug, Default)]
pub(crate) struct WashScratch {
    /// Hulls under way in range: index, distance.
    near: Vec<(usize, f32)>,
    /// The sea along a stem's track ([`bow_bursts`]).
    track: SeaTrack,
}

/// What the wash of every hull shares in one frame ([`wash`]).
#[derive(Clone, Copy)]
pub(crate) struct WashFrame<'a> {
    /// Effects time (s).
    pub(crate) time: f64,
    /// Particle density (the graphics setting).
    pub(crate) density: f32,
    /// The spray's tint (the wake's colour, at most white).
    pub(crate) tint: Vec3,
    /// The sea surface height at (x, z).
    pub(crate) surface: &'a dyn Fn(f32, f32) -> f32,
}

/// The spray at the stems of the surface hulls under way as particle groups added to `out`,
/// one per hull (the nearest [`MAX_WASH_HULLS`] within [`WASH_RANGE`]; see [`hull_wash`]),
/// tinted by the frame's `tint`.
pub(crate) fn wash(
    wakes: &[OwnedWake],
    frame: WashFrame<'_>,
    camera: Vec3,
    out: &mut ParticleGroups,
    scratch: &mut WashScratch,
) {
    let near = &mut scratch.near;
    near.clear();
    near.extend(
        wakes
            .iter()
            .enumerate()
            .filter(|(_, w)| matches!(w.kind, WakeKind::Hull) && w.speed > 1.0)
            .map(|(i, w)| {
                let d = Vec2::new(w.position.x - camera.x, w.position.z - camera.z).length();
                // Distance to the nearest point of the hull, roughly.
                (
                    i,
                    (d - 0.5 * w.length).max(0.0).hypot(camera.y - w.position.y),
                )
            })
            .filter(|(_, d)| *d < WASH_RANGE),
    );
    near.sort_unstable_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)));
    near.truncate(MAX_WASH_HULLS);
    for &(i, _) in near.iter() {
        let group = out.start();
        hull_wash(&wakes[i], i as u32, frame, group, &mut scratch.track, None);
        out.finish();
    }
}

/// [`wash`] into groups of its own (tests).
#[cfg(test)]
fn wash_groups(
    wakes: &[OwnedWake],
    time: f64,
    density: f32,
    camera: Vec3,
    surface: &dyn Fn(f32, f32) -> f32,
) -> Vec<Vec<Particle>> {
    let mut out = ParticleGroups::default();
    let frame = WashFrame {
        time,
        density,
        tint: Vec3::ONE,
        surface,
    };
    wash(wakes, frame, camera, &mut out, &mut WashScratch::default());
    out.as_slice().to_vec()
}

/// Waterline half breadth `x` metres behind the stem (as the ocean shader's side wash).
/// How far (m) the stem's spray starts ahead of the hull's centre: its class's bow spray
/// generators ([`super::BowSpray::forward`], at most half the length), else half the length.
fn stem_ahead(w: &OwnedWake) -> f32 {
    let half = 0.5 * w.length;
    w.bow_spray.map_or(half, |b| b.forward.clamp(0.0, half))
}

fn half_breadth(w: &OwnedWake, x: f32) -> f32 {
    let l = w.length;
    0.5 * w.beam
        * (x.max(0.0) / (0.15 * l)).clamp(0.0, 1.0).sqrt()
        * (1.0 - 0.35 * smoothstep(0.85 * l, l, x))
}

/// The spray a surface hull throws up at its stem (`documentation/rendering/effects/wakes.md`,
/// "Wakes", "Hull wash"): drops thrown up and out at the stem rising with speed (`0.3` of
/// `1.2 U²/2g`, at most half the beam) and the bow bursts when the stem meets a crest. The
/// white water along the hull is the sea's own foam and the raised water of the hull map,
/// laid on the surface, not particles. Stateless (emission slots).
fn hull_wash(
    w: &OwnedWake,
    index: u32,
    frame: WashFrame<'_>,
    out: &mut Vec<Particle>,
    track: &mut SeaTrack,
    mut keys: Option<&mut Vec<u64>>,
) {
    let WashFrame {
        time,
        density,
        tint,
        surface,
    } = frame;
    // Each puff's identity (kind, slot), for following it from frame to frame (tests).
    let mut emit = |key: u64, p: Particle| {
        out.push(p);
        if let Some(k) = keys.as_deref_mut() {
            k.push(key);
        }
    };
    let v = w.speed;
    let strength = hull_opacity(w, v).min(1.0);
    if strength < 0.02 {
        return;
    }
    let l = w.length;
    let fwd = heading_forward(w.heading);
    let side = Vec2::new(-fwd.y, fwd.x);
    let stem = stem_ahead(w);
    let bow = Vec2::new(w.position.x, w.position.z) + fwd * stem;
    let height = (1.2 * v * v / (2.0 * G)).min(0.5 * w.beam).min(4.0);
    let seed = hash_triple(w.length.to_bits(), w.beam.to_bits(), index);
    let at = |x: f32, y: f32| bow - fwd * x + side * y;
    let rate = density.max(0.1);
    // Spray at the stem: drops thrown up and out, left behind as the hull runs on (a hull
    // with its class's generators throws theirs instead, `hull_spray`).
    let (interval, life) = (0.06 / rate, 1.0);
    let count = if w.bow_spray.is_some_and(|b| b.spray.is_some()) {
        0
    } else {
        (life / interval).ceil() as u32 + 1
    };
    let up = (2.0 * G * 0.3 * height).sqrt();
    for (k, a) in emitted(time, interval, life, count) {
        let r = |j| rand3(seed ^ 0x7370_7279, k, j);
        let sign = if r(0) < 0.5 { 1.0 } else { -1.0 };
        let vy = up * (0.5 + 0.5 * r(1));
        let y = vy * a - 0.5 * G * a * a;
        if y < -0.2 {
            continue;
        }
        // (Small, dense drops: larger, thinner puffs read from above as grey discs.)
        let size = (0.25 + 0.18 * height) * (0.7 + 0.6 * r(4)) * (1.0 + a);
        // Its front edge at the stem at the earliest.
        let x = v * a + 0.03 * l * r(2) + 0.5 * size;
        let off = half_breadth(w, x + 0.5 * l - stem) + 0.3 + (0.5 + 1.5 * r(3)) * a * up;
        let xz = at(x, sign * off);
        let mut p = Particle::new(
            Vec3::new(xz.x, surface(xz.x, xz.y) + y.max(0.0), xz.y),
            size,
            SpriteLayer::Droplets,
        );
        // Stretched along its flight (up and out, falling back).
        p.streak = Vec3::new(0.0, (vy - G * a) * 0.05, 0.0) + {
            let o = side * (sign * (1.5 * up));
            Vec3::new(o.x, 0.0, o.y) * 0.05
        };
        p.albedo = 0.95 * tint;
        p.opacity = 0.6 * strength * smoothstep(0.0, 0.08, a) * (1.0 - smoothstep(0.4, 1.0, a));
        p.forward = 0.6;
        p.extinction = 0.1;
        p.rotation = TAU * r(5);
        emit(5 << 32 | u64::from(k), p);
    }
    bow_bursts(w, seed, frame, rate, strength, track, &mut emit);
}

/// Seconds a bow burst's droplets live at most for a hull without bow spray generators in
/// its data (theirs: [`super::BowSpray::life`], 0.75–4 s; 2 s for the boats, the battleships and
/// the small merchants, 1 s for the destroyers, escorts and light cruisers); most fall back
/// to the sea sooner.
const BURST_LIFE: f32 = 2.0;
/// Particles a second the bow generators throw for which a burst emits 500 a second at
/// full density: the Type VII's pair (500 each), on which the bursts' look was fitted. A
/// hull's data scales its bursts' rate by its own over this.
const BURST_RATE_REF: f32 = 1000.0;
/// Rise of the sea at the stem above the hull's mean waterline (m) at which the bow
/// starts throwing spray, and where the burst is full. *Guess*, fitted to the observer's
/// screenshots (2026-12-13): bursts as the bow meets a crest in a light to moderate sea.
const BURST_RISE: (f32, f32) = (0.0, 0.4);
/// Speed (m/s) at which the water climbs the stem (the hull's speed times the slope of the
/// sea ahead of it) where the bow starts to slam, and where the slam is full. *Guess*.
const BURST_SLAM: (f32, f32) = (0.25, 1.2);
/// Share of a burst's particles that are fans of water (wide sheets), and of thin veil;
/// the rest are streaks of droplets. *Our choice*: the data's bow spray is many small
/// particles (`Size` 0.2–0.3 m, rates 500–2000 a second, white, opaque early in life).
const BURST_FANS: f32 = 0.18;
const BURST_VEIL: f32 = 0.06;
/// Spacing (m) of the sea's heights read along the stem's track for the bursts' gate,
/// linearly interpolated in between ([`SeaTrack`]): the slots are a centimetre or two apart
/// along the track, and the sea's finest waves bend it over decimetres (interpolating over
/// 0.1 m moves the gate by well under 1 %, and reads the sea 10–20 times less often).
const TRACK_STEP: f32 = 0.1;
/// Half the base (m) of the sea's slope ahead of the stem in the bursts' gate.
const SLOPE_BASE: f32 = 1.5;

/// The sea's height along a line (a stem's track), read every `step` metres and linearly
/// interpolated in between; kept between frames.
#[derive(Debug, Default)]
pub(crate) struct SeaTrack {
    heights: Vec<f32>,
    /// Distance behind the start of the first height, and the spacing (m).
    from: f32,
    step: f32,
}

impl SeaTrack {
    /// Reads `surface` along `start − dir · d` for `d` from `from` to at least `to`.
    fn fill(
        &mut self,
        surface: &dyn Fn(f32, f32) -> f32,
        start: Vec2,
        dir: Vec2,
        (from, to): (f32, f32),
        step: f32,
    ) {
        let points = ((to - from) / step).ceil() as usize + 2;
        self.from = from;
        self.step = step;
        self.heights.clear();
        self.heights.extend((0..points).map(|n| {
            let p = start - dir * (n as f32 * step + from);
            surface(p.x, p.y)
        }));
    }

    /// The height `d` m along the line (clamped to the part read).
    fn at(&self, d: f32) -> f32 {
        let h = &self.heights;
        let u = ((d - self.from) / self.step).clamp(0.0, (h.len() - 1) as f32);
        let n = (u.floor() as usize).min(h.len() - 2);
        h[n] + (h[n + 1] - h[n]) * (u - n as f32)
    }
}

/// Bursts of spray at the stem as the bow slams into a wave crest (observed: the observer,
/// 2026-12-13, screenshots at flank in a light to moderate sea: white spray thrown up
/// round the stem, wider than the hull, 2 to 4 m above the deck, drifting back, briefly).
/// The water is thrown up and outward as a fast sheet breaking into streaks of droplets:
/// each particle flies ballistically (thrown up at 4–8 m/s and out at 1.5–4.5 m/s, a
/// little forward with the bow) and is drawn stretched along its velocity, with opaque
/// white cores and fine droplet edges ([`SpriteLayer::Droplets`]); it falls back under
/// gravity within about 1–2 s and ends where it meets the sea; a thin veil of mist fades
/// within a second. No round puffs (a cloud of soft round puffs read as cotton balls over
/// the casing, the observer on our build). The data gives each boat bow spray generators
/// that emit only while the stem is within a height window of the sea
/// (`FastGenHeightControl`, `notes/formats/val.md`). Stateless: each particle is gated by
/// the slam where the stem was when it was thrown, read from the sea now (a crest moves
/// little in its life): the water climbing the stem (`U ×` the slope of the sea ahead of
/// it) and the sea's rise there above the hull's mean waterline, so bursts come with the
/// sea, not on a timer, and never pop.
/// `rate` is the frame's particle density (at least 0.1), `strength` the hull wash's.
fn bow_bursts(
    w: &OwnedWake,
    seed: u32,
    frame: WashFrame<'_>,
    rate: f32,
    strength: f32,
    track: &mut SeaTrack,
    emit: &mut dyn FnMut(u64, Particle),
) {
    let WashFrame {
        time,
        tint,
        surface,
        ..
    } = frame;
    let v = w.speed;
    let l = w.length;
    if v < 0.5 {
        return;
    }
    let fwd = heading_forward(w.heading);
    let side = Vec2::new(-fwd.y, fwd.x);
    let centre = Vec2::new(w.position.x, w.position.z);
    let bow = centre + fwd * stem_ahead(w);
    // The data's speed window: none below it, the low end's scales of opacity, life and
    // size growing to full at its top (`FastGenSpeedControl`); without it our ramp.
    let (drive, [life_scale, size_scale]) =
        match w.bow_spray.and_then(|b| b.speeds.map(|s| (s, b.low))) {
            Some(([lo, hi], low)) => {
                if v < lo {
                    return;
                }
                let f = ((v - lo) / (hi - lo).max(0.01)).clamp(0.0, 1.0);
                let at = |k: f32| k + (1.0 - k) * f;
                (at(low[0]), [at(low[1]), at(low[2])])
            }
            None => (smoothstep(2.0, 7.0, v), [1.0, 1.0]),
        };
    let life = w.bow_spray.map_or(BURST_LIFE, |b| b.life) * life_scale.max(0.05);
    let rate = rate
        * w.bow_spray
            .map_or(1.0, |b| (b.rate / BURST_RATE_REF).clamp(0.1, 4.0));
    // The hull's mean waterline: the sea along its middle half.
    let mean = [-0.25f32, 0.0, 0.25]
        .iter()
        .map(|f| {
            let p = centre + fwd * (f * l);
            surface(p.x, p.y)
        })
        .sum::<f32>()
        / 3.0;
    // The faster the hull, the harder it meets the crest.
    let drive = drive * strength;
    let (interval, count) = (0.002 / rate, (life * rate / 0.002).ceil() as u32 + 1);
    let width = w.beam.min(9.0);
    let scale = (width / 6.0).clamp(0.6, 1.5) * size_scale;
    // The sea along the stem's track, from the slope's base ahead of the stem to behind
    // where the oldest particle was thrown.
    track.fill(
        surface,
        bow,
        fwd,
        (-SLOPE_BASE, v * life + SLOPE_BASE),
        TRACK_STEP,
    );
    for (k, a) in emitted(time, interval, life, count) {
        let r = |j| rand3(seed ^ 0x6275_7273, k, j);
        // Where the stem was when this particle was thrown.
        let thrown = bow - fwd * (v * a);
        let here = track.at(v * a);
        let rise = here - mean;
        let slope =
            (track.at(v * a - SLOPE_BASE) - track.at(v * a + SLOPE_BASE)) / (2.0 * SLOPE_BASE);
        let slam = smoothstep(BURST_SLAM.0, BURST_SLAM.1, v * slope);
        let gate = slam * smoothstep(BURST_RISE.0, BURST_RISE.1, rise) * drive;
        if gate <= 0.01 {
            continue;
        }
        let kind = r(6);
        let t = a / life;
        if kind < BURST_VEIL {
            // A thin veil of mist, gone within a second.
            if a > 0.9 {
                continue;
            }
            let out = (r(0) - 0.5) * 2.0 * width * (0.3 + 0.6 * a);
            let xz = thrown + side * out - fwd * (0.03 * l * r(2));
            let mut p = Particle::new(
                Vec3::new(xz.x, here + 0.8 + 1.5 * a * r(1), xz.y),
                (0.8 + 0.8 * r(3)) * (1.0 + a) * scale,
                SpriteLayer::Puff,
            );
            p.albedo = 0.95 * tint;
            p.opacity = 0.12 * gate * smoothstep(0.0, 0.1, a) * (1.0 - smoothstep(0.3, 0.9, a));
            p.forward = 0.6;
            p.extinction = 0.02;
            p.rotation = TAU * r(5);
            emit(6 << 32 | u64::from(k), p);
            continue;
        }
        // Thrown up and out from either side of the stem (harder in a harder slam), a
        // little forward with the bow; air drag slows the droplets (*guess*, 0.6 /s).
        let sign = if r(0) < 0.5 { 1.0 } else { -1.0 };
        let hard = 0.6 + 0.5 * slam;
        let up = (5.0 + 4.0 * r(1)) * hard;
        let out = (1.5 + 3.0 * r(3)) * hard;
        let ahead = 0.25 * v * r(4);
        let drag = (1.0 - (-0.6 * a).exp()) / 0.6;
        let y = up * drag - 0.5 * G * a * a;
        let start = thrown + side * (sign * (0.15 + 0.35 * r(7)) * w.beam.min(9.0) * 0.5);
        let xz = start + (side * (sign * out) + fwd * ahead) * drag;
        let pos = Vec3::new(xz.x, here + 0.2 + y, xz.y);
        // Falls back into the sea: gone where it meets it.
        let sea = surface(xz.x, xz.y);
        if pos.y < sea - 0.1 && a > 0.1 {
            continue;
        }
        let damp = (-0.6 * a).exp();
        let vel2 = (side * (sign * out) + fwd * ahead) * damp;
        let vel = Vec3::new(vel2.x, up * damp - G * a, vel2.y);
        let land = smoothstep(-0.1, 0.4, pos.y - sea);
        let fan = kind < BURST_VEIL + BURST_FANS;
        let mut p = if fan {
            // A fan of water: a wide streak, breaking up as it flies.
            let mut p = Particle::new(pos, (0.9 + 0.7 * r(2)) * scale, SpriteLayer::Spray);
            p.streak = vel * 0.12;
            p.opacity = 0.75 * gate * (1.0 - smoothstep(0.25, 0.7, t));
            p
        } else {
            // A streak of droplets: the data's 0.2–0.3 m particles, stretched along their
            // flight.
            let mut p = Particle::new(pos, (0.3 + 0.3 * r(2)) * scale, SpriteLayer::Droplets);
            p.streak = vel * 0.07;
            p.opacity = 0.95 * gate * (1.0 - smoothstep(0.55, 1.0, t));
            p
        };
        p.opacity *= smoothstep(0.0, 0.04, a) * land;
        p.albedo = tint;
        p.forward = 0.3;
        // White water scatters light on rather than absorbing it: hardly any shadow on
        // the rest of the burst.
        p.extinction = 0.02;
        p.edge_fade = 0.0;
        emit(6 << 32 | u64::from(k), p);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::effects::TrailPoint;

    #[test]
    fn hull_foam_breakup_is_anchored_to_the_world() {
        // The shader's flow coordinate of a world point: its offset from the bow along and
        // across the heading plus the bow's flow_offset. The same world point and bow in
        // two render frames (origins 1234.5 m and 3.2 km apart, as when the focus or the
        // free camera moves the origin) give the same coordinate, modulo the period.
        let forward = heading_forward(0.7);
        let side = Vec2::new(-forward.y, forward.x);
        let bow_world = DVec2::new(5_103_210.25, -2_204_870.5);
        let point_world = bow_world + DVec2::new(-31.0, 12.5);
        let flow_at = |origin: DVec2| {
            let bow = (bow_world - origin).as_vec2();
            let q = (point_world - origin).as_vec2() - bow;
            let [a, s] = flow_offset(origin, bow, forward);
            Vec2::new(q.dot(forward) + a, q.dot(side) + s)
        };
        let a = flow_at(bow_world + DVec2::new(1234.5, -77.0));
        let b = flow_at(bow_world + DVec2::new(-3200.0, 2900.25));
        let period = Vec2::new(FLOW_PERIOD[0] as f32, FLOW_PERIOD[1] as f32);
        let d = a - b;
        let wrapped = d - (d / period).round() * period;
        assert!(wrapped.length() < 0.01, "{a} {b}");
        // Whole cells of every octave in a period (ocean.wgsl `wake_flow_streaks` and the
        // large patches: 7, 2.5, 26 m along; 1.6, 0.6, 7 m across).
        for (period, cells) in [
            (FLOW_PERIOD[0], [7.0, 2.5, 26.0]),
            (FLOW_PERIOD[1], [1.6, 0.6, 7.0]),
        ] {
            for c in cells {
                let n = period / c;
                assert!((n - n.round()).abs() < 1e-9, "{period} / {c}");
            }
        }
    }

    /// Curvature of a hard turn's path (rad/m: a 200 m radius).
    const TURN: f32 = 0.005;

    fn hull(speed: f32) -> OwnedWake {
        OwnedWake {
            position: Vec3::new(100.0, 0.0, -50.0),
            heading: 0.0,
            speed,
            beam: 7.0,
            length: 70.0,
            kind: WakeKind::Hull,
            hull_strip: None,
            bow_spray: None,
            trail: Vec::new(),
        }
    }

    /// A hull of `beam` and `length` at `knots` with the stock data's wake strip
    /// (`time` s, start half width `half` and opacity speeds `opacity` in the data's 10 m
    /// units).
    fn data_hull(
        beam: f32,
        length: f32,
        knots: f32,
        strip: Option<(f32, f32, [f32; 2])>,
    ) -> OwnedWake {
        OwnedWake {
            beam,
            length,
            hull_strip: strip.map(|(time, half, opacity)| HullStrip {
                time,
                half_width: 10.0 * half,
                opacity: Some(opacity.map(|o| 10.0 * o)),
                foam: StripFoam::default(),
            }),
            ..hull(knots * 0.5144)
        }
    }

    #[test]
    fn foam_band_and_trail_follow_each_ships_strip() {
        let band = |w: &OwnedWake| strip_half_width(w, w.speed) / w.beam;
        // The stock data's strips: the Type VIIC at flank, a medium merchant at 8 kn, a
        // destroyer at 25 kn: half widths from the centre line of the data's start width at
        // speed (observed in the original: the boat at flank about 1.5 beams, a beam of white
        // each side of the hull; a slow merchant's narrower).
        let boat = data_hull(6.2, 67.0, 17.0, Some((30.0, 0.9, [0.01, 0.5])));
        let merchant = data_hull(19.5, 140.5, 8.0, Some((120.0, 2.5, [0.1, 0.27])));
        let destroyer = data_hull(11.3, 119.0, 25.0, Some((60.0, 2.1, [0.01, 0.6])));
        for (w, lo, hi) in [
            (&boat, 1.35, 1.55),
            (&merchant, 0.7, 1.0),
            (&destroyer, 1.7, 2.0),
        ] {
            let b = band(w);
            assert!(b > lo && b < hi, "band {b:.2} beams, beam {}", w.beam);
            // The trail at the stern is the band (one strip), and keeps its width over the
            // white strip (observed: no widening behind the stern).
            let stern = trail_half_width(w, 0.0, 0.0, w.speed);
            assert!(
                (stern - strip_half_width(w, w.speed)).abs() < 1e-4,
                "{stern}"
            );
            let end = trail_half_width(w, hull_strip_time(w), 0.0, w.speed);
            assert!((end - stern).abs() < 1e-4, "{end} {stern}");
            // The band runs into the trail at the trail's brightness.
            let at_stern = trail_intensity(w, 0.0, w.speed, 0.0);
            assert!((bow_strength(w) - at_stern).abs() < 1e-4);
        }
        // The strip's time is the data's: its white length is speed times that.
        assert_eq!(hull_strip_time(&merchant), 120.0);
        assert_eq!(hull_strip_time(&destroyer), 60.0);
        // Full opacity from the data's speed in 10 m/s: the merchant from 2.7 m/s (5.2 kn),
        // the boat from 5 m/s (9.7 kn); the boat at 5 kn about half; at rest none.
        assert!(hull_opacity(&merchant, merchant.speed) >= 1.0);
        assert!(hull_opacity(&merchant, 2.6) < 1.0);
        assert!(hull_opacity(&boat, 10.0 * 0.5144) >= 1.0);
        assert!(hull_opacity(&boat, 9.0 * 0.5144) < 1.0);
        let slow = hull_opacity(&boat, 5.0 * 0.5144);
        assert!(slow > 0.45 && slow < 0.65, "{slow}");
        assert_eq!(hull_opacity(&boat, 0.0), 0.0);
        // The band narrows with the speed: little more than the hull at 5 kn.
        let boat_slow = OwnedWake {
            speed: 5.0 * 0.5144,
            ..boat.clone()
        };
        assert!(band(&boat_slow) < 0.5 * band(&boat));
        // Without data the size rule: within 40 % of the data's band, and a smaller share
        // of the beam on a big ship than on the boat.
        for w in [&boat, &merchant, &destroyer] {
            let plain = OwnedWake {
                hull_strip: None,
                ..w.clone()
            };
            let (a, b) = (
                strip_half_width(&plain, plain.speed),
                strip_half_width(w, w.speed),
            );
            assert!((a / b - 1.0).abs() < 0.4, "{a} {b}");
        }
        let battleship = data_hull(37.0, 250.0, 25.0, None);
        assert!(band(&battleship) < 0.85 * band(&data_hull(6.2, 67.0, 17.0, None)));
    }

    #[test]
    fn the_pale_band_stays_a_few_beams_wide() {
        // The stock data's strips (the boat at 17 kn, a merchant at 8 kn, a destroyer at
        // 25 kn): over the whole lifetime the pale band stays within eight beams each side
        // (its faint outer edge; the white widens slowly to two or three beams, the old arcs
        // as broad faint bands). The wakes' bounds grow with it and every sea pixel inside
        // them runs the shader's trail loops: a spread in the wrong units once made the
        // bands about thirty beams wide and the forward pass ten times slower.
        for (beam, length, knots, time, half) in [
            (6.2, 67.0, 17.0, 30.0, 0.9),
            (19.5, 140.5, 8.0, 120.0, 2.5),
            (11.3, 119.0, 25.0, 60.0, 2.1),
        ] {
            let w = data_hull(beam, length, knots, Some((time, half, [0.01, 0.5])));
            let life = lifetime(&w);
            let widest = (0..=100)
                .map(|i| trail_half_width(&w, life * i as f32 / 100.0, 0.0, w.speed))
                .fold(0.0f32, f32::max);
            assert!(widest < 8.0 * beam, "{beam} m beam: {widest} m");
        }
    }

    #[test]
    fn the_white_trail_is_speed_times_the_strip_time() {
        // The data's strips (the boat 30 s, a destroyer 60 s, a merchant 120 s) at 8 and
        // 17 kn on a straight run: the white (intensity over half) reaches back about half
        // the strip time, so its length is the speed times the data's time.
        for time in [30.0, 60.0, 120.0] {
            for knots in [8.0, 17.0] {
                let w = data_hull(6.2, 67.0, knots, Some((time, 0.9, [0.01, 0.5])));
                let v = w.speed;
                let half = (0..=4000)
                    .map(|i| i as f32 * 0.001 * time)
                    .find(|a| trail_intensity(&w, *a, v, 0.0) < 0.5)
                    .expect("fades");
                let length = v * half;
                assert!(
                    length > 0.4 * v * time && length < 0.6 * v * time,
                    "{time} s at {knots} kn: {length} m"
                );
            }
        }
    }

    #[test]
    fn trail_widens_and_fades() {
        let w = hull(8.0);
        let t = strip_time(w.length);
        let v = w.speed;
        assert!(trail_half_width(&w, 0.0, 0.0, v) < trail_half_width(&w, 3.0 * t, 500.0, v));
        // The band's width at the stern, as wide at the end of the strip.
        let stern = strip_half_width(&w, v);
        assert!((trail_half_width(&w, 0.0, 0.0, v) - stern).abs() < 1e-4);
        assert!((trail_half_width(&w, t, 0.0, v) - stern).abs() < 1e-4);
        // White at the stern of a fast hull, fading over the strip time, then a broad pale
        // band spreading and fading out by the lifetime.
        assert!(trail_intensity(&w, 0.0, w.speed, TURN) > 1.0);
        assert!(trail_intensity(&w, 0.65 * t, w.speed, TURN) < 0.7);
        let pale = trail_intensity(&w, 1.2 * t, w.speed, TURN);
        assert!(pale > 0.2 && pale < 0.4, "{pale}");
        assert!(trail_intensity(&w, 3.0 * t, w.speed, TURN) < pale);
        assert_eq!(trail_intensity(&w, lifetime(&w), w.speed, TURN), 0.0);
        // On a straight run the pale band is faint: the white fades into the sea.
        let straight = trail_intensity(&w, 1.2 * t, w.speed, 0.0);
        assert!(straight < 0.4 * pale, "{straight}");
        assert!(trail_intensity(&w, 0.25 * t, w.speed, 0.0) > 0.4);
        // The white holds for the first 0.3 of the strip time, has half gone by 0.55 of it
        // and has faded by 0.8 (observed: an even band over most of its length, fading
        // softly at its end; the data's wake texture: full over its first part, fading out
        // over the rest).
        assert!(trail_intensity(&w, 0.3 * t, w.speed, 0.0) > 1.2);
        let full = trail_intensity(&w, 0.0, w.speed, 0.0);
        assert!(trail_intensity(&w, 0.55 * t, w.speed, 0.0) < 0.55 * full);
        // (Then the straight run's faint pale band.)
        assert!(trail_intensity(&w, 0.75 * t, w.speed, 0.0) < 0.15);
        assert!(
            trail_half_width(&w, 3.0 * t, 0.0, v) > trail_half_width(&w, t, 0.0, v) + 0.5 * w.beam
        );
        // Slow: fainter.
        assert!(
            trail_intensity(&w, 0.0, 2.6, TURN) < 0.7 * trail_intensity(&w, 0.0, w.speed, TURN)
        );
        let t = OwnedWake {
            kind: WakeKind::Bubbles {
                visibility: 1.0,
                strip: None,
            },
            ..hull(20.0)
        };
        assert_eq!(
            trail_intensity(&t, 0.0, 20.0, TURN),
            0.0,
            "bubbles still rising"
        );
        assert!(trail_intensity(&t, 10.0, 20.0, TURN) > 0.5);
        let electric = OwnedWake {
            kind: WakeKind::Bubbles {
                visibility: 0.05,
                strip: None,
            },
            ..t
        };
        assert!(trail_intensity(&electric, 10.0, 20.0, TURN) < 0.1);
    }

    #[test]
    fn bubble_trails_fade_from_their_old_end_and_end() {
        let t = OwnedWake {
            kind: WakeKind::Bubbles {
                visibility: 1.0,
                strip: None,
            },
            ..hull(20.0)
        };
        let i = |a: f32| trail_intensity(&t, a, 20.0, TURN);
        assert!(i(10.0) > i(30.0) && i(30.0) > i(60.0) && i(60.0) > 0.0);
        assert!(i(30.0) > 0.25, "plain for about half a minute: {}", i(30.0));
        assert_eq!(i(BUBBLE_LIFETIME), 0.0);
        assert_eq!(lifetime(&t), BUBBLE_LIFETIME);
        // No samples yet (just launched): no track behind it, not a straight line of a
        // whole lifetime's run.
        assert_eq!(stern_trail(&t).len(), 1);
        // Points past the lifetime are dropped.
        let trail: Vec<TrailPoint> = (1..40)
            .map(|k| TrailPoint {
                position: Vec2::new(100.0, -50.0 + 100.0 * k as f32),
                age: 5.0 * k as f32,
            })
            .collect();
        let old = OwnedWake { trail, ..t.clone() };
        let s = stern_trail(&old);
        assert!(s.iter().all(|p| p.1 <= BUBBLE_LIFETIME));
        assert!((s.last().unwrap().1 - BUBBLE_LIFETIME).abs() < 1e-3);
    }

    #[test]
    fn strip_time_follows_the_data() {
        // The data's strip times: 30 s (67 m), 60 s (115 m), 120 s (190 m).
        assert!((strip_time(67.0) - 30.0).abs() < 0.5);
        assert!((strip_time(115.0) - 60.0).abs() < 3.0);
        assert!((strip_time(190.0) - 120.0).abs() < 6.0);
        assert_eq!(foam_opacity(0.0), 0.0);
        assert!(foam_opacity(2.6) > 0.4 && foam_opacity(2.6) < 0.7);
        assert!(foam_opacity(7.7) > foam_opacity(5.7));
    }

    #[test]
    fn history_speed_lags_a_speed_change() {
        // Was at 3 m/s until now, the order just went to 8 m/s: the stern still shows 3.
        let mut w = hull(8.0);
        w.trail = (1..20)
            .map(|i| TrailPoint {
                position: Vec2::new(100.0, -50.0 + 15.0 * i as f32),
                age: 5.0 * i as f32,
            })
            .collect();
        let t = stern_trail(&w);
        assert!((t[0].3 - 3.0).abs() < 1e-3, "{:?}", t[0]);
        assert!(t.iter().skip(1).all(|p| (p.3 - 3.0).abs() < 1e-3));
    }

    #[test]
    fn wash_rises_with_speed_and_is_stable() {
        let flat = |_: f32, _: f32| 0.0;
        let top = |speed: f32| {
            let g = wash_groups(&[hull(speed)], 100.0, 1.0, Vec3::ZERO, &flat);
            g.iter()
                .flatten()
                .filter(|p| p.opacity > 0.05)
                .map(|p| p.pos.y + 0.5 * p.size)
                .fold(0.0f32, f32::max)
        };
        assert!(
            top(2.6) < top(5.7) && top(5.7) < top(7.7),
            "{} {} {}",
            top(2.6),
            top(5.7),
            top(7.7)
        );
        assert!(wash_groups(&[hull(0.5)], 100.0, 1.0, Vec3::ZERO, &flat).is_empty());
        let a = wash_groups(&[hull(6.0)], 50.0, 1.0, Vec3::ZERO, &flat);
        let b = wash_groups(&[hull(6.0)], 50.0, 1.0, Vec3::ZERO, &flat);
        assert_eq!(a.len(), 1);
        assert!(
            a[0].iter()
                .zip(&b[0])
                .all(|(p, q)| p.pos == q.pos && p.size == q.size)
        );
        // Everything beside the hull, nothing far ahead of the bow.
        let w = hull(6.0);
        let bow_z = w.position.z - 0.5 * w.length;
        assert!(
            a[0].iter().all(|p| p.pos.z > bow_z - 3.0),
            "ahead of the stem"
        );
    }

    /// Along-hull distance behind the stem and signed lateral offset of a render-frame
    /// point (x, z) for the hull `w`.
    fn hull_frame(w: &OwnedWake, p: Vec2) -> (f32, f32) {
        let fwd = heading_forward(w.heading);
        let side = Vec2::new(-fwd.y, fwd.x);
        let bow = Vec2::new(w.position.x, w.position.z) + fwd * (0.5 * w.length);
        let q = p - bow;
        (-q.dot(fwd), q.dot(side))
    }

    #[test]
    fn trail_never_starts_ahead_of_the_stern() {
        // The newest sample is ahead of the hull's centre (a frame drawn between two
        // simulation steps given the newer step's position): skipped. The strip starts on
        // the centre line at the stern, as wide as the hull at least, and runs astern.
        let mut w = hull(6.0);
        let centre = Vec2::new(w.position.x, w.position.z);
        w.trail = std::iter::once(TrailPoint {
            position: centre + Vec2::new(0.0, -3.0),
            age: 0.5,
        })
        .chain((1..30).map(|i| TrailPoint {
            position: centre + Vec2::new(0.0, 30.0 * i as f32),
            age: 5.0 * i as f32,
        }))
        .collect();
        let t = stern_trail(&w);
        let (sx, sy) = hull_frame(&w, t[0].0);
        assert!((sx - w.length).abs() < 1e-3 && sy.abs() < 1e-3);
        assert!(trail_half_width(&w, 0.0, 0.0, w.speed) > 0.5 * w.beam + 1.0);
        for p in &t[1..] {
            let (x, y) = hull_frame(&w, p.0);
            assert!(x > w.length, "a trail point {x:.1} m behind the stem");
            assert!(y.abs() < 1e-3);
        }
        let (u, n) = pack(
            std::slice::from_ref(&w),
            Vec3::ZERO,
            DVec2::ZERO,
            0.0,
            false,
            &mut TrailScratch::default(),
        );
        assert_eq!(n, 1);
        let fwd = heading_forward(w.heading);
        let bow = centre + fwd * (0.5 * w.length);
        for p in &u.points[..t.len()] {
            assert!((Vec2::new(p[0], p[1]) - bow).dot(fwd) < -0.99 * w.length);
        }
    }

    #[test]
    fn foam_drifts_by_each_wakes_speed_and_draws_its_layers() {
        // The stock strips' table: no scroll at rest, the full scroll at 15 m/s.
        let foam = StripFoam {
            shown: [true, true, false, false],
            scroll: [[0.0, 0.0], [0.5, 0.1], [15.0, 1.0], [0.0; 2]],
            rows: 3,
        };
        assert_eq!(foam.scroll_share(0.0), 0.0);
        assert!((foam.scroll_share(7.75) - 0.55).abs() < 1e-4);
        assert_eq!(foam.scroll_share(30.0), 1.0);
        assert_eq!(StripFoam::default().scroll_share(3.0), 1.0);
        assert_eq!(foam.mask(), 0b0011);
        assert_eq!(StripFoam::default().mask(), 0b1111);
        let mut w = data_hull(7.0, 70.0, 15.0, Some((60.0, 2.1, [0.01, 0.6])));
        if let Some(s) = w.hull_strip.as_mut() {
            s.foam = foam;
        }
        let (u, n) = pack(
            std::slice::from_ref(&w),
            Vec3::ZERO,
            DVec2::ZERO,
            100.0,
            false,
            &mut TrailScratch::default(),
        );
        assert_eq!(n, 1);
        assert_eq!(u.reach[0][3], 3.0, "layers 1 and 2");
        // Drift = age × the share at the speed it was laid: zero at the stern, growing
        // aft along the trail at 7.7 m/s (a share of 0.5).
        let count = u.wakes[2][3] as usize;
        let drift: Vec<f32> = (0..count).map(|j| u.drift[j / 4][j % 4]).collect();
        assert!(drift[0] < 0.5, "{drift:?}");
        assert!(drift.windows(2).all(|d| d[1] >= d[0]), "{drift:?}");
        let share = foam.scroll_share(w.speed);
        assert!(*drift.last().unwrap() > 0.4 * share * 60.0, "{drift:?}");
        // Without a strip: the full scroll and every layer.
        let (u, _) = pack(
            std::slice::from_ref(&hull(7.7)),
            Vec3::ZERO,
            DVec2::ZERO,
            100.0,
            false,
            &mut TrailScratch::default(),
        );
        assert_eq!(u.reach[0][3], 15.0);
        assert!(drift_at(&hull(7.7), 10.0, 7.7) == 10.0);
        assert_eq!(drift_at(&w, 10.0, 0.0), 0.0);
    }

    #[test]
    fn kelvin_weakens_with_depth() {
        let surface = kelvin_amplitude(&hull(4.0)).0;
        let sub = kelvin_amplitude(&OwnedWake {
            kind: WakeKind::Submerged { depth: 10.0 },
            ..hull(4.0)
        })
        .0;
        assert!(surface > 0.05 && sub < 0.01 * surface, "{surface} {sub}");
        assert_eq!(kelvin_amplitude(&hull(0.1)).0, 0.0);
    }

    #[test]
    fn straight_trail_runs_astern() {
        let w = hull(5.0);
        let t = stern_trail(&w);
        assert_eq!(t.len(), STRAIGHT_POINTS + 1);
        // Heading 0 = towards −Z: the trail runs towards +Z from the stern at z = −15.
        assert!((t[0].0 - Vec2::new(100.0, -15.0)).length() < 1e-4);
        assert!(t.windows(2).all(|p| p[1].0.y > p[0].0.y && p[1].1 > p[0].1));
        assert!((t.last().unwrap().1 - lifetime(&w)).abs() < 1e-3);
    }

    #[test]
    fn history_trail_is_cut_at_the_lifetime() {
        let mut w = hull(5.0);
        w.trail = (1..100)
            .map(|i| TrailPoint {
                position: Vec2::new(100.0 + i as f32, -50.0 + 50.0 * i as f32),
                age: 10.0 * i as f32,
            })
            .collect();
        let t = stern_trail(&w);
        assert!(t.len() <= MAX_TRACK_POINTS);
        assert!(t.iter().all(|p| p.1 <= lifetime(&w)));
        assert!(t.windows(2).all(|p| p[1].2 >= p[0].2));
    }

    #[test]
    fn packed_wakes_do_not_depend_on_the_render_origin() {
        // The same hull and camera in two render frames (origins 1.5 km apart): the same
        // camera-relative trail points, the same coordinates along the trail. Before, the
        // trail's resampling ran on render-frame coordinates and its points moved by up to
        // 4.5 m with the origin.
        let at = |shift: Vec2| {
            let wake = OwnedWake {
                position: Vec3::new(-shift.x, 0.0, -120.0 - shift.y),
                heading: 0.3,
                ..hull(8.0)
            };
            let camera = Vec3::new(-shift.x, 30.0, -shift.y);
            pack(
                &[wake],
                camera,
                shift.as_dvec2(),
                10.0,
                true,
                &mut TrailScratch::default(),
            )
            .0
        };
        let (a, b) = (at(Vec2::ZERO), at(Vec2::new(-1234.5, 777.25)));
        for i in 0..MAX_WAKE_POINTS {
            let (p, q) = (a.points[i], b.points[i]);
            assert!(
                (Vec2::new(p[0], p[1]) - Vec2::new(q[0], q[1])).length() < 0.01
                    && (p[2] - q[2]).abs() < 0.01
                    && (p[3] - q[3]).abs() < 1e-4,
                "point {i}: {p:?} {q:?}"
            );
            assert!((a.along[i / 4][i % 4] - b.along[i / 4][i % 4]).abs() < 0.01);
        }
    }

    #[test]
    fn trail_chunks_bound_their_segments() {
        // Hulls with long, turning trails and a torpedo with its surface strip: every
        // wake's chunks follow one another, cover its segments CHUNK_SEGMENTS at a time,
        // and each chunk's circle holds its points (so the shader's distance to the circle
        // is no more than the distance to any of its segments) and its half width is the
        // largest of theirs.
        let mut wakes: Vec<OwnedWake> = (0..6)
            .map(|i| {
                let mut w = OwnedWake {
                    position: Vec3::new(200.0 * i as f32, 0.0, 0.0),
                    ..hull(7.0)
                };
                w.trail = (1..120)
                    .map(|k| TrailPoint {
                        position: Vec2::new(
                            200.0 * i as f32 + 300.0 * (k as f32 * 0.05).sin(),
                            7.0 * k as f32,
                        ),
                        age: k as f32,
                    })
                    .collect();
                w
            })
            .collect();
        wakes.push(OwnedWake {
            position: Vec3::new(50.0, -4.0, -300.0),
            speed: 20.0,
            beam: 0.53,
            length: 7.2,
            kind: WakeKind::Bubbles {
                visibility: 0.2,
                strip: Some(WakeStrip {
                    half_width: 1.5,
                    time: 5.0,
                    opacity: Some([2.0, 50.0]),
                }),
            },
            trail: (1..=40)
                .map(|k| TrailPoint {
                    position: Vec2::new(50.0, -300.0 + 20.0 * k as f32),
                    age: k as f32,
                })
                .collect(),
            ..hull(20.0)
        });
        let cam = Vec3::new(300.0, 20.0, 100.0);
        let (u, n) = pack(
            &wakes,
            cam,
            DVec2::ZERO,
            0.0,
            true,
            &mut TrailScratch::default(),
        );
        assert_eq!(n, 8, "six hulls, the bubbles and the strip");
        let mut next = 0;
        for w in 0..n as usize {
            let first = u.wakes[4 * w + 3][0] as usize;
            let points = u.wakes[4 * w + 2][3] as usize;
            let [_, ch0, chn, _] = u.reach[w];
            assert_eq!(
                ch0 as usize, next,
                "wake {w}: its chunks follow the last wake's"
            );
            assert_eq!(
                chn as usize,
                (points - 1).div_ceil(CHUNK_SEGMENTS),
                "wake {w}"
            );
            for k in 0..chn as usize {
                let [x, z, r, hw] = u.chunks[ch0 as usize + k];
                let a = first + k * CHUNK_SEGMENTS;
                let b = (a + CHUNK_SEGMENTS).min(first + points - 1);
                for p in &u.points[a..=b] {
                    assert!(Vec2::new(p[0], p[1]).distance(Vec2::new(x, z)) <= r);
                    assert!(p[2] <= hw);
                }
            }
            next += chn as usize;
        }
        assert!(next <= MAX_WAKE_CHUNKS);
        // The hull terms: round the bow for the hulls, none for the strip.
        let strip = (0..n as usize)
            .find(|&w| u.wakes[4 * w + 1][3] == 3.0)
            .expect("the strip's entry");
        assert_eq!(u.reach[strip][0], 0.0);
        let hull0 = (0..n as usize)
            .find(|&w| u.wakes[4 * w + 1][3] == 0.0)
            .expect("a hull");
        assert!(u.reach[hull0][0] >= 1.5 * 70.0 * std::f32::consts::SQRT_2 * 0.999);
    }

    #[test]
    fn the_shader_agrees_on_the_trail_chunks() {
        let src = include_str!("../../shaders/ocean.wgsl");
        for line in [
            format!("const WAKE_CHUNK_SEGMENTS: u32 = {CHUNK_SEGMENTS}u;"),
            format!("reach: array<vec4<f32>, {MAX_WAKES}>,"),
            format!("chunks: array<vec4<f32>, {MAX_WAKE_CHUNKS}>,"),
        ] {
            assert!(src.contains(&line), "ocean.wgsl lacks `{line}`");
        }
    }

    #[test]
    fn pack_is_camera_relative_and_bounded() {
        let wakes: Vec<_> = (0..40)
            .map(|i| OwnedWake {
                position: Vec3::new(i as f32 * 100.0, 0.0, 0.0),
                ..hull(6.0)
            })
            .collect();
        let cam = Vec3::new(1000.0, 10.0, 0.0);
        let (u, n) = pack(
            &wakes,
            cam,
            DVec2::ZERO,
            0.0,
            true,
            &mut TrailScratch::default(),
        );
        assert_eq!(
            n as usize,
            (MAX_WAKE_POINTS / (STRAIGHT_POINTS + 1)).min(MAX_WAKES)
        );
        assert_eq!(u.params[0], n as f32);
        // Nearest first: the wake at x = 1000 m is the camera's own column.
        let bow = u.wakes[0];
        assert!(
            bow[0].abs() < 1e-3 && (bow[1] + 35.0).abs() < 1e-3,
            "{bow:?}"
        );
        let (_, none) = pack(
            &[],
            cam,
            DVec2::ZERO,
            0.0,
            true,
            &mut TrailScratch::default(),
        );
        assert_eq!(none, 0);
        let (off, _) = pack(
            &wakes[..1],
            cam,
            DVec2::ZERO,
            0.0,
            false,
            &mut TrailScratch::default(),
        );
        assert_eq!(off.wakes[2][0], 0.0, "no Kelvin amplitude when off");
    }

    /// A stern track sampled every `dt` seconds for `n` samples, newest first: positions
    /// from `at(t)` with `t` the time before now.
    fn track(
        at: impl Fn(f32) -> Vec2,
        speed: f32,
        dt: f32,
        n: usize,
    ) -> Vec<(Vec2, f32, f32, f32)> {
        (0..n)
            .map(|i| {
                let t = i as f32 * dt;
                (at(t), t, 0.0, speed)
            })
            .collect()
    }

    #[test]
    fn a_circular_stern_path_gives_a_round_arc() {
        // The stern on a circle of 140 m at 7 m/s, sampled only every 5 s (35 m chords):
        // the curve stays on the circle between the samples, and the points are close
        // enough that no chord cuts the arc by more than a few centimetres.
        let (r, v) = (140.0f32, 7.0f32);
        let at = |t: f32| {
            let a = v * t / r;
            Vec2::new(r * a.cos(), r * a.sin())
        };
        let c = curve_trail(&track(at, v, 5.0, 20), 67.0, MAX_POINTS_PER_WAKE);
        assert!(
            c.len() <= MAX_POINTS_PER_WAKE && c.len() > 20,
            "{}",
            c.len()
        );
        let mut worst = 0.0f32;
        for p in &c {
            worst = worst.max((p.pos.length() - r).abs());
        }
        assert!(worst < 0.3, "off the circle by {worst:.2} m");
        // No sweep at the stern's own point (it laid a round patch behind the stern in a
        // steady turn) nor at the old end.
        assert!(
            c[0].sweep < 1e-3 && c[c.len() - 1].sweep < 1e-3,
            "{}",
            c[0].sweep
        );
        for pair in c.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            // The chord's sagitta on this circle.
            let chord = a.pos.distance(b.pos);
            assert!(chord * chord / (8.0 * r) < 0.25, "chord {chord:.1} m");
            assert!(b.age > a.age && b.dist > a.dist);
        }
        // Ages and arc length follow the stern's motion.
        let last = c.last().unwrap();
        assert!((last.age - 95.0).abs() < 1e-3);
        assert!(
            (last.dist - v * 95.0).abs() < 0.01 * v * 95.0,
            "{}",
            last.dist
        );
        // A steady turn: the after body follows the path, no sweep (away from the ends).
        let mid = c[c.len() / 2];
        assert!(mid.sweep < 0.02, "{}", mid.sweep);
        // Straight: no sweep, and few points.
        let s = curve_trail(&track(|t| Vec2::new(0.0, 7.0 * t), 7.0, 5.0, 20), 67.0, 64);
        assert!(
            s.len() <= 18 && s.iter().all(|p| p.sweep < 1e-3),
            "{}",
            s.len()
        );
    }

    #[test]
    fn reversing_the_rudder_lays_a_hook() {
        // 60 s hard to port, then 30 s hard to starboard (radius 140 m, 7 m/s), sampled
        // every 1.5 s: the trail runs back from the stern on the new arc and curls the
        // other way into the old one, an S whose two halves turn opposite ways; the
        // sweep peaks on the arcs, not on the straight inflection.
        let (r, v) = (140.0f32, 7.0f32);
        let w = v / r;
        // The path going back in time from now: starboard arc for 30 s, then port.
        let at = |t: f32| -> Vec2 {
            let t1 = t.min(30.0);
            let p1 = Vec2::new(r * (1.0 - (w * t1).cos()), -r * (w * t1).sin());
            if t <= 30.0 {
                return p1;
            }
            // On along the tangent at the reversal (going back in time), curving the other
            // way (the new arc bends left going back, the old one right).
            let h = w * 30.0;
            let tangent = Vec2::new(h.sin(), -h.cos());
            let normal = Vec2::new(tangent.y, -tangent.x);
            let a = w * (t - 30.0);
            p1 + tangent * (r * a.sin()) + normal * (r * (1.0 - a.cos()))
        };
        let c = curve_trail(&track(at, v, 1.5, 61), 67.0, MAX_POINTS_PER_WAKE);
        assert!(c.len() <= MAX_POINTS_PER_WAKE);
        let turning = |a: &CurvePoint, b: &CurvePoint, d: &CurvePoint| {
            (b.pos - a.pos).perp_dot(d.pos - b.pos)
        };
        let split = c.iter().position(|p| p.age > 30.0).unwrap();
        assert_eq!(turn_spread(&c, 0, 6.0, 8.0), Vec2::ZERO);
        for age in [15.0, 60.0] {
            let i = c.iter().position(|p| p.age >= age).unwrap();
            let a = c[i].pos - c[i - 1].pos;
            let b = c[i + 1].pos - c[i].pos;
            let offset = turn_spread(&c, i, 6.0, 8.0);
            assert!(offset.dot(b.normalize() - a.normalize()) < 0.0);
            assert!(offset.length() <= 0.32 * 6.0 + 1e-5);
        }
        let new: Vec<f32> = c[..split]
            .windows(3)
            .map(|q| turning(&q[0], &q[1], &q[2]))
            .collect();
        let old: Vec<f32> = c[split..]
            .windows(3)
            .map(|q| turning(&q[0], &q[1], &q[2]))
            .collect();
        let sign = |s: &[f32]| {
            s.iter()
                .filter(|x| x.abs() > 1e-3)
                .map(|x| x.signum())
                .sum::<f32>()
        };
        assert!(
            sign(&new) * sign(&old) < 0.0,
            "both halves turn the same way"
        );
        assert!(sign(&new).abs() >= 0.8 * new.len() as f32 - 2.0);
        // Every point on its arc within a few decimetres of the exact path.
        for p in &c {
            let exact = at(p.age);
            assert!(p.pos.distance(exact) < 0.5, "{:?} vs {exact:?}", p.pos);
        }
        let inflection = c
            .iter()
            .min_by(|a, b| (a.age - 30.0).abs().total_cmp(&(b.age - 30.0).abs()))
            .unwrap();
        // The stern swings across where the rudder was reversed: the sweep peaks there (at
        // most sin β = x/√(1+x²), x = 2κ·L/2, less as the spline rounds the reversal),
        // none on the steady arcs.
        let x = 2.0 * 33.5 / r;
        let peak = c.iter().max_by(|a, b| a.sweep.total_cmp(&b.sweep)).unwrap();
        assert!((peak.age - 30.0).abs() < 3.0, "peak at {} s", peak.age);
        assert!(peak.sweep > 0.25 && peak.sweep <= x / (1.0 + x * x).sqrt() + 0.02);
        assert!(inflection.sweep > 0.25, "{}", inflection.sweep);
        assert!(c[split / 3].sweep < 0.05 && c[split + 2 * (c.len() - split) / 3].sweep < 0.05);
    }

    #[test]
    fn a_torpedo_gyro_turn_keeps_its_short_arc() {
        // A 75° turn on 35 m at 15 m/s (2.9 s), sampled every 0.25 s while turning, then
        // a straight run sampled every 5 s: the curve keeps the arc (points every 6° of
        // it), then runs straight.
        let (r, v) = (35.0f32, 15.0f32);
        let turn = 75f32.to_radians();
        let t_arc = turn * r / v;
        let run = 20.0f32;
        // Forward in time from the launch at the origin heading +y, turning to +x.
        let path = |s: f32| -> Vec2 {
            if s <= t_arc {
                let a = v * s / r;
                Vec2::new(r * (1.0 - a.cos()), r * a.sin())
            } else {
                let end = Vec2::new(r * (1.0 - turn.cos()), r * turn.sin());
                end + Vec2::new(turn.sin(), turn.cos()) * v * (s - t_arc)
            }
        };
        let now = t_arc + run;
        let mut times: Vec<f32> = (0..=12).map(|k| t_arc * k as f32 / 12.0).collect();
        times.extend((1..=4).map(|k| t_arc + 5.0 * k as f32));
        let tr: Vec<_> = times
            .iter()
            .rev()
            .map(|&s| (path(s), now - s, 0.0, v))
            .collect();
        let c = curve_trail(&tr, 7.0, MAX_POINTS_PER_WAKE);
        let on_arc = c.iter().filter(|p| now - p.age < t_arc - 0.1).count();
        assert!(on_arc >= 10, "{on_arc} points on the arc");
        for p in &c {
            // On the arc within 0.3 m; on the straight beyond it within 0.6 m (its first
            // tangent comes from the arc's last chord).
            let e = p.pos.distance(path(now - p.age));
            let tol = if now - p.age <= t_arc { 0.3 } else { 0.6 };
            assert!(e < tol, "{e:.2} m off at {:.2} s", now - p.age);
        }
    }

    #[test]
    fn a_steam_torpedo_lays_a_thin_surface_strip() {
        // A torpedo running north at 20 m/s for 40 s, a trail point every second.
        let strip = WakeStrip {
            half_width: 1.5,
            time: 5.0,
            opacity: Some([2.0, 50.0]),
        };
        let torpedo = |strip| OwnedWake {
            position: Vec3::new(0.0, -4.0, -800.0),
            heading: 0.0,
            speed: 20.0,
            beam: 0.53,
            length: 7.2,
            kind: WakeKind::Bubbles {
                visibility: 0.2,
                strip,
            },
            hull_strip: None,
            bow_spray: None,
            trail: (1..=40)
                .map(|k| TrailPoint {
                    position: Vec2::new(0.0, -800.0 + 20.0 * k as f32),
                    age: k as f32,
                })
                .collect(),
        };
        let cam = Vec3::new(0.0, 50.0, -700.0);
        // Steam: the bubble track and, after it, the strip's own entry.
        let (u, n) = pack(
            &[torpedo(Some(strip))],
            cam,
            DVec2::ZERO,
            0.0,
            true,
            &mut TrailScratch::default(),
        );
        assert_eq!(n, 2);
        assert_eq!(u.wakes[1][3], 2.0);
        assert_eq!(u.wakes[5][3], 3.0);
        let first = u.wakes[7][0] as usize;
        let count = u.wakes[6][3] as usize;
        let pts = &u.points[first..first + count];
        // 1.5 m each side (the data's ±0.15 in 10 m), at 20 m/s (39 kn) laid at
        // (20 − 2) / (50 − 2) = 0.375 of full white at the tail (a faint line), gone by the
        // strip time (about 100 m behind).
        assert!(pts.iter().all(|p| p[2] == 1.5));
        assert!((pts[0][3] - 0.375).abs() < 1e-5, "{}", pts[0][3]);
        assert!(pts.windows(2).all(|p| p[1][3] <= p[0][3]));
        assert_eq!(pts[count - 1][3], 0.0);
        let tail = Vec2::new(pts[0][0], pts[0][1]);
        let end = Vec2::new(pts[count - 1][0], pts[count - 1][1]);
        let reach = tail.distance(end);
        assert!((95.0..=125.0).contains(&reach), "{reach} m");
        assert!((strip_intensity(&strip, 2.5, 20.0) - 0.375 * 0.5f32.powf(1.3)).abs() < 1e-5);
        // A third to half of full white at 30 to 44 kn.
        let (slow, fast) = (
            strip_intensity(&strip, 0.0, 15.4),
            strip_intensity(&strip, 0.0, 22.6),
        );
        assert!(
            slow > 0.25 && slow < 0.34 && fast > 0.4 && fast < 0.5,
            "{slow} {fast}"
        );
        // A stopped (spent) torpedo lays none.
        assert_eq!(strip_intensity(&strip, 0.0, 0.0), 0.0);
        // Electric: the bubble track only.
        let (u, n) = pack(
            &[torpedo(None)],
            cam,
            DVec2::ZERO,
            0.0,
            true,
            &mut TrailScratch::default(),
        );
        assert_eq!(n, 1);
        assert_eq!(u.wakes[1][3], 2.0);
    }

    #[test]
    fn the_bow_throws_spray_into_a_crest_only() {
        // A boat at flank (16 kn).
        let w = OwnedWake {
            beam: 6.2,
            length: 67.0,
            ..hull(8.5)
        };
        let fwd = heading_forward(w.heading);
        let bow = Vec2::new(w.position.x, w.position.z) + fwd * (0.5 * w.length);
        let bursts = |surface: &dyn Fn(f32, f32) -> f32| {
            let (mut ps, mut keys) = (Vec::new(), Vec::new());
            let mut track = SeaTrack::default();
            let frame = WashFrame {
                time: 100.0,
                density: 1.0,
                tint: Vec3::ONE,
                surface,
            };
            hull_wash(&w, 0, frame, &mut ps, &mut track, Some(&mut keys));
            keys.iter()
                .zip(&ps)
                .filter(|(k, _)| **k >> 32 == 6)
                .map(|(_, p)| *p)
                .collect::<Vec<Particle>>()
        };
        // A flat sea: none.
        assert!(bursts(&|_, _| 0.0).is_empty());
        // The bow on the front face of a 1 m crest just ahead of it (the sea climbing the
        // stem), the hull's middle in the flat: spray wider than the hull, up to a few
        // metres over the sea, near the stem.
        let crest = |x: f32, z: f32| {
            let d = Vec2::new(x, z).distance(bow + fwd * 6.0);
            (1.0 - d / 15.0).max(0.0)
        };
        let ps = bursts(&crest);
        assert!(ps.len() > 20, "{}", ps.len());
        let top = ps.iter().map(|p| p.pos.y).fold(0.0f32, f32::max);
        assert!((1.5..=5.0).contains(&top), "{top}");
        let side = Vec2::new(-fwd.y, fwd.x);
        let spread = ps
            .iter()
            .map(|p| (Vec2::new(p.pos.x, p.pos.z) - bow).dot(side).abs())
            .fold(0.0f32, f32::max);
        assert!(spread > 0.5 * w.beam, "{spread}");
        // Streaks of droplets stretched along their flight, a little thin veil, no
        // round puffs of white.
        let streaks = ps.iter().filter(|p| p.streak.length() > 0.05).count();
        assert!(streaks > ps.len() * 8 / 10, "{streaks} of {}", ps.len());
        assert!(
            ps.iter()
                .filter(|p| p.layer == SpriteLayer::Puff)
                .all(|p| p.opacity < 0.15)
        );
        // On the back of the crest (the sea falling away ahead of the stem): no slam.
        let behind = |x: f32, z: f32| {
            let d = Vec2::new(x, z).distance(bow - fwd * 6.0);
            (1.0 - d / 15.0).max(0.0)
        };
        assert!(bursts(&behind).len() < ps.len() / 10);
    }

    #[test]
    fn a_class_bow_generators_set_its_bursts() {
        // A destroyer at 30 kn driving up a long slope of the sea (rising 0.08 m a metre
        // ahead, over the hull's middle): the stem slams all along its track.
        let plain = OwnedWake {
            beam: 11.0,
            length: 114.0,
            ..hull(15.0)
        };
        let fwd = heading_forward(plain.heading);
        let centre = Vec2::new(plain.position.x, plain.position.z);
        let ramp = move |x: f32, z: f32| 0.08 * (Vec2::new(x, z) - centre).dot(fwd).max(0.0);
        let bursts = |w: &OwnedWake| {
            let crest = ramp;
            let (mut ps, mut keys) = (Vec::new(), Vec::new());
            let mut track = SeaTrack::default();
            let frame = WashFrame {
                time: 100.0,
                density: 1.0,
                tint: Vec3::ONE,
                surface: &crest,
            };
            hull_wash(w, 0, frame, &mut ps, &mut track, Some(&mut keys));
            keys.iter()
                .zip(ps)
                .filter(|(k, _)| **k >> 32 == 6)
                .map(|(_, p)| p)
                .collect::<Vec<Particle>>()
        };
        let with = |forward, life, rate| OwnedWake {
            bow_spray: Some(super::super::BowSpray {
                forward,
                life,
                rate,
                speeds: None,
                low: [1.0; 3],
                spray: None,
                model_ahead: 0.0,
                exhaust: 0.0,
                attitude: None,
            }),
            ..plain.clone()
        };
        // Data equal to the defaults (the stem at half the length, 2 s, the reference
        // rate): the same burst.
        let look = |ps: Vec<Particle>| {
            ps.iter()
                .map(|p| (p.pos, p.size, p.opacity, p.streak))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            look(bursts(&with(57.0, BURST_LIFE, BURST_RATE_REF))),
            look(bursts(&plain))
        );
        // How far ahead of the hull's centre the burst's foremost and hindmost particles lie.
        let along = |ps: &[Particle], w: &OwnedWake| {
            let at = Vec2::new(w.position.x, w.position.z);
            ps.iter()
                .map(|p| (Vec2::new(p.pos.x, p.pos.z) - at).dot(fwd))
                .fold((f32::MIN, f32::MAX), |(hi, lo), d| (hi.max(d), lo.min(d)))
        };
        let ahead = |ps: &[Particle], w: &OwnedWake| along(ps, w).0;
        let behind = |ps: &[Particle], w: &OwnedWake| along(ps, w).1;
        // The stock destroyers' bow generators: 2.7 m inside the stem, 1 s, two of 1000 a
        // second. The burst starts there and is gone within the second: the particles left
        // behind the stem by the hull's run lie within about 15 m of it, against about 19 m
        // in 2 s (most fall back to the sea within 1.5 s).
        let destroyer = with(54.3, 1.0, 2000.0);
        let (old, new) = (bursts(&plain), bursts(&destroyer));
        assert!(!old.is_empty() && !new.is_empty());
        assert!(ahead(&new, &destroyer) < ahead(&old, &plain) - 1.0);
        let (trail_new, trail_old) = (54.3 - behind(&new, &destroyer), 57.0 - behind(&old, &plain));
        assert!(trail_new < 17.0, "{trail_new}");
        assert!(trail_old > trail_new + 2.0, "{trail_old} {trail_new}");
        // A merchant's slow, sparse bow spray (250 a second): far fewer particles.
        let sparse = bursts(&with(57.0, BURST_LIFE, 250.0));
        assert!(
            sparse.len() * 3 < old.len(),
            "{} {}",
            sparse.len(),
            old.len()
        );
    }

    #[test]
    fn the_sea_along_the_track_is_the_sea() {
        // A sea with metre-long ripples on longer waves: the interpolated track stays
        // within a few millimetres of the surface it was read from.
        let sea = |x: f32, z: f32| {
            0.8 * (0.21 * x + 0.13 * z).sin()
                + 0.3 * (0.9 * x - 0.7 * z + 1.0).sin()
                + 0.05 * (6.3 * x + 2.3 * z).sin()
        };
        let (start, dir) = (Vec2::new(12.0, -40.0), heading_forward(0.7));
        let mut track = SeaTrack::default();
        track.fill(&sea, start, dir, (-SLOPE_BASE, 20.0), TRACK_STEP);
        let mut worst = 0.0f32;
        for k in 0..2000 {
            let d = -SLOPE_BASE + k as f32 * 0.0107;
            let p = start - dir * d;
            worst = worst.max((track.at(d) - sea(p.x, p.y)).abs());
        }
        assert!(worst < 0.005, "{worst} m");
    }
}
