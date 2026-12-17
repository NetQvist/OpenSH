//! Campaign air cover (`documentation/campaign/air-patrols.md`, "Air patrols"): the air bases of the
//! campaign layers, their dated squadrons, and the air sessions of `AirStrike.cfg` that
//! launch patrol aircraft at the player's area.
//!
//! Data:
//! - Air bases: layer units of `Type` 406 (land layer; `notes/formats/mis/README.md`) with their
//!   `CrewRating` (the base rating, Poor..Elite: `notes/content/rules/overview.md`) and entry
//!   and exit dates.
//! - Their classes' unit cfg (`data/Land/<folder>/<folder>.cfg`, `[AirGroup N]`
//!   `StartDate`, `EndDate`, `Squadron<k>Class`, `Squadron<k>No`; `notes/content/units/README.md`).
//! - `data/Cfg/AirStrike.cfg` `[AirStrikeSettings]` (`notes/content/rules/sim.md`): the
//!   session interval (`Logic Steps Between Air Sessions` × 90 s), the default strike
//!   probability, the night and base-rating modifiers, the maximum range, the increases on
//!   radio messages and detection and their attenuation. The file's own comment gives the
//!   session algorithm: bases in range by their aircraft's range; per base a coverage factor
//!   from the range of each aircraft type and the 10 km detection area around the boat,
//!   multiplied by the current probability against that side, the night factor, the base's
//!   competence and a close-to-base factor; then the roll.
//! - The aircraft classes (`opensh_sim::data::UnitCatalog`): radius of action, type,
//!   anti-submarine loadout.
//!
//! The exact coverage and close-to-base formulas are not in the data; OpenSH's are marked
//! *guess* below.

mod cover;
pub mod large_target;
mod launch;
mod settings;

pub use cover::*;
pub use launch::*;
pub use settings::*;

use std::collections::BTreeMap;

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
use crate::world::reports::{ContactSizes, RadioContacts};

/// Mission `Type` of an air base (`opensh_sim::mission::AIR_BASE_TYPE`).
pub const AIR_BASE_TYPE: i64 = opensh_sim::mission::AIR_BASE_TYPE;
/// Radius of the detection area around the boat in which a launched aircraft searches (m;
/// *data*: the `AirStrike.cfg` comment's 10 km).
pub const DETECTION_RADIUS: f64 = 10_000.0;
/// Height at which launched patrols fly (m). *Guess* within the data's random air groups'
/// 100..1500 m (`notes/formats/mis/README.md`); the sim's default patrol height.
pub const PATROL_HEIGHT: f64 = 300.0;
/// Seconds of one logic step (*data*: the `AirStrike.cfg` comment, "Logic Interval(90sec)").
pub const LOGIC_STEP_SECONDS: f64 = 90.0;
/// Most sessions run in one update after a long jump in time (older ones are skipped).
pub const MAX_SESSIONS_PER_UPDATE: i64 = 200;
/// The coverage term is the share of the best striker's radius left over the target to
/// this power. *Ours*, fitted to the observer's estimates from play (2026-12-14, stock: the
/// Bay of Biscay 0–2 aircraft a day in 1939–41, about 3–6 in 1943; the mid-Atlantic
/// almost none in 1940–42; the Channel, the approaches to Britain and Gibraltar busy from
/// the start): `tests/it/real_campaign.rs`, `real_campaign_air_by_place_and_year`.
pub const COVERAGE_POWER: i32 = 2;
/// Minutes from an air session's launch decision to the aircraft leaving its base, least
/// and most (rolled). *Ours*, fitted to the observer's estimate from play (2026-12-14, stock):
/// aircraft arrive about 20–60 minutes after a trigger plus their flight time.
pub const TAKEOFF_DELAY_MIN: (f64, f64) = (15.0, 45.0);

