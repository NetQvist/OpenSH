use super::*;

/// Sidelines for the two nearest boat films, stem first. Each station holds the
/// port and starboard surface heights, half breadth and exposed share.
pub(crate) type Waterlines = [[[f32; 4]; STATIONS]; 2];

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
    /// Relative wave heights in metres, four consecutive stations per uniform vector.
    pub waves: [[f32; 4]; STATIONS / 4],
    pub cross_waves: [[f32; 4]; STATIONS / 4],
    /// Two pairs of retained depths per vector.
    pub retained: [[f32; 4]; STATIONS / 2],
}

// `hull_map.wgsl`'s `Hull`: nine vec4s, the stations, their looks and the waves.
const _: () = assert!(std::mem::size_of::<HullUniforms>() == 16 * (9 + 3 * STATIONS));

/// The GPU build's uniform block (`hull_map.wgsl`, `Params`): the hull and map counts,
/// each map's texel and half side (m), the hulls (each with its map in `extra.w`).
#[repr(C)]
#[derive(Debug, Clone, Copy, Default, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct HullMapUniforms {
    pub map: [f32; 4],
    pub layers: [[f32; 4]; MAX_MAPS],
    pub hulls: [HullUniforms; MAX_HULLS],
}

/// Where the ocean shader finds the hull maps (`ocean.wgsl`, `HullMaps`): x the maps in
/// use (0: none), then per map the corner of its texel (0, 0) relative to the camera (x,
/// z) and its texel size (m).
#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct HullMapPlacement {
    pub count: [f32; 4],
    pub layers: [[f32; 4]; MAX_MAPS],
}

// `hull_map.wgsl`'s `Params` and `ocean.wgsl`'s `HullMaps`.
const _: () = assert!(
    std::mem::size_of::<HullMapUniforms>()
        == 16 * (1 + MAX_MAPS) + MAX_HULLS * std::mem::size_of::<HullUniforms>()
);
const _: () = assert!(std::mem::size_of::<HullMapPlacement>() == 16 * (1 + MAX_MAPS));

impl HullMapPlacement {
    /// The maps of `layout` placed relative to `camera` (render frame).
    pub fn new(layout: &MapLayout, camera: Vec3) -> Self {
        let mut p = Self {
            count: [layout.layers.len() as f32, 0.0, 0.0, 0.0],
            ..Default::default()
        };
        for (g, m) in p.layers.iter_mut().zip(&layout.layers) {
            let corner = m.origin - Vec2::splat(0.5 * m.texel) - Vec2::new(camera.x, camera.z);
            *g = [corner.x, corner.y, m.texel, 0.0];
        }
        p
    }
}

