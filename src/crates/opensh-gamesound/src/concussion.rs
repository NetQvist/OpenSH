//! The concussion ring (`documentation/audio/mixing-rules.md`, "Concussion"): a blast close
//! to the player's boat rings in the ears. The data's `Effects.Blur` record plays while a
//! 5.5 s envelope `k` runs (0.5 s rise, hold, 2 s fall); meanwhile every bus is held down by
//! the level factor `1 − 0.13 k` (about −12 dB at full) and the ring itself plays at the
//! level factor `0.8 + 0.2 k` (*reference*). A blast is near ([`near_blast`]) within
//! [`RANGE_SHARE`] of its lethal reach; the same rule drives the camera's jolt and the
//! screen fade (`opensh::view`).
//!
//! Pure and deterministic: the envelope runs on simulation time ([`Concussion::advance`]).

use glam::DVec3;
use opensh_sim::SimEventKind;
use opensh_sim::damage::{CONTACT_RADIUS, MIN_EFFECT};

/// The sound table record of the ring (*data*: `Effects.Blur`, looping, in stock, OAE and
/// GWX).
pub const RING_SOUND: &str = "Effects.Blur";
/// The envelope's length (s; *reference*).
pub const LENGTH: f64 = 5.5;
/// The envelope's rise from 0 to 1 at its start (s; *reference*).
pub const RISE: f64 = 0.5;
/// The envelope's fall from 1 to 0 at its end (s; *reference*).
pub const FALL: f64 = 2.0;
/// A new blast while the ring holds or falls sets the time left back to this (s; the start
/// of the hold; *reference*); during the rise it changes nothing.
pub const RENEW: f64 = 5.0;
/// The other buses' level factor at full `k` is `1 − DUCK` (*reference*).
pub const DUCK: f64 = 0.13;
/// The ring's own level factor `RING_BASE + RING_SWING × k` (*reference*).
pub const RING_BASE: f64 = 0.8;
/// See [`RING_BASE`].
pub const RING_SWING: f64 = 0.2;
/// A blast is near the boat within this share of its lethal reach ([`lethal_reach`]).
/// *Guess* (which blasts raise the ring is not known; twice the reach takes in the near
/// misses that shake the boat without harming her).
pub const RANGE_SHARE: f64 = 2.0;

/// The distance (m) within which a blast of `strength` does damage: where its effective
/// charge (`opensh_sim::damage::explosion_effect`, full within `CONTACT_RADIUS`, falling with
/// the square of the distance) drops to `MIN_EFFECT`. A stock depth charge (1000): about
/// 35 m; a stock torpedo (2000): 50 m.
pub fn lethal_reach(strength: f64) -> f64 {
    CONTACT_RADIUS * (strength.max(0.0) / MIN_EFFECT).sqrt()
}

/// A blast near the player's boat ([`near_blast`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NearBlast {
    /// Where it went off (mission frame).
    pub position: DVec3,
    /// Its distance from the boat's reference point (m).
    pub distance: f64,
    /// Its effective charge at the boat: the strength falling with the square of the
    /// distance beyond `CONTACT_RADIUS`, without the damage's floor (the camera's kick).
    pub impact: f64,
    /// How close: 1 at the boat, 0 at the edge of the near range.
    pub closeness: f64,
}

/// The event as a blast near a boat at `boat` (mission frame): an `Explosion` within
/// [`RANGE_SHARE`] × its [`lethal_reach`] (every blast, torpedo, charge, mine, shell or bomb,
/// sends one). `None` for other events and farther blasts.
pub fn near_blast(kind: &SimEventKind, boat: DVec3) -> Option<NearBlast> {
    let SimEventKind::Explosion { position, strength } = *kind else {
        return None;
    };
    let range = RANGE_SHARE * lethal_reach(strength);
    let distance = position.distance(boat);
    if range.is_nan() || range <= 0.0 || distance.is_nan() || distance > range {
        return None;
    }
    let impact = strength.max(0.0) * (CONTACT_RADIUS / distance.max(CONTACT_RADIUS)).powi(2);
    Some(NearBlast {
        position,
        distance,
        impact,
        closeness: (1.0 - distance / range).clamp(0.0, 1.0),
    })
}

/// The envelope `k` with `left` seconds of the ring to go: rising over the first
/// [`RISE`], 1 while more than [`FALL`] is left, then falling to 0 (*reference*).
pub fn envelope(left: f64) -> f64 {
    if left.is_nan() || left <= 0.0 {
        0.0
    } else if left > LENGTH - RISE {
        ((LENGTH - left) / RISE).clamp(0.0, 1.0)
    } else if left > FALL {
        1.0
    } else {
        left / FALL
    }
}

/// The level factor on every bus at envelope `k`: `1 − 0.13 k`.
pub fn duck_factor(k: f64) -> f32 {
    (1.0 - DUCK * k.clamp(0.0, 1.0)) as f32
}

/// The gain on a bus at envelope `k`: the duck factor taken as a level factor before the
/// decibel conversion (`opensh_audio::level_gain`), as on a sound at full level: −12.2 dB at
/// `k` = 1.
pub fn duck_gain(k: f64) -> f32 {
    opensh_audio::level_gain(duck_factor(k))
}

/// The ring's own level factor at envelope `k`: `0.8 + 0.2 k`.
pub fn ring_factor(k: f64) -> f32 {
    (RING_BASE + RING_SWING * k.clamp(0.0, 1.0)) as f32
}

