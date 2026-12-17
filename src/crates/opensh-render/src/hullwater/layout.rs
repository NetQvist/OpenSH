use super::*;

/// One hull drawn into the map ([`MapLayout`]).
#[derive(Debug, Clone, Copy)]
pub(crate) struct PlacedHull {
    pub hull: HullWater,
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

/// Where a frame's map lies and the hulls drawn into it: round the hull nearest the camera,
/// its side about three lengths of that hull (160 … 420 m), its texels anchored to that hull
/// (centred on it, not snapped to the render frame), so a steady hull rasterises the same
/// way wherever the camera and the render origin are. The GPU builds the map from it
/// (`shaders/hull_map.wgsl`), [`HullField`] answers the CPU's queries.
#[derive(Debug, Clone, Default)]
pub(crate) struct MapLayout {
    /// The map's centre (render frame x, z; the nearest hull's centre).
    pub centre: Vec2,
    /// Texel (0, 0)'s centre (render frame x, z).
    pub origin: Vec2,
    /// Texel size and side of the map (m).
    pub texel: f32,
    pub extent: f32,
    /// The hulls reaching the map, nearest the camera first.
    pub hulls: Vec<PlacedHull>,
    /// Working list: hulls in range by distance.
    near: Vec<(f32, usize)>,
}

impl MapLayout {
    /// Lays the map out round the hull nearest `camera`; `false` without hulls in range.
    pub fn plan(&mut self, state: &HullWaterState, camera: Vec3) -> bool {
        self.hulls.clear();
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
        let Some(&(_, first)) = self.near.first() else {
            return false;
        };
        let first = &state.hulls[first];
        let extent = (3.2 * first.length).clamp(160.0, 420.0);
        let texel = extent / MAP_SIZE as f32;
        let centre = Vec2::new(first.position.x, first.position.z);
        self.centre = centre;
        self.origin = centre - Vec2::splat(0.5 * extent);
        self.texel = texel;
        self.extent = extent;
        for &(_, k) in &self.near {
            let h = state.hulls[k];
            let fwd = heading_forward(h.heading);
            let side = Vec2::new(-fwd.y, fwd.x);
            // (Relative to the map's centre: exact for the hull it is centred on, so its
            // texels do not depend on where it lies in the render frame.)
            let bow = (Vec2::new(h.position.x, h.position.z) - centre) + fwd * (0.5 * h.length);
            let (ahead, behind, beside) = reach(&h);
            // Bounding box of the hull's reach in texels.
            let corners = [
                bow + fwd * ahead + side * beside,
                bow + fwd * ahead - side * beside,
                bow - fwd * behind + side * beside,
                bow - fwd * behind - side * beside,
            ];
            let lo = corners.iter().fold(Vec2::splat(f32::MAX), |a, c| a.min(*c));
            let hi = corners.iter().fold(Vec2::splat(f32::MIN), |a, c| a.max(*c));
            let to_texel = |p: Vec2| p / texel + Vec2::splat(0.5 * MAP_SIZE as f32);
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
                continue;
            }
            self.hulls.push(PlacedHull {
                hull: h,
                bow,
                fwd,
                amp: h.bow_wave(),
                trail: trail(&h),
                i0: i0 / STEP * STEP,
                i1,
                j0: j0 / STEP * STEP,
                j1,
            });
        }
        !self.hulls.is_empty()
    }

    /// Hull `k`'s value at the even texel `(i, j)` of its lattice.
    pub(super) fn lattice(&self, k: usize, i: usize, j: usize) -> [f32; 4] {
        let p = &self.hulls[k];
        let side = Vec2::new(-p.fwd.y, p.fwd.x);
        let q = Vec2::new(i as f32, j as f32) * self.texel - Vec2::splat(0.5 * self.extent) - p.bow;
        hull_sample_amp(&p.hull, p.amp, &p.trail, -q.dot(p.fwd), q.dot(side))
    }

    /// Texel `(i, j)` of level 0 (height, foam, aerated water), with `lattice(k, i, j)` hull
    /// `k`'s value at an even texel: each hull's lattice interpolated (the footprint's
    /// features are wider than a few texels, and evaluating it is most of the map's cost),
    /// heights summed, foam and aerated water the most of any hull; faded to nothing over
    /// the outer eighth of the map (no step at its edge). `hull_map.wgsl` (`build`) computes
    /// the same.
    pub(super) fn texel_with(
        &self,
        i: usize,
        j: usize,
        mut lattice: impl FnMut(usize, usize, usize) -> [f32; 4],
    ) -> [f32; 4] {
        let mut cell = [0.0f32; 4];
        let (ie, je) = (i / STEP * STEP, j / STEP * STEP);
        let inv = 1.0 / STEP as f32;
        let (fi, fj) = ((i - ie) as f32 * inv, (j - je) as f32 * inv);
        for (k, p) in self.hulls.iter().enumerate() {
            if !p.contains(i, j) {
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
            map: [self.texel, 0.5 * self.extent, self.hulls.len() as f32, 0.0],
            ..Default::default()
        };
        for (g, p) in u.hulls.iter_mut().zip(&self.hulls) {
            let h = &p.hull;
            // (Long ago as a large finite age: shaders may assume finite values.)
            let finite = |age: f32| age.min(1.0e6);
            let (age, rising) = transients(h);
            let mut stations = [[0.0f32; 4]; STATIONS];
            let mut looks = [[0.0f32; 4]; STATIONS];
            if let Some(c) = &h.cut {
                for ((s, k), c) in stations.iter_mut().zip(&mut looks).zip(&c.stations) {
                    *s = [c.half_breadth, c.deck, c.rise_rate, finite(c.crossing_age)];
                    *k = looks_of(h, Local::station(c)).to_array();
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
                    0.0,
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
                    [fore, aft, 0.0, 0.0]
                },
                trail: p.trail.to_array(),
                stations,
                station_looks: looks,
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
