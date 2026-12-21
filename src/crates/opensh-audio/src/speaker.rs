//! The crew's spoken reports: a priority queue of utterances and their playback
//! (`documentation/audio/crew-speech.md`, "Crew speech").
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
//! - a short pause ([`QueueSettings::gap`]) follows every utterance;
//! - a speaker may need a rest after it before his next report ([`SpeechQueue::set_rest`]:
//!   the watch officer raises his binoculars again first, *data*); what he has waiting is
//!   merged meanwhile. Lines more urgent than [`REST_PRIORITY`] do not wait for it.
//!
//! The waiting lists survive a saved game ([`SpeechQueue::snapshot`],
//! [`SpeechQueue::restore`]): every waiting report with its lines, priority, timeout and
//! the game time it was queued; an utterance being said at the save goes back among the
//! waiting, first among its speaker's reports of its priority, and is said from its start
//! after the load, its age counted from the save (*ours*).
//!
//! Voices heard from another compartment are played as recorded by default (the observer
//! heard no intercom sound in play); [`SpeechSettings::filter_intercom`] band-limits them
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

/// Reports from this priority on wait out the speaker's rest ([`SpeechQueue::set_rest`]);
/// order echoes and alarms are more urgent (*ours*).
pub const REST_PRIORITY: u8 = 4;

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

/// A waiting report as saved ([`SpeechSnapshot`]).
#[derive(Debug, Clone, PartialEq)]
pub struct WaitingReport {
    /// The report: its speaker, voice lines (the first is the key it merges on), priority,
    /// timeout and channel.
    pub request: SpeechRequest,
    /// Game time (seconds) it was queued or last merged: its age runs from here.
    pub queued: f64,
}

/// Every speaker's waiting list, as a saved game keeps it ([`SpeechQueue::snapshot`],
/// [`SpeechQueue::restore`]). Never the playing utterance's position: an utterance being
/// said is kept as waiting, to be said again from its start.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SpeechSnapshot {
    /// The game clock (seconds) at the snapshot.
    pub game: f64,
    /// The waiting reports of all speakers in the order they were queued (the order among
    /// reports of equal priority).
    pub waiting: Vec<WaitingReport>,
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
    /// The waiting entry each utterance being said came from (by token), for a snapshot.
    playing: BTreeMap<u64, Pending>,
    seq: u64,
    /// The game clock (seconds) the waiting reports age on.
    game: f64,
    /// Seconds a speaker needs after an utterance before his next report.
    rests: BTreeMap<u32, f64>,
    /// Clock time a speaker's rest ends.
    resting: BTreeMap<u32, f64>,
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
        self.forget_ended();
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
        self.resting.retain(|_, until| *until > now);
        for (priority, _, speaker) in heads {
            if priority >= REST_PRIORITY && self.resting.contains_key(&speaker) {
                continue;
            }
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
                self.playing.remove(&a.token);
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
            self.playing.insert(token, p.clone());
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
            if let Some(rest) = self.rests.get(&a.speaker) {
                self.resting
                    .insert(a.speaker, now + seconds.max(0.0) + rest.max(gap));
            }
        }
    }

    /// The seconds `speaker` needs after an utterance before his next report (0: none).
    pub fn set_rest(&mut self, speaker: u32, seconds: f64) {
        if seconds > 0.0 {
            self.rests.insert(speaker, seconds);
        } else {
            self.rests.remove(&speaker);
            self.resting.remove(&speaker);
        }
    }

    /// Ends an utterance early (it could not be played).
    pub fn finish(&mut self, token: u64) {
        self.active.retain(|a| a.token != token);
        self.forget_ended();
    }

    /// Forgets the waiting entries of utterances no longer being said.
    fn forget_ended(&mut self) {
        let active = &self.active;
        self.playing
            .retain(|t, _| active.iter().any(|a| a.token == *t));
    }

    /// Forgets everything waiting and playing.
    pub fn clear(&mut self) {
        self.pending.clear();
        self.active.clear();
        self.playing.clear();
        self.resting.clear();
    }

    /// Every waiting report for a saved game, in the order they were queued, with the game
    /// clock. An utterance being said goes in as waiting again, aged from now, in its
    /// place among the waiting (first among its speaker's reports of its priority): after
    /// a load it is said from its start.
    pub fn snapshot(&self) -> SpeechSnapshot {
        let game = self.game;
        let waiting = self.pending.values().flatten().map(|p| (p, p.queued));
        let said = self
            .active
            .iter()
            .filter_map(|a| self.playing.get(&a.token))
            .map(|p| (p, game));
        let mut all: Vec<(u64, WaitingReport)> = waiting
            .chain(said)
            .map(|(p, queued)| {
                let request = p.request.clone();
                (p.seq, WaitingReport { request, queued })
            })
            .collect();
        all.sort_by_key(|(seq, _)| *seq);
        SpeechSnapshot {
            game,
            waiting: all.into_iter().map(|(_, r)| r).collect(),
        }
    }

    /// Replaces everything waiting and playing with a [`SpeechQueue::snapshot`]: the game
    /// clock set to the snapshot's first, so the reports' ages go on from where they
    /// were; every report kept, in its order (a report with no voice line is skipped). A
    /// report past its timeout goes at the next [`SpeechQueue::poll`].
    pub fn restore(&mut self, snapshot: &SpeechSnapshot) {
        self.clear();
        self.game = snapshot.game;
        for r in &snapshot.waiting {
            if r.request.files.is_empty() {
                continue;
            }
            self.seq += 1;
            let entry = Pending {
                request: r.request.clone(),
                // Never queued after the clock (`f64::min` also turns a missing time into
                // the clock's).
                queued: r.queued.min(snapshot.game),
                seq: self.seq,
            };
            self.pending
                .entry(r.request.speaker)
                .or_default()
                .push(entry);
        }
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
        self.playing.clear();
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
    /// observer heard no intercom sound in play).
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

    /// A speaker's rest after an utterance ([`SpeechQueue::set_rest`]).
    pub fn set_rest(&mut self, speaker: u32, seconds: f64) {
        self.queue.set_rest(speaker, seconds);
    }

    /// Sets the game clock (simulation seconds) the waiting reports age on
    /// ([`SpeechQueue::set_game_time`]).
    pub fn set_game_time(&mut self, game: f64) {
        self.queue.set_game_time(game);
    }

    /// Every waiting report for a saved game ([`SpeechQueue::snapshot`]).
    pub fn snapshot(&self) -> SpeechSnapshot {
        self.queue.snapshot()
    }

    /// Stops what is being said and takes the waiting lists of a saved game
    /// ([`SpeechQueue::restore`]).
    pub fn restore(&mut self, audio: &mut Audio, snapshot: &SpeechSnapshot) {
        self.stop_all(audio, 0.0);
        self.queue.restore(snapshot);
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
mod tests;
