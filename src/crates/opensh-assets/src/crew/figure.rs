//! A figure placed on a socket with its animation state, and sets of figures.

use super::*;

/// A cross-fade from the pose a figure had when its clip changed.
#[derive(Debug, Clone)]
pub(super) struct Fade {
    /// Node locals at the change.
    from: Vec<Mat4>,
    /// The body pose at the change: (clip, baked frame).
    body: Option<(usize, usize)>,
    /// Seconds since the change.
    elapsed: f64,
}

/// One figure placed on a socket, with its animation state.
#[derive(Debug, Clone)]
pub struct CrewFigure {
    /// Index into the host model's [`Model::crew_sockets`].
    pub socket: usize,
    /// The socket node of the host model.
    pub node: usize,
    /// The station.
    pub station: Station,
    /// The look.
    pub look: CrewLook,
    /// The assembled figure.
    pub figure: Arc<FigureModel>,
    /// The clips the figure can play (the ones its graph can reach; a gun crew's one
    /// driven clip).
    pub clips: Vec<(Arc<BakedClip>, ClipBinding)>,
    /// The socket's driver (gun crews: the clip follows the gun's elevation or bearing).
    pub driver: Option<Driver>,
    /// The driven clip is the loader's firing cycle (`…_fire`): its value is the seconds
    /// since the gun's last shot.
    pub fire: bool,
    /// Start offset into the first clip (seconds; *our choice*, from the socket index, so
    /// figures with the same loop are not in step).
    pub phase: f64,
    /// The station's state graph.
    pub graph: Option<Arc<StateGraph>>,
    /// The graph's state.
    pub runner: GraphRunner,
    /// Without a graph: the idle loop (indices into `clips`).
    pub(super) idle: Vec<usize>,
    /// The clip playing (index into `clips`) and the time into it.
    pub(super) playing: Option<usize>,
    pub(super) clip_time: f64,
    /// Clips queued after the current one.
    pub(super) queue: VecDeque<usize>,
    /// Time of the last update (`None` before the first).
    pub(super) clock: Option<f64>,
    pub(super) fade: Option<Fade>,
    /// Turn about the socket's vertical (radians; the bridge sweep, `StartRotate`).
    pub yaw: f32,
    pub(super) sweep_dir: f32,
    /// The face now (figures with a face rig).
    pub(super) face_state: Option<FaceState>,
    pub(super) pose: Pose,
    /// (clip, baked frame) of the current pose.
    pub(super) current: Option<(usize, usize)>,
    /// Between baked frames: the next frame of the clip and its weight.
    pub(super) between: Option<(usize, f32)>,
    /// The player's eye in socket space, set by the host before each update (the eyes
    /// follow it when the graph says `EyeballSetTarget CrtCamera`).
    pub eye_target: Option<Vec3>,
    /// The eyes' turn now (x: left, y: up; radians).
    pub(super) gaze: Vec2,
    /// Voice lines the graph said since they were last taken (`PlayPhrase`).
    pub(super) said: Vec<String>,
    /// Coming to or leaving the seat ([`walk`]).
    pub walk: Walk,
    /// The walking clip and the turn to the way he walks ([`walk::Stride`]).
    pub stride: Stride,
}

impl CrewFigure {
    /// Length of the idle loop of a figure without a graph (seconds).
    pub fn cycle(&self) -> f64 {
        self.idle.iter().map(|&i| self.clips[i].0.duration()).sum()
    }

    /// Index of the clip called `name` (case-insensitive).
    pub fn clip_index(&self, name: &str) -> Option<usize> {
        self.clips
            .iter()
            .position(|(c, _)| c.clip.name.eq_ignore_ascii_case(name))
    }

    /// The name of the clip playing.
    pub fn playing(&self) -> Option<&str> {
        self.playing.map(|i| self.clips[i].0.clip.name.as_str())
    }

    /// Whether a cross-fade runs, and its weight of the new pose (0..1).
    pub fn fading(&self) -> Option<f32> {
        self.fade.as_ref().map(|f| fade_weight(f.elapsed))
    }

