//! The graph interpreter: what a figure's state graph asks for, from what happens on the boat.

use super::*;
use std::collections::VecDeque;

/// What a figure's graph wants after an update.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct GraphOutput {
    /// Clips to play now, interrupting the current one (a cross-fade).
    pub interrupt: bool,
    /// Clips queued (after an interrupt: replacing the queue).
    pub clips: Vec<String>,
    /// Voice lines the branches said (`PlayPhrase <file stem>`).
    pub phrases: Vec<String>,
    /// Clips the branches stopped where they stand (`StopAnim <clip>`): the clip's pose
    /// holds at the moment it was stopped.
    pub stops: Vec<String>,
}

/// How much faster than his sweep a bridge man turns to a contact or back to rest
/// (`RotateToTarget`, `RotateToRest`): 50 × the sweep speed, 300°/s after the graphs'
/// `StartRotate 6` (*reference*). It reads as a snap; the slower look seen on the bridge
/// may be the binocular-raise clip that plays with it (`PosW_p2p3`, `UO_ds_bin180`).
pub const WATCH_TURN_FACTOR: f32 = 50.0;

/// Look-at and sweep commands of the bridge watch (`StartRotate`, `StopRotate`,
/// `RotateToRest`, `RotateToTarget`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum Sweep {
    /// Not turning (the figure holds its heading).
    #[default]
    Hold,
    /// Sweeping his sector at the given speed (degrees per second: the first
    /// `StartRotate` argument, else his own, [`Watch::speed`]).
    Sweep(f32),
    /// Turning back to the socket's heading ([`Watch::centre`]).
    Rest,
    /// Turning to the watched contact (`RotateToTarget`): the heading that faces it, a
    /// bearing from the bow (radians, clockwise).
    Target(f32),
}

/// A bridge man's watch (`IsContactTarget`, `RotateToTarget`, the sweep): his rest
/// heading and his socket's `WatchMan` record ([`super::super::WatchMan`]). Headings are
/// bearings from the bow in the conning tower's frame (radians, clockwise).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Watch {
    /// The heading he faces at rest (his socket's, [`Watch::facing`]).
    pub centre: f32,
    /// The sector he sweeps runs clockwise from `left` to `right` (`right` ≥ `left`; a
    /// whole turn or more: all round).
    pub left: f32,
    /// See [`Watch::left`].
    pub right: f32,
    /// The heading he starts at, clamped into the sector ([`Watch::start_heading`]).
    pub start: f32,
    /// His own sweep speed (degrees per second) until a `StartRotate` gives another.
    pub speed: f32,
    /// He sweeps from the start.
    pub active: bool,
    /// His bridge post, the same number on both sets' sockets of a post
    /// ([`super::super::CrewSocket::post`]).
    pub post: u32,
    /// His socket is of the storm set (`POSR_…`, `UZOR`).
    pub storm: bool,
}

impl Watch {
    /// The way a figure on a socket with the rest transform `socket` (host model space,
    /// engine frame: bow −Z, starboard +X) faces at rest, as a bearing from the bow
    /// (radians, clockwise in `0..2π`). A figure faces its socket's −Y (up is −Z): the
    /// lookouts' binoculars lie that way in every idle clip (stock conning towers, read
    /// from the data).
    pub fn facing(socket: glam::Mat4) -> f32 {
        let d = socket.transform_vector3(glam::Vec3::NEG_Y);
        d.x.atan2(-d.z).rem_euclid(std::f32::consts::TAU)
    }

    /// The sector's width (radians, at most a whole turn).
    pub fn width(&self) -> f32 {
        (self.right - self.left).clamp(0.0, std::f32::consts::TAU)
    }

    /// How far into the sector a heading lies, clockwise from [`Watch::left`] (radians,
    /// `0..=width`); `None` outside it. A heading kept unwrapped within the limits (the
    /// sweep keeps it so) is read as it is, so the two ends of an all-round sector stay
    /// apart.
    pub fn place(&self, heading: f32) -> Option<f32> {
        let w = self.width();
        let s = heading - self.left;
        if (0.0..=w).contains(&s) {
            return Some(s);
        }
        let s = s.rem_euclid(std::f32::consts::TAU);
        (s <= w).then_some(s)
    }

    /// Whether a heading lies in the sector.
    pub fn covers(&self, heading: f32) -> bool {
        self.place(heading).is_some()
    }

    /// The sector's limit nearest to a heading outside it, or the heading itself inside
    /// (kept unwrapped within the limits).
    pub fn clamp(&self, heading: f32) -> f32 {
        if let Some(s) = self.place(heading) {
            return self.left + s;
        }
        let to_left = wrap(self.left - heading).abs();
        let to_right = wrap(self.left + self.width() - heading).abs();
        if to_left <= to_right {
            self.left
        } else {
            self.left + self.width()
        }
    }

    /// The heading he starts at: [`Watch::start`] clamped into the sector.
    pub fn start_heading(&self) -> f32 {
        self.clamp(self.start)
    }
}

/// An angle wrapped into `-π..π`.
fn wrap(a: f32) -> f32 {
    use std::f32::consts::{PI, TAU};
    (a + PI).rem_euclid(TAU) - PI
}

/// Turns `heading` toward `goal` by at most `step` (radians), the short way round (across
/// north when that is shorter); `goal` itself once within the step.
pub fn turn_toward(heading: f32, goal: f32, step: f32) -> f32 {
    let d = wrap(goal - heading);
    if d.abs() <= step {
        goal
    } else {
        heading + d.signum() * step
    }
}

/// How close a turn must come to its goal to count as done (radians).
const TURN_DONE: f32 = 1e-4;

