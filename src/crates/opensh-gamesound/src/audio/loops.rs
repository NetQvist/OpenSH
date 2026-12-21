//! The units' looping voices (engines, propellers, wakes, running torpedoes), the sinking
//! ships (from 5 m under, `sound_map::sink_starts`) and the lifeboats.

use super::*;

/// A looping voice on a unit.
#[derive(Debug, Clone)]
pub(super) struct Loop {
    pub(super) name: String,
    pub(super) kind: LoopKind,
    /// The distance band it sounds in (near sources or the distant `_mix`).
    pub(super) lod: unit_sounds::Lod,
    /// What it is on the own boat (`sound_map::OwnBoat::mix`).
    pub(super) own: sound_map::OwnLoop,
    pub(super) gains: ChannelGains,
    /// The table's volume level (the loop's level factors multiply it before it is heard).
    pub(super) table_level: f32,
    pub(super) table_pitch: f32,
    pub(super) radius: f32,
    /// Position of the source's node on the model (model space), if known.
    pub(super) offset: Option<Vec3>,
    pub(super) voice: Option<VoiceId>,
    pub(super) volume: f32,
    pub(super) pitch: f32,
}

/// The looping voices of one unit.
#[derive(Debug, Clone, Default)]
pub(super) struct UnitLoops {
    pub(super) loops: Vec<Loop>,
    pub(super) standby: f32,
    /// The model's `ShipSound.LodDistance` in metres ([`unit_sounds::LOD_UNIT_M`]) when its
    /// loops have bands.
    pub(super) lod_distance: f32,
    /// The own boat's voices were started as heard inside the hull.
    pub(super) interior: bool,
    /// Her sinking sound has started ([`sound_map::sink_starts`]): her engine, propeller,
    /// wake and distant loops are gone for good.
    pub(super) sinking: bool,
}

/// A ship whose sinking sound has started ([`sound_map::sink_starts`]); it plays until she
/// leaves the scene or the mission ends.
#[derive(Debug, Clone)]
pub(super) struct Sinking {
    pub(super) unit: UnitId,
    pub(super) voice: Option<VoiceId>,
    /// Heard in the listening place now (muted on the hydrophone,
    /// [`sound_map::MixLayer::SinkingShip`]).
    pub(super) heard: bool,
}

/// The looping voices of the units, the sinking ships and the lifeboats.
#[derive(Debug, Default)]
pub(super) struct LoopVoices {
    /// The sounds of each unit model, read once.
    pub(super) models: HashMap<String, Arc<UnitSounds>>,
    pub(super) units: HashMap<UnitId, UnitLoops>,
    pub(super) sinking: Vec<Sinking>,
    /// Lifeboats sounding ([`LIFEBOAT_SOUND`]): survivor key and voice.
    pub(super) lifeboats: Vec<(u64, VoiceId)>,
    /// The bounding radius of each unit model (m; lower-case path), read once when one of
    /// her kind starts sinking ([`sound_map::model_radius`]).
    pub(super) radii: HashMap<String, Option<f32>>,
}

/// What one frame holds of a unit for its loops.
#[derive(Clone, Copy)]
struct UnitLoopFrame<'a> {
    u: &'a opensh_sim::snapshot::UnitView,
    pose: UnitPose,
    ears: Ears,
    player: Option<&'a opensh_sim::snapshot::PlayerView>,
    inside: bool,
    distance: f32,
    is_player: bool,
    submerged: bool,
    standby: f32,
    lod_distance: f32,
}

impl GameAudio {
    /// The sounds a unit model carries, read once per model.
    pub(super) fn model_sounds(&mut self, model: &str) -> Arc<UnitSounds> {
        let key = model.to_ascii_lowercase();
        if let Some(s) = self.loops.models.get(&key) {
            return s.clone();
        }
        let mut sounds = unit_sounds::dsd_path(model)
            .and_then(|p| self.files.read(&p).ok())
            .and_then(|b| match unit_sounds::parse_dsd(&b) {
                Ok(s) => Some(s),
                Err(e) => {
                    tracing::debug!("{model}: sound sources not read: {e}");
                    None
                }
            })
            .unwrap_or_default();
        // The sources' nodes are in the model's `.dat`.
        if !sounds.sources.is_empty()
            && let Ok(bytes) = self.files.read(model)
        {
            match opensh_formats::scene::Scene::parse(&bytes) {
                Ok(scene) => {
                    let placed = unit_sounds::resolve_offsets(&mut sounds, &scene);
                    tracing::debug!(
                        "{model}: {placed} of {} sources placed",
                        sounds.sources.len()
                    );
                }
                Err(e) => tracing::debug!("{model}: nodes not read: {e}"),
            }
        }
        let sounds = Arc::new(sounds);
        self.loops.models.insert(key, sounds.clone());
        sounds
    }

