//! The sound station's headphones (`documentation/game/sound.md`, "Hydrophone station"):
//! while the player mans the hydrophone, every unit the boat's hydrophone hears by the
//! simulation's acoustic model (`PlayerView::hydrophone`) plays its hydrophone sound, as
//! loud and clear as the dial's bearing, its place inside the model's range and its speed
//! give ([`sound_map::hydrophone_mix`]), over the station's bed. The rest of the mix
//! follows [`sound_map::heard_on_headphones`]: the 3D engine noise, the own boat, music
//! and the gramophone go quiet, the crew's speech is played flat, pings stay.

use super::*;

/// Ship speed heard as the fastest screws (m/s, about 25 kn; *our choice*).
const FAST_SHIP: f64 = 12.9;
/// Gain and occlusion changes smaller than this are not sent to the mixer.
const MIX_EPSILON: f32 = 0.01;
/// Ramp of the headphones' gain and filter changes (seconds; a turning dial sweeps
/// smoothly).
const MIX_RAMP: f32 = 0.15;
/// The generic hydrophone sound of a ship whose model and class have none (the table's
/// generic screws).
const GENERIC_SCREWS: &str = "Ship._hyd_propeller_4";

/// What the player listens with: the dial's bearing and the volume knob.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Headphones {
    /// The dial's bearing relative to the bow (radians, clockwise).
    pub bearing: f64,
    /// The volume knob, 0..1.
    pub volume: f32,
}

/// One unit's voice in the headphones.
#[derive(Debug, Clone)]
pub(super) struct HeadphoneVoice {
    voice: VoiceId,
    mix: sound_map::HydrophoneMix,
    /// The table's gain and pitch of the sound (the mixer's ramps take absolute values).
    table: (f32, f32),
}

/// The headphones' state and voices.
#[derive(Debug, Default)]
pub(super) struct HeadphoneVoices {
    /// Worn now (`None`: the station is not manned).
    pub(super) worn: Option<Headphones>,
    voices: HashMap<UnitId, HeadphoneVoice>,
    /// The hydrophone sound of each unit model (lower case), once found.
    sounds: HashMap<String, Option<String>>,
}

impl HeadphoneVoices {
    /// Forgets the voices (after the mixer stopped them all).
    pub(super) fn clear(&mut self) {
        self.voices.clear();
    }

    /// The loudest contact's gain as a share of the volume knob `knob` (0..1; 0 with
    /// nothing heard).
    pub(super) fn loudest_share(&self, knob: f32) -> f32 {
        let loudest = self.voices.values().map(|v| v.mix.gain).fold(0.0, f32::max);
        if knob > 1e-4 {
            (loudest / knob).clamp(0.0, 1.0)
        } else {
            0.0
        }
    }
}

impl GameAudio {
    /// The player puts the headphones on at the sound station (`Some`, every frame with the
    /// dial's bearing and the volume) or takes them off (`None`).
    pub fn set_headphones(&mut self, worn: Option<Headphones>) {
        let changed = worn.is_some() != self.headphones.worn.is_some();
        self.headphones.worn = worn;
        if changed {
            // The music and the gramophone go quiet under the headphones (and back).
            self.apply_buses(crate::ambience::HYDROPHONE_FADE);
        }
    }

    /// The player listens on the hydrophone now.
    pub fn on_headphones(&self) -> bool {
        self.headphones.worn.is_some()
    }

    /// Offline output: the voices in the headphones now, by unit, with their gain (tests).
    pub fn headphone_gains(&self) -> Vec<(UnitId, f32)> {
        let mut v: Vec<(UnitId, f32)> = self
            .headphones
            .voices
            .iter()
            .map(|(u, h)| (*u, h.mix.gain))
            .collect();
        v.sort_by_key(|(u, _)| u.0);
        v
    }

