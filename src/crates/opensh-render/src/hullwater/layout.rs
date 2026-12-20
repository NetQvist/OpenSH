use super::*;

/// One hull drawn into the map ([`MapLayout`]).
#[derive(Debug, Clone, Copy)]
pub(crate) struct PlacedHull {
    pub hull: HullWater,
    /// The map it is drawn into ([`MapLayout::layers`]).
    pub layer: usize,
    /// The stem relative to the map's centre (m) and the hull's forward unit vector.
    pub bow: Vec2,
    pub fwd: Vec2,
    /// The hull's bow wave height ([`HullWater::bow_wave`]) and shed water ([`trail`]).
    pub amp: f32,
    pub trail: Trail,
    /// The texels it reaches, inclusive (`i0`, `j0` even: the lattice it is evaluated on,
    /// every `STEP`-th texel of the map, does not shift when a box edge rounds one texel
    /// either way).
    pub i0: usize,
    pub i1: usize,
    pub j0: usize,
    pub j1: usize,
}

impl PlacedHull {
    /// Lattice points along `i` and `j` (the box's even texels and one beyond).
    pub(super) fn lattice_size(&self) -> (usize, usize) {
        (
            (self.i1 - self.i0) / STEP + 2,
            (self.j1 - self.j0) / STEP + 2,
        )
    }

    fn contains(&self, i: usize, j: usize) -> bool {
        (self.i0..=self.i1).contains(&i) && (self.j0..=self.j1).contains(&j)
    }
}

/// One of a frame's hull maps ([`MapLayout::layers`]): a square round the hull it was
/// made for, its side about three lengths of that hull (160 … 420 m), its texels anchored
/// to that hull (centred on it, not snapped to the render frame), so a steady hull
/// rasterises the same way wherever the camera and the render origin are.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(crate) struct MapLayer {
    /// The map's centre (render frame x, z; its hull's centre).
    pub centre: Vec2,
    /// Texel (0, 0)'s centre (render frame x, z).
    pub origin: Vec2,
    /// Texel size and side of the map (m).
    pub texel: f32,
    pub extent: f32,
}

impl MapLayer {
    /// The map centred on hull `h`.
    fn round(h: &HullWater) -> Self {
        let extent = (3.2 * h.length).clamp(160.0, 420.0);
        let centre = Vec2::new(h.position.x, h.position.z);
        Self {
            centre,
            origin: centre - Vec2::splat(0.5 * extent),
            texel: extent / MAP_SIZE as f32,
            extent,
        }
    }

    /// Whether hull `h` lies whole inside the map's unfaded part (its centre within the
    /// inner seven eighths less half its length): it is drawn into this map rather than
    /// given its own.
    fn holds(&self, h: &HullWater) -> bool {
        let d = (Vec2::new(h.position.x, h.position.z) - self.centre).abs();
        d.max_element() + 0.5 * h.length <= 0.5 * self.extent * (1.0 - 2.0 / 8.0)
    }
}

/// Where a frame's hull maps lie and the hulls drawn into each (`documentation/rendering/
/// hulls-in-water.md`, "More than one map"): the first round the hull nearest the camera,
/// up to `maps − 1` more each round one of the next nearest hulls that moves or has just
/// crossed the sea level and lies outside the maps before it; every hull is drawn into
/// exactly one map (the first holding it whole, its own, or, with no map left, the first
/// its reach overlaps), so the maps' heights add up and nothing is drawn twice. The GPU
/// builds the maps (`shaders/hull_map.wgsl`), [`HullField`] answers the CPU's queries.
#[derive(Debug, Clone, Default)]
pub(crate) struct MapLayout {
    /// The maps, the one round the nearest hull first (at most [`MAX_MAPS`]).
    pub layers: Vec<MapLayer>,
    /// The hulls reaching the maps, nearest the camera first.
    pub hulls: Vec<PlacedHull>,
    /// Working list: hulls in range by distance.
    near: Vec<(f32, usize)>,
}

/// Whether hull `h` is worth a map of its own: under way, or its deck crossed the sea
/// level within [`SETTLE_TIME`].
fn wants_map(h: &HullWater) -> bool {
    h.speed.abs() > OWN_MAP_SPEED || transients(h).0 < SETTLE_TIME
}