/// Plays one figure's state graph: picks branches from the [`CrewCues`], queues their clips,
/// keeps the face sets and the bridge sweep.
#[derive(Debug, Clone)]
pub struct GraphRunner {
    /// Current state (index into the graph's states).
    pub state: usize,
    /// Stands his post now: for a bridge man whether his set is the one manned
    /// ([`GraphRunner::on_duty`]); `None`: as placed (the normal set).
    pub(crate) duty: Option<bool>,
    /// Whether the game wants the storm set manned, from game times on (oldest first;
    /// [`GraphRunner::want_storm`]).
    storm_requests: VecDeque<(f64, bool)>,
    /// Whether the game wants the storm set manned now (requests up to the last tick).
    storm_wanted: bool,
    /// The last `UboatState` the figure reacted to (a `UboatState X` branch fires once when
    /// the boat's state becomes X).
    pub seen: BoatState,
    /// `FacialChangeSet`: the expression (`ExpressionNormal`, …).
    pub expression: String,
    /// `LipsChangeSet`: the mouth shapes (`SpeechNormal`, …).
    pub lips: String,
    /// The bridge sweep.
    pub sweep: Sweep,
    /// The watch of a bridge figure (`IsContactTarget`, the sweep); `None`: not on watch.
    pub watch: Option<Watch>,
    /// A bridge figure's heading now: a bearing from the bow (radians, clockwise; kept
    /// unwrapped within his sector while he sweeps, [`Watch::place`]).
    pub heading: f32,
    /// The contact the figure reacted to last (relative bearing, radians). A bearing of 0
    /// (dead ahead) is a contact like any other; no contact is `None`.
    pub contact: Option<f32>,
    /// His sweep speed now (degrees per second): his own ([`Watch::speed`]) until a
    /// `StartRotate` with a speed above 0 gives another. He scans again at it when the
    /// watched contact is lost and the graph has no resume state; his turns run at
    /// [`WATCH_TURN_FACTOR`] times it.
    scan_rate: f32,
    /// The graph has its own surfaced-shake states (else `UboatState Prey` stands in for
    /// `ReadyForShakeSurface`); found on the first update.
    surface_shake: Option<bool>,
    /// Random state (xorshift; seeded per figure so runs are reproducible).
    rng: u64,
    /// The figure's last tick ran under [`CrewCues::quick`].
    pub(crate) quick: bool,
    /// Under [`CrewCues::quick`]: the clips the graph asked for since its clip on show
    /// counted as played at once ([`GraphRunner::quick_update`]).
    pub(crate) skipped: bool,
    /// The viewer attention (`Camera on` / `off`, `EyeballSetTarget`, the eyes' gaze):
    /// set per drawn frame by the host (`CrewSet::attend`), never one of the recorded cues.
    pub attention: crate::crew::eyes::Attention,
}

impl GraphRunner {
    /// A runner at the graph's start state, `seed` for its random choices.
    pub fn new(seed: u64) -> Self {
        GraphRunner {
            state: 0,
            seen: BoatState::Stalker,
            expression: "ExpressionNormal".into(),
            lips: "SpeechNormal".into(),
            sweep: Sweep::Hold,
            watch: None,
            heading: 0.0,
            duty: None,
            storm_requests: VecDeque::new(),
            storm_wanted: false,
            contact: None,
            scan_rate: 0.0,
            surface_shake: None,
            rng: seed.wrapping_mul(opensh_core::rng::GOLDEN) | 1,
            quick: false,
            skipped: false,
            attention: crate::crew::eyes::Attention::default(),
        }
    }

    /// A random number in 0..1.
    pub(super) fn random(&mut self) -> f64 {
        opensh_core::rng::unit_f64(opensh_core::rng::xorshift64(&mut self.rng))
    }

    /// Whether the runner can ever take branch `b` (its condition is one it models).
    pub fn models(b: &GraphBranch) -> bool {
        matches!(
            b.condition_name(),
            "true"
                | "UboatState"
                | "random"
                | "Order"
                | "OrderPositiveVal"
                | "OrderNegativeVal"
                | "OnCollision"
                | "OnHitGreaterThan"
                | "HitPointsLostGreaterThan"
                | "IsTalking"
                | "IsNotTalking"
                | "HasExtMsg"
                | "Camera"
                | "TrueDebug"
                | "IsContactTarget"
                | "IsWatchActive"
                | "IsWatchNotActive"
                | "IsAtMargin"
        )
    }

    /// Whether the figure stands his post: always, but for a bridge man of the set not
    /// manned (at first the storm set's; [`super::super::CrewSet::set_storm`]).
    pub fn on_duty(&self) -> bool {
        self.duty
            .unwrap_or_else(|| !self.watch.is_some_and(|w| w.storm))
    }

    /// Records that from game time `time` on the game wants the storm set of the bridge
    /// manned (`storm`) or the normal one; kept only when it changes. Requests older than
    /// a catch-up reaches ([`crate::crew::CREW_CATCH_UP`]) are applied at once, so a crew
    /// never drawn keeps a short list.
    pub fn want_storm(&mut self, storm: bool, time: f64) {
        if !time.is_finite() {
            return;
        }
        self.storm_wanted_at(time - crate::crew::CREW_CATCH_UP - 1.0);
        let last = self
            .storm_requests
            .back()
            .map_or(self.storm_wanted, |r| r.1);
        if last != storm {
            self.storm_requests.push_back((time, storm));
        }
    }

    /// Whether the game wants the storm set manned at game time `time` (the requests up to
    /// it applied).
    pub fn storm_wanted_at(&mut self, time: f64) -> bool {
        while let Some(&(t, storm)) = self.storm_requests.front() {
            if t > time {
                break;
            }
            self.storm_wanted = storm;
            self.storm_requests.pop_front();
        }
        self.storm_wanted
    }

    /// His sweep speed now (degrees per second; [`GraphRunner::scan_rate`]).
    pub fn sweep_speed(&self) -> f32 {
        self.scan_rate
    }

    /// Whether the bridge man is on watch (`IsWatchActive`): sweeping, or still turning to
    /// a contact or back to rest. Not when he holds his heading with no turn left.
    pub fn watch_active(&self) -> bool {
        match self.sweep {
            Sweep::Hold => false,
            Sweep::Sweep(_) => true,
            Sweep::Rest => self
                .watch
                .is_some_and(|w| wrap(w.centre - self.heading).abs() > TURN_DONE),
            Sweep::Target(goal) => {
                self.watch.is_some() && wrap(goal - self.heading).abs() > TURN_DONE
            }
        }
    }

    /// Whether the bridge man faces outside his sector (`IsAtMargin`).
    pub fn at_margin(&self) -> bool {
        self.watch.is_some_and(|w| !w.covers(self.heading))
    }

    /// Puts a bridge man on his watch as his socket's record has it (a figure's first
    /// tick): at his start heading, sweeping at his own speed if the record says he starts
    /// active and the graph has not told him otherwise.
    pub fn start_watch(&mut self) {
        let Some(w) = self.watch else { return };
        self.heading = w.start_heading();
        if self.scan_rate <= 0.0 {
            self.scan_rate = w.speed;
        }
        if w.active && self.sweep == Sweep::Hold {
            self.sweep = Sweep::Sweep(self.scan_rate);
        }
    }

