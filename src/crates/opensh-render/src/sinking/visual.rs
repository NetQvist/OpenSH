use super::*;

/// Section motion of one half at `t` seconds after the loss (model space).
#[derive(Debug, Clone, Copy, PartialEq)]
struct HalfMotion {
    /// Trim (radians, positive raises the half's bow end, −Z).
    pitch: f32,
    /// Roll about the half's long axis (radians).
    roll: f32,
    /// Offset of the half's centre (model axes, metres).
    offset: Vec3,
}

impl ShipVisual<'_> {
    /// True if the hull is in two halves: draw the halves (the model's hidden fore/aft
    /// hull meshes) instead of the whole hull.
    pub fn is_broken(&self) -> bool {
        self.loss == Some(ShipLoss::BreakInTwo)
    }

    /// The half a model-space point (a part's origin or centre) belongs to.
    pub fn half_of(&self, model_z: f32) -> HullHalf {
        if model_z < self.break_z {
            HullHalf::Fore
        } else {
            HullHalf::Aft
        }
    }

    /// The half that capsizes (the other stands up steep and goes first); seeded.
    pub fn capsizing_half(&self) -> HullHalf {
        if rand3(self.seed, 0x6272_6b00, 0) < 0.5 {
            HullHalf::Fore
        } else {
            HullHalf::Aft
        }
    }

    /// The motion of `half` (see [`breakup`]).
    fn half_motion(&self, half: HullHalf) -> HalfMotion {
        use breakup::*;
        let t = self.since_loss.max(0.0);
        let h = &self.hull;
        let (bow, stern) = h.ends();
        let (len, end) = match half {
            HullHalf::Fore => (self.break_z - bow, -1.0),
            HullHalf::Aft => (stern - self.break_z, 1.0),
        };
        let len = len.max(1.0);
        // Rolling away from each other: the fore half one way, the aft half the other.
        let side = if rand3(self.seed, 0x6272_6b00, 1) < 0.5 {
            1.0
        } else {
            -1.0
        } * -end;
        // Positive pitch raises the −Z end: the broken end goes down.
        let down = -end;
        let part = smoothstep(0.0, PART_TIME, t);
        let mut pitch = down * HINGE.to_radians() * part;
        let mut roll = side * LIE_OVER.to_radians() * smoothstep(1.0, LIE_OVER_TIME, t);
        let mut y = -0.3 * h.draught * part;
        if half == self.capsizing_half() {
            roll += side
                * (CAPSIZED_ROLL - LIE_OVER).to_radians()
                * smoothstep(CAPSIZE.0, CAPSIZE.1, t);
            pitch += down
                * (CAPSIZED_TRIM - HINGE).max(0.0).to_radians()
                * smoothstep(CAPSIZED_TRIM_TIME.0, CAPSIZED_TRIM_TIME.1, t);
            let depth = 0.5 * len * CAPSIZED_TRIM.to_radians().sin()
                + 2.0 * (h.draught + h.freeboard)
                + h.beam
                + 10.0;
            y -= depth * smoothstep(CAPSIZED_SINKS.0, CAPSIZED_SINKS.1, t);
        } else {
            pitch += down * (STEEP_TRIM - HINGE).to_radians() * smoothstep(STEEP.0, STEEP.1, t);
            let depth = 0.5 * len * STEEP_TRIM.to_radians().sin() + h.draught + h.freeboard + 8.0;
            y -= depth * smoothstep(PLUNGE.0, PLUNGE.1, t);
        }
        // Parting along the hull and drifting apart sideways (the roll's side).
        let along = end * 0.5 * APART * h.length * part;
        let drift = -side * DRIFT * h.length * smoothstep(5.0, GONE_TIME, t);
        HalfMotion {
            pitch,
            roll,
            offset: Vec3::new(drift, y, along),
        }
    }

    /// The pose of each half (see [`breakup`]): each half pitches and rolls about its own
    /// centre and sinks on its own path, on top of the ship's pose (the simulation keeps a
    /// ship broken in sections level at its place until they are gone).
    pub fn half_poses(&self) -> HalfPoses {
        if !self.is_broken() {
            return HalfPoses {
                fore: self.pose,
                aft: self.pose,
            };
        }
        let (bow, stern) = self.hull.ends();
        let mid_y = 0.5 * (self.hull.freeboard - self.hull.draught);
        let pose_of = |half: HullHalf| {
            let z = match half {
                HullHalf::Fore => 0.5 * (bow + self.break_z),
                HullHalf::Aft => 0.5 * (self.break_z + stern),
            };
            let pivot = Vec3::new(self.hull.centre.x, mid_y, z);
            let m = self.half_motion(half);
            self.pose
                * Mat4::from_translation(pivot + m.offset)
                * Mat4::from_quat(Quat::from_rotation_x(m.pitch) * Quat::from_rotation_z(m.roll))
                * Mat4::from_translation(-pivot)
        };
        HalfPoses {
            fore: pose_of(HullHalf::Fore),
            aft: pose_of(HullHalf::Aft),
        }
    }

    /// Model → render transform for a part whose origin (or centre) is at model-space
    /// `model_z`: the ship's pose, or its half's when broken.
    pub fn part_pose(&self, model_z: f32) -> Mat4 {
        if self.is_broken() {
            self.half_poses().of(self.half_of(model_z))
        } else {
            self.pose
        }
    }

    /// Hull boxes with their poses: one, or one per half.
    pub(super) fn boxes(&self) -> Vec<(Mat4, [Vec3; 8], f32)> {
        let (bow, stern) = self.hull.ends();
        if self.is_broken() {
            let b = self.break_z.clamp(bow + 1.0, stern - 1.0);
            let h = self.half_poses();
            vec![
                (h.fore, self.hull.corners(bow, b), b - bow),
                (h.aft, self.hull.corners(b, stern), stern - b),
            ]
        } else {
            vec![(self.pose, self.hull.corners(bow, stern), self.hull.length)]
        }
    }

    /// Debris: `count` pieces of `kinds` models. A quarter are thrown up by the first
    /// damage (from the middle third of the hull) and, for a ship breaking in two, another
    /// quarter by the break; they fly on ballistic arcs (launched at 50–80° and 9–21 m/s
    /// from the deck), tumbling, and land on the sea. The rest come to the surface beside
    /// the hull over the first two minutes of the loss. Afloat, every piece spreads out
    /// (0.2–0.6 m/s, decaying over 60 s), drifts downwind at 3 % of the wind, bobs and
    /// turns slowly, and after 10–20 minutes becomes waterlogged and sinks out of sight
    /// (*guesses*: the data's debris controller has no properties).
    ///
    /// Pieces leave the ship where it was when they were released: [`DebrisSetup`]'s
    /// anchors, else the pose now less the ship's velocity times their age.
    pub fn debris(&self, setup: &DebrisSetup) -> Vec<DebrisPiece> {
        let DebrisSetup {
            kinds,
            count,
            wind,
            time,
            sea_level,
            hit_pose,
            loss_pose,
        } = *setup;
        if kinds == 0 || !sea_level.is_finite() {
            return Vec::new();
        }
        let mut out = Vec::new();
        let since_hit = self.damaged_for.max(0.0);
        let since_loss = self.loss.map(|_| self.since_loss.max(0.0));
        let broken = self.is_broken();
        let wind = Vec3::new(wind.x, 0.0, wind.z);
        let ship_velocity = Vec3::new(self.velocity.x, 0.0, self.velocity.z);
        for i in 0..count as u32 {
            let r = |k| rand3(self.seed ^ 0x6465_6272, i, k);
            let class = r(0);
            // (age, model z, thrown, the ship's pose at the release)
            let (age, along, thrown, anchor) = if class < 0.25 {
                let z = self.hull.centre.z + (r(2) - 0.5) * self.hull.length / 3.0;
                (since_hit - 0.5 * r(1), z, true, hit_pose)
            } else if broken && class < 0.5 {
                let Some(t) = since_loss else { continue };
                let z = self.break_z + 4.0 * (r(2) - 0.5);
                (t - 0.5 * r(1), z, true, loss_pose)
            } else if since_loss.is_none() && class < 0.6 {
                // Afloat and damaged: pieces wash out of the holed hull along the waterline
                // over the first minutes, each left where the ship was then (she steams on
                // and leaves a line of them behind; observed, GWX).
                let z = self.hull.centre.z + (r(2) - 0.5) * 0.6 * self.hull.length;
                (since_hit - DEBRIS_WASH_OUT * r(1), z, false, None)
            } else {
                let Some(t) = since_loss else { continue };
                let z = self.hull.centre.z + (r(2) - 0.5) * 0.9 * self.hull.length;
                (t - 120.0 * r(1), z, false, loss_pose)
            };
            if age <= 0.0 {
                continue;
            }
            let side = if r(3) < 0.5 { -1.0 } else { 1.0 };
            let local = if thrown {
                let deck = self.hull.centre.y + self.hull.freeboard;
                Vec3::new(self.hull.centre.x, deck, along)
            } else {
                let x = self.hull.centre.x + side * (0.5 * self.hull.beam + 1.0);
                Vec3::new(x, 0.0, along)
            };
            // Where it left the ship (the whole ship's pose: the halves' motion would drag
            // landed pieces along); the ship has moved on since.
            let start = match anchor {
                Some(pose) => pose.transform_point3(local),
                None => self.pose.transform_point3(local) - ship_velocity * age,
            };
            let start_h = if thrown {
                (start.y - sea_level).max(0.0)
            } else {
                0.0
            };
            let dir = Vec2::from_angle(TAU * r(4));
            let dir3 = Vec3::new(dir.x, 0.0, dir.y);
            let (vh, vy) = if thrown {
                let el = (50.0 + 30.0 * r(10)).to_radians();
                let v = DEBRIS_THROW.0 + (DEBRIS_THROW.1 - DEBRIS_THROW.0) * r(11);
                (v * el.cos(), v * el.sin())
            } else {
                (0.0, 0.0)
            };
            let t_land = if thrown {
                (vy + (vy * vy + 2.0 * DEBRIS_G * start_h).sqrt()) / DEBRIS_G
            } else {
                0.0
            };
            let flight = age.min(t_land);
            let afloat = (age - t_land).max(0.0);
            let height = start_h + vy * flight - 0.5 * DEBRIS_G * flight * flight;
            let spread = (DEBRIS_SPREAD.0 + (DEBRIS_SPREAD.1 - DEBRIS_SPREAD.0) * r(5))
                * 60.0
                * (1.0 - (-afloat / 60.0).exp());
            // Waterlogged: it settles and sinks out of sight.
            let life = DEBRIS_LIFE.0 + (DEBRIS_LIFE.1 - DEBRIS_LIFE.0) * r(12);
            let sink = DEBRIS_SINK_SPEED * (afloat - life).max(0.0);
            if sink > DEBRIS_SINK_DEPTH {
                continue;
            }
            let horizontal = Vec3::new(start.x, 0.0, start.z)
                + dir3 * (vh * flight + spread)
                + wind * 0.03 * afloat;
            let pos = horizontal + Vec3::Y * (sea_level + height.max(0.0) - sink);
            // Tumbling in flight, settling flat within two seconds of landing.
            let axis = Vec3::new(r(13) - 0.5, r(14) - 0.5, r(15) - 0.5).normalize_or(Vec3::X);
            let tumble = Quat::from_axis_angle(axis, (4.0 + 6.0 * r(16)) * flight)
                .slerp(Quat::IDENTITY, (afloat / 2.0).min(1.0));
            let yaw = TAU * r(6) + 0.02 * (r(7) - 0.5) * afloat;
            let phase = tone_clock(time * f64::from(0.6 + 0.4 * r(8))) + TAU * r(9);
            let bob = (afloat / 2.0).min(1.0);
            let tilt = Quat::from_rotation_x(0.08 * bob * phase.sin())
                * Quat::from_rotation_z(0.06 * bob * (1.3 * phase).cos());
            // Floating low: a waterlogged piece shows little above the sea.
            let pos = pos - Vec3::Y * (DEBRIS_FLOAT * bob);
            out.push(DebrisPiece {
                kind: (hash_kind(self.seed, i) as usize) % kinds,
                transform: Mat4::from_scale_rotation_translation(
                    Vec3::splat(DEBRIS_SCALE * (0.7 + 0.6 * r(17))),
                    Quat::from_rotation_y(yaw) * tumble * tilt,
                    pos,
                ),
                afloat,
            });
        }
        out
    }
}
