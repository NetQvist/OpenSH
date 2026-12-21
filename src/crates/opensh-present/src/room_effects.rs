//! The rooms' damage reactions (`documentation/rendering/interiors.md`, "Damage
//! reactions"): each room's effect graphs and `$Gen` generators
//! (`opensh_assets::interior::RoomReactions`) compiled into a small rule set and run over
//! the boat's damage as the snapshots publish it.
//!
//! - **Inputs** ([`ReactionLog`], one per boat): per publish a [`BoatSample`] of the player's
//!   view (which compartments, equipment and systems are damaged, which compartments hold
//!   water, the hull's share of its hit points and its full hit points) and the jolts of
//!   the publish's events (a collision with another hull, a grounding that did damage),
//!   counted at most once per [`JOLT_REPEAT_S`].
//! - **Rules** ([`RoomEffects`], one per room): per graph a state and its timers; each tick
//!   the first branch of the state whose cue holds runs its actions and moves the graph on
//!   (`RoomCue`, `RoomCommand` of `opensh_assets::crew::graph`). Cues: damage on a named
//!   part, water in a named compartment or anywhere, the hull at or under p % of its hit
//!   points, hit points lost since the previous tick, a jolt, a timer run out. Actions:
//!   start and stop a generator, start a timer, play a lamp flicker pattern, play random
//!   generators per category.
//! - **Lattice**: the rules run on a fixed lattice of game time ([`REACTION_TICK`]) from the
//!   log, whether the room is drawn or not; a room loaded later replays the log. The
//!   result at a game time is the same either way. Draws (the flicker pattern, the random
//!   picks) come from the run's seed and the tick.
//!
//! Faithful to the intended rules, with no switch: a flood cue tests the compartment's
//! water (never its damage), and collisions, hard groundings and any flooding do start the
//! reactions. Each graph keeps its own timers and generators: a generator runs while any
//! graph (or a random pick) holds it, so one graph's stop never ends another's effect.

use std::sync::Arc;

use opensh_assets::crew::StateGraph;
use opensh_assets::crew::graph::{RoomCommand, RoomCue};
use opensh_assets::interior::{Interior, RoomReactions};
use opensh_core::rng::{GOLDEN, splitmix64};
use opensh_sim::snapshot::PlayerView;
use opensh_sim::{SimEvent, SimEventKind, UnitId};

/// The rules' lattice (seconds of game time): the crew's tick
/// (`opensh_assets::crew::CREW_TICK`), *ours*.
pub const REACTION_TICK: f64 = opensh_assets::crew::CREW_TICK;
/// Shortest time between two jolts the rooms react to (s): a collision or hard grounding
/// within it of the last counted one is not counted again (*ours*: a hull grinding along
/// another raises a collision every tick).
pub const JOLT_REPEAT_S: f64 = 3.0;
/// How long a generator a random pick starts plays (s; *ours*, the data's shortest burst
/// timers are 3 s).
pub const RANDOM_BURST_S: f64 = 3.0;
/// Most generators one `PlayRandomEffects` starts when the room's `TotalToPlay` is 0 (as in
/// every set): *reference*.
pub const DEFAULT_TOTAL_TO_PLAY: usize = 10;
/// Water share above which a compartment counts as flooded (*ours*: a trace left by the
/// pumps is no flood).
pub const FLOOD_MIN: f64 = 1e-3;

/// The first lattice tick at or after game time `t`.
fn tick_at_or_after(t: f64) -> u64 {
    ((t / REACTION_TICK) - 1e-6).ceil().max(0.0) as u64
}

/// The last lattice tick at or before game time `t`.
fn tick_at_or_before(t: f64) -> u64 {
    ((t / REACTION_TICK) + 1e-6).floor().max(0.0) as u64
}

/// The game time of lattice tick `k`.
fn time_of(k: u64) -> f64 {
    k as f64 * REACTION_TICK
}

/// Lattice ticks in `seconds` (rounded).
fn ticks_in(seconds: f64) -> i64 {
    if seconds.is_finite() {
        (seconds / REACTION_TICK).round() as i64
    } else {
        0
    }
}

/// The words of a part name, lower case, a plural `s` dropped: `Engines_Room` →
/// `engine room`, `DieselEngineRoom` → `diesel engine room`, `ForwardBatteries` →
/// `forward batterie`.
fn words(name: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut word = String::new();
    let mut prev_lower = false;
    for c in name.chars() {
        if !c.is_ascii_alphanumeric() {
            prev_lower = false;
            if !word.is_empty() {
                out.push(std::mem::take(&mut word));
            }
            continue;
        }
        if c.is_ascii_uppercase() && prev_lower && !word.is_empty() {
            out.push(std::mem::take(&mut word));
        }
        prev_lower = c.is_ascii_lowercase() || c.is_ascii_digit();
        word.push(c.to_ascii_lowercase());
    }
    if !word.is_empty() {
        out.push(word);
    }
    for w in &mut out {
        if w.len() > 3 && w.ends_with('s') {
            w.pop();
        }
    }
    out
}

/// Whether a graph's part name (`Command_Room`, `Engines_Room`, `Batteries`, `Compressor`)
/// names a part of the boat (`CommandRoom`, `DieselEngineRoom`, `ForwardBatteries`,
/// `Compressor`): every word of the graph's name is a word of the part's (*our reading*: the
/// graphs and the damage model name the parts differently; the engine rooms answer
/// `Engines_Room` together).
pub fn names_match(target: &str, part: &str) -> bool {
    let t = words(target);
    let p = words(part);
    !t.is_empty() && t.iter().all(|w| p.contains(w))
}

