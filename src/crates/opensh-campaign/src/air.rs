//! Campaign air cover (`documentation/campaign/air-patrols.md`, "Air patrols"): the air bases of the
//! campaign layers and the carriers at sea, their dated squadrons, and the air sessions of
//! `AirStrike.cfg` that send aircraft at the player's boat and at the units near her.
//!
//! Data:
//! - Air bases: layer units of `Type` 406 (land layer; `notes/formats/mis/README.md`) with their
//!   `CrewRating` (the base rating, Poor..Elite: `notes/content/rules/overview.md`) and entry
//!   and exit dates.
//! - Their classes' unit cfg (`data/Land/<folder>/<folder>.cfg`, `[AirGroup N]`
//!   `StartDate`, `EndDate`, `Squadron<k>Class`, `Squadron<k>No`; `notes/content/units/README.md`).
//! - `data/Cfg/AirStrike.cfg` `[AirStrikeSettings]` (`notes/content/rules/sim.md`): the
//!   session interval (`Logic Steps Between Air Sessions` × 91 s), the default strike
//!   probability, the night and base-rating modifiers, the maximum range, the increases on
//!   radio messages, detection and contact reports and their attenuation.
//! - The aircraft classes (`opensh_sim::data::UnitCatalog`): radius of action, type, cruise
//!   speed, and their cfg `[Loadout N]` names and kinds; the roster's class dates.
//!
//! One session is a pure function of the bases, the target list, the strike probabilities
//! and the light ([`AirCover::air_session`]; its rules *reference*); [`AirPatrols`] keeps
//! the session clock, the probabilities and the seed. The clock stands still while the
//! weather level at the boat is [`AIR_WEATHER_GATE`] or worse (*reference*).
//! [`AirSessionOptions`] holds OpenSH's opt-in switches: a softer weather term, a take-off
//! delay, direction finding and contact-report strikes, all off by default; with
//! [`AirPatrols::reactive`] (the extra `reactive_air_cover`) a sighting of the boat raises
//! the sessions' chance in its area for some days ([`SightingBoost`]).

mod cover;
pub mod large_target;
mod launch;
mod settings;

pub use cover::*;
pub use launch::*;
pub use settings::*;

use std::collections::{BTreeMap, BTreeSet};

use opensh_core::astro::{DayPhase, Observer, Refraction, UtcDateTime, sky_state};
use opensh_core::coords::{GeoPos, WorldPos};
use opensh_formats::ini::{Comments, Ini};
use opensh_sim::data::UnitCatalog;
use opensh_sim::mission::mis::{MisGroup, MisUnit, MisWaypoint};
use opensh_sim::state::ClassParams;
use opensh_vfs::Vfs;

use crate::campaign::Campaign;
use crate::layers::Window;
use crate::rng::{Purpose, Roll};
use crate::time::CampaignTime;

/// Mission `Type` of an air base (`opensh_sim::mission::AIR_BASE_TYPE`).
pub const AIR_BASE_TYPE: i64 = opensh_sim::mission::AIR_BASE_TYPE;
/// Radius of the detection area around the boat in which a launched aircraft searches (m;
/// *data*: the `AirStrike.cfg` comment's 10 km).
pub const DETECTION_RADIUS: f64 = 10_000.0;
/// Height of the air groups of generated missions (m; `crate::generated`). *Guess* within
/// the data's random air groups' 100..1500 m (`notes/formats/mis/README.md`); the sim's
/// default patrol height. The air sessions' strikes fly at [`ARRIVAL_HEIGHT_M`].
pub const PATROL_HEIGHT: f64 = 300.0;
/// Seconds of one logic step (*reference*: 91 s; the `AirStrike.cfg` comment says
/// "Logic Interval(90sec)", no key carries it).
pub const LOGIC_STEP_SECONDS: f64 = 91.0;
/// The weather level at the boat (the mission's `Fog` item, 0..3, 3 the rain level;
/// [`AirPatrols::fog_level`]) from which the session clock stands still (*reference*: 2).
pub const AIR_WEATHER_GATE: i64 = 2;
/// Most sessions run in one update after a long jump in time (older ones are skipped).
pub const MAX_SESSIONS_PER_UPDATE: i64 = 200;
/// Minutes from an air session to the aircraft appearing, least and most (rolled), with
/// [`AirSessionOptions::takeoff_delay`] on; off, they appear at the session. *Ours*, fitted
/// to the observer's estimate from play (2026-12-14, stock): aircraft arrive about 20–60
/// minutes after a trigger plus their flight time.
pub const TAKEOFF_DELAY_MIN: (f64, f64) = (15.0, 45.0);

