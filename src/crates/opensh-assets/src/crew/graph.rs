//! Crew state graphs (`StateMachineClass` bodies, `notes/formats/anm.md`, "State graphs";
//! `notes/content/presentation/interior-and-crew.md`) decoded into states, branches and actions, and a
//! small interpreter ([`GraphRunner`]) that plays a station's clips from what happens on the
//! boat ([`CrewCues`]).
//!
//! Body layout (from the bytes; all 22 / 72 / 53 bodies of stock / OAE / GWX): after a
//! short header the graph name (`A;B<name>\0`), then a flat run of three record kinds, each
//! a 4-byte tag, little-endian `i32` fields and NUL-terminated strings up to the next tag:
//!
//! | Tag | Fields | Strings | Meaning |
//! |-----|--------|---------|---------|
//! | `74 6E F4 6C` | state id | state name | a state (`Stalker_Idle`, …) |
//! | `FB 44 63 59` | from, to, kind | condition and its arguments | a branch of state `from` to state `to`; kind 2 = event, 1000 = polled (Likely) |
//! | `7B 76 03 7E` | state, branch | command and its arguments | an action of the state's n-th branch, in order |

/// Tag of a state record.
const STATE_TAG: [u8; 4] = [0x74, 0x6E, 0xF4, 0x6C];
/// Tag of a branch record.
const BRANCH_TAG: [u8; 4] = [0xFB, 0x44, 0x63, 0x59];
/// Tag of an action record.
const ACTION_TAG: [u8; 4] = [0x7B, 0x76, 0x03, 0x7E];
/// Branch kind of an event condition (checked at once, may interrupt the clip playing).
pub const KIND_EVENT: i32 = 2;
/// Branch kind of a polled condition (checked when the clips queued so far have played).
pub const KIND_POLL: i32 = 1000;
/// Most branches a figure follows in one update without a clip to play (*our choice*:
/// stops graphs that wait in a loop of empty states).
const MAX_STEPS: usize = 16;

/// One action of a branch: a command and its arguments (`PlayAnim <clip>`, …).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GraphAction {
    /// The command (`PlayAnim`, `PlayAnimIntr`, `FacialChangeSet`, `LipsChangeSet`,
    /// `StartRotate`, `PlayMsg`, …).
    pub command: String,
    /// Its arguments.
    pub args: Vec<String>,
}

impl GraphAction {
    /// The first argument (empty when there is none).
    pub fn arg(&self) -> &str {
        self.args.first().map_or("", String::as_str)
    }
}

/// A branch of a state: when its condition holds, its actions run and the graph goes to
/// state `to`.
#[derive(Debug, Clone, PartialEq)]
pub struct GraphBranch {
    /// Target state id.
    pub to: i32,
    /// [`KIND_EVENT`] or [`KIND_POLL`] (other values in a few mod bodies).
    pub kind: i32,
    /// The condition (`true`, `random`, `Order`, `UboatState`, `OnHitGreaterThan`, …) and
    /// its arguments.
    pub condition: Vec<String>,
    /// The actions, in order.
    pub actions: Vec<GraphAction>,
}

impl GraphBranch {
    /// The condition's name.
    pub fn condition_name(&self) -> &str {
        self.condition.first().map_or("", String::as_str)
    }

    /// The condition's first argument.
    pub fn condition_arg(&self) -> &str {
        self.condition.get(1).map_or("", String::as_str)
    }

    /// The clips the branch plays, in order, with whether each interrupts.
    pub fn clips(&self) -> impl Iterator<Item = (&str, bool)> + '_ {
        self.actions
            .iter()
            .filter_map(|a| match a.command.as_str() {
                "PlayAnim" => Some((a.arg(), false)),
                "PlayAnimIntr" => Some((a.arg(), true)),
                _ => None,
            })
    }
}

/// A state with its branches in file order.
#[derive(Debug, Clone, PartialEq)]
pub struct GraphState {
    /// State id (the branches' `to`).
    pub id: i32,
    /// Name (`Stalker_Idle`, `Prey_Idle`, …).
    pub name: String,
    /// Branches, tried in order.
    pub branches: Vec<GraphBranch>,
}

