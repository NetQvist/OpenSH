use super::*;

/// Most particles one bitmap of a burning zone keeps alive ([`emit_fire`], before the
/// density setting).
pub const MAX_FIRE_PER_BITMAP: u32 = 600;
/// Flame sources per burning zone at most: the zone's footprint is covered by up to this
/// many of the effect's flames (*our choice*: a zone's effect plays at each of
/// its boxes, and a burning hold shows a cluster of fireballs about a deck
/// house across).
pub const MAX_FLAME_SOURCES: f32 = 4.0;
/// Radiance of a fire's additive sprites per unit of their colour × opacity (*our fit* to
/// burning merchants: orange fireballs with yellow cores, bright against an
/// overcast sky without whiting it out; the data's other additive sprites use
/// [`ADDITIVE_RADIANCE`]).
pub const FIRE_RADIANCE: f32 = 3.0;
/// A fire's flame sprites are this many times the data's `Size` across (*our fit*: the
/// observer's burning holds show fireballs about a deck house across, 7–8 m on a 140 m
/// merchant; read as the sprite's width the packs' big fire draws them 3.6 m; the propeller
/// wash's reading of `Size` as half the width gives the same factor,
/// `notes/formats/controllers/dat-effects.md`).
pub const FLAME_SIZE: f32 = 3.0;
/// A fire's smoke puffs are this many times the data's `Size` across (*our fit*: read as
/// the sprite's width in the data's 10 m unit, the packs' big smoke grows from 30 to 300 m
/// and its 300 puffs overlap some fifty deep, a flat black wall; the observer's plume is
/// about the fire's width at the deck and 50–90 m wide a hundred metres up).
pub const SMOKE_SIZE: f32 = 0.6;
/// Radiance of a young smoke puff lit from below by its flames (*our fit*: a faint glow at
/// the foot of the column; the observer's burning merchants show no orange-lit smoke by
/// day).
pub const FLAME_UNDERGLOW: f32 = 0.08;
/// Turbulent wander of a fire's smoke puff: its sideways swing as a share of its size now
/// (*our fit*: ragged, billowing edges instead of a smooth column of round puffs).
pub const SMOKE_WANDER: f32 = 0.3;
/// Share of a fire's smoke puff's opacity lost over its life as it spreads (*our fit*:
/// the observer's plumes are opaque in their cores, translucent at their wide tops and
/// fringes; the packs' smoke has no opacity curve).
pub const SMOKE_THINNING: f32 = 0.7;
/// How strongly a fire's smoke puff shades the rest of its plume ([`Particle::extinction`];
/// *our fit*: at 1 the packs' plume of about 300 wide puffs was a flat black shape).
pub const SMOKE_EXTINCTION: f32 = 0.25;
/// The summed radiance of a fire's flames where they overlap most, at most (*our fit*:
/// the data's flames, summed at [`FIRE_RADIANCE`], overlap tens deep on a fire's foot and
/// came out as one blown-out white blob, a flat tent of light on the water at dusk; capped
/// here they stay orange-yellow through the tone curve, the cores the brightest).
pub const FLAME_CORE: f32 = 12.0;
/// How much each flame sprite varies in size and brightness about the data's values, and a
/// fire's slow flicker (*our fit*: the data's flames are all one size, a row of identical
/// shapes; real flames lick and flicker).
pub const FLAME_FLICKER: f32 = 0.35;
/// A fire's smoke puff wider than this (m) is as much fainter (*our fit*: OAE's big smoke
/// lives 50 s and grows past 100 m; its puffs summed at full strength made the column one
/// opaque black ball; thinned by their width it stays a column, dense at its foot and
/// see-through where it has spread).
pub const SMOKE_FADE_WIDTH: f32 = 25.0;
/// Seconds over which a fire's smoke left in the air thins once the fire is out (was the
/// procedural column's 25 s).
pub const SMOKE_OUT_THINNING: f32 = 25.0;

/// What a burning zone's effect needs of its frame ([`emit_fire`]).
#[derive(Debug, Clone, Copy)]
pub(crate) struct FireEmit {
    /// Where the zone burns now (render frame).
    pub origin: Vec3,
    /// The source's velocity (m/s): what it emitted is left behind as it moves on.
    pub velocity: Vec3,
    /// Radius (m) of the zone's footprint the flames cover.
    pub spread: f32,
    /// How fiercely it burns (0 … 1): thins the effect and shrinks its flames.
    pub intensity: f32,
    /// The effects clock (s).
    pub time: f64,
    /// Oldest possible birth, in seconds before this frame.
    pub max_age: f32,
    pub seed: u32,
    /// Particle density setting.
    pub density: f32,
    /// Wind (m/s, horizontal).
    pub wind: Vec3,
    /// Seconds since the fire went out (0 while it burns): nothing is born any more; what
    /// is in the air drifts off and thins.
    pub out_for: f32,
    /// Share of the smoke births kept (0 … 1): fires burning close together share one
    /// column's worth of smoke between them (`effects/particles.md`, "Fires").
    pub smoke_share: f32,
}