    /// Moves a bridge man's heading on by `dt` seconds: the sweep back and forth across
    /// his sector, reversing at its limits (a man outside it comes back in at the sweep
    /// speed, the short way to the nearer limit), or the turn to a contact or back to
    /// rest at [`WATCH_TURN_FACTOR`] times the sweep speed (at once without a sweep speed),
    /// the short way round (across north when that is shorter). `dir` is the sweep's way
    /// (+1 clockwise, −1 back, 0 not yet started), kept by the figure.
    pub fn step_watch(&mut self, dt: f32, dir: &mut f32) {
        let Some(w) = self.watch else { return };
        // A man with no sweep speed (a record without one, no `StartRotate` yet) turns at
        // once (*ours*): a turn that never ends would hold the graphs that wait on it
        // (`IsWatchActive`) for good.
        let turn = if self.scan_rate > 0.0 {
            (WATCH_TURN_FACTOR * self.scan_rate).to_radians() * dt
        } else {
            f32::INFINITY
        };
        match self.sweep {
            Sweep::Hold => {}
            Sweep::Rest => self.heading = turn_toward(self.heading, w.centre, turn),
            Sweep::Target(goal) => self.heading = turn_toward(self.heading, goal, turn),
            Sweep::Sweep(rate) => {
                let step = rate.abs().to_radians() * dt;
                match w.place(self.heading) {
                    None => {
                        let goal = w.clamp(self.heading);
                        *dir = if wrap(goal - self.heading) >= 0.0 {
                            1.0
                        } else {
                            -1.0
                        };
                        self.heading = turn_toward(self.heading, goal, step);
                    }
                    Some(at) => {
                        if *dir == 0.0 {
                            *dir = 1.0;
                        }
                        let width = w.width();
                        let mut at = at + *dir * step;
                        if at >= width {
                            at = width;
                            *dir = -1.0;
                        } else if at <= 0.0 {
                            at = 0.0;
                            *dir = 1.0;
                        }
                        self.heading = w.left + at;
                    }
                }
            }
        }
    }

    /// Does `branch`'s condition hold?
    pub(super) fn holds(
        &mut self,
        b: &GraphBranch,
        cues: &CrewCues,
        station: super::super::Station,
    ) -> bool {
        let arg = b.condition_arg();
        let order = |pred: &dyn Fn(&CrewOrder) -> bool| cues.orders.iter().any(pred);
        match b.condition_name() {
            // `TrueDebug`: the only way out of the talk states (`…_TalkToMega`), read as
            // `true` (Likely: a debug-marked copy of it).
            "true" | "TrueDebug" => true,
            // `Camera on` / `off`: the viewer looks at the man (the viewer attention, set
            // per drawn frame by the host; presentation only, never a recorded cue).
            "Camera" if arg.eq_ignore_ascii_case("on") => self.attention.looked_at,
            "Camera" => arg.eq_ignore_ascii_case("off") && !self.attention.looked_at,
            "random" => {
                let p = arg.parse::<f64>().unwrap_or(0.0);
                self.random() < p
            }
            "Order" => order(&|o: &CrewOrder| {
                o.name.eq_ignore_ascii_case(arg) || o.group.eq_ignore_ascii_case(arg)
            }),
            "OrderPositiveVal" | "OrderNegativeVal" => {
                let positive = b.condition_name() == "OrderPositiveVal";
                order(&|o: &CrewOrder| {
                    o.name.eq_ignore_ascii_case(arg)
                        && o.value.is_some_and(|v| (v > 0.0) == positive && v != 0.0)
                })
            }
            "UboatState" if arg.eq_ignore_ascii_case("Hunter_Success") => {
                cues.outcome == Some(AttackOutcome::Success)
            }
            "UboatState" if arg.eq_ignore_ascii_case("Hunter_Failed") => {
                cues.outcome == Some(AttackOutcome::Failed)
            }
            // In port: held as long as the boat is there (the graphs loop their harbour
            // clips through it; *our reading*).
            "UboatState" if arg.to_ascii_lowercase().starts_with("inharbor") => {
                let fires = cues.state.in_harbour() && cues.state.name().eq_ignore_ascii_case(arg);
                if fires {
                    self.seen = cues.state;
                }
                fires
            }
            "UboatState" => {
                // A graph without surfaced-shake states takes it as being hunted.
                let stand_in = cues.state == BoatState::ReadyForShakeSurface
                    && self.surface_shake == Some(false)
                    && arg.eq_ignore_ascii_case("Prey");
                let fires = cues.state.name().eq_ignore_ascii_case(arg) || stand_in;
                if fires && cues.state != self.seen {
                    self.seen = cues.state;
                    true
                } else {
                    false
                }
            }
            "OnCollision" => cues.collision,
            "OnHitGreaterThan" | "HitPointsLostGreaterThan" => {
                let n = arg.parse::<f32>().unwrap_or(0.0);
                cues.shock.is_some_and(|s| s > n)
            }
            "IsTalking" => cues.speaking(station).is_some(),
            "IsNotTalking" => cues.speaking(station).is_none(),
            "HasExtMsg" => cues.speaking(station).is_some_and(|s| s.started),
            // A contact being watched: every man of the bridge watch turns to it
            // (`RotateToTarget`), and turns to it again after each hold of his graph while
            // it is watched (*our reading*: a condition, not an event). The argument picks
            // its kind: `0` a ship (the watch officer's `…_Target_Sea`), `1` an aircraft
            // (`…_Target_Air`); none: any.
            "IsContactTarget" => {
                let hit = match (cues.watched, self.watch) {
                    (Some(s), Some(_)) => match arg.trim() {
                        "0" => !s.air,
                        "1" => s.air,
                        _ => true,
                    },
                    _ => false,
                };
                if hit {
                    self.contact = cues.watched.map(|s| s.bearing);
                }
                hit
            }
            "IsWatchActive" => self.watch_active(),
            "IsWatchNotActive" => !self.watch_active(),
            "IsAtMargin" => self.at_margin(),
            // Timers, flooding, hull integrity and damage of single parts belong to the
            // rooms' effect graphs, which run in their own runner over the boat's damage
            // ([`RoomCue`], `opensh_present::room_effects`); no figure's graph asks them.
            _ => false,
        }
    }

