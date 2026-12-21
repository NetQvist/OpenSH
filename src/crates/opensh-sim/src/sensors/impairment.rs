//! The enemy's acoustic impairment (`documentation/simulation/sensor-factors.md`,
//! "Impairment totals"): one hydrophone total and one sonar total per player boat, worked out
//! once at the start of each acoustic update from that boat and the world ([`compute`]) and
//! read by every enemy listener's passes (no per-pair work, nothing shared is written):
//!
//! total = 1 + year × (charges + shallow water + near surface + thermal layer) + out of charges
//!
//! An enemy (computer-controlled) listener reads the totals of the boat it listens for
//! ([`Impairment::against`]): its sonar's `Detection time` × the sonar total, its
//! `Sensitivity` and `Lose time` ÷ it, its hydrophone's `Noise factor` × the hydrophone total
//! (`acoustic::AcousticFamily::impaired`). The player's own sets get nothing from it. Every
//! value comes from the data set's global tuning file (`SensorFactors`, *data*); stock and
//! GWX carry none, so every total is 1 and nothing changes.
//!
//! The state the totals need between ticks ([`ImpairmentState`]: the ring of detonations,
//! the count of empty fire calls and the blinding's end) lives in the acoustic state and is
//! saved with it.

use super::factors::{DepthEffect, SensorFactors, ThermalRegion};
use crate::state::{SimState, UnitId};
use crate::time::{DT, Tick};
use crate::tunables::Tunable;

/// Detonations the charge ring remembers at once; a new one overwrites the slot whose
/// disturbance ends first. *Reference.*
pub const CHARGE_RING_SLOTS: usize = 32;
/// The term added to both totals (after the year factor) while the escorts are blinded for
/// want of charges. *Reference.*
pub const BLIND_TERM: f64 = 1000.0;
/// The wind (m/s) at which the near-surface hydrophone share is full (the tunable
/// `sensors.near_surface_max_wind`; the data has no such key). *Reference.*
pub const NEAR_SURFACE_MAX_WIND: f64 = 15.0;

/// A hydrophone value and a sonar value: the terms and the totals.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pair {
    /// For the enemy's hydrophones.
    pub hydrophone: f64,
    /// For the enemy's sonars.
    pub sonar: f64,
}

impl Pair {
    /// No term.
    pub const ZERO: Pair = Pair {
        hydrophone: 0.0,
        sonar: 0.0,
    };
    /// No impairment: the totals of a set without any of the file's values.
    pub const ONE: Pair = Pair {
        hydrophone: 1.0,
        sonar: 1.0,
    };

    fn add(self, o: Pair) -> Pair {
        Pair {
            hydrophone: self.hydrophone + o.hydrophone,
            sonar: self.sonar + o.sonar,
        }
    }

    fn scale(self, k: f64) -> Pair {
        Pair {
            hydrophone: self.hydrophone * k,
            sonar: self.sonar * k,
        }
    }
}

/// The disturbance of the water after a depth charge goes off (the global tuning file:
/// "Duration water disturbance of hydrophone and sonar after DC (sec)", "Fading point of
/// duration water disturbance DC (% of Duration)", "Effect of disturbance of Hydrophone / Sonar
/// per DC", "Effect of disturbance of Hydrophone uboat per DC"; under "Switch impact DC
/// Explosions on sensors on or off").
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ChargeDisturbance {
    /// How long one detonation disturbs the water (s).
    pub duration: f64,
    /// The share (0..1) of the duration after which its effect starts to fade.
    pub fading_point: f64,
    /// Each live detonation adds this to the enemy hydrophone term ...
    pub hydrophone: f64,
    /// ... and this to the enemy sonar term.
    pub sonar: f64,
    /// The file's per-charge value for the boat's own hydrophone: read, never applied (the
    /// totals are the enemy's only).
    pub own_hydrophone: f64,
}

