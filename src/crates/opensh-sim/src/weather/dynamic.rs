//! The changing weather: its state over the patrol, by position, held and forced, saved.

use super::*;

impl DynamicWeather {
    /// Weather starting settled at `start` under `rules`.
    pub fn new(start: Levels, rules: WeatherRules) -> Self {
        let start = Levels {
            wind_speed: clean_wind(start.wind_speed),
            wind_heading_deg: clean_heading(start.wind_heading_deg),
            ..start
        };
        let now = Conditions::settled(&start);
        let mut w = Self {
            rules,
            start,
            target: start,
            now,
            sea_type: None,
            month: None,
            next_change: None,
            last_change: None,
            changes: 0,
            walk: Walk::default(),
            forced: Vec::new(),
            sea_built: (now.sea_wind_speed, now.sea_wind_heading_deg),
            applied: (f64::NAN, f64::NAN),
            port_near: None,
            forced_target: false,
            last_update: None,
            held: None,
        };
        w.applied = (w.visibility_m(), now.cloud_cover);
        w
    }

    /// Sets the region (sea type, month 1..12): the patrol's climate.
    pub fn with_region(mut self, sea_type: Option<i64>, month: Option<u32>) -> Self {
        self.set_region(sea_type, month);
        self
    }

    /// See [`DynamicWeather::with_region`] (a patrol moving into another region or month).
    pub fn set_region(&mut self, sea_type: Option<i64>, month: Option<u32>) {
        self.sea_type = sea_type;
        self.month = month;
        // The start's values are the caller's: written again only once they move.
        if !self.applied.0.is_nan() {
            self.applied.0 = self.visibility_m();
        }
    }

    /// The region: sea type and month 1..12.
    pub fn region(&self) -> (Option<i64>, Option<u32>) {
        (self.sea_type, self.month)
    }

    /// The rules.
    pub fn rules(&self) -> &WeatherRules {
        &self.rules
    }

    /// The start levels.
    pub fn start(&self) -> &Levels {
        &self.start
    }

    /// The levels the weather is turning to.
    pub fn levels(&self) -> &Levels {
        &self.target
    }

    /// The region's conditions now.
    pub fn conditions(&self) -> &Conditions {
        &self.now
    }

    /// The conditions at world position `x`/`z` (m): the region's everywhere (no fronts or
    /// patches; `documentation/simulation/sensors-light-weather.md`).
    pub fn conditions_at(&self, _x: f64, _z: f64) -> Conditions {
        self.now
    }

    /// The conditions "here": the region's.
    pub fn here(&self) -> Conditions {
        self.now
    }

    /// Sea-level visibility (m) at world position `x`/`z`: the region's.
    pub fn visibility_at(&self, _x: f64, _z: f64) -> f64 {
        self.visibility_of(&self.now)
    }

    /// Weather changes so far.
    pub fn changes(&self) -> u64 {
        self.changes
    }

    /// When the next change is due (`None` before the first update or with fixed weather).
    pub fn next_change(&self) -> Option<Tick> {
        self.next_change
    }

    /// What falls here now.
    pub fn precipitation(&self) -> Precipitation {
        self.precipitation_of(&self.here())
    }

    pub(super) fn precipitation_of(&self, c: &Conditions) -> Precipitation {
        if let Some(h) = self.held {
            return if c.precip_intensity > 0.0 {
                h.precipitation()
            } else {
                Precipitation::None
            };
        }
        let level = i64::from(c.precip_intensity > 0.0);
        Precipitation::of_level(level)
    }

    /// Sea-level visibility here now (m), the mapping the renderer draws with
    /// (`opensh_core::visibility`).
    pub fn visibility_m(&self) -> f64 {
        self.visibility_of(&self.here())
    }

    pub(super) fn visibility_of(&self, c: &Conditions) -> f64 {
        visibility::effective_visibility_m(
            c.fog_visibility_m,
            self.precipitation_of(c),
            c.precip_intensity,
            c.wind_speed,
        )
    }

    /// The sea state of the sea's wind here now.
    pub fn sea_state(&self) -> SeaState {
        let here = self.here();
        sea::sea_state(&Levels {
            wind_speed: here.sea_wind_speed,
            wind_heading_deg: here.sea_wind_heading_deg,
            ..Levels::default()
        })
    }

