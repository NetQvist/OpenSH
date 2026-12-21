//! The one-shots of simulation events ([`crate::sound_map`]) through the one-shot gate.

use super::loops::Sinking;
use super::*;

/// Fade when a ringing sound is cut (s; *ours*: a bell stopped, not clipped).
const RING_FADE: f32 = 0.1;

/// Where a far thunder is placed: this share of its sound's audible radius (*ours*).
const THUNDER_EDGE: f64 = 0.9;

/// The one-shot gate and what the cues of events need.
#[derive(Debug)]
pub(super) struct CueRouter {
    /// The one-shot gate (distance, per gun, per sound, global cap).
    pub(super) limiter: OneShotLimiter,
    /// The listener's position at the last update (mission frame).
    pub(super) ear: Option<DVec3>,
    /// The guns that fired, by unit and mount (`observe_guns`).
    pub(super) gun_reports: HashMap<(UnitId, u8), sound_map::GunReport>,
    /// The table's effect sounds by effect name ([`sound_map::particle_sounds`]).
    pub(super) effect_sounds: HashMap<String, String>,
    /// Simulation time of the last alarm (depth charges, damage).
    pub(super) last_alarm: Option<f64>,
    /// Simulation time of the last interior damage sound.
    pub(super) last_damage: Option<f64>,
    /// Sounds ringing on ([`sound_map::Cue::ring`]) and the audio clock at which each is
    /// cut.
    pub(super) ringing: Vec<(VoiceId, f64)>,
}

impl GameAudio {
    /// Plays a cue (as `sound` instead of the cue's own name if given) through the one-shot
    /// gate; a position makes even a table-2D sound positional.
    pub(super) fn play_cue(&mut self, cue: &sound_map::Cue, sound: Option<&str>) {
        // Above the data's `SoundEffects` compression no one-shot starts.
        if !self.one_shots_allowed() {
            return;
        }
        let name = sound.unwrap_or(cue.sound);
        let bank = self.audio.bank().clone();
        let Some(id) = bank.id(name) else {
            tracing::debug!("sound {name}: not in the table");
            return;
        };
        let Some(def) = bank.def(id) else { return };
        let length = match cue.ring {
            Some(ring) => ring * def.pitch.max(0.1),
            None => bank.buffer(id).map_or(1.0, |b| b.duration() as f32),
        };
        let distance = match (cue.at, self.cues.ear) {
            (Some(at), Some(ear)) => Some((at - ear).length() as f32),
            _ => None,
        };
        let shot = OneShot {
            sound: name,
            source: cue.source,
            distance,
            max_radius: if cue.at.is_some() {
                def.max_radius
            } else {
                0.0
            },
            priority: def.priority,
            duration: length / def.pitch.max(0.1) + cue.delay.max(def.delay),
        };
        match self.cues.limiter.admit(&shot, self.run.clock) {
            Decision::Drop(_) => return,
            Decision::Replace(old) => self.audio.stop(old, 0.05),
            Decision::Play => {}
        }
        let params = PlayParams {
            volume: opensh_audio::factor_gain(def.level, cue.volume),
            position: cue.at.map(to_f32),
            force_3d: cue.at.is_some(),
            exterior: cue.interior.then_some(false),
            delay: (cue.delay > 0.0).then_some(cue.delay),
            looping: cue.ring.map(|_| true),
            ..PlayParams::default()
        };
        match self.play(name, params) {
            Some(v) => {
                self.cues.limiter.bind(v);
                if let Some(ring) = cue.ring {
                    let start = if cue.delay > 0.0 {
                        cue.delay
                    } else {
                        def.delay
                    };
                    let until = self.run.clock + f64::from(start.max(0.0) + ring);
                    self.cues.ringing.push((v, until));
                }
            }
            None => self.cues.limiter.unbind(),
        }
    }

    /// The thunder of a lightning flash (`documentation/game/sound.md`, "Thunder"): the
    /// table's sound of the flash's particle effect `effect` (`Particles.P<nn>_<effect>`),
    /// from the bolt at `at` (mission frame), after `delay` seconds (the sound's travel).
    /// A bolt beyond the sound's audible radius is heard from its direction at the edge of
    /// that radius (the table's fall-off then makes it a far rumble). Returns whether a
    /// sound was started.
    pub fn thunder(&mut self, effect: &str, at: DVec3, delay: f32) -> bool {
        let Some(name) = self
            .cues
            .effect_sounds
            .get(&effect.to_ascii_lowercase())
            .cloned()
        else {
            tracing::debug!("thunder of {effect}: no sound in the table");
            return false;
        };
        let bank = self.audio.bank().clone();
        let Some(def) = bank.id(&name).and_then(|id| bank.def(id)) else {
            return false;
        };
        let at = match self.cues.ear {
            Some(ear) if def.max_radius > 0.0 => {
                let d = at - ear;
                let reach = f64::from(def.max_radius) * THUNDER_EDGE;
                if d.length() > reach {
                    ear + d.normalize_or_zero() * reach
                } else {
                    at
                }
            }
            _ => at,
        };
        let before = self.cues.limiter.stats().played;
        let cue = sound_map::Cue {
            delay: delay.max(0.0),
            ..sound_map::Cue::at("", at)
        };
        self.play_cue(&cue, Some(&name));
        self.cues.limiter.stats().played > before
    }