/// How far from the target the aircraft of a raid appear, on the line towards their base (m;
/// *reference*: 41 km), and where they leave again.
pub const ARRIVAL_DISTANCE_M: f64 = 41_000.0;
/// Their speed on the way in, as a share of the class's cruise speed (*reference*: 80 %).
pub const ARRIVAL_SPEED_SHARE: f64 = 0.8;
/// Their height on the way in (m; *reference*: 100 m).
pub const ARRIVAL_HEIGHT_M: f64 = 100.0;
/// Their height on the way out, after the attack (m; *reference*: 1,500 m). The sim's
/// flight home keeps the route's height so far: the game is to hand this to it.
pub const LEAVE_HEIGHT_M: f64 = 1_500.0;
/// A naval base of the target's side this near the player's boat makes a raid big (m;
/// *reference*: 50 km, measured from the player's boat).
pub const NAVAL_RAID_RADIUS_M: f64 = 50_000.0;
/// The aircraft of a raid near a naval base of the target's side, fewest and most
/// (*reference*).
pub const NAVAL_RAID_SIZE: (u32, u32) = (8, 12);

/// Wind (m/s) up to which the weather keeps no aircraft down, and the wind that keeps them
/// all down ([`AirSessionOptions::weather`]). *Guesses* (`documentation/open-values.md`): a
/// fresh breeze is no bar to flying; a gale grounds flying boats and makes take-off and the
/// search impossible. The data's weather tops out at 15 m/s, where a third of the chance
/// stays.
pub const AIR_WIND: (f64, f64) = (10.0, 18.0);
/// Share of the sessions the heaviest rain or snow at the boat keeps down. *Guess.*
pub const AIR_RAIN_LOSS: f64 = 0.5;
/// Share of the sessions that launch under the cloud deck at the boat: broken cloud,
/// overcast, the low storm deck (`opensh_sim::weather::Conditions::deck` 0..2, linear
/// between). *Guesses*: a low ceiling hampers the search more than any cloud.
pub const AIR_DECK: [f64; 3] = [1.0, 0.85, 0.5];

/// Digits of the naval grid square that is one area of [`AirPatrols::sightings`]: the
/// two-digit square, 0.9° of latitude (about 100 km) tall (*ours*).
pub const SIGHTING_AREA_DIGITS: usize = 2;

/// OpenSH's reactive air cover (the extra `reactive_air_cover`; the game sets it from the
/// fidelity setting and the tunables `air.sighting_boost` and `air.sighting_decay_days`): a
/// sighting of the boat multiplies the air sessions' chance in its area by
/// [`Self::factor`], falling linearly to 1 over [`Self::decay_days`]. Only the chance moves:
/// the bases, their ranges and squadrons stay the data's.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SightingBoost {
    /// The factor on the chance at the sighting (`air.sighting_boost`, *guess*).
    pub factor: f64,
    /// Days over which it falls back to 1 (`air.sighting_decay_days`, *guess*).
    pub decay_days: f64,
}

impl SightingBoost {
    /// The factor on the chance `minutes` after a sighting: [`Self::factor`] at it, 1 from
    /// [`Self::decay_days`] on, and 1 before it.
    pub fn at(&self, minutes: f64) -> f64 {
        let span = self.decay_days * 1440.0;
        if minutes.is_nan() || minutes < 0.0 || span.is_nan() || span <= 0.0 || minutes >= span {
            return 1.0;
        }
        1.0 + (self.factor - 1.0) * (1.0 - minutes / span)
    }
}

/// The weather at the boat the enemy's aircraft would fly into (the game sets it before
/// each update from the weather there; not saved). The default is calm and clear.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct AirWeather {
    /// Wind (m/s).
    pub wind: f64,
    /// Rain or snow, intensity 0..1.
    pub precip: f64,
    /// The cloud deck 0 (broken) .. 2 (storm deck).
    pub deck: f64,
}

