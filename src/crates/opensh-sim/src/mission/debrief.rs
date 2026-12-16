//! The debriefing of a mission (`documentation/game/patrols.md`, "Debriefing"): what the data's
//! end-of-mission page shows (the menu layout's `Page final`, strings 575..584: the
//! summary lines "Mission ended", tonnage sunk and units lost per side, starting and ending
//! crew; primary and secondary objectives with Incomplete / Complete / Failed) plus the
//! player's kills and the renown of the completed objectives.
//!
//! Built from a state with a mission script ([`Debriefing::of`]); the game passes the end
//! reason when the player leaves.

use super::script::{CrewCount, EndReason, Importance, KillRecord, MissionStatus, ObjectiveStatus};
use crate::state::{Side, SimState, UnitId, UnitKind};

/// One objective as the debriefing lists it.
#[derive(Debug, Clone, PartialEq)]
pub struct DebriefObjective {
    /// The text.
    pub name: String,
    /// Primary (else listed with the secondary ones).
    pub primary: bool,
    /// Its state.
    pub status: ObjectiveStatus,
    /// `RenownAwarded`.
    pub renown: f64,
}

/// Per-side totals in the order of the summary lines: Allied, Axis, Neutral.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct SideTotals {
    /// Allies.
    pub allied: f64,
    /// Axis.
    pub axis: f64,
    /// Neutral.
    pub neutral: f64,
}

impl SideTotals {
    fn add(&mut self, side: Side, v: f64) {
        match side {
            Side::Allies => self.allied += v,
            Side::Axis => self.axis += v,
            Side::Neutral => self.neutral += v,
        }
    }

    /// The three values in summary order.
    pub fn values(&self) -> [f64; 3] {
        [self.allied, self.axis, self.neutral]
    }
}

/// Everything the debriefing shows.
#[derive(Debug, Clone, PartialEq)]
pub struct Debriefing {
    /// Mission title.
    pub title: String,
    /// The mission's status at the end.
    pub status: MissionStatus,
    /// Why it ended (`None`: still running, e.g. the summary opened mid-mission).
    pub end: Option<EndReason>,
    /// Game time played, seconds.
    pub elapsed: f64,
    /// Objectives shown to the player, primary first, each group in file order.
    pub objectives: Vec<DebriefObjective>,
    /// Ships, boats and aircraft the player destroyed, in order.
    pub kills: Vec<KillRecord>,
    /// The class cfg's `RenownAwarded` of each of [`Self::kills`] (same order).
    pub kill_awards: Vec<f64>,
    /// Tons sunk per side (every ship and boat lost, whoever sank it).
    pub tonnage_sunk: SideTotals,
    /// Units lost per side (ships, boats and aircraft).
    pub units_lost: SideTotals,
    /// The player's crew at the start.
    pub crew_start: CrewCount,
    /// The player's crew now.
    pub crew_end: CrewCount,
    /// Renown of the completed objectives.
    pub renown: f64,
}

impl Debriefing {
    /// The debriefing of `state`'s mission at its current tick; `end` overrides the end
    /// reason recorded by the script (the player quitting). `None` without a script. With
    /// several player boats (multiplayer) the kills are the whole pack's and the crews the
    /// first boat's; [`Self::of_boat`] gives one boat's.
    pub fn of(state: &SimState, end: Option<EndReason>) -> Option<Debriefing> {
        Self::build(state, end, None)
    }

    /// [`Self::of`] of player boat `boat` of a multiplayer battle: the kills credited to
    /// it (`MissionScript::killer`) and its crew at the start and now; the objectives,
    /// totals and renown are the pack's.
    pub fn of_boat(state: &SimState, end: Option<EndReason>, boat: UnitId) -> Option<Debriefing> {
        Self::build(state, end, Some(boat))
    }

