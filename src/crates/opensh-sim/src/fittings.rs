//! The boat's fittings that the mod packs' keys work: the radio (D/F) aerial, the
//! interior hatches, the flag and the crew mustered on deck, and the deck crew's waving
//! (`documentation/simulation/fittings.md`).
//!
//! The data names the commands, keys and their meaning only (the packs' keyboard files,
//! OAE's comments "open hatches", "crew on deck", "raise flags"; the packs' help files:
//! GWX "Open interior hatches", "Fully Raise Rotating DF Antenna", OAE "Open/close command
//! room hatch"; OAE's layout buttons "DF Antenna Up", "Flag Up"); what they do here is
//! what their models do in the packs' state graphs (`notes/formats/dat/unit-assembly.md`,
//! "Fittings"): each graph starts lowered (shut) and raises its part on its order, and its
//! other triggers raise or lower it too: depth orders, OAE's radio reports, hits,
//! collisions, manning the guns, silent running, telegraph orders and lying in port
//! (GWX's flag, [`set_harbour`]). A class's
//! [`FittingRules`] are read from its model's graphs at load (`data::load_unit_class`);
//! without graphs (stock) the packs' common ground holds: every depth order lowers the
//! aerial, the flag and the deck crew. *Our choice* on top: the flag and the crew on deck
//! need a surfaced boat and are taken in when she leaves the surface. Nothing else depends
//! on them (no data ties the radio to the aerial). Each fitting keeps the tick it last
//! changed, which times the model's clips; the wave its start and last end, which time the
//! deck figures' graphs.

use opensh_save::persist::join;
use opensh_save::{DocSection, Persist, SaveError};

use crate::command::{Command, EngineOrder, Order};
use crate::event::{SimEvent, SimEventKind};
use crate::guns::GunCommand;
use crate::physics::SubmarineParams;
use crate::state::{ClassParams, SimState, UnitClass, UnitId, UnitKind};
use crate::time::Tick;

/// A fitting the packs' keys raise and lower.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Fitting {
    /// The radio (D/F) aerial (OAE and GWX Shift+V / Ctrl+V).
    Aerial,
    /// The interior hatches (OAE Shift+H / Ctrl+H "command room hatch", GWX the same keys
    /// "interior hatches": the packs' help files).
    Hatches,
    /// The flag (OAE and GWX Shift+F / Ctrl+F).
    Flag,
    /// Crew mustered on the deck (OAE and GWX Shift+D / Ctrl+D).
    CrewOnDeck,
}

impl Fitting {
    /// Every fitting, in [`Fitting::index`] order.
    pub const ALL: [Fitting; 4] = [
        Fitting::Aerial,
        Fitting::Hatches,
        Fitting::Flag,
        Fitting::CrewOnDeck,
    ];

    /// Only a surfaced boat can raise (muster) it: the flag and the crew on deck.
    pub fn needs_surface(self) -> bool {
        matches!(self, Fitting::Flag | Fitting::CrewOnDeck)
    }

    /// A depth order takes it in (the packs' aerial, flag and deck-crew graphs; not the
    /// hatches').
    pub fn lowered_by_depth_orders(self) -> bool {
        self != Fitting::Hatches
    }

    /// Position in [`Fitting::ALL`] and [`Fittings::changed`].
    pub fn index(self) -> usize {
        match self {
            Fitting::Aerial => 0,
            Fitting::Hatches => 1,
            Fitting::Flag => 2,
            Fitting::CrewOnDeck => 3,
        }
    }
}

/// One boat's fittings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fittings {
    /// The radio aerial is up.
    pub aerial_up: bool,
    /// The hatches are open.
    pub hatches_open: bool,
    /// The flag is raised.
    pub flag_up: bool,
    /// Crew are mustered on the deck.
    pub crew_on_deck: bool,
    /// The tick each fitting last changed ([`Fitting::index`] order); `None`: never (it
    /// rests as modelled).
    pub changed: [Option<Tick>; 4],
    /// The deck crew wave (OAE's figures' graphs), since this tick; `None`: not waving.
    pub waving: Option<Tick>,
    /// The tick the deck crew's last wave ended (`None`: none since they came up).
    pub wave_ended: Option<Tick>,
    /// The boat lies in port (a home base or a foreign port; [`set_harbour`]).
    pub in_harbour: bool,
}