/// The particles of a burning zone playing `effect` continuously (the data's `RunMode` 1
/// repeats the generators' life while the zone burns): each bitmap emits at its peak rate
/// in numbered slots, a slot kept when the rate curve at its phase of the generator's run
/// allows it (the curve's pulses); a particle starts where the source was at its birth and
/// then moves as [`emit`]'s (speed along the cone, weight, wind). Flames are spread over the
/// zone's footprint ([`MAX_FLAME_SOURCES`]); smoke swings sideways as it ages
/// ([`SMOKE_WANDER`]), turns slowly, fades in at its birth and out over the last
/// quarter of its life (*our choices*: the data has no opacity curve for these puffs).
pub(crate) fn emit_fire(
    effects: &DataEffects,
    effect: &DataEffect,
    e: FireEmit,
    out: &mut Vec<Particle>,
) {
    let intensity = e.intensity.clamp(0.0, 1.0);
    if !(e.time.is_finite() && intensity > 0.0 && e.origin.is_finite()) {
        return;
    }
    let keep = 0.3 + 0.7 * intensity;
    let thin = (-e.out_for.max(0.0) / SMOKE_OUT_THINNING).exp();
    let moved = Vec3::new(e.velocity.x, 0.0, e.velocity.z);
    let smoke_keep = keep * e.smoke_share.clamp(0.0, 1.0);
    let (flame_scale, flicker) = flame_flicker(effect, &e);
    for (gi, g) in effect.emitters.iter().enumerate() {
        for (bi, b) in g.bitmaps.iter().enumerate() {
            let layer = effects.layer(b);
            let key = e.seed ^ ((gi as u32) << 20) ^ ((bi as u32) << 12) ^ 0x6669_7265;
            // Flames: as many sources as their width fits into the footprint.
            let width = FLAME_SIZE
                * b.size
                * b.size_curve
                    .iter()
                    .map(|k| k[1])
                    .fold(0.0, f32::max)
                    .max(1.0);
            let sources = if b.additive && width > 0.0 {
                (e.spread / width).powi(2).clamp(1.0, MAX_FLAME_SOURCES)
            } else {
                1.0
            };
            // The density setting thins the generators the data flags for it.
            let density = b.density(e.density).clamp(0.05, 1.0);
            let rate = b.rate * sources * density;
            let life_max = b.life + b.life_variation.abs();
            if !(rate > 0.0 && life_max > 0.0) {
                continue;
            }
            let interval = 1.0 / rate;
            let cap = ((MAX_FIRE_PER_BITMAP as f32 * density).ceil() as u32).max(1);
            let count = ((life_max / interval).ceil() as u32 + 1).min(cap);
            let oldest = life_max.min(e.max_age);
            for (k, a) in super::super::particles::emitted(e.time, interval, oldest, count) {
                let ctx = FireCtx {
                    e,
                    intensity,
                    keep,
                    smoke_keep,
                    thin,
                    moved,
                    flame_scale,
                    flicker,
                };
                if let Some(p) = fire_particle(&ctx, g, b, (key, layer), (k, a)) {
                    out.push(p);
                }
            }
        }
    }
}

/// The flames' summed radiance where they overlap (all of them over one source's
/// footprint), brought down to [`FLAME_CORE`]; and the fire's slow flicker.
fn flame_flicker(effect: &DataEffect, e: &FireEmit) -> (f32, f32) {
    let sum: f32 = effect
        .emitters
        .iter()
        .flat_map(|g| g.bitmaps.iter())
        .filter(|b| b.additive)
        .map(|b| {
            let alive = (b.rate * (b.life + b.life_variation.abs()))
                .min(MAX_FIRE_PER_BITMAP as f32)
                .max(0.0);
            alive * b.opacity.max(0.0) * FIRE_RADIANCE
        })
        .sum();
    let t = e.time as f32;
    let phase = (e.seed % 1000) as f32;
    let flicker = 1.0
        + FLAME_FLICKER
            * 0.5
            * ((7.3 * t + phase).sin() * 0.6 + (13.1 * t + 0.37 * phase).sin() * 0.4);
    ((FLAME_CORE / sum.max(1e-3)).min(1.0), flicker)
}

/// What the particles of one burning zone share.
struct FireCtx {
    e: FireEmit,
    intensity: f32,
    /// Share of the flame births kept, and of the smoke's.
    keep: f32,
    smoke_keep: f32,
    /// How much of the smoke is left after the fire went out.
    thin: f32,
    moved: Vec3,
    flame_scale: f32,
    flicker: f32,
}