    fn build(state: &SimState, end: Option<EndReason>, boat: Option<UnitId>) -> Option<Debriefing> {
        let s = state.mission.as_deref()?;
        let (primary, other): (Vec<_>, Vec<_>) = s
            .objectives
            .iter()
            .filter(|o| o.shown)
            .partition(|o| o.importance == Importance::Primary);
        let objectives = primary
            .into_iter()
            .chain(other)
            .map(|o| DebriefObjective {
                name: o.name.clone(),
                primary: o.importance == Importance::Primary,
                status: o.status,
                renown: o.renown,
            })
            .collect();
        let mut tonnage_sunk = SideTotals::default();
        let mut units_lost = SideTotals::default();
        for k in &s.kills {
            units_lost.add(k.side, 1.0);
            if matches!(k.kind, UnitKind::Ship | UnitKind::Submarine) {
                tonnage_sunk.add(k.side, k.tonnage);
            }
        }
        let kills: Vec<KillRecord> = s
            .kills
            .iter()
            .enumerate()
            .filter(|(i, k)| match boat {
                None => k.by_player,
                Some(b) => s.killer(*i) == Some(b),
            })
            .map(|(_, k)| k.clone())
            .collect();
        let kill_awards = kills
            .iter()
            .map(|k| s.renown_awarded(state, k.unit))
            .collect();
        let ended = s.ended;
        let end = end.or(ended.map(|(r, _)| r));
        let until = ended.map_or(state.tick, |(_, t)| t);
        Some(Debriefing {
            title: s.title.clone(),
            status: s.status,
            end,
            elapsed: until.seconds(),
            objectives,
            kills,
            kill_awards,
            tonnage_sunk,
            units_lost,
            crew_start: match boat {
                None => s.crew_start,
                Some(b) => s.crew_start_of(b),
            }
            .unwrap_or_default(),
            crew_end: CrewCount::of(state, boat.or(state.player())),
            renown: s.renown(),
        })
    }

    /// A fingerprint of what [`Self::of`] reads apart from the clock: the objectives
    /// shown and their states, the kills, the mission's state and end, the crews at the
    /// start and now. A publisher rebuilds the debriefing only when it changes (building
    /// one clones the texts); [`Self::elapsed`] of a running mission is then older than
    /// the state, see [`Self::at`]. `None` without a script. No allocation.
    pub fn revision(state: &SimState) -> Option<u64> {
        use std::hash::{Hash, Hasher};
        let s = state.mission.as_deref()?;
        let mut h = std::collections::hash_map::DefaultHasher::new();
        for o in &s.objectives {
            (o.shown, o.status).hash(&mut h);
        }
        s.kills.len().hash(&mut h);
        (s.status, s.ended, s.crew_start).hash(&mut h);
        CrewCount::of(state, state.player()).hash(&mut h);
        // The other boats of a multiplayer battle (none in single play).
        for b in s.players().skip(1) {
            CrewCount::of(state, Some(b)).hash(&mut h);
        }
        Some(h.finish())
    }

    /// This debriefing with the time played up to `now` if the mission still runs (a
    /// debriefing kept since [`Self::revision`] last changed).
    pub fn at(&self, now: crate::time::Tick) -> Debriefing {
        let mut d = self.clone();
        if d.end.is_none() {
            d.elapsed = now.seconds();
        }
        d
    }

    /// Tons the player sank.
    pub fn player_tonnage(&self) -> f64 {
        self.kills.iter().fold(0.0, |sum, k| sum + k.tonnage)
    }

    /// The values of the summary lines after "Mission ended", in the data's order (string
    /// 582): Allied, Axis, Neutral tonnage sunk; Allied, Axis, Neutral units lost; the
    /// crew lines formatted like the observed page ("23 healthy, 0 wounded, 0 dead").
    pub fn summary_values(&self) -> Vec<String> {
        let crew = |c: CrewCount| {
            format!(
                "{} healthy, {} wounded, {} dead",
                c.healthy, c.wounded, c.dead
            )
        };
        let mut v: Vec<String> = self
            .tonnage_sunk
            .values()
            .into_iter()
            .chain(self.units_lost.values())
            .map(|x| format!("{:.0}", x.max(0.0)))
            .collect();
        v.push(crew(self.crew_start));
        v.push(crew(self.crew_end));
        v
    }

    /// A plain-text report (logs, headless runs).
    pub fn to_text(&self) -> String {
        let mut out = format!(
            "Mission {}: {:?}{}\n",
            if self.title.is_empty() {
                "(untitled)"
            } else {
                &self.title
            },
            self.status,
            self.end
                .map_or(String::new(), |e| format!(" (ended: {e:?})"))
        );
        out.push_str(&format!("Time played: {:.0} s\n", self.elapsed));
        for o in &self.objectives {
            out.push_str(&format!(
                "  [{}] {:?}: {}\n",
                if o.primary { "primary" } else { "secondary" },
                o.status,
                o.name
            ));
        }
        for k in &self.kills {
            out.push_str(&format!(
                "  sunk {} ({}), {:.0} t at {:.0} s\n",
                k.name,
                k.class,
                k.tonnage,
                k.tick.seconds()
            ));
        }
        let t = self.tonnage_sunk;
        let l = self.units_lost;
        out.push_str(&format!(
            "Tonnage sunk: Allied {:.0}, Axis {:.0}, Neutral {:.0}; units lost: {:.0}/{:.0}/{:.0}\n",
            t.allied, t.axis, t.neutral, l.allied, l.axis, l.neutral
        ));
        out.push_str(&format!("Renown: {:.0}\n", self.renown));
        out
    }
}
