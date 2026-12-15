//! The crew's spoken reports: a priority queue of utterances and their playback
//! (`documentation/audio.md`, "Crew speech").
//!
//! An utterance is a list of voice-line files said back to back by one speaker (an officer).
//! The queue follows the data's crew message table (`Message_*.cfg`,
//! `notes/content/rules/misc.md`): every message has a priority (1 = most urgent, said
//! first) and a timeout in game minutes after which a report still waiting is dropped
//! silently (the observer, 2026-12-15). Each speaker (officer) has his own waiting list; a
//! chosen utterance's voice lines play in order, back to back, never mixed with another of
//! the same speaker. Ages are measured on the game clock ([`SpeechQueue::set_game_time`]:
//! the simulation's time, so a waiting report ages faster under time compression), the
//! playing on the audio clock. On top of that:
//! - one utterance per speaker at a time, and at most [`QueueSettings::max_speakers`]
//!   speakers at once (default 2: two officers may talk over each other, the observer,
//!   2026-12-14);
//! - only the most urgent lines (priority up to [`QueueSettings::urgent_priority`], default
//!   1: the alarm calls) cut a less urgent utterance short when no voice is free or their
//!   speaker is talking; the interrupted utterance is dropped (*ours*: keeps the crash
//!   dive's call immediate);
//! - a report whose speaker already waits to say one with the same first voice line (the
//!   same report, perhaps with newer numbers) is merged into it: the newer words, the more
//!   urgent priority, the earlier place among equals, its age from the newer (*ours*);
//! - at most [`QueueSettings::max_pending`] wait per speaker; on overflow the least
//!   urgent, then the oldest, of his list goes (*ours*);
//! - a short pause ([`QueueSettings::gap`]) follows every utterance.
//!
//! Voices heard from another compartment are played as recorded by default (the observer:
//! no intercom sound in the original); [`SpeechSettings::filter_intercom`] band-limits them
//! ([`intercom_filter`]). The queue ([`SpeechQueue`]) is pure and runs on a caller-given
//! clock; [`SpeechPlayer`] plays its decisions on an [`Audio`].

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use crate::audio::{Audio, PlayParams};
use crate::bank::Bus;
use crate::mixer::VoiceId;
use crate::pcm::PcmBuffer;

/// How a voice reaches the listener.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Channel {
    /// In the same room: the recording as it is.
    #[default]
    Direct,
    /// From another compartment, over the intercom or a voice pipe: band limited.
    Intercom,
}

/// One utterance to say.
#[derive(Debug, Clone, PartialEq)]
pub struct SpeechRequest {
    /// Who speaks (any stable number per speaker, e.g. the role).
    pub speaker: u32,
    /// 1 = most urgent (the message table's `Priority`).
    pub priority: u8,
    /// Game seconds the utterance may wait before it is dropped (the message table's
    /// `Timeout` is in game minutes: × 60).
    pub timeout: f32,
    /// How it is heard.
    pub channel: Channel,
    /// Voice-line files (virtual paths), said back to back.
    pub files: Vec<String>,
}

/// Queue rules (see the module documentation; two speakers the observer's, the rest our
/// choices).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct QueueSettings {
    /// Speakers talking at the same time.
    pub max_speakers: usize,
    /// Utterances with a priority up to this interrupt less urgent ones.
    pub urgent_priority: u8,
    /// Utterances waiting at most per speaker.
    pub max_pending: usize,
    /// Pause after an utterance (seconds).
    pub gap: f32,
}

impl Default for QueueSettings {
    fn default() -> Self {
        Self {
            max_speakers: 2,
            urgent_priority: 1,
            max_pending: 4,
            gap: 0.4,
        }
    }
}

/// A queue decision.
#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    /// Stop the utterance `token` now.
    Interrupt {
        /// The utterance.
        token: u64,
    },
    /// Start `request` as utterance `token`; report its length with
    /// [`SpeechQueue::set_duration`].
    Start {
        /// The utterance.
        token: u64,
        /// What to say.
        request: SpeechRequest,
    },
}

#[derive(Debug, Clone)]
struct Pending {
    request: SpeechRequest,
    /// Game time it was queued (or merged).
    queued: f64,
    seq: u64,
}

impl Pending {
    fn order(&self) -> (u8, u64) {
        (self.request.priority, self.seq)
    }
}

/// An utterance being said.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Active {
    /// Its token.
    pub token: u64,
    /// The speaker.
    pub speaker: u32,
    /// Its priority.
    pub priority: u8,
    /// Clock time the speaker is free again (infinite until the length is known).
    pub until: f64,
}