    /// Poses the figure at `time` seconds of the running clock: runs its graph on `cues`
    /// (or loops its idle clips), or follows the controlling `value` of its driver (gun
    /// crews: elevation or bearing in degrees; the loader: seconds since the shot).
    pub fn update(&mut self, time: f64, cues: &CrewCues, value: Option<f32>) {
        let dt = match self.clock {
            Some(c) if time.is_finite() => (time - c).clamp(0.0, 0.5),
            _ => 0.0,
        };
        let first = self.clock.is_none();
        if time.is_finite() {
            self.clock = Some(time);
        }
        if let Some(f) = self.fade.as_mut() {
            f.elapsed += dt;
            if f.elapsed >= FADE_SECONDS {
                self.fade = None;
            }
        }
        let walking = self.driver.is_none()
            && self.stride.clip.is_some()
            && matches!(self.walk, Walk::Moving { .. });
        if !walking && self.stride.walking {
            // Arrived or gone: back into the station's clips from the walking pose.
            self.stride.walking = false;
            self.fade_from_here();
            self.playing = None;
            self.queue.clear();
            self.clip_time = 0.0;
        }
        let at = if let (true, Some(w)) = (walking, self.stride.clip) {
            // Walking: the walking clip loops (cross-faded in from the station pose).
            if !self.stride.walking {
                self.stride.walking = true;
                self.queue.clear();
                self.start(w);
            } else {
                self.clip_time = Wrap::Loop.apply(self.clip_time + dt, self.clips[w].0.duration());
            }
            self.clip_time
        } else if let Some(d) = self.driver {
            // A gun crew follows its gun; at rest without a value.
            self.playing = (!self.clips.is_empty()).then_some(0);
            let clip = self.clips.first().map(|c| c.0.clone());
            let t = match clip {
                Some(c) if self.fire => {
                    let d = c.duration();
                    value.map_or(d, |s| f64::from(s).clamp(0.0, d))
                }
                Some(c) => d.time_for(value.unwrap_or(d.min), &c.clip),
                None => 0.0,
            };
            self.clip_time = t;
            t
        } else if let Some(graph) = self.graph.clone() {
            if first {
                self.react(&graph, cues, true);
                // Figures with the same loop are not in step.
                if let Some(p) = self.playing {
                    self.clip_time = Wrap::Loop.apply(self.phase, self.clips[p].0.duration());
                }
            } else {
                let fatigue = cues
                    .mood(self.station.compartment())
                    .map_or(0.0, |m| f64::from(m.fatigue).clamp(0.0, 1.0));
                self.advance(&graph, cues, dt * (1.0 - TIRED_PACE * fatigue));
            }
            self.clip_time
        } else {
            let cycle = self.cycle();
            let mut t = Wrap::Loop.apply(time + self.phase, cycle);
            let mut k = 0;
            while k + 1 < self.idle.len() && t > self.clips[self.idle[k]].0.duration() {
                t -= self.clips[self.idle[k]].0.duration();
                k += 1;
            }
            self.playing = self.idle.get(k).copied();
            self.clip_time = t;
            t
        };
        self.sweep(dt as f32);
        self.stride.turn_step(self.yaw, dt as f32);
        self.pose_at(at);
        self.aim_eyes(dt as f32);
        if let Some(face) = &self.figure.face {
            let speaking = cues.speaking(self.station);
            let mood = cues.mood(self.station.compartment());
            let expression = self.runner.expression.to_ascii_lowercase();
            self.face_state = Some(FaceState {
                expression: face::mood_expression(&expression, mood.map(|m| m.morale)).to_string(),
                lips: self.runner.lips.to_ascii_lowercase(),
                closed: face
                    .blink
                    .closed_at(time + self.phase * 3.1, self.socket as u64 + 1)
                    .max(mood.map_or(0.0, |m| face::tired_lids(m.fatigue))),
                mouth: speaking.map_or(MouthPose::REST, |s| s.mouth),
            });
        }
    }

    /// One graph step of `dt` seconds: events first (they may interrupt), then the clip
    /// time, then the next clip or the graph's polled branches when the clip has played.
    fn advance(&mut self, graph: &StateGraph, cues: &CrewCues, dt: f64) {
        self.react(graph, cues, self.finished());
        self.clip_time += dt;
        for _ in 0..4 {
            let Some(p) = self.playing else {
                if !self.react(graph, cues, true) {
                    break;
                }
                continue;
            };
            let d = self.clips[p].0.duration();
            if self.clip_time <= d {
                break;
            }
            let over = self.clip_time - d;
            if let Some(next) = self.queue.pop_front() {
                self.start(next);
                self.clip_time = over.min(self.clips[next].0.duration());
                continue;
            }
            self.clip_time = d;
            if !self.react(graph, cues, true) {
                // Nothing to play: hold the last pose until the graph moves on.
                break;
            }
            if self.clip_time == 0.0 {
                // The next clip runs on from where the last one ended.
                let d = self.playing.map_or(0.0, |q| self.clips[q].0.duration());
                self.clip_time = over.min(d);
            }
        }
    }