    /// The looping channels of a unit: its model's looping sources (not the hydrophone
    /// channels; a ship's `_mix` beyond its `LodDistance`, the separate sources nearer),
    /// else the fallback class's engine, propeller and wake.
    pub(super) fn unit_loops(&mut self, u: &opensh_sim::snapshot::UnitView) -> UnitLoops {
        let (sources, standby, lod) = match u.kind {
            UnitKind::Torpedo => (
                vec![("Torpedo.Cruise".to_string(), ChannelGains::default(), None)],
                None,
                None,
            ),
            _ => {
                let s = self.model_sounds(&u.model);
                let mut v: Vec<(String, ChannelGains, Option<Vec3>)> = s
                    .sources
                    .iter()
                    .map(|s| (s.name.clone(), s.gains, s.offset))
                    .collect();
                if v.is_empty() && u.kind == UnitKind::Ship {
                    let class = unit_sounds::fallback_class(u.category, u.length);
                    v = ["Engine", "Propeller", "Shipwake"]
                        .iter()
                        .map(|c| (format!("Ship.{class}.{c}"), ChannelGains::default(), None))
                        .collect();
                }
                // Only ships switch to their distant sound (the model gives the distance
                // in scene units).
                let lod = s
                    .lod_distance
                    .filter(|_| u.kind == UnitKind::Ship)
                    .map(|d| d * unit_sounds::LOD_UNIT_M);
                (v, s.standby_rpm, lod)
            }
        };
        let bank = self.audio.bank();
        let playable = |n: &str| bank.get(n).is_some_and(|d| d.looping && d.path.is_some());
        let has_mix = lod.is_some()
            && sources
                .iter()
                .any(|(n, ..)| LoopKind::of(n) == LoopKind::Mix && playable(n));
        let loops = sources
            .into_iter()
            .filter(|(n, ..)| {
                let l = n.to_ascii_lowercase();
                !l.contains("_hyd") && (has_mix || !l.contains("_mix"))
            })
            .filter_map(|(name, gains, offset)| {
                let def = bank.get(&name)?;
                (def.looping && def.path.is_some()).then(|| Loop {
                    kind: LoopKind::of(&name),
                    lod: unit_sounds::Lod::of(&name, lod, has_mix),
                    own: sound_map::OwnLoop::of(&name),
                    gains,
                    table_level: def.level,
                    table_pitch: def.pitch,
                    radius: def.max_radius,
                    offset,
                    voice: None,
                    volume: 0.0,
                    pitch: 1.0,
                    name,
                })
            })
            .collect();
        UnitLoops {
            loops,
            standby: standby.unwrap_or(DEFAULT_STANDBY),
            lod_distance: lod.unwrap_or(0.0),
            interior: false,
            sinking: false,
        }
    }