/// A part of the boat as the rooms' cues see it.
#[derive(Debug, Clone, PartialEq)]
pub struct PartSample {
    /// Its name in the damage model (a compartment's zone, an equipment's, a system's).
    pub name: String,
    /// Damaged (a compartment's structure, an equipment's or system's health below whole).
    pub damaged: bool,
    /// Water stands in it (compartments only; above [`FLOOD_MIN`]).
    pub flooded: bool,
}

/// The boat's damage as the rooms' cues see it, from a publish's [`PlayerView`].
#[derive(Debug, Clone, PartialEq)]
pub struct BoatSample {
    /// The compartments, equipment and systems.
    pub parts: Vec<PartSample>,
    /// The hull's share of its hit points left (0..1).
    pub hull: f64,
    /// The hull's full hit points.
    pub hull_hit_points: f64,
}

impl Default for BoatSample {
    /// A whole, dry boat without parts.
    fn default() -> Self {
        BoatSample {
            parts: Vec::new(),
            hull: 1.0,
            hull_hit_points: 0.0,
        }
    }
}

impl BoatSample {
    /// The sample of the player's view: its compartments (damage, water), the damage
    /// page's equipment and the systems (health), the hull's share
    /// (`BoatDamageView::hull`) and hit points.
    pub fn of(p: &PlayerView) -> Self {
        let mut parts: Vec<PartSample> = p
            .compartments
            .iter()
            .map(|c| PartSample {
                name: c.name.to_string(),
                damaged: c.damage > 0.0 || c.destroyed,
                flooded: c.flooding > FLOOD_MIN,
            })
            .collect();
        if let Some(d) = &p.damage {
            parts.extend(d.equipment.iter().map(|e| PartSample {
                name: e.name.clone(),
                damaged: e.health < 1.0,
                flooded: false,
            }));
        }
        parts.extend(p.systems.iter().map(|(s, health)| PartSample {
            name: format!("{s:?}"),
            damaged: *health < 1.0,
            flooded: false,
        }));
        BoatSample {
            parts,
            hull: p.damage.as_ref().map_or(1.0, |d| d.hull).clamp(0.0, 1.0),
            hull_hit_points: p.hull_hit_points.max(0.0),
        }
    }

    /// Whether a part the graph names is damaged.
    pub fn damaged(&self, target: &str) -> bool {
        self.parts
            .iter()
            .any(|p| p.damaged && names_match(target, &p.name))
    }

    /// Whether water stands in a compartment the graph names.
    pub fn flooded_in(&self, target: &str) -> bool {
        self.parts
            .iter()
            .any(|p| p.flooded && names_match(target, &p.name))
    }

    /// Whether water stands in any compartment.
    pub fn flooded(&self) -> bool {
        self.parts.iter().any(|p| p.flooded)
    }
}

/// The boat's damage over game time for the rooms' rules: the samples where they change
/// and the counted jolts, on the lattice. One per boat; every room reads it.
#[derive(Debug, Clone, Default)]
pub struct ReactionLog {
    /// The boat the log follows.
    unit: Option<UnitId>,
    /// The run's seed.
    seed: u64,
    /// `(first tick it holds for, sample)`, where the sample changes.
    samples: Vec<(u64, BoatSample)>,
    /// Ticks of the counted jolts, rising.
    jolts: Vec<u64>,
    /// Game time of the last counted jolt.
    last_jolt: Option<f64>,
    /// Game time of the last record.
    last_time: Option<f64>,
}

/// What a [`ReactionLog::record`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Recorded {
    /// The log started over (another boat or run, or time went back: a load): every room's
    /// rules start over too ([`RoomEffects::reset`]).
    pub reset: bool,
    /// A jolt was counted.
    pub jolt: bool,
}

impl ReactionLog {
    /// Whether the log follows a boat.
    pub fn active(&self) -> bool {
        self.unit.is_some()
    }

    /// The run's seed the rules draw from.
    pub fn seed(&self) -> u64 {
        self.seed
    }

    /// Takes in a publish of game time `time`: the player's view and the events since the
    /// previous publish (the boat's collisions and damaging groundings are its jolts).
    pub fn record(&mut self, time: f64, player: &PlayerView, events: &[SimEvent]) -> Recorded {
        let mut out = Recorded::default();
        if !time.is_finite() {
            return out;
        }
        if self.unit != Some(player.id)
            || self.seed != player.seed
            || self.last_time.is_some_and(|t| time < t)
        {
            *self = ReactionLog {
                unit: Some(player.id),
                seed: player.seed,
                ..ReactionLog::default()
            };
            out.reset = true;
        }
        let me = player.id;
        for e in events {
            let jolt = match e.kind {
                SimEventKind::Collision { a, b, .. } => a == me || b == me,
                SimEventKind::SeabedContact { unit, damaged, .. } => unit == me && damaged,
                _ => false,
            };
            if jolt {
                out.jolt |= self.jolt(e.tick.seconds().min(time));
            }
        }
        self.sample(time, BoatSample::of(player));
        out
    }