impl Default for Fittings {
    /// Everything lowered and shut, as the packs' graphs start.
    fn default() -> Self {
        Self {
            aerial_up: false,
            hatches_open: false,
            flag_up: false,
            crew_on_deck: false,
            changed: [None; 4],
            waving: None,
            wave_ended: None,
            in_harbour: false,
        }
    }
}

impl Fittings {
    /// Whether a fitting is up (open, mustered).
    pub fn is_up(&self, f: Fitting) -> bool {
        match f {
            Fitting::Aerial => self.aerial_up,
            Fitting::Hatches => self.hatches_open,
            Fitting::Flag => self.flag_up,
            Fitting::CrewOnDeck => self.crew_on_deck,
        }
    }

    /// Simulation seconds since fitting `f` last changed at time `now` (s); infinite if it
    /// never did.
    pub fn since(&self, f: Fitting, now: f64) -> f64 {
        self.changed[f.index()].map_or(f64::INFINITY, |t| (now - t.seconds()).max(0.0))
    }

    /// Sets a fitting; a change is stamped with `tick`. The crew going below or coming up
    /// ends their wave.
    fn set(&mut self, f: Fitting, up: bool, tick: Tick) {
        if self.is_up(f) == up {
            return;
        }
        match f {
            Fitting::Aerial => self.aerial_up = up,
            Fitting::Hatches => self.hatches_open = up,
            Fitting::Flag => self.flag_up = up,
            Fitting::CrewOnDeck => {
                self.crew_on_deck = up;
                self.waving = None;
                self.wave_ended = None;
            }
        }
        self.changed[f.index()] = Some(tick);
    }

    /// Starts (`up`) or ends the deck crew's wave at `tick`: only while they are on deck.
    fn wave(&mut self, up: bool, tick: Tick) {
        match (up, self.waving) {
            (true, None) if self.crew_on_deck => self.waving = Some(tick),
            (false, Some(_)) => {
                self.waving = None;
                self.wave_ended = Some(tick);
            }
            _ => {}
        }
    }

    /// Moves `target` as a rule says (`surfaced`: the boat is; the flag and the crew come
    /// up only then).
    fn apply(&mut self, target: FittingTarget, up: bool, surfaced: bool, tick: Tick) {
        match target {
            FittingTarget::Fitting(f) if up && f.needs_surface() && !surfaced => {}
            FittingTarget::Fitting(f) => self.set(f, up, tick),
            FittingTarget::Wave => self.wave(up, tick),
        }
    }

    /// Simulation seconds the deck crew's figures have run their graphs at time `now` (s),
    /// and when in that time their wave started: the figures start again at the crew's
    /// coming up or at the last wave's end, whichever is later (a figure's graph is back
    /// in its idle state then: `deck_crew::DeckFigure::advance`); `None` while they are
    /// below.
    pub fn deck_crew_clock(&self, now: f64) -> Option<DeckCrewClock> {
        if !self.crew_on_deck {
            return None;
        }
        let start = [self.changed[Fitting::CrewOnDeck.index()], self.wave_ended]
            .into_iter()
            .flatten()
            .max();
        let epoch = start.map_or(0.0, |t| t.seconds());
        Some(DeckCrewClock {
            epoch: start.map_or(0, |t| t.0),
            since: (now - epoch).max(0.0),
            wave: self.waving.map(|t| (t.seconds() - epoch).max(0.0)),
        })
    }
}

/// Where the deck crew's figures stand ([`Fittings::deck_crew_clock`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DeckCrewClock {
    /// The tick their run started (seeds their random choices, so a run differs from the
    /// last).
    pub epoch: u64,
    /// Seconds since then.
    pub since: f64,
    /// Seconds into the run their wave started, if they wave.
    pub wave: Option<f64>,
}