    pub(super) fn update_units(&mut self, frame: &AudioFrame) {
        let snap = frame.snapshot;
        let ears = frame.ears;
        let player = snap.player.as_ref();
        let inside = ears.listening == Listening::Interior;
        // A unit taken out of the scenario (streamed out) leaves the snapshot: its loops
        // stop.
        let gone: Vec<UnitId> = self
            .loops
            .units
            .keys()
            .filter(|id| snap.unit(**id).is_none())
            .copied()
            .collect();
        for id in gone {
            if let Some(entry) = self.loops.units.remove(&id) {
                for v in entry.loops.iter().filter_map(|l| l.voice) {
                    self.audio.stop(v, 1.5);
                }
            }
        }
        for u in &snap.units {
            if !self.loops.units.contains_key(&u.id) {
                let loops = self.unit_loops(u);
                self.loops.units.insert(u.id, loops);
            }
            let pose = opensh_sim::pose::pose_in(frame.poses, u.id)
                .copied()
                .unwrap_or_else(|| UnitPose::of(u));
            let distance = (pose.position - ears.position).length() as f32;
            let is_player = player.is_some_and(|p| p.id == u.id);
            let submerged = match (is_player, player) {
                (true, Some(p)) => !p.surfaced,
                _ => pose.position.y < -2.0,
            };
            let mut entry = self.loops.units.remove(&u.id).unwrap_or_default();
            self.watch_sinking(u, is_player, &mut entry);
            // The own boat is heard inside the hull without the hull filter: restart its
            // voices when the listener moves in or out.
            if is_player && entry.interior != inside {
                for l in &mut entry.loops {
                    if let Some(v) = l.voice.take() {
                        self.audio.stop(v, 0.3);
                    }
                }
                entry.interior = inside;
            }
            let standby = entry.standby;
            let lod_distance = entry.lod_distance;
            let c = UnitLoopFrame {
                u,
                pose,
                ears,
                player,
                inside,
                distance,
                is_player,
                submerged,
                standby,
                lod_distance,
            };
            for l in &mut entry.loops {
                self.update_unit_loop(l, &c);
            }
            self.loops.units.insert(u.id, entry);
        }
    }

    /// Starts a unit's sinking sound once her reference point first goes more than
    /// [`sound_map::SINK_START_DEPTH_M`] under the calm sea: her engine, propeller, wake and
    /// distant loops stop for good there and then, and she joins the sinking ships.
    fn watch_sinking(
        &mut self,
        u: &opensh_sim::snapshot::UnitView,
        is_player: bool,
        entry: &mut UnitLoops,
    ) {
        if entry.sinking
            || !sound_map::has_sinking_sound(u.kind, u.alive, is_player)
            || !sound_map::sink_starts(u.heave - u.position.y)
        {
            return;
        }
        entry.sinking = true;
        entry.loops.retain(|l| {
            let machinery = matches!(
                l.kind,
                LoopKind::Engine | LoopKind::Propeller | LoopKind::Wake | LoopKind::Mix
            );
            if machinery && let Some(v) = l.voice {
                self.audio.stop(v, 0.0);
            }
            !machinery
        });
        if !self.loops.sinking.iter().any(|s| s.unit == u.id) {
            self.loops.sinking.push(Sinking {
                unit: u.id,
                voice: None,
                heard: true,
            });
        }
    }