impl AirWeather {
    /// The share 0..1 of the sessions' chance this weather leaves: the wind's
    /// ([`AIR_WIND`], linear), the rain's ([`AIR_RAIN_LOSS`]) and the deck's ([`AIR_DECK`])
    /// together. Our rule: no set's data ties the air sessions to the weather (only GWX's
    /// fog, [`AirPatrols::grounding_fog_level`]). Besides this data-free factor the session
    /// clock pauses from weather level 2 (*reference*).
    pub fn factor(&self) -> f64 {
        let (lo, hi) = AIR_WIND;
        let wind = (1.0 - (self.wind - lo) / (hi - lo)).clamp(0.0, 1.0);
        let rain = 1.0 - AIR_RAIN_LOSS * self.precip.clamp(0.0, 1.0);
        let d = self.deck.clamp(0.0, 2.0);
        let k = (d.floor() as usize).min(1);
        let deck = AIR_DECK[k] + (AIR_DECK[k + 1] - AIR_DECK[k]) * (d - k as f64);
        let f = wind * rain * deck;
        if f.is_nan() { 1.0 } else { f }
    }
}

/// The air sessions of a patrol: call [`AirPatrols::update`] (or
/// [`AirPatrols::update_targets`]) as campaign time passes; it runs every session since the
/// last call and returns the aircraft launched.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct AirPatrols {
    seed: u64,
    /// Last session run (number of session intervals of running clock since the campaign
    /// epoch: campaign time less [`Self::paused_minutes`]).
    last: Option<i64>,
    /// Campaign time of the last update: the span to the next one runs the clock or, in
    /// bad weather ([`Self::weather_paused`]), not (saved; older saves load without it).
    last_update: Option<CampaignTime>,
    /// Minutes the session clock has stood still in bad weather since the campaign epoch
    /// (saved; older saves: 0).
    paused_minutes: i64,
    /// Current increases of the strike probability (percent points) by base side
    /// (index 0 neutral, 1 Allies, 2 Axis).
    increase: [f64; 3],
    /// The weather level at the boat (the mission's `Fog` item, 0..3; the game sets it
    /// before each update, not saved): from [`AIR_WEATHER_GATE`] on the span since the
    /// last update does not run the session clock.
    #[serde(skip)]
    pub fog_level: i64,
    /// From this fog level the sessions launch nothing, besides the clock's own stop at
    /// [`AIR_WEATHER_GATE`] (so only a lower level changes anything; not saved: the profile's
    /// `[CAMPAIGN WORLD] GroundingFogLevel`; GWX 2, from its manual, mod-pack
    /// documentation, clean-room rewrite, `gwx/kc-manual`: "aircraft do not fly from
    /// airbases in medium fog"; `None` in stock and OAE: the data has no fog term and the
    /// observer (2026-12-14) knows none: in fog aircraft fly but often do not find the boat).
    #[serde(skip)]
    pub grounding_fog_level: Option<i64>,
    /// A CAM ship ([`AirCover::is_cam_ship`]) launches once per mission and is then spent
    /// ([`Self::cam_spent`]); off, she is a carrier like any other (the profile's
    /// `[CAMPAIGN WORLD] CamOneFlight`, GWX; set from the profile when the patrol starts,
    /// not saved).
    #[serde(skip)]
    pub cam_one_flight: bool,
    /// The weather at the boat (wind, rain, the cloud deck; the game sets it before each
    /// update, not saved): with [`AirSessionOptions::weather`] it also lowers every chance
    /// ([`AirWeather::factor`]).
    #[serde(skip)]
    pub weather: AirWeather,
    /// The light at the boat (0..1, the sky's own sunlight,
    /// `opensh_sim::sensors::daylight::night_light`; the game sets it before each update,
    /// not saved): night under [`NIGHT_LIGHT`]. It holds for the sessions of the last
    /// session interval before the update; older ones, and every session while it is
    /// `None`, take the sun: night with the sun more than 6° under the horizon at the boat
    /// ([`is_night`], *ours*).
    #[serde(skip)]
    pub light: Option<f64>,
    /// The units within [`TARGET_RADIUS_M`] of the boat besides her (single units and group
    /// leaders, both sides; the game sets them before each update, not saved): with the
    /// boat, the sessions' targets.
    #[serde(skip)]
    pub nearby: Vec<AirTarget>,
    /// The behaviour OpenSH adds to the sessions (the game sets it from its settings; not
    /// saved; all off by default).
    #[serde(skip)]
    pub options: AirSessionOptions,
    /// Where the player's last contact report placed the enemy: with
    /// [`AirSessionOptions::report_strikes`] the sessions strike there while the player's
    /// side's increase lasts (saved; older saves load without it).
    pub friendly_target: Option<WorldPos>,
    /// Ships the player's last contact report counted at [`Self::friendly_target`]: that
    /// target's group size (saved; older saves: 1).
    pub friendly_target_ships: usize,
    /// The enemy's direction-finding fix of the player's last radio message: where it was
    /// sent. With [`AirSessionOptions::direction_finding`] the sessions strike at the boat
    /// there, not where she is, for [`Self::radio_fix_sessions`] more sessions (the stock
    /// readme, §5.6: the Allies' long-range direction finding sends air patrols to "the
    /// suspected area of the message source"), until the enemy detects the boat (saved;
    /// older saves load without it).
    pub radio_fix: Option<WorldPos>,
    /// Sessions the fix still stands: the radio message's increase over the attenuation
    /// (*our reading*: the fix lasts as long as the raise it brought; stock 30 / 10, three
    /// sessions).
    pub radio_fix_sessions: u32,
    /// Launches decided, waiting for their time ([`AirSessionOptions::takeoff_delay`];
    /// saved, so a loaded patrol launches them as the saved one would).
    pub pending: Vec<AirLaunch>,
    /// The CAM ships (the simulation's unit numbers, [`AirCover::is_cam_ship`]) whose one
    /// aircraft has flown this mission: they launch no more while
    /// [`Self::cam_one_flight`] holds (saved; older saves: none).
    pub cam_spent: BTreeSet<u32>,
    /// OpenSH's reactive air cover (the game sets it from the extra `reactive_air_cover`
    /// and the tunables; not saved): `None`, off.
    #[serde(skip)]
    pub reactive: Option<SightingBoost>,
    /// The enemy's latest sighting of the boat in each area (the naval grid square of
    /// [`SIGHTING_AREA_DIGITS`] digits), while [`Self::reactive`] lasts for it (saved when
    /// there are any; empty without the extra).
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub sightings: BTreeMap<String, CampaignTime>,
}

