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
        let t = self.since_loss.max(0.0) / time_scale(self.hull.length);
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

    /// Debris: one piece of one of `kinds` models for each of the setup's releases, up to
    /// `count`. A release is a point of the deck line where the waterline crossed it, while
    /// the ship went down by the bow or stern or heavily trimmed (none for a ship that sank
    /// level): the piece starts there at a random spot across the beam at the hull box's mid-height and falls to the sea. Afloat, every piece
    /// spreads out (0.03–0.15 m/s, decaying over 60 s), drifts downwind at 3 % of the wind,
    /// bobs and turns slowly, and after 10–20 minutes becomes waterlogged and sinks out of
    /// sight (*guesses*: the data's debris controller has no properties).
    ///
    /// Pieces leave the ship where it was when they were released ([`DebrisRelease::pose`]).
    pub fn debris(&self, setup: &DebrisSetup) -> Vec<DebrisPiece> {
        let DebrisSetup {
            kinds,
            count,
            wind,
            time,
            sea_level,
            releases,
        } = *setup;
        if kinds == 0 || !sea_level.is_finite() {
            return Vec::new();
        }
        let mut out = Vec::new();
        let wind = Vec3::new(wind.x, 0.0, wind.z);
        for release in releases.iter().take(count) {
            let i = release.slot;
            let r = |k| rand3(self.seed ^ 0x6465_6272, i, k);
            let age = release.age;
            if age <= 0.0 {
                continue;
            }
            // twoteam/behaviour_spec_two_team.md 7.1 (A): at the crossing point, a random spot
            // across the beam, at the hull box's mid-height.
            let x = self.hull.centre.x + (r(3) - 0.5) * self.hull.beam;
            let mid = 0.5 * (self.hull.freeboard - self.hull.draught);
            // Where it left the ship (the ship's pose then); the ship has moved on since.
            let start = release.pose.transform_point3(Vec3::new(x, mid, release.z));
            let dir = Vec2::from_angle(TAU * r(4));
            let dir3 = Vec3::new(dir.x, 0.0, dir.y);
            let afloat = age;
            let spread = (DEBRIS_SPREAD.0 + (DEBRIS_SPREAD.1 - DEBRIS_SPREAD.0) * r(5))
                * 60.0
                * (1.0 - (-afloat / 60.0).exp());
            // Waterlogged: it settles and sinks out of sight.
            let life = DEBRIS_LIFE.0 + (DEBRIS_LIFE.1 - DEBRIS_LIFE.0) * r(12);
            let sink = DEBRIS_SINK_SPEED * (afloat - life).max(0.0);
            if sink > DEBRIS_SINK_DEPTH {
                continue;
            }
            let horizontal =
                Vec3::new(start.x, 0.0, start.z) + dir3 * spread + wind * 0.03 * afloat;
            // It drops from where it left the hull to the sea (never below it).
            let high = (start.y - sea_level).max(0.0);
            let fall = (high - 0.5 * 9.81 * afloat * afloat).max(0.0);
            let pos = horizontal + Vec3::Y * (sea_level - sink + fall);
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
                    Quat::from_rotation_y(yaw) * tilt,
                    pos,
                ),
                afloat,
            });
        }
        out
    }
}
