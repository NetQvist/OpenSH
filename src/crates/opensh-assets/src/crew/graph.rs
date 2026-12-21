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

    /// The clips a man plays after a report before he can take the next: from the first
    /// state that hears one (`HasExtMsg`), the `true` branch of the state it leads to, once
    /// he no longer talks (the watch officer turns back and raises his binoculars). Empty
    /// for a graph without them.
    pub fn clips_after_report(&self) -> impl Iterator<Item = &str> {
        self.states
            .iter()
            .flat_map(|s| &s.branches)
            .find(|b| b.condition_name() == "HasExtMsg")
            .and_then(|b| self.state_index(b.to))
            .map(|i| &self.states[i])
            .filter(|s| {
                s.branches
                    .iter()
                    .any(|b| b.condition_name() == "IsTalking" && b.to == s.id)
            })
            .and_then(|s| s.branches.iter().find(|b| b.condition_name() == "true"))
            .into_iter()
            .flat_map(|b| b.clips().map(|(c, _)| c))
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
/// the simulation, `documentation/rendering/animation-crew.md`).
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
    /// The time compression is above the data's `[TIME COMPRESSION] CharacterAnim` (a
    /// state): the clip playing runs to its end and holds, and the graphs' clip starts,
    /// interrupts and voice lines count as done at once (`CrewFigure::tick`).
    pub quick: bool,
    /// Crew life (the OpenSH+ extra `crew_life`, a state): men walk to and from their
    /// seats, tired men play their clips slower and faces show the moods. Off, men appear
    /// and go at their seats, clips play at speed 1 and faces follow the graphs alone.
    pub life: bool,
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

mod runner;
#[cfg(test)]
mod tests;

pub use runner::*;
