//! The units' looping voices (engines, propellers, wakes, running torpedoes), the sinking
//! ships and the lifeboats.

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
}

/// A sinking ship sounding while she goes down ([`sound_map::WreckWatch::sounds`]).
#[derive(Debug, Clone)]
pub(super) struct Sinking {
    pub(super) unit: UnitId,
    /// When she was lost (simulation seconds).
    pub(super) lost: f64,
    /// Her depth so far.
    pub(super) watch: sound_map::WreckWatch,
    pub(super) voice: Option<VoiceId>,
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
            let keep = near.iter().any(|(k, _)| k == key);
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

    pub(super) fn update_sinking(&mut self, frame: &AudioFrame) {
        let now = frame.time;
        let mut sinking = std::mem::take(&mut self.loops.sinking);
        sinking.retain_mut(|s| {
            let unit = frame.snapshot.unit(s.unit);
            let pos = unit.map(|u| to_f32(u.position));
            let depth = unit.map(|u| u.heave - u.position.y);
            if !s.watch.sounds(s.lost, now, depth) {
                if let Some(v) = s.voice.take() {
                    self.audio.stop(v, 3.0);
                }
                return false;
            }
            let pos = pos.unwrap_or(Vec3::ZERO);
            match s.voice {
                Some(v) => self.audio.set_position(v, pos, Vec3::ZERO),
                None => {
                    s.voice = self.play(
                        "Ship.Sink",
                        PlayParams {
                            fade_in: 1.0,
                            ..PlayParams::at(pos)
                        },
                    );
                }
            }
            true
        });
        self.loops.sinking = sinking;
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