/// The waiting lists of utterances, one per speaker, and the utterances being said (pure:
/// no sound).
#[derive(Debug, Clone, Default)]
pub struct SpeechQueue {
    settings: QueueSettings,
    /// Each speaker's waiting list (ordered by speaker: deterministic).
    pending: BTreeMap<u32, Vec<Pending>>,
    active: Vec<Active>,
    seq: u64,
    /// The game clock (seconds) the waiting reports age on.
    game: f64,
}

impl SpeechQueue {
    /// An empty queue.
    pub fn new(settings: QueueSettings) -> Self {
        Self {
            settings,
            ..Self::default()
        }
    }

    /// The rules in use.
    pub fn settings(&self) -> &QueueSettings {
        &self.settings
    }

    /// Sets the game clock (simulation seconds) the waiting reports age on. A clock set
    /// back (another mission, a loaded game) restarts the ages of what waits.
    pub fn set_game_time(&mut self, game: f64) {
        if game < self.game {
            for p in self.pending.values_mut().flatten() {
                p.queued = p.queued.min(game);
            }
        }
        self.game = game;
    }

    /// The game clock the waiting reports age on.
    pub fn game_time(&self) -> f64 {
        self.game
    }

    /// Queues an utterance on its speaker's waiting list at the current game time; `false`
    /// if it was dropped (no files, or the least urgent of a full list). A report whose
    /// speaker already waits with the same first voice line is merged into that one (see
    /// the module documentation).
    pub fn push(&mut self, request: SpeechRequest) -> bool {
        let Some(first) = request.files.first().cloned() else {
            return false;
        };
        let game = self.game;
        let list = self.pending.entry(request.speaker).or_default();
        if let Some(p) = list
            .iter_mut()
            .find(|p| p.request.files.first() == Some(&first))
        {
            let priority = p.request.priority.min(request.priority);
            p.request = request;
            p.request.priority = priority;
            p.queued = game;
            return true;
        }
        self.seq += 1;
        let seq = self.seq;
        list.push(Pending {
            request,
            queued: game,
            seq,
        });
        let mut kept = true;
        while list.len() > self.settings.max_pending.max(1) {
            // The least urgent, then the oldest.
            let worst = list
                .iter()
                .enumerate()
                .max_by_key(|(_, p)| (p.request.priority, std::cmp::Reverse(p.seq)))
                .map(|(i, _)| i);
            if let Some(i) = worst {
                kept &= list.remove(i).seq != seq;
            }
        }
        kept
    }

    fn is_urgent(&self, priority: u8) -> bool {
        priority <= self.settings.urgent_priority
    }

    /// Decides what starts and stops at audio clock time `now`: ends finished utterances,
    /// drops reports waiting longer than their timeout on the game clock, then gives the
    /// free voices to the speakers' most urgent reports (each speaker's list in priority
    /// and age order; across speakers the same), interrupting chatter for urgent ones.
    pub fn poll(&mut self, now: f64) -> Vec<Action> {
        self.active.retain(|a| a.until > now);
        let game = self.game;
        for list in self.pending.values_mut() {
            list.retain(|p| game - p.queued <= f64::from(p.request.timeout.max(0.0)));
            list.sort_by_key(Pending::order);
        }
        self.pending.retain(|_, l| !l.is_empty());
        // Each speaker offers his most urgent report.
        let mut heads: Vec<(u8, u64, u32)> = self
            .pending
            .iter()
            .filter_map(|(s, l)| l.first().map(|p| (p.request.priority, p.seq, *s)))
            .collect();
        heads.sort_unstable();
        let mut actions = Vec::new();
        for (priority, _, speaker) in heads {
            let urgent = self.is_urgent(priority);
            let chatter = |a: &Active| a.priority > self.settings.urgent_priority;
            let same = self.active.iter().position(|a| a.speaker == speaker);
            let victim = match same {
                // The speaker is talking: only an urgent line cuts chatter short.
                Some(s) => {
                    if urgent && chatter(&self.active[s]) {
                        Some(Some(s))
                    } else {
                        None
                    }
                }
                None if self.active.len() < self.settings.max_speakers.max(1) => Some(None),
                // All voices busy: an urgent line replaces the least urgent chatter.
                None if urgent => self
                    .active
                    .iter()
                    .enumerate()
                    .filter(|(_, a)| chatter(a))
                    .max_by_key(|(_, a)| a.priority)
                    .map(|(k, _)| Some(k)),
                None => None,
            };
            let Some(victim) = victim else {
                continue;
            };
            if let Some(k) = victim {
                let a = self.active.remove(k);
                actions.push(Action::Interrupt { token: a.token });
            }
            let Some(list) = self.pending.get_mut(&speaker) else {
                continue;
            };
            let p = list.remove(0);
            if list.is_empty() {
                self.pending.remove(&speaker);
            }
            self.seq += 1;
            let token = self.seq;
            self.active.push(Active {
                token,
                speaker,
                priority: p.request.priority,
                until: f64::INFINITY,
            });
            actions.push(Action::Start {
                token,
                request: p.request,
            });
        }
        actions
    }

