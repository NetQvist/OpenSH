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
            changes: 0,
            fog_run: u32::from(start.fog > 0),
            storm_run: u32::from(is_storm(&start)),
            forced: Vec::new(),
            sea_built: (now.sea_wind_speed, now.sea_wind_heading_deg),
            applied: (f64::NAN, f64::NAN),
            last_update: None,
            field: field::FieldState::default(),
            held: None,
        };
        w.applied = (w.visibility_m(), now.cloud_cover);
        w
    }

    /// Sets the region (sea type, month 1..12): snow and the patrol's climate.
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

    /// The region's conditions now (without the fronts of [`field`]).
    pub fn conditions(&self) -> &Conditions {
        &self.now
    }

    /// How strongly the fronts vary the weather: [`field::PATROL_AMPLITUDE`] in a patrol,
    /// [`field::MISSION_AMPLITUDE`] in a mission whose weather may change, 0 (one weather
    /// everywhere) when it is fixed.
    pub fn field_amplitude(&self) -> f64 {
        if self.held.is_some() {
            return 0.0;
        }
        match self.rules.drift {
            Drift::Patrol => field::PATROL_AMPLITUDE,
            Drift::Mission if self.rules.changes() => field::MISSION_AMPLITUDE,
            Drift::Mission => 0.0,
        }
    }

    /// The conditions at world position `x`/`z` (m): the fronts' ([`field`]), then the fog
    /// patches (`opensh_core::fog_patches`; none under held weather).
    pub fn conditions_at(&self, x: f64, z: f64) -> Conditions {
        if self.held.is_some() {
            return self.now;
        }
        let p = DVec2::new(x, z);
        let fronts = self.fronts_at(p);
        match self.field.patch_anchor {
            Some(_) => field::with_patches(&fronts, &self.field.patches(1.0), p),
            None => fronts,
        }
    }

    /// The conditions at `p` from the fronts alone (no fog patches).
    pub(super) fn fronts_at(&self, p: DVec2) -> Conditions {
        let k = self.field_amplitude();
        if k == 0.0 {
            return self.now;
        }
        field::apply(&self.now, k * self.field.anomaly(p))
    }

    /// Whether the conditions differ by position: fronts, or fog patches once anchored (not
    /// under held weather).
    pub fn varies_by_position(&self) -> bool {
        self.held.is_none() && (self.field_amplitude() > 0.0 || self.field.patch_anchor.is_some())
    }

    /// The fog patches now, as patchy as the fog of the fronts here (at the player): what
    /// the renderer draws (`WeatherView::fog_patches`). None under held weather.
    pub fn fog_patches(&self) -> opensh_core::fog_patches::FogPatches {
        if self.held.is_some() {
            return opensh_core::fog_patches::FogPatches::NONE;
        }
        let fog = self.fronts_at(self.field.at).fog_visibility_m;
        self.field
            .patches(opensh_core::fog_patches::patchiness(fog))
    }

    /// The conditions "here": at the player's position at the last update.
    pub fn here(&self) -> Conditions {
        self.conditions_at(self.field.at.x, self.field.at.y)
    }

    /// Sea-level visibility (m) at world position `x`/`z`.
    pub fn visibility_at(&self, x: f64, z: f64) -> f64 {
        self.visibility_of(&self.conditions_at(x, z))
    }

    /// The field's running state.
    pub fn field(&self) -> &field::FieldState {
        &self.field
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
        Precipitation::of_mission(level, self.sea_type, self.month)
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
            runs: (self.fog_run, self.storm_run),
            region: (self.sea_type, self.month),
            last_update: self.last_update.map(|t| t.0),
            field: self.field,
        }
    }

    /// Weather resumed from a save under `rules`.
    pub fn restore(rules: WeatherRules, s: &SavedWeather) -> Self {
        let mut w = Self::new(s.start, rules).with_region(s.region.0, s.region.1);
        w.target = s.target;
        w.now = s.now;
        w.next_change = s.next_change.map(Tick);
        w.changes = s.changes;
        (w.fog_run, w.storm_run) = s.runs;
        w.last_update = s.last_update.map(Tick);
        w.field = s.field;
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
            fog_patches: self.fog_patches(),
            night: crate::sensors::factors::NightLook::NONE,
        }
    }

    /// The target conditions of the target levels (the sea's wind is the wind's).
    pub(super) fn target_conditions(&self) -> Conditions {
        Conditions::settled(&self.target)
    }

    /// Draws the target of change number `n` (1 = the first).
    pub(super) fn draw(
        &self,
        seed: u64,
        n: u64,
        limit: Option<BadWeatherLimit>,
    ) -> (Levels, u32, u32) {
        let r = |salt: u64| roll(seed, n, salt);
        let cur = self.target;
        let mut next = match self.rules.drift {
            Drift::Mission => {
                let s = self.start;
                let rules = self.rules;
                let wind = if rules.wind == Variation::None {
                    cur.wind_speed
                } else {
                    let step = (2.0 * r(7) - 1.0) * rules.wind.wind_step();
                    let reach = rules.wind.wind_reach();
                    (cur.wind_speed + step).clamp(
                        (s.wind_speed - reach).max(0.0),
                        (s.wind_speed + reach).min(MAX_WIND),
                    )
                };
                Levels {
                    fog: step_level(cur.fog, s.fog, 3, rules.fog, r(1), r(2)),
                    clouds: step_level(cur.clouds, s.clouds, 2, rules.clouds, r(3), r(4)),
                    precip: step_level(cur.precip, s.precip, 2, rules.precip, r(5), r(6)),
                    wind_speed: wind,
                    wind_heading_deg: cur.wind_heading_deg,
                }
            }
            Drift::Patrol => patrol_step(&cur, climate(self.sea_type, self.month), &r),
        };
        next.wind_speed = (clean_wind(next.wind_speed) * 10.0).round() / 10.0;
        let mut fog_run = if next.fog > 0 { self.fog_run + 1 } else { 0 };
        let mut storm_run = if is_storm(&next) {
            self.storm_run + 1
        } else {
            0
        };
        if let Some(limit) = limit {
            if fog_run > limit.fog_intervals.max(1) {
                next.fog = 0;
                fog_run = 0;
            }
            if storm_run > limit.storm_intervals.max(1) {
                next.wind_speed = next.wind_speed.min(STORM_BREAK_WIND);
                next.precip = next.precip.min(1);
                storm_run = 0;
            }
        }
        (next, fog_run, storm_run)
    }

    /// Takes `levels` as the new target; an event when the weather turns noticeably.
    pub(super) fn retarget(&mut self, levels: Levels, tick: Tick, events: &mut Vec<SimEvent>) {
        let before = severity(&self.target);
        let fog_before = self.target.fog > 0;
        self.target = Levels {
            wind_speed: clean_wind(levels.wind_speed),
            wind_heading_deg: clean_heading(levels.wind_heading_deg),
            fog: levels.fog.clamp(0, 3),
            clouds: levels.clouds.clamp(0, 2),
            precip: levels.precip.clamp(0, 2),
        };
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
