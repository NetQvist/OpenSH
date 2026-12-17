use super::*;

/// Signed sideways speed at the bow as a fraction of headway. A circular
/// track gives curvature 2 × lateral offset / chord². Sample over a quarter
/// length so the latest short or interpolated history step cannot steer the wash.
pub(crate) fn bow_sweep(w: &OwnedWake) -> f32 {
    if w.kind != WakeKind::Hull || w.speed < 0.5 {
        return 0.0;
    }
    let fwd = heading_forward(w.heading);
    let centre = Vec2::new(w.position.x, w.position.z);
    let span = (w.length * 0.25).max(1.0);
    let mut last = Vec2::ZERO;
    for point in &w.trail {
        let delta = point.position - centre;
        let aft = -delta.dot(fwd);
        if aft <= -last.dot(fwd) {
            continue;
        }
        if aft >= span {
            let t = (span + last.dot(fwd)) / (aft + last.dot(fwd));
            let chord = last.lerp(delta, t);
            let sweep = w.length * chord.dot(fwd.perp()) / chord.length_squared();
            return sweep.clamp(-0.4, 0.4);
        }
        last = delta;
    }
    0.0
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
/// Longest life (s) of a surface hull's trail: a turn's pale arc is gone within about a
/// minute (the observer, 2026-12-16: an arc well past a minute old still lay on the sea,
/// far too long; at 180 s a turn at flank left kilometres of band behind it). A set with
/// longer strips (GWX's boat 70 s) keeps its white strip and a quarter more. *Our fit*.
const HULL_LIFETIME_MAX: f32 = 60.0;
/// Intensity of that pale band (per foam opacity; the white strip starts at 1): faint, a
/// trace of lace where the white was (*our fit*; 0.5 read as the white strip going on).
const PALE_BAND: f32 = 0.25;

/// Seconds a surface hull's trail lasts: [`HULL_LIFETIME_STRIPS`] strip times, at most
/// [`HULL_LIFETIME_MAX`] and at least the strip's own time and a quarter.
fn hull_lifetime(w: &OwnedWake) -> f32 {
    let t = hull_strip_time(w);
    (HULL_LIFETIME_STRIPS * t)
        .min(HULL_LIFETIME_MAX)
        .max(1.25 * t)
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
pub(super) fn lifetime(w: &OwnedWake) -> f32 {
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
pub(super) fn bow_strength(w: &OwnedWake) -> f32 {
    match w.kind {
        WakeKind::Hull => hull_opacity(w, w.speed) * trail_speed_share(w.speed),
        _ => 0.0,
    }
}
