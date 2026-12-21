//! The ambience beds by place and weather, one background loop per place, switched in five
//! steps of the level table ([`crate::ambience::Switch`], about 80 ms); the radio room's
//! bed in place of the interior's; the sound station's bed under the headphones in place of
//! every other; the wind's gusts and silences ([`crate::ambience::WindGusts`]); the camera
//! library's `Environment` values the listening place is read from
//! ([`GameAudio::camera_environment`]); the gulls' calls while the flock is out
//! ([`GameAudio::set_gulls`], [`GullPlaylist`]).

use super::*;
use crate::ambience::{self as amb, Switch, WindGusts, WindNow};
use crate::sound_map::{CameraEnvironments, DataCamera};
use opensh_formats::container::ObjectId;
use opensh_formats::controllers::{self, Value};
use opensh_formats::scene::Scene;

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
    /// Wind (m/s) and the rain's intensity (0..1).
    pub(super) weather: (f64, f64),
    /// Each weather loop's gain under the common ceiling ([`weather_trims`]).
    trims: Vec<(&'static str, f32)>,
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
    /// The gulls' calls.
    gulls: GullCalls,
}

/// The weather loops' gains: each loop is heard at most at [`amb::WEATHER_CEILING_DB`] at
/// its full level, and the calm sea at most as loud as the rough sea where the loops change
/// ([`amb::ROUGH_SEA_WIND`]), so a rising wind never makes the sea quieter. Measured on the
/// data's own recordings; a loop without one keeps its table level.
fn weather_trims(bank: &SoundBank) -> Vec<(&'static str, f32)> {
    // A loop's loudness (dB) at the level factor `factor` of its table volume.
    let heard = |name: &str, factor: f32| -> Option<f32> {
        let id = bank.id(name)?;
        let level = bank.def(id)?.level;
        let own = bank.buffer(id).ok()?.loudness_db()?;
        Some(own + 20.0 * opensh_audio::level_gain(level * factor).log10())
    };
    let trim = |name: &str, ceiling: f32| {
        heard(name, 1.0).map_or(1.0, |db| amb::ceiling_gain(db, ceiling))
    };
    let rough = trim(ROUGH_SEA, amb::WEATHER_CEILING_DB);
    let at_change = heard(ROUGH_SEA, amb::sea_level(amb::ROUGH_SEA_WIND))
        .map_or(amb::WEATHER_CEILING_DB, |db| db + 20.0 * rough.log10());
    let mut trims = vec![(ROUGH_SEA, rough), (CALM_SEA, trim(CALM_SEA, at_change))];
    for name in [amb::WIND_BED, RAIN, RAIN_ON_DECK] {
        trims.push((name, trim(name, amb::WEATHER_CEILING_DB)));
    }
    trims
}

/// The weather's loops above the water ([`sound_map::beds`]).
const ROUGH_SEA: &str = "Ambient.OceanSkyline";
const CALM_SEA: &str = "Ambient.OceanSkylineLight";
const RAIN: &str = "Ambient.Rain";
const RAIN_ON_DECK: &str = "Ambient.RainLocal";

impl Ambience {
    pub(super) fn new(seed: u64, cameras: CameraEnvironments, bank: &SoundBank) -> Self {
        let seed = seed ^ 0x6057_5EED;
        Self {
            beds: Vec::new(),
            weather: (5.0, 0.0),
            trims: weather_trims(bank),
            layer_quiet: 0.0,
            depth: 0.0,
            radio_room: false,
            gusts: WindGusts::new(seed),
            wind: None,
            seed,
            cameras,
            gulls: GullCalls::new(seed),
        }
    }

    /// The weather loop `name`'s gain under the ceiling (1 for every other bed).
    fn trim(&self, name: &str) -> f32 {
        self.trims
            .iter()
            .find(|(n, _)| *n == name)
            .map_or(1.0, |(_, g)| *g)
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
        self.gulls.restart(self.seed);
    }
}

/// The world scene: its flock controller's node carries the gulls' playlist (*data*).
pub const WORLD_SCENE: &str = "data/scene.dat";
/// The world scene's sounds (*data*).
pub const WORLD_SOUNDS: &str = "data/scene.dsd";
/// The flock controller's class in the world scene (*data*).
pub const FLOCK_CONTROLLER: &str = "BirdCtrl";

