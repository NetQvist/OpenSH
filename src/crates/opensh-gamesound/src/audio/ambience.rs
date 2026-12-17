//! The ambience beds by place and weather, cross-faded with equal power over
//! [`crate::ambience::BED_FADE`]; the wind's gusts; the radio room's own bed; the sound
//! station's bed under the headphones, alone and faded in and out over
//! [`crate::ambience::HYDROPHONE_FADE`].

use super::*;
use crate::ambience::{self as amb, Gusts};

/// One ambience bed playing (or fading out).
#[derive(Debug, Clone)]
pub(super) struct Bed {
    name: &'static str,
    voice: VoiceId,
    /// Volume factor asked for (before the fade).
    volume: f32,
    /// Progress of its cross-fade, 0 (silent) .. 1 (fully in).
    level: f32,
    /// Gain and pitch last sent to the mixer.
    sent: (f32, f32),
}

/// The ambience beds playing and the weather they follow.
#[derive(Debug)]
pub(super) struct Ambience {
    pub(super) beds: Vec<Bed>,
    /// Wind (m/s) and precipitation (0..2).
    pub(super) weather: (f64, i64),
    /// Share by which the interior ambience is lowered (a thermal layer above the boat).
    pub(super) layer_quiet: f64,
    /// The listener is in the radio room (its own bed over the interior's).
    pub(super) radio_room: bool,
    /// The wind's gusts.
    gusts: Gusts,
}

impl Ambience {
    pub(super) fn new(seed: u64) -> Self {
        Self {
            beds: Vec::new(),
            weather: (5.0, 0),
            layer_quiet: 0.0,
            radio_room: false,
            gusts: Gusts::new(seed ^ 0x6057_5EED),
        }
    }
}

/// Gain and pitch changes smaller than this are not sent to the mixer.
const BED_EPSILON: f32 = 0.002;

impl GameAudio {
    /// Wind (m/s) and precipitation (0..2) for the ambience beds.
    pub fn set_weather(&mut self, wind: f64, precip: i64) {
        self.ambience.weather = (wind, precip);
    }

    /// The listener is in the radio room (or not): the room's own bed
    /// ([`amb::RADIO_ROOM_BED`]) plays over the interior's.
    pub fn set_radio_room(&mut self, inside: bool) {
        self.ambience.radio_room = inside;
    }

    /// Offline output and tests: the beds sounding now with their gain (table gain ×
    /// volume × cross-fade).
    pub fn bed_gains(&self) -> Vec<(&'static str, f32)> {
        self.ambience
            .beds
            .iter()
            .map(|b| (b.name, b.sent.0))
            .collect()
    }

    /// The beds wanted for `listening` now: (name, volume factor, pitch factor).
    fn wanted_beds(&mut self, listening: Listening, dt: f32) -> Vec<(&'static str, f32, f32)> {
        let (wind, precip) = self.ambience.weather;
        let gust = self.ambience.gusts.update(dt);
        let mut want: Vec<(&'static str, f32, f32)> = sound_map::beds(listening, wind, precip)
            .into_iter()
            .map(|(n, v)| {
                if n == amb::WIND_BED {
                    (n, v * gust.0, gust.1)
                } else {
                    (n, v, 1.0)
                }
            })
            .collect();
        if let Some(h) = self.headphones.worn {
            // The headphones: the station's own background replaces every other (one
            // background loop at a time), lower as the loudest contact gets louder.
            want.clear();
            let bed = amb::hydrophone_bed(h.volume, self.headphones.loudest_share(h.volume));
            want.push((sound_map::HYDROPHONE_BED, bed, 1.0));
        } else if self.ambience.radio_room && listening == Listening::Interior {
            want.push((amb::RADIO_ROOM_BED, 1.0, 1.0));
        }
        // The clock ticks in the boat's rooms (not under the headphones).
        if listening == Listening::Interior
            && self.headphones.worn.is_none()
            && let Some(volume) = self.room_clock_volume()
        {
            want.push((crate::interface::ROOM_CLOCK, volume, 1.0));
        }
        // Below a thermal layer the interior's ambience is quieter (OAE's sensor factors).
        let quiet = self.ambience.layer_quiet.clamp(0.0, 1.0) as f32;
        if listening == Listening::Interior && quiet > 0.0 {
            for (_, v, _) in &mut want {
                *v *= 1.0 - quiet;
            }
        }
        want
    }

    /// Starts, cross-fades and stops the beds (`dt`: seconds since the last update).
    pub(super) fn update_beds(&mut self, listening: Listening, dt: f32) {
        let want = self.wanted_beds(listening, dt);
        // Putting the headphones on or off cross-fades quickly.
        let hydrophone = self.headphones.worn.is_some()
            || self
                .ambience
                .beds
                .iter()
                .any(|b| b.name == sound_map::HYDROPHONE_BED);
        let fade = if hydrophone {
            amb::HYDROPHONE_FADE
        } else {
            amb::BED_FADE
        };
        let step = dt.max(0.0) / fade;
        let ramp = dt.max(0.05);
        let mut beds = std::mem::take(&mut self.ambience.beds);
        for (name, ..) in &want {
            if !beds.iter().any(|b| b.name == *name) {
                let params = PlayParams {
                    volume: 0.0,
                    looping: Some(true),
                    exterior: Some(false),
                    ..PlayParams::default()
                };
                if let Some(voice) = self.play(name, params) {
                    beds.push(Bed {
                        name,
                        voice,
                        volume: 0.0,
                        level: 0.0,
                        sent: (0.0, 1.0),
                    });
                }
            }
        }
        beds.retain_mut(|b| {
            let wanted = want.iter().find(|(n, ..)| *n == b.name);
            let pitch = wanted.map_or(b.sent.1, |w| w.2);
            match wanted {
                Some(w) => {
                    b.volume = w.1;
                    b.level = (b.level + step).min(1.0);
                }
                None => b.level = (b.level - step).max(0.0),
            }
            if wanted.is_none() && b.level <= 0.0 {
                self.audio.stop(b.voice, 0.05);
                return false;
            }
            let def = self.audio.bank().get(b.name);
            let (table_gain, table_pitch) = def.map_or((1.0, 1.0), |d| (d.gain, d.pitch));
            let gain = table_gain * b.volume * amb::crossfade_gain(b.level);
            if (gain - b.sent.0).abs() > BED_EPSILON {
                self.audio.set_volume(b.voice, gain, ramp);
                b.sent.0 = gain;
            }
            if (pitch - b.sent.1).abs() > BED_EPSILON {
                self.audio.set_pitch(b.voice, table_pitch * pitch, ramp);
                b.sent.1 = pitch;
            }
            true
        });
        self.ambience.beds = beds;
    }
}
