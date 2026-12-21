//! The sound station's headphones (`documentation/game/sound.md`, "Hydrophone station"):
//! while the player mans the hydrophone, every unit the boat's hydrophone hears by the
//! simulation's acoustic model (`PlayerView::hydrophone`) plays its hydrophone sound, as
//! loud and clear as the dial's bearing, its distance, the model's range and its own
//! engine give ([`sound_map::hydrophone_mix`]), at the pitch of its engine or screws, over
//! the station's bed. The rest of the mix follows [`sound_map::heard_on_headphones`]: the
//! 3D engine noise, the own boat, music and the gramophone go quiet, the crew's speech is
//! played flat, pings stay. A ship whose sinking sound has started (5 m under,
//! [`sound_map::sink_starts`]) is heard by her sinking hull instead, fading with her depth
//! ([`sound_map::sinking_hull_level`]).

use super::*;

/// Level and occlusion changes smaller than this are not sent to the mixer.
const MIX_EPSILON: f32 = 0.002;
/// Pitch changes smaller than this are not sent to the mixer.
const PITCH_EPSILON: f32 = 0.002;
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
    /// The sound playing (a ship that starts sinking changes hers).
    name: String,
    mix: sound_map::HydrophoneMix,
    /// The table's volume level and pitch of the sound (the mixer's ramps take absolute
    /// values).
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

    /// The loudest contact's volume level (0..1; 0 with nothing heard).
    pub(super) fn loudest(&self) -> f32 {
        self.voices
            .values()
            .map(|v| v.mix.level)
            .fold(0.0, f32::max)
            .clamp(0.0, 1.0)
    }
}

impl GameAudio {
    /// The player puts the headphones on at the sound station (`Some`, every frame with the
    /// dial's bearing and the volume) or takes them off (`None`).
    pub fn set_headphones(&mut self, worn: Option<Headphones>) {
        let changed = worn.is_some() != self.headphones.worn.is_some();
        self.headphones.worn = worn;
        if changed {
            // The music and the gramophone go quiet under the headphones (and back), in
            // the time the beds take to switch.
            self.apply_buses(crate::ambience::SWITCH_SECONDS);
        }
    }

    /// The player listens on the hydrophone now.
    pub fn on_headphones(&self) -> bool {
        self.headphones.worn.is_some()
    }