/// The gulls' calls from the data: the random playlist (`SoundPlaylist2`) on the node that
/// carries the flock controller, and its channel's `AmbientVolume` gains (*data*, every
/// set: `Animations.Seagulls.Seagull`, a call every 5 to 20 s, heard with the camera above
/// the water only).
#[derive(Debug, Clone, PartialEq)]
pub struct GullPlaylist {
    /// The sound-table record played (its numbered files picked at random).
    pub name: String,
    /// Seconds from one call to the next, least and most (`DelayMin`, `DelayMax`).
    pub delay: (f32, f32),
    /// The channel's gains by where the listener is.
    pub gains: ChannelGains,
}

impl GullPlaylist {
    /// The playlist of the world scene `dat` and its sounds `dsd`; `None` without a flock
    /// controller or a playlist on its node.
    pub fn of(dat: &Scene, dsd: &Scene) -> Option<Self> {
        let node: ObjectId = dat
            .controllers
            .iter()
            .find(|c| c.class == FLOCK_CONTROLLER)?
            .target;
        let trees: Vec<(&str, ObjectId, controllers::ControllerBody)> = dsd
            .controllers
            .iter()
            .filter_map(|c| Some((c.class.as_str(), c.target, controllers::decode(c).ok()?)))
            .collect();
        let tree = trees
            .iter()
            .filter(|(class, target, _)| *class == "SoundPlaylist2" && *target == node)
            .find_map(|(.., b)| b.tree())?;
        let name = tree.get("Name").and_then(Value::as_str)?.to_string();
        let ident = tree.get("Identifier").and_then(Value::as_str).unwrap_or("");
        let f = |key: &str| tree.get(key).and_then(Value::as_f32);
        let low = f("DelayMin").unwrap_or(0.0).max(0.0);
        let high = f("DelayMax").unwrap_or(low).max(low);
        let gains = trees
            .iter()
            .filter(|(class, ..)| *class == "AmbientVolume")
            .filter_map(|(.., b)| b.tree())
            .flat_map(|t| t.get("Sounds").and_then(Value::as_array).unwrap_or(&[]))
            .find(|s| {
                s.get("Identifier")
                    .and_then(Value::as_str)
                    .is_some_and(|i| i.eq_ignore_ascii_case(ident))
            })
            .map_or_else(ChannelGains::default, |s| {
                let d = ChannelGains::default();
                let g = |key: &str, or: f32| s.get(key).and_then(Value::as_f32).unwrap_or(or);
                ChannelGains {
                    object_above: g("ObjectAboveWater", d.object_above),
                    object_below: g("ObjectBelowWater", d.object_below),
                    camera_above: g("CameraAboveWater", d.camera_above),
                    camera_below: g("CameraBelowWater", d.camera_below),
                    camera_interior: g("CameraInterior", d.camera_interior),
                    camera_sonar: g("CameraSonar", d.camera_sonar),
                }
            });
        Some(Self {
            name,
            delay: (low, high),
            gains,
        })
    }

    /// The playlist of the data set's world scene (`None`, logged, without one).
    pub fn read(vfs: &Vfs) -> Option<Self> {
        let parse = |path: &str| {
            vfs.read(path).ok().and_then(|b| {
                Scene::parse(&b)
                    .inspect_err(|e| tracing::info!("{path}: {e}"))
                    .ok()
            })
        };
        let playlist = Self::of(&parse(WORLD_SCENE)?, &parse(WORLD_SOUNDS)?);
        if playlist.is_none() {
            tracing::info!("gulls: no playlist on the world scene's flock");
        }
        playlist
    }

    /// The gain of a call heard from `at` (0 under the headphones: the channel's sound
    /// station gain stands in for them).
    pub fn gain(&self, at: Listening, headphones: bool) -> f32 {
        if headphones {
            self.gains.object_above * self.gains.camera_sonar
        } else {
            self.gains.gain(false, at)
        }
    }
}

/// The gulls' calls while the flock is out: the first at once, then one at a seeded
/// random time between the playlist's least and most delay after the last, each a random
/// file of the record, from the flock's centre.
#[derive(Debug)]
pub(super) struct GullCalls {
    /// The data's playlist (`None`: not read yet).
    playlist: Option<Option<GullPlaylist>>,
    /// Where the flock is while it is out (mission frame).
    at: Option<DVec3>,
    /// Seconds to the next call while the flock is out (`None`: it just came out).
    next: Option<f64>,
    /// The delays' draws.
    rng: u64,
}

impl GullCalls {
    fn new(seed: u64) -> Self {
        Self {
            playlist: None,
            at: None,
            next: None,
            rng: (seed ^ 0x6011_CA11) | 1,
        }
    }

    /// A new mission: the flock is in, the draws start afresh (the playlist stays).
    fn restart(&mut self, seed: u64) {
        let playlist = self.playlist.take();
        *self = Self::new(seed);
        self.playlist = playlist;
    }