/// How far from the target the aircraft of a raid appear, on the line towards their base (m;
/// twoteam/behaviour_spec_two_team.md 4.7 (A): about 41 km), and where they leave again.
pub const ARRIVAL_DISTANCE_M: f64 = 41_000.0;
/// Their speed on the way in, as a share of the class's cruise speed
/// (twoteam/behaviour_spec_two_team.md 4.7 (A): about 80 %).
pub const ARRIVAL_SPEED_SHARE: f64 = 0.8;
/// A target this near an enemy naval base draws a big raid (m; twoteam/behaviour_spec_two_team.md 4.7 (A): about 50 km).
pub const NAVAL_RAID_RADIUS_M: f64 = 50_000.0;
/// The aircraft of a raid near an enemy naval base, fewest and most (twoteam/behaviour_spec_two_team.md 4.7 (A)).
pub const NAVAL_RAID_SIZE: (u32, u32) = (8, 12);

/// Wind (m/s) up to which the weather keeps no aircraft down, and the wind that keeps them
/// all down. *Guesses* (`documentation/open-values.md`): a fresh breeze is no bar to
/// flying; a gale grounds flying boats and makes take-off and the search impossible. The
/// data's weather tops out at 15 m/s, where a third of the sessions still launch.
pub const AIR_WIND: (f64, f64) = (10.0, 18.0);
/// Share of the sessions the heaviest rain or snow at the boat keeps down. *Guess.*
pub const AIR_RAIN_LOSS: f64 = 0.5;
/// Share of the sessions that launch under the cloud deck at the boat: broken cloud,
/// overcast, the low storm deck (`opensh_sim::weather::Conditions::deck` 0..2, linear
/// between). *Guesses*: a low ceiling hampers the search more than any cloud.
pub const AIR_DECK: [f64; 3] = [1.0, 0.85, 0.5];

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
    /// fog, [`AirPatrols::grounding_fog_level`]).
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

/// The air sessions of a patrol: call [`AirPatrols::update`] as campaign time passes; it
/// runs every session since the last call and returns the aircraft launched at the player.
#[derive(Debug, Clone, PartialEq)]
pub struct AirPatrols {
    seed: u64,
    /// Last session run (number of session intervals since the campaign epoch).
    last: Option<i64>,
    /// Current increases of the strike probability (percent points) by base side
    /// (index 0 neutral, 1 Allies, 2 Axis).
    increase: [f64; 3],
    /// The mission fog level at the boat (0..3; the game sets it before each update, not
    /// saved).
    pub fog_level: i64,
    /// From this fog level the sessions launch nothing (not saved: the profile's
    /// `[CAMPAIGN WORLD] GroundingFogLevel`; GWX 2, from its manual, mod-pack
    /// documentation, clean-room rewrite, `gwx/kc-manual`: "aircraft do not fly from
    /// airbases in medium fog"; `None` in stock and OAE: the data has no fog term and the
    /// observer (2026-12-14) knows none: in fog aircraft fly but often do not find the boat).
    pub grounding_fog_level: Option<i64>,
    /// The weather at the boat (wind, rain, the cloud deck; the game sets it before each
    /// update, not saved): it lowers every base's chance ([`AirWeather::factor`]).
    pub weather: AirWeather,
    /// Where the player's last contact report placed the enemy: the friendly bases' sessions
    /// search there while the friendly side's increase lasts (saved; older saves load
    /// without it).
    pub friendly_target: Option<WorldPos>,
    /// Ships the player's last contact report counted at [`Self::friendly_target`]: the
    /// friendly flights grow with them ([`large_target`]; saved; older saves: 1).
    pub friendly_target_ships: usize,
    /// The enemy's direction-finding fix of the player's last radio message: where it was
    /// sent. The enemy's sessions search there, not at the boat, for [`Self::radio_fix_sessions`]
    /// more sessions (the stock readme, §5.6: the Allies' long-range direction finding sends
    /// air patrols to "the suspected area of the message source"), until the enemy detects
    /// the boat (saved; older saves load without it).
    pub radio_fix: Option<WorldPos>,
    /// Sessions the fix still stands: the radio message's increase over the attenuation
    /// (*our reading*: the fix lasts as long as the raise it brought; stock 30 / 10, three
    /// sessions).
    pub radio_fix_sessions: u32,
    /// Launches decided, waiting for their take-off ([`TAKEOFF_DELAY_MIN`]; saved, so a
    /// loaded patrol launches them as the saved one would).
    pub pending: Vec<AirLaunch>,
}