    /// Sets the length of a started utterance (seconds from `now`); the speaker is free
    /// after it and the pause.
    pub fn set_duration(&mut self, token: u64, seconds: f64, now: f64) {
        let gap = f64::from(self.settings.gap);
        if let Some(a) = self.active.iter_mut().find(|a| a.token == token) {
            a.until = now + seconds.max(0.0) + gap;
        }
    }

    /// Ends an utterance early (it could not be played).
    pub fn finish(&mut self, token: u64) {
        self.active.retain(|a| a.token != token);
    }

    /// Forgets everything waiting and playing.
    pub fn clear(&mut self) {
        self.pending.clear();
        self.active.clear();
    }

    /// Utterances being said.
    pub fn active(&self) -> &[Active] {
        &self.active
    }

    /// Number of utterances waiting (all speakers).
    pub fn pending_len(&self) -> usize {
        self.pending.values().map(Vec::len).sum()
    }

    /// A speaker's waiting list in the order it will be said (priority, then age).
    pub fn waiting(&self, speaker: u32) -> Vec<&SpeechRequest> {
        let mut list: Vec<&Pending> = self
            .pending
            .get(&speaker)
            .map(|l| l.iter().collect())
            .unwrap_or_default();
        list.sort_by_key(|p| p.order());
        list.into_iter().map(|p| &p.request).collect()
    }

    /// Stops the utterances being said, keeping the waiting lists (a pause: the game clock
    /// stands, so nothing waiting grows older).
    pub fn end_active(&mut self) {
        self.active.clear();
    }

    /// True if nothing waits or plays.
    pub fn is_idle(&self) -> bool {
        self.pending.is_empty() && self.active.is_empty()
    }
}

/// Playback settings.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpeechSettings {
    /// Queue rules.
    pub queue: QueueSettings,
    /// Volume of every utterance (linear; the Speech bus has its own volume on top).
    pub volume: f32,
    /// Band-limit voices from another compartment ([`intercom_filter`]; default off: the
    /// observer heard no intercom sound in the original).
    pub filter_intercom: bool,
    /// Extra gain of intercom voices (1: as recorded; our choice).
    pub intercom_gain: f32,
    /// Fade when an utterance is interrupted (seconds).
    pub interrupt_fade: f32,
}

impl Default for SpeechSettings {
    fn default() -> Self {
        Self {
            queue: QueueSettings::default(),
            volume: 1.0,
            filter_intercom: false,
            intercom_gain: 1.0,
            interrupt_fade: 0.12,
        }
    }
}

/// One voice line of an utterance: (file, start offset in seconds, length in seconds,
/// recording).
pub type SpokenPart = (String, f64, f64, Arc<PcmBuffer>);

/// An utterance being said, for animating the speaker ([`SpeechPlayer::utterances`]).
#[derive(Debug, Clone)]
pub struct Utterance {
    /// The speaker.
    pub speaker: u32,
    /// Player clock time it started.
    pub start: f64,
    /// Its voice lines: (file, start offset in seconds, length in seconds, recording).
    pub parts: Vec<SpokenPart>,
}

impl Utterance {
    /// Total length (seconds).
    pub fn duration(&self) -> f64 {
        self.parts.last().map_or(0.0, |p| p.1 + p.2)
    }

    /// The voice line playing `t` seconds into the utterance and the time into it.
    pub fn part_at(&self, t: f64) -> Option<(&SpokenPart, f64)> {
        self.parts
            .iter()
            .find(|p| t >= p.1 && t < p.1 + p.2)
            .map(|p| (p, t - p.1))
    }
}

/// Filtered recordings kept for the intercom.
const FILTER_CACHE: usize = 64;