/// A decoded state graph.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct StateGraph {
    /// The graph's name (`helm_aft`, …).
    pub name: String,
    /// States in file order (the first is the start state).
    pub states: Vec<GraphState>,
}

impl StateGraph {
    /// Decodes a `StateMachineClass` body; `None` when it has no state.
    pub fn decode(body: &[u8]) -> Option<StateGraph> {
        let name = find(body, b"A;B", 0)
            .map(|i| zstring(&body[i + 3..]).0)
            .unwrap_or_default();
        let mut tags: Vec<(usize, u8)> = Vec::new();
        let mut i = 0;
        while i + 4 <= body.len() {
            let w = &body[i..i + 4];
            let kind = if w == STATE_TAG {
                Some(0)
            } else if w == BRANCH_TAG {
                Some(1)
            } else if w == ACTION_TAG {
                Some(2)
            } else {
                None
            };
            if let Some(k) = kind {
                tags.push((i, k));
                i += 4;
            } else {
                i += 1;
            }
        }
        let mut graph = StateGraph {
            name: name.trim().to_string(),
            states: Vec::new(),
        };
        for (n, &(at, kind)) in tags.iter().enumerate() {
            let end = tags.get(n + 1).map_or(body.len(), |t| t.0);
            let seg = &body[at + 4..end];
            let ints = |k: usize| -> Option<Vec<i32>> {
                (0..k)
                    .map(|j| {
                        seg.get(j * 4..j * 4 + 4)
                            .map(|b| i32::from_le_bytes([b[0], b[1], b[2], b[3]]))
                    })
                    .collect()
            };
            match kind {
                0 => {
                    let Some(v) = ints(1) else { continue };
                    let name = strings(&seg[4..]).into_iter().next().unwrap_or_default();
                    graph.states.push(GraphState {
                        id: v[0],
                        name,
                        branches: Vec::new(),
                    });
                }
                1 => {
                    let (Some(v), Some(state)) = (ints(3), graph.states.last_mut()) else {
                        continue;
                    };
                    state.branches.push(GraphBranch {
                        to: v[1],
                        kind: v[2],
                        condition: strings(&seg[12..]),
                        actions: Vec::new(),
                    });
                }
                _ => {
                    let Some(branch) = graph.states.last_mut().and_then(|s| s.branches.last_mut())
                    else {
                        continue;
                    };
                    if ints(2).is_none() {
                        continue;
                    }
                    let mut s = strings(&seg[8..]);
                    if s.is_empty() {
                        continue;
                    }
                    let command = s.remove(0);
                    branch.actions.push(GraphAction { command, args: s });
                }
            }
        }
        (!graph.states.is_empty()).then_some(graph)
    }

    /// Index of the state with id `id`.
    pub fn state_index(&self, id: i32) -> Option<usize> {
        self.states.iter().position(|s| s.id == id)
    }

    /// Every clip the graph plays (in first-use order, without repeats).
    pub fn clips(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for s in &self.states {
            for b in &s.branches {
                for (c, _) in b.clips() {
                    if !c.is_empty() && !out.iter().any(|o| o.eq_ignore_ascii_case(c)) {
                        out.push(c.to_string());
                    }
                }
            }
        }
        out
    }

    /// The clips of the branches [`GraphRunner`] can take, reached from the start state
    /// (branches on conditions it does not model are left out, so their clips are not
    /// baked).
    pub fn reachable_clips(&self) -> Vec<String> {
        let mut seen = vec![false; self.states.len()];
        let mut todo = vec![0usize];
        let mut out: Vec<String> = Vec::new();
        while let Some(i) = todo.pop() {
            if i >= self.states.len() || std::mem::replace(&mut seen[i], true) {
                continue;
            }
            for b in &self.states[i].branches {
                if !GraphRunner::models(b) {
                    continue;
                }
                for (c, _) in b.clips() {
                    if !c.is_empty() && !out.iter().any(|o| o.eq_ignore_ascii_case(c)) {
                        out.push(c.to_string());
                    }
                }
                if let Some(t) = self.state_index(b.to) {
                    todo.push(t);
                }
            }
        }
        out
    }