impl Default for AirPatrols {
    fn default() -> Self {
        Self::new(0)
    }
}

impl AirPatrols {
    /// A new session clock with a seed.
    pub fn new(seed: u64) -> Self {
        Self {
            seed,
            last: None,
            last_update: None,
            paused_minutes: 0,
            increase: [0.0; 3],
            fog_level: 0,
            grounding_fog_level: None,
            cam_one_flight: false,
            weather: AirWeather::default(),
            light: None,
            nearby: Vec::new(),
            options: AirSessionOptions::default(),
            friendly_target: None,
            friendly_target_ships: 1,
            radio_fix: None,
            radio_fix_sessions: 0,
            pending: Vec::new(),
            cam_spent: BTreeSet::new(),
            reactive: None,
            sightings: BTreeMap::new(),
        }
    }

    /// The enemy sighted the boat at `at` (map position) at `t`: with [`Self::reactive`] the
    /// sessions' chance in its area rises ([`Self::sightings`]); a later sighting there
    /// starts the rise again (it never adds up). Off, nothing is kept. True when noted.
    pub fn sighted(&mut self, at: WorldPos, t: CampaignTime) -> bool {
        if self.reactive.is_none() {
            return false;
        }
        let Some(area) = crate::grid::GridSquare::name_at(at.to_geo(), SIGHTING_AREA_DIGITS) else {
            return false;
        };
        let last = self.sightings.entry(area).or_insert(t);
        *last = (*last).max(t);
        true
    }