/// Plays the crew's utterances through a [`SpeechQueue`] on the Speech bus.
#[derive(Debug, Default)]
pub struct SpeechPlayer {
    queue: SpeechQueue,
    settings: SpeechSettings,
    clock: f64,
    /// Token → its voices and channel.
    voices: HashMap<u64, (Vec<VoiceId>, Channel)>,
    /// Token → what it says (for the speakers' mouths).
    said: HashMap<u64, Utterance>,
    filtered: HashMap<String, Arc<PcmBuffer>>,
}

impl SpeechPlayer {
    /// A player with `settings`.
    pub fn new(settings: SpeechSettings) -> Self {
        Self {
            queue: SpeechQueue::new(settings.queue),
            settings,
            ..Self::default()
        }
    }

    /// The player's clock (seconds of [`SpeechPlayer::update`] time).
    pub fn clock(&self) -> f64 {
        self.clock
    }

    /// The queue (for inspection).
    pub fn queue(&self) -> &SpeechQueue {
        &self.queue
    }

    /// Queues an utterance; `false` if dropped (see [`SpeechQueue::push`]).
    pub fn say(&mut self, request: SpeechRequest) -> bool {
        self.queue.push(request)
    }

    /// Sets the game clock (simulation seconds) the waiting reports age on
    /// ([`SpeechQueue::set_game_time`]).
    pub fn set_game_time(&mut self, game: f64) {
        self.queue.set_game_time(game);
    }

    /// The utterance volume (0..1).
    pub fn volume(&self) -> f32 {
        self.settings.volume
    }

    /// Sets the utterance volume; voices already speaking ramp to it.
    pub fn set_volume(&mut self, audio: &mut Audio, volume: f32) {
        self.settings.volume = volume.clamp(0.0, 4.0);
        for (ids, channel) in self.voices.values() {
            let gain = self.gain(*channel);
            for id in ids {
                audio.set_volume(*id, gain, 0.1);
            }
        }
    }

    fn gain(&self, channel: Channel) -> f32 {
        self.settings.volume
            * match channel {
                Channel::Direct => 1.0,
                Channel::Intercom => self.settings.intercom_gain,
            }
    }

    /// Advances the clock by `dt` seconds and starts or interrupts utterances.
    pub fn update(&mut self, audio: &mut Audio, dt: f64) {
        self.clock += dt.max(0.0);
        let now = self.clock;
        let live: Vec<u64> = self.queue.active().iter().map(|a| a.token).collect();
        self.voices.retain(|t, _| live.contains(t));
        self.said.retain(|t, _| live.contains(t));
        for action in self.queue.poll(now) {
            match action {
                Action::Interrupt { token } => {
                    self.said.remove(&token);
                    if let Some((ids, _)) = self.voices.remove(&token) {
                        for id in ids {
                            audio.stop(id, self.settings.interrupt_fade);
                        }
                    }
                }
                Action::Start { token, request } => {
                    let (ids, seconds, parts) = self.start(audio, &request);
                    tracing::debug!(
                        clock = now,
                        priority = request.priority,
                        seconds,
                        "speech start {:?}",
                        request.files
                    );
                    if ids.is_empty() {
                        self.queue.finish(token);
                    } else {
                        self.queue.set_duration(token, seconds, now);
                        self.voices.insert(token, (ids, request.channel));
                        self.said.insert(
                            token,
                            Utterance {
                                speaker: request.speaker,
                                start: now,
                                parts,
                            },
                        );
                    }
                }
            }
        }
    }