/// What sets a fitting going in the packs' graphs, as the simulation has it (the graphs'
/// conditions: `notes/formats/dat/unit-assembly.md`, "Fittings").
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FittingCue {
    /// A fitting's own order (`Command::Fitting`): raised (`Radio_operator`,
    /// `Weapons_officer`, …) or its end (`…_end`).
    Order(Fitting, bool),
    /// A depth order below the surface (`Crash_dive`, `Periscope_depth`, `Snorkel_depth`,
    /// `Dive`, `Set_depth`).
    DepthOrder,
    /// A radio report sent (OAE `Send_contact_report`, `Send_patrol_report`,
    /// `Report_weather`; [`Command::Report`]).
    Report,
    /// Guns manned (`Man_the_deck_gun`, `Man_the_flak_gun`, `Man_the_deck_and_flak_guns`).
    ManGuns,
    /// `Rig_for_silent_running`.
    SilentRunning,
    /// A telegraph order (`Ahead_slow`, `Ahead_one_third`, `Ahead_standard`, `Ahead_full`,
    /// `Ahead_flank`, …).
    Telegraph(EngineOrder),
    /// The boat is hit or damaged (`OnHitGreaterThan`, `TakingDamage`).
    Hit,
    /// The boat collided (`OnCollision`).
    Collision,
    /// The boat came into port (`UboatState InHarbor`, `InHarborNeutral`: GWX's flag;
    /// [`set_harbour`]).
    Harbour,
}

impl FittingCue {
    /// The cue of a graph condition (`condition`, `arg`), its officer orders resolved by
    /// `officer` (an order name → the fitting it raises); `None` for conditions the
    /// simulation has no cue for.
    pub fn of_condition(
        condition: &str,
        arg: &str,
        officer: impl Fn(&str) -> Option<Fitting>,
    ) -> Option<FittingCue> {
        let c = condition.trim();
        if c.eq_ignore_ascii_case("OnCollision") {
            return Some(FittingCue::Collision);
        }
        if c.eq_ignore_ascii_case("OnHitGreaterThan")
            || c.eq_ignore_ascii_case("HitPointsLostGreaterThan")
            || c.eq_ignore_ascii_case("TakingDamage")
            || (c.eq_ignore_ascii_case("UboatState")
                && arg.trim().eq_ignore_ascii_case("TakingDamage"))
        {
            return Some(FittingCue::Hit);
        }
        if c.eq_ignore_ascii_case("UboatState")
            && arg.trim().to_ascii_lowercase().starts_with("inharbor")
        {
            return Some(FittingCue::Harbour);
        }
        if !c.eq_ignore_ascii_case("Order") {
            return None;
        }
        let a = arg.trim().to_ascii_lowercase();
        Some(match a.as_str() {
            "crash_dive" | "periscope_depth" | "snorkel_depth" | "dive" | "set_depth" => {
                FittingCue::DepthOrder
            }
            "send_contact_report" | "send_patrol_report" | "report_weather" => FittingCue::Report,
            "man_the_deck_gun" | "man_the_flak_gun" | "man_the_deck_and_flak_guns" => {
                FittingCue::ManGuns
            }
            "rig_for_silent_running" => FittingCue::SilentRunning,
            "ahead_slow" => FittingCue::Telegraph(EngineOrder::Slow),
            "ahead_one_third" => FittingCue::Telegraph(EngineOrder::OneThird),
            "ahead_standard" => FittingCue::Telegraph(EngineOrder::Standard),
            "ahead_full" => FittingCue::Telegraph(EngineOrder::Full),
            "ahead_flank" => FittingCue::Telegraph(EngineOrder::Flank),
            "all_stop" => FittingCue::Telegraph(EngineOrder::Stop),
            _ => match a.strip_suffix("_end") {
                Some(o) => FittingCue::Order(officer(o)?, false),
                None => FittingCue::Order(officer(&a)?, true),
            },
        })
    }