    /// The clip has played and nothing is queued.
    fn finished(&self) -> bool {
        match self.playing {
            None => true,
            Some(p) => self.queue.is_empty() && self.clip_time >= self.clips[p].0.duration(),
        }
    }

    /// Runs the graph once; starts or queues the clips it asks for. True if a clip was
    /// started or queued.
    fn react(&mut self, graph: &StateGraph, cues: &CrewCues, idle: bool) -> bool {
        let mut out = self.runner.update(graph, cues, self.station, idle);
        self.said.append(&mut out.phrases);
        // Nobody takes them in some hosts (the museum): keep the latest few.
        let over = self.said.len().saturating_sub(MAX_SAID);
        self.said.drain(..over);
        let found: Vec<usize> = out
            .clips
            .iter()
            .filter_map(|n| {
                let i = self.clip_index(n);
                if i.is_none() {
                    tracing::trace!("crew {:?}: clip {n} not loaded", self.station);
                }
                i
            })
            .collect();
        if found.is_empty() {
            return false;
        }
        let mut found = found.into_iter();
        if out.interrupt || self.finished() {
            self.queue.clear();
            if let Some(first) = found.next() {
                self.start(first);
            }
        }
        self.queue.extend(found);
        true
    }

    /// Starts clip `i` from its beginning, cross-fading from the current pose.
    fn start(&mut self, i: usize) {
        if self.playing.is_some() {
            self.fade_from_here();
        }
        self.playing = Some(i);
        self.clip_time = 0.0;
    }

    /// Starts a cross-fade from the current pose.
    fn fade_from_here(&mut self) {
        let from = (0..self.figure.model.nodes.len())
            .map(|n| self.pose.local(n).unwrap_or(Mat4::IDENTITY))
            .collect();
        self.fade = Some(Fade {
            from,
            body: self.current,
            elapsed: 0.0,
        });
    }

    /// The whole turn about the socket's up axis: his own (the bridge sweep, a contact)
    /// and the turn to the way he walks.
    pub fn turn(&self) -> f32 {
        self.yaw + self.stride.turn
    }

    /// The bridge sweep (`StartRotate`): back and forth over ±[`SWEEP_HALF_DEGREES`]
    /// (a man turned further, to a contact, first comes back at the target rate); the
    /// turn to a contact (`RotateToTarget`) at [`TARGET_TURN_DEGREES`].
    fn sweep(&mut self, dt: f32) {
        let half = SWEEP_HALF_DEGREES.to_radians();
        match self.runner.sweep {
            Sweep::Sweep(_) if self.yaw.abs() > half => {
                let step = TARGET_TURN_DEGREES.to_radians() * dt;
                let back = self.yaw.abs() - half;
                self.yaw -= self.yaw.signum() * back.min(step);
                self.sweep_dir = -self.yaw.signum();
            }
            Sweep::Sweep(rate) => {
                if self.sweep_dir == 0.0 {
                    self.sweep_dir = 1.0;
                }
                self.yaw += self.sweep_dir * rate.abs().to_radians() * dt;
                if self.yaw.abs() >= half {
                    self.yaw = self.yaw.clamp(-half, half);
                    self.sweep_dir = -self.yaw.signum();
                }
            }
            Sweep::Rest => {
                let step = REST_TURN_DEGREES.to_radians() * dt;
                self.yaw -= self.yaw.clamp(-step, step);
            }
            Sweep::Target(turn) => {
                // Positive yaw turns counter-clockwise seen from above (about the socket's
                // −Z, which is up), the bearing runs clockwise: checked in
                // `crew::tests::starboard_contact_turns_the_lookouts`.
                let want = -turn;
                let step = TARGET_TURN_DEGREES.to_radians() * dt;
                self.yaw += (want - self.yaw).clamp(-step, step);
            }
            Sweep::Hold => {}
        }
    }