    /// The idle loop: the clips of the default (`true`) branch of the first state named
    /// `…Idle` (or the first state with clips), for figures that do not run the graph.
    pub fn idle_clips(&self) -> Vec<String> {
        let first_idle = self
            .states
            .iter()
            .find(|s| s.name.ends_with("_Idle") || s.name.ends_with("Idle"));
        let states = first_idle.into_iter().chain(self.states.iter());
        for s in states {
            for b in &s.branches {
                if b.condition_name() == "true" {
                    let clips: Vec<String> = b.clips().map(|(c, _)| c.to_string()).collect();
                    if !clips.is_empty() {
                        return clips;
                    }
                }
            }
        }
        Vec::new()
    }
}

/// The NUL-terminated string at the start of `b` and its length with the NUL.
fn zstring(b: &[u8]) -> (String, usize) {
    let n = b.iter().position(|&c| c == 0).unwrap_or(b.len());
    (
        opensh_formats::text::decode_cp1252(&b[..n]),
        (n + 1).min(b.len()),
    )
}

/// The printable NUL-terminated strings of a record's tail (non-printable runs are skipped:
/// a few mod bodies carry binary arguments).
fn strings(b: &[u8]) -> Vec<String> {
    b.split(|&c| c == 0)
        .filter(|s| !s.is_empty() && s.iter().all(|&c| (0x20..0x7F).contains(&c)))
        .map(opensh_formats::text::decode_cp1252)
        .collect()
}

fn find(hay: &[u8], needle: &[u8], from: usize) -> Option<usize> {
    hay.get(from..)?
        .windows(needle.len())
        .position(|w| w == needle)
        .map(|i| i + from)
}

/// What the boat is going through, as the graphs' `UboatState` names it (*our mapping* from
/// the simulation, `documentation/rendering/animation.md`, "Crew reactions").
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum BoatState {
    /// Normal duty (`Stalker`).
    #[default]
    Stalker,
    /// Attacking (`Hunter`).
    Hunter,
    /// Hunted, under attack: battle stations (`Prey`).
    Prey,
    /// Depth charges coming (`ReadyForShake`).
    ReadyForShake,
    /// Under fire while surfaced: bombs, shells or charges close by
    /// (`ReadyForShakeSurface`; *our reading* of the name).
    ReadyForShakeSurface,
    /// Being hit (`TakingDamage`).
    TakingDamage,
    /// In port (`InHarbor`; *our reading*: at a home base).
    InHarbor,
    /// In a neutral or foreign port (`InHarborNeutral`; *our reading*).
    InHarborNeutral,
}

impl BoatState {
    /// The name in the graphs.
    pub fn name(self) -> &'static str {
        match self {
            BoatState::Stalker => "Stalker",
            BoatState::Hunter => "Hunter",
            BoatState::Prey => "Prey",
            BoatState::ReadyForShake => "ReadyForShake",
            BoatState::ReadyForShakeSurface => "ReadyForShakeSurface",
            BoatState::TakingDamage => "TakingDamage",
            BoatState::InHarbor => "InHarbor",
            BoatState::InHarborNeutral => "InHarborNeutral",
        }
    }

    /// In port (either kind).
    pub fn in_harbour(self) -> bool {
        matches!(self, BoatState::InHarbor | BoatState::InHarborNeutral)
    }
}

/// The contact the bridge watch looks at (`IsContactTarget`, `RotateToTarget`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sighting {
    /// Its bearing relative to the bow now (radians, clockwise).
    pub bearing: f32,
    /// An aircraft (`IsContactTarget 1`; ships and boats are `IsContactTarget 0`).
    pub air: bool,
}

/// An order as the graphs name it (`Crash_dive`, `Ahead_full`, …), with its group
/// (`AnyManeuver`, …) and the sign of its value (`OrderPositiveVal`).
#[derive(Debug, Clone, PartialEq)]
pub struct CrewOrder {
    /// The order's name.
    pub name: String,
    /// The `Any…` group it belongs to.
    pub group: &'static str,
    /// Its value (rudder angle: positive to port, as the graphs read it), if any.
    pub value: Option<f64>,
}

