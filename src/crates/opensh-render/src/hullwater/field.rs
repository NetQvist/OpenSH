use super::*;

/// One hull of [`HullMapUniforms`] (`hull_map.wgsl`, `Hull`).
#[repr(C)]
#[derive(Debug, Clone, Copy, Default, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct HullUniforms {
    pub frame: [f32; 4],
    pub size: [f32; 4],
    pub motion: [f32; 4],
    pub extra: [f32; 4],
    /// The cut: the wet part's front and back (hull-frame x), the youngest crossing (s) and
    /// whether any part rises (1) ([`transients`]).
    pub cut: [f32; 4],
    pub texels: [u32; 4],
    /// The whole hull's looks ([`Looks`]: welling, film, shed, white; of [`Local::whole`])
    /// and its trail ([`Trail`]).
    pub looks: [f32; 4],
    pub trail: [f32; 4],
    /// The steady waves' weights of its bow and stern ([`steady_weights`]).
    pub steady: [f32; 4],
    /// The cut's stations ([`HullStation`]: half breadth, deck, vertical speed, crossing
    /// age) and their looks; zero without a cut.
    pub stations: [[f32; 4]; STATIONS],
    pub station_looks: [[f32; 4]; STATIONS],
}

// `hull_map.wgsl`'s `Hull`: nine vec4s, the stations and their looks.
const _: () = assert!(std::mem::size_of::<HullUniforms>() == 16 * (9 + 2 * STATIONS));

/// The GPU build's uniform block (`hull_map.wgsl`, `Params`).
#[repr(C)]
#[derive(Debug, Clone, Copy, Default, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct HullMapUniforms {
    pub map: [f32; 4],
    pub hulls: [HullUniforms; MAX_HULLS],
}

/// The CPU's view of a frame's hull map: its texels evaluated where asked (the particles'
/// sea surface near the hulls), each hull's lattice point at most once per frame, so a
/// query reads exactly what the GPU's map holds at level 0 without building all of it.
/// Kept between frames ([`Self::update`] reuses its lists).
#[derive(Debug, Default)]
pub(crate) struct HullField {
    pub layout: MapLayout,
    set: bool,
    /// Each hull's lattice from `starts[k]`, row-major (`NaN`: not evaluated yet).
    memo: std::cell::RefCell<Vec<[f32; 4]>>,
    starts: Vec<usize>,
}

impl HullField {
    /// Lays out this frame's map (`false`: no hulls in range, nothing to draw or query).
    pub fn update(&mut self, state: &HullWaterState, camera: Vec3) -> bool {
        self.set = self.layout.plan(state, camera);
        self.starts.clear();
        let memo = self.memo.get_mut();
        memo.clear();
        if self.set {
            for p in &self.layout.hulls {
                self.starts.push(memo.len());
                let (ni, nj) = p.lattice_size();
                memo.resize(memo.len() + ni * nj, [f32::NAN; 4]);
            }
        }
        self.set
    }

    /// Clears the field (no map this frame).
    pub fn clear(&mut self) {
        self.set = false;
    }

    /// Texel `(i, j)` of level 0.
    fn texel(&self, memo: &mut [[f32; 4]], i: usize, j: usize) -> [f32; 4] {
        let layout = &self.layout;
        layout.texel_with(i, j, |k, i, j| {
            let p = &layout.hulls[k];
            let ni = p.lattice_size().0;
            let slot = &mut memo[self.starts[k] + (j - p.j0) / STEP * ni + (i - p.i0) / STEP];
            if slot[0].is_nan() {
                *slot = layout.lattice(k, i, j);
            }
            *slot
        })
    }

    /// Bilinear sample of level 0 at render-frame (x, z); zero outside the map or without
    /// one.
    pub fn sample(&self, x: f32, z: f32) -> [f32; 3] {
        if !self.set {
            return [0.0; 3];
        }
        let l = &self.layout;
        let u = (x - l.origin.x) / l.texel;
        let v = (z - l.origin.y) / l.texel;
        let max = (MAP_SIZE - 1) as f32;
        if !(0.0..=max).contains(&u) || !(0.0..=max).contains(&v) {
            return [0.0; 3];
        }
        let (i, j) = (
            (u.floor() as usize).min(MAP_SIZE - 2),
            (v.floor() as usize).min(MAP_SIZE - 2),
        );
        let (fu, fv) = (u - i as f32, v - j as f32);
        let memo = &mut self.memo.borrow_mut();
        let a = self.texel(memo, i, j);
        let b = self.texel(memo, i + 1, j);
        let c = self.texel(memo, i, j + 1);
        let d = self.texel(memo, i + 1, j + 1);
        std::array::from_fn(|k| {
            let top = a[k] + (b[k] - a[k]) * fu;
            let bottom = c[k] + (d[k] - c[k]) * fu;
            top + (bottom - top) * fv
        })
    }

    /// Height (m) at render-frame (x, z).
    pub fn height(&self, x: f32, z: f32) -> f32 {
        self.sample(x, z)[0]
    }
}