    /// The cues of an order (a depth order only below the surface, guns only manned).
    pub fn of_command(command: Command) -> Option<FittingCue> {
        Some(match command {
            Command::CrashDive | Command::Snorkel(true) => FittingCue::DepthOrder,
            Command::Depth(d) if d > crate::physics::model::SURFACED_TOLERANCE => {
                FittingCue::DepthOrder
            }
            Command::Telegraph(o) => FittingCue::Telegraph(o),
            Command::SilentRunning(true) => FittingCue::SilentRunning,
            Command::Guns(GunCommand::Man { manned: true, .. }) => FittingCue::ManGuns,
            Command::Report(_) => FittingCue::Report,
            Command::Fitting { fitting, up } => FittingCue::Order(fitting, up),
            _ => return None,
        })
    }
}

/// What a cue moves: a fitting, or the deck crew's waving (OAE's `CoD_…` figure graphs).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FittingTarget {
    /// A fitting.
    Fitting(Fitting),
    /// The deck crew's wave.
    Wave,
}

/// One trigger of a graph: `cue` raises (`up`) or lowers `target`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FittingRule {
    /// What it moves.
    pub target: FittingTarget,
    /// Raises (starts) it, else lowers (ends) it.
    pub up: bool,
    /// On what.
    pub cue: FittingCue,
}

/// A boat class's fitting triggers (`SubmarineParams::fittings`), from its model's graphs
/// ([`FittingRules::of_model`]). A fitting's own order always works (the keys); these are
/// the other triggers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FittingRules {
    /// The triggers, without repeats.
    pub rules: Vec<FittingRule>,
    /// The model's deck figures: officers and men (*data*: OAE's placed `CoD_OF_…` and
    /// `CoD_CR_…` figure graphs, 3 and 16); `[0, 0]` for a model without figure graphs
    /// ([`Self::deck_men`]).
    pub deck_figures: [u8; 2],
}

/// Officers and men who go on deck where the model has no figure graphs (GWX's figures
/// are one static mesh, stock has none). *Guess.*
pub const DECK_MEN_WITHOUT_FIGURES: [u8; 2] = [1, 5];

impl Default for FittingRules {
    /// The packs' common ground (stock has no graphs): every depth order lowers the
    /// aerial, the flag and the deck crew.
    fn default() -> Self {
        FittingRules {
            rules: Fitting::ALL
                .into_iter()
                .filter(|&f| f != Fitting::Hatches)
                .map(|f| FittingRule {
                    target: FittingTarget::Fitting(f),
                    up: false,
                    cue: FittingCue::DepthOrder,
                })
                .collect(),
            deck_figures: [0, 0],
        }
    }
}

impl FittingRules {
    /// How many officers and men of the crew page go on deck with the crew: one per deck
    /// figure of the model, else [`DECK_MEN_WITHOUT_FIGURES`].
    pub fn deck_men(&self) -> [u8; 2] {
        if self.deck_figures == [0, 0] {
            DECK_MEN_WITHOUT_FIGURES
        } else {
            self.deck_figures
        }
    }

    /// The rules of a model's graphs: per fitting graph (`fittings::FittingPart`) and deck
    /// figure graph (`CoD_…`) its raising and lowering triggers
    /// (`opensh_assets::fittings::GraphTriggers`); officer orders are resolved by the
    /// fitting each graph raises on its first `Order`. The default without any fitting
    /// graph.
    pub fn of_model(
        vfs: &opensh_vfs::Vfs,
        cache: &mut opensh_assets::AssetCache,
        model: &opensh_assets::Model,
    ) -> FittingRules {
        use opensh_assets::deck_crew::DECK_FIGURE_GRAPH_PREFIX;
        use opensh_assets::fittings::{FittingPart, GraphTriggers};
        let mut graphs = Vec::new();
        let mut figures = [0u8; 2];
        for (_, name) in &model.graphs {
            let lower = name.to_ascii_lowercase();
            if let Some(kind) = lower.strip_prefix(DECK_FIGURE_GRAPH_PREFIX) {
                // One figure per placed graph (the groups fore, amidships and aft reuse
                // the names): `CoD_OF_…` an officer, every other figure (`CoD_CR_…`) a man.
                let k = usize::from(!kind.starts_with("of"));
                figures[k] = figures[k].saturating_add(1);
            }
            let target = match FittingPart::of_graph(name) {
                Some(FittingPart::Aerial) => FittingTarget::Fitting(Fitting::Aerial),
                Some(FittingPart::Flag) => FittingTarget::Fitting(Fitting::Flag),
                Some(FittingPart::DeckCrew) => FittingTarget::Fitting(Fitting::CrewOnDeck),
                Some(FittingPart::Hatch) => FittingTarget::Fitting(Fitting::Hatches),
                Some(FittingPart::Pennants) => continue,
                None if name
                    .to_ascii_lowercase()
                    .starts_with(DECK_FIGURE_GRAPH_PREFIX) =>
                {
                    FittingTarget::Wave
                }
                None => continue,
            };
            if let Some(g) = cache.state_graph(vfs, name) {
                graphs.push((target, GraphTriggers::of(&g)));
            }
        }
        FittingRules {
            deck_figures: figures,
            ..Self::of_triggers(&graphs)
        }
    }