    /// Poses the nodes at `t` seconds of the playing clip (the body between its baked
    /// frames), blended with the pose the fade started from.
    fn pose_at(&mut self, t: f64) {
        let model = &self.figure.model;
        self.pose.reset(model);
        self.current = None;
        self.between = None;
        if let Some((baked, binding)) = self.playing.and_then(|p| self.clips.get(p)) {
            let (frame, next, w) = baked.frames_around(t);
            self.pose
                .apply(binding, t.clamp(0.0, baked.duration().max(0.0)));
            self.current = self.playing.map(|p| (p, frame));
            self.between = (next != frame).then_some((next, w));
        }
        if let Some(f) = &self.fade {
            let w = fade_weight(f.elapsed);
            for (n, from) in f.from.iter().enumerate() {
                if let Some(to) = self.pose.local(n) {
                    self.pose.set_local(n, blend(*from, to, w));
                }
            }
        }
        self.pose.compose(model);
    }

    /// Turns the eye nodes to [`CrewFigure::eye_target`] while the graph has the eyes on
    /// the player (back to straight ahead otherwise), within the head's `EyeBall` limits
    /// and at its speed. Straight ahead is the head's forward: from the eye's parent node
    /// to the eye, level (*our reading*).
    fn aim_eyes(&mut self, dt: f32) {
        let Some((first, eye)) = self.figure.eyes.first() else {
            return;
        };
        let model = &self.figure.model;
        let world = self.pose.world();
        let (Some(at), Some(parent)) = (
            world.get(*first).copied(),
            model.nodes[*first]
                .parent
                .and_then(|p| world.get(p).copied()),
        ) else {
            return;
        };
        // Socket space → figure model space (up is −Z in socket space).
        let to_model = (Mat4::from_rotation_z(-self.turn()) * self.figure.base).inverse();
        let Some(up) = to_model.transform_vector3(Vec3::NEG_Z).try_normalize() else {
            return;
        };
        let p = at.w_axis.truncate();
        let ahead = p - parent.w_axis.truncate();
        let Some(forward) = (ahead - up * ahead.dot(up)).try_normalize() else {
            return;
        };
        let want = match self.eye_target {
            Some(t) if self.runner.eyes_on_camera => {
                gaze_or_ahead(p, forward, up, to_model.transform_point3(t), eye)
            }
            _ => Vec2::ZERO,
        };
        let step = eye.rate() * dt.max(0.0);
        let d = want - self.gaze;
        self.gaze += if d.length() > step && step.is_finite() {
            d.normalize_or_zero() * step
        } else {
            d
        };
        if self.gaze.length_squared() < 1e-8 {
            return;
        }
        let eyes: Vec<usize> = self.figure.eyes.iter().map(|(n, _)| *n).collect();
        for n in eyes {
            let (Some(w), Some(pw)) = (
                self.pose.world().get(n).copied(),
                model.nodes[n]
                    .parent
                    .and_then(|q| self.pose.world().get(q).copied()),
            ) else {
                continue;
            };
            let turned = eyes::turned(w, forward, up, self.gaze);
            self.pose.set_local(n, pw.inverse() * turned);
        }
        self.pose.compose(model);
    }

    /// Takes the voice lines the graph said since the last call (`PlayPhrase`).
    pub fn take_said(&mut self) -> Vec<String> {
        std::mem::take(&mut self.said)
    }