    /// One loop of a unit: its volume and pitch for the frame, started, moved or stopped.
    fn update_unit_loop(&mut self, l: &mut Loop, c: &UnitLoopFrame<'_>) {
        let UnitLoopFrame {
            u,
            pose,
            ears,
            player,
            inside,
            distance,
            is_player,
            submerged,
            standby,
            lod_distance,
        } = *c;
        // A voice the mixer's limit took (a silent or distant one goes first) starts again
        // once the loop is in range: the loop comes back as it would on re-entering.
        if l.voice.is_some_and(|v| !self.audio.is_playing(v)) {
            l.voice = None;
        }
        // Volume level factors (on the table's level) and pitch factors.
        let (vol, pitch) = if !u.alive {
            (0.0, 1.0)
        } else if is_player {
            own_loop(l, player, -pose.position.y, ears.listening)
        } else {
            unit_loop(l, u, standby, submerged, ears.listening)
        };
        let vol = match (u.kind, player) {
            (UnitKind::Aircraft, Some(p)) => {
                vol * sound_map::aircraft_heard(ears.listening, p.keel_depth - p.depths.keel)
            }
            _ => vol,
        };
        let vol = vol * l.gains.gain(submerged, ears.listening);
        // On the hydrophone the 3D engine noise is muted (the contacts' hydrophone
        // sounds are heard instead).
        let layer = if is_player {
            sound_map::MixLayer::OwnBoat
        } else if u.kind == UnitKind::Aircraft {
            sound_map::MixLayer::AircraftEngine
        } else {
            sound_map::MixLayer::UnitLoop
        };
        let vol = if self.headphones.worn.is_some() && !sound_map::heard_on_headphones(layer) {
            0.0
        } else {
            vol
        };
        // The own boat's engine loops switch at once (diesels ↔ motors).
        let fade = if is_player && l.own.is_engine() {
            sound_map::ENGINE_SWITCH_FADE
        } else {
            0.5
        };
        let radius = l.radius.max(1.0);
        let audible = vol > 0.005
            && l.lod.sounds(distance, lod_distance, l.voice.is_some())
            && distance
                < radius
                    * if l.voice.is_some() {
                        STOP_RADIUS_SHARE
                    } else {
                        START_RADIUS_SHARE
                    };
        // At the source's node (exact for the distance test is not needed: the
        // radius is hundreds of metres, the offset tens).
        let position = to_f32(
            l.offset
                .map_or(pose.position, |o| opensh_sim::pose::pose_point(&pose, o)),
        );
        let velocity = velocity_of(u.heading, u.speed);
        match (l.voice, audible) {
            (Some(v), false) => {
                self.audio.stop(v, if u.alive { fade } else { 1.5 });
                l.voice = None;
            }
            (None, true) => {
                // The own boat from inside the hull: muffled, not through the
                // hull filter of outside sounds (`sound_map::INTERIOR_OCCLUSION`;
                // the volume already holds `INTERIOR_VOLUME`).
                let muffled = is_player && inside;
                let occlusion = if muffled {
                    sound_map::INTERIOR_OCCLUSION
                } else {
                    0.0
                };
                let params = PlayParams {
                    volume: opensh_audio::factor_gain(l.table_level, vol)
                        / opensh_audio::spatial::occlusion_gain(occlusion),
                    pitch,
                    position: Some(position),
                    velocity,
                    looping: Some(true),
                    fade_in: if fade < 0.5 { fade } else { 0.8 },
                    exterior: Some(!muffled),
                    occlusion,
                    ..PlayParams::default()
                };
                l.voice = match self.audio.play(&l.name, params) {
                    Ok(v) => Some(v),
                    Err(e) => {
                        tracing::debug!("loop {}: {e}", l.name);
                        None
                    }
                };
                l.volume = vol;
                l.pitch = pitch;
            }
            (Some(v), true) => {
                self.audio.set_position(v, position, velocity);
                if (vol - l.volume).abs() > LEVEL_STEP {
                    let occlusion = if is_player && inside {
                        sound_map::INTERIOR_OCCLUSION
                    } else {
                        0.0
                    };
                    let gain = opensh_audio::spatial::occlusion_gain(occlusion);
                    let heard = opensh_audio::level_gain(l.table_level * vol);
                    self.audio.set_volume(v, heard / gain, 0.5);
                    l.volume = vol;
                }
                // Fine enough that the note settles on the curve (a coarser step
                // left Ahead Standard 0.3 % flat).
                if (pitch - l.pitch).abs() > PITCH_STEP {
                    self.audio.set_pitch(v, l.table_pitch * pitch, 1.0);
                    l.pitch = pitch;
                }
            }
            (None, false) => {}
        }
    }