/// The whole map on the CPU, round the hull nearest the camera, or `None` without hulls in
/// range: the reference of the GPU's build and of [`HullField`] (tests).
#[cfg(test)]
pub(crate) fn build_map(state: &HullWaterState, camera: Vec3) -> Option<HullMap> {
    let mut field = HullField::default();
    if !field.update(state, camera) {
        return None;
    }
    let memo = &mut field.memo.borrow_mut().clone();
    let mut data = vec![[0.0f32; 4]; MAP_SIZE * MAP_SIZE];
    for j in 0..MAP_SIZE {
        for i in 0..MAP_SIZE {
            data[j * MAP_SIZE + i] = field.texel(memo, i, j);
        }
    }
    let mips = mip_chain(&data);
    Some(HullMap {
        origin: field.layout.origin,
        texel: field.layout.texel,
        data,
        mips,
    })
}

/// Share of the hull's speed the water pouring off its deck keeps (*our choice*: dragged
/// along by the deck it ran over; the rest it falls behind).
const DRAIN_CARRY: f32 = 0.3;
/// Seconds a station pours after its deck broke the surface, and its pour's fall-off (s).
const POUR_TIME: f32 = 10.0;
const POUR_FALL: f32 = 3.0;

/// The strength of the pour off a station (or a whole hull) `l` of hull `h`: the water it
/// carried out (the shed share of [`looks`]) falling off over a few seconds after its deck
/// broke the surface.
fn pour(h: &HullWater, l: Local) -> f32 {
    let t = l.crossing_age;
    if !(0.0..POUR_TIME).contains(&t) || l.deck <= 0.0 {
        return 0.0;
    }
    looks_of(h, l).shed.min(2.0) * (-t / POUR_FALL).exp() * smoothstep(0.0, 0.3, l.deck)
}

/// Water pouring off the deck edges of hulls that have just surfaced (particle groups added
/// to `out`, one per hull; with `particles` on): streams falling from both sides of the
/// casing for the first seconds, as strong as the water each station carried out
/// ([`looks`]), thinning as the deck drains; under way they fall behind the hull.
pub(crate) fn drain(
    state: &HullWaterState,
    density: f32,
    camera: Vec3,
    surface: &dyn Fn(f32, f32) -> f32,
    out: &mut ParticleGroups,
) {
    for (index, h) in state.hulls.iter().enumerate() {
        if state.streamed.contains(&h.position) {
            continue;
        }
        if Vec2::new(h.position.x - camera.x, h.position.z - camera.z).length() > 1200.0 {
            continue;
        }
        // With a cut each station pours as its own deck crossed; the strongest bounds the
        // hull's.
        let strength = match &h.cut {
            Some(c) => c
                .stations
                .iter()
                .map(|s| pour(h, Local::station(s)))
                .fold(0.0, f32::max),
            None => pour(h, Local::whole(h)),
        };
        if strength < 0.02 {
            continue;
        }
        let fwd = heading_forward(h.heading);
        let side = Vec2::new(-fwd.y, fwd.x);
        let bow = Vec2::new(h.position.x, h.position.z) + fwd * (0.5 * h.length);
        let behind = (1.0 - DRAIN_CARRY) * h.speed.max(0.0);
        let group = out.start();
        let life = 1.2;
        let interval = 0.025 / density.max(0.1);
        let count = (life / interval).ceil() as u32 + 1;
        // (A hull with a cut: emitted on the clock of its youngest pouring station.)
        let t = match &h.cut {
            Some(c) => c
                .stations
                .iter()
                .filter(|s| pour(h, Local::station(s)) > 0.0)
                .map(|s| s.crossing_age)
                .fold(f32::INFINITY, f32::min),
            None => h.crossing_age,
        };
        let time = f64::from(t);
        for (k, a) in emitted(time, interval, life, count) {
            let r = |j| rand3(h.seed ^ 0x6472_6e21 ^ index as u32, k, j);
            // Where along the casing this stream leaves the deck (most from the middle).
            let x = h.length * (0.1 + 0.8 * r(0));
            let sign = if r(1) < 0.5 { 1.0 } else { -1.0 };
            let edge = plan_half_breadth(h, x) * 0.85;
            // Its own station's pour and deck (the hull's without a cut).
            let (strength, deck) = match &h.cut {
                Some(c) => {
                    let (i, f) = station_at(h.length, x);
                    let s = c.stations[if f < 0.5 { i } else { i + 1 }];
                    (pour(h, Local::station(&s)), s.deck)
                }
                None => (strength, h.deck),
            };
            if strength < 0.02 || r(5) >= strength.min(1.0) {
                continue;
            }
            // Thrown off the edge at about the speed of the water running off: faster from
            // a deeper sheet (`√(g h)`, the observed surfacing's about 2 m/s).
            let out_v = (0.5 + 0.8 * r(2)) * strength.sqrt().clamp(0.5, 1.3);
            let fall = 0.5 * G * a * a;
            let xz = bow - fwd * (x + behind * a) + side * sign * (edge + out_v * a);
            let sea = surface(xz.x, xz.y);
            let y = h.position.y + deck - fall;
            if y < sea - 0.3 {
                continue;
            }
            let mut p = Particle::new(
                Vec3::new(xz.x, y.max(sea), xz.y),
                0.5 + 0.4 * r(3),
                SpriteLayer::Spray,
            );
            // A falling sheet: streaked downwards.
            p.streak = Vec3::new(0.0, -0.4 - G * a * 0.15, 0.0);
            p.albedo = Vec3::splat(0.85);
            p.opacity = 0.55 * smoothstep(0.0, 0.1, a);
            p.forward = 0.5;
            p.extinction = 0.1;
            p.rotation = TAU * r(4);
            group.push(p);
        }
        out.finish();
    }
}