/// How the boat's own torpedo did (`UboatState Hunter_Success` / `Hunter_Failed`, *our
/// reading*: a hit, or a miss, dud or run-out of a torpedo the boat fired).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AttackOutcome {
    /// A torpedo of the boat hit (`Hunter_Success`).
    Success,
    /// A torpedo of the boat missed, ran out or was a dud (`Hunter_Failed`).
    Failed,
}

/// How the men of one compartment are (the simulation's crew model: means over the men
/// there), for their faces and pace.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CompartmentMood {
    /// The compartment id (`Station::compartment`, the rosters' numbering).
    pub compartment: i64,
    /// Mean fatigue as a fraction of the maximum (0 rested .. 1 worn out).
    pub fatigue: f32,
    /// Mean morale as a fraction of the maximum (0 .. 1).
    pub morale: f32,
}

/// A crew member's voice line playing now (for `IsTalking` and the lip-sync).
#[derive(Debug, Clone, PartialEq)]
pub struct Speaking {
    /// The station whose man speaks.
    pub station: super::Station,
    /// The voice-line file stem (`WeO_K_Yes_Sir`).
    pub phrase: String,
    /// Seconds into the line.
    pub time: f64,
    /// Length of the line (seconds).
    pub duration: f64,
    /// The line started since the previous update (`HasExtMsg`).
    pub started: bool,
    /// The mouth now (from the data's lip-sync keys, else the sound's loudness;
    /// [`super::lips`]).
    pub mouth: super::lips::MouthPose,
}

/// What happens on the boat, for the crew's graphs (one update's worth; filled by the game
/// from the simulation, `opensh/src/world/crew.rs`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct CrewCues {
    /// The boat's situation.
    pub state: BoatState,
    /// Orders acknowledged since the previous update.
    pub orders: Vec<CrewOrder>,
    /// Strongest shock since the previous update (`OnHitGreaterThan`; *our scale*: 0..100,
    /// 100 = a hit on the boat).
    pub shock: Option<f32>,
    /// The boat collided since the previous update.
    pub collision: bool,
    /// Voice lines playing.
    pub speaking: Vec<Speaking>,
    /// The boat's torpedo hit or missed since the previous update (an event).
    pub outcome: Option<AttackOutcome>,
    /// How the men are per compartment (empty: rested, normal morale).
    pub moods: Vec<CompartmentMood>,
    /// The contact the bridge watch looks at (the last one the boat gained, until it is
    /// lost; a state, not an event): `IsContactTarget` holds while there is one, and
    /// `RotateToTarget` follows its bearing. `None`: the watch scans.
    pub watched: Option<Sighting>,
    /// Living men per compartment (compartment id, count) from the crew page; a
    /// compartment not listed, or an empty list, has every post manned.
    pub men: Vec<(i64, usize)>,
}

impl CrewCues {
    /// The voice line of `station`, if its man speaks.
    pub fn speaking(&self, station: super::Station) -> Option<&Speaking> {
        self.speaking.iter().find(|s| s.station == station)
    }

    /// Living men in compartment `compartment`; `None`: every post manned.
    pub fn men(&self, compartment: i64) -> Option<usize> {
        self.men
            .iter()
            .find(|(c, _)| *c == compartment)
            .map(|(_, n)| *n)
    }