    /// Records the boat's damage at game time `time` (times rise).
    pub fn sample(&mut self, time: f64, sample: BoatSample) {
        if !time.is_finite() {
            return;
        }
        self.last_time = Some(self.last_time.map_or(time, |t| t.max(time)));
        let k = tick_at_or_after(time);
        if self.samples.last().is_some_and(|(at, _)| k < *at) {
            return;
        }
        match self.samples.last_mut() {
            Some((at, s)) if *at == k => *s = sample,
            Some((_, s)) if *s == sample => {}
            _ => self.samples.push((k, sample)),
        }
    }

    /// Records a jolt at game time `time`; counted (true) unless one was counted less than
    /// [`JOLT_REPEAT_S`] before.
    pub fn jolt(&mut self, time: f64) -> bool {
        if !time.is_finite()
            || self
                .last_jolt
                .is_some_and(|l| time - l < JOLT_REPEAT_S - 1e-9)
        {
            return false;
        }
        self.last_jolt = Some(time);
        let k = tick_at_or_after(time);
        if self.jolts.last() != Some(&k) {
            self.jolts.push(k);
        }
        true
    }

    /// The first tick the log covers.
    fn first(&self) -> Option<u64> {
        self.samples.first().map(|s| s.0)
    }

    /// The last tick the log covers.
    fn latest(&self) -> Option<u64> {
        self.last_time.map(tick_at_or_before)
    }

    /// The sample that holds at tick `k`.
    fn at(&self, k: u64) -> Option<&BoatSample> {
        let i = self.samples.partition_point(|s| s.0 <= k);
        i.checked_sub(1).map(|i| &self.samples[i].1)
    }

    /// Whether something changes at tick `k` (a new sample or a jolt).
    fn changes_at(&self, k: u64) -> bool {
        self.samples.binary_search_by_key(&k, |s| s.0).is_ok() || self.jolted_at(k)
    }

    /// Whether a jolt was counted at tick `k`.
    fn jolted_at(&self, k: u64) -> bool {
        self.jolts.binary_search(&k).is_ok()
    }

    /// The first tick after `k` where something changes.
    fn next_change_after(&self, k: u64) -> Option<u64> {
        let s = self.samples.partition_point(|s| s.0 <= k);
        let j = self.jolts.partition_point(|&t| t <= k);
        match (self.samples.get(s).map(|s| s.0), self.jolts.get(j).copied()) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        }
    }
}

/// An action of a compiled branch.
#[derive(Debug, Clone, PartialEq)]
enum Act {
    /// Start generator `i`.
    Start(usize),
    /// Stop generator `i`.
    Stop(usize),
    /// Stop every generator the graph holds.
    StopAll,
    /// (Re)start a timer for so many ticks.
    Timer(String, i64),
    /// Play a lamp flicker pattern.
    Light,
    /// Play random generators, so many per category.
    Random(Vec<u32>),
}

/// A compiled branch: its cue, its actions, the state it leads to.
#[derive(Debug, Clone, PartialEq)]
struct Rule {
    cue: RoomCue,
    actions: Vec<Act>,
    to: usize,
    /// Leads back to its own state and does nothing (the graphs' closing `true`).
    idle: bool,
}

/// A compiled graph: per state its rules in order.
#[derive(Debug, Clone, PartialEq)]
struct Program {
    name: String,
    states: Vec<Vec<Rule>>,
}

impl Program {
    /// Compiles a graph against the room's generators (effects the room lacks are dropped).
    fn compile(graph: &StateGraph, room: &RoomReactions) -> Program {
        let states = graph
            .states
            .iter()
            .enumerate()
            .map(|(here, s)| {
                s.branches
                    .iter()
                    .map(|b| {
                        let to = graph.state_index(b.to).unwrap_or(here);
                        let actions: Vec<Act> = b
                            .actions
                            .iter()
                            .filter_map(|a| match RoomCommand::of(a) {
                                RoomCommand::StartEffect(n) => room.generator(&n).map(Act::Start),
                                RoomCommand::StopEffect(n) => room.generator(&n).map(Act::Stop),
                                RoomCommand::StopAll => Some(Act::StopAll),
                                RoomCommand::StartTimer(n, s) => {
                                    Some(Act::Timer(n.to_ascii_lowercase(), ticks_in(s)))
                                }
                                RoomCommand::PlayLightEffect => Some(Act::Light),
                                RoomCommand::PlayRandomEffects(n) => Some(Act::Random(n)),
                                RoomCommand::Other(_) => None,
                            })
                            .collect();
                        let cue = RoomCue::of(b);
                        // A timer cue clears its timer when it holds: never idle.
                        let clears = matches!(cue, RoomCue::TimerElapsed(_));
                        Rule {
                            idle: to == here && actions.is_empty() && !clears,
                            cue,
                            actions,
                            to,
                        }
                    })
                    .collect()
            })
            .collect();
        Program {
            name: graph.name.clone(),
            states,
        }
    }

    /// Whether a cue of the graph draws at random.
    fn draws(&self) -> bool {
        self.states
            .iter()
            .flatten()
            .any(|r| matches!(r.cue, RoomCue::Random(_)))
    }
}

/// A graph running: its state, timers (name, ticks left) and the generators it holds.
#[derive(Debug, Clone, Default, PartialEq)]
struct Run {
    state: usize,
    timers: Vec<(String, i64)>,
    holds: Vec<usize>,
}

/// What a tick's cues read.
struct TickInput<'a> {
    sample: &'a BoatSample,
    /// Hull hit points lost since the previous tick.
    lost: f64,
    jolt: bool,
}

