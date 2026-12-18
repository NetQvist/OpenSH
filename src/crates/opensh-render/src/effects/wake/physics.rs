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

/// Seconds the white foam strip of a surface hull of `length` (m) lasts where it was laid at
/// `speed` (m/s) and the data has no strip: about two and a half hull lengths of run,
/// `2.5 L / U` (the white water of the breaking bow and stern waves "extends aft of the
/// ship for two or three ship lengths" at any speed: Reed and Milgram 2002, in
/// `documentation/rendering/effects/wake-physics.md`, section 3 and "What this means for
/// OpenSH", 4), between [`STRIP_TIME_MIN`] and [`STRIP_TIME_MAX`]. The data's own times
/// ([`hull_strip_time`]) always win.
pub(crate) fn strip_time(length: f32, speed: f32) -> f32 {
    (WHITE_LENGTHS * length.max(0.1) / speed.max(1e-3)).clamp(STRIP_TIME_MIN, STRIP_TIME_MAX)
}

/// Hull lengths of run the white strip lasts without the data's time ([`strip_time`]).
const WHITE_LENGTHS: f32 = 2.5;
/// Bounds of [`strip_time`] (s): the data's own strip times run from 2 s (a mast's) to
/// 400 s; a hull stopping in the water leaves its white for at most three minutes.
const STRIP_TIME_MIN: f32 = 2.0;
const STRIP_TIME_MAX: f32 = 180.0;

/// Seconds a surface hull's white strip lasts where it was laid at `speed` (m/s): its
/// data's `TotalWakeTime` (merchants 120 s, destroyers 60 s, the boats 30 s in stock), else
/// [`strip_time`] of its length and that speed.
pub(crate) fn hull_strip_time(w: &OwnedWake, speed: f32) -> f32 {
    w.hull_strip
        .map(|s| s.time)
        .filter(|t| *t > 0.0)
        .map_or_else(|| strip_time(w.length, speed), |t| t.clamp(2.0, 400.0))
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

/// Exponent of a surface hull's band growing with the distance `x` its water has lain
/// astern, `(1 + x / L)^n`: the turbulent wake of a self-propelled ship widens as `x^(1/5)`
/// (Birkhoff and Zarantonello; measured "very nearly parallel" to it by Milgram, Peltzer and
/// Griffin 1993; `documentation/rendering/effects/wake-physics.md`, section 3 and "What this
/// means for OpenSH", 1: `n` 0.2 for the visible band, 0.4 only early in the turbulent
/// region).
const WAKE_GROWTH: f32 = 0.2;
/// Widest a surface hull's band grows, in beams each side of its centre line (four beams
/// across: the far wake is three to four beams wide five to eight kilometres astern, Somero,
/// Basovich and Paterson 2018; never the eight to ten beams of a longer `x^0.4` growth;
/// same document). A strip already wider in the data keeps the data's width.
const WAKE_WIDEST_BEAMS: f32 = 2.0;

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
    let t = hull_strip_time(w, w.speed);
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

/// Share of a submerged hull's pale aerated band left at the reference point's `depth`
/// (m): full within [`SUBMERGED_BAND_FULL`], gone by [`SUBMERGED_BAND_GONE`]. A hull
/// deeper than a few metres leaves nothing of its own on the surface (at periscope depth
/// and wartime speeds its depth Froude number is below the ~0.3 of any Kelvin wedge and its
/// waves are reduced by `e^(−kh)` to about `10⁻⁵`): only awash, the tower cutting the
/// water, does the hull make waves and foam; the masts' feathers are the dived boat's wake
/// (`documentation/rendering/effects/wake-physics.md`, section 4 and "What this means for
/// OpenSH", 5).
pub(crate) fn submerged_share(depth: f32) -> f32 {
    1.0 - smoothstep(SUBMERGED_BAND_FULL, SUBMERGED_BAND_GONE, depth)
}

/// Reference-point depths (m) over which a submerged hull's aerated band goes
/// ([`submerged_share`]; *ours*, "a few metres" of `wake-physics.md`, section 4).
const SUBMERGED_BAND_FULL: f32 = 3.0;
const SUBMERGED_BAND_GONE: f32 = 6.0;

/// The calm band a surface hull leaves (an enhancement beyond the original, ADR 0009; drawn
/// with the lingering foam setting, `documentation/rendering/ocean/lingering-foam.md`,
/// "The calm band"): behind the white water the turbulence and then the surface films the
/// wake sweeps together damp the short waves in a smooth band two to three beams wide that
/// outlives the foam by minutes to an hour, fading sooner the stronger the wind, and not
/// seen at all in rough seas (Reed and Milgram 2002; Peltzer et al. 1992; Somero et al.
/// 2018; `documentation/rendering/effects/wake-physics.md`, section 3, "The calm 'dark'
/// wake", and "What this means for OpenSH", 3). `wind`: the wind speed (m/s).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct CalmBand {
    /// Seconds over which the band's damping falls to 1/e.
    pub decay: f32,
    /// Seconds after which it is gone (the trail is kept that long).
    pub life: f32,
    /// Share of the band the sea state leaves (0 in rough seas).
    pub share: f32,
}