    /// A unit's hydrophone sound: its model's `_hyd` source, else its fallback class's
    /// (`Ship.<class>._hyd`), else the table's generic screws.
    fn hydrophone_sound(&mut self, u: &opensh_sim::snapshot::UnitView) -> Option<String> {
        let key = u.model.to_ascii_lowercase();
        if let Some(s) = self.headphones.sounds.get(&key) {
            return s.clone();
        }
        let model = self.model_sounds(&u.model);
        let bank = self.audio.bank().clone();
        let known = |n: &str| bank.get(n).is_some_and(|d| d.path.is_some());
        let own = model
            .sources
            .iter()
            .map(|s| s.name.as_str())
            .find(|n| n.to_ascii_lowercase().contains("_hyd") && known(n))
            .map(str::to_string);
        let found = own.or_else(|| {
            let class = format!(
                "Ship.{}._hyd",
                unit_sounds::fallback_class(u.category, u.length)
            );
            [class.as_str(), GENERIC_SCREWS]
                .into_iter()
                .find(|n| known(n))
                .map(str::to_string)
        });
        self.headphones.sounds.insert(key, found.clone());
        found
    }

    /// Starts, steers and stops the headphones' voices for this frame.
    pub(super) fn update_headphones(&mut self, frame: &AudioFrame) {
        let snap = frame.snapshot;
        let (Some(worn), Some(player)) = (self.headphones.worn, snap.player.as_ref()) else {
            for (_, v) in self.headphones.voices.drain() {
                self.audio.stop(v.voice, 0.3);
            }
            return;
        };
        let heading = snap.units.get(player.id.index()).map_or(0.0, |u| u.heading);
        let mut want: Vec<(UnitId, sound_map::HydrophoneMix)> = Vec::new();
        for s in &player.hydrophone {
            let Some(u) = snap.units.get(s.target.index()).filter(|u| u.alive) else {
                continue;
            };
            let offset = opensh_core::angle::angle_diff(s.bearing - heading, worn.bearing);
            let speed = (u.speed.abs() / FAST_SHIP) as f32;
            want.push((
                s.target,
                sound_map::hydrophone_mix(offset, s.margin(), speed, worn.volume),
            ));
        }
        let gone: Vec<UnitId> = self
            .headphones
            .voices
            .keys()
            .filter(|id| !want.iter().any(|(w, _)| w == *id))
            .copied()
            .collect();
        for id in gone {
            if let Some(v) = self.headphones.voices.remove(&id) {
                self.audio.stop(v.voice, 0.5);
            }
        }
        for (id, mix) in want {
            if let Some(v) = self.headphones.voices.get_mut(&id) {
                if (v.mix.gain - mix.gain).abs() > MIX_EPSILON * v.mix.gain.max(0.05)
                    || (v.mix.occlusion - mix.occlusion).abs() > MIX_EPSILON
                {
                    self.audio
                        .set_volume(v.voice, v.table.0 * mix.gain, MIX_RAMP);
                    self.audio.set_occlusion(v.voice, mix.occlusion);
                }
                if (v.mix.pitch - mix.pitch).abs() > MIX_EPSILON {
                    self.audio.set_pitch(v.voice, v.table.1 * mix.pitch, 1.0);
                }
                v.mix = mix;
                continue;
            }
            let Some(u) = snap.units.get(id.index()).cloned() else {
                continue;
            };
            let Some(name) = self.hydrophone_sound(&u) else {
                continue;
            };
            let params = PlayParams {
                volume: mix.gain,
                pitch: mix.pitch,
                looping: Some(true),
                bus: Some(Bus::Effects),
                fade_in: 0.5,
                exterior: Some(false),
                occlusion: mix.occlusion,
                ..PlayParams::default()
            };
            let table = self
                .audio
                .bank()
                .get(&name)
                .map_or((1.0, 1.0), |d| (d.gain, d.pitch));
            if let Some(voice) = self.play(&name, params) {
                self.headphones
                    .voices
                    .insert(id, HeadphoneVoice { voice, mix, table });
            }
        }
    }
}