    /// Runs the branch's actions (face sets, sweep); returns its clips.
    pub(super) fn act(&mut self, b: &GraphBranch, out: &mut GraphOutput) {
        let mut first = true;
        for a in &b.actions {
            match a.command.as_str() {
                "FacialChangeSet" => self.expression = a.arg().to_string(),
                "LipsChangeSet" => self.lips = a.arg().to_string(),
                "StartRotate" => {
                    let rate = a
                        .arg()
                        .split(',')
                        .next()
                        .and_then(|v| v.trim().parse::<f32>().ok())
                        .unwrap_or(0.0);
                    // A speed of 0 keeps the one he has; any turn left is dropped.
                    if rate > 0.0 {
                        self.scan_rate = rate;
                    }
                    self.sweep = Sweep::Sweep(self.scan_rate);
                }
                "StopRotate" => self.sweep = Sweep::Hold,
                // To face the contact, wherever it is (his sector does not limit the
                // turn).
                "RotateToTarget" => {
                    self.sweep = match (self.contact, self.watch) {
                        (Some(b), Some(_)) => Sweep::Target(b),
                        _ => Sweep::Hold,
                    }
                }
                "RotateToRest" => self.sweep = Sweep::Rest,
                // `CrtCamera`: the eyes look at the viewer again; no target: ahead.
                "EyeballSetTarget" => {
                    self.attention.target = crate::crew::eyes::EyeTarget::of_arg(a.arg());
                }
                "PlayPhrase" if !a.arg().is_empty() => out.phrases.push(a.arg().to_string()),
                // The clip stops where it stands (its further arguments are not read).
                "StopAnim" if !a.arg().is_empty() => out.stops.push(a.arg().to_string()),
                "PlayAnim" | "PlayAnimIntr" => {
                    if a.command == "PlayAnimIntr" && first {
                        out.interrupt = true;
                        out.clips.clear();
                    }
                    first = false;
                    if !a.arg().is_empty() {
                        out.clips.push(a.arg().to_string());
                    }
                }
                _ => {}
            }
        }
    }

    /// One update: follows the watched contact (or, once it is lost, leaves the target
    /// states for the graph's resume state), checks the current state's event branches (an
    /// event may interrupt the clip playing), and when `idle` (the queued clips have played)
    /// its polled branches, following branches without clips until one queues clips or
    /// `MAX_STEPS`.
    pub fn update(
        &mut self,
        graph: &StateGraph,
        cues: &CrewCues,
        station: super::super::Station,
        idle: bool,
    ) -> GraphOutput {
        let mut out = GraphOutput::default();
        let mut idle = idle;
        if self.surface_shake.is_none() {
            self.surface_shake = Some(graph.states.iter().any(|s| {
                s.branches.iter().any(|b| {
                    b.condition_name() == "UboatState"
                        && b.condition_arg()
                            .eq_ignore_ascii_case("ReadyForShakeSurface")
                })
            }));
        }
        if matches!(self.sweep, Sweep::Target(_)) {
            match (cues.watched.map(|s| s.bearing), self.watch) {
                (Some(b), Some(_)) => {
                    self.contact = Some(b);
                    self.sweep = Sweep::Target(b);
                }
                _ => {
                    self.contact = None;
                    if self.resume(graph) {
                        out.interrupt = true;
                        idle = true;
                    } else if self.scan_rate > 0.0 {
                        self.sweep = Sweep::Sweep(self.scan_rate);
                    } else {
                        self.sweep = Sweep::Rest;
                    }
                }
            }
        }
        for _ in 0..MAX_STEPS {
            let Some(state) = graph.states.get(self.state) else {
                self.state = 0;
                return out;
            };
            let mut taken = None;
            for b in &state.branches {
                let event = b.kind != KIND_POLL;
                if !event && !idle {
                    continue;
                }
                if self.holds(b, cues, station) {
                    taken = Some(b);
                    break;
                }
            }
            let Some(b) = taken else { return out };
            let before = out.clips.len();
            let was_interrupt = out.interrupt;
            self.act(b, &mut out);
            let from = self.state;
            self.state = graph.state_index(b.to).unwrap_or(0);
            if out.clips.len() > before || (out.interrupt && !was_interrupt) {
                return out;
            }
            // No clip: a waiting state that loops on itself waits for the next update.
            if self.state == from {
                return out;
            }
            idle = true;
        }
        out
    }

    /// One graph step under [`CrewCues::quick`] (the time compression above the data's
    /// `CharacterAnim`): one [`Self::update`], whose clips, interrupt and voice lines the
    /// caller drops: they count as done at once, so the next step asks the polled
    /// branches. `played`: the clip on show has played (it runs to its end and holds; the
    /// graph waits for it as at any speed). One step a tick at most (*ours*): a graph whose
    /// states wait on their clips' ends moves one branch a tick, a random walk by the
    /// figure's seed, never round its loop without end. Returns what was skipped.
    pub fn quick_update(
        &mut self,
        graph: &StateGraph,
        cues: &CrewCues,
        station: super::super::Station,
        played: bool,
    ) -> GraphOutput {
        let out = self.update(graph, cues, station, played || self.skipped);
        if out.interrupt || !out.clips.is_empty() {
            self.skipped = true;
        }
        out
    }

    /// The watched contact is lost: moves from a target state (`…_Target…`) to the state
    /// its graph resumes scanning from (`…_Resume_Looking…`, which turns back and
    /// `StartRotate`s; *our reading*). False when the graph has none.
    pub(super) fn resume(&mut self, graph: &StateGraph) -> bool {
        let is_resume = |to: i32| {
            graph
                .state_index(to)
                .filter(|&i| graph.states[i].name.contains("Resume"))
        };
        let Some(state) = graph.states.get(self.state) else {
            return false;
        };
        // Already there, its clip queued behind the hold clips: run it now.
        if state.name.contains("Resume") {
            return true;
        }
        // `Stalker_Target` → `Stalker_Resume_Looking`, `…_Target_Sea` → `…_Resume_Looking_Sea`.
        if !state.name.contains("Target") {
            return false;
        }
        match state.branches.iter().find_map(|b| is_resume(b.to)) {
            Some(i) => {
                self.state = i;
                true
            }
            None => false,
        }
    }
}

/// Seconds between two steps of a prop's graph while it waits with nothing playing: the
/// simulation's fixed step (20 Hz). The orders of an update take effect at the step at or
/// before their time.
pub const PROP_STEP: f64 = 0.05;

/// Clip changes and idle steps a prop takes at most in one update (*ours*: past it a prop
/// behind the game's time, a clip looping through a long time jump, carries on from the
/// update's time).
pub const PROP_MAX_STEPS: usize = 4096;