    /// Moves the calls on by `dt` (s): whether a call starts now.
    pub(super) fn due(&mut self, dt: f64) -> bool {
        let Some(playlist) = self.playlist.as_ref().and_then(Option::as_ref) else {
            return false;
        };
        if self.at.is_none() {
            self.next = None;
            return false;
        }
        let left = self.next.map_or(0.0, |n| n - dt);
        if left > 0.0 {
            self.next = Some(left);
            return false;
        }
        let (low, high) = playlist.delay;
        let u = opensh_core::rng::unit_f64(opensh_core::rng::xorshift64_star(&mut self.rng));
        self.next = Some(left + f64::from(low) + f64::from(high - low) * u);
        true
    }
}

impl GameAudio {
    /// The data set's gull playlist ([`GullPlaylist::read`]).
    pub fn gull_playlist(vfs: &Vfs) -> Option<GullPlaylist> {
        GullPlaylist::read(vfs)
    }

    /// Where the gull flock is (mission frame) while it is out, `None` while it is in
    /// (handed every frame). The data's playlist is read with the first call.
    pub fn set_gulls(&mut self, at: Option<DVec3>) {
        let calls = &mut self.ambience.gulls;
        if at.is_some() && calls.playlist.is_none() {
            calls.playlist = Some(GullPlaylist::read(&self.files));
        }
        calls.at = at;
    }

    /// The gulls' calls: one starts when due, at the flock, at the playlist's gain for
    /// where the listener is (nothing where it is 0: inside the hull, under the water); a
    /// one-shot, so none starts above the data's `SoundEffects` compression.
    fn update_gulls(&mut self, listening: Listening, dt: f32) {
        if !self.ambience.gulls.due(f64::from(dt)) || !self.one_shots_allowed() {
            return;
        }
        let (Some(at), Some(Some(playlist))) = (
            self.ambience.gulls.at,
            self.ambience.gulls.playlist.as_ref(),
        ) else {
            return;
        };
        let gain = playlist.gain(listening, self.headphones.worn.is_some());
        if gain <= 0.0 {
            return;
        }
        let name = playlist.name.clone();
        let level = self.audio.bank().get(&name).map_or(1.0, |d| d.level);
        let params = PlayParams {
            volume: opensh_audio::factor_gain(level, gain),
            random_variant: true,
            ..PlayParams::at(to_f32(at))
        };
        self.play(&name, params);
    }
}

/// Gain changes smaller than this are not sent to the mixer.
const BED_EPSILON: f32 = 0.002;
/// Shortest ramp of a level change outside a bed switch: a bed's slow changes and the
/// wind's along its gust (s; *ours*: the curves are smooth, the ramp only joins the
/// updates).
const BED_RAMP: f32 = 0.05;

