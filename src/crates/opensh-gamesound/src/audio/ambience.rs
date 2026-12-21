//! The ambience beds by place and weather, one background loop per place, switched in five
//! steps of the level table ([`crate::ambience::Switch`], about 80 ms); the radio room's
//! bed in place of the interior's; the sound station's bed under the headphones in place of
//! every other; the wind's gusts and silences ([`crate::ambience::WindGusts`]); the camera
//! library's `Environment` values the listening place is read from
//! ([`GameAudio::camera_environment`]).

use super::*;
use crate::ambience::{self as amb, Switch, WindGusts, WindNow};
use crate::sound_map::{CameraEnvironments, DataCamera};

/// One ambience bed playing (or going out).
#[derive(Debug, Clone)]
pub(super) struct Bed {
    name: &'static str,
    voice: VoiceId,
    /// Volume level factor asked for (before the switch).
    volume: f32,
    /// Plain gain factor on top of the heard level (a distance, a quieter layer).
    trim: f32,
    /// Where it is in a switch.
    switch: Switch,
    /// Started with this update (its switch begins at the first step).
    fresh: bool,
    /// Gain last sent to the mixer (`None`: none yet).
    sent: Option<f32>,
}

/// The wind's voice while a gust runs.
#[derive(Debug, Clone, Copy)]
pub(super) struct WindVoice {
    voice: VoiceId,
    /// Gain last sent to the mixer.
    sent: f32,
}

/// The ambience beds playing and the weather they follow.
#[derive(Debug)]
pub(super) struct Ambience {
    pub(super) beds: Vec<Bed>,
    /// Wind (m/s) and precipitation (0..2).
    pub(super) weather: (f64, i64),
    /// Share by which the interior ambience is lowered (a thermal layer above the boat).
    pub(super) layer_quiet: f64,
    /// The own boat's depth (m, positive down; the hydrophone's background).
    pub(super) depth: f64,
    /// The listener is in the radio room (its own bed instead of the interior's).
    pub(super) radio_room: bool,
    /// The wind's gusts and silences.
    gusts: WindGusts,
    /// The wind's voice while a gust runs.
    pub(super) wind: Option<WindVoice>,
    /// The run's gusts seed (each mission starts them afresh with its own seed mixed in).
    seed: u64,
    /// The camera library's `Environment` values.
    cameras: CameraEnvironments,
}

impl Ambience {
    pub(super) fn new(seed: u64, cameras: CameraEnvironments) -> Self {
        let seed = seed ^ 0x6057_5EED;
        Self {
            beds: Vec::new(),
            weather: (5.0, 0),
            layer_quiet: 0.0,
            depth: 0.0,
            radio_room: false,
            gusts: WindGusts::new(seed),
            wind: None,
            seed,
            cameras,
        }
    }

    /// The voice of the bed `name`, while it plays. Tests.
    #[cfg(test)]
    pub(super) fn bed_voice(&self, name: &str) -> Option<VoiceId> {
        self.beds.iter().find(|b| b.name == name).map(|b| b.voice)
    }

    /// A new mission: the gusts start afresh from the run's seed and `mission_seed` (the
    /// mission's own seed, so each mission draws its own gusts; the voices are stopped by
    /// the caller).
    pub(super) fn restart(&mut self, mission_seed: u64) {
        self.gusts = WindGusts::new(self.seed ^ mission_seed);
        self.wind = None;
    }
}

/// Gain changes smaller than this are not sent to the mixer.
const BED_EPSILON: f32 = 0.002;
/// Shortest ramp of a level change outside a bed switch: a bed's slow changes and the
/// wind's along its gust (s; *ours*: the curves are smooth, the ramp only joins the
/// updates).
const BED_RAMP: f32 = 0.05;

impl GameAudio {
    /// Wind (m/s) and precipitation (0..2) for the ambience beds.
    pub fn set_weather(&mut self, wind: f64, precip: i64) {
        self.ambience.weather = (wind, precip);
    }

