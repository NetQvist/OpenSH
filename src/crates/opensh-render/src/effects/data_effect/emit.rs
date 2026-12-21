use super::*;

/// The birth times of a bitmap's particles over its generator's life (s after the
/// generator's start), at most `cap`.
fn births(life: f32, b: &DataBitmap, cap: u32, out: &mut Vec<f32>) {
    out.clear();
    let steps = 64;
    let dt = life / steps as f32;
    let mut sum = 0.0;
    let mut next = 0.5;
    for k in 0..steps {
        let t0 = k as f32 * dt;
        let r0 = b.rate * curve_at(&b.rate_curve, t0 / life).max(0.0);
        let r1 = b.rate * curve_at(&b.rate_curve, (t0 + dt) / life).max(0.0);
        let add = 0.5 * (r0 + r1) * dt;
        while sum + add >= next && (out.len() as u32) < cap {
            let f = if add > 0.0 { (next - sum) / add } else { 0.0 };
            out.push(t0 + f * dt);
            next += 1.0;
        }
        sum += add;
        if out.len() as u32 >= cap {
            break;
        }
    }
    // A rate too low to reach half a particle (the data's one-off sprites, rate 0.01 with
    // one allowed): one at the start.
    if out.is_empty() && b.max >= 1 && sum > 0.0 {
        out.push(0.0);
    }
}

/// Unit vector within `cone` radians of `dir`.
pub(super) fn in_cone(dir: Vec3, cone: f32, u: f32, v: f32) -> Vec3 {
    let dir = dir.try_normalize().unwrap_or(Vec3::Y);
    if cone <= 1e-4 {
        return dir;
    }
    let cos_t = 1.0 - u * (1.0 - cone.min(std::f32::consts::PI).cos());
    let sin_t = (1.0 - cos_t * cos_t).max(0.0).sqrt();
    let phi = std::f32::consts::TAU * v;
    let a = dir.any_orthonormal_vector();
    let b = dir.cross(a);
    (dir * cos_t + (a * phi.cos() + b * phi.sin()) * sin_t).normalize_or(dir)
}

/// What a data effect needs of its frame.
#[derive(Debug, Clone, Copy)]
pub(crate) struct DataEmit {
    /// Where the effect stands (render frame).
    pub origin: Vec3,
    /// Seconds since it started.
    pub age: f32,
    /// Size factor (1: the data's).
    pub scale: f32,
    /// Turns the effect's frame (its offsets and directions; identity: as the data has
    /// it, +Y up, −Z the forward of what carries it).
    pub rotation: Quat,
    pub seed: u32,
    /// Particle density setting.
    pub density: f32,
    /// Wind (m/s, horizontal).
    pub wind: Vec3,
    /// The sea level (render frame) an under-water effect stays below (`None`: unbounded).
    pub ceiling: Option<f32>,
    /// The sea level (render frame y) the effect's choices measure its height from: the
    /// frame's mean sea (its zero only where no sea is set).
    pub sea: f32,
    /// The root's choice was made where the effect started
    /// (`PointEffectKind::DataChosen`, [`RootChoices`]): only the nodes below it choose.
    pub root_chosen: bool,
}

/// The particles of `effect` at `e.age` into `out`. The data's choices pick what plays
/// ([`EffectChoice`]): one on the effect's root swaps the whole effect for its alternative
/// at the same point (or for nothing); one on a node below drops that node's generators and
/// plays the alternative at the node. The height is the node's above [`DataEmit::sea`] at
/// this frame: for an effect standing still (every burst, a launched effect) its height
/// where it started. An effect carried by a ship has its root chosen where it started
/// ([`DataEmit::root_chosen`]).
pub(crate) fn emit(
    effects: &DataEffects,
    effect: &DataEffect,
    e: DataEmit,
    out: &mut Vec<Particle>,
) {
    emit_chosen(effects, effect, e, out, 0);
}