    /// The factor [`Self::reactive`] puts on a session's chance at `t` with the boat at `at`:
    /// by the latest sighting in her area before `t` ([`SightingBoost::at`]); 1 without the
    /// extra or a sighting there.
    pub fn sighting_factor(&self, at: WorldPos, t: CampaignTime) -> f64 {
        let Some(boost) = self.reactive else {
            return 1.0;
        };
        crate::grid::GridSquare::name_at(at.to_geo(), SIGHTING_AREA_DIGITS)
            .and_then(|area| self.sightings.get(&area))
            .map_or(1.0, |&seen| boost.at(t.0.saturating_sub(seen.0) as f64))
    }

    /// The player sent a radio message: the enemy's strike probability rises.
    pub fn radio_message_sent(&mut self, cover: &AirCover, player_side: i64) {
        self.raise_enemies(player_side, cover.settings.radio_increase);
    }

    /// The player sent a radio message from `at` (map position): the enemy's strike
    /// probability rises, and his direction finding fixes the message's source
    /// ([`Self::radio_fix`]; used with [`AirSessionOptions::direction_finding`]).
    pub fn radio_message_sent_at(&mut self, cover: &AirCover, player_side: i64, at: WorldPos) {
        self.radio_message_sent(cover, player_side);
        let s = &cover.settings;
        self.radio_fix = Some(at);
        self.radio_fix_sessions = if s.attenuation > 0.0 {
            (s.radio_increase / s.attenuation).ceil().clamp(1.0, 1000.0) as u32
        } else {
            1
        };
    }

    /// The enemy detected the player: its strike probability rises, and a radio fix gives
    /// way to the detection.
    pub fn player_detected(&mut self, cover: &AirCover, player_side: i64) {
        self.raise_enemies(player_side, cover.settings.detection_increase);
        self.radio_fix = None;
        self.radio_fix_sessions = 0;
    }

    /// The player reported `ships` ships at `at` by radio: the player's side's strike
    /// probability rises (it scores the sessions against the enemy's units near the boat);
    /// the report's place and size are kept for [`AirSessionOptions::report_strikes`].
    pub fn contact_report_sent(
        &mut self,
        cover: &AirCover,
        player_side: i64,
        at: WorldPos,
        ships: usize,
    ) {
        if let Some(v) = self.increase.get_mut(player_side.clamp(0, 2) as usize) {
            *v += cover.settings.contact_increase;
        }
        self.friendly_target = Some(at);
        self.friendly_target_ships = ships.max(1);
    }

    /// True while the weather at the boat stops the session clock ([`AIR_WEATHER_GATE`]).
    pub fn weather_paused(&self) -> bool {
        self.fog_level >= AIR_WEATHER_GATE
    }

    /// True when fog at the boat keeps the bases' aircraft down ([`Self::grounding_fog_level`]).
    pub fn grounded(&self) -> bool {
        self.grounding_fog_level
            .is_some_and(|level| self.fog_level >= level)
    }

    fn raise_enemies(&mut self, player_side: i64, by: f64) {
        for side in 1..=2 {
            if side != player_side {
                self.increase[side as usize] += by;
            }
        }
    }

    /// Strike probability (percent) of bases of `side`.
    pub fn percent(&self, cover: &AirCover, side: i64) -> f64 {
        cover.settings.default_percent + self.increase[side.clamp(0, 2) as usize]
    }

    /// Runs the sessions due up to `t` with the player's boat at `boat` (map position) of
    /// `player_side` (1 Allies, 2 Axis) and the units the game set in [`Self::nearby`] as
    /// targets; returns the launches in session, base and target order. The first call only
    /// starts the clock; the span from the last call does not run it while
    /// [`Self::weather_paused`].
    pub fn update(
        &mut self,
        cover: &AirCover,
        t: CampaignTime,
        boat: WorldPos,
        player_side: i64,
    ) -> Vec<AirLaunch> {
        self.update_with_carriers(cover, t, boat, player_side, &[])
    }