    /// The rules of graphs' triggers (see [`Self::of_model`]).
    pub fn of_triggers(graphs: &[(FittingTarget, opensh_assets::fittings::GraphTriggers)]) -> Self {
        if graphs.is_empty() {
            return FittingRules::default();
        }
        // The order that raises each fitting (its officer's).
        let officers: Vec<(String, Fitting)> = graphs
            .iter()
            .filter_map(|(t, g)| match t {
                FittingTarget::Fitting(f) => g
                    .raise
                    .iter()
                    .find(|(c, _)| c.eq_ignore_ascii_case("Order"))
                    .map(|(_, a)| (a.trim().to_ascii_lowercase(), *f)),
                FittingTarget::Wave => None,
            })
            .collect();
        let officer = |o: &str| {
            officers
                .iter()
                .find(|(n, _)| n.eq_ignore_ascii_case(o))
                .map(|(_, f)| *f)
        };
        let mut rules: Vec<FittingRule> = Vec::new();
        for (target, g) in graphs {
            for (up, list) in [(true, &g.raise), (false, &g.lower)] {
                for (c, a) in list {
                    let Some(cue) = FittingCue::of_condition(c, a, officer) else {
                        continue;
                    };
                    // A fitting's own order is the key's (always carried out).
                    if matches!((cue, target), (FittingCue::Order(f, _), FittingTarget::Fitting(t)) if f == *t)
                    {
                        continue;
                    }
                    let rule = FittingRule {
                        target: *target,
                        up,
                        cue,
                    };
                    if !rules.contains(&rule) {
                        rules.push(rule);
                    }
                }
            }
        }
        FittingRules {
            rules,
            deck_figures: [0, 0],
        }
    }

    /// The moves of cue `cue`: target and up.
    fn on(&self, cue: FittingCue) -> impl Iterator<Item = (FittingTarget, bool)> + '_ {
        self.rules
            .iter()
            .filter(move |r| r.cue == cue)
            .map(|r| (r.target, r.up))
    }
}

/// The fittings of every unit (`SimState::fittings`).
#[derive(Debug, Clone, Default)]
pub struct FittingsState {
    rows: Vec<Fittings>,
}

impl FittingsState {
    /// Adds the row of a new unit.
    pub fn on_spawn(&mut self, _id: UnitId, _class: &UnitClass) {
        self.rows.push(Fittings::default());
    }

    /// The unit's fittings (the defaults for an unknown unit).
    pub fn get(&self, unit: UnitId) -> Fittings {
        self.rows.get(unit.index()).copied().unwrap_or_default()
    }
}