    /// The lifeboats' own loop: the sound source of the lifeboat library's `.dsd`
    /// (`LifeBoat&Debris.dsd` links `Particles.P33_#LifeBoat1`; [`LIFEBOAT_SOUND`] without the
    /// file), looping, heard within its table radius at its `AmbientVolume` gain for where
    /// the ears are (the packs: none inside the hull, 0.95 under water).
    pub(super) fn update_lifeboats(&mut self, frame: &AudioFrame) {
        let ears = frame.ears;
        let sounds = self.model_sounds(opensh_sim::hazards::LIFEBOAT_MODEL.0);
        let (name, gains) = sounds
            .sources
            .iter()
            .find(|s| self.audio.bank().get(&s.name).is_some())
            .map_or_else(
                // Without the file: not inside the hull, as the packs' file says.
                || {
                    let gains = ChannelGains {
                        camera_interior: 0.0,
                        ..ChannelGains::default()
                    };
                    (LIFEBOAT_SOUND.to_string(), gains)
                },
                |s| (s.name.clone(), s.gains),
            );
        let (radius, level) = self
            .audio
            .bank()
            .get(&name)
            .map_or((0.0, 1.0), |d| (f64::from(d.max_radius), d.level));
        let gain = gains.gain(false, ears.listening);
        let inside = gain <= 0.0;
        // The place's share multiplies the record's level.
        let gain = opensh_audio::factor_gain(level, gain);
        let near: Vec<(u64, DVec3)> = frame
            .snapshot
            .hazards
            .survivors
            .iter()
            .filter(|s| s.kind == opensh_sim::hazards::SurvivorKind::Lifeboat)
            .filter(|_| radius > 0.0 && !inside)
            .filter(|s| s.position.distance(ears.position) < radius)
            .map(|s| (s.key, s.position))
            .collect();
        let mut voices = std::mem::take(&mut self.loops.lifeboats);
        voices.retain(|(key, v)| {
            // A voice the mixer's limit took starts again below.
            let keep = near.iter().any(|(k, _)| k == key) && self.audio.is_playing(*v);
            if !keep {
                self.audio.stop(*v, 1.0);
            }
            keep
        });
        for (key, at) in near {
            match voices.iter().find(|(k, _)| *k == key) {
                Some((_, v)) => self.audio.set_position(*v, to_f32(at), Vec3::ZERO),
                None => {
                    let params = PlayParams {
                        looping: Some(true),
                        fade_in: 1.0,
                        volume: gain,
                        ..PlayParams::at(to_f32(at))
                    };
                    if let Some(v) = self.play(&name, params) {
                        voices.push((key, v));
                    }
                }
            }
        }
        self.loops.lifeboats = voices;
    }

    /// The sinking ships' sound ([`sound_map::SINKING_SOUND`]): at the ship, at the table's
    /// level in every listening place but the hydrophone, where it is muted; its range
    /// from her model's bounding radius ([`sound_map::sink_radii`]). It ends only when she
    /// leaves the scene.
    pub(super) fn update_sinking(&mut self, frame: &AudioFrame) {
        let heard = self.headphones.worn.is_none()
            || sound_map::heard_on_headphones(sound_map::MixLayer::SinkingShip);
        let table_gain = self
            .audio
            .bank()
            .get(sound_map::SINKING_SOUND)
            .map_or(1.0, |d| d.gain);
        let mut sinking = std::mem::take(&mut self.loops.sinking);
        sinking.retain_mut(|s| {
            let Some(u) = frame.snapshot.unit(s.unit) else {
                if let Some(v) = s.voice.take() {
                    self.audio.stop(v, 0.0);
                }
                return false;
            };
            let pose = opensh_sim::pose::pose_in(frame.poses, u.id)
                .copied()
                .unwrap_or_else(|| UnitPose::of(u));
            let pos = to_f32(pose.position);
            // A voice the mixer's limit took (a muted or distant one goes first) starts
            // again: only her leaving the scene ends her sinking sound.
            if s.voice.is_some_and(|v| !self.audio.is_playing(v)) {
                s.voice = None;
            }
            match s.voice {
                Some(v) => {
                    self.audio.set_position(v, pos, Vec3::ZERO);
                    if s.heard != heard {
                        let gain = if heard { table_gain } else { 0.0 };
                        self.audio.set_volume(v, gain, 0.15);
                        s.heard = heard;
                    }
                }
                None => {
                    let radii = self.model_radius(u).and_then(sound_map::sink_radii);
                    s.voice = self.play(
                        sound_map::SINKING_SOUND,
                        PlayParams {
                            volume: if heard { 1.0 } else { 0.0 },
                            looping: Some(true),
                            radii,
                            force_3d: true,
                            ..PlayParams::at(pos)
                        },
                    );
                    s.heard = heard;
                }
            }
            true
        });
        self.loops.sinking = sinking;
    }

    /// A unit model's bounding radius (m; [`sound_map::model_radius`]), read once per model;
    /// without its geometry half her hull length (*ours*), else `None`.
    fn model_radius(&mut self, u: &opensh_sim::snapshot::UnitView) -> Option<f32> {
        let key = u.model.to_ascii_lowercase();
        let radius = match self.loops.radii.get(&key) {
            Some(r) => *r,
            None => {
                let r = self
                    .files
                    .read(&u.model)
                    .ok()
                    .and_then(|b| opensh_formats::scene::Scene::parse(&b).ok())
                    .and_then(|scene| sound_map::model_radius(&scene));
                self.loops.radii.insert(key, r);
                r
            }
        };
        radius.or_else(|| (u.length > 0.0).then_some((u.length / 2.0) as f32))
    }
}