    /// The listener is in the radio room (or not): the room's own bed
    /// ([`amb::RADIO_ROOM_BED`]) plays instead of the interior's.
    pub fn set_radio_room(&mut self, inside: bool) {
        self.ambience.radio_room = inside;
    }

    /// The camera library's `CameraParams.Environment` of `camera` (the data's, read when
    /// the sound opened; `None` for a camera the library does not define): the listening
    /// place's input (`sound_map::listening_at`).
    pub fn camera_environment(&self, camera: DataCamera<'_>) -> Option<i32> {
        self.ambience.cameras.get(camera)
    }

    /// Offline output and tests: the beds sounding now with their gain (table level ×
    /// volume × switch level, through the decibel law), the wind's while a gust runs.
    pub fn bed_gains(&self) -> Vec<(&'static str, f32)> {
        let mut v: Vec<(&'static str, f32)> = self
            .ambience
            .beds
            .iter()
            .map(|b| (b.name, b.sent.unwrap_or(0.0)))
            .collect();
        if let Some(w) = self.ambience.wind {
            v.push((amb::WIND_BED, w.sent));
        }
        v
    }

    /// The beds wanted for `listening` now: (name, volume level factor, gain factor heard
    /// on top of the level).
    fn wanted_beds(&self, listening: Listening) -> Vec<(&'static str, f32, f32)> {
        let (wind, precip) = self.ambience.weather;
        // OpenSH draws its rain around the camera: a camera is inside it while it rains.
        let rain = sound_map::rain_heard(precip, true);
        let mut want: Vec<(&'static str, f32, f32)> = sound_map::beds(listening, wind, rain)
            .into_iter()
            .map(|(n, v)| (n, v, 1.0))
            .collect();
        if self.headphones.worn.is_some() {
            // The headphones: the station's own background replaces every other (one
            // background loop at a time), a little lower the deeper and under loud
            // contacts.
            want.clear();
            let bed = amb::hydrophone_bed(self.ambience.depth, self.headphones.loudest());
            want.push((sound_map::HYDROPHONE_BED, bed, 1.0));
        } else if self.ambience.radio_room && listening == Listening::Interior {
            // The radio room's bed replaces the interior's.
            for w in &mut want {
                if w.0 == amb::INTERIOR_BED {
                    *w = (amb::RADIO_ROOM_BED, 1.0, 1.0);
                }
            }
        }
        // The clock ticks in the boat's rooms (not under the headphones), fading with
        // the distance to it.
        if listening == Listening::Interior
            && self.headphones.worn.is_none()
            && let Some(distance_gain) = self.room_clock_volume()
        {
            want.push((crate::interface::ROOM_CLOCK, 1.0, distance_gain));
        }
        // Below a thermal layer the interior's ambience is quieter (OAE's sensor factors).
        let quiet = self.ambience.layer_quiet.clamp(0.0, 1.0) as f32;
        if listening == Listening::Interior && quiet > 0.0 {
            for (.., g) in &mut want {
                *g *= 1.0 - quiet;
            }
        }
        want
    }

    /// Starts, switches and stops the beds and the wind (`dt`: seconds since the last
    /// update).
    pub(super) fn update_beds(&mut self, listening: Listening, dt: f32) {
        let want = self.wanted_beds(listening);
        let mut beds = std::mem::take(&mut self.ambience.beds);
        // A bed whose voice has ended (the device lost, the mixer's limit) starts again.
        beds.retain(|b| self.audio.is_playing(b.voice));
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
                        trim: 1.0,
                        switch: Switch::In(0.0),
                        fresh: true,
                        sent: None,
                    });
                }
            }
        }
        beds.retain_mut(|b| {
            let wanted = want.iter().find(|(n, ..)| *n == b.name);
            if let Some(w) = wanted {
                b.volume = w.1;
                b.trim = w.2;
            }
            // A change of place begins a switch at its first step; a running one moves on
            // by the time passed.
            let before = b.switch;
            let next = before.want(wanted.is_some());
            if std::mem::take(&mut b.fresh) || next != before {
                b.switch = next;
            } else {
                match next.advance(dt) {
                    Some(s) => b.switch = s,
                    None => {
                        self.audio.stop(b.voice, amb::SWITCH_STEP_S);
                        return false;
                    }
                }
            }
            let table_level = self.audio.bank().get(b.name).map_or(1.0, |d| d.level);
            // The switch's level is heard on the table's scale with the bed's own; the
            // trim is a plain gain on top.
            let gain = opensh_audio::level_gain(table_level * b.volume * b.switch.level()) * b.trim;
            // A switch step is ramped over the step; a bed fully in follows its level's
            // slow changes (the wind on the sea, a contact under the headphones, the
            // clock's distance) over at least the update, so it does not step.
            let ramp = if b.switch == Switch::Full {
                dt.max(BED_RAMP)
            } else {
                amb::SWITCH_STEP_S
            };
            if b.sent.is_none_or(|s| (gain - s).abs() > BED_EPSILON) {
                self.audio.set_volume(b.voice, gain, ramp);
                b.sent = Some(gain);
            }
            true
        });
        self.ambience.beds = beds;
        self.update_wind(listening, dt);
    }

    /// The wind: its voice starts with a gust and stops at its end; its level is the
    /// gust's × the wind's above the water ([`amb::wind_level`]), 0 in every other place
    /// and under the headphones.
    fn update_wind(&mut self, listening: Listening, dt: f32) {
        let wind = self.ambience.weather.0;
        let now = self.ambience.gusts.update(dt, wind);
        let WindNow::Gust {
            level,
            pitch,
            started,
        } = now
        else {
            if let Some(w) = self.ambience.wind.take() {
                self.audio.stop(w.voice, amb::SWITCH_STEP_S);
            }
            return;
        };
        let above = matches!(listening, Listening::AboveWater | Listening::Deck)
            && self.headphones.worn.is_none();
        let place = if above { amb::wind_level(wind) } else { 0.0 };
        let (table_level, table_pitch) = self
            .audio
            .bank()
            .get(amb::WIND_BED)
            .map_or((1.0, 1.0), |d| (d.level, d.pitch));
        if started && let Some(w) = self.ambience.wind.take() {
            self.audio.stop(w.voice, amb::SWITCH_STEP_S);
        }
        // A wind voice that has ended mid-gust starts again.
        if self
            .ambience
            .wind
            .as_ref()
            .is_some_and(|w| !self.audio.is_playing(w.voice))
        {
            self.ambience.wind = None;
        }
        let gain = opensh_audio::level_gain(table_level * level * place);
        match self.ambience.wind.as_mut() {
            Some(w) => {
                if (gain - w.sent).abs() > BED_EPSILON {
                    self.audio.set_volume(w.voice, gain, BED_RAMP);
                    w.sent = gain;
                }
            }
            None => {
                let params = PlayParams {
                    volume: 0.0,
                    looping: Some(true),
                    exterior: Some(false),
                    ..PlayParams::default()
                };
                if let Some(voice) = self.play(amb::WIND_BED, params) {
                    self.audio.set_pitch(voice, table_pitch * pitch, 0.0);
                    self.audio.set_volume(voice, gain, BED_RAMP);
                    self.ambience.wind = Some(WindVoice { voice, sent: gain });
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The first gusts' starts over 10 minutes of a steady 12 m/s wind.
    fn starts(a: &mut Ambience) -> Vec<u32> {
        (0..6000u32)
            .filter(|_| {
                matches!(
                    a.gusts.update(0.1, 12.0),
                    WindNow::Gust { started: true, .. }
                )
            })
            .collect()
    }

    #[test]
    fn each_mission_draws_its_own_gusts() {
        let mut a = Ambience::new(7, CameraEnvironments::default());
        a.restart(1);
        let first = starts(&mut a);
        a.restart(1);
        assert_eq!(starts(&mut a), first, "same mission seed, same gusts");
        a.restart(2);
        assert_ne!(starts(&mut a), first, "another mission, other gusts");
    }
}