/// Carries out a [`Command::Fitting`] order of a submarine, and the triggers of every
/// order by the class's [`FittingRules`] (a depth order below the surface, a telegraph
/// order, silent running, manning the guns, a radio report, another fitting's order), which
/// move the fittings silently (the order is reported already).
pub fn apply_order(state: &mut SimState, order: Order, events: &mut Vec<SimEvent>) {
    let i = order.unit.index();
    if state
        .units
        .get(i)
        .is_none_or(|u| u.kind != UnitKind::Submarine)
    {
        return;
    }
    if let Command::Fitting { fitting, up } = order.command {
        let surfaced = SubmarineParams::surfaced(&state.bodies[i]);
        let tick = state.tick;
        let unit = order.unit;
        if up && fitting.needs_surface() && !surfaced {
            events.push(SimEvent {
                tick,
                kind: SimEventKind::FittingRefused { unit, fitting },
            });
            return;
        }
        let Some(row) = state.fittings.rows.get_mut(i) else {
            return;
        };
        row.set(fitting, up, tick);
        events.push(SimEvent {
            tick,
            kind: SimEventKind::FittingSet { unit, fitting, up },
        });
    }
    if let Some(cue) = FittingCue::of_command(order.command) {
        react(state, order.unit, cue);
    }
}

/// Moves unit `unit`'s fittings on `cue` by its class's rules.
fn react(state: &mut SimState, unit: UnitId, cue: FittingCue) {
    let i = unit.index();
    if i >= state.units.len() || i >= state.fittings.rows.len() {
        return;
    }
    let ClassParams::Submarine(p) = &state.class_of(unit).params else {
        return;
    };
    let moves: Vec<(FittingTarget, bool)> = p.fittings.on(cue).collect();
    if moves.is_empty() {
        return;
    }
    let surfaced = state.bodies.get(i).is_some_and(SubmarineParams::surfaced);
    let tick = state.tick;
    let row = &mut state.fittings.rows[i];
    for (target, up) in moves {
        row.apply(target, up, surfaced, tick);
    }
}

/// The triggers of the tick's events (from `first` on) by the boats' rules: a boat hit or
/// damaged (`Hit`), a collision (`Collision`). Runs after the damage step.
pub fn react_to_events(state: &mut SimState, first: usize, events: &[SimEvent]) {
    for e in events.get(first..).unwrap_or_default() {
        let (units, cue) = match e.kind {
            SimEventKind::Damaged { unit, .. }
            | SimEventKind::TorpedoHit { target: unit, .. }
            | SimEventKind::ShellHit { target: unit, .. }
            | SimEventKind::StoreHit { target: unit, .. }
            | SimEventKind::HomingTorpedoHit { target: unit, .. }
            | SimEventKind::AirTorpedoHit { target: unit, .. }
            | SimEventKind::LandShellHit { target: unit, .. } => {
                ([Some(unit), None], FittingCue::Hit)
            }
            SimEventKind::Collision { a, b, .. } => ([Some(a), Some(b)], FittingCue::Collision),
            _ => continue,
        };
        for unit in units.into_iter().flatten() {
            if state
                .units
                .get(unit.index())
                .is_some_and(|u| u.kind == UnitKind::Submarine)
            {
                react(state, unit, cue);
            }
        }
    }
}

/// The boat `unit` lies in port (`in_port`: docked at a home base or a foreign port, the
/// campaign's dock) or not: coming in moves its fittings by the class's
/// [`FittingCue::Harbour`] rules (GWX raises the flag). Only the arrival does it (*ours*:
/// the graph holds the condition while in port; here the player may lower the flag again
/// there); leaving changes nothing (no graph lowers on it).
pub fn set_harbour(state: &mut SimState, unit: UnitId, in_port: bool) {
    let Some(row) = state.fittings.rows.get_mut(unit.index()) else {
        return;
    };
    if row.in_harbour == in_port {
        return;
    }
    row.in_harbour = in_port;
    if in_port {
        react(state, unit, FittingCue::Harbour);
    }
}

/// Takes in the flag and the crew on deck of boats that left the surface (silently: the
/// dive is reported already).
pub fn update(state: &mut SimState) {
    let tick = state.tick;
    for (i, row) in state.fittings.rows.iter_mut().enumerate() {
        if (row.flag_up || row.crew_on_deck)
            && !state.bodies.get(i).is_some_and(SubmarineParams::surfaced)
        {
            row.set(Fitting::Flag, false, tick);
            row.set(Fitting::CrewOnDeck, false, tick);
        }
    }
}