impl ChargeDisturbance {
    /// One detonation's share 0..1 with `left` seconds of its disturbance to run: whole
    /// until the fade starts, then falling linearly to 0 at the end,
    /// min(1, left ÷ (duration × (1 − fading point))). With a fading point of 0 the share falls
    /// from whole to nothing over the whole duration.
    pub fn share(&self, left: f64) -> f64 {
        if left <= 0.0 || self.duration <= 0.0 {
            return 0.0;
        }
        let fade = self.duration * (1.0 - self.fading_point.clamp(0.0, 1.0));
        if fade <= 0.0 {
            1.0
        } else {
            (left / fade).min(1.0)
        }
    }

    /// The disturbance's length in ticks.
    pub fn ticks(&self) -> u64 {
        (self.duration.max(0.0) / DT).round() as u64
    }
}

/// Shallow water: the effect, its maximum sea depth, and how its weight splits between a
/// straight line and an exponential of the water under the keel (the global tuning file:
/// "Percentage lineair handling of effect with depth", "Percentage exponential factor (h)
/// from seadepth"; under "Switch impact Shallow water on sensors on or off").
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShallowWater {
    /// The effects on hydrophone and sonar, and the sea depth (m) from which there is none.
    pub effect: DepthEffect,
    /// The weight's linear share (0..1).
    pub linear: f64,
    /// The exponential's length as a share of the maximum depth.
    pub exponential: f64,
}

impl ShallowWater {
    /// The weight for a boat over `sea` m of water with `under_keel` m under her keel: W =
    /// (max − sea) ÷ max, of which the linear share counts as it is and the rest ×
    /// e^(−under keel ÷ (exponential × max)); 0 over the maximum depth or more. The length
    /// of the exponential scales with the file's maximum depth (*our reading*: both are 100
    /// m in OAE).
    pub fn weight(&self, sea: f64, under_keel: f64) -> f64 {
        let max = self.effect.max_depth;
        if max <= 0.0 || sea >= max {
            return 0.0;
        }
        let w = ((max - sea.max(0.0)) / max).clamp(0.0, 1.0);
        let linear = self.linear.clamp(0.0, 1.0);
        let length = self.exponential * max;
        let shaped = if length > 0.0 {
            (-under_keel.max(0.0) / length).exp()
        } else {
            0.0
        };
        linear * w + (1.0 - linear) * w * shaped
    }
}

/// Escorts out of charges (the global tuning file: "When out of DC's the destroyers will
/// give up after this number of attempts", "Number of hours during which their sensors are
/// not working and the u-boat can escape", "Menu id (en_menu.txt) for message out of Dc's";
/// under "Switch out of depth charge messages on or off").
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OutOfCharges {
    /// Consecutive fire calls that find no charge before the escorts are blinded.
    pub attempts: u32,
    /// How long the blinding lasts (game hours).
    pub hours: f64,
    /// The menu text's id of the line announcing it (0: no line).
    pub message: u32,
}

impl OutOfCharges {
    /// The blinding's length in ticks.
    pub fn ticks(&self) -> u64 {
        (self.hours.max(0.0) * 3600.0 / DT).round() as u64
    }
}

/// What the totals read of one player boat.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Boat {
    /// Her keel's depth (m).
    pub keel: f64,
    /// She is deeper than her surfaced depth.
    pub submerged: bool,
    /// The sea's depth under her (m; `None`: deep water, no floor source).
    pub sea: Option<f64>,
    /// The thermal layer here: its depth (m) and region (`factors::layer_here`).
    pub layer: Option<(f64, ThermalRegion)>,
    /// The wind at her (m/s; `weather::wind_at`).
    pub wind: f64,
}

/// What the totals read of the world.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct World {
    /// The year factor (`SensorFactors::year_factor`).
    pub year: f64,
    /// The wind of a full near-surface hydrophone share (m/s; [`NEAR_SURFACE_MAX_WIND`]).
    pub max_wind: f64,
    /// The charge ring's terms now ([`ImpairmentState::charge_terms`]).
    pub charges: Pair,
    /// The escorts are blinded for want of charges.
    pub blind: bool,
}

