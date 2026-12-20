//! A figure placed on a socket with its animation state, and sets of figures.

use super::*;
use opensh_core::angle::wrap_pi_f32;

/// The pose a figure leaves when its clip changes: the clip playing then at its time,
/// sampled again when posed (logic state only, so a crew not drawn keeps no poses; a change
/// during a fade starts from that clip, not from the blend).
///
/// A clip that starts from the current pose ([`Clip::starts_from_current`], the data's
/// track flag) runs from that pose to its key 1 over its first key interval and has no
/// cross-fade; any other clip cross-fades from it over [`FADE_SECONDS`].
#[derive(Debug, Clone)]
pub(super) struct Fade {
    /// The clip playing at the change and its time then.
    from: (usize, f64),
    /// Seconds since the change.
    elapsed: f64,
    /// The new clip starts from this pose (no cross-fade).
    from_pose: bool,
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
    /// Voice lines the graph said since they were last taken (`PlayPhrase`).
    pub(super) said: Vec<String>,
    /// Coming to or leaving the seat ([`walk`]).
    pub walk: Walk,
    /// The walk and the whole turn at the tick before (the shown place and turn run from
    /// them to the current ones over a tick, [`CrewFigure::position`]).
    pub(super) before: Option<(Walk, f32)>,
    /// The walk at the last tick (the host walks the figure between ticks).
    pub(super) last_walk: Walk,
    /// Share of a tick ([`CREW_TICK`]) the last pose is past the last tick (0..1).
    pub(super) frac: f32,
    /// Weight of the new clip in the last pose's cross-fade.
    pub(super) fade_w: f32,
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

    /// Whether a cross-fade runs, and its weight of the new pose (0..1). A clip that
    /// starts from the current pose has no cross-fade ([`Self::starting_from_pose`]).
    pub fn fading(&self) -> Option<f32> {
        self.fade
            .as_ref()
            .filter(|f| !f.from_pose)
            .map(|f| fade_weight(f.elapsed))
    }

    /// Whether the clip playing runs from the pose the figure was in when it started (its
    /// first key interval, [`Clip::start_span`]).
    pub fn starting_from_pose(&self) -> bool {
        self.fade.as_ref().is_some_and(|f| f.from_pose)
    }

    /// Advances the figure to `time` ([`CrewFigure::tick`]) and poses it there
    /// ([`CrewFigure::pose`]).
    pub fn update(&mut self, time: f64, cues: &CrewCues, value: Option<f32>) {
        self.tick(time, cues, value);
        self.pose(time, cues);
    }