impl Persist for Fittings {
    fn save(&self, s: &mut DocSection, key: &str) {
        self.aerial_up.save(s, &join(key, "aerial_up"));
        self.hatches_open.save(s, &join(key, "hatches_open"));
        self.flag_up.save(s, &join(key, "flag_up"));
        self.crew_on_deck.save(s, &join(key, "crew_on_deck"));
        self.changed.save(s, &join(key, "changed"));
        self.waving.save(s, &join(key, "waving"));
        self.wave_ended.save(s, &join(key, "wave_ended"));
        self.in_harbour.save(s, &join(key, "in_harbour"));
    }

    fn load(&mut self, s: &DocSection, key: &str) -> Result<(), SaveError> {
        self.aerial_up.load(s, &join(key, "aerial_up"))?;
        self.hatches_open.load(s, &join(key, "hatches_open"))?;
        self.flag_up.load(s, &join(key, "flag_up"))?;
        self.crew_on_deck.load(s, &join(key, "crew_on_deck"))?;
        // Saves without the change times: the fittings rest as they are.
        let changed = join(key, "changed");
        if (0..4).any(|i| s.get(&join(&changed, &i.to_string())).is_some()) {
            self.changed.load(s, &changed)?;
        }
        // Saves without the wave: the crew does not wave.
        for (name, v) in [
            ("waving", &mut self.waving),
            ("wave_ended", &mut self.wave_ended),
        ] {
            let k = join(key, name);
            if s.get(&k).is_some() || s.get(&join(&k, "0")).is_some() {
                v.load(s, &k)?;
            }
        }
        // Saves without it: at sea.
        let harbour = join(key, "in_harbour");
        if s.get(&harbour).is_some() {
            self.in_harbour.load(s, &harbour)?;
        }
        Ok(())
    }
}

/// Save of the fittings (`[sim fittings]`): per unit the four switches. Nothing is left
/// out.
impl Persist for FittingsState {
    fn save(&self, s: &mut DocSection, key: &str) {
        self.rows.save(s, &join(key, "rows"));
    }