/// The near-surface terms: while she is submerged and shallower than the effect's maximum
/// depth, weight 1 − keel ÷ maximum; the hydrophone's share × the effect × the wind at her
/// ÷ maximum wind (none in a calm, at most whole), the sonar's × its effect alone.
pub fn near_surface(e: &DepthEffect, boat: &Boat, max_wind: f64) -> Pair {
    if !boat.submerged || e.max_depth <= 0.0 || boat.keel >= e.max_depth {
        return Pair::ZERO;
    }
    let w = e.weight(boat.keel);
    let gust = if max_wind > 0.0 {
        (boat.wind / max_wind).clamp(0.0, 1.0)
    } else {
        0.0
    };
    Pair {
        hydrophone: w * e.hydrophone.max(0.0) * gust,
        sonar: w * e.sonar.max(0.0),
    }
}

/// The shallow-water terms: while she is submerged over a floor shallower than the effect's
/// maximum depth, [`ShallowWater::weight`] × each effect.
pub fn shallow_water(s: &ShallowWater, boat: &Boat) -> Pair {
    let Some(sea) = boat.sea.filter(|_| boat.submerged) else {
        return Pair::ZERO;
    };
    let w = s.weight(sea, sea - boat.keel);
    Pair {
        hydrophone: w * s.effect.hydrophone.max(0.0),
        sonar: w * s.effect.sonar.max(0.0),
    }
}

/// The thermal-layer terms: only her own depth below the layer counts, each region effect
/// × (1 − e^(k × depth below the layer)); nothing above it.
pub fn thermal_layer(boat: &Boat) -> Pair {
    let Some((layer, r)) = boat.layer else {
        return Pair::ZERO;
    };
    let below = boat.keel - layer;
    if below <= 0.0 {
        return Pair::ZERO;
    }
    let w = (1.0 - (r.k.min(0.0) * below).exp()).clamp(0.0, 1.0);
    Pair {
        hydrophone: w * r.hydrophone.max(0.0),
        sonar: w * r.sonar.max(0.0),
    }
}

/// The totals for one boat: 1 + year × (charges + shallow water + near surface + thermal
/// layer) + [`BLIND_TERM`] while blinded. A group the data set does not have adds nothing.
pub fn totals(f: &SensorFactors, world: &World, boat: &Boat) -> Pair {
    let mut sum = world.charges;
    if let Some(s) = f.shallow_water.as_ref() {
        sum = sum.add(shallow_water(s, boat));
    }
    if let Some(e) = f.near_surface.as_ref() {
        sum = sum.add(near_surface(e, boat, world.max_wind));
    }
    if f.thermal.is_some() {
        sum = sum.add(thermal_layer(boat));
    }
    let blind = if world.blind { BLIND_TERM } else { 0.0 };
    Pair::ONE.add(sum.scale(world.year.max(0.0))).add(Pair {
        hydrophone: blind,
        sonar: blind,
    })
}

/// The ring of detonations, the count of empty fire calls and the blinding's end: the state
/// the totals need between ticks (in `acoustic::AcousticState`, saved with it; a save
/// without it loads empty).
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct ImpairmentState {
    /// When each live detonation's disturbance ends, at most [`CHARGE_RING_SLOTS`].
    charges: Vec<Tick>,
    /// Consecutive rack and K-gun fire calls that found no charge, across all escorts.
    empty_calls: u32,
    /// When the escorts' blinding ends (`None`: not blinded).
    blind_until: Option<Tick>,
}

impl ImpairmentState {
    /// A depth charge went off at `now`: its disturbance runs `c`'s duration, in a free slot
    /// or over the one that ends first when all [`CHARGE_RING_SLOTS`] are live.
    pub fn record_charge(&mut self, now: Tick, c: &ChargeDisturbance) {
        let end = Tick(now.0 + c.ticks());
        if self.charges.len() < CHARGE_RING_SLOTS {
            self.charges.push(end);
        } else if let Some(first) = self.charges.iter_mut().min_by_key(|t| t.0) {
            *first = end;
        }
    }