    /// Cuts the sounds that have rung their time ([`sound_map::Cue::ring`]).
    pub(super) fn stop_rung(&mut self) {
        let now = self.run.clock;
        let audio = &mut self.audio;
        self.cues.ringing.retain(|&(v, until)| {
            if now < until {
                return true;
            }
            audio.stop(v, RING_FADE);
            false
        });
    }

    pub(super) fn cue_context(&mut self, snap: &Snapshot) -> CueContext {
        let player = snap
            .player
            .as_ref()
            .and_then(|p| snap.unit(p.id))
            .map(|u| (u.id, u.position));
        CueContext {
            player,
            listening: self.listening.unwrap_or(Listening::AboveWater),
            pick: self.random() as u32,
        }
    }

    /// One-shots for the events of a tick batch (`snap`: the state after them).
    pub fn on_events(&mut self, events: &[SimEvent], snap: &Snapshot) {
        if self.run.paused {
            return;
        }
        self.music.director.on_events(events, snap);
        let player = snap.player.as_ref().map(|p| p.id);
        for e in events {
            match &e.kind {
                SimEventKind::Sunk { unit } => self.loops.sinking.push(Sinking {
                    unit: *unit,
                    lost: e.tick.seconds(),
                    watch: sound_map::WreckWatch::default(),
                    voice: None,
                }),
                SimEventKind::DepthChargeDetonated { .. } | SimEventKind::Damaged { .. } => {
                    self.cues.last_alarm = Some(e.tick.seconds());
                }
                // The hull grinding on the bottom (harder contacts also bring the damage
                // sounds of their `Damaged` event).
                SimEventKind::SeabedContact { unit, damaged, .. }
                    if Some(*unit) == player
                        && super::boat::creak_heard(
                            self.listening == Some(Listening::Interior),
                            self.run.compression,
                        ) =>
                {
                    self.boat.creak_sounds.play(
                        &mut self.audio,
                        &Creak {
                            level: if *damaged { 4 } else { 2 },
                            volume: 1.0,
                        },
                    );
                }
                // The dive sequence and the bell with the crew's answer to a dive order.
                SimEventKind::OrderAcknowledged { unit, command } if Some(*unit) == player => {
                    if let (Some(state), Some(at)) =
                        (self.boat.dive, snap.unit(*unit).map(|u| u.position))
                    {
                        let aboard =
                            matches!(self.listening, Some(Listening::Interior | Listening::Deck));
                        for cue in sound_map::order_cues(command, &state, at, aboard) {
                            self.play_cue(&cue, None);
                        }
                    }
                }
                SimEventKind::CrushDepth { unit, .. }
                    if Some(*unit) == player
                        && super::boat::creak_heard(
                            self.listening == Some(Listening::Interior),
                            self.run.compression,
                        ) =>
                {
                    self.boat.creak_sounds.play(
                        &mut self.audio,
                        &Creak {
                            level: 4,
                            volume: 1.0,
                        },
                    );
                }
                _ => {}
            }
            let ctx = self.cue_context(snap);
            // A gun the game knows sounds its own report (its muzzle effect's sound).
            let report = match &e.kind {
                SimEventKind::GunFired { unit, mount, .. } => self
                    .cues
                    .gun_reports
                    .get(&(*unit, *mount))
                    .map(|r| sound_map::report_sound(r, &self.cues.effect_sounds).to_string()),
                _ => None,
            };
            // At the hydrophone station an enemy ping comes in a little louder.
            let ping_on_headphones = match e.kind {
                SimEventKind::PingHeard { loudness, .. } if self.headphones.worn.is_some() => {
                    Some(sound_map::ping_level(loudness, true))
                }
                _ => None,
            };
            for mut cue in sound_map::event_cues(e, snap, &ctx) {
                if let Some(level) = ping_on_headphones {
                    cue = cue.level(level);
                }
                // One burst of interior damage at a time (a shock damages many systems).
                if cue.sound.starts_with("Interior.") {
                    let now = e.tick.seconds() + f64::from(cue.delay);
                    if self
                        .cues
                        .last_damage
                        .is_some_and(|t| (now - t).abs() < DAMAGE_SPACING)
                    {
                        continue;
                    }
                    self.cues.last_damage = Some(now);
                }
                self.play_cue(&cue, report.as_deref());
            }
        }
    }

    /// Notes the guns that fired in a batch of events (their muzzle effect and bore, keyed by
    /// unit and gun mount, as the game captured them with the events): each gun then sounds
    /// its own report. Call before [`Self::on_events`] for the same batch.
    pub fn observe_guns(&mut self, gun_reports: &[((UnitId, u8), sound_map::GunReport)]) {
        for (key, report) in gun_reports {
            self.cues.gun_reports.insert(*key, report.clone());
        }
    }

    /// The one-shot gate's counts (started, merged, culled, peak at once).
    pub fn one_shot_stats(&self) -> LimitStats {
        self.cues.limiter.stats()
    }
}