impl MapLayout {
    /// Lays the maps out round the hulls nearest `camera`, at most `maps` of them (clamped
    /// to 1 ..= [`MAX_MAPS`]); `false` without hulls in range.
    pub fn plan(&mut self, state: &HullWaterState, camera: Vec3, maps: usize) -> bool {
        let maps = maps.clamp(1, MAX_MAPS);
        self.hulls.clear();
        self.layers.clear();
        let cam = Vec2::new(camera.x, camera.z);
        self.near.clear();
        self.near.extend(
            state
                .hulls
                .iter()
                .enumerate()
                .map(|(k, h)| (Vec2::new(h.position.x, h.position.z).distance(cam), k))
                .filter(|(d, _)| *d < RANGE),
        );
        // (By distance, ties in the caller's order.)
        self.near
            .sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        self.near.truncate(MAX_HULLS);
        for n in 0..self.near.len() {
            let h = state.hulls[self.near[n].1];
            let layer = match self.layers.iter().position(|m| m.holds(&h)) {
                Some(l) => l,
                None if self.layers.len() < maps && (self.layers.is_empty() || wants_map(&h)) => {
                    self.layers.push(MapLayer::round(&h));
                    self.layers.len() - 1
                }
                // No map left: the first its reach overlaps (clipped at its edge).
                None => match (0..self.layers.len()).find_map(|l| self.place(&h, l)) {
                    Some(p) => {
                        self.hulls.push(p);
                        continue;
                    }
                    None => continue,
                },
            };
            if let Some(p) = self.place(&h, layer) {
                self.hulls.push(p);
            }
        }
        !self.hulls.is_empty()
    }

    /// Hull `h` drawn into map `layer`, or `None` when its reach misses the map.
    fn place(&self, h: &HullWater, layer: usize) -> Option<PlacedHull> {
        let m = &self.layers[layer];
        let fwd = heading_forward(h.heading);
        let side = Vec2::new(-fwd.y, fwd.x);
        // (Relative to the map's centre: exact for the hull it is centred on, so its
        // texels do not depend on where it lies in the render frame.)
        let bow = (Vec2::new(h.position.x, h.position.z) - m.centre) + fwd * (0.5 * h.length);
        let (ahead, behind, beside) = reach(h);
        // Bounding box of the hull's reach in texels.
        let corners = [
            bow + fwd * ahead + side * beside,
            bow + fwd * ahead - side * beside,
            bow - fwd * behind + side * beside,
            bow - fwd * behind - side * beside,
        ];
        let lo = corners.iter().fold(Vec2::splat(f32::MAX), |a, c| a.min(*c));
        let hi = corners.iter().fold(Vec2::splat(f32::MIN), |a, c| a.max(*c));
        let to_texel = |p: Vec2| p / m.texel + Vec2::splat(0.5 * MAP_SIZE as f32);
        let (a, z) = (to_texel(lo), to_texel(hi));
        let max = (MAP_SIZE - 1) as f32;
        let (i0, i1) = (
            a.x.floor().clamp(0.0, max) as usize,
            z.x.ceil().clamp(0.0, max) as usize,
        );
        let (j0, j1) = (
            a.y.floor().clamp(0.0, max) as usize,
            z.y.ceil().clamp(0.0, max) as usize,
        );
        if i0 >= i1 || j0 >= j1 {
            return None;
        }
        Some(PlacedHull {
            hull: *h,
            layer,
            bow,
            fwd,
            amp: h.bow_wave(),
            trail: trail(h),
            i0: i0 / STEP * STEP,
            i1,
            j0: j0 / STEP * STEP,
            j1,
        })
    }

    /// Hull `k`'s value at the even texel `(i, j)` of its lattice.
    pub(super) fn lattice(&self, k: usize, i: usize, j: usize) -> [f32; 4] {
        let p = &self.hulls[k];
        let m = &self.layers[p.layer];
        let side = Vec2::new(-p.fwd.y, p.fwd.x);
        let q = Vec2::new(i as f32, j as f32) * m.texel - Vec2::splat(0.5 * m.extent) - p.bow;
        hull_sample_amp(&p.hull, p.amp, &p.trail, -q.dot(p.fwd), q.dot(side))
    }