impl GameAudio {
    /// Wind (m/s) and the rain's intensity (0..1; 0 for snow) for the ambience beds.
    pub fn set_weather(&mut self, wind: f64, rain: f64) {
        self.ambience.weather = (wind, rain);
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
        let (wind, intensity) = self.ambience.weather;
        // OpenSH draws its rain around the camera: a camera is inside it while it rains.
        let rain = sound_map::rain_heard(intensity, true);
        let mut want: Vec<(&'static str, f32, f32)> = sound_map::beds(listening, wind, rain)
            .into_iter()
            .map(|(n, v)| {
                let falling = if matches!(n, RAIN | RAIN_ON_DECK) {
                    amb::rain_gain(intensity)
                } else {
                    1.0
                };
                (n, v, falling * self.ambience.trim(n))
            })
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
        self.update_gulls(listening, dt);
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
        let gain = opensh_audio::level_gain(table_level * level * place)
            * self.ambience.trim(amb::WIND_BED);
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

    /// A bank of full-level loops, each a square wave of its amplitude (so its loudness).
    fn bank(loops: &[(&str, i16)]) -> SoundBank {
        let mut files = opensh_audio::MemoryFiles::default();
        let mut records = Vec::new();
        for (name, amplitude) in loops {
            let wave = format!("{name}.wav");
            let samples = (0..2000)
                .map(|i| if i % 20 < 10 { *amplitude } else { -amplitude })
                .collect();
            let tone = opensh_audio::pcm::PcmBuffer {
                sample_rate: 8000,
                channels: 1,
                samples,
            };
            files.insert(
                &format!("data/Sound/{wave}"),
                opensh_audio::pcm::encode_wav(&tone),
            );
            records.push(opensh_formats::sdl::SoundRecord {
                name: (*name).into(),
                wave_name: wave,
                looping: true,
                ..Default::default()
            });
        }
        let table = opensh_formats::sdl::SoundTable::from_records(records);
        let files: Arc<dyn opensh_audio::SoundFiles> = Arc::new(files);
        let listing = files.list("data/Sound");
        SoundBank::with_table(table, files, listing)
    }

    #[test]
    fn weather_loops_stay_under_the_ceiling_and_the_calm_sea_under_the_rough() {
        // −10 dB recordings but for a rain already far below the ceiling.
        let amplitude = |db: f32| (32768.0 * 10f32.powf(db / 20.0)) as i16;
        let loud = amplitude(-10.0);
        let bank = bank(&[
            (ROUGH_SEA, loud),
            (CALM_SEA, loud),
            (amb::WIND_BED, loud),
            (RAIN, loud),
            (RAIN_ON_DECK, amplitude(-50.0)),
        ]);
        let a = Ambience::new(7, CameraEnvironments::default(), &bank);
        let db = |name| -10.0 + 20.0 * a.trim(name).log10();
        for name in [ROUGH_SEA, amb::WIND_BED, RAIN] {
            assert!((db(name) - amb::WEATHER_CEILING_DB).abs() < 0.1, "{name}");
        }
        // A quiet recording keeps its table level, and so does every other bed.
        assert_eq!(a.trim(RAIN_ON_DECK), 1.0);
        assert_eq!(a.trim(amb::INTERIOR_BED), 1.0);
        // The calm sea is as loud as the rough one where the loops change.
        let factor = opensh_audio::level_gain(amb::sea_level(amb::ROUGH_SEA_WIND));
        let change = db(ROUGH_SEA) + 20.0 * factor.log10();
        assert!((db(CALM_SEA) - change).abs() < 0.1, "{}", db(CALM_SEA));
    }

    #[test]
    fn each_mission_draws_its_own_gusts() {
        let mut a = Ambience::new(7, CameraEnvironments::default(), &bank(&[]));
        a.restart(1);
        let first = starts(&mut a);
        a.restart(1);
        assert_eq!(starts(&mut a), first, "same mission seed, same gusts");
        a.restart(2);
        assert_ne!(starts(&mut a), first, "another mission, other gusts");
    }
}

#[cfg(test)]
mod gull_tests {
    use super::*;

    fn calls() -> GullCalls {
        let mut c = GullCalls::new(11);
        c.playlist = Some(Some(GullPlaylist {
            name: "Animations.Seagulls.Seagull".into(),
            delay: (5.0, 20.0),
            gains: ChannelGains {
                camera_below: 0.0,
                camera_interior: 0.0,
                camera_sonar: 0.0,
                ..ChannelGains::default()
            },
        }));
        c
    }

    #[test]
    fn gulls_call_at_once_then_every_5_to_20_s_while_out() {
        let mut c = calls();
        assert!(!c.due(1.0), "no flock, no call");
        c.at = Some(DVec3::new(100.0, 40.0, 0.0));
        assert!(c.due(0.016), "the first call as the flock comes out");
        let mut since = 0.0;
        let mut gaps = Vec::new();
        for _ in 0..20_000 {
            since += 0.05;
            if c.due(0.05) {
                gaps.push(since);
                since = 0.0;
            }
        }
        assert!(gaps.len() > 40, "{}", gaps.len());
        assert!(gaps.iter().all(|g| (4.95..=20.05).contains(g)), "{gaps:?}");
        // The flock in: no calls, and the next one at once when it is out again.
        c.at = None;
        assert!(!c.due(30.0));
        c.at = Some(DVec3::ZERO);
        assert!(c.due(0.0));
        // The same seed calls at the same times.
        let (mut a, mut b) = (calls(), calls());
        a.at = Some(DVec3::ZERO);
        b.at = Some(DVec3::ZERO);
        let ta: Vec<bool> = (0..2000).map(|_| a.due(0.05)).collect();
        let tb: Vec<bool> = (0..2000).map(|_| b.due(0.05)).collect();
        assert_eq!(ta, tb);
    }

    #[test]
    fn gulls_are_heard_above_the_water_only() {
        let c = calls();
        let p = c.playlist.unwrap().unwrap();
        assert_eq!(p.gain(Listening::AboveWater, false), 1.0);
        assert_eq!(p.gain(Listening::Deck, false), 1.0);
        assert_eq!(p.gain(Listening::BelowWater, false), 0.0);
        assert_eq!(p.gain(Listening::Interior, false), 0.0);
        assert_eq!(p.gain(Listening::AboveWater, true), 0.0, "headphones");
    }
}