opensh_save::persist_struct!(AirPatrols {
    seed,
    last,
    increase,
    pending [if_saved "n"],
    friendly_target [if_saved],
    friendly_target_ships [if_saved],
    radio_fix [if_saved],
    radio_fix_sessions [if_saved],
} [skip: fog_level, grounding_fog_level, weather]);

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
            increase: [0.0; 3],
            fog_level: 0,
            grounding_fog_level: None,
            weather: AirWeather::default(),
            friendly_target: None,
            friendly_target_ships: 1,
            radio_fix: None,
            radio_fix_sessions: 0,
            pending: Vec::new(),
        }
    }

    /// The player sent a radio message: the enemy's strike probability rises.
    pub fn radio_message_sent(&mut self, cover: &AirCover, player_side: i64) {
        self.raise_enemies(player_side, cover.settings.radio_increase);
    }

    /// The player sent a radio message from `at` (map position): the enemy's strike
    /// probability rises, and his direction finding fixes the message's source: his
    /// sessions search there while the raise lasts ([`Self::radio_fix`]).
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

    /// The enemy detected the player: its strike probability rises, and its sessions search
    /// at the boat again (a radio fix gives way to the detection).
    pub fn player_detected(&mut self, cover: &AirCover, player_side: i64) {
        self.raise_enemies(player_side, cover.settings.detection_increase);
        self.radio_fix = None;
        self.radio_fix_sessions = 0;
    }

    /// The player sent a contact report of ships at `at`: the friendly side's strike
    /// probability rises, and while it stands the friendly bases' sessions send aircraft
    /// there (the observer, 2026-12-14: a contact report brings friendly aircraft; their
    /// attack on ships is the simulation's, which has none yet). `ships`: how many the
    /// report counts (a large target draws more aircraft, [`large_target`]).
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

    /// Runs the sessions due up to `t` against the player at `target` (map position; the
    /// enemy's radio fix instead while it stands, [`Self::radio_fix`]) of `player_side`
    /// (1 Allies, 2 Axis); returns the launches in session and base order.
    /// The first call only starts the clock.
    pub fn update(
        &mut self,
        cover: &AirCover,
        t: CampaignTime,
        target: WorldPos,
        player_side: i64,
    ) -> Vec<AirLaunch> {
        self.update_with_carriers(cover, t, target, player_side, &[])
    }

    /// [`Self::update`] with the carriers at sea in the bubble as more air bases: each
    /// session rolls for them as for a land base (the same chance, from their present
    /// place), and their launches carry [`AirLaunch::carrier`].
    pub fn update_with_carriers(
        &mut self,
        cover: &AirCover,
        t: CampaignTime,
        target: WorldPos,
        player_side: i64,
        carriers: &[CarrierAtSea],
    ) -> Vec<AirLaunch> {
        let at_sea: Vec<(u32, AirBase)> = carriers
            .iter()
            .filter_map(|c| Some((c.unit, cover.carrier_base(c)?)))
            .collect();
        let every = (cover.settings.session_seconds / 60.0).max(1.0);
        let now = (t.0 as f64 / every).floor() as i64;
        let Some(last) = self.last else {
            self.last = Some(now);
            return Vec::new();
        };
        self.last = Some(now);
        let first = (last + 1).max(now - MAX_SESSIONS_PER_UPDATE + 1);
        for session in first..=now {
            let ts = CampaignTime((session as f64 * every).round() as i64);
            // The enemy searches at his fix of the last radio message while it stands.
            let search = match self.radio_fix {
                Some(fix) if self.radio_fix_sessions > 0 => fix,
                _ => target,
            };
            // The boat alone is a single target.
            let target = Target {
                at: search,
                ships: 1,
            };
            let mut new = self.session(cover, session, ts, target, player_side, &at_sea);
            self.radio_fix_sessions = self.radio_fix_sessions.saturating_sub(1);
            if self.radio_fix_sessions == 0 {
                self.radio_fix = None;
            }
            if self.increase[player_side.clamp(0, 2) as usize] > 0.0
                && let Some(at) = self.friendly_target
            {
                // Sent at reported ships: bombs, not depth charges (the class's anti-ship
                // loadout, *our choice*; `opensh_sim::air` keeps depth charges for boats).
                let target = Target {
                    at,
                    ships: self.friendly_target_ships,
                };
                let friendly = self
                    .session(cover, session, ts, target, enemy_of(player_side), &[])
                    .into_iter()
                    .map(|mut l| {
                        l.loadout = cover
                            .types
                            .get(&l.class.to_ascii_lowercase())
                            .and_then(|ty| ty.anti_ship_loadout.clone());
                        l
                    });
                new.extend(friendly);
            }
            self.pending.extend(new);
            for v in &mut self.increase {
                *v = (*v - cover.settings.attenuation).max(0.0);
            }
        }
        let (due, wait): (Vec<AirLaunch>, Vec<AirLaunch>) = std::mem::take(&mut self.pending)
            .into_iter()
            .partition(|l| l.at <= t);
        self.pending = wait;
        due
    }

    fn session(
        &self,
        cover: &AirCover,
        session: i64,
        t: CampaignTime,
        target: Target,
        player_side: i64,
        carriers: &[(u32, AirBase)],
    ) -> Vec<AirLaunch> {
        let Target { at: target, ships } = target;
        let date = t.date_code();
        let night = is_night(t, target.to_geo());
        let mut out = Vec::new();
        let weather = self.weather.factor();
        if self.grounded() || weather <= 0.0 {
            return out;
        }
        let land = cover
            .bases
            .iter()
            .enumerate()
            .map(|(i, b)| (i as u32, None, b));
        let sea = carriers
            .iter()
            .map(|(unit, b)| (CARRIER_KEY + unit, Some(*unit), b));
        for (i, carrier, base) in land.chain(sea) {
            if !base.window.contains(t) {
                continue;
            }
            let side = cover.side_of(base, date);
            if side == 0 || side == player_side {
                continue;
            }
            let d = base.position.horizontal_distance(target);
            let chance =
                cover.launch_chance(base, date, d, self.percent(cover, side), night) * weather;
            if chance <= 0.0 {
                continue;
            }
            let roll = Roll::new(self.seed, Purpose::AirSession, &[session as u64, i as u64]);
            if roll.unit(0) >= chance {
                continue;
            }
            let strikers = cover.strikers(base, date, d);
            let total: u32 = strikers.iter().map(|(_, n)| n).sum();
            let pick = Roll::new(self.seed, Purpose::AirLaunch, &[session as u64, i as u64]);
            let mut k = (pick.unit(2) * f64::from(total.max(1))) as u32;
            let Some((ty, available)) = strikers.iter().find(|(_, n)| {
                if k < *n {
                    true
                } else {
                    k -= n;
                    false
                }
            }) else {
                continue;
            };
            let (de, dn) = pick.in_disc(DETECTION_RADIUS);
            let [e, n, _] = target.to_mission();
            let (lo, hi) = TAKEOFF_DELAY_MIN;
            let delay = lo + pick.unit(4) * (hi - lo);
            out.push(AirLaunch {
                key: (session, i),
                at: t.plus_minutes(delay),
                base: base.clone(),
                side,
                class: ty.class.clone(),
                unit_type: ty.unit_type,
                search_at: WorldPos::from_mission(e + de, n + dn, 0.0),
                chance,
                carrier,
                loadout: None,
                cruise_ms: cover.cruise_ms(&ty.class),
                count: large_target::raid_size(
                    self.seed,
                    session,
                    i,
                    &cover.contact_sizes,
                    ships,
                    large_target::Reach {
                        distance_m: d,
                        radius_m: ty.radius_m,
                        near_enemy_naval_base: cover.near_enemy_naval_base(target, side, date, t),
                    },
                    *available,
                ),
            });
        }
        out
    }
}

#[cfg(test)]
mod tests;