    fn load(&mut self, s: &DocSection, key: &str) -> Result<(), SaveError> {
        self.rows.load(s, &join(key, "rows"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fittings_round_trip() {
        let mut a = FittingsState::default();
        a.rows.push(Fittings::default());
        a.rows.push(Fittings {
            aerial_up: true,
            hatches_open: true,
            flag_up: true,
            crew_on_deck: false,
            changed: [Some(Tick(40)), None, Some(Tick(7)), None],
            waving: Some(Tick(50)),
            wave_ended: Some(Tick(45)),
            in_harbour: true,
        });
        let mut b = FittingsState::default();
        assert_eq!(crate::save::round_trip(&a, &mut b).unwrap(), None);
        assert_eq!(b.rows, a.rows);
        assert!(b.get(UnitId(1)).aerial_up);
        assert!(!b.get(UnitId(7)).aerial_up);
    }

    #[test]
    fn the_aerial_and_the_interior_hatches_work_dived() {
        assert!(!Fitting::Aerial.needs_surface() && !Fitting::Hatches.needs_surface());
        for f in [Fitting::Flag, Fitting::CrewOnDeck] {
            assert!(f.needs_surface());
        }
        assert!(!Fitting::Hatches.lowered_by_depth_orders());
        let mut f = Fittings::default();
        assert!(!f.is_up(Fitting::Aerial));
        assert_eq!(f.since(Fitting::Flag, 10.0), f64::INFINITY);
        f.set(Fitting::Flag, true, Tick(20));
        assert!(f.is_up(Fitting::Flag));
        assert_eq!(f.since(Fitting::Flag, 3.0), 2.0);
        // Setting it again keeps the time of the change.
        f.set(Fitting::Flag, true, Tick(60));
        assert_eq!(f.changed[Fitting::Flag.index()], Some(Tick(20)));
        for (i, x) in Fitting::ALL.into_iter().enumerate() {
            assert_eq!(x.index(), i);
        }
    }

    #[test]
    fn graph_triggers_become_rules() {
        use opensh_assets::fittings::GraphTriggers;
        let t = |pairs: &[(&str, &str)]| -> Vec<(String, String)> {
            pairs
                .iter()
                .map(|(a, b)| (a.to_string(), b.to_string()))
                .collect()
        };
        let graphs = [
            (
                FittingTarget::Fitting(Fitting::Aerial),
                GraphTriggers {
                    raise: t(&[("Order", "Radio_operator"), ("Order", "Report_weather")]),
                    lower: t(&[("Order", "Dive"), ("Order", "Radio_operator_end")]),
                },
            ),
            (
                FittingTarget::Fitting(Fitting::Hatches),
                GraphTriggers {
                    raise: t(&[("Order", "Maneuver_officer")]),
                    lower: t(&[("Order", "Maneuver_officer_end")]),
                },
            ),
            (
                FittingTarget::Wave,
                GraphTriggers {
                    raise: t(&[("Order", "Ahead_slow")]),
                    lower: t(&[
                        ("OnHitGreaterThan", ""),
                        ("TakingDamage", ""),
                        ("Order", "Maneuver_officer_end"),
                        ("UboatState", "InHarbor"),
                    ]),
                },
            ),
        ];
        let r = FittingRules::of_triggers(&graphs);
        let has = |target, up, cue| r.rules.contains(&FittingRule { target, up, cue });
        let aerial = FittingTarget::Fitting(Fitting::Aerial);
        assert!(has(aerial, true, FittingCue::Report));
        assert!(has(aerial, false, FittingCue::DepthOrder));
        // The own orders are the keys', not rules; another graph's officer is resolved.
        assert!(!r.rules.iter().any(|x| matches!(
            (x.target, x.cue),
            (FittingTarget::Fitting(f), FittingCue::Order(g, _)) if f == g
        )));
        assert!(has(
            FittingTarget::Wave,
            false,
            FittingCue::Order(Fitting::Hatches, false)
        ));
        assert!(has(FittingTarget::Wave, false, FittingCue::Hit));
        assert_eq!(
            r.rules.iter().filter(|x| x.cue == FittingCue::Hit).count(),
            1,
            "no repeats"
        );
        // GWX's flag up in port (both harbour states, one rule).
        let flag = [(
            FittingTarget::Fitting(Fitting::Flag),
            GraphTriggers {
                raise: t(&[
                    ("Order", "Watch_officer"),
                    ("UboatState", "InHarbor"),
                    ("UboatState", "InHarborNeutral"),
                ]),
                lower: t(&[("Order", "Watch_officer_end")]),
            },
        )];
        let f = FittingRules::of_triggers(&flag);
        assert_eq!(
            f.rules,
            vec![FittingRule {
                target: FittingTarget::Fitting(Fitting::Flag),
                up: true,
                cue: FittingCue::Harbour,
            }]
        );
        // No graphs: the depth orders lower all but the hatches.
        let d = FittingRules::of_triggers(&[]);
        assert_eq!(d, FittingRules::default());
        assert_eq!(d.rules.len(), 3);
    }

    #[test]
    fn the_wave_needs_the_crew_on_deck_and_restarts_their_run() {
        let mut f = Fittings::default();
        f.wave(true, Tick(5));
        assert_eq!(f.waving, None, "nobody on deck");
        assert_eq!(f.deck_crew_clock(1.0), None);
        f.set(Fitting::CrewOnDeck, true, Tick(10));
        f.wave(true, Tick(30));
        let c = f.deck_crew_clock(Tick(50).seconds()).expect("on deck");
        assert_eq!(c.epoch, 10);
        assert!((c.wave.unwrap() - (Tick(30).seconds() - Tick(10).seconds())).abs() < 1e-9);
        f.wave(false, Tick(60));
        let c = f.deck_crew_clock(Tick(70).seconds()).unwrap();
        assert_eq!((c.epoch, c.wave), (60, None));
        f.set(Fitting::CrewOnDeck, false, Tick(80));
        assert_eq!((f.waving, f.wave_ended), (None, None));
    }
}
