//! Applying the control thread's commands: starting voices and streams, buses, ramps.

use super::*;

impl Mixer {
    pub(super) fn apply(&mut self, cmd: Command) {
        match cmd {
            Command::Play(start) => self.start(start),
            Command::PlayStream(start) => self.start_stream(start),
            Command::Stop { id, fade } => {
                let frames = self.seconds_to_frames(fade);
                if let Some(v) = self.voice_mut(id) {
                    v.stopping = true;
                    v.fade.set(0.0, frames.max(BLOCK_FRAMES as f32));
                } else if let Some(s) = self.streams.iter_mut().find(|s| s.id == id) {
                    s.stopping = true;
                    s.fade.set(0.0, frames.max(BLOCK_FRAMES as f32));
                }
            }
            Command::SetGain { id, gain, ramp } => {
                let frames = self.seconds_to_frames(ramp);
                if let Some(v) = self.voice_mut(id) {
                    v.gain.set(gain.max(0.0), frames);
                } else if let Some(s) = self.streams.iter_mut().find(|s| s.id == id) {
                    s.gain.set(gain.max(0.0), frames);
                }
            }
            Command::SetPitch { id, pitch, ramp } => {
                let frames = self.seconds_to_frames(ramp);
                if let Some(v) = self.voice_mut(id) {
                    v.pitch.set(pitch.clamp(0.05, 8.0), frames);
                }
            }
            Command::SetPosition {
                id,
                position,
                velocity,
            } => {
                if let Some(v) = self.voice_mut(id)
                    && let Some(s) = v.spatial.as_mut()
                {
                    s.position = position;
                    s.velocity = velocity;
                }
            }
            Command::SetOcclusion { id, amount } => {
                if let Some(v) = self.voice_mut(id) {
                    v.occlusion = amount.clamp(0.0, 1.0);
                }
            }
            Command::SetListener(l) => self.listener = l,
            Command::SetEnvironment(e) => self.env = e,
            Command::SetBusGain { bus, gain, ramp } => {
                let frames = self.seconds_to_frames(ramp);
                self.buses[bus as usize].set(gain.max(0.0), frames);
            }
            Command::SetMasterGain { gain, ramp } => {
                let frames = self.seconds_to_frames(ramp);
                self.master.set(gain.max(0.0), frames);
            }
            Command::SetCategoryLevel {
                category,
                level,
                ramp,
            } => {
                let frames = self.seconds_to_frames(ramp);
                self.categories[category as usize].set(level.clamp(0.0, 1.0), frames);
            }
            Command::SetMasterLevel { level, ramp } => {
                let frames = self.seconds_to_frames(ramp);
                self.master_level.set(level.clamp(0.0, 1.0), frames);
            }
            Command::StopAll { bus, fade } => {
                let frames = self.seconds_to_frames(fade).max(BLOCK_FRAMES as f32);
                for v in &mut self.voices {
                    if bus.is_none_or(|b| b as usize == v.bus) {
                        v.stopping = true;
                        v.fade.set(0.0, frames);
                    }
                }
                for s in &mut self.streams {
                    if bus.is_none_or(|b| b as usize == s.bus) {
                        s.stopping = true;
                        s.fade.set(0.0, frames);
                    }
                }
            }
        }
    }

    pub(super) fn voice_mut(&mut self, id: VoiceId) -> Option<&mut Voice> {
        self.voices.iter_mut().find(|v| v.id == id)
    }

    pub(super) fn start(&mut self, s: VoiceStart) {
        if s.buffer.frames() == 0 {
            self.retire(s.id, s.buffer);
            return;
        }
        let fade_frames = self.seconds_to_frames(s.fade_in);
        let mut fade = Ramp::new(if fade_frames > 1.0 { 0.0 } else { 1.0 });
        fade.set(1.0, fade_frames);
        let base_rate = s.buffer.sample_rate as f64 / self.sample_rate as f64;
        let mut voice = Voice {
            id: s.id,
            buffer: s.buffer,
            bus: s.bus as usize,
            pos: 0.0,
            base_rate,
            gain: Ramp::new(s.gain.max(0.0)),
            pitch: Ramp::new(s.pitch.clamp(0.05, 8.0)),
            fade,
            looping: s.looping,
            delay: s.delay_frames,
            stopping: false,
            spatial: s.spatial,
            exterior: s.exterior,
            occlusion: s.occlusion.clamp(0.0, 1.0),
            category: s.category as usize,
            last: [0.0; 2],
            lp: [0.0; 2],
            fresh: true,
            heard: 0.0,
        };
        // How loud it starts (its fade-in aside).
        let ([l, r], _, _) = self.voice_params(&voice, voice.gain.value);
        voice.heard = l.max(r);
        if self.voices.len() >= self.max_voices {
            // Full: the quietest voice gives way (*ours*; the table's priority is no
            // importance), unless the new one would be quieter still or is silent itself
            // (a silent voice never pushes out another silent one, held loops included).
            // A bed (a background loop on the ambience bus, not placed in the scene) is
            // never taken and always gets a place: it starts silent and is raised by its
            // switch steps, so its first level says nothing of how loud it is.
            let bed = voice.is_bed();
            let quietest = self
                .voices
                .iter()
                .enumerate()
                .filter(|(_, v)| !v.is_bed())
                .min_by(|a, b| a.1.heard.total_cmp(&b.1.heard))
                .map(|(i, v)| (i, v.heard));
            match quietest {
                Some((i, heard)) if bed || (voice.heard > 0.0 && heard <= voice.heard) => {
                    let old = self.voices.swap_remove(i);
                    self.retire(old.id, old.buffer);
                }
                _ => {
                    self.retire(voice.id, voice.buffer);
                    return;
                }
            }
        }
        self.voices.push(voice);
    }

    pub(super) fn start_stream(&mut self, s: StreamStart) {
        if self.streams.len() >= MAX_STREAMS {
            s.shared.ended.store(true, Ordering::Release);
            self.retire_event(Event::StreamFinished {
                id: s.id,
                ring: s.ring,
            });
            return;
        }
        let fade_frames = self.seconds_to_frames(s.fade_in);
        let mut fade = Ramp::new(if fade_frames > 1.0 { 0.0 } else { 1.0 });
        fade.set(1.0, fade_frames);
        self.streams.push(StreamVoice {
            id: s.id,
            ring: s.ring,
            shared: s.shared,
            bus: s.bus as usize,
            category: Category::of_bus(s.bus) as usize,
            rate: s.sample_rate as f64 / self.sample_rate as f64,
            frac: 2.0,
            cur: [0.0; 2],
            next: [0.0; 2],
            have: 0,
            gain: Ramp::new(s.gain.max(0.0)),
            fade,
            stopping: false,
            last: 0.0,
            fresh: true,
        });
    }

    pub(super) fn retire(&mut self, id: VoiceId, buffer: Arc<PcmBuffer>) {
        self.retire_event(Event::Finished { id, buffer });
    }

    pub(super) fn retire_event(&mut self, ev: Event) {
        if let Err(rtrb::PushError::Full(ev)) = self.events.push(ev) {
            if self.pending.len() < self.pending.capacity() {
                self.pending.push(ev);
            } else {
                // Practically unreachable (the game never drains events): dropping here may
                // free the buffer on this thread, which is still correct, only not ideal.
                tracing::warn!("audio event ring and backlog full");
            }
        }
    }

    pub(super) fn flush_events(&mut self) {
        while let Some(ev) = self.pending.pop() {
            if let Err(rtrb::PushError::Full(ev)) = self.events.push(ev) {
                self.pending.push(ev);
                break;
            }
        }
    }
}
