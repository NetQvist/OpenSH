//! The ambience beds by place and weather.

use super::*;

/// One ambience bed playing.
#[derive(Debug, Clone)]
pub(super) struct Bed {
    name: &'static str,
    voice: VoiceId,
    volume: f32,
}

/// The ambience beds playing and the weather they follow.
#[derive(Debug)]
pub(super) struct Ambience {
    pub(super) beds: Vec<Bed>,
    /// Wind (m/s) and precipitation (0..2).
    pub(super) weather: (f64, i64),
    /// Share by which the interior ambience is lowered (a thermal layer above the boat).
    pub(super) layer_quiet: f64,
}

impl GameAudio {
    /// Wind (m/s) and precipitation (0..2) for the ambience beds.
    pub fn set_weather(&mut self, wind: f64, precip: i64) {
        self.ambience.weather = (wind, precip);
    }

    pub(super) fn update_beds(&mut self, listening: Listening) {
        let mut want = sound_map::beds(listening, self.ambience.weather.0, self.ambience.weather.1);
        // The sound station's own background in the headphones.
        if let Some(h) = self.headphones.worn {
            want.push((sound_map::HYDROPHONE_BED, h.volume.clamp(0.0, 1.0)));
        }
        // Below a thermal layer the interior's ambience is quieter (OAE's sensor factors).
        let quiet = self.ambience.layer_quiet.clamp(0.0, 1.0) as f32;
        if listening == Listening::Interior && quiet > 0.0 {
            for (_, v) in &mut want {
                *v *= 1.0 - quiet;
            }
        }
        let mut beds = std::mem::take(&mut self.ambience.beds);
        beds.retain(|b| {
            if want.iter().any(|(n, _)| *n == b.name) {
                true
            } else {
                self.audio.stop(b.voice, 1.5);
                false
            }
        });
        for (name, volume) in want {
            match beds.iter_mut().find(|b| b.name == name) {
                Some(b) => {
                    if (b.volume - volume).abs() > 0.02 {
                        let gain = self.audio.bank().get(name).map_or(1.0, |d| d.gain);
                        self.audio.set_volume(b.voice, gain * volume, 1.0);
                        b.volume = volume;
                    }
                }
                None => {
                    let params = PlayParams {
                        volume,
                        looping: Some(true),
                        fade_in: 1.5,
                        exterior: Some(false),
                        ..PlayParams::default()
                    };
                    if let Some(voice) = self.play(name, params) {
                        beds.push(Bed {
                            name,
                            voice,
                            volume,
                        });
                    }
                }
            }
        }
        self.ambience.beds = beds;
    }
}
