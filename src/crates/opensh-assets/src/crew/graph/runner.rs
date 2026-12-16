//! The graph interpreter: what a figure's state graph asks for, from what happens on the boat.

use super::*;

/// What a figure's graph wants after an update.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct GraphOutput {
    /// Clips to play now, interrupting the current one (a cross-fade).
    pub interrupt: bool,
    /// Clips queued (after an interrupt: replacing the queue).
    pub clips: Vec<String>,
    /// Voice lines the branches said (`PlayPhrase <file stem>`).
    pub phrases: Vec<String>,
}

/// Look-at and sweep commands of the bridge watch (`StartRotate`, `StopRotate`,
/// `RotateToRest`, `RotateToTarget`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum Sweep {
    /// Not turning (the figure holds its heading).
    #[default]
    Hold,
    /// Sweeping at the given rate (the first `StartRotate` argument; degrees per second,
    /// *Likely*).
    Sweep(f32),
    /// Turning back to the socket's heading.
    Rest,
    /// Turning to the watched contact (`RotateToTarget`): the turn from the man's rest
    /// heading that faces it as far as his sector allows ([`Watch::turn_to`]; radians,
    /// clockwise).
    Target(f32),
}

/// The part of the horizon a bridge figure watches (`IsContactTarget`, `RotateToTarget`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Watch {
    /// Bearing the man faces at rest, relative to the bow (radians, clockwise).
    pub centre: f32,
    /// How far he turns from it either way (radians): a contact outside turns him to the
    /// sector's edge.
    pub half: f32,
    /// Where his scanning sweep (`StartRotate`) is centred, as a turn from `centre`
    /// (radians, clockwise): 0 for a lookout (his sweep is about his rest heading); the
    /// watch officer looks out over his side of the bridge ([`Watch::outboard`]).
    pub scan: f32,
}

impl Watch {
    /// Whether a relative bearing (radians) lies in the sector.
    pub fn covers(&self, bearing: f32) -> bool {
        self.offset(bearing).abs() <= self.half
    }

    /// The way a figure on a socket with the rest transform `socket` (host model space,
    /// engine frame: bow −Z, starboard +X) faces at rest, as a bearing from the bow
    /// (radians, clockwise in `0..2π`). A figure faces its socket's −Y (up is −Z): the
    /// lookouts' binoculars lie that way in every idle clip (stock conning towers, read
    /// from the data).
    pub fn facing(socket: glam::Mat4) -> f32 {
        let d = socket.transform_vector3(glam::Vec3::NEG_Y);
        d.x.atan2(-d.z).rem_euclid(std::f32::consts::TAU)
    }

    /// The turn from a socket's rest heading (`facing`, a bearing from the bow) to the beam
    /// on the side of the centre line the socket stands (`x`: its position to starboard;
    /// radians, clockwise, in `-π..π`). The watch officer scans there: the lookouts all
    /// face outboard from their posts, while the officer's socket faces inboard, toward
    /// the UZO and the captain's place his clips turn to (stock type VIIC: socket to port
    /// facing starboard); the original's bridge view shows him at the port rail looking out
    /// to port with his binoculars (observed in the original stock game,
    /// `notes/content/presentation/interior-and-crew.md`, "Bridge watch"; *our reading*).
    pub fn outboard(facing: f32, x: f32) -> f32 {
        use std::f32::consts::{FRAC_PI_2, PI, TAU};
        let beam = if x < 0.0 { 3.0 * FRAC_PI_2 } else { FRAC_PI_2 };
        (beam - facing + PI).rem_euclid(TAU) - PI
    }

    /// The turn that faces a relative bearing as far as the sector allows (radians,
    /// clockwise from the rest heading).
    pub fn turn_to(&self, bearing: f32) -> f32 {
        self.offset(bearing).clamp(-self.half, self.half)
    }

    /// A relative bearing as seen from the socket's heading (radians, in `-π..π`).
    pub fn offset(&self, bearing: f32) -> f32 {
        use std::f32::consts::{PI, TAU};
        (bearing - self.centre + PI).rem_euclid(TAU) - PI
    }
}

/// Plays one figure's state graph: picks branches from the [`CrewCues`], queues their clips,
/// keeps the face sets and the bridge sweep.
#[derive(Debug, Clone)]
pub struct GraphRunner {
    /// Current state (index into the graph's states).
    pub state: usize,
    /// The last `UboatState` the figure reacted to (a `UboatState X` branch fires once when
    /// the boat's state becomes X).
    pub seen: BoatState,
    /// `FacialChangeSet`: the expression (`ExpressionNormal`, …).
    pub expression: String,
    /// `LipsChangeSet`: the mouth shapes (`SpeechNormal`, …).
    pub lips: String,
    /// The bridge sweep.
    pub sweep: Sweep,
    /// The sector a bridge figure watches (`IsContactTarget`); `None`: not a lookout.
    pub watch: Option<Watch>,
    /// The contact the figure reacted to last (relative bearing, radians).
    pub contact: Option<f32>,
    /// The last `StartRotate` rate (degrees per second), to scan again with when the
    /// watched contact is lost and the graph has no resume state.
    scan_rate: f32,
    /// The graph has its own surfaced-shake states (else `UboatState Prey` stands in for
    /// `ReadyForShakeSurface`); found on the first update.
    surface_shake: Option<bool>,
    /// Random state (xorshift; seeded per figure so runs are reproducible).
    rng: u64,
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
            contact: None,
            scan_rate: 0.0,
            surface_shake: None,
            rng: seed.wrapping_mul(opensh_core::rng::GOLDEN) | 1,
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
        )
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
            // `Camera on` / `off`: the player's eye on the man. The camera never feeds the
            // world (`instructions/code-conventions.md`): the eye is never on him.
            "Camera" => arg.eq_ignore_ascii_case("off"),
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
            // A contact being watched: every man of the bridge watch turns to it (each
            // within his sector, `RotateToTarget`; the observer's account, 2026-12-13), and
            // turns to it again after each hold of his graph while it is watched (*our
            // reading*: a condition, not an event). The argument picks its kind: `0` a
            // ship (the watch officer's `…_Target_Sea`), `1` an aircraft (`…_Target_Air`);
            // none: any.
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
            // Not modelled: `IsWatchActive`, timers, flooding and damage of single systems
            // (the rooms' effect graphs).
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
                    self.scan_rate = rate;
                    self.sweep = Sweep::Sweep(rate);
                }
                "StopRotate" => self.sweep = Sweep::Hold,
                "RotateToTarget" => {
                    self.sweep = match (self.contact, self.watch) {
                        (Some(b), Some(w)) => Sweep::Target(w.turn_to(b)),
                        _ => Sweep::Hold,
                    }
                }
                "RotateToRest" => self.sweep = Sweep::Rest,
                // The only target in the data is the player's eye (`CrtCamera`), which
                // never feeds the world: the eyes keep looking ahead.
                "EyeballSetTarget" => {}
                "PlayPhrase" if !a.arg().is_empty() => out.phrases.push(a.arg().to_string()),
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
    /// [`MAX_STEPS`].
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
                (Some(b), Some(w)) => {
                    self.contact = Some(b);
                    self.sweep = Sweep::Target(w.turn_to(b));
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