/// One room's damage reactions running ([module docs](self)): the generators on, the lamp
/// flicker, from the boat's [`ReactionLog`].
#[derive(Debug, Clone)]
pub struct RoomEffects {
    programs: Arc<[Program]>,
    runs: Vec<Run>,
    /// The room's generator names (index = the room's generator index).
    generators: Vec<String>,
    categories: Vec<Vec<usize>>,
    total: usize,
    /// The room's flicker patterns: (level, seconds) steps.
    flicker: Vec<Vec<(f32, f32)>>,
    /// Generators a random pick started: (generator, the first tick it is off again).
    picks: Vec<(usize, u64)>,
    /// The flicker pattern playing: (pattern, game time it started).
    light: Option<(usize, f64)>,
    /// The next lattice tick to run.
    next: Option<u64>,
    /// The last tick ran no action and moved no graph.
    quiet: bool,
    /// A graph draws at random (no tick may be skipped).
    draws: bool,
}

impl RoomEffects {
    /// The rules of a loaded room.
    pub fn of(room: &Interior) -> Self {
        Self::new(&room.reactions, room.flicker.clone())
    }

    /// The rules of a room's reactions with its flicker patterns.
    pub fn new(room: &RoomReactions, flicker: Vec<Vec<(f32, f32)>>) -> Self {
        let programs: Arc<[Program]> = room
            .graphs
            .iter()
            .map(|g| Program::compile(g, room))
            .collect();
        let draws = programs.iter().any(Program::draws);
        RoomEffects {
            runs: vec![Run::default(); programs.len()],
            programs,
            generators: room.generators.iter().map(|g| g.name.clone()).collect(),
            categories: room.categories.clone(),
            total: match room.total_to_play {
                0 => DEFAULT_TOTAL_TO_PLAY,
                n => n as usize,
            },
            flicker,
            picks: Vec::new(),
            light: None,
            next: None,
            quiet: false,
            draws,
        }
    }

    /// Whether the room has any rule.
    pub fn is_empty(&self) -> bool {
        self.programs.is_empty()
    }

    /// Back to the start: every graph at its start state, every generator off, no flicker
    /// (the manager stops every generator first).
    pub fn reset(&mut self) {
        self.runs = vec![Run::default(); self.programs.len()];
        self.picks.clear();
        self.light = None;
        self.next = None;
        self.quiet = false;
    }

    /// Runs the lattice ticks the log covers that have not run yet. A room new to the log
    /// replays it from its first tick; ticks where nothing can change (no input change,
    /// no jolt, no timer counting, no pick playing, and the last tick did nothing) are
    /// skipped, which changes nothing.
    pub fn catch_up(&mut self, log: &ReactionLog) {
        let (Some(first), Some(latest)) = (log.first(), log.latest()) else {
            return;
        };
        if self.programs.is_empty() {
            return;
        }
        let mut k = self.next.unwrap_or(first).max(first);
        while k <= latest {
            if self.quiet && !self.draws && !log.changes_at(k) && self.idle() {
                k = log
                    .next_change_after(k)
                    .map_or(latest + 1, |c| c.min(latest + 1));
                continue;
            }
            self.step(k, log);
            k += 1;
        }
        self.next = Some(k);
    }

    /// No timer counts and no pick plays.
    fn idle(&self) -> bool {
        self.picks.is_empty() && self.runs.iter().all(|r| r.timers.iter().all(|t| t.1 <= 0))
    }

    /// Runs lattice tick `k`.
    fn step(&mut self, k: u64, log: &ReactionLog) {
        let Some(sample) = log.at(k) else { return };
        let lost = k
            .checked_sub(1)
            .and_then(|p| log.at(p))
            .map_or(0.0, |prev| {
                ((prev.hull - sample.hull) * sample.hull_hit_points).max(0.0)
            });
        let input = TickInput {
            sample,
            lost,
            jolt: log.jolted_at(k),
        };
        self.picks.retain(|p| p.1 > k);
        let programs = Arc::clone(&self.programs);
        let mut quiet = true;
        for (g, program) in programs.iter().enumerate() {
            let run = &mut self.runs[g];
            for t in &mut run.timers {
                if t.1 > 0 {
                    t.1 -= 1;
                }
            }
            if run.state >= program.states.len() {
                run.state = 0;
            }
            // A graph without states (a broken file) does nothing.
            let Some(rules) = program.states.get(run.state) else {
                continue;
            };
            let mut taken = None;
            for (i, rule) in rules.iter().enumerate() {
                if holds(
                    &rule.cue,
                    run,
                    &input,
                    draw(log.seed, k, (g as u64) << 16 | i as u64),
                ) {
                    taken = Some(rule);
                    break;
                }
            }
            let Some(rule) = taken else { continue };
            if !rule.idle {
                quiet = false;
            }
            run.state = rule.to;
            for (n, a) in rule.actions.iter().enumerate() {
                let salt = (g as u64) << 32 | (n as u64) << 8 | 0xA5;
                match a {
                    Act::Start(i) => {
                        let run = &mut self.runs[g];
                        if !run.holds.contains(i) {
                            run.holds.push(*i);
                        }
                    }
                    Act::Stop(i) => self.runs[g].holds.retain(|h| h != i),
                    Act::StopAll => self.runs[g].holds.clear(),
                    Act::Timer(name, ticks) => {
                        let run = &mut self.runs[g];
                        match run.timers.iter_mut().find(|t| t.0 == *name) {
                            Some(t) => t.1 = *ticks,
                            None => run.timers.push((name.clone(), *ticks)),
                        }
                    }
                    Act::Light => self.play_light(k, draw(log.seed, k, salt)),
                    Act::Random(counts) => self.play_random(k, counts, log.seed, salt),
                }
            }
        }
        self.quiet = quiet;
    }