    /// Forces the target to `levels` at `at` (or at once if already past): tools,
    /// scripted changes. The conditions still follow at their rates.
    pub fn force(&mut self, at: Tick, levels: Levels) {
        let i = self.forced.partition_point(|(t, _)| *t <= at);
        self.forced.insert(i, (at, levels));
    }

    /// Holds the weather at `held` (pinned at once, kept until released), or with `None`
    /// releases it: the conditions then return to the natural weather at their rates
    /// ([`held`]).
    pub fn hold(&mut self, held: Option<HeldWeather>) {
        self.held = held.map(HeldWeather::clean);
    }

    /// The values held by the debug panel, if any.
    pub fn held(&self) -> Option<HeldWeather> {
        self.held
    }

    /// The forced changes still to come (time, levels).
    pub fn forced(&self) -> &[(Tick, Levels)] {
        &self.forced
    }

    /// The state a save keeps.
    pub fn saved(&self) -> SavedWeather {
        SavedWeather {
            start: self.start,
            target: self.target,
            now: self.now,
            next_change: self.next_change.map(|t| t.0),
            changes: self.changes,
            walk: self.walk,
            last_change: self.last_change.map(|t| t.0),
            region: (self.sea_type, self.month),
            last_update: self.last_update.map(|t| t.0),
        }
    }

    /// Weather resumed from a save under `rules`.
    pub fn restore(rules: WeatherRules, s: &SavedWeather) -> Self {
        let mut w = Self::new(s.start, rules).with_region(s.region.0, s.region.1);
        w.target = s.target;
        w.now = s.now;
        w.next_change = s.next_change.map(Tick);
        w.changes = s.changes;
        w.walk = s.walk;
        w.last_change = s.last_change.map(Tick);
        w.last_update = s.last_update.map(Tick);
        w.sea_built = (f64::NAN, f64::NAN);
        w.applied = (f64::NAN, f64::NAN);
        w
    }

    /// The view for the snapshot (`sea`: the simulation's sea state).
    pub fn view(&self, sea: Option<SeaState>) -> WeatherView {
        WeatherView {
            levels: self.target,
            conditions: self.here(),
            precipitation: self.precipitation(),
            visibility_m: self.visibility_m(),
            sea,
            sea_type: self.sea_type,
            month: self.month,
            changing: self.rules.changes() || !self.forced.is_empty() || self.held.is_some(),
            held: self.held,
            night: crate::sensors::factors::NightLook::NONE,
            season: 0.0,
        }
    }

    /// The target conditions of the target levels (the sea's wind is the wind's).
    pub(super) fn target_conditions(&self) -> Conditions {
        Conditions::settled(&self.target)
    }

    /// Walks to the target of change number `n` (1 = the first) at `now` under `rule`, with
    /// the place's least wind `floor` ([`walk_step`]).
    pub(super) fn draw(
        &self,
        seed: u64,
        n: u64,
        rule: &WeatherRule,
        floor: f64,
        now: Tick,
    ) -> (Levels, Walk) {
        let r = |salt: u64| roll(seed, n, salt);
        let (mut next, walk) = walk_step(&self.target, self.walk, rule, floor, now, &r);
        next.wind_speed = (clean_wind(next.wind_speed) * 10.0).round() / 10.0;
        (next, walk)
    }

    /// Takes `levels` as the new target; an event when the weather turns noticeably.
    pub(super) fn retarget(&mut self, levels: Levels, tick: Tick, events: &mut Vec<SimEvent>) {
        let before = severity(&self.target);
        let level_before = self.target.fog;
        let fog_before = level_before > 0;
        self.target = Levels {
            wind_speed: clean_wind(levels.wind_speed),
            wind_heading_deg: clean_heading(levels.wind_heading_deg),
            fog: levels.fog.clamp(0, 3),
            clouds: levels.clouds.clamp(0, 2),
            precip: levels.precip.clamp(0, 2),
        };
        if self.target.fog != level_before {
            events.push(SimEvent {
                tick,
                kind: SimEventKind::WeatherLevelChanged {
                    from: level_before,
                    to: self.target.fog,
                },
            });
        }
        let fog = self.target.fog > 0;
        if fog != fog_before {
            events.push(SimEvent {
                tick,
                kind: SimEventKind::FogChanged { fog },
            });
        }
        let delta = severity(&self.target) - before;
        if delta.abs() >= REPORT_SEVERITY {
            events.push(SimEvent {
                tick,
                kind: SimEventKind::WeatherChanged {
                    worse: delta > 0.0,
                    levels: self.target,
                },
            });
        }
    }
}