/// The ring's voice gain for a record of `level` at envelope `k`, on top of the record's
/// own gain (a play's volume): its level factor ([`ring_factor`]) taken before the decibel
/// conversion (`opensh_audio::factor_gain`), with the effects bus's ducking undone (the
/// ring is the one sound not held down).
pub fn ring_gain(level: f32, k: f64) -> f32 {
    opensh_audio::factor_gain(level, ring_factor(k)) / duck_gain(k).max(1e-6)
}

/// The same on the full scale, the record's own gain included (a running voice's volume,
/// `opensh_audio::Audio::set_volume`): [`ring_gain`] × `level_gain(level)`.
pub fn ring_heard(level: f32, k: f64) -> f32 {
    opensh_audio::level_gain(level * ring_factor(k)) / duck_gain(k).max(1e-6)
}

/// The concussion's envelope.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Concussion {
    /// Seconds of the ring to go; `None`: silent.
    left: Option<f64>,
}

impl Concussion {
    /// A near blast: starts the ring (true: the ring sound is to start), or, while it holds
    /// or falls, sets it back to the start of the hold ([`RENEW`]); during the rise nothing
    /// changes.
    pub fn strike(&mut self) -> bool {
        match self.left {
            None => {
                self.left = Some(LENGTH);
                true
            }
            Some(left) if left > RENEW => false,
            Some(_) => {
                self.left = Some(RENEW);
                false
            }
        }
    }

    /// Runs the envelope `dt` seconds on; returns true when the ring ends now.
    pub fn advance(&mut self, dt: f64) -> bool {
        let Some(left) = self.left else {
            return false;
        };
        let left = left - dt.max(0.0);
        if left > 0.0 {
            self.left = Some(left);
            false
        } else {
            self.left = None;
            true
        }
    }

    /// The envelope `k` now (0 when silent).
    pub fn level(&self) -> f64 {
        self.left.map_or(0.0, envelope)
    }

    /// The ring runs.
    pub fn running(&self) -> bool {
        self.left.is_some()
    }

    /// Silences it at once (a pause, a mission left).
    pub fn clear(&mut self) {
        self.left = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    #[test]
    fn the_envelope_rises_holds_and_falls() {
        let mut c = Concussion::default();
        assert!(c.strike());
        // At 0, 0.5, 3.5 and 5.5 s.
        assert!(close(c.level(), 0.0));
        c.advance(0.25);
        assert!(close(c.level(), 0.5));
        c.advance(0.25);
        assert!(close(c.level(), 1.0));
        c.advance(3.0);
        assert!(close(c.level(), 1.0));
        c.advance(1.0);
        assert!(close(c.level(), 0.5));
        assert!(c.advance(1.0));
        assert!(!c.running());
        assert!(close(c.level(), 0.0));
    }

    #[test]
    fn a_new_blast_renews_the_hold_but_not_the_rise() {
        let mut c = Concussion::default();
        c.strike();
        c.advance(0.2);
        // During the rise: ignored, no new ring.
        assert!(!c.strike());
        assert!(close(c.level(), 0.4));
        c.advance(3.8);
        assert!(c.level() < 1.0);
        assert!(!c.strike());
        assert!(close(c.level(), 1.0));
        // Back at the start of the hold: 5 s to go.
        assert!(!c.advance(4.9));
        assert!(c.advance(0.2));
    }

    #[test]
    fn the_other_buses_duck_about_twelve_decibels() {
        assert!(close(f64::from(duck_factor(0.0)), 1.0));
        assert!((f64::from(duck_factor(1.0)) - 0.87).abs() < 1e-6);
        assert!((duck_gain(0.0) - 1.0).abs() < 1e-6);
        let db = 20.0 * f64::from(duck_gain(1.0)).log10();
        assert!((db + 12.22).abs() < 0.01, "{db}");
        assert!((ring_factor(0.0) - 0.8).abs() < 1e-6);
        assert!((ring_factor(1.0) - 1.0).abs() < 1e-6);
    }

    #[test]
    fn the_ring_keeps_its_level_from_the_start_to_a_running_voice() {
        // A record of level 0.91: started with the record's gain × the play's volume, then
        // set on the full scale; both give the same heard gain.
        let level = 0.91_f32;
        let own = opensh_audio::level_gain(level);
        for k in [0.0, 0.5, 1.0] {
            let started = own * ring_gain(level, k);
            assert!((started - ring_heard(level, k)).abs() < 1e-6, "{k}");
        }
        // At full k: the record's own level, the bus's ducking undone.
        let heard = ring_heard(level, 1.0) * duck_gain(1.0);
        assert!((heard - own).abs() < 1e-6);
    }

    #[test]
    fn only_blasts_within_the_share_of_their_reach_are_near() {
        let boat = DVec3::new(100.0, -20.0, 50.0);
        let blast = |d: f64| SimEventKind::Explosion {
            position: boat + DVec3::new(d, 0.0, 0.0),
            strength: 1000.0,
        };
        let reach = lethal_reach(1000.0);
        assert!((reach - 5.0 * 50f64.sqrt()).abs() < 1e-9);
        let n = near_blast(&blast(reach), boat).unwrap();
        assert!(close(n.closeness, 1.0 - 1.0 / RANGE_SHARE));
        assert!(close(n.impact, MIN_EFFECT));
        let at = near_blast(&blast(2.0), boat).unwrap();
        assert!(close(at.impact, 1000.0));
        assert!(near_blast(&blast(RANGE_SHARE * reach + 0.1), boat).is_none());
        let other = SimEventKind::Sunk {
            unit: opensh_sim::UnitId(1),
        };
        assert!(near_blast(&other, boat).is_none());
    }
}