    /// The utterances being said now (each until its last voice line has played).
    pub fn utterances(&self) -> impl Iterator<Item = &Utterance> + '_ {
        let now = self.clock;
        self.said
            .values()
            .filter(move |u| now >= u.start && now < u.start + u.duration())
    }

    /// Plays the files of a request back to back; the voices, the total length and the
    /// voice lines (file, offset, length, recording).
    fn start(
        &mut self,
        audio: &mut Audio,
        request: &SpeechRequest,
    ) -> (Vec<VoiceId>, f64, Vec<SpokenPart>) {
        let gain = self.gain(request.channel);
        let mut ids = Vec::new();
        let mut parts = Vec::new();
        let mut offset = 0.0f64;
        for f in &request.files {
            let buffer = match audio.bank().file_buffer(f) {
                Ok(b) => b,
                Err(e) => {
                    tracing::debug!("voice line {f}: {e}");
                    continue;
                }
            };
            let buffer = match request.channel {
                Channel::Intercom if self.settings.filter_intercom => self.filtered(f, &buffer),
                _ => buffer,
            };
            let seconds = buffer.duration();
            parts.push((f.clone(), offset, seconds, buffer.clone()));
            let params = PlayParams {
                volume: gain,
                delay: Some(offset as f32),
                exterior: Some(false),
                ..PlayParams::default()
            };
            match audio.play_buffer(buffer, f, Bus::Speech, params) {
                Ok(id) => ids.push(id),
                Err(e) => tracing::debug!("voice line {f}: {e}"),
            }
            offset += seconds;
        }
        (ids, offset, parts)
    }

    fn filtered(&mut self, path: &str, buffer: &PcmBuffer) -> Arc<PcmBuffer> {
        let key = opensh_vfs::normalise(path);
        if let Some(b) = self.filtered.get(&key) {
            return b.clone();
        }
        if self.filtered.len() >= FILTER_CACHE {
            self.filtered.clear();
        }
        let b = Arc::new(intercom_filter(buffer));
        self.filtered.insert(key, b.clone());
        b
    }

    /// Stops every utterance and forgets the queue.
    pub fn stop_all(&mut self, audio: &mut Audio, fade: f32) {
        self.stop_speaking(audio, fade);
        self.queue.clear();
    }

    /// Stops the utterances being said but keeps the waiting lists (a pause).
    pub fn stop_speaking(&mut self, audio: &mut Audio, fade: f32) {
        for (ids, _) in self.voices.values() {
            for id in ids {
                audio.stop(*id, fade);
            }
        }
        self.voices.clear();
        self.said.clear();
        self.queue.end_active();
    }

    /// True if nothing waits or plays.
    pub fn is_idle(&self) -> bool {
        self.queue.is_idle()
    }
}

/// Lower and upper band edge of the intercom (Hz; a telephone-like band, our choice).
pub const INTERCOM_BAND: (f32, f32) = (350.0, 3200.0);

/// A second-order filter section (RBJ cookbook coefficients, direct form I).
#[derive(Debug, Clone, Copy)]
struct Biquad {
    b: [f32; 3],
    a: [f32; 2],
    x: [f32; 2],
    y: [f32; 2],
}

impl Biquad {
    fn new(high_pass: bool, cutoff: f32, rate: f32) -> Self {
        let w = std::f32::consts::TAU * (cutoff / rate).min(0.49);
        let (sin, cos) = w.sin_cos();
        let alpha = sin / (2.0 * std::f32::consts::FRAC_1_SQRT_2);
        let a0 = 1.0 + alpha;
        let b = if high_pass {
            [(1.0 + cos) / 2.0, -(1.0 + cos), (1.0 + cos) / 2.0]
        } else {
            [(1.0 - cos) / 2.0, 1.0 - cos, (1.0 - cos) / 2.0]
        };
        Self {
            b: b.map(|v| v / a0),
            a: [-2.0 * cos / a0, (1.0 - alpha) / a0],
            x: [0.0; 2],
            y: [0.0; 2],
        }
    }

    fn run(&mut self, x: f32) -> f32 {
        let y = self.b[0] * x + self.b[1] * self.x[0] + self.b[2] * self.x[1]
            - self.a[0] * self.y[0]
            - self.a[1] * self.y[1];
        self.x = [x, self.x[0]];
        self.y = [y, self.y[0]];
        y
    }
}