/// The clip on a prop ([`PropRunner::current`]).
#[derive(Debug, Clone, PartialEq)]
pub struct PropClip {
    /// The clip's name.
    pub name: String,
    /// Game time it started (s).
    pub start: f64,
    /// Its length (s).
    pub length: f64,
    /// Seconds into it where `StopAnim` stopped it; `None`: it plays, or holds its end.
    pub stopped: Option<f64>,
    /// It played out and the graph took its next step: it holds its end.
    done: bool,
}

impl PropClip {
    /// Seconds into the clip at game time `time`: where it stopped, else the time since it
    /// started, held at its end.
    pub fn at(&self, time: f64) -> f64 {
        self.stopped
            .unwrap_or_else(|| (time - self.start).clamp(0.0, self.length))
    }

    /// Still running (not stopped, not played out).
    fn running(&self) -> bool {
        self.stopped.is_none() && !self.done
    }

    /// Game time it ends.
    fn end(&self) -> f64 {
        self.start + self.length
    }
}

/// One prop's graph: a model node with a state graph that is not a crew station (the
/// rooms' telegraph handles, the gramophone, the sound man's periscope well, the trim
/// handle; `crate::fittings::PropRig`). It plays its graph from the cue stream: the
/// orders and states the crew's stations get, plus the gramophone's play and stop. Each
/// update takes the cues at their time: clips that ran out in between hand over to the
/// next one queued, or the graph takes its polled branches at the clip's end; with nothing
/// playing it is polled on every [`PROP_STEP`]. The prop then shows the clip on it
/// ([`PropRunner::current`]): playing, held at its end, or held where `StopAnim` stopped
/// it. An order its graph names that comes while a clip plays and no branch takes is kept
/// (the newest of its group) and offered again when the clip ends, so a handle never stays
/// on a step the orders have left (*ours*). A function of the cue stream and its times
/// only.
#[derive(Debug, Clone)]
pub struct PropRunner {
    runner: GraphRunner,
    seed: u64,
    /// Orders the graph names that came while a clip played and no branch took, the newest
    /// of each group: offered again when the clip ends.
    pending: Vec<CrewOrder>,
    /// Clips queued after the current one.
    queue: VecDeque<String>,
    /// The clip on the prop.
    current: Option<PropClip>,
    /// The clip the current one took over from and the seconds into it then (where the
    /// current clip's tracks that start from the node's pose start).
    from: Option<(String, f64)>,
    /// The game time reached (on the [`PROP_STEP`] lattice once started).
    time: f64,
    started: bool,
}

impl PropRunner {
    /// A prop at its graph's start state (its stored pose), `seed` for its random draws.
    pub fn new(seed: u64) -> Self {
        PropRunner {
            runner: GraphRunner::new(seed),
            seed,
            pending: Vec::new(),
            queue: VecDeque::new(),
            current: None,
            from: None,
            time: 0.0,
            started: false,
        }
    }

    /// The clip on the prop, if one has played.
    pub fn current(&self) -> Option<&PropClip> {
        self.current.as_ref()
    }

    /// The clip the current one took over from, and the seconds into it then.
    pub fn from(&self) -> Option<(&str, f64)> {
        self.from.as_ref().map(|(n, t)| (n.as_str(), *t))
    }

    /// The graph's state now (index into its states).
    pub fn state(&self) -> usize {
        self.runner.state
    }

    /// Takes the cues of game time `time` (one update's orders, the boat's state now);
    /// `length` gives a clip's length, `None` for a clip the prop cannot play (it is left
    /// out). A time before the last one starts the prop again from its graph's start.
    pub fn record(
        &mut self,
        graph: &StateGraph,
        time: f64,
        cues: &CrewCues,
        length: impl Fn(&str) -> Option<f64>,
    ) {
        if !time.is_finite() {
            return;
        }
        let t = (time / PROP_STEP + 1e-6).floor() * PROP_STEP;
        if self.started && t < self.time - 1e-9 {
            *self = PropRunner::new(self.seed);
        }
        // A prop never speaks: the talk conditions see nobody.
        let states = CrewCues {
            orders: Vec::new(),
            shock: None,
            collision: false,
            outcome: None,
            speaking: Vec::new(),
            ..cues.clone()
        };
        if !self.started {
            self.started = true;
            self.time = t;
            let out = self.runner.update(graph, &states, PROP_STATION, true);
            self.apply(out, t, &length);
        }
        self.play_to(graph, &states, t, &length);
        let events = !cues.orders.is_empty()
            || cues.shock.is_some()
            || cues.collision
            || cues.outcome.is_some();
        if events {
            let ev = CrewCues {
                speaking: Vec::new(),
                ..cues.clone()
            };
            // The polls of this step ran in `play_to`: only the event branches here (and
            // whatever follows them without a clip).
            let busy = self
                .current
                .as_ref()
                .is_some_and(|c| c.running() && c.end() > t);
            let before = self.runner.state;
            let out = self.runner.update(graph, &ev, PROP_STATION, false);
            let taken = out != GraphOutput::default() || self.runner.state != before;
            self.apply(out, t, &length);
            if busy && !taken {
                self.keep(graph, &cues.orders);
            }
        }
        self.time = t;
    }

    /// Keeps the orders of `orders` that `graph` names (an `Order…` branch on the order or
    /// its group), each replacing a kept order of its group.
    fn keep(&mut self, graph: &StateGraph, orders: &[CrewOrder]) {
        for o in orders {
            let named = graph.states.iter().flat_map(|s| &s.branches).any(|b| {
                let arg = b.condition_arg();
                match b.condition_name() {
                    "Order" => {
                        o.name.eq_ignore_ascii_case(arg) || o.group.eq_ignore_ascii_case(arg)
                    }
                    "OrderPositiveVal" | "OrderNegativeVal" => o.name.eq_ignore_ascii_case(arg),
                    _ => false,
                }
            });
            if named {
                self.pending.retain(|p| p.group != o.group);
                self.pending.push(o.clone());
            }
        }
    }

    /// Offers the kept orders ([`Self::keep`]) to the graph at game time `at` as one
    /// update's events, once: whatever no branch takes now is dropped.
    fn offer_pending(
        &mut self,
        graph: &StateGraph,
        states: &CrewCues,
        at: f64,
        length: &impl Fn(&str) -> Option<f64>,
    ) {
        if self.pending.is_empty() {
            return;
        }
        let ev = CrewCues {
            orders: std::mem::take(&mut self.pending),
            ..states.clone()
        };
        let out = self.runner.update(graph, &ev, PROP_STATION, false);
        self.apply(out, at, length);
    }