    /// The body pose now: (clip, baked frame), and during a cross-fade the pose it
    /// started from with the weight of the current one. `None` when the clip has no body
    /// morph (the rest body shows).
    pub fn body_pose(&self) -> Option<BodyPose<'_>> {
        let (c, f) = self.current?;
        let clip = &self.clips.get(c)?.0;
        clip.bodies.get(f)?;
        clip.rest.as_ref()?;
        let from = self.fade.as_ref().and_then(|fade| {
            let (fc, ff) = fade.body?;
            let from = &self.clips.get(fc)?.0;
            from.bodies.get(ff)?;
            ((fc, ff) != (c, f)).then(|| ((&**from, ff), fade_weight(fade.elapsed)))
        });
        let between = self.between.filter(|&(n, _)| clip.bodies.get(n).is_some());
        Some(BodyPose {
            to: (clip, f),
            between,
            from,
            key: (c, f),
        })
    }

    /// The body mesh of the current pose (blended during a cross-fade), if the clip has a
    /// body morph.
    pub fn body_mesh(&self) -> Option<MeshAsset> {
        self.body_pose().and_then(|p| p.mesh())
    }

    /// What the face shows now (figures with a face rig, after an update).
    pub fn face_state(&self) -> Option<&FaceState> {
        self.face_state.as_ref()
    }

    /// The way the figure faces now (the turn included), in the space `socket` maps its
    /// socket into (horizontal unit vector; [`Watch::facing`]).
    pub fn facing(&self, socket: Mat4) -> Vec3 {
        let d = socket
            .transform_vector3(Mat4::from_rotation_z(-self.turn()).transform_vector3(Vec3::NEG_Y));
        Vec3::new(d.x, 0.0, d.z).normalize_or_zero()
    }

    /// Part transforms of the current pose in socket space (`model.parts` order).
    pub fn part_transforms(&self) -> impl Iterator<Item = Mat4> + '_ {
        // Up is −Z in socket space (the figure's root turns it upright).
        let base = Mat4::from_rotation_z(-self.turn()) * self.figure.base;
        self.pose
            .part_transforms(&self.figure.model)
            .map(move |m| base * m)
    }
}

/// The gaze at a target within the eye's limits; ahead when the target is behind him.
fn gaze_or_ahead(eye_at: Vec3, forward: Vec3, up: Vec3, target: Vec3, eye: &eyes::EyeBall) -> Vec2 {
    match eyes::gaze_to(eye_at, forward, up, target) {
        Some(g) if g.x.abs() < std::f32::consts::FRAC_PI_2 => eye.clamp(g),
        _ => Vec2::ZERO,
    }
}

/// Weight of the new pose `elapsed` seconds into a cross-fade (smooth step).
pub(super) fn fade_weight(elapsed: f64) -> f32 {
    let x = (elapsed / FADE_SECONDS).clamp(0.0, 1.0) as f32;
    x * x * (3.0 - 2.0 * x)
}

/// Blends two local transforms (translation and scale linearly, rotation on the short
/// arc); `w` = weight of `b`.
pub fn blend(a: Mat4, b: Mat4, w: f32) -> Mat4 {
    if w <= 0.0 {
        return a;
    }
    if w >= 1.0 {
        return b;
    }
    let (sa, ra, ta) = a.to_scale_rotation_translation();
    let (sb, rb, tb) = b.to_scale_rotation_translation();
    let r: Quat = ra.slerp(rb, w);
    Mat4::from_scale_rotation_translation(sa.lerp(sb, w), r, ta.lerp(tb, w))
}