    /// [`Self::update`] with the carriers at sea in the bubble as more air bases: each
    /// session scores them as land bases (from their present place), and their launches
    /// carry [`AirLaunch::carrier`]. A CAM ship launches once per mission
    /// ([`Self::cam_spent`]): one aircraft, which does not land on her.
    pub fn update_with_carriers(
        &mut self,
        cover: &AirCover,
        t: CampaignTime,
        boat: WorldPos,
        player_side: i64,
        carriers: &[CarrierAtSea],
    ) -> Vec<AirLaunch> {
        let mut targets = vec![AirTarget::boat(boat, player_side)];
        targets.extend(self.nearby.iter().cloned());
        self.update_targets(cover, t, boat, &targets, player_side, carriers)
    }

    /// The sessions due up to `t` over an explicit target list (the player's boat among
    /// them, [`PLAYER_TARGET`]), with the player's boat at `boat`.
    pub fn update_targets(
        &mut self,
        cover: &AirCover,
        t: CampaignTime,
        boat: WorldPos,
        targets: &[AirTarget],
        player_side: i64,
        carriers: &[CarrierAtSea],
    ) -> Vec<AirLaunch> {
        let mut at_sea: Vec<(u32, AirBase)> = carriers
            .iter()
            .filter(|c| !(self.cam_one_flight && self.cam_spent.contains(&c.unit)))
            .filter_map(|c| Some((c.unit, cover.carrier_base(c)?)))
            .collect();
        let every = (cover.settings.session_seconds / 60.0).max(1.0);
        if let Some(prev) = self.last_update
            && self.weather_paused()
        {
            self.paused_minutes += (t.0 - prev.0).max(0);
        }
        self.last_update = Some(t);
        let paused = self.paused_minutes;
        let now = ((t.0 - paused) as f64 / every).floor() as i64;
        let Some(last) = self.last else {
            self.last = Some(now);
            return Vec::new();
        };
        // A last session ahead of the clock (a save made under a shorter session interval,
        // or time set back) restarts the count from now instead of waiting for it.
        let last = last.min(now);
        self.last = Some(now);
        let first = (last + 1).max(now - MAX_SESSIONS_PER_UPDATE + 1);
        for session in first..=now {
            let ts = CampaignTime((session as f64 * every).round() as i64 + paused);
            let list = self.session_targets(targets, player_side);
            let light = match self.light {
                Some(l) if (t.0 - ts.0) as f64 <= every => l,
                _ if is_night(ts, boat.to_geo()) => 0.0,
                _ => 1.0,
            };
            let place = Place {
                session,
                t: ts,
                boat,
                player_side,
                light,
            };
            let new = self.session(cover, &place, &list, &at_sea);
            let new = if self.cam_one_flight {
                self.spend_cam_flights(cover, new, &mut at_sea)
            } else {
                new
            };
            self.radio_fix_sessions = self.radio_fix_sessions.saturating_sub(1);
            if self.radio_fix_sessions == 0 {
                self.radio_fix = None;
            }
            self.pending.extend(new);
            for v in &mut self.increase {
                *v = (*v - cover.settings.attenuation).max(0.0);
            }
        }
        // Sightings whose rise has run out go (only under the extra: off, there are none).
        if let Some(boost) = self.reactive {
            let span = boost.decay_days * 1440.0;
            self.sightings
                .retain(|_, seen| ((t.0.saturating_sub(seen.0)) as f64) < span);
        }
        let (due, wait): (Vec<AirLaunch>, Vec<AirLaunch>) = std::mem::take(&mut self.pending)
            .into_iter()
            .partition(|l| l.at <= t);
        self.pending = wait;
        due
    }

    /// A session's launches with the CAM ships' rule: a CAM ship launches once per mission
    /// (*reference*), one aircraft that flies from where she is but does not land on her (no
    /// carrier: its home is the point it appeared at, where the flight ends, like a
    /// land-based raid's; *ours*); the ship is spent for the mission (kept in saves,
    /// *ours*), so her other launches of the session are dropped and she leaves `at_sea`.
    fn spend_cam_flights(
        &mut self,
        cover: &AirCover,
        launches: Vec<AirLaunch>,
        at_sea: &mut Vec<(u32, AirBase)>,
    ) -> Vec<AirLaunch> {
        let mut out = Vec::with_capacity(launches.len());
        for mut l in launches {
            if let Some(unit) = l.carrier
                && cover.is_cam_ship(&l.base.class)
            {
                if !self.cam_spent.insert(unit) {
                    continue;
                }
                l.carrier = None;
                l.count = CAM_AIRCRAFT;
            }
            out.push(l);
        }
        at_sea.retain(|(unit, _)| !self.cam_spent.contains(unit));
        out
    }