    /// Plays on to `t`: a clip that ran out hands over to the next queued, or the graph
    /// takes its polled branches at its end; with nothing playing the graph is polled on
    /// each step up to `t`.
    fn play_to(
        &mut self,
        graph: &StateGraph,
        states: &CrewCues,
        t: f64,
        length: &impl Fn(&str) -> Option<f64>,
    ) {
        for _ in 0..PROP_MAX_STEPS {
            match self
                .current
                .as_ref()
                .filter(|c| c.running())
                .map(PropClip::end)
            {
                Some(end) if end > t => return,
                Some(end) => {
                    self.time = self.time.max(end);
                    if let Some(c) = self.current.as_mut() {
                        c.done = true;
                    }
                    if let Some(next) = self.queue.pop_front() {
                        self.start(next, end, length);
                        continue;
                    }
                    let out = self.runner.update(graph, states, PROP_STATION, true);
                    self.apply(out, end, length);
                    // An order that came while the clip played (`Self::keep`).
                    self.offer_pending(graph, states, end, length);
                }
                None => {
                    let next = ((self.time / PROP_STEP + 1e-6).floor() + 1.0) * PROP_STEP;
                    if next > t + 1e-9 {
                        return;
                    }
                    self.time = next;
                    let before = self.runner.state;
                    let out = self.runner.update(graph, states, PROP_STATION, true);
                    let quiet = out == GraphOutput::default() && self.runner.state == before;
                    self.apply(out, next, length);
                    // A wait that draws nothing stays as it is: skip to `t`.
                    if quiet && !draws(graph, self.runner.state) {
                        self.time = t;
                        return;
                    }
                }
            }
        }
        // Still behind after the cap: a running clip restarts at `t`.
        if let Some(c) = self.current.as_mut().filter(|c| c.running() && c.end() < t) {
            c.start = t;
        }
        self.time = self.time.max(t);
    }

    /// Carries out a graph step's output at game time `at`: stops, queued clips, and the
    /// next clip when none runs (or the step interrupts).
    fn apply(&mut self, out: GraphOutput, at: f64, length: &impl Fn(&str) -> Option<f64>) {
        for s in &out.stops {
            if let Some(c) = self
                .current
                .as_mut()
                .filter(|c| c.running() && c.name.eq_ignore_ascii_case(s))
            {
                c.stopped = Some(c.at(at));
            }
            self.queue.retain(|q| !q.eq_ignore_ascii_case(s));
        }
        if out.interrupt {
            self.queue.clear();
        }
        self.queue
            .extend(out.clips.into_iter().filter(|c| length(c).is_some()));
        let running = self
            .current
            .as_ref()
            .is_some_and(|c| c.running() && c.end() > at);
        if (!running || out.interrupt)
            && let Some(next) = self.queue.pop_front()
        {
            self.start(next, at, length);
        }
    }

    /// Starts clip `name` at game time `at`. A clip shorter than a step (a single pose)
    /// lasts one step, so a graph looping it waits a step between its plays.
    fn start(&mut self, name: String, at: f64, length: &impl Fn(&str) -> Option<f64>) {
        self.from = self.current.as_ref().map(|c| (c.name.clone(), c.at(at)));
        let length = length(&name).unwrap_or(0.0).max(PROP_STEP);
        self.current = Some(PropClip {
            name,
            start: at,
            length,
            stopped: None,
            done: false,
        });
    }
}

/// The station a prop's graph is run as: none of its conditions asks one (the talk
/// conditions see no speaker, [`PropRunner::record`]).
const PROP_STATION: super::super::Station = super::super::Station::Pump;

/// Whether state `state`'s polled branches draw at random (a wait that may change on its
/// own).
fn draws(graph: &StateGraph, state: usize) -> bool {
    graph.states.get(state).is_some_and(|s| {
        s.branches
            .iter()
            .any(|b| b.kind == KIND_POLL && b.condition_name() == "random")
    })
}

/// What a room's effect graph asks (the `StateMachineWrapper` graphs of a room's `.sim`:
/// `GraphAburi`, `GraphFl_01`..`03`, `GraphHitPointsAll`, `GraphLight_Dial`, …): the cue
/// sources of the rooms' damage reactions, read from a branch's condition. The game
/// answers them from the boat's damage (`opensh_present::room_effects`).
#[derive(Debug, Clone, PartialEq)]
pub enum RoomCue {
    /// `true`: always.
    Always,
    /// `HasDamageOn <part>`: the named compartment, equipment or system is damaged.
    HasDamageOn(String),
    /// `NoDamageOn <part>`: it is not.
    NoDamageOn(String),
    /// `HasFloodIn <compartment>`: water stands in the named compartment.
    HasFloodIn(String),
    /// `NoFloodIn <compartment>`: no water stands in it (the room's water, never its
    /// damage).
    NoFloodIn(String),
    /// `HasFlood`: water stands in any compartment.
    HasFlood,
    /// `NoFlood`: no water stands anywhere.
    NoFlood,
    /// `HullIntegrity <p>`: the hull's hit points left are at most `p` % of its full
    /// hit points (an empty argument: 0).
    HullIntegrity(f64),
    /// `HitPointsLostGreaterThan <n>`: the hull lost more than `n` hit points since the
    /// previous tick.
    HitPointsLostGreaterThan(f64),
    /// `OnHitGreaterThan <n>`: the strongest hit since the previous tick took more than
    /// `n` hull hit points.
    OnHitGreaterThan(f64),
    /// `OnCollision`: the boat struck a hull or ran hard aground since the previous tick.
    OnCollision,
    /// `TimerElapsed <name>`: the graph's timer of that name ran out (it is cleared).
    TimerElapsed(String),
    /// `random <p>`: true with chance `p` each time it is asked.
    Random(f64),
    /// Anything else (never holds).
    Other(String),
}

impl RoomCue {
    /// The cue a branch's condition asks.
    pub fn of(b: &GraphBranch) -> RoomCue {
        let arg = b.condition_arg().trim();
        let num = || arg.parse::<f64>().unwrap_or(0.0);
        match b.condition_name() {
            "true" => RoomCue::Always,
            "HasDamageOn" => RoomCue::HasDamageOn(arg.to_string()),
            "NoDamageOn" => RoomCue::NoDamageOn(arg.to_string()),
            "HasFloodIn" => RoomCue::HasFloodIn(arg.to_string()),
            "NoFloodIn" => RoomCue::NoFloodIn(arg.to_string()),
            "HasFlood" => RoomCue::HasFlood,
            "NoFlood" => RoomCue::NoFlood,
            "HullIntegrity" => RoomCue::HullIntegrity(num()),
            "HitPointsLostGreaterThan" => RoomCue::HitPointsLostGreaterThan(num()),
            "OnHitGreaterThan" => RoomCue::OnHitGreaterThan(num()),
            "OnCollision" => RoomCue::OnCollision,
            "TimerElapsed" => RoomCue::TimerElapsed(arg.to_string()),
            "random" => RoomCue::Random(num()),
            other => RoomCue::Other(other.to_string()),
        }
    }
}