/// The CPU's view of a frame's hull maps: their texels evaluated where asked (the
/// particles' sea surface near the hulls), each hull's lattice point at most once per
/// frame, so a query reads exactly what the GPU's maps hold at level 0 without building
/// them.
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
    /// Lays out this frame's maps, at most `maps` (`false`: no hulls in range, nothing to
    /// draw or query).
    pub fn update(&mut self, state: &HullWaterState, camera: Vec3, maps: usize) -> bool {
        self.set = self.layout.plan(state, camera, maps);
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

    /// Two nearby boats at most, in spare wet-box slots after any sinking
    /// ships. The layout retains its storage on clear, so check the live flag.
    pub fn paint_films(
        &self,
        camera: Vec3,
        surface: impl Fn(f32, f32) -> Option<f32>,
        rows: &mut [[f32; 4]],
        lines: &mut Waterlines,
    ) -> usize {
        if !self.set {
            return 0;
        }
        let mut count = 0;
        let boats = self.layout.hulls.iter().filter(|p| {
            p.hull.tower_height > 0.0 && p.hull.position.distance_squared(camera) < 300.0 * 300.0
        });
        for ((p, slot), line) in boats.zip(rows.chunks_exact_mut(5)).zip(lines) {
            let h = &p.hull;
            let fade = 1.0 - smoothstep(150.0, 300.0, h.position.distance(camera));
            let centre = Vec2::new(h.position.x, h.position.z);
            slot[0] = [centre.x, centre.y, p.fwd.x, p.fwd.y];
            slot[1] = [h.length, h.beam, h.deck + h.tower_height, fade];
            // The broad spray film below can follow the centre line. The narrow
            // contact band needs the displaced sea on each side, including the
            // hull's own bow wave and trough. Reuse the map's cached lattice.
            let side = Vec2::new(-p.fwd.y, p.fwd.x);
            let height =
                |q: Vec2| surface(q.x, q.y).unwrap_or(h.position.y) + self.height(q.x, q.y);
            // A generic wake has no measured sides to shade.
            if let Some(cut) = &h.cut {
                for (k, (row, station)) in line.iter_mut().zip(&cut.stations).enumerate() {
                    let t = k as f32 / (STATIONS - 1) as f32;
                    let mid = centre + p.fwd * (h.length * (0.5 - t));
                    let width = station.half_breadth;
                    let exposed = smoothstep(-0.45, 0.15, station.deck - station.wave)
                        * smoothstep(0.0, 0.35, width);
                    *row = [
                        height(mid - side * width),
                        height(mid + side * width),
                        width,
                        exposed,
                    ];
                }
            } else {
                line.fill([0.0; 4]);
            }
            // Twelve heights (render y) from stem to stern. Follow the actual
            // sea, with a damp band from spray and a slower drying film after
            // the sheet of water has drained from a newly exposed deck.
            for k in 0..12 {
                let t = k as f32 / 11.0;
                let xz = centre + p.fwd * (h.length * (0.5 - t));
                let sea = surface(xz.x, xz.y).unwrap_or(h.position.y);
                let local = h.cut.as_ref().map_or_else(
                    || Local::whole(h),
                    |cut| Local::station(&cut.stations[(k * (STATIONS - 1) + 5) / 11]),
                );
                let age = local.crossing_age.max(0.0);
                let pool = h.cut.as_ref().map_or(0.0, |cut| {
                    let [port, starboard] = cut.stations[(k * (STATIONS - 1) + 5) / 11].retained;
                    smoothstep(0.0, FILM_SHOWN, port.max(starboard))
                });
                let damp = (-age / 14.0).exp().max(pool);
                let spray = 0.55 + 0.85 * h.wash.clamp(0.0, 1.0);
                let exposed = (local.deck - local.wave).max(0.0);
                slot[2 + k / 4][k % 4] = sea + spray + damp * (exposed + 1.5);
            }
            count += 1;
        }
        count
    }

    /// Texel `(i, j)` of map `layer`'s level 0.
    fn texel(&self, memo: &mut [[f32; 4]], layer: usize, i: usize, j: usize) -> [f32; 4] {
        let layout = &self.layout;
        layout.texel_with(layer, i, j, |k, i, j| {
            let p = &layout.hulls[k];
            let ni = p.lattice_size().0;
            let slot = &mut memo[self.starts[k] + (j - p.j0) / STEP * ni + (i - p.i0) / STEP];
            if slot[0].is_nan() {
                *slot = layout.lattice(k, i, j);
            }
            *slot
        })
    }

    /// Bilinear sample of the maps' level 0 at render-frame (x, z): heights summed over the
    /// maps, foam and aerated water the most of any (as the ocean shader); zero outside the
    /// maps or without any.
    pub fn sample(&self, x: f32, z: f32) -> [f32; 3] {
        let mut out = [0.0f32; 3];
        if !self.set {
            return out;
        }
        let memo = &mut self.memo.borrow_mut();
        for (layer, l) in self.layout.layers.iter().enumerate() {
            let u = (x - l.origin.x) / l.texel;
            let v = (z - l.origin.y) / l.texel;
            let max = (MAP_SIZE - 1) as f32;
            if !(0.0..=max).contains(&u) || !(0.0..=max).contains(&v) {
                continue;
            }
            let (i, j) = (
                (u.floor() as usize).min(MAP_SIZE - 2),
                (v.floor() as usize).min(MAP_SIZE - 2),
            );
            let (fu, fv) = (u - i as f32, v - j as f32);
            let a = self.texel(memo, layer, i, j);
            let b = self.texel(memo, layer, i + 1, j);
            let c = self.texel(memo, layer, i, j + 1);
            let d = self.texel(memo, layer, i + 1, j + 1);
            let s: [f32; 3] = std::array::from_fn(|k| {
                let top = a[k] + (b[k] - a[k]) * fu;
                let bottom = c[k] + (d[k] - c[k]) * fu;
                top + (bottom - top) * fv
            });
            out = [out[0] + s[0], out[1].max(s[1]), out[2].max(s[2])];
        }
        out
    }

    /// Height (m) at render-frame (x, z).
    pub fn height(&self, x: f32, z: f32) -> f32 {
        self.sample(x, z)[0]
    }
}