    /// The live detonations' terms at `now`: each adds its per-charge values ×
    /// [`ChargeDisturbance::share`] of the time it has left. Global, not by distance.
    pub fn charge_terms(&self, c: &ChargeDisturbance, now: Tick) -> Pair {
        self.charges
            .iter()
            .filter(|end| end.0 > now.0)
            .fold(Pair::ZERO, |sum, end| {
                let share = c.share((end.0 - now.0) as f64 * DT);
                sum.add(Pair {
                    hydrophone: c.hydrophone.max(0.0) * share,
                    sonar: c.sonar.max(0.0) * share,
                })
            })
    }

    /// A rack or K-gun fire call at `now` under `rule`: one that `released` a charge sets the
    /// count back to 0; one that found none adds 1, and the count reaching the rule's
    /// attempts starts the blinding for its hours. True when the blinding starts.
    pub fn fire_call(&mut self, released: bool, rule: &OutOfCharges, now: Tick) -> bool {
        if released {
            self.empty_calls = 0;
            return false;
        }
        self.empty_calls = self.empty_calls.saturating_add(1);
        if self.blind_until.is_none() && self.empty_calls >= rule.attempts.max(1) {
            self.blind_until = Some(Tick(now.0 + rule.ticks()));
            return true;
        }
        false
    }

    /// The escorts are blinded at `now`.
    pub fn blind(&self, now: Tick) -> bool {
        self.blind_until.is_some_and(|end| now.0 < end.0)
    }

    /// The fire calls counted since the last release or reset.
    pub fn empty_calls(&self) -> u32 {
        self.empty_calls
    }

    /// The start of an acoustic update at `now`: spent detonations leave the ring, and a
    /// blinding that has run out ends with its count reset.
    pub fn expire(&mut self, now: Tick) {
        self.charges.retain(|end| end.0 > now.0);
        if self.blind_until.is_some_and(|end| now.0 >= end.0) {
            self.blind_until = None;
            self.empty_calls = 0;
        }
    }
}

/// The totals of every player boat this update: the read-only resource every enemy
/// listener's passes read ([`compute`]).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Impairment {
    /// Each player boat's totals, the first player boat first; empty when the data set has
    /// no impairment (every total 1).
    boats: Vec<(UnitId, Pair)>,
}

impl Impairment {
    /// The totals an enemy listener uses against target `t`: those of the player boat it is,
    /// else the first player boat's (the totals are the world's in single play), else 1.
    pub fn against(&self, t: usize) -> Pair {
        self.boats
            .iter()
            .find(|(b, _)| b.index() == t)
            .or(self.boats.first())
            .map_or(Pair::ONE, |(_, p)| *p)
    }

    /// True when every total is 1.
    pub fn is_none(&self) -> bool {
        self.boats.is_empty()
    }
}

/// True when the data set has any group the totals read.
pub fn applies(f: &SensorFactors) -> bool {
    f.charge_disturbance.is_some()
        || f.shallow_water.is_some()
        || f.near_surface.is_some()
        || f.thermal.is_some()
        || f.out_of_charges.is_some()
}