/// What a room's effect graph does when a branch is taken (its actions).
#[derive(Debug, Clone, PartialEq)]
pub enum RoomCommand {
    /// `StartEffect <$Gen…>`: start a generator of the room.
    StartEffect(String),
    /// `StopEffect <$Gen…>`: stop it.
    StopEffect(String),
    /// `StopAllEffects`: stop every generator the graph started (no graph of the three
    /// sets uses it; *our reading* of the name).
    StopAll,
    /// `StartTimer <name>,<seconds>`: (re)start the graph's timer of that name.
    StartTimer(String, f64),
    /// `PlayLightEffect`: play a lamp flicker pattern of the room's light, unless one plays.
    PlayLightEffect,
    /// `PlayRandomEffects <n0>,<n1>,…`: play `n_i` generators drawn from the room's
    /// effect category `i` (`InteriorEffectsManager.Categories`).
    PlayRandomEffects(Vec<u32>),
    /// Anything else (ignored).
    Other(String),
}

impl RoomCommand {
    /// The command of a branch's action.
    pub fn of(a: &GraphAction) -> RoomCommand {
        let arg = a.arg().trim();
        match a.command.as_str() {
            "StartEffect" => RoomCommand::StartEffect(arg.to_string()),
            "StopEffect" => RoomCommand::StopEffect(arg.to_string()),
            "StopAllEffects" | "StopAll" => RoomCommand::StopAll,
            "StartTimer" => {
                let mut parts = arg.split(',');
                let name = parts.next().unwrap_or("").trim().to_string();
                let seconds = parts
                    .next()
                    .and_then(|s| s.trim().parse::<f64>().ok())
                    .unwrap_or(0.0);
                RoomCommand::StartTimer(name, seconds)
            }
            "PlayLightEffect" => RoomCommand::PlayLightEffect,
            "PlayRandomEffects" => RoomCommand::PlayRandomEffects(
                arg.split(',')
                    .filter_map(|s| s.trim().parse::<u32>().ok())
                    .collect(),
            ),
            other => RoomCommand::Other(other.to_string()),
        }
    }
}

#[cfg(test)]
mod room_cue_tests {
    use super::*;

    fn branch(cond: &[&str], actions: &[(&str, &str)]) -> GraphBranch {
        GraphBranch {
            to: 1,
            kind: KIND_POLL,
            condition: cond.iter().map(|s| s.to_string()).collect(),
            actions: actions
                .iter()
                .map(|(c, a)| GraphAction {
                    command: c.to_string(),
                    args: vec![a.to_string()],
                })
                .collect(),
        }
    }

    /// The rooms' conditions and actions read from a branch as the graphs write them.
    #[test]
    fn room_cues_and_commands_read_from_branches() {
        let cue = |c: &[&str]| RoomCue::of(&branch(c, &[]));
        assert_eq!(cue(&["true"]), RoomCue::Always);
        assert_eq!(
            cue(&["HasDamageOn", "Compressor"]),
            RoomCue::HasDamageOn("Compressor".into())
        );
        assert_eq!(
            cue(&["NoFloodIn", "Engines_Room"]),
            RoomCue::NoFloodIn("Engines_Room".into())
        );
        assert_eq!(cue(&["HasFlood"]), RoomCue::HasFlood);
        assert_eq!(cue(&["HullIntegrity", "90"]), RoomCue::HullIntegrity(90.0));
        // The last threshold has no argument: 0.
        assert_eq!(cue(&["HullIntegrity"]), RoomCue::HullIntegrity(0.0));
        assert_eq!(
            cue(&["HitPointsLostGreaterThan", "1"]),
            RoomCue::HitPointsLostGreaterThan(1.0)
        );
        assert_eq!(cue(&["OnCollision"]), RoomCue::OnCollision);
        assert_eq!(
            cue(&["TimerElapsed", "Fl_03"]),
            RoomCue::TimerElapsed("Fl_03".into())
        );
        let b = branch(
            &["true"],
            &[
                ("StartTimer", "Multiple,5"),
                ("StartEffect", "$Gen_Aburi"),
                ("StopEffect", "$Gen_Aburi"),
                ("PlayLightEffect", ""),
                ("PlayRandomEffects", "1,1"),
                ("PlayAnim", "x"),
            ],
        );
        let commands: Vec<RoomCommand> = b.actions.iter().map(RoomCommand::of).collect();
        assert_eq!(
            commands,
            vec![
                RoomCommand::StartTimer("Multiple".into(), 5.0),
                RoomCommand::StartEffect("$Gen_Aburi".into()),
                RoomCommand::StopEffect("$Gen_Aburi".into()),
                RoomCommand::PlayLightEffect,
                RoomCommand::PlayRandomEffects(vec![1, 1]),
                RoomCommand::Other("PlayAnim".into()),
            ]
        );
    }
}

#[cfg(test)]
mod prop_tests {
    use super::*;

    fn branch(to: i32, kind: i32, cond: &[&str], actions: &[(&str, &str)]) -> GraphBranch {
        GraphBranch {
            to,
            kind,
            condition: cond.iter().map(|s| s.to_string()).collect(),
            actions: actions
                .iter()
                .map(|(c, a)| GraphAction {
                    command: c.to_string(),
                    args: vec![a.to_string()],
                })
                .collect(),
        }
    }

    fn state(id: i32, name: &str, branches: Vec<GraphBranch>) -> GraphState {
        GraphState {
            id,
            name: name.into(),
            branches,
        }
    }