/// The particle in slot `k` at age `a` of bitmap `b` of generator `g`, or `None` when it is
/// not born, not alive or too faint; `(key, layer)`: the bitmap's seed and sprite layer.
fn fire_particle(
    ctx: &FireCtx,
    g: &DataEmitter,
    b: &DataBitmap,
    (key, layer): (u32, SpriteLayer),
    (k, a): (u32, f32),
) -> Option<Particle> {
    let FireCtx {
        e,
        intensity,
        keep,
        smoke_keep,
        thin,
        moved,
        flame_scale,
        flicker,
    } = *ctx;
    let r = |j: u32| rand3(key, k, j);
    // Born after the fire went out: never.
    if a < e.out_for || r(0) > if b.additive { keep } else { smoke_keep } {
        return None;
    }
    // The rate curve over the generator's repeated run.
    let born = e.time - f64::from(a);
    let phase = (born.rem_euclid(f64::from(g.life)) / f64::from(g.life)) as f32;
    if r(1) > curve_at(&b.rate_curve, phase).clamp(0.0, 1.0) {
        return None;
    }
    let life = (b.life + b.life_variation * (2.0 * r(2) - 1.0)).max(0.05);
    if a >= life {
        return None;
    }
    let s = a / life;
    let dir = in_cone(b.direction, g.cone, r(3), r(4));
    let phi = std::f32::consts::TAU * r(5);
    let reach = if b.additive { e.spread } else { 0.5 * e.spread } + g.radius;
    let rho = reach * r(6).sqrt();
    let start = Vec3::new(phi.cos() * rho, 0.0, phi.sin() * rho);
    let speed = (b.speed + b.speed_variation * (2.0 * r(7) - 1.0)).max(0.0);
    let travel = speed * a * curve_mean(&b.speed_curve, s);
    let fall = 0.5 * G * b.weight * curve_mean(&b.weight_curve, s) * a * a;
    let mut size = (b.size + b.size_variation * (2.0 * r(8) - 1.0)).max(0.0)
        * curve_at(&b.size_curve, s).max(0.0);
    if b.additive {
        size *= FLAME_SIZE * (0.6 + 0.4 * intensity) * (1.0 + FLAME_FLICKER * (2.0 * r(17) - 1.0));
    } else {
        size *= SMOKE_SIZE;
    }
    let mut pos = e.origin - moved * a + g.offset + start + dir * travel + e.wind * (b.wind * a)
        - Vec3::Y * fall;
    let mut opacity = ((b.opacity + b.opacity_variation * (2.0 * r(9) - 1.0))
        * curve_at(&b.opacity_curve, s))
    .clamp(0.0, 1.0);
    if !b.additive {
        // Turbulence: each puff swings about on its own slow tones, the more
        // the bigger it has grown.
        let w1 = std::f32::consts::TAU / (6.0 + 10.0 * r(10));
        let w2 = std::f32::consts::TAU / (5.0 + 9.0 * r(11));
        let p1 = std::f32::consts::TAU * r(12);
        let p2 = std::f32::consts::TAU * r(13);
        let swing = SMOKE_WANDER * size * s.sqrt();
        pos += Vec3::new(
            (w1 * a + p1).sin(),
            0.4 * (w2 * a + p1).cos(),
            (w2 * a + p2).sin(),
        ) * swing;
        opacity *= smoothstep(0.0, (0.04 * life).min(1.0), a)
            * (1.0 - smoothstep(0.75, 1.0, s))
            * (1.0 - SMOKE_THINNING * s)
            * (SMOKE_FADE_WIDTH / size.max(1e-3)).min(1.0)
            * thin;
    }
    if size <= 0.0 || opacity <= 1e-3 || !pos.is_finite() {
        return None;
    }
    let colour = b.colour_at(s);
    let mut p = Particle::new(pos, size, layer);
    if b.additive {
        // Give each tongue a hot foot and a thinner, cooling tip. Stretch
        // along the updraft with a limited lean into the relative airflow.
        let breeze = (e.wind * b.wind - moved).clamp_length_max(10.0);
        let sway = (a * 6.0 + phi).sin() * 0.22;
        let axis = Vec3::Y + breeze * 0.045 + Vec3::new(phi.cos(), 0.0, phi.sin()) * sway;
        // A wide glow bitmap can span several times the burning footprint.
        // Keep its centre at the foot of the fire.
        let height = size.min(10.0) * (0.55 + 0.55 * r(14)) * (0.8 + 0.35 * s);
        p.streak = axis * height;
        p.pos += axis * (height * (0.13 + 0.29 * s));
        p.size *= (0.48 + 0.38 * r(15)) * (1.0 - 0.48 * s);
        p.albedo = Vec3::ZERO;
        p.emissive = colour
            * Vec3::new(1.4, 1.25 - 0.88 * s, 0.85 - 0.68 * s)
            * (opacity
                * FIRE_RADIANCE
                * flame_scale
                * flicker
                * (1.0 + FLAME_FLICKER * (2.0 * r(18) - 1.0)));
        p.opacity = 1.0;
        p.occlusion = 0.0;
    } else {
        // Each puff its own shade (a darker core, lighter wisps).
        p.albedo = colour * (0.6 + 0.8 * r(16));
        p.opacity = opacity;
        // Black smoke absorbs, but hundreds of wide puffs summed at full strength
        // shade the whole plume black (*our fit*).
        p.extinction = SMOKE_EXTINCTION;
        p.forward = 0.15;
        p.rotation = std::f32::consts::TAU * r(14) + 0.15 * (r(15) - 0.5) * a;
        // Lit from below by the flames while young (faint by day).
        p.emissive =
            super::super::particles::fire_color(0.4) * (FLAME_UNDERGLOW * (-a / 0.8).exp());
    }
    Some(p)
}