/// Smallest pitch change sent to a sounding loop (a playback-rate factor).
const PITCH_STEP: f32 = 0.001;
/// Smallest volume level change sent to a sounding loop (about 0.2 dB).
const LEVEL_STEP: f32 = 0.002;

fn velocity_of(heading: f64, speed: f64) -> Vec3 {
    // Engine frame: north = −Z, east = +X.
    Vec3::new(
        (heading.sin() * speed) as f32,
        0.0,
        (-heading.cos() * speed) as f32,
    )
}

/// Volume level and pitch factors of the own boat's loops (`sound_map::OwnBoat::mix`: one
/// engine loop at a time by the simulation's engine state, pitch and level from the shaft
/// revolutions, screws alongside, wake and wave lap by depth). `depth`: the boat's depth
/// (m, positive down).
pub(super) fn own_loop(
    l: &Loop,
    player: Option<&opensh_sim::snapshot::PlayerView>,
    depth: f64,
    listening: Listening,
) -> (f32, f32) {
    let Some(p) = player else {
        return (0.0, 1.0);
    };
    sound_map::OwnBoat::of(p, depth).mix(l.own, listening)
}

/// Volume level and pitch factors of another unit's loops from its shaft revolutions
/// (`standby`: the share of its rated revolutions its engine is recorded at).
pub(super) fn unit_loop(
    l: &Loop,
    u: &opensh_sim::snapshot::UnitView,
    standby: f32,
    submerged: bool,
    listening: Listening,
) -> (f32, f32) {
    match u.kind {
        UnitKind::Torpedo => return (1.0, 1.0),
        UnitKind::Aircraft => {
            return match l.kind {
                LoopKind::Engine | LoopKind::Mix => sound_map::AIRCRAFT_ENGINE,
                _ => (1.0, 1.0),
            };
        }
        UnitKind::Ship | UnitKind::Submarine => {}
    }
    let rpm = u.shaft_rpm.abs() as f32;
    // The rated revolutions behind the share (none known at all stop, when the loops are
    // silent anyway).
    let rated = if u.shaft_share > 1e-6 {
        (u.shaft_rpm.abs() / u.shaft_share) as f32
    } else {
        0.0
    };
    let reference = sound_map::ship_reference_rpm(rated, standby);
    let (level, pitch) = sound_map::ship_engine(reference, rpm);
    let level = if listening == Listening::Interior {
        level * sound_map::SHIP_HEARD_INSIDE
    } else {
        level
    };
    match l.kind {
        LoopKind::Engine | LoopKind::Mix => (level, pitch),
        LoopKind::Propeller => (level, sound_map::screw_beat_pitch(reference, rpm)),
        LoopKind::Wake if submerged => (0.0, 1.0),
        LoopKind::Wake if listening == Listening::BelowWater => {
            (level * sound_map::WAKE_UNDERWATER, 1.0)
        }
        LoopKind::Wake => (level, 1.0),
        LoopKind::Other => (1.0, 1.0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use opensh_formats::sdl::SoundRecord;

    /// The records in the table's file layout (length-prefixed `SoundInfo` blocks of
    /// key/value properties).
    fn sdl(records: &[SoundRecord]) -> Vec<u8> {
        fn prop(out: &mut Vec<u8>, key: &str, value: &[u8]) {
            out.extend_from_slice(&((key.len() + 1 + value.len()) as u32).to_le_bytes());
            out.extend_from_slice(key.as_bytes());
            out.push(0);
            out.extend_from_slice(value);
        }
        let text = |s: &str| [s.as_bytes(), &[0]].concat();
        let mut out = Vec::new();
        for r in records {
            let mut body = b"SoundInfo\0".to_vec();
            prop(&mut body, "Name", &text(&r.name));
            prop(&mut body, "WaveName", &text(&r.wave_name));
            prop(&mut body, "Loop", &[u8::from(r.looping)]);
            prop(&mut body, "Volume", &r.volume.to_le_bytes());
            prop(&mut body, "Is3D", &[u8::from(r.is_3d)]);
            prop(&mut body, "MinRadius", &r.min_radius.to_le_bytes());
            prop(&mut body, "MaxRadius", &r.max_radius.to_le_bytes());
            let len = body.len() + 4;
            out.extend_from_slice(&(len as u16).to_le_bytes());
            out.extend_from_slice(&((len - 4) as u16).to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&body);
        }
        out
    }

    /// A data root with a small fishing boat's fallback loops and the sinking sounds.
    fn data_root(name: &str) -> std::path::PathBuf {
        let root = std::env::temp_dir().join(format!("opensh-{name}-{}", std::process::id()));
        let dir = root.join("data").join("Sound");
        std::fs::create_dir_all(&dir).expect("temp folder");
        let tone = opensh_audio::PcmBuffer {
            sample_rate: 8000,
            channels: 1,
            samples: vec![8000; 8000],
        };
        std::fs::write(dir.join("tone.wav"), opensh_audio::pcm::encode_wav(&tone)).unwrap();
        let rec = |name: &str| SoundRecord {
            name: name.into(),
            wave_name: "tone.wav".into(),
            looping: true,
            is_3d: true,
            min_radius: 10.0,
            max_radius: 5000.0,
            ..SoundRecord::default()
        };
        let records = [
            rec("Ship.NF_boat.Engine"),
            rec("Ship.NF_boat.Propeller"),
            rec("Ship.NF_boat.Shipwake"),
            rec(sound_map::SINKING_SOUND),
            SoundRecord {
                is_3d: false,
                ..rec(sound_map::SINKING_HULL_SOUND)
            },
            SoundRecord {
                is_3d: false,
                ..rec(CALM_SEA_BED)
            },
        ];
        std::fs::write(dir.join("t.sdl"), sdl(&records)).unwrap();
        root
    }

    /// The calm sea's bed (above the water, under 7 m/s of wind).
    const CALM_SEA_BED: &str = "Ambient.OceanSkylineLight";

    fn update(audio: &mut GameAudio, snap: &Snapshot, time: f64) {
        let frame = AudioFrame {
            snapshot: snap,
            poses: &[],
            ears: Ears {
                position: DVec3::new(0.0, 5.0, 0.0),
                forward: Vec3::NEG_Z,
                up: Vec3::Y,
                listening: Listening::AboveWater,
            },
            compression: 1,
            paused: false,
            time,
        };
        audio.update(&frame, 0.05);
        audio.render_until(time);
    }

    #[test]
    fn the_sinking_sound_starts_5_m_under_and_ends_her_other_loops() {
        let root = data_root("sink-sound");
        let output = Output::Offline {
            path: None,
            sample_rate: 8000,
        };
        let options = AudioOptions {
            music: 0.0,
            ..AudioOptions::default()
        };
        let mut audio = GameAudio::open(std::slice::from_ref(&root), &output, options, 1)
            .expect("opens")
            .expect("a table");
        let mut snap = Snapshot::capture(&opensh_sim::SimState::new(1));
        let ship = UnitId(7);
        // A 30 m boat 300 m ahead under way, her reference point 5 m under.
        snap.units.push(opensh_sim::snapshot::UnitView {
            id: ship,
            kind: UnitKind::Ship,
            position: DVec3::new(0.0, -5.0, -300.0),
            alive: true,
            length: 30.0,
            shaft_rpm: 100.0,
            shaft_share: 0.5,
            ..Default::default()
        });
        let mut t = 0.0;
        let mut step = |audio: &mut GameAudio, snap: &Snapshot| {
            t += 0.05;
            update(audio, snap, t);
        };
        step(&mut audio, &snap);
        let names = |a: &GameAudio| -> Vec<String> {
            a.loop_pitches(ship).into_iter().map(|(n, _)| n).collect()
        };
        assert_eq!(
            names(&audio),
            ["Ship.NF_boat.Engine", "Ship.NF_boat.Propeller"],
            "engine and screws (no wake that deep)"
        );
        assert!(audio.sinking_sounding().is_empty(), "not at 5 m");
        // 5.01 m: the sinking sound starts, her machinery stops for good.
        snap.unit_mut(ship).unwrap().position.y = -5.01;
        step(&mut audio, &snap);
        assert_eq!(audio.sinking_sounding(), [ship]);
        assert!(names(&audio).is_empty());
        assert!(audio.loops.units[&ship].loops.is_empty());
        // Back near the surface and still under way: they do not come back, and nothing
        // ends the sinking sound but her leaving the scene.
        snap.unit_mut(ship).unwrap().position.y = -1.0;
        for _ in 0..40 {
            step(&mut audio, &snap);
        }
        assert!(names(&audio).is_empty());
        assert_eq!(audio.sinking_sounding(), [ship]);
        // On the hydrophone her 3D sound is muted; off it, heard again.
        audio.set_headphones(Some(Headphones {
            bearing: 0.0,
            volume: 1.0,
        }));
        step(&mut audio, &snap);
        assert!(!audio.loops.sinking[0].heard);
        audio.set_headphones(None);
        step(&mut audio, &snap);
        assert!(audio.loops.sinking[0].heard);
        // A voice taken from her (as the mixer's voice limit does) starts again.
        let taken = audio.loops.sinking[0].voice.expect("sounding");
        audio.audio.stop(taken, 0.0);
        for _ in 0..3 {
            step(&mut audio, &snap);
        }
        assert_eq!(audio.sinking_sounding(), [ship]);
        assert_ne!(audio.loops.sinking[0].voice, Some(taken));
        // Gone from the scene: her voice ends.
        snap.units.retain(|u| u.id != ship);
        step(&mut audio, &snap);
        step(&mut audio, &snap);
        assert!(audio.sinking_sounding().is_empty());
        assert!(audio.loops.sinking.is_empty());
        drop(audio);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_loop_or_bed_the_voice_limit_took_starts_again() {
        let root = data_root("taken-loop");
        let output = Output::Offline {
            path: None,
            sample_rate: 8000,
        };
        let options = AudioOptions {
            music: 0.0,
            ..AudioOptions::default()
        };
        let mut audio = GameAudio::open(std::slice::from_ref(&root), &output, options, 1)
            .expect("opens")
            .expect("a table");
        let mut snap = Snapshot::capture(&opensh_sim::SimState::new(1));
        let ship = UnitId(7);
        snap.units.push(opensh_sim::snapshot::UnitView {
            id: ship,
            kind: UnitKind::Ship,
            position: DVec3::new(0.0, 0.0, -300.0),
            alive: true,
            length: 30.0,
            shaft_rpm: 100.0,
            shaft_share: 0.5,
            ..Default::default()
        });
        let mut t = 0.0;
        let mut step = |audio: &mut GameAudio| {
            t += 0.05;
            update(audio, &snap, t);
        };
        step(&mut audio);
        let engine = |a: &GameAudio| {
            a.loops.units[&ship]
                .loops
                .iter()
                .find(|l| l.name == "Ship.NF_boat.Engine")
                .and_then(|l| l.voice)
        };
        let taken = engine(&audio).expect("her engine sounds");
        let bed = audio
            .ambience
            .bed_voice(CALM_SEA_BED)
            .expect("the sea's bed");
        // The mixer's voice limit takes both (as a stop does): they start again in range.
        audio.audio.stop(taken, 0.0);
        audio.audio.stop(bed, 0.0);
        for _ in 0..3 {
            step(&mut audio);
        }
        let again = engine(&audio).expect("her engine sounds again");
        assert_ne!(again, taken);
        assert!(audio.audio.is_playing(again));
        let bed_again = audio
            .ambience
            .bed_voice(CALM_SEA_BED)
            .expect("the sea again");
        assert_ne!(bed_again, bed);
        assert!(audio.audio.is_playing(bed_again));
        drop(audio);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_diving_boat_has_no_sinking_sound() {
        let has = sound_map::has_sinking_sound;
        assert!(has(UnitKind::Ship, true, false));
        assert!(has(UnitKind::Ship, false, false));
        assert!(
            !has(UnitKind::Submarine, true, false),
            "an enemy boat diving"
        );
        assert!(has(UnitKind::Submarine, false, false), "an enemy boat lost");
        assert!(!has(UnitKind::Submarine, false, true), "the player's boat");
        assert!(!has(UnitKind::Aircraft, false, false));
        assert!(!has(UnitKind::Torpedo, false, false));
    }
}
