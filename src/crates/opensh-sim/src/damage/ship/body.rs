//! What a ship's flooding shares with her buoyant body (part of [`super`]): her pose read
//! from the body, her water as weights at their places, and the opening of a lost hull.

use super::{BROKEN_BULKHEAD, Flood, Hole, SEA_WATER, ShipModel};

impl Flood {
    /// The lost hull opens to the sea: every bulkhead to [`BROKEN_BULKHEAD`] of its area and
    /// a hole of `share` × the compartment's length × the beam in each compartment at the
    /// keel, half to each side (so it lists her no more than her water does); the pumps
    /// stop. Once only.
    pub fn open_lost(&mut self, m: &ShipModel, share: f64) {
        if self.lost {
            return;
        }
        self.lost = true;
        let open = BROKEN_BULKHEAD * m.bulkhead_area();
        for leak in &mut self.bulkheads {
            *leak = leak.max(open);
        }
        let area = share.max(0.0) * m.compartment_length() * m.beam;
        if area <= 0.0 {
            return;
        }
        for c in 0..m.compartments {
            for side in [1.0, -1.0] {
                self.holes.push(Hole {
                    compartment: c,
                    area: 0.5 * area,
                    height: 0.1,
                    side,
                });
            }
        }
    }

    /// Takes the hull's pose from her buoyant body (`physics::ship_body`): sinkage −y, trim
    /// the pitch, list the roll. The flows (the outside head at each hole and deck), the
    /// loss and the posture query read it.
    pub fn pose_from(&mut self, body: &crate::state::Body) {
        self.sinkage = -body.position.y;
        self.trim = body.pitch;
        self.list = body.roll;
    }

    /// Each compartment's water as a weight: `(compartment, tonnes, metres forward of
    /// midships, metres to starboard)`: the water × sea water × the space's water weight
    /// (zone water as sea water: the zones' shares already tell how much of her buoyancy
    /// each holds; and all water once the hull is lost and open to the sea, her tanks' oil
    /// run out, *ours*: else an oil tanker's light tank water floats her for ever), at the
    /// compartment's middle along the hull, off the centre line by the
    /// kind's off-centre lever × B/4 to the side of its holes (by area), else of its water
    /// ([`Flood::lean`]). Water in a compartment the zones `skip` (m³ each, their own
    /// weights standing at their boxes) is left out. The static balance and the body's load
    /// points both read it.
    pub fn compartment_weights<'a>(
        &'a self,
        m: &'a ShipModel,
        water: &'a [f64],
        skip: &'a [f64],
    ) -> impl Iterator<Item = (usize, f64, f64, f64)> + 'a {
        let r = m.kind.row();
        water.iter().enumerate().filter_map(move |(i, &w)| {
            let w = (w - skip.get(i).copied().unwrap_or(0.0)).max(0.0);
            if w <= 0.0 {
                return None;
            }
            let density = if self.zoned() || self.lost {
                1.0
            } else {
                m.compartment(i).1
            };
            let t = w * SEA_WATER * density;
            let (area, side) = self
                .holes
                .iter()
                .filter(|h| h.compartment == i)
                .fold((0.0, 0.0), |(a, s), h| (a + h.area, s + h.area * h.side));
            let lean = if area > 0.0 {
                side / area
            } else {
                self.lean.get(i).copied().unwrap_or(0.0)
            };
            Some((i, t, m.centre(i), r.asymmetry * lean * m.beam / 4.0))
        })
    }
}