    /// The packs' telegraph-handle shape: from idle each telegraph order plays its
    /// handle clip and goes back through the start state; `All_stop` has no branch.
    fn telegraph() -> StateGraph {
        let orders = [
            ("Ahead_flank", "EOT_5"),
            ("Ahead_full", "EOT_4"),
            ("Back_slow", "EOT_B1"),
            ("Back_standard", "EOT_B2"),
        ];
        let mut idle: Vec<GraphBranch> = orders
            .iter()
            .enumerate()
            .map(|(i, (o, _))| branch(2 + i as i32, KIND_EVENT, &["Order", o], &[]))
            .collect();
        idle.push(branch(1, KIND_POLL, &["true"], &[]));
        let mut states = vec![
            state(0, "Start", vec![branch(1, KIND_POLL, &["true"], &[])]),
            state(1, "Idle", idle),
        ];
        for (i, (o, clip)) in orders.iter().enumerate() {
            states.push(state(
                2 + i as i32,
                o,
                vec![branch(0, KIND_POLL, &["true"], &[("PlayAnim", clip)])],
            ));
        }
        StateGraph {
            name: "eot".into(),
            states,
        }
    }

    /// The packs' gramophone shape: the record turns in a loop while it plays and stops
    /// where it stands (`StopAnim`) on the stop.
    fn gramophone() -> StateGraph {
        StateGraph {
            name: "gramm".into(),
            states: vec![
                state(0, "Start", vec![branch(1, KIND_POLL, &["true"], &[])]),
                state(
                    1,
                    "Idle",
                    vec![
                        branch(2, KIND_EVENT, &["Order", "Gramophone_play"], &[]),
                        branch(1, KIND_POLL, &["true"], &[]),
                    ],
                ),
                state(
                    2,
                    "PlayRecord",
                    vec![
                        branch(3, KIND_EVENT, &["Order", "Gramophone_stop"], &[]),
                        branch(2, KIND_POLL, &["true"], &[("PlayAnim", "rotate_record")]),
                    ],
                ),
                state(
                    3,
                    "StopRecord",
                    vec![branch(
                        1,
                        KIND_POLL,
                        &["true"],
                        &[("StopAnim", "rotate_record")],
                    )],
                ),
            ],
        }
    }

    fn length(name: &str) -> Option<f64> {
        match name {
            "rotate_record" => Some(2.0),
            n if n.starts_with("EOT_") => Some(1.5),
            _ => None,
        }
    }

    fn order(name: &str) -> CrewCues {
        CrewCues {
            orders: vec![CrewOrder {
                name: name.into(),
                group: "AnyManeuver",
                value: None,
            }],
            ..CrewCues::default()
        }
    }

    /// Steps `r` through `script` (game time, order) with quiet updates every `dt`
    /// between them, up to `until`.
    fn run(g: &StateGraph, r: &mut PropRunner, script: &[(f64, &str)], dt: f64, until: f64) {
        let mut next = 0;
        for k in 0..=(until / dt).round() as usize {
            let t = k as f64 * dt;
            let cues = match script.get(next) {
                Some((at, o)) if *at <= t => {
                    next += 1;
                    order(o)
                }
                _ => CrewCues::default(),
            };
            r.record(g, t, &cues, length);
        }
    }

    #[test]
    fn stop_anim_is_an_action_the_runner_reports() {
        let g = gramophone();
        let mut r = GraphRunner::new(1);
        r.state = 3;
        let out = r.update(&g, &CrewCues::default(), PROP_STATION, true);
        assert_eq!(out.stops, ["rotate_record"]);
        assert!(out.clips.is_empty());
        assert_eq!(r.state, 1);
    }

    /// Ahead flank, then stop, then the second astern step: the handle plays EOT_5 and
    /// holds its end through the stop (no branch for it), then plays EOT_B2 from there.
    #[test]
    fn telegraph_orders_pose_the_handle_clips() {
        let g = telegraph();
        let mut r = PropRunner::new(1);
        let script = [(1.0, "Ahead_flank"), (5.0, "All_stop"), (6.0, "Back_slow")];
        run(&g, &mut r, &script[..2], 0.1, 5.5);
        let c = r.current().expect("a clip");
        assert_eq!(c.name, "EOT_5");
        assert!((c.at(5.5) - 1.5).abs() < 1e-9, "held at its end");
        // Astern, two steps from stop: back slow, then back standard.
        let script = [(6.0, "Back_slow"), (9.0, "Back_standard")];
        let mut t = 5.6;
        for (at, o) in script {
            while t < at {
                r.record(&g, t, &CrewCues::default(), length);
                t += 0.1;
            }
            r.record(&g, at, &order(o), length);
        }
        let c = r.current().expect("a clip");
        assert_eq!(c.name, "EOT_B2");
        assert!((c.start - 9.0).abs() < 1e-9);
        assert_eq!(r.from(), Some(("EOT_B1", 1.5)));
        r.record(&g, 20.0, &CrewCues::default(), length);
        let c = r.current().expect("a clip");
        assert_eq!(c.name, "EOT_B2");
        assert!((c.at(20.0) - 1.5).abs() < 1e-9);
        assert_eq!(r.state(), 1, "back in idle, waiting for the next order");
    }

    /// The record turns in a loop while it plays and stops where it stands on the stop.
    #[test]
    fn stop_anim_holds_the_clip_where_it_stands() {
        let g = gramophone();
        let mut r = PropRunner::new(1);
        run(
            &g,
            &mut r,
            &[(1.0, "Gramophone_play"), (6.0, "Gramophone_stop")],
            0.05,
            8.0,
        );
        let c = r.current().expect("the record");
        assert_eq!(c.name, "rotate_record");
        // Started at 1.0, looped at 3.0 and 5.0: stopped 1 s into the third turn.
        assert!((c.start - 5.0).abs() < 1e-6, "{c:?}");
        let stopped = c.stopped.expect("stopped");
        assert!((stopped - 1.0).abs() < 1e-6, "{stopped}");
        assert!((c.at(100.0) - stopped).abs() < 1e-12);
        assert_eq!(r.state(), 1);
    }

    /// The same cues at the same times give the same prop, however often it is updated
    /// in between.
    #[test]
    fn a_prop_follows_the_cue_stream_not_the_frames() {
        let g = gramophone();
        let script = [(1.0, "Gramophone_play"), (7.3, "Gramophone_stop")];
        let mut a = PropRunner::new(3);
        let mut b = PropRunner::new(3);
        run(&g, &mut a, &script, 0.05, 9.0);
        run(&g, &mut b, &script, 0.1, 9.0);
        let (ca, cb) = (a.current().unwrap(), b.current().unwrap());
        assert_eq!(ca.start, cb.start);
        assert_eq!(ca.stopped, cb.stopped);
        // A time before the last starts it again from its graph's start.
        a.record(&g, 0.5, &CrewCues::default(), length);
        assert!(a.current().is_none());
    }
}