    /// Offline output: the voices in the headphones now, by unit, with their gain on top of
    /// the table's (tests).
    pub fn headphone_gains(&self) -> Vec<(UnitId, f32)> {
        let mut v: Vec<(UnitId, f32)> = self
            .headphones
            .voices
            .iter()
            .map(|(u, h)| (*u, opensh_audio::level_gain(h.mix.level)))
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
        let (heading, own_at) = snap
            .unit(player.id)
            .map_or((0.0, None), |u| (u.heading, Some(u.position)));
        let mut want: Vec<(UnitId, sound_map::HydrophoneMix, Option<String>)> = Vec::new();
        for s in &player.hydrophone {
            let Some(u) = snap.unit(s.target).filter(|u| u.alive).cloned() else {
                continue;
            };
            // Sinking: her hull's sound below replaces hers.
            if self.loops.sinking.iter().any(|k| k.unit == u.id) {
                continue;
            }
            let offset = opensh_core::angle::angle_diff(s.bearing - heading, worn.bearing);
            let distance = own_at.map_or(f64::INFINITY, |at| (u.position - at).length());
            // The contact's own engine: its level and, for its screws' sound, the beat.
            let name = self.hydrophone_sound(&u);
            let standby = self
                .loops
                .units
                .get(&u.id)
                .map_or(DEFAULT_STANDBY, |e| e.standby);
            let rpm = u.shaft_rpm.abs() as f32;
            let rated = if u.shaft_share > 1e-6 {
                (u.shaft_rpm.abs() / u.shaft_share) as f32
            } else {
                0.0
            };
            let reference = sound_map::ship_reference_rpm(rated, standby);
            let (engine_level, note) = sound_map::ship_engine(reference, rpm);
            let screws = name
                .as_deref()
                .is_some_and(|n| n.to_ascii_lowercase().contains("propeller"));
            let size = name
                .as_deref()
                .and_then(|n| self.audio.bank().get(n))
                .map_or(0.0, |d| f64::from(d.min_radius));
            let contact = sound_map::HydrophoneContact {
                offset,
                distance,
                margin: s.margin(),
                engine_level,
                pitch: if screws {
                    sound_map::screw_beat_pitch(reference, rpm)
                } else {
                    note
                },
                size,
            };
            want.push((
                s.target,
                sound_map::hydrophone_mix(&contact, worn.volume),
                name,
            ));
        }
        // The ships going down: their hull sound, fainter the deeper they sink.
        if let Some(at) = own_at {
            let size = self
                .audio
                .bank()
                .get(sound_map::SINKING_HULL_SOUND)
                .map_or(0.0, |d| f64::from(d.min_radius));
            for s in &self.loops.sinking {
                let Some(u) = snap.unit(s.unit) else {
                    continue;
                };
                let to = u.position - at;
                let bearing = opensh_core::angle::bearing_of(to);
                let offset = opensh_core::angle::angle_diff(bearing - heading, worn.bearing);
                let contact = sound_map::sinking_hull_contact(
                    offset,
                    to.length(),
                    u.heave - u.position.y,
                    size,
                );
                want.push((
                    s.unit,
                    sound_map::hydrophone_mix(&contact, worn.volume),
                    Some(sound_map::SINKING_HULL_SOUND.to_string()),
                ));
            }
        }
        // A voice the mixer's limit took (a contact off the dial's cone is held silent, and
        // a silent voice goes first) starts again below.
        let audio = &self.audio;
        self.headphones
            .voices
            .retain(|_, v| audio.is_playing(v.voice));
        // Voices no longer wanted, or whose unit's sound changed, stop.
        let gone: Vec<UnitId> = self
            .headphones
            .voices
            .iter()
            .filter(|(id, v)| {
                !want
                    .iter()
                    .any(|(w, _, n)| w == *id && n.as_deref() == Some(v.name.as_str()))
            })
            .map(|(id, _)| *id)
            .collect();
        for id in gone {
            if let Some(v) = self.headphones.voices.remove(&id) {
                self.audio.stop(v.voice, 0.5);
            }
        }
        for (id, mix, name) in want {
            if let Some(v) = self.headphones.voices.get_mut(&id) {
                if (v.mix.level - mix.level).abs() > MIX_EPSILON
                    || (v.mix.occlusion - mix.occlusion).abs() > MIX_EPSILON
                {
                    let heard = opensh_audio::level_gain(v.table.0 * mix.level);
                    self.audio.set_volume(v.voice, heard, MIX_RAMP);
                    self.audio.set_occlusion(v.voice, mix.occlusion);
                }
                if (v.mix.pitch - mix.pitch).abs() > PITCH_EPSILON {
                    self.audio.set_pitch(v.voice, v.table.1 * mix.pitch, 1.0);
                }
                v.mix = mix;
                continue;
            }
            let Some(name) = name else {
                continue;
            };
            let table = self
                .audio
                .bank()
                .get(&name)
                .map_or((1.0, 1.0), |d| (d.level, d.pitch));
            let params = PlayParams {
                volume: opensh_audio::factor_gain(table.0, mix.level),
                pitch: mix.pitch,
                looping: Some(true),
                bus: Some(Bus::Effects),
                fade_in: 0.5,
                exterior: Some(false),
                occlusion: mix.occlusion,
                ..PlayParams::default()
            };
            if let Some(voice) = self.play(&name, params) {
                self.headphones.voices.insert(
                    id,
                    HeadphoneVoice {
                        voice,
                        name,
                        mix,
                        table,
                    },
                );
            }
        }
    }
}