    /// Starts a flicker pattern drawn at random (*our reading*: the data's `SetToPlay` is 0
    /// in every room) at tick `k`, unless one is playing.
    fn play_light(&mut self, k: u64, bits: u64) {
        let now = time_of(k);
        if self
            .light
            .is_some_and(|(p, start)| now < start + pattern_length(&self.flicker, p))
        {
            return;
        }
        let patterns: Vec<usize> = (0..self.flicker.len())
            .filter(|&p| pattern_length(&self.flicker, p) > 0.0)
            .collect();
        if patterns.is_empty() {
            return;
        }
        let p = patterns[(bits % patterns.len() as u64) as usize];
        self.light = Some((p, now));
    }

    /// Starts `counts[i]` generators of category `i`, each drawn without replacement, at
    /// most the room's total (*our reading* of the action's arguments), for
    /// [`RANDOM_BURST_S`].
    fn play_random(&mut self, k: u64, counts: &[u32], seed: u64, salt: u64) {
        let until = k + ticks_in(RANDOM_BURST_S).max(1) as u64;
        let mut left = self.total;
        for (c, &count) in counts.iter().enumerate() {
            let Some(category) = self.categories.get(c) else {
                break;
            };
            let mut pool = category.clone();
            for n in 0..count as usize {
                if pool.is_empty() || left == 0 {
                    break;
                }
                let bits = draw(seed, k, salt ^ ((c as u64) << 40) ^ ((n as u64) << 48));
                let g = pool.swap_remove((bits % pool.len() as u64) as usize);
                left -= 1;
                match self.picks.iter_mut().find(|p| p.0 == g) {
                    Some(p) => p.1 = p.1.max(until),
                    None => self.picks.push((g, until)),
                }
            }
        }
    }

    /// Whether generator `i` (the room's index) runs.
    pub fn is_on(&self, i: usize) -> bool {
        self.picks.iter().any(|p| p.0 == i) || self.runs.iter().any(|r| r.holds.contains(&i))
    }

    /// The generators running (the room's indices, rising).
    pub fn active(&self) -> Vec<usize> {
        (0..self.generators.len())
            .filter(|&i| self.is_on(i))
            .collect()
    }

    /// The names of the generators running.
    pub fn active_names(&self) -> Vec<&str> {
        self.active()
            .into_iter()
            .map(|i| self.generators[i].as_str())
            .collect()
    }

    /// The names of the room's graphs, in order.
    pub fn graph_names(&self) -> Vec<&str> {
        self.programs.iter().map(|p| p.name.as_str()).collect()
    }

    /// The room light's level at game time `time` (1 = normal): the playing flicker
    /// pattern's step (each step's `Value` held for its `Time`), 1 again after the last
    /// step and before the pattern started.
    pub fn light_level(&self, time: f64) -> f32 {
        let Some((p, start)) = self.light else {
            return 1.0;
        };
        if !time.is_finite() || time < start {
            return 1.0;
        }
        let Some(steps) = self.flicker.get(p) else {
            return 1.0;
        };
        let t = time - start;
        let mut at = 0.0;
        for &(level, duration) in steps {
            at += f64::from(duration.max(0.0));
            if t < at {
                return if level.is_finite() {
                    level.max(0.0)
                } else {
                    1.0
                };
            }
        }
        1.0
    }
}

/// The length of flicker pattern `p` (s).
fn pattern_length(flicker: &[Vec<(f32, f32)>], p: usize) -> f64 {
    flicker
        .get(p)
        .map_or(0.0, |s| s.iter().map(|&(_, d)| f64::from(d.max(0.0))).sum())
}

/// A draw for tick `k` of the run with `seed` (a pure function: replays draw alike).
fn draw(seed: u64, k: u64, salt: u64) -> u64 {
    splitmix64(seed ^ splitmix64(k.wrapping_mul(GOLDEN) ^ salt))
}