/// Fills `out` with this update's totals, one per player boat (state's `players`):
/// the year from the mission clock, the ring and the blinding from the acoustic state, each
/// boat's keel, sea floor and the wind at her, and the layer at the player's latitude
/// (`factors::layer_here`). Empty (every total 1) when the data set has none of the groups.
pub fn compute(state: &SimState, out: &mut Impairment) {
    out.boats.clear();
    let f = &state.tuning.sensor_factors;
    if !applies(f) {
        return;
    }
    let tick = state.tick;
    let a = &state.sensors.acoustic.impairment;
    let seconds = tick.0 / u64::from(crate::time::TICKS_PER_SECOND);
    let world = World {
        year: f.year_factor(state.sensors.sky.map(|c| c.time_at(seconds))),
        max_wind: state.tunables.get(Tunable::NearSurfaceMaxWind),
        charges: f
            .charge_disturbance
            .as_ref()
            .map_or(Pair::ZERO, |c| a.charge_terms(c, tick)),
        blind: f.out_of_charges.is_some() && a.blind(tick),
    };
    let layer = if f.thermal.is_some() {
        super::factors::layer_here(state)
    } else {
        None
    };
    for p in state.players() {
        let body = &state.bodies[p.index()];
        let draft = state.damage.hull(p).map_or(0.0, |d| d.draft);
        let boat = Boat {
            keel: body.depth() + draft,
            submerged: !crate::physics::SubmarineParams::surfaced(body),
            sea: state.seabed.depth_at(body.position.x, body.position.z),
            layer,
            wind: crate::weather::wind_at(state, body.position).unwrap_or(0.0),
        };
        out.boats.push((p, totals(f, &world, &boat)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sensors::acoustic::{
        AcousticConfig, AcousticKind, AcousticSet, Heard, Rule, acoustic_rate,
    };

    /// OAE's global tuning file's acoustic values (*data*), year table aside.
    fn oae() -> SensorFactors {
        SensorFactors {
            charge_disturbance: Some(ChargeDisturbance {
                duration: 60.0,
                fading_point: 0.0,
                hydrophone: 3.0,
                sonar: 0.3,
                own_hydrophone: 0.0,
            }),
            near_surface: Some(DepthEffect {
                hydrophone: 1.5,
                sonar: 0.0,
                max_depth: 40.0,
            }),
            shallow_water: Some(ShallowWater {
                effect: DepthEffect {
                    hydrophone: 0.0,
                    sonar: 8.0,
                    max_depth: 100.0,
                },
                linear: 0.3,
                exponential: 0.1,
            }),
            out_of_charges: Some(OutOfCharges {
                attempts: 60,
                hours: 2.0,
                message: 0,
            }),
            ..SensorFactors::default()
        }
    }

    fn world(year: f64) -> World {
        World {
            year,
            max_wind: NEAR_SURFACE_MAX_WIND,
            charges: Pair::ZERO,
            blind: false,
        }
    }

    fn deep(keel: f64) -> Boat {
        Boat {
            keel,
            submerged: true,
            sea: None,
            layer: None,
            wind: 0.0,
        }
    }

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    #[test]
    fn near_the_surface_the_enemy_hydrophone_hears_worse_only_in_wind() {
        let f = oae();
        // 20 m: weight 1 − 20 ÷ 40 = 0.5. Calm: nothing; 15 m/s: 0.5 × 1.5 = 0.75.
        assert_eq!(totals(&f, &world(1.0), &deep(20.0)), Pair::ONE);
        let gale = totals(
            &f,
            &world(1.0),
            &Boat {
                wind: 15.0,
                ..deep(20.0)
            },
        );
        assert!(
            close(gale.hydrophone, 1.75) && gale.sonar == 1.0,
            "{gale:?}"
        );
        // Half the wind, half the share; the year factor scales the sum.
        assert!(close(
            totals(
                &f,
                &world(1.0),
                &Boat {
                    wind: 7.5,
                    ..deep(20.0)
                }
            )
            .hydrophone,
            1.375
        ));
        assert!(close(
            totals(
                &f,
                &world(0.4),
                &Boat {
                    wind: 15.0,
                    ..deep(20.0)
                }
            )
            .hydrophone,
            1.3
        ));
        // Surfaced or at 40 m and deeper: nothing.
        let surfaced = Boat {
            submerged: false,
            ..deep(5.0)
        };
        assert_eq!(
            totals(
                &f,
                &world(1.0),
                &Boat {
                    wind: 15.0,
                    ..surfaced
                }
            ),
            Pair::ONE
        );
        assert_eq!(
            totals(
                &f,
                &world(1.0),
                &Boat {
                    wind: 15.0,
                    ..deep(40.0)
                }
            ),
            Pair::ONE
        );
    }

    #[test]
    fn shallow_water_blunts_the_enemy_sonar() {
        let f = oae();
        // 50 m of sea, 10 m under the keel: W = 0.5; 0.3 × 0.5 + 0.7 × 0.5 × e^(−10 ÷ 10).
        let boat = Boat {
            sea: Some(50.0),
            ..deep(40.0)
        };
        let w = 0.15 + 0.35 * (-1.0f64).exp();
        let t = totals(&f, &world(1.0), &boat);
        assert!(
            close(t.sonar, 1.0 + 8.0 * w) && t.hydrophone == 1.0,
            "{t:?}"
        );
        assert!((t.sonar - 3.23).abs() < 0.001);
        // Lying on the bottom: the whole weight; over 100 m of sea or surfaced: none.
        let s = oae().shallow_water.unwrap();
        assert!(close(s.weight(50.0, 0.0), 0.5));
        assert_eq!(s.weight(100.0, 0.0), 0.0);
        let surfaced = Boat {
            submerged: false,
            ..boat
        };
        assert_eq!(totals(&f, &world(1.0), &surfaced), Pair::ONE);
    }

    #[test]
    fn only_the_boats_own_depth_below_the_layer_counts() {
        let f = SensorFactors {
            thermal: Some(Default::default()),
            ..SensorFactors::default()
        };
        let region = ThermalRegion {
            hydrophone: 3.0,
            sonar: 2.5,
            k: -0.085,
            ..ThermalRegion::default()
        };
        let at = |keel: f64| Boat {
            layer: Some((100.0, region)),
            ..deep(keel)
        };
        assert_eq!(totals(&f, &world(1.0), &at(90.0)), Pair::ONE);
        let w = 1.0 - (-0.085f64 * 20.0).exp();
        let t = totals(&f, &world(1.0), &at(120.0));
        assert!(close(t.hydrophone, 1.0 + 3.0 * w) && close(t.sonar, 1.0 + 2.5 * w));
    }

    #[test]
    fn charges_add_up_and_fade_over_their_time() {
        let f = oae();
        let c = f.charge_disturbance.unwrap();
        let mut s = ImpairmentState::default();
        for _ in 0..6 {
            s.record_charge(Tick(0), &c);
        }
        let th = |at: f64| {
            let now = Tick::from_seconds(at);
            let w = World {
                charges: s.charge_terms(&c, now),
                ..world(1.0)
            };
            totals(&f, &w, &deep(200.0))
        };
        // Six charges × 3.0, whole at first, half at 30 s, gone at 60 s.
        assert!(close(th(0.0).hydrophone, 19.0) && close(th(0.0).sonar, 2.8));
        assert!(close(th(30.0).hydrophone, 10.0), "{:?}", th(30.0));
        assert_eq!(th(60.0), Pair::ONE);
        // A fading point of 0.5 keeps the share whole for the first 30 s.
        let late = ChargeDisturbance {
            fading_point: 0.5,
            ..c
        };
        assert_eq!(late.share(45.0), 1.0);
        assert!(close(late.share(15.0), 0.5));
        // A full ring: the next charge takes the slot that ends first.
        let mut s = ImpairmentState::default();
        for k in 0..CHARGE_RING_SLOTS as u64 {
            s.record_charge(Tick(100 + k), &c);
        }
        s.record_charge(Tick(5000), &c);
        assert_eq!(s.charges.len(), CHARGE_RING_SLOTS);
        assert!(!s.charges.contains(&Tick(100 + c.ticks())));
        assert!(s.charges.contains(&Tick(101 + c.ticks())));
        assert!(s.charges.contains(&Tick(5000 + c.ticks())));
        // Spent ones leave the ring.
        s.expire(Tick(4000));
        assert_eq!(s.charges, vec![Tick(5000 + c.ticks())]);
    }

    #[test]
    fn sixty_empty_fire_calls_blind_the_escorts_for_two_hours() {
        let rule = oae().out_of_charges.unwrap();
        let mut s = ImpairmentState::default();
        for k in 0..59 {
            assert!(!s.fire_call(false, &rule, Tick(k)));
        }
        // A release starts the count again.
        assert!(!s.fire_call(true, &rule, Tick(59)));
        assert_eq!(s.empty_calls(), 0);
        for k in 0..59 {
            assert!(!s.fire_call(false, &rule, Tick(100 + k)));
        }
        assert!(!s.blind(Tick(200)));
        assert!(s.fire_call(false, &rule, Tick(200)), "the 60th");
        let end = Tick(200 + 2 * 3600 * 20);
        assert!(s.blind(Tick(201)) && s.blind(Tick(end.0 - 1)) && !s.blind(end));
        // Blinded: the total gains 1000 after the year factor.
        let w = World {
            blind: true,
            ..world(0.1)
        };
        assert!(close(totals(&oae(), &w, &deep(200.0)).sonar, 1001.0));
        // More empty calls start nothing more; at the end timer and count reset.
        assert!(!s.fire_call(false, &rule, Tick(300)));
        s.expire(end);
        assert!(!s.blind(end) && s.empty_calls() == 0);
    }

    #[test]
    fn the_totals_act_on_the_enemys_keys() {
        let cfg = AcousticConfig::default();
        // Unchanged at 1.
        assert_eq!(cfg.sonar.impaired(AcousticKind::Sonar, 1.0), cfg.sonar);
        assert_eq!(
            cfg.hydrophone.impaired(AcousticKind::Hydrophone, 1.0),
            cfg.hydrophone
        );
        // The sonar: detection time × total, sensitivity ÷ total; the hydrophone's noise
        // factor × total, its other keys kept.
        let s = cfg.sonar.impaired(AcousticKind::Sonar, 2.8);
        assert!(close(s.detection_time, cfg.sonar.detection_time * 2.8));
        assert!(close(s.sensitivity, cfg.sonar.sensitivity / 2.8));
        assert_eq!(s.noise, cfg.sonar.noise);
        let h = cfg.hydrophone.impaired(AcousticKind::Hydrophone, 4.0);
        assert!(close(h.noise, cfg.hydrophone.noise * 4.0));
        assert_eq!(
            (h.detection_time, h.sensitivity),
            (cfg.hydrophone.detection_time, cfg.hydrophone.sensitivity)
        );
        // The boat is heard as if quieter: a total of 4 hears her as a quarter of her noise.
        let set = AcousticSet::ai_hydrophone();
        let heard = |noise| Heard {
            distance: 800.0,
            noise,
            health: 1.0,
            ..Heard::default()
        };
        let impaired = acoustic_rate(&h, &set, Rule::Ai, &heard(1.0));
        let quieter = acoustic_rate(&cfg.hydrophone, &set, Rule::Ai, &heard(0.25));
        assert!((impaired - quieter).abs() <= 1e-12 * quieter.abs().max(1.0));
        assert!(impaired < acoustic_rate(&cfg.hydrophone, &set, Rule::Ai, &heard(1.0)));
    }

    #[test]
    fn stock_and_gwx_total_one() {
        assert!(!applies(&SensorFactors::default()));
        let mut state = SimState::new(1);
        let mut out = Impairment::default();
        compute(&state, &mut out);
        assert!(out.is_none() && out.against(0) == Pair::ONE);
        // With the data's groups but no player boat: nothing to listen for, every total 1.
        state.tuning.sensor_factors = oae();
        compute(&state, &mut out);
        assert!(out.is_none());
        // A listener uses the totals of the boat it listens for, else the first boat's.
        let out = Impairment {
            boats: vec![
                (UnitId(3), Pair::ONE),
                (
                    UnitId(7),
                    Pair {
                        hydrophone: 2.0,
                        sonar: 3.0,
                    },
                ),
            ],
        };
        assert_eq!(out.against(7).sonar, 3.0);
        assert_eq!(out.against(3), Pair::ONE);
        assert_eq!(out.against(5), Pair::ONE);
    }
}