impl CalmBand {
    /// The band in a wind of `wind` m/s: [`CALM_DECAY`] up to [`CALM_LIGHT_WIND`], shorter
    /// in proportion to the wind above it; gone between [`CALM_ROUGH_WIND`] and
    /// [`CALM_GONE_WIND`] (Beaufort 6, a rough sea); kept at most three decays and
    /// [`CALM_LIFE_MAX`].
    pub(crate) fn in_wind(wind: f32) -> Self {
        let w = wind.max(0.0);
        let decay = CALM_DECAY * (CALM_LIGHT_WIND / w.max(CALM_LIGHT_WIND));
        Self {
            decay,
            life: (3.0 * decay).min(CALM_LIFE_MAX),
            share: 1.0 - smoothstep(CALM_ROUGH_WIND, CALM_GONE_WIND, w),
        }
    }

    /// The band's damping (0 … 1) on the trail of `w` at age `a` (s) where the hull passed
    /// at `speed` (m/s): a surface hull's only (a submerged hull's and a torpedo's tracks
    /// would tell the player more than the data's trail), from about walking pace
    /// (`smoothstep(0.5, 3 m/s)`, as the calm water beside the hull), fading as
    /// `e^(−a/decay)` and out over the last 30 % of its life.
    pub(crate) fn at(&self, w: &OwnedWake, a: f32, speed: f32) -> f32 {
        if w.kind != WakeKind::Hull || self.share <= 0.0 {
            return 0.0;
        }
        let a = a.max(0.0);
        self.share
            * smoothstep(0.5, 3.0, speed)
            * (-a / self.decay.max(1.0)).exp()
            * (1.0 - smoothstep(0.7 * self.life, self.life, a))
    }

    /// Seconds of trail a hull keeps for the band (0 when the sea leaves none).
    pub(crate) fn kept(&self, w: &OwnedWake) -> f32 {
        if w.kind == WakeKind::Hull && self.share > 0.0 {
            self.life
        } else {
            0.0
        }
    }
}

/// Seconds the calm band takes to fade to 1/e in light wind ([`CalmBand`]; *ours*: the real
/// band lasts tens of minutes to an hour in light wind, `wake-physics.md` section 3; the
/// trail's history reaches back ten minutes, [`CALM_LIFE_MAX`]).
const CALM_DECAY: f32 = 300.0;
/// Wind (m/s) up to which the band keeps [`CALM_DECAY`]; above, it fades in proportion
/// sooner (*ours*: "fading faster in stronger wind").
const CALM_LIGHT_WIND: f32 = 3.0;
/// Winds (m/s) over which the band goes: a rough sea shows no far wake (Reed and Milgram
/// 2002); Beaufort 6 begins at 10.8 m/s (*ours*).
const CALM_ROUGH_WIND: f32 = 10.0;
const CALM_GONE_WIND: f32 = 13.0;
/// Longest the band is kept (s): the history of track samples the game passes reaches back
/// ten minutes (`opensh_present::effects::TRAIL_LIFETIME`).
const CALM_LIFE_MAX: f32 = 600.0;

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
/// passed at `speed` (m/s). A surface hull's strip starts at the width of its band along the
/// hull ([`strip_half_width`]) and grows with the run its water has lain astern since it
/// was laid, `x = speed · a` (the point's own age and the speed it was laid at, so a laid
/// point only ever widens): `w₀ (1 + x/L)^`[`WAKE_GROWTH`], at most [`WAKE_WIDEST_BEAMS`]
/// beams (or the data's own start width where that is wider). About 1.3 times its start
/// width three lengths astern, never the eight to ten beams of a pale band spreading on
/// (`documentation/rendering/effects/wake-physics.md`, "What this means for OpenSH", 1). In
/// a turn the band is wider still where the after body sweeps across (`curve_trail`).
pub(crate) fn trail_half_width(w: &OwnedWake, a: f32, d: f32, speed: f32) -> f32 {
    let d = d.max(0.0);
    match w.kind {
        WakeKind::Hull => {
            let start = strip_half_width(w, speed);
            let run = speed.max(0.0) * a.max(0.0);
            let grown = start * (1.0 + run / w.length.max(0.1)).powf(WAKE_GROWTH);
            grown.min(start.max(WAKE_WIDEST_BEAMS * w.beam))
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
            let f = a / hull_strip_time(w, speed);
            // The pale band fades from the white strip's end to the trail's.
            let last = hull_lifetime(w) / hull_strip_time(w, speed);
            let pale = PALE_BAND * pale_share(curl) * (1.0 - smoothstep(0.8, last, f));
            hull_opacity(w, speed) * trail_speed_share(speed) * white_strip(f).max(pale)
        }
        WakeKind::Submerged { depth } => {
            0.5 * speed_factor(speed)
                * (-depth.max(0.0) / 12.0).exp()
                * (-a / 90.0).exp()
                * submerged_share(depth)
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