    /// The mood of the men of compartment `compartment`, if given.
    pub fn mood(&self, compartment: i64) -> Option<CompartmentMood> {
        self.moods
            .iter()
            .find(|m| m.compartment == compartment)
            .copied()
    }
}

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
    fn random(&mut self) -> f64 {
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
    fn holds(&mut self, b: &GraphBranch, cues: &CrewCues, station: super::Station) -> bool {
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
    fn act(&mut self, b: &GraphBranch, out: &mut GraphOutput) {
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
        station: super::Station,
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
    fn resume(&mut self, graph: &StateGraph) -> bool {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crew::Station;

    fn rec(tag: [u8; 4], ints: &[i32], strs: &[&str]) -> Vec<u8> {
        let mut v = tag.to_vec();
        for i in ints {
            v.extend_from_slice(&i.to_le_bytes());
        }
        for s in strs {
            v.extend_from_slice(s.as_bytes());
            v.push(0);
        }
        v
    }

    /// A small graph: idle loop, an order with an interrupting clip, a state change, a
    /// hit reaction and a talking wait.
    fn body() -> Vec<u8> {
        let mut b = b"\x00\x00\x00\x0fA;Bhelm_x\x00\x01\x02".to_vec();
        b.extend(rec(STATE_TAG, &[0], &["Start"]));
        b.extend(rec(BRANCH_TAG, &[0, 1, 1000], &["true"]));
        b.extend(rec(STATE_TAG, &[1], &["Stalker_Idle"]));
        b.extend(rec(BRANCH_TAG, &[1, 2, 2], &["Order", "Crash_dive"]));
        b.extend(rec(ACTION_TAG, &[1, 0], &["PlayAnimIntr", "X_s1p4"]));
        b.extend(rec(ACTION_TAG, &[1, 0], &["PlayAnim", "X_turn_l"]));
        b.extend(rec(BRANCH_TAG, &[1, 3, 2], &["UboatState", "Prey"]));
        b.extend(rec(
            ACTION_TAG,
            &[1, 1],
            &["FacialChangeSet", "ExpressionAngry"],
        ));
        b.extend(rec(ACTION_TAG, &[1, 1], &["PlayAnimIntr", "X_s1p4"]));
        b.extend(rec(BRANCH_TAG, &[1, 4, 2], &["HasExtMsg"]));
        b.extend(rec(ACTION_TAG, &[1, 2], &["PlayAnimIntr", "X_turn_d"]));
        b.extend(rec(BRANCH_TAG, &[1, 1, 1000], &["true"]));
        b.extend(rec(ACTION_TAG, &[1, 3], &["PlayAnim", "X_idle1"]));
        b.extend(rec(STATE_TAG, &[2], &["Stalker_Idle_Finish"]));
        b.extend(rec(BRANCH_TAG, &[2, 1, 1000], &["true"]));
        b.extend(rec(STATE_TAG, &[3], &["Prey_Idle"]));
        b.extend(rec(BRANCH_TAG, &[3, 3, 2], &["OnHitGreaterThan", "15"]));
        b.extend(rec(ACTION_TAG, &[3, 0], &["PlayAnimIntr", "X_shake"]));
        b.extend(rec(BRANCH_TAG, &[3, 1, 2], &["UboatState", "Stalker"]));
        b.extend(rec(ACTION_TAG, &[3, 1], &["PlayAnimIntr", "X_p4s1"]));
        b.extend(rec(BRANCH_TAG, &[3, 3, 1000], &["true"]));
        b.extend(rec(ACTION_TAG, &[3, 2], &["PlayAnim", "X_idle_p"]));
        b.extend(rec(STATE_TAG, &[4], &["Stalker_Idle_Warning_Finish"]));
        b.extend(rec(BRANCH_TAG, &[4, 4, 1000], &["IsTalking"]));
        b.extend(rec(BRANCH_TAG, &[4, 1, 1000], &["true"]));
        b.extend(rec(ACTION_TAG, &[4, 1], &["PlayAnim", "X_turn_r"]));
        b
    }

    #[test]
    fn decodes_states_branches_actions() {
        let g = StateGraph::decode(&body()).expect("graph");
        assert_eq!(g.name, "helm_x");
        assert_eq!(g.states.len(), 5);
        assert_eq!(g.states[1].name, "Stalker_Idle");
        let b = &g.states[1].branches[0];
        assert_eq!((b.to, b.kind), (2, KIND_EVENT));
        assert_eq!(b.condition, ["Order", "Crash_dive"]);
        assert_eq!(
            b.clips().collect::<Vec<_>>(),
            [("X_s1p4", true), ("X_turn_l", false)]
        );
        assert_eq!(g.idle_clips(), ["X_idle1"]);
        assert_eq!(g.clips().len(), 8);
        assert!(StateGraph::decode(b"nothing here").is_none());
    }

    #[test]
    fn runner_follows_events_and_idle_loops() {
        let g = StateGraph::decode(&body()).unwrap();
        let st = Station::HelmAft;
        let mut r = GraphRunner::new(1);
        let calm = CrewCues::default();
        // Start → idle loop (polled when idle).
        let o = r.update(&g, &calm, st, true);
        assert_eq!(o.clips, ["X_idle1"]);
        assert!(!o.interrupt);
        // While the idle clip plays nothing new.
        assert_eq!(r.update(&g, &calm, st, false), GraphOutput::default());
        // An order interrupts and queues the turn; the finish state returns to the loop.
        let order = CrewCues {
            orders: vec![CrewOrder {
                name: "Crash_dive".into(),
                group: "AnyManeuver",
                value: None,
            }],
            ..CrewCues::default()
        };
        let o = r.update(&g, &order, st, false);
        assert!(o.interrupt);
        assert_eq!(o.clips, ["X_s1p4", "X_turn_l"]);
        assert_eq!(g.states[r.state].name, "Stalker_Idle_Finish");
        assert_eq!(r.update(&g, &calm, st, true).clips, ["X_idle1"]);
        // The boat comes under attack: once, with the angry face.
        let prey = CrewCues {
            state: BoatState::Prey,
            ..CrewCues::default()
        };
        let o = r.update(&g, &prey, st, false);
        assert_eq!(
            (o.interrupt, o.clips.as_slice()),
            (true, &["X_s1p4".to_string()][..])
        );
        assert_eq!(r.expression, "ExpressionAngry");
        assert_eq!(r.update(&g, &prey, st, true).clips, ["X_idle_p"]);
        // A close charge shakes him; a weak one does not.
        let weak = CrewCues {
            state: BoatState::Prey,
            shock: Some(10.0),
            ..CrewCues::default()
        };
        assert!(r.update(&g, &weak, st, false).clips.is_empty());
        let hit = CrewCues {
            shock: Some(40.0),
            ..weak.clone()
        };
        assert_eq!(r.update(&g, &hit, st, false).clips, ["X_shake"]);
        // Back to normal duty.
        let o = r.update(&g, &calm, st, false);
        assert_eq!(o.clips, ["X_p4s1"]);
        assert_eq!(g.states[r.state].name, "Stalker_Idle");
    }

    #[test]
    fn talking_holds_a_waiting_state() {
        let g = StateGraph::decode(&body()).unwrap();
        let st = Station::Weapons;
        let mut r = GraphRunner::new(7);
        r.update(&g, &CrewCues::default(), st, true);
        let speaking = |started| CrewCues {
            speaking: vec![Speaking {
                station: st,
                phrase: "WeO_K_Yes_Sir".into(),
                time: 0.0,
                duration: 1.0,
                started,
                mouth: crate::crew::lips::MouthPose::REST,
            }],
            ..CrewCues::default()
        };
        // The line starts: he turns to the captain, then waits while he talks.
        assert_eq!(r.update(&g, &speaking(true), st, false).clips, ["X_turn_d"]);
        assert!(r.update(&g, &speaking(false), st, true).clips.is_empty());
        assert_eq!(g.states[r.state].name, "Stalker_Idle_Warning_Finish");
        // Done talking: he turns back.
        assert_eq!(
            r.update(&g, &CrewCues::default(), st, true).clips,
            ["X_turn_r"]
        );
    }

    /// Idle (0) → camera (1, `Camera on`: never taken) → back; a cheer on a hit; Prey (2) with a talk state (3)
    /// left by `TrueDebug`.
    fn reaction_graph() -> StateGraph {
        let mut b = b"\x00\x00\x00\x0fA;Bpump_x\x00".to_vec();
        b.extend(rec(STATE_TAG, &[0], &["Stalker_Idle"]));
        b.extend(rec(BRANCH_TAG, &[0, 1, 2], &["Camera", "on"]));
        b.extend(rec(ACTION_TAG, &[0, 0], &["PlayAnimIntr", "X_look"]));
        b.extend(rec(
            BRANCH_TAG,
            &[0, 0, 2],
            &["UboatState", "Hunter_Success"],
        ));
        b.extend(rec(
            ACTION_TAG,
            &[0, 1],
            &["FacialChangeSet", "ExpressionHappy"],
        ));
        b.extend(rec(ACTION_TAG, &[0, 1], &["PlayAnimIntr", "X_happy"]));
        b.extend(rec(
            BRANCH_TAG,
            &[0, 0, 2],
            &["UboatState", "Hunter_Failed"],
        ));
        b.extend(rec(ACTION_TAG, &[0, 2], &["PlayAnimIntr", "X_sad"]));
        b.extend(rec(BRANCH_TAG, &[0, 2, 2], &["UboatState", "Prey"]));
        b.extend(rec(ACTION_TAG, &[0, 3], &["PlayAnimIntr", "X_alarm"]));
        b.extend(rec(BRANCH_TAG, &[0, 0, 1000], &["true"]));
        b.extend(rec(ACTION_TAG, &[0, 4], &["PlayAnim", "X_idle"]));
        b.extend(rec(STATE_TAG, &[1], &["Stalker_WaitOrder"]));
        b.extend(rec(BRANCH_TAG, &[1, 0, 2], &["Camera", "off"]));
        b.extend(rec(ACTION_TAG, &[1, 0], &["PlayAnimIntr", "X_back"]));
        b.extend(rec(STATE_TAG, &[2], &["Prey_Idle"]));
        b.extend(rec(BRANCH_TAG, &[2, 3, 1000], &["true"]));
        b.extend(rec(ACTION_TAG, &[2, 0], &["PlayAnim", "X_talk"]));
        b.extend(rec(STATE_TAG, &[3], &["Prey_TalkToMega"]));
        b.extend(rec(BRANCH_TAG, &[3, 2, 1000], &["TrueDebug"]));
        b.extend(rec(ACTION_TAG, &[3, 0], &["PlayAnim", "X_done"]));
        StateGraph::decode(&b).expect("graph")
    }

    #[test]
    fn no_camera_reaction_outcomes_and_surface_shake() {
        let g = reaction_graph();
        let st = Station::Pump;
        let calm = CrewCues::default();
        let mut r = GraphRunner::new(5);
        assert_eq!(r.update(&g, &calm, st, true).clips, ["X_idle"]);
        // `Camera on` never holds: the player's eye is no cue (the camera never feeds
        // the world), so he stays idle however long the eye rests on him.
        for _ in 0..5 {
            assert!(r.update(&g, &calm, st, false).clips.is_empty());
            assert_eq!(g.states[r.state].name, "Stalker_Idle");
        }
        // A hit cheers, a miss saddens: one update each.
        let hit = CrewCues {
            outcome: Some(AttackOutcome::Success),
            ..CrewCues::default()
        };
        assert_eq!(r.update(&g, &hit, st, false).clips, ["X_happy"]);
        assert_eq!(r.expression, "ExpressionHappy");
        let miss = CrewCues {
            outcome: Some(AttackOutcome::Failed),
            ..CrewCues::default()
        };
        assert_eq!(r.update(&g, &miss, st, false).clips, ["X_sad"]);
        // Shaken surfaced: a graph without its own states takes it as Prey.
        let surface = CrewCues {
            state: BoatState::ReadyForShakeSurface,
            ..CrewCues::default()
        };
        assert_eq!(r.update(&g, &surface, st, false).clips, ["X_alarm"]);
        assert_eq!(g.states[r.state].name, "Prey_Idle");
        // `TrueDebug` leaves the talk state.
        assert_eq!(r.update(&g, &surface, st, true).clips, ["X_talk"]);
        assert_eq!(r.update(&g, &surface, st, true).clips, ["X_done"]);
        assert_eq!(g.states[r.state].name, "Prey_Idle");
        // Moods by compartment.
        let moody = CrewCues {
            moods: vec![CompartmentMood {
                compartment: 2,
                fatigue: 0.9,
                morale: 0.2,
            }],
            ..CrewCues::default()
        };
        assert_eq!(moody.mood(2).map(|m| m.fatigue), Some(0.9));
        assert!(moody.mood(1).is_none());
    }

    #[test]
    fn random_branches_are_reproducible() {
        let mut a = GraphRunner::new(3);
        let mut b = GraphRunner::new(3);
        let xs: Vec<f64> = (0..8).map(|_| a.random()).collect();
        let ys: Vec<f64> = (0..8).map(|_| b.random()).collect();
        assert_eq!(xs, ys);
        assert!(xs.iter().all(|x| (0.0..1.0).contains(x)));
    }
}