/// Whether a cue holds this tick (`TimerElapsed` clears the timer it finds run out).
fn holds(cue: &RoomCue, run: &mut Run, input: &TickInput<'_>, bits: u64) -> bool {
    let s = input.sample;
    match cue {
        RoomCue::Always => true,
        RoomCue::HasDamageOn(t) => s.damaged(t),
        RoomCue::NoDamageOn(t) => !s.damaged(t),
        RoomCue::HasFloodIn(t) => s.flooded_in(t),
        RoomCue::NoFloodIn(t) => !s.flooded_in(t),
        RoomCue::HasFlood => s.flooded(),
        RoomCue::NoFlood => !s.flooded(),
        RoomCue::HullIntegrity(p) => s.hull <= p / 100.0 + 1e-9,
        RoomCue::HitPointsLostGreaterThan(n) | RoomCue::OnHitGreaterThan(n) => input.lost > *n,
        RoomCue::OnCollision => input.jolt,
        RoomCue::TimerElapsed(name) => {
            let name = name.to_ascii_lowercase();
            match run.timers.iter().position(|t| t.0 == name && t.1 <= 0) {
                Some(i) => {
                    run.timers.remove(i);
                    true
                }
                None => false,
            }
        }
        RoomCue::Random(p) => opensh_core::rng::unit_f64(bits) < *p,
        RoomCue::Other(_) => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use opensh_assets::crew::graph::{GraphAction, GraphBranch, GraphState};
    use opensh_assets::interior::RoomGenerator;

    /// A branch `cond args… -> to` with actions `(command, arg)`.
    fn branch(to: i32, cond: &[&str], actions: &[(&str, &str)]) -> GraphBranch {
        GraphBranch {
            to,
            kind: 1000,
            condition: cond.iter().map(|s| s.to_string()).collect(),
            actions: actions
                .iter()
                .map(|(c, a)| GraphAction {
                    command: c.to_string(),
                    args: if a.is_empty() {
                        Vec::new()
                    } else {
                        vec![a.to_string()]
                    },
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

    fn generator(name: &str) -> RoomGenerator {
        RoomGenerator {
            name: name.into(),
            node: None,
            position: glam::Vec3::ZERO,
            emitters: Vec::new(),
        }
    }

    /// The hull graph's first two thresholds, as the data lays them out: each threshold
    /// restarts a 5 s burst of sparks and steam and a 3 s flange leak.
    fn hull_graph() -> StateGraph {
        let burst = [
            ("StartTimer", "Multiple,5"),
            ("StartEffect", "$Gen_CutieElectrica"),
            ("StartEffect", "$Gen_Aburi"),
            ("StartTimer", "Fl_03,3"),
            ("StartEffect", "$Gen_Flansha_03"),
        ];
        let ends = |own: i32| {
            vec![
                branch(
                    own,
                    &["TimerElapsed", "Multiple"],
                    &[
                        ("StopEffect", "$Gen_CutieElectrica"),
                        ("StopEffect", "$Gen_Aburi"),
                    ],
                ),
                branch(
                    own,
                    &["TimerElapsed", "Fl_03"],
                    &[("StopEffect", "$Gen_Flansha_03")],
                ),
            ]
        };
        let mut s2 = vec![branch(3, &["HullIntegrity", "80"], &burst)];
        s2.extend(ends(2));
        s2.push(branch(2, &["true"], &[]));
        let mut s3 = ends(3);
        s3.push(branch(3, &["true"], &[]));
        StateGraph {
            name: "HitPointsAll".into(),
            states: vec![
                state(0, "Start", vec![branch(1, &["true"], &[])]),
                state(
                    1,
                    "State_Normal",
                    vec![
                        branch(2, &["HullIntegrity", "90"], &burst),
                        branch(1, &["true"], &[]),
                    ],
                ),
                state(2, "State_Damaged90", s2),
                state(3, "State_Damaged80", s3),
            ],
        }
    }

    fn room(graphs: Vec<StateGraph>) -> RoomReactions {
        RoomReactions {
            graphs: graphs.into_iter().map(Arc::new).collect(),
            generators: vec![
                generator("$Gen_CutieElectrica"),
                generator("$Gen_Aburi"),
                generator("$Gen_Flansha_03"),
                generator("$Gen_Sigurante"),
                generator("$Gen_Flansha_02"),
                generator("$Gen_GL_Cioburi01"),
                generator("$Gen_GL_Cioburi02"),
            ],
            categories: vec![vec![5, 6], vec![2, 4]],
            total_to_play: 0,
        }
    }

    fn hull(share: f64) -> BoatSample {
        BoatSample {
            parts: Vec::new(),
            hull: share,
            hull_hit_points: 1000.0,
        }
    }

    /// Publishes every 0.05 s (the simulation's step) from 0 to `end`, the hull at 85 %
    /// from 10.02 s on.
    fn hull_log(end: f64) -> ReactionLog {
        let mut log = ReactionLog::default();
        let mut t = 0.0;
        while t <= end + 1e-9 {
            log.sample(t, hull(if t >= 10.02 { 0.85 } else { 1.0 }));
            t += 0.05;
        }
        log
    }

    /// A hull drop to 85 % starts the 5 s and 3 s bursts at the same game times whether the
    /// room ran all along or catches up later (replaying the log).
    #[test]
    fn hull_bursts_start_at_the_same_times_drawn_or_entered_later() {
        let data = room(vec![hull_graph()]);
        let names = ["$Gen_CutieElectrica", "$Gen_Aburi", "$Gen_Flansha_03"];
        // Drawn all along: caught up every publish, its on/off times noted.
        let mut drawn = RoomEffects::new(&data, Vec::new());
        let mut log = ReactionLog::default();
        let mut changes: Vec<(f64, Vec<String>)> = Vec::new();
        let mut t = 0.0;
        while t <= 20.0 {
            log.sample(t, hull(if t >= 10.02 { 0.85 } else { 1.0 }));
            drawn.catch_up(&log);
            let on: Vec<String> = drawn.active_names().iter().map(|s| s.to_string()).collect();
            if changes.last().is_none_or(|c| c.1 != on) {
                changes.push(((t * 100.0).round() / 100.0, on));
            }
            t += 0.05;
        }
        let all: Vec<String> = names.iter().map(|s| s.to_string()).collect();
        assert_eq!(
            changes,
            vec![
                (0.0, Vec::new()),
                // The first tick of the lattice at or after the drop.
                (10.1, all.clone()),
                (13.1, all[..2].to_vec()),
                (15.1, Vec::new()),
            ]
        );
        // Entered later: a room that first runs at 11, 14 or 20 s shows the same.
        for (end, on) in [(11.0, 3), (14.0, 2), (20.0, 0)] {
            let mut later = RoomEffects::new(&data, Vec::new());
            later.catch_up(&hull_log(end));
            assert_eq!(later.active().len(), on, "at {end} s");
        }
        // And one that caught up only at 12 s, then every publish, ends like the first.
        let mut late = RoomEffects::new(&data, Vec::new());
        late.catch_up(&hull_log(12.0));
        late.catch_up(&hull_log(20.0));
        assert!(late.active().is_empty());
        assert_eq!(late.runs, drawn.runs);
    }

    /// Lamp flicker plays its steps (level held for each step's time) and restores the
    /// light afterwards; a new pattern waits for the one playing.
    #[test]
    fn flicker_steps_and_restores() {
        let g = fx_graph_light();
        let pattern = vec![(0.1, 0.1), (2.0, 0.2), (0.0, 0.1)];
        let mut fx = RoomEffects::new(&room(vec![g]), vec![pattern.clone(), Vec::new()]);
        let mut log = ReactionLog::default();
        log.sample(0.0, hull(1.0));
        log.sample(5.0, hull(0.99)); // 10 hit points lost
        fx.catch_up(&log);
        assert_eq!(fx.light_level(4.9), 1.0);
        assert_eq!(fx.light_level(5.05), 0.1);
        assert_eq!(fx.light_level(5.15), 2.0);
        assert_eq!(fx.light_level(5.25), 2.0);
        assert_eq!(fx.light_level(5.35), 0.0);
        assert_eq!(fx.light_level(5.45), 1.0);
        // One flange and one glass shard play for the burst, then stop.
        let on = fx.active();
        assert_eq!(on.len(), 2);
        assert!(on.iter().any(|g| [5, 6].contains(g)));
        assert!(on.iter().any(|g| [2, 4].contains(g)));
        log.sample(5.1, hull(0.98)); // a second hit while the pattern plays
        log.sample(9.0, hull(0.98));
        fx.catch_up(&log);
        assert_eq!(fx.light(), Some((0, 5.0)));
        assert!(fx.active().is_empty());
        // The same run draws the same picks.
        let mut again = RoomEffects::new(&room(vec![fx_graph_light()]), vec![pattern]);
        let mut log2 = ReactionLog::default();
        log2.sample(0.0, hull(1.0));
        log2.sample(5.0, hull(0.99));
        again.catch_up(&log2);
        assert_eq!(again.active(), on);
    }

    fn fx_graph_light() -> StateGraph {
        StateGraph {
            name: "GraphLight_Dial".into(),
            states: vec![
                state(0, "Start", vec![branch(1, &["true"], &[])]),
                state(
                    1,
                    "State_Normal",
                    vec![
                        branch(
                            1,
                            &["HitPointsLostGreaterThan", "1"],
                            &[("PlayLightEffect", ""), ("PlayRandomEffects", "1,1")],
                        ),
                        branch(1, &["true"], &[]),
                    ],
                ),
            ],
        }
    }

    impl RoomEffects {
        fn light(&self) -> Option<(usize, f64)> {
            self.light
        }
    }

    fn part(name: &str, damaged: bool, flooded: bool) -> PartSample {
        PartSample {
            name: name.into(),
            damaged,
            flooded,
        }
    }

    /// A flood cue follows the compartment's water, not its damage.
    #[test]
    fn flood_cue_follows_the_water_not_the_damage() {
        let g = StateGraph {
            name: "Graph_$Gen_Flansha_02".into(),
            states: vec![
                state(0, "Start", vec![branch(1, &["true"], &[])]),
                state(
                    1,
                    "State_Normal",
                    vec![
                        branch(
                            2,
                            &["HasFloodIn", "Engines_Room"],
                            &[("StartEffect", "$Gen_Flansha_02")],
                        ),
                        branch(1, &["true"], &[]),
                    ],
                ),
                state(
                    2,
                    "State_Damaged_Engine",
                    vec![
                        branch(
                            1,
                            &["NoFloodIn", "Engines_Room"],
                            &[("StopEffect", "$Gen_Flansha_02")],
                        ),
                        branch(2, &["true"], &[]),
                    ],
                ),
            ],
        };
        let boat = |damaged, flooded| BoatSample {
            parts: vec![
                part("CommandRoom", false, false),
                part("DieselEngineRoom", damaged, flooded),
            ],
            ..BoatSample::default()
        };
        let mut fx = RoomEffects::new(&room(vec![g]), Vec::new());
        let mut log = ReactionLog::default();
        let flange = 4;
        log.sample(0.0, boat(true, false));
        log.sample(2.0, boat(true, false));
        fx.catch_up(&log);
        assert!(!fx.is_on(flange), "damaged but dry: no leak");
        log.sample(3.0, boat(false, true));
        log.sample(4.0, boat(false, true));
        fx.catch_up(&log);
        assert!(fx.is_on(flange), "flooded and undamaged: the leak runs");
        log.sample(5.0, boat(true, false));
        log.sample(6.0, boat(true, false));
        fx.catch_up(&log);
        assert!(!fx.is_on(flange), "the water is gone: the leak stops");
    }

    /// A collision and a hard grounding start the fuse sparks, at most once per repeat
    /// limit; a gentle bottoming does not.
    #[test]
    fn collisions_and_groundings_jolt_once_per_repeat_limit() {
        let g = StateGraph {
            name: "Graph_$Gen_Sigurante".into(),
            states: vec![
                state(0, "Start", vec![branch(1, &["true"], &[])]),
                state(
                    1,
                    "State_Normal",
                    vec![
                        branch(
                            2,
                            &["OnCollision"],
                            &[("StartTimer", "Sig,3"), ("StartEffect", "$Gen_Sigurante")],
                        ),
                        branch(1, &["true"], &[]),
                    ],
                ),
                state(
                    2,
                    "State_Damaged",
                    vec![
                        branch(
                            1,
                            &["TimerElapsed", "Sig"],
                            &[("StopEffect", "$Gen_Sigurante")],
                        ),
                        branch(2, &["true"], &[]),
                    ],
                ),
            ],
        };
        let me = UnitId(4);
        let player = PlayerView {
            id: me,
            ..PlayerView::default()
        };
        let at = |s: f64| opensh_sim::Tick((s / opensh_sim::DT).round() as u64);
        let collision = |s: f64| SimEvent {
            tick: at(s),
            kind: SimEventKind::Collision {
                a: UnitId(9),
                b: me,
                speed: 2.0,
            },
        };
        let grounding = |s: f64, damaged| SimEvent {
            tick: at(s),
            kind: SimEventKind::SeabedContact {
                unit: me,
                speed: 1.0,
                damaged,
            },
        };
        let mut log = ReactionLog::default();
        let mut fx = RoomEffects::new(&room(vec![g]), Vec::new());
        let sparks = 3;
        let mut counted = 0;
        let mut on_at = Vec::new();
        let mut was_on = false;
        let mut t: f64 = 0.0;
        while t <= 20.0 {
            // A hull grinds along ours from 1 s to 2 s (a collision every step); a gentle
            // bottoming at 8 s; a hard grounding at 12 s and again at 13 s.
            let mut events = Vec::new();
            if (1.0..2.0).contains(&t) {
                events.push(collision(t));
            }
            if (t - 8.0).abs() < 1e-6 {
                events.push(grounding(t, false));
            }
            if (t - 12.0).abs() < 1e-6 || (t - 13.0).abs() < 1e-6 {
                events.push(grounding(t, true));
            }
            let r = log.record(t, &player, &events);
            counted += usize::from(r.jolt);
            fx.catch_up(&log);
            let on = fx.is_on(sparks);
            if on && !was_on {
                on_at.push((t * 10.0).round() / 10.0);
            }
            was_on = on;
            t += 0.05;
        }
        assert_eq!(counted, 2);
        assert_eq!(on_at, vec![1.0, 12.0]);
    }

    /// A timer cue that holds without actions still changes the graph (it clears the
    /// timer), so the next tick runs: a cue it shadowed fires then, not at the next change.
    #[test]
    fn a_cleared_timer_is_no_quiet_tick() {
        let g = StateGraph {
            name: "Graph_$Gen_Aburi".into(),
            states: vec![
                state(
                    0,
                    "Start",
                    vec![branch(1, &["true"], &[("StartTimer", "T,1")])],
                ),
                state(
                    1,
                    "State_Normal",
                    vec![
                        branch(1, &["TimerElapsed", "T"], &[]),
                        branch(
                            2,
                            &["HasDamageOn", "Compressor"],
                            &[("StartEffect", "$Gen_Aburi")],
                        ),
                        branch(1, &["true"], &[]),
                    ],
                ),
                state(2, "State_Damaged", vec![branch(2, &["true"], &[])]),
            ],
        };
        let boat = |damaged| BoatSample {
            parts: vec![part("Compressor", damaged, false)],
            ..BoatSample::default()
        };
        let mut log = ReactionLog::default();
        log.sample(0.0, boat(false));
        // The damage comes on the tick the timer runs out (1.0 s) and stays.
        log.sample(1.0, boat(true));
        log.sample(3.0, boat(true));
        let mut fx = RoomEffects::new(&room(vec![g]), Vec::new());
        fx.catch_up(&log);
        assert!(
            fx.is_on(1),
            "the steam starts the tick after the timer cleared"
        );
    }

    /// The graphs' part names find the damage model's parts.
    #[test]
    fn part_names_match_across_spellings() {
        assert!(names_match("Command_Room", "CommandRoom"));
        assert!(!names_match("Command_Room", "CommunicationsRoom"));
        assert!(names_match("Engines_Room", "DieselEngineRoom"));
        assert!(names_match("Engines_Room", "ElectricEngineRoom"));
        assert!(!names_match("Engines_Room", "PortDieselEngine"));
        assert!(names_match("Batteries", "ForwardBatteries"));
        assert!(names_match("Batteries", "Batteries"));
        assert!(names_match("Compressor", "Compressor"));
        assert!(!names_match("", "Compressor"));
    }

    /// The sample reads the player's compartments, equipment and systems.
    #[test]
    fn sample_reads_the_player_view() {
        let p = PlayerView {
            compartments: vec![opensh_sim::damage::CompartmentView {
                name: "DieselEngineRoom",
                flooding: 0.2,
                damage: 0.0,
                leaking: true,
                destroyed: false,
            }],
            systems: vec![(opensh_sim::damage::BoatSystem::Batteries, 0.5)],
            hull_hit_points: 400.0,
            ..PlayerView::default()
        };
        let s = BoatSample::of(&p);
        assert!(s.flooded_in("Engines_Room"));
        assert!(!s.damaged("Engines_Room"));
        assert!(s.damaged("Batteries"));
        assert!(s.flooded());
        assert_eq!(s.hull, 1.0);
        assert_eq!(s.hull_hit_points, 400.0);
    }
}