/// The intercom sound of a recording: band limited to [`INTERCOM_BAND`] (two second-order
/// sections at each edge) and softly saturated, peak level kept. Channels are filtered
/// separately; the length and rate stay.
pub fn intercom_filter(input: &PcmBuffer) -> PcmBuffer {
    let channels = usize::from(input.channels.max(1));
    let rate = input.sample_rate.max(1) as f32;
    let mut out = vec![0f32; input.samples.len()];
    for c in 0..channels {
        let mut stages = [
            Biquad::new(true, INTERCOM_BAND.0, rate),
            Biquad::new(true, INTERCOM_BAND.0, rate),
            Biquad::new(false, INTERCOM_BAND.1, rate),
            Biquad::new(false, INTERCOM_BAND.1, rate),
        ];
        for i in (c..input.samples.len()).step_by(channels) {
            let mut v = f32::from(input.samples[i]) / 32768.0;
            for s in &mut stages {
                v = s.run(v);
            }
            out[i] = v;
        }
    }
    // Soft saturation at a fixed drive, then back to the input's peak.
    const DRIVE: f32 = 2.5;
    for v in &mut out {
        *v = (*v * DRIVE).tanh();
    }
    let peak_in = input
        .samples
        .iter()
        .map(|s| f32::from(*s).abs() / 32768.0)
        .fold(0.0, f32::max);
    let peak_out = out.iter().map(|v| v.abs()).fold(0.0, f32::max);
    let scale = if peak_out > 1e-6 {
        peak_in / peak_out
    } else {
        0.0
    };
    PcmBuffer {
        sample_rate: input.sample_rate,
        channels: input.channels,
        samples: out
            .iter()
            .map(|v| (v * scale * 32767.0).round().clamp(-32768.0, 32767.0) as i16)
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The queue with a single voice (the rules apart from the voice count).
    const ONE_VOICE: QueueSettings = QueueSettings {
        max_speakers: 1,
        urgent_priority: 2,
        max_pending: 8,
        gap: 0.4,
    };

    fn req(speaker: u32, priority: u8, file: &str) -> SpeechRequest {
        SpeechRequest {
            speaker,
            priority,
            timeout: 20.0,
            channel: Channel::Direct,
            files: vec![file.to_string()],
        }
    }

    /// Queues `r` at time `t` (game and audio clock alike).
    fn push(q: &mut SpeechQueue, r: SpeechRequest, t: f64) -> bool {
        q.set_game_time(t);
        q.push(r)
    }

    /// Polls at time `t` (game and audio clock alike).
    fn poll(q: &mut SpeechQueue, t: f64) -> Vec<Action> {
        q.set_game_time(t);
        q.poll(t)
    }

    fn started(actions: &[Action]) -> Vec<String> {
        actions
            .iter()
            .filter_map(|a| match a {
                Action::Start { request, .. } => Some(request.files[0].clone()),
                Action::Interrupt { .. } => None,
            })
            .collect()
    }

    fn start_token(actions: &[Action]) -> u64 {
        actions
            .iter()
            .find_map(|a| match a {
                Action::Start { token, .. } => Some(*token),
                Action::Interrupt { .. } => None,
            })
            .unwrap()
    }

    #[test]
    fn one_at_a_time_by_priority_then_age() {
        let mut q = SpeechQueue::new(ONE_VOICE);
        push(&mut q, req(1, 6, "a"), 0.0);
        push(&mut q, req(2, 4, "b"), 0.0);
        push(&mut q, req(3, 6, "c"), 0.0);
        assert!(push(&mut q, req(1, 6, "a"), 0.1), "merged");
        assert_eq!(q.pending_len(), 3);
        let a = poll(&mut q, 0.0);
        assert_eq!(started(&a), ["b"]);
        q.set_duration(start_token(&a), 1.0, 0.0);
        assert!(poll(&mut q, 1.2).is_empty(), "still in the pause");
        let a = poll(&mut q, 1.5);
        assert_eq!(started(&a), ["a"]);
        q.set_duration(start_token(&a), 1.0, 1.5);
        assert_eq!(started(&poll(&mut q, 3.0)), ["c"]);
    }

    #[test]
    fn urgent_interrupts_chatter_not_urgent() {
        let mut q = SpeechQueue::new(QueueSettings {
            urgent_priority: 2,
            ..ONE_VOICE
        });
        push(&mut q, req(1, 6, "chatter"), 0.0);
        let a = poll(&mut q, 0.0);
        q.set_duration(start_token(&a), 5.0, 0.0);
        push(&mut q, req(2, 3, "report"), 0.5);
        assert!(poll(&mut q, 0.5).is_empty(), "a priority 3 report waits");
        push(&mut q, req(3, 1, "flooding"), 1.0);
        let a = poll(&mut q, 1.0);
        assert!(matches!(a[0], Action::Interrupt { .. }));
        assert_eq!(started(&a), ["flooding"]);
        q.set_duration(start_token(&a), 2.0, 1.0);
        push(&mut q, req(4, 2, "impact"), 1.5);
        assert!(poll(&mut q, 1.5).is_empty(), "urgent does not cut urgent");
        assert_eq!(started(&poll(&mut q, 3.5)), ["impact"]);
    }

    #[test]
    fn same_speaker_never_overlaps_with_two_voices() {
        let mut q = SpeechQueue::new(QueueSettings {
            max_speakers: 2,
            ..QueueSettings::default()
        });
        push(&mut q, req(1, 5, "x"), 0.0);
        push(&mut q, req(1, 5, "y"), 0.0);
        push(&mut q, req(2, 5, "z"), 0.0);
        let a = poll(&mut q, 0.0);
        assert_eq!(started(&a), ["x", "z"]);
        assert_eq!(q.pending_len(), 1);
        // Speaker 1 urgent while speaking chatter: replaces it.
        push(&mut q, req(1, 1, "u"), 0.1);
        let a = poll(&mut q, 0.1);
        assert_eq!(started(&a), ["u"]);
        assert_eq!(q.active().iter().filter(|a| a.speaker == 1).count(), 1);
    }

    #[test]
    fn each_speaker_has_his_own_bounded_list() {
        let mut q = SpeechQueue::new(QueueSettings {
            max_pending: 2,
            ..ONE_VOICE
        });
        push(&mut q, req(9, 5, "speaking"), 0.0);
        let a = poll(&mut q, 0.0);
        q.set_duration(start_token(&a), 30.0, 0.0);
        assert!(push(&mut q, req(1, 4, "a"), 0.0));
        assert!(push(&mut q, req(1, 9, "low"), 0.0));
        assert!(push(&mut q, req(1, 3, "high"), 0.0));
        // Speaker 1's list is full: his least urgent went; speaker 2's list is his own.
        let files = |q: &SpeechQueue, s| -> Vec<String> {
            q.waiting(s).iter().map(|r| r.files[0].clone()).collect()
        };
        assert_eq!(files(&q, 1), ["high", "a"]);
        assert!(
            !push(&mut q, req(1, 9, "lower"), 0.0),
            "the newcomer is the least urgent"
        );
        assert!(push(&mut q, req(2, 9, "b"), 0.0));
        assert!(push(&mut q, req(2, 9, "c"), 0.0));
        assert_eq!(files(&q, 2), ["b", "c"]);
        assert_eq!(q.pending_len(), 4);
        q.clear();
        assert!(q.is_idle());
    }

    #[test]
    fn a_report_already_waiting_is_merged() {
        let mut q = SpeechQueue::new(ONE_VOICE);
        push(&mut q, req(9, 1, "speaking"), 0.0);
        let a = poll(&mut q, 0.0);
        q.set_duration(start_token(&a), 600.0, 0.0);
        let contact = |p, bearing: &str| SpeechRequest {
            files: vec!["contact".into(), bearing.into()],
            ..req(1, p, "")
        };
        push(&mut q, contact(5, "045"), 0.0);
        push(&mut q, req(1, 5, "other"), 1.0);
        // The same report again with a newer bearing and more urgent: one entry, the new
        // words, the more urgent priority.
        assert!(push(&mut q, contact(3, "050"), 2.0));
        assert_eq!(q.pending_len(), 2);
        let w = q.waiting(1);
        assert_eq!(w[0].files, ["contact", "050"]);
        assert_eq!(w[0].priority, 3);
        // Less urgent again: keeps the priority and its place before "other".
        push(&mut q, contact(7, "055"), 3.0);
        let w = q.waiting(1);
        assert_eq!((w[0].files[1].as_str(), w[0].priority), ("055", 3));
        assert_eq!(w[1].files, ["other"]);
    }

    #[test]
    fn reports_time_out_in_game_minutes() {
        let mut q = SpeechQueue::new(ONE_VOICE);
        push(&mut q, req(9, 1, "speaking"), 0.0);
        let a = poll(&mut q, 0.0);
        q.set_duration(start_token(&a), 1.0e6, 0.0);
        let mut short = req(1, 4, "five minutes");
        short.timeout = 5.0 * 60.0;
        push(&mut q, short, 0.0);
        push(&mut q, req(2, 4, "twenty minutes"), 0.0);
        q.pending.get_mut(&2).unwrap()[0].request.timeout = 20.0 * 60.0;
        // At 1024× one real second is 1024 game seconds: one real second later (audio
        // clock 1 s) the five-minute report is gone, the twenty-minute one waits.
        q.set_game_time(1024.0);
        q.poll(1.0);
        assert_eq!(q.pending_len(), 1);
        assert_eq!(q.waiting(2).len(), 1);
        q.set_game_time(20.0 * 60.0 + 1.0);
        q.poll(3.1);
        assert_eq!(q.pending_len(), 0, "past its timeout: dropped silently");
        // A clock set back (a loaded game) restarts the ages.
        let mut late = req(3, 4, "late");
        late.timeout = 60.0;
        q.push(late);
        q.set_game_time(10.0);
        q.poll(3.2);
        q.set_game_time(65.0);
        q.poll(3.3);
        assert_eq!(q.pending_len(), 1);
        q.set_game_time(71.0);
        q.poll(3.4);
        assert_eq!(q.pending_len(), 0);
    }

    #[test]
    fn an_utterance_is_said_whole_and_in_order() {
        let mut q = SpeechQueue::new(QueueSettings::default());
        let long = SpeechRequest {
            files: vec!["contact".into(), "0".into(), "4".into(), "5_end".into()],
            ..req(1, 5, "")
        };
        push(&mut q, long.clone(), 0.0);
        push(&mut q, req(1, 5, "second"), 0.0);
        let a = poll(&mut q, 0.0);
        let Action::Start { token, request } = &a[0] else {
            panic!("{a:?}");
        };
        assert_eq!(request.files, long.files, "every piece, in order");
        q.set_duration(*token, 3.0, 0.0);
        // The speaker's next report waits for the whole utterance and its pause.
        assert!(poll(&mut q, 1.0).is_empty());
        assert!(poll(&mut q, 3.2).is_empty());
        assert_eq!(started(&poll(&mut q, 3.5)), ["second"]);
    }

    #[test]
    fn two_voices_at_once_and_only_the_alarm_cuts_in() {
        let mut q = SpeechQueue::new(QueueSettings::default());
        push(&mut q, req(1, 4, "contact"), 0.0);
        push(&mut q, req(2, 2, "impact"), 0.0);
        push(&mut q, req(3, 3, "pinging"), 0.0);
        let a = poll(&mut q, 0.0);
        assert_eq!(
            started(&a),
            ["impact", "pinging"],
            "two officers talk at once"
        );
        for t in a.iter().filter_map(|a| match a {
            Action::Start { token, .. } => Some(*token),
            Action::Interrupt { .. } => None,
        }) {
            q.set_duration(t, 4.0, 0.0);
        }
        assert!(
            poll(&mut q, 1.0).is_empty(),
            "a third waits, priority 2 cuts nobody short"
        );
        push(&mut q, req(4, 2, "urgent"), 1.0);
        assert!(poll(&mut q, 1.0).is_empty());
        push(&mut q, req(5, 1, "crash dive"), 1.5);
        let a = poll(&mut q, 1.5);
        assert!(matches!(a[0], Action::Interrupt { .. }), "{a:?}");
        assert_eq!(started(&a), ["crash dive"]);
        assert_eq!(q.active().len(), 2);
    }

    #[test]
    fn intercom_filter_cuts_lows_and_highs() {
        let rate = 44_100u32;
        let n = rate as usize / 2;
        let mix = PcmBuffer {
            sample_rate: rate,
            channels: 1,
            samples: (0..n)
                .map(|i| {
                    let t = i as f32 / rate as f32;
                    let s = [60.0f32, 1000.0, 12_000.0]
                        .iter()
                        .map(|hz| (t * hz * std::f32::consts::TAU).sin())
                        .sum::<f32>();
                    (s * 3000.0) as i16
                })
                .collect(),
        };
        // Power at one frequency over the second half (Goertzel).
        let power = |b: &PcmBuffer, hz: f32| {
            let w = std::f32::consts::TAU * hz / rate as f32;
            let (mut s1, mut s2) = (0.0f32, 0.0f32);
            for x in &b.samples[n / 2..] {
                let s0 = f32::from(*x) + 2.0 * w.cos() * s1 - s2;
                s2 = s1;
                s1 = s0;
            }
            s1 * s1 + s2 * s2 - 2.0 * w.cos() * s1 * s2
        };
        let out = intercom_filter(&mix);
        assert_eq!(out.samples.len(), n);
        let ratio = |b: &PcmBuffer, hz: f32| power(b, hz) / power(b, 1000.0);
        // Input: equal parts. Output: 60 Hz and 12 kHz at least 20 dB under 1 kHz.
        assert!(ratio(&mix, 60.0) > 0.5 && ratio(&mix, 12_000.0) > 0.5);
        assert!(ratio(&out, 60.0) < 0.01, "{}", ratio(&out, 60.0));
        assert!(ratio(&out, 12_000.0) < 0.01, "{}", ratio(&out, 12_000.0));
        let peak = |b: &PcmBuffer| b.samples.iter().map(|s| s.unsigned_abs()).max().unwrap();
        assert!(peak(&out).abs_diff(peak(&mix)) <= 2, "peak kept");
    }
}