/// [`emit`] after `hops` swaps (at most [`MAX_CHOICE_HOPS`]).
fn emit_chosen(
    effects: &DataEffects,
    effect: &DataEffect,
    e: DataEmit,
    out: &mut Vec<Particle>,
    hops: u8,
) {
    if !(e.age >= 0.0 && e.age.is_finite()) {
        return;
    }
    let sea = e.sea;
    let point = |offset: Vec3| e.origin + e.rotation * offset * e.scale;
    // The alternative of a swapped node, played at the node (nothing past the hops).
    let swap = |alternative: Option<DataEffectId>, at: Vec3, out: &mut Vec<Particle>| {
        if let Some(fx) = alternative.and_then(|id| effects.get(id))
            && hops < MAX_CHOICE_HOPS
        {
            let at = DataEmit {
                origin: at,
                root_chosen: false,
                ..e
            };
            emit_chosen(effects, fx, at, out, hops + 1);
        }
    };
    if !e.root_chosen
        && let Some(c) = effect.root_choice()
        && let Chosen::Replace(alternative) = c.choose(e.origin.y - sea)
    {
        swap(alternative, e.origin, out);
        return;
    }
    // The nodes below the root that are swapped, each played once.
    let mut swapped: Vec<u16> = Vec::new();
    let mut kept: Vec<u16> = Vec::new();
    for c in effect.emitters.iter().flat_map(|g| &g.choices) {
        if c.node == 0 || swapped.contains(&c.node) || kept.contains(&c.node) {
            continue;
        }
        let at = point(c.offset);
        match c.choice.choose(at.y - sea) {
            Chosen::Keep => kept.push(c.node),
            Chosen::Replace(alternative) => {
                swapped.push(c.node);
                swap(alternative, at, out);
            }
        }
    }
    let mut born = Vec::new();
    for (gi, g) in effect.emitters.iter().enumerate() {
        if g.choices.iter().any(|c| swapped.contains(&c.node)) {
            continue;
        }
        for (bi, b) in g.bitmaps.iter().enumerate() {
            // The density setting thins the particles evenly (the generators the data
            // flags for it).
            let keep = b.density(e.density).clamp(0.05, 1.0);
            let cap = ((MAX_PER_BITMAP as f32 * keep).ceil() as u32).max(1);
            births(g.life, b, cap, &mut born);
            let key = e.seed ^ ((gi as u32) << 20) ^ ((bi as u32) << 12);
            let layer = effects.layer(b);
            let mut alive = 0u32;
            for (i, &t0) in born.iter().enumerate() {
                let i = i as u32;
                let r = |k: u32| rand3(key, i, k);
                if keep < 1.0 && r(0) > keep {
                    continue;
                }
                let life = (b.life + b.life_variation * (2.0 * r(1) - 1.0)).max(0.05);
                let a = e.age - t0 - b.start;
                if !(0.0..life).contains(&a) {
                    continue;
                }
                if b.max > 0 && alive >= b.max {
                    break;
                }
                alive += 1;
                let s = a / life;
                // Start on the emission disc (across the direction), along the cone.
                let axis = e.rotation * b.direction;
                let dir = in_cone(axis, g.cone, r(2), r(3));
                let across = axis.any_orthonormal_vector();
                let around = axis.cross(across);
                let phi = std::f32::consts::TAU * r(4);
                let rho = g.radius * r(5).sqrt();
                let start = (across * phi.cos() + around * phi.sin()) * rho;
                let speed = (b.speed + b.speed_variation * (2.0 * r(6) - 1.0)).max(0.0);
                let travel = speed * a * curve_mean(&b.speed_curve, s);
                let fall = 0.5 * G * b.weight * curve_mean(&b.weight_curve, s) * a * a;
                let pos = e.origin + (e.rotation * g.offset + start + dir * travel) * e.scale
                    - Vec3::Y * (fall * e.scale)
                    + e.wind * (b.wind * a);
                if effect.under_water
                    && let Some(top) = e.ceiling
                    && pos.y > top
                {
                    continue;
                }
                let size = (b.size + b.size_variation * (2.0 * r(7) - 1.0)).max(0.0)
                    * curve_at(&b.size_curve, s).max(0.0)
                    * e.scale;
                let opacity = ((b.opacity + b.opacity_variation * (2.0 * r(8) - 1.0))
                    * curve_at(&b.opacity_curve, s))
                .clamp(0.0, 1.0);
                if size <= 0.0 || opacity <= 1e-3 {
                    continue;
                }
                let colour = b.colour_at(s);
                let mut p = Particle::new(pos, size, layer);
                p.rotation = b.spin_variation * (2.0 * r(9) - 1.0);
                if b.additive {
                    p.albedo = Vec3::ZERO;
                    p.emissive = colour * (opacity * ADDITIVE_RADIANCE);
                    p.opacity = 1.0;
                    p.occlusion = 0.0;
                } else {
                    p.albedo = colour;
                    p.opacity = opacity;
                    p.forward = 0.3;
                    p.extinction = 0.3;
                }
                if b.flat {
                    // A sheet on the sea: its extent is in the two half-vectors; the size
                    // left is the soft-depth reach, kept small (the sea is right under it),
                    // and it lies a little above the mean sea.
                    p.streak = Vec3::X * (0.5 * size);
                    p.sheet = Vec3::Z * (0.5 * size);
                    p.size = FLAT_SOFT;
                    p.pos.y += FLAT_LIFT;
                }
                out.push(p);
            }
        }
    }
}