    /// Texel `(i, j)` of map `layer`'s level 0 (height, foam, aerated water), with
    /// `lattice(k, i, j)` hull
    /// `k`'s value at an even texel: each hull's lattice interpolated (the footprint's
    /// features are wider than a few texels, and evaluating it is most of the map's cost),
    /// heights summed, foam and aerated water the most of any hull; faded to nothing over
    /// the outer eighth of the map (no step at its edge). `hull_map.wgsl` (`build`) computes
    /// the same.
    pub(super) fn texel_with(
        &self,
        layer: usize,
        i: usize,
        j: usize,
        mut lattice: impl FnMut(usize, usize, usize) -> [f32; 4],
    ) -> [f32; 4] {
        let mut cell = [0.0f32; 4];
        let (ie, je) = (i / STEP * STEP, j / STEP * STEP);
        let inv = 1.0 / STEP as f32;
        let (fi, fj) = ((i - ie) as f32 * inv, (j - je) as f32 * inv);
        for (k, p) in self.hulls.iter().enumerate() {
            if p.layer != layer || !p.contains(i, j) {
                continue;
            }
            // (A weight of zero leaves the nearer point exactly: the far one is not needed.)
            let a = lattice(k, ie, je);
            let top = if fi > 0.0 {
                lerp4(a, lattice(k, ie + STEP, je), fi)
            } else {
                a
            };
            let v = if fj > 0.0 {
                let c = lattice(k, ie, je + STEP);
                let bottom = if fi > 0.0 {
                    lerp4(c, lattice(k, ie + STEP, je + STEP), fi)
                } else {
                    c
                };
                lerp4(top, bottom, fj)
            } else {
                top
            };
            cell[0] += v[0];
            cell[1] = cell[1].max(v[1]);
            cell[2] = cell[2].max(v[2]);
            cell[3] = cell[3].max(v[3]);
        }
        let f = edge_weight(j) * edge_weight(i);
        cell.map(|c| c * f)
    }

    /// The layout as the GPU build's uniform block.
    pub fn uniforms(&self) -> HullMapUniforms {
        let mut u = HullMapUniforms {
            map: [self.hulls.len() as f32, self.layers.len() as f32, 0.0, 0.0],
            ..Default::default()
        };
        for (g, m) in u.layers.iter_mut().zip(&self.layers) {
            *g = [m.texel, 0.5 * m.extent, 0.0, 0.0];
        }
        for (g, p) in u.hulls.iter_mut().zip(&self.hulls) {
            let h = &p.hull;
            // (Long ago as a large finite age: shaders may assume finite values.)
            let finite = |age: f32| age.min(1.0e6);
            let (age, rising) = transients(h);
            let mut stations = [[0.0f32; 4]; STATIONS];
            let mut looks = [[0.0f32; 4]; STATIONS];
            let mut waves = [[0.0f32; 4]; STATIONS / 4];
            let mut cross_waves = [[0.0f32; 4]; STATIONS / 4];
            let mut retained = [[0.0f32; 4]; STATIONS / 2];
            if let Some(c) = &h.cut {
                for (i, c) in c.stations.iter().enumerate() {
                    stations[i] = [c.half_breadth, c.deck, c.rise_rate, finite(c.crossing_age)];
                    looks[i] = looks_of(h, Local::station(c)).to_array();
                    waves[i / 4][i % 4] = c.wave;
                    cross_waves[i / 4][i % 4] = c.cross_wave;
                    let offset = 2 * (i % 2);
                    retained[i / 2][offset..offset + 2].copy_from_slice(&c.retained);
                }
            }
            *g = HullUniforms {
                frame: [p.bow.x, p.bow.y, p.fwd.x, p.fwd.y],
                size: [h.length, h.beam, h.speed, h.deck],
                motion: [h.rise_rate, finite(h.crossing_age), h.tower, h.tower_height],
                extra: [
                    p.amp,
                    h.wash.clamp(0.0, 1.0),
                    if h.cut.is_some() { 1.0 } else { 0.0 },
                    p.layer as f32,
                ],
                cut: [
                    h.cut.map_or(0.0, |c| c.wet[0]),
                    h.cut.map_or(h.length, |c| c.wet[1]),
                    finite(age),
                    if rising { 1.0 } else { 0.0 },
                ],
                texels: [p.i0, p.i1, p.j0, p.j1].map(|v| v as u32),
                looks: looks_of(h, Local::whole(h)).to_array(),
                steady: {
                    let [fore, aft] = steady_weights(h);
                    [fore, aft, h.bow_churn(), 0.0]
                },
                trail: p.trail.to_array(),
                stations,
                station_looks: looks,
                waves,
                cross_waves,
                retained,
            };
        }
        u
    }
}

fn lerp4(a: [f32; 4], b: [f32; 4], t: f32) -> [f32; 4] {
    std::array::from_fn(|k| a[k] + (b[k] - a[k]) * t)
}

/// The fade at the map's edge along one axis (texel index): 0 at the edge, 1 from an eighth
/// of the map in.
fn edge_weight(i: usize) -> f32 {
    let band = MAP_SIZE / 8;
    smoothstep(0.0, band as f32, i.min(MAP_SIZE - 1 - i) as f32)
}