    /// The targets of one session: the list, the boat at the enemy's radio fix while it
    /// stands ([`AirSessionOptions::direction_finding`]), and the reported ships while the
    /// report's raise lasts ([`AirSessionOptions::report_strikes`]).
    fn session_targets(&self, targets: &[AirTarget], player_side: i64) -> Vec<AirTarget> {
        let mut list = targets.to_vec();
        if self.options.direction_finding
            && self.radio_fix_sessions > 0
            && let Some(fix) = self.radio_fix
        {
            for tg in list.iter_mut().filter(|tg| tg.key == PLAYER_TARGET) {
                tg.at = fix;
            }
        }
        if self.options.report_strikes
            && self.increase[player_side.clamp(0, 2) as usize] > 0.0
            && let Some(at) = self.friendly_target
        {
            list.push(AirTarget {
                key: REPORTED_TARGET,
                at,
                side: enemy_of(player_side),
                kind: TargetKind::Ship(-1),
                group: u32::try_from(self.friendly_target_ships).unwrap_or(u32::MAX),
            });
        }
        list
    }

    fn session(
        &self,
        cover: &AirCover,
        place: &Place,
        targets: &[AirTarget],
        carriers: &[(u32, AirBase)],
    ) -> Vec<AirLaunch> {
        let scale = if self.options.weather {
            self.weather.factor()
        } else {
            1.0
        } * self.sighting_factor(place.boat, place.t);
        if self.grounded() || scale <= 0.0 {
            return Vec::new();
        }
        let land = cover.bases.iter().enumerate().map(|(i, b)| SessionBase {
            key: i as u32,
            base: b,
            carrier: None,
        });
        let sea = carriers.iter().map(|(unit, b)| SessionBase {
            key: CARRIER_KEY + unit,
            base: b,
            carrier: Some(*unit),
        });
        let bases: Vec<SessionBase> = land.chain(sea).collect();
        let input = SessionInput {
            t: place.t,
            date: place.t.date_code(),
            player_at: place.boat,
            player_side: place.player_side,
            percent: [0, 1, 2].map(|side| self.percent(cover, side)),
            default_percent: cover.settings.default_percent,
            light: place.light,
            scale,
            bases: &bases,
            targets,
        };
        let (seed, session) = (self.seed, place.session as u64);
        let strikes = cover.air_session(&input, |base, target, n| {
            Roll::new(
                seed,
                Purpose::AirSession,
                &[session, u64::from(base), u64::from(target)],
            )
            .unit(n)
        });
        strikes
            .into_iter()
            .map(|s| {
                let b = &bases[s.base];
                let target = targets[s.target].key;
                let delay = if self.options.takeoff_delay {
                    let (lo, hi) = TAKEOFF_DELAY_MIN;
                    let u = Roll::new(
                        seed,
                        Purpose::AirLaunch,
                        &[session, u64::from(b.key), u64::from(target)],
                    )
                    .unit(0);
                    lo + u * (hi - lo)
                } else {
                    0.0
                };
                // Sent at reported ships: the class's anti-ship loadout (*our choice*).
                let loadout = if target == REPORTED_TARGET {
                    cover
                        .types
                        .get(&s.class.to_ascii_lowercase())
                        .and_then(|ty| ty.anti_ship_loadout.clone())
                } else {
                    s.loadout
                };
                AirLaunch {
                    key: (place.session, b.key),
                    target,
                    at: place.t.plus_minutes(delay),
                    base: b.base.clone(),
                    side: s.side,
                    cruise_ms: cover.cruise_ms(&s.class),
                    class: s.class,
                    unit_type: s.unit_type,
                    search_at: s.search_at,
                    chance: s.chance,
                    carrier: b.carrier,
                    target_at: Some(targets[s.target].at),
                    loadout,
                    count: s.count,
                }
            })
            .collect()
    }
}

/// One session's time and place.
struct Place {
    session: i64,
    t: CampaignTime,
    boat: WorldPos,
    player_side: i64,
    light: f64,
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod cam_tests;