/// The whole map on the CPU, round the hull nearest the camera with every hull in range
/// drawn into it (one map), or `None` without hulls in range: the reference of the GPU's
/// build and of [`HullField`] (tests).
#[cfg(test)]
pub(crate) fn build_map(state: &HullWaterState, camera: Vec3) -> Option<HullMap> {
    build_maps(state, camera, 1).into_iter().next()
}

/// Every map of a frame on the CPU, at most `maps` ([`MapLayout::plan`]; empty without
/// hulls in range).
#[cfg(test)]
pub(crate) fn build_maps(state: &HullWaterState, camera: Vec3, maps: usize) -> Vec<HullMap> {
    let mut field = HullField::default();
    if !field.update(state, camera, maps) {
        return Vec::new();
    }
    let memo = &mut field.memo.borrow_mut().clone();
    (0..field.layout.layers.len())
        .map(|layer| {
            let mut data = vec![[0.0f32; 4]; MAP_SIZE * MAP_SIZE];
            for j in 0..MAP_SIZE {
                for i in 0..MAP_SIZE {
                    data[j * MAP_SIZE + i] = field.texel(memo, layer, i, j);
                }
            }
            let mips = mip_chain(&data);
            let m = &field.layout.layers[layer];
            HullMap {
                origin: m.origin,
                texel: m.texel,
                data,
                mips,
            }
        })
        .collect()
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

/// Flow off an exposed rail for boats without data-defined outlets.
fn rail_pour(s: &HullStation, sign: f32) -> f32 {
    let free = s.deck - s.wave - sign * s.cross_wave;
    let depth = s.retained[usize::from(sign > 0.0)];
    smoothstep(0.0, 0.4, free) * (depth / RETAINED_MAX).sqrt()
}

/// Water pouring off the deck edges of hulls that have just surfaced (particle groups added
/// to `out`, one per hull; with `particles` on): streams falling from both sides of the
/// casing for the first seconds, as strong as the water each station carried out
/// ([`looks`]), thinning as the deck drains; under way they fall behind the hull.
pub(crate) fn drain(
    state: &HullWaterState,
    clock: f64,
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
                .map(|s| {
                    pour(h, Local::station(s))
                        .max(rail_pour(s, -1.0))
                        .max(rail_pour(s, 1.0))
                })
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
        // A passing crest has no calm-water crossing age.
        let time = if t.is_finite() { f64::from(t) } else { clock };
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
                    let crossing = pour(h, Local::station(&s));
                    let runoff = rail_pour(&s, sign);
                    if runoff > crossing {
                        // Drop from the posed side as the wave falls away.
                        let at = bow - fwd * x + side * sign * edge;
                        let free = s.deck - s.wave - sign * s.cross_wave;
                        (runoff, surface(at.x, at.y) - h.position.y + free)
                    } else {
                        (crossing, s.deck)
                    }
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