/// A figure's body pose ([`CrewFigure::body_pose`]).
#[derive(Debug, Clone, Copy)]
pub struct BodyPose<'a> {
    /// The current clip and baked frame.
    pub to: (&'a BakedClip, usize),
    /// Between baked frames: the clip's next frame and its weight.
    pub between: Option<(usize, f32)>,
    /// During a cross-fade: the pose it started from and the weight of `to`.
    pub from: Option<((&'a BakedClip, usize), f32)>,
    /// (clip index, frame) of `to`.
    pub key: (usize, usize),
}

impl BodyPose<'_> {
    /// The posed mesh; `None` if the pose does not fit the rest body.
    pub fn mesh(&self) -> Option<MeshAsset> {
        let rest = self.to.0.rest.as_ref()?;
        let mut positions = self.to.0.positions(self.to.1)?;
        if let Some((next, w)) = self.between
            && let Some(q) = self.to.0.positions(next)
            && q.len() == positions.len()
        {
            for (p, q) in positions.iter_mut().zip(q) {
                *p = p.lerp(q, w);
            }
        }
        if let Some(((clip, frame), w)) = self.from
            && let Some(from) = clip.positions(frame)
            && from.len() == positions.len()
        {
            for (p, q) in positions.iter_mut().zip(from) {
                *p = q.lerp(*p, w);
            }
        }
        rest.mesh_for(&positions)
    }
}

/// A set of placed figures (one host model: a room or a unit).
#[derive(Debug, Clone, Default)]
pub struct CrewSet {
    /// The figures.
    pub figures: Vec<CrewFigure>,
}

impl CrewSet {
    /// Poses every figure at `time` with the boat's `cues` (`values` gives the controlling
    /// value of a driven figure).
    pub fn update(
        &mut self,
        time: f64,
        cues: &CrewCues,
        values: impl Fn(&CrewFigure) -> Option<f32>,
    ) {
        for f in &mut self.figures {
            let v = values(f);
            f.update(time, cues, v);
        }
    }

    /// Sets each bridge figure's watch centre from the way its socket faces (`rest`: the
    /// sockets' rest transforms in host model space, by socket index; [`Watch::facing`]).
    /// Also keeps each figure's seat transform for turning him to the way he walks
    /// ([`Stride::rest`]).
    pub fn face_watch(&mut self, rest: &[Mat4]) {
        for f in &mut self.figures {
            let Some(m) = rest.get(f.socket) else {
                continue;
            };
            f.stride.rest = Some(*m);
            if let Some(w) = f.runner.watch.as_mut() {
                w.centre = Watch::facing(*m);
            }
        }
    }

    /// Which figures are manned with the living men per compartment of `cues`
    /// ([`CrewCues::men`]): in figure order, as many per compartment as it has men.
    pub fn manned(&self, cues: &CrewCues) -> Vec<bool> {
        let mut used: HashMap<i64, usize> = HashMap::new();
        self.figures
            .iter()
            .map(|f| {
                let c = f.station.compartment();
                let n = used.entry(c).or_insert(0);
                *n += 1;
                cues.men(c).is_none_or(|men| *n <= men)
            })
            .collect()
    }

    /// Walks the figures to and from their seats ([`walk::step`]) and turns the walking
    /// ones to the way they walk ([`Stride`]): `wanted` per figure
    /// (e.g. [`CrewSet::manned`]), `seat` its seat in host space (`None`: no walking, e.g.
    /// gun crews), `entry` where men come from (`None`: the middle of the seats).
    pub fn walk(
        &mut self,
        dt: f64,
        wanted: &[bool],
        seat: impl Fn(&CrewFigure) -> Option<Vec3>,
        entry: Option<Vec3>,
    ) {
        let seats: Vec<Option<Vec3>> = self.figures.iter().map(&seat).collect();
        let entry = entry.unwrap_or_else(|| {
            let placed: Vec<Vec3> = seats.iter().flatten().copied().collect();
            placed.iter().sum::<Vec3>() / placed.len().max(1) as f32
        });
        let mut walks: Vec<Walk> = self.figures.iter().map(|f| f.walk).collect();
        walk::step(&mut walks, wanted, &seats, entry, dt as f32);
        for (f, w) in self.figures.iter_mut().zip(walks) {
            f.walk = w;
            f.stride.heading = match (f.stride.rest, w.direction()) {
                (Some(rest), Some(dir)) => Stride::heading_for(rest, dir),
                _ => None,
            };
        }
    }

    /// Takes the voice lines the figures' graphs said (`PlayPhrase`), with their stations.
    pub fn take_phrases(&mut self) -> Vec<(Station, String)> {
        self.figures
            .iter_mut()
            .flat_map(|f| {
                let s = f.station;
                f.take_said().into_iter().map(move |p| (s, p))
            })
            .collect()
    }

    /// Distinct figure models (by identity).
    pub fn figure_models(&self) -> Vec<Arc<FigureModel>> {
        let mut out: Vec<Arc<FigureModel>> = Vec::new();
        for f in &self.figures {
            if !out.iter().any(|m| Arc::ptr_eq(m, &f.figure)) {
                out.push(f.figure.clone());
            }
        }
        out
    }

    /// Distinct baked clips (by identity).
    pub fn baked_clips(&self) -> Vec<Arc<BakedClip>> {
        let mut out: Vec<Arc<BakedClip>> = Vec::new();
        for f in &self.figures {
            for (c, _) in &f.clips {
                if !out.iter().any(|m| Arc::ptr_eq(m, c)) {
                    out.push(c.clone());
                }
            }
        }
        out
    }

    /// Bytes of the set's baked clips (each counted once).
    pub fn clip_bytes(&self) -> usize {
        self.baked_clips().iter().map(|c| c.bytes()).sum()
    }
}

/// Centre of a figure's parts at its current pose, in socket space (for distance checks).
pub fn figure_centre(f: &CrewFigure) -> Vec3 {
    let n = f.figure.model.parts.len().max(1) as f32;
    f.part_transforms()
        .map(|m| m.w_axis.truncate())
        .sum::<Vec3>()
        / n
}