    /// Advances the figure's state to `time` seconds of the game clock without posing it:
    /// runs its graph on `cues` (or loops its idle clips), or follows the controlling
    /// `value` of its driver (gun crews: elevation or bearing in degrees; the loader:
    /// seconds since the shot); the clip timeline, the cross-fade, the sweep and the turn
    /// to the way he walks. A crew's timeline ([`CrewTimeline`]) calls it on a fixed
    /// lattice of game time, so the state at a time does not depend on how often, or
    /// whether, the figure was drawn before.
    pub fn tick(&mut self, time: f64, cues: &CrewCues, value: Option<f32>) {
        let dt = match self.clock {
            Some(c) if time.is_finite() => (time - c).clamp(0.0, 0.5),
            _ => 0.0,
        };
        let first = self.clock.is_none();
        if time.is_finite() {
            self.clock = Some(time);
        }
        let turn_before = self.whole_turn();
        let start_span = self
            .playing
            .and_then(|p| self.clips.get(p))
            .map_or(0.0, |c| c.0.clip.start_span());
        if let Some(f) = self.fade.as_mut() {
            f.elapsed += dt;
            let over = if f.from_pose {
                self.clip_time >= start_span
            } else {
                f.elapsed >= FADE_SECONDS
            };
            if over {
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
        if let (true, Some(w)) = (walking, self.stride.clip) {
            // Walking: the walking clip loops (cross-faded in from the station pose).
            if !self.stride.walking {
                self.stride.walking = true;
                self.queue.clear();
                self.start(w);
            } else {
                self.clip_time = Wrap::Loop.apply(self.clip_time + dt, self.clips[w].0.duration());
            }
        } else if self.driver.is_some() {
            self.drive(value);
        } else if let Some(graph) = self.graph.clone() {
            if first {
                self.react(&graph, cues, true);
                // Figures with the same loop are not in step; the loop's phase comes from
                // the game clock (a man first placed at any time stands where his loop
                // would be).
                if let Some(p) = self.playing {
                    self.clip_time =
                        Wrap::Loop.apply(time + self.phase, self.clips[p].0.duration());
                }
                // A man placed while scanning stands at his scanning heading (as he is
                // placed in his clip's phase), not turning there from his rest heading.
                if matches!(self.runner.sweep, Sweep::Sweep(_)) {
                    self.yaw = self.scan_yaw();
                }
            } else {
                let fatigue = cues
                    .mood(self.station.compartment())
                    .map_or(0.0, |m| f64::from(m.fatigue).clamp(0.0, 1.0));
                self.advance(&graph, cues, dt * (1.0 - TIRED_PACE * fatigue));
            }
        } else {
            self.idle_at(time);
        }
        self.sweep(dt as f32);
        self.stride.turn_step(self.yaw, dt as f32);
        self.before = Some(if first {
            (self.walk, self.whole_turn())
        } else {
            (self.last_walk, turn_before)
        });
        self.last_walk = self.walk;
    }

    /// Puts the figure back to before its first tick (graph state kept): the next tick
    /// places him at once, in his station's clip phased by the game clock (a crew not seen
    /// for long, [`CREW_CATCH_UP`]).
    pub fn reset(&mut self) {
        self.clock = None;
        self.fade = None;
        self.playing = None;
        self.queue.clear();
        self.clip_time = 0.0;
        self.walk = Walk::Unset;
        self.before = None;
        self.last_walk = Walk::Unset;
        self.stride.walking = false;
        self.stride.turn = 0.0;
        self.stride.heading = None;
        self.said.clear();
    }

    /// Poses the figure at `time` (at or a little after its last tick) from its state: the
    /// clip at its time plus the time since the tick, the cross-fade from its source clip,
    /// the turn and place between the tick before and the last ([`CrewFigure::turn`],
    /// [`CrewFigure::position`]), the face from `cues` (who speaks, moods). Presentation
    /// only: a crew not drawn is never posed.
    pub fn pose(&mut self, time: f64, cues: &CrewCues) {
        let since = match self.clock {
            Some(c) if time.is_finite() => (time - c).clamp(0.0, CREW_TICK),
            _ => 0.0,
        };
        self.frac = (since / CREW_TICK) as f32;
        let at = match self.playing {
            _ if self.driver.is_some() => self.clip_time,
            _ if self.graph.is_none() && !self.stride.walking => {
                self.idle_at(time);
                self.clip_time
            }
            Some(p) if self.stride.walking => {
                Wrap::Loop.apply(self.clip_time + since, self.clips[p].0.duration())
            }
            Some(p) => (self.clip_time + since).min(self.clips[p].0.duration()),
            None => self.clip_time,
        };
        self.fade_w = self
            .fade
            .as_ref()
            .filter(|f| !f.from_pose)
            .map_or(1.0, |f| fade_weight(f.elapsed + since));
        self.pose_at(at);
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

    /// A gun crew follows its gun; at rest without a value.
    fn drive(&mut self, value: Option<f32>) {
        let Some(d) = self.driver else { return };
        self.playing = (!self.clips.is_empty()).then_some(0);
        let clip = self.clips.first().map(|c| c.0.clone());
        self.clip_time = match clip {
            Some(c) if self.fire => {
                let d = c.duration();
                value.map_or(d, |s| f64::from(s).clamp(0.0, d))
            }
            Some(c) => d.time_for(value.unwrap_or(d.min), &c.clip),
            None => 0.0,
        };
    }

    /// Without a graph: the idle loop at `time` of the game clock.
    fn idle_at(&mut self, time: f64) {
        let cycle = self.cycle();
        let mut t = Wrap::Loop.apply(time + self.phase, cycle);
        let mut k = 0;
        while k + 1 < self.idle.len() && t > self.clips[self.idle[k]].0.duration() {
            t -= self.clips[self.idle[k]].0.duration();
            k += 1;
        }
        self.playing = self.idle.get(k).copied();
        self.clip_time = t;
    }

    /// Where the figure stands (host space) given its seat: between its place at the tick
    /// before and at the last, by the share of a tick the last pose is past it.
    pub fn position(&self, seat: Vec3) -> Vec3 {
        let now = self.walk.position(seat);
        match self.before {
            Some((w, _)) if w.shown() && self.walk.shown() => w.position(seat).lerp(now, self.frac),
            _ => now,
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

    /// Starts clip `i` from its beginning: from the current pose if the clip says so,
    /// else cross-fading from it.
    fn start(&mut self, i: usize) {
        if self.playing.is_some() {
            self.fade_from_here();
        }
        let from_pose = self
            .clips
            .get(i)
            .is_some_and(|c| c.0.clip.starts_from_current());
        if let Some(f) = self.fade.as_mut() {
            f.from_pose = from_pose;
        }
        self.playing = Some(i);
        self.clip_time = 0.0;
    }

    /// Keeps the pose of the clip playing now at its time for the next clip to start from.
    fn fade_from_here(&mut self) {
        self.fade = self.playing.map(|p| Fade {
            from: (p, self.clip_time),
            elapsed: 0.0,
            from_pose: false,
        });
    }

    /// The whole turn about the socket's up axis at the last tick: his own (the bridge
    /// sweep, a contact) and the turn to the way he walks.
    fn whole_turn(&self) -> f32 {
        self.yaw + self.stride.turn
    }

    /// The whole turn as shown: from the tick before to the last, by the share of a tick
    /// the last pose is past it (`CrewFigure::whole_turn`).
    pub fn turn(&self) -> f32 {
        let now = self.whole_turn();
        match self.before {
            Some((_, b)) => {
                use std::f32::consts::{PI, TAU};
                let d = (now - b + PI).rem_euclid(TAU) - PI;
                b + d * self.frac
            }
            None => now,
        }
    }

    /// The bridge sweep (`StartRotate`): back and forth over ±[`SWEEP_HALF_DEGREES`] about
    /// the man's scanning heading ([`CrewFigure::scan_yaw`]; a man turned further, to a
    /// contact or at rest, first comes back at the target rate); the turn back to the rest
    /// heading (`RotateToRest`) and to a contact (`RotateToTarget`) at
    /// [`TARGET_TURN_DEGREES`], the short way round.
    fn sweep(&mut self, dt: f32) {
        let half = SWEEP_HALF_DEGREES.to_radians();
        let centre = self.scan_yaw();
        let off = wrap_pi_f32(self.yaw - centre);
        match self.runner.sweep {
            // (A tolerance: the yaw is kept about the centre, whose rounding must not
            // read as being beyond the sweep.)
            Sweep::Sweep(_) if off.abs() > half + 1e-4 => {
                let step = TARGET_TURN_DEGREES.to_radians() * dt;
                let back = off.abs() - half;
                self.yaw -= off.signum() * back.min(step);
                self.sweep_dir = -off.signum();
            }
            Sweep::Sweep(rate) => {
                if self.sweep_dir == 0.0 {
                    self.sweep_dir = 1.0;
                }
                let mut off = off + self.sweep_dir * rate.abs().to_radians() * dt;
                if off.abs() >= half {
                    off = off.clamp(-half, half);
                    self.sweep_dir = -off.signum();
                }
                self.yaw = centre + off;
            }
            Sweep::Rest => {
                let step = REST_TURN_DEGREES.to_radians() * dt;
                self.yaw -= wrap_pi_f32(self.yaw).clamp(-step, step);
            }
            Sweep::Target(turn) => {
                // Positive yaw turns counter-clockwise seen from above (about the socket's
                // −Z, which is up), the bearing runs clockwise: checked in
                // `crew::tests::starboard_contact_turns_the_lookouts`.
                let want = -turn;
                let step = TARGET_TURN_DEGREES.to_radians() * dt;
                self.yaw += wrap_pi_f32(want - self.yaw).clamp(-step, step);
            }
            Sweep::Hold => {}
        }
    }

    /// The yaw the scanning sweep is centred on: the rest heading for a lookout, the
    /// officer's outboard beam ([`Watch::scan`]).
    pub fn scan_yaw(&self) -> f32 {
        -self.runner.watch.map_or(0.0, |w| w.scan)
    }

    /// Poses the nodes at `t` seconds of the playing clip (the body between its baked
    /// frames), blended with the pose the fade started from, or run on from it for a clip
    /// that starts from the current pose.
    fn pose_at(&mut self, t: f64) {
        let model = &self.figure.model;
        self.pose.reset(model);
        self.current = None;
        self.between = None;
        // The pose the clip change left (the earlier clip at its time then).
        let from = self.fade.as_ref().and_then(|f| {
            let (c, ft) = f.from;
            self.clips.get(c).map(|(baked, binding)| {
                let mut from = Pose::new(model);
                from.apply(binding, ft.clamp(0.0, baked.duration().max(0.0)));
                (from, f.from_pose)
            })
        });
        let start = from
            .as_ref()
            .filter(|(_, from_pose)| *from_pose)
            .map(|(p, _)| p);
        if let Some((baked, binding)) = self.playing.and_then(|p| self.clips.get(p)) {
            let t = t.clamp(0.0, baked.duration().max(0.0));
            // A body that starts from the current shape runs from it to the frame at the
            // morph's key 1 over the first key interval (the earlier shape's weight falls).
            let body_start = start
                .and(baked.clip.morph_start_span())
                .filter(|&span| span > 0.0 && t < span);
            let (frame, next, w) = baked.frames_around(body_start.unwrap_or(t));
            self.pose.apply_from(binding, t, start);
            self.current = self.playing.map(|p| (p, frame));
            self.between = (next != frame).then_some((next, w));
            if start.is_some() {
                self.fade_w = body_start.map_or(1.0, |span| (t / span) as f32);
            }
        }
        if let Some((from, false)) = &from {
            for n in 0..model.nodes.len() {
                if let (Some(a), Some(b)) = (from.local(n), self.pose.local(n)) {
                    self.pose.set_local(n, blend(a, b, self.fade_w));
                }
            }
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
            let (fc, ft) = fade.from;
            let from = &self.clips.get(fc)?.0;
            let ff = from.frames_around(ft).0;
            from.bodies.get(ff)?;
            ((fc, ff) != (c, f)).then(|| ((&**from, ff), self.fade_w))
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
        rest.mesh_for(&self.stored_positions()?)
    }

    /// The posed mesh's positions and normals ([`BodyRest::posed`]: in the rest body's
    /// built vertex order; its uvs and triangles are the rest's); `None` as [`Self::mesh`].
    pub fn posed(&self) -> Option<(Vec<Vec3>, Vec<Vec3>)> {
        let rest = self.to.0.rest.as_ref()?;
        rest.posed(&self.stored_positions()?)
    }

    /// The pose's stored positions: the baked frame, towards the next one between baked
    /// frames, from the earlier pose during a cross-fade.
    fn stored_positions(&self) -> Option<Vec<Vec3>> {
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
        Some(positions)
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
        self.tick(time, cues, &values);
        self.pose(time, cues);
    }

    /// Advances every figure to `time` ([`CrewFigure::tick`]; no posing).
    pub fn tick(
        &mut self,
        time: f64,
        cues: &CrewCues,
        values: impl Fn(&CrewFigure) -> Option<f32>,
    ) {
        for f in &mut self.figures {
            let v = values(f);
            f.tick(time, cues, v);
        }
    }

    /// Poses every figure at `time` ([`CrewFigure::pose`]).
    pub fn pose(&mut self, time: f64, cues: &CrewCues) {
        for f in &mut self.figures {
            f.pose(time, cues);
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
                if f.station == Station::WatchOfficer {
                    w.scan = Watch::outboard(w.centre, m.w_axis.x);
                }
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
