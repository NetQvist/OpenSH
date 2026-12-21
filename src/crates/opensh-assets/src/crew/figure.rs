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
    /// The driven clip is the loader's reload clip (`…_fire`): its value is the seconds
    /// since his gun's reload ended (held at the clip's end without one).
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
    /// Turn about the socket's vertical (radians, counter-clockwise seen from above; the
    /// bridge watch's heading from his rest heading, [`GraphRunner::heading`]).
    pub yaw: f32,
    /// The bridge sweep's way ([`GraphRunner::step_watch`]).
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

    /// Seconds his graph takes after a report before it can hear the next
    /// ([`StateGraph::clips_after_report`]); 0 off duty or without a graph.
    pub fn rest_after_report(&self) -> f64 {
        let Some(graph) = self.graph.as_ref().filter(|_| self.runner.on_duty()) else {
            return 0.0;
        };
        graph
            .clips_after_report()
            .filter_map(|c| Some(self.clips[self.clip_index(c)?].0.duration()))
            .sum()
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
    /// seconds since his gun's reload ended); the clip timeline, the cross-fade, the sweep
    /// and the turn to the way he walks. A crew's timeline ([`CrewTimeline`]) calls it on a fixed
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
        // "Looked at" holds only near the drawn frame that saw it (a catch-up after a
        // while undrawn runs without it).
        self.runner.attention.expire(time);
        // Above the data's `CharacterAnim` the clip on show plays out and holds, and the
        // graph moves on without new clips (`CrewCues::quick`); back at or below it the
        // graph's next clips start from the pose he holds.
        let quick = cues.quick;
        let was_quick = std::mem::replace(&mut self.runner.quick, quick);
        if !quick {
            self.runner.skipped = false;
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
                self.runner.start_watch();
                self.react(&graph, cues, true);
                // Figures with the same loop are not in step; the loop's phase comes from
                // the game clock (a man first placed at any time stands where his loop
                // would be).
                if let Some(p) = self.playing {
                    self.clip_time =
                        Wrap::Loop.apply(time + self.phase, self.clips[p].0.duration());
                }
            } else {
                // A tired man's slower pace is crew life's (`CrewCues::life`); without it
                // every clip plays at speed 1.
                let fatigue = cues
                    .mood(self.station.compartment())
                    .filter(|_| cues.life)
                    .map_or(0.0, |m| f64::from(m.fatigue).clamp(0.0, 1.0));
                let dt = dt * (1.0 - TIRED_PACE * fatigue);
                if quick {
                    self.advance_quick(&graph, cues, dt);
                } else {
                    self.advance(&graph, cues, dt);
                }
            }
        } else if quick && was_quick && !first {
            // The idle loop's clip on show plays out and holds.
            if let Some(p) = self.playing {
                self.clip_time = (self.clip_time + dt).min(self.clips[p].0.duration());
            }
        } else {
            if was_quick && !quick && !first {
                // Back on the loop by the game clock, from the pose he held.
                self.fade_from_here();
            }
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
        self.runner.skipped = false;
    }

    /// Poses the figure at `time` (at or a little after its last tick) from its state: the
    /// clip at its time plus the time since the tick, the cross-fade from its source clip,
    /// the turn and place between the tick before and the last ([`CrewFigure::turn`],
    /// [`CrewFigure::position`]), the face from `cues` (who speaks; with crew life,
    /// [`CrewCues::life`], the moods: low morale's scared face, tired lids). Presentation
    /// only: a crew not drawn is never posed.
    pub fn pose(&mut self, time: f64, cues: &CrewCues) {
        let since = match self.clock {
            Some(c) if time.is_finite() => (time - c).clamp(0.0, CREW_TICK),
            _ => 0.0,
        };
        self.frac = (since / CREW_TICK) as f32;
        let at = match self.playing {
            _ if self.driver.is_some() => self.clip_time,
            _ if self.graph.is_none() && !self.stride.walking && self.runner.quick => {
                let d = self.playing.map_or(0.0, |p| self.clips[p].0.duration());
                (self.clip_time + since).min(d)
            }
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
            let mood = cues.mood(self.station.compartment()).filter(|_| cues.life);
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

    /// One graph step of `dt` seconds under [`CrewCues::quick`]: what is queued counts as
    /// played, the clip on show runs on to its end and holds, and the graph takes at most
    /// one step ([`GraphRunner::quick_update`]) whose clips, interrupts and voice lines
    /// are done at once. A man with no clip on show (back from a walk) takes his graph's
    /// clips as when placed (*ours*: never the bare rest body).
    fn advance_quick(&mut self, graph: &StateGraph, cues: &CrewCues, dt: f64) {
        if self.playing.is_none() {
            self.react(graph, cues, true);
            return;
        }
        self.queue.clear();
        if let Some(p) = self.playing {
            self.clip_time = (self.clip_time + dt).min(self.clips[p].0.duration());
        }
        let played = self.finished();
        self.runner.quick_update(graph, cues, self.station, played);
    }

    /// The clip has played and nothing is queued.
    fn finished(&self) -> bool {
        match self.playing {
            None => true,
            Some(p) => self.queue.is_empty() && self.clip_time >= self.clips[p].0.duration(),
        }
    }

    /// Runs the graph once; starts or queues the clips it asks for. True if a clip was
    /// started or queued. Above the data's `CharacterAnim` ([`CrewCues::quick`]: a man
    /// placed, or back from a walk) its voice lines count as said at once.
    fn react(&mut self, graph: &StateGraph, cues: &CrewCues, idle: bool) -> bool {
        let mut out = self.runner.update(graph, cues, self.station, idle);
        if !self.runner.quick {
            self.said.append(&mut out.phrases);
        }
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

    /// The bridge watch ([`GraphRunner::step_watch`]: the sweep across his sector, the
    /// turns to a contact and to rest) and the turn it gives the figure: his heading from
    /// his rest heading. Positive yaw turns counter-clockwise seen from above (about the
    /// socket's −Z, which is up), the headings run clockwise: checked in
    /// `crew::tests::starboard_contact_turns_the_lookouts`.
    fn sweep(&mut self, dt: f32) {
        self.runner.step_watch(dt, &mut self.sweep_dir);
        if let Some(w) = self.runner.watch {
            self.yaw = -wrap_pi_f32(self.runner.heading - w.centre);
        }
    }

    /// Whether the figure's clip timeline is at a clip's boundary: no clip, the clip has
    /// played, or it started within the last tick ([`CREW_TICK`]).
    pub fn at_clip_boundary(&self) -> bool {
        // (A tolerance: a clip started at a tick runs up to one tick's time.)
        self.finished() || self.clip_time <= CREW_TICK * (1.0 + 1e-6)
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

    /// Part transforms of the current pose in socket space (`model.parts` order), the
    /// eyes turned by their gaze ([`eyes::Attention`]).
    pub fn part_transforms(&self) -> impl Iterator<Item = Mat4> + '_ {
        let base = self.socket_base();
        let model = &self.figure.model;
        let turns = self.eye_turns();
        self.pose
            .part_transforms(model)
            .zip(&model.parts)
            .map(move |(m, part)| {
                let m = base * m;
                match turns.iter().find(|(eye, _)| below(model, part.node, *eye)) {
                    Some((_, r)) => *r * m,
                    None => m,
                }
            })
    }

    /// Figure model space → socket space with the figure's turn (up is −Z in socket space;
    /// the figure's root turns it upright).
    fn socket_base(&self) -> Mat4 {
        Mat4::from_rotation_z(-self.turn()) * self.figure.base
    }

    /// An eye node's place and the way it looks (forward, up) now, in socket space: the
    /// figure's way at rest (−Y, up −Z) carried through the node's own turn from its rest.
    fn eye_frame(&self, node: usize) -> Option<(Vec3, Vec3, Vec3)> {
        let model = &self.figure.model;
        let now = self.socket_base() * *self.pose.world().get(node)?;
        let rest = (self.figure.base * rest_world(model, node)?).inverse();
        let forward = (now * rest)
            .transform_vector3(Vec3::NEG_Y)
            .try_normalize()?;
        let up = (now * rest).transform_vector3(Vec3::NEG_Z);
        let up = (up - forward * up.dot(forward)).try_normalize()?;
        Some((now.w_axis.truncate(), forward, up))
    }

    /// The turn of each eye node by its gaze, about the eye's centre (socket space); eyes
    /// looking straight ahead are left out.
    fn eye_turns(&self) -> Vec<(usize, Mat4)> {
        let gaze = self.runner.attention.gaze();
        self.figure
            .eyes
            .iter()
            .zip(gaze)
            .filter(|(_, g)| **g != glam::Vec2::ZERO)
            .filter_map(|((node, _), g)| {
                let (at, forward, up) = self.eye_frame(*node)?;
                Some((*node, eyes::turn_about(at, forward, up, *g)))
            })
            .collect()
    }

    /// Where the viewer sees the man's head (socket space): between his eyes, else his
    /// head part, else the middle of his parts.
    fn head_point(&self) -> Vec3 {
        let eyes: Vec<Vec3> = self
            .figure
            .eyes
            .iter()
            .filter_map(|(n, _)| self.eye_frame(*n).map(|e| e.0))
            .collect();
        if !eyes.is_empty() {
            return eyes.iter().sum::<Vec3>() / eyes.len() as f32;
        }
        let base = self.socket_base();
        let parts: Vec<Mat4> = self
            .pose
            .part_transforms(&self.figure.model)
            .map(|m| base * m)
            .collect();
        match self.figure.head.and_then(|h| parts.get(h)) {
            Some(m) => m.w_axis.truncate(),
            None => {
                parts.iter().map(|m| m.w_axis.truncate()).sum::<Vec3>() / parts.len().max(1) as f32
            }
        }
    }

    /// The viewer attention for one drawn frame at game time `time` (after the figure was
    /// posed there): whether `viewer` (the drawn view in the figure's socket space; `None`:
    /// no attention, the setting off) looks at him, for his graph's `Camera` condition at
    /// the next ticks, and his eyes' gaze: at the viewer within each eye's limits while his
    /// graph's eye target is the viewer, else ahead, easing between the two over the eyes'
    /// `TargetToTarget` ([`eyes::Attention::ease`]). Presentation only: never part of the
    /// recorded cues ([`CrewTimeline`]).
    pub fn attend(&mut self, time: f64, viewer: Option<eyes::Viewer>) {
        let looked_at = viewer.is_some_and(|v| v.looks_at(self.head_point()));
        let aiming = viewer.is_some() && self.runner.attention.target == eyes::EyeTarget::Viewer;
        let aims: Vec<(glam::Vec2, f32)> = self
            .figure
            .eyes
            .iter()
            .map(|(node, eye)| {
                let aim = viewer
                    .filter(|_| aiming)
                    .zip(self.eye_frame(*node))
                    .and_then(|(v, (at, forward, up))| eyes::gaze_to(at, forward, up, v.eye))
                    .map_or(glam::Vec2::ZERO, |g| eye.clamp(g));
                (aim, eye.shift)
            })
            .collect();
        let a = &mut self.runner.attention;
        a.see(time, looked_at);
        a.ease(time, aiming, &aims);
    }
}

/// A node's rest transform in model space (its parents' rest transforms composed).
fn rest_world(model: &Model, node: usize) -> Option<Mat4> {
    let mut n = model.nodes.get(node)?;
    let mut m = n.local;
    for _ in 0..model.nodes.len() {
        match n.parent {
            Some(p) => {
                n = model.nodes.get(p)?;
                m = n.local * m;
            }
            None => return Some(m),
        }
    }
    None
}

/// Whether node `node` is `of` or below it.
fn below(model: &Model, node: usize, of: usize) -> bool {
    let mut n = Some(node);
    for _ in 0..=model.nodes.len() {
        match n {
            Some(k) if k == of => return true,
            Some(k) => n = model.nodes.get(k).and_then(|x| x.parent),
            None => return false,
        }
    }
    false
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

    /// Advances every figure on duty to `time` ([`CrewFigure::tick`]; no posing), after
    /// changing the bridge's set where the game wants the other one ([`Self::set_storm`]).
    /// Without crew life ([`CrewCues::life`]) nobody walks: a man sent to or from his seat
    /// is there, or gone, at once ([`walk::settle`]).
    pub fn tick(
        &mut self,
        time: f64,
        cues: &CrewCues,
        values: impl Fn(&CrewFigure) -> Option<f32>,
    ) {
        if !cues.life {
            let mut walks: Vec<Walk> = self.figures.iter().map(|f| f.walk).collect();
            walk::settle(&mut walks);
            for (f, w) in self.figures.iter_mut().zip(walks) {
                f.walk = w;
                f.stride.heading = None;
            }
        }
        self.change_bridge_set(time);
        for f in &mut self.figures {
            if f.runner.on_duty() {
                let v = values(f);
                f.tick(time, cues, v);
            }
        }
    }

    /// Records whether the game wants the bridge watch at its storm places (`storm`: the
    /// weather at the boat above its storm limit) from game time `time` on: each post's
    /// man moves to his storm socket (`POSR_…`, `UZOR`) or back at the first tick at or
    /// after it where his clip ends ([`CrewFigure::at_clip_boundary`]), and runs that
    /// socket's graph there. Kept only when it changes; a crew brought up to the game's
    /// time later changes at the same tick.
    pub fn set_storm(&mut self, storm: bool, time: f64) {
        for f in &mut self.figures {
            if f.runner.watch.is_some() {
                f.runner.want_storm(storm, time);
            }
        }
    }

    /// Moves each bridge post's man between its two sockets where the game wants the
    /// other set ([`Self::set_storm`]) and his clip is at a boundary: the man on duty is
    /// taken off (hidden), the other socket's figure placed at once in his stead (in his
    /// graph's clips phased by the game clock, at his watch's start heading). A man
    /// walking to or from his post changes when he is there.
    fn change_bridge_set(&mut self, time: f64) {
        for i in 0..self.figures.len() {
            let f = &mut self.figures[i];
            let Some(w) = f.runner.watch else { continue };
            let wanted = f.runner.storm_wanted_at(time);
            if !f.runner.on_duty() || wanted == w.storm || w.post == 0 {
                continue;
            }
            let settled = matches!(f.walk, Walk::Here | Walk::Away | Walk::Unset);
            if !settled || !f.at_clip_boundary() {
                continue;
            }
            let partner = self.figures.iter().position(|g| {
                g.runner
                    .watch
                    .is_some_and(|v| v.post == w.post && v.storm == wanted)
            });
            let Some(j) = partner else { continue };
            let walk = self.figures[i].walk;
            let off = &mut self.figures[i];
            off.runner.duty = Some(false);
            off.walk = Walk::Away;
            off.last_walk = Walk::Away;
            off.before = None;
            let on = &mut self.figures[j];
            on.reset();
            on.runner.duty = Some(true);
            on.walk = walk;
            on.last_walk = walk;
        }
    }

    /// Poses every figure on duty at `time` ([`CrewFigure::pose`]).
    pub fn pose(&mut self, time: f64, cues: &CrewCues) {
        for f in self.figures.iter_mut().filter(|f| f.runner.on_duty()) {
            f.pose(time, cues);
        }
    }

    /// The viewer attention of every figure on duty for one drawn frame at `time`, after
    /// [`Self::pose`] ([`CrewFigure::attend`]): `viewer` gives the drawn view in a figure's
    /// socket space (`None`: no attention).
    pub fn attend(&mut self, time: f64, viewer: impl Fn(&CrewFigure) -> Option<eyes::Viewer>) {
        for f in self.figures.iter_mut().filter(|f| f.runner.on_duty()) {
            let v = viewer(f);
            f.attend(time, v);
        }
    }

    /// Sets each bridge figure's rest heading from the way its socket faces (`rest`: the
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
    /// ([`CrewCues::men`]): in figure order, as many per compartment as it has men. A
    /// bridge post counts once: both its sockets' figures (the normal and the storm set,
    /// [`Self::set_storm`]) are manned or not together.
    pub fn manned(&self, cues: &CrewCues) -> Vec<bool> {
        let mut used: HashMap<i64, usize> = HashMap::new();
        let mut posts: HashMap<u32, bool> = HashMap::new();
        self.figures
            .iter()
            .map(|f| {
                let post = f.runner.watch.map_or(0, |w| w.post);
                if let Some(&m) = posts.get(&post) {
                    return m;
                }
                let c = f.station.compartment();
                let n = used.entry(c).or_insert(0);
                *n += 1;
                let m = cues.men(c).is_none_or(|men| *n <= men);
                if post != 0 {
                    posts.insert(post, m);
                }
                m
            })
            .collect()
    }

    /// Walks the figures to and from their seats ([`walk::step`]) and turns the walking
    /// ones to the way they walk ([`Stride`]): `wanted` per figure
    /// (e.g. [`CrewSet::manned`]), `seat` its seat in host space (`None`: no walking, e.g.
    /// gun crews), `entry` where men come from (`None`: the middle of the seats). A figure
    /// off duty (the bridge set not manned, [`Self::set_storm`]) is away, without walking.
    pub fn walk(
        &mut self,
        dt: f64,
        wanted: &[bool],
        seat: impl Fn(&CrewFigure) -> Option<Vec3>,
        entry: Option<Vec3>,
    ) {
        let duty: Vec<bool> = self.figures.iter().map(|f| f.runner.on_duty()).collect();
        let wanted: Vec<bool> = wanted.iter().zip(&duty).map(|(&w, &d)| w && d).collect();
        let wanted = wanted.as_slice();
        let seats: Vec<Option<Vec3>> = self
            .figures
            .iter()
            .zip(&duty)
            .map(|(f, &d)| d.then(|| seat(f)).flatten())
            .collect();
        let entry = entry.unwrap_or_else(|| {
            let placed: Vec<Vec3> = seats.iter().flatten().copied().collect();
            placed.iter().sum::<Vec3>() / placed.len().max(1) as f32
        });
        self.measure_strides();
        let speeds: Vec<f32> = self
            .figures
            .iter()
            .map(|f| f.stride.speed.unwrap_or(WALK_SPEED))
            .collect();
        let mut walks: Vec<Walk> = self.figures.iter().map(|f| f.walk).collect();
        walk::step(&mut walks, wanted, &seats, &speeds, entry, dt as f32);
        for (f, w) in self.figures.iter_mut().zip(walks) {
            f.walk = w;
            f.stride.heading = match (f.stride.rest, w.direction()) {
                (Some(rest), Some(dir)) => Stride::heading_for(rest, dir),
                _ => None,
            };
        }
    }

    /// Gives each figure not measured yet the speed its walking clip's stride carries a
    /// man at ([`walk::stride_speed`]; [`WALK_SPEED`] when it cannot be measured), once per
    /// clip.
    fn measure_strides(&mut self) {
        let mut known: Vec<(Arc<BakedClip>, f32)> = Vec::new();
        for f in &mut self.figures {
            if f.stride.speed.is_some() {
                continue;
            }
            let Some(clip) = f
                .stride
                .clip
                .and_then(|k| f.clips.get(k))
                .map(|c| c.0.clone())
            else {
                f.stride.speed = Some(WALK_SPEED);
                continue;
            };
            let speed = match known.iter().find(|(c, _)| Arc::ptr_eq(c, &clip)) {
                Some(&(_, v)) => v,
                None => {
                    let frames: Option<Vec<Vec<Vec3>>> =
                        (0..clip.bodies.len()).map(|i| clip.positions(i)).collect();
                    let v = frames
                        .and_then(|fr| walk::stride_speed(&fr, &clip.times))
                        .unwrap_or(WALK_SPEED);
                    known.push((clip.clone(), v));
                    v
                }
            };
            f.stride.speed = Some(speed);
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
