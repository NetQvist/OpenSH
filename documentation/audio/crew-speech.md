# Audio: crew speech

## Crew speech

The crew's reports play through
`speaker::SpeechPlayer`:

```rust
let table = MessageTable::load(vfs.as_ref());          // Cfg/Message_*.cfg
let mut player = SpeechPlayer::new(SpeechSettings::default());
player.say(SpeechRequest { speaker: 3, priority: 4, timeout: 20.0 * 60.0,
    channel: Channel::Intercom, files });              // files from SpeechIndex; game seconds
player.set_game_time(sim_seconds);                     // the clock waiting reports age on
player.update(&mut audio, dt);                         // every frame, before audio.update
player.set_volume(&mut audio, 0.8);                    // on top of the Speech bus
player.stop_speaking(&mut audio, 0.2);                 // pause: the waiting lists stay
player.stop_all(&mut audio, 0.2);                      // new mission: everything goes
```

| Rule | Value | Source |
|------|-------|--------|
| Priority, timeout | per message: `Priority` 1 (most urgent, said first) .. 10, `Timeout` in **game minutes** (stock 20, tube messages 5; the packs' weapons officer also 30): a report still waiting past it is dropped silently. `SpeechRequest::timeout` holds game seconds (× 60) | data (`Message_*.cfg`, all three sets read) |
| Clock | ages on the game clock (`SpeechQueue::set_game_time`, the simulation's time: under time compression a report ages as fast as the game); speaking and pauses on the audio clock; a game clock set back (a loaded game) restarts the ages of what waits | ours (game minutes) |
| Lines no message lists | the alarm orders' echoes (crash dive, blow ballast) priority 1, 6 game s; other order echoes 3, 6 game s; other reports 5, 20 game minutes (`opensh_gamesound::speech`); crowd lines 6, 4 game s | ours |
| Waiting lists | one per speaker (officer); each said in priority order, then age; across speakers the same order picks who gets a free voice | ours |
| Order | the most urgent waiting utterance first, then the oldest | ours (priority from the data, age ours) |
| Whole utterances | a chosen report's voice lines play in order, back to back, never mixed with another of the same speaker | ours |
| Speakers at once | 2 (`QueueSettings::max_speakers`); never two utterances of one speaker | ours (two voices at once) |
| Interrupt | an utterance of priority 1 (`urgent_priority`) stops a running less urgent one when no voice is free or its speaker talks (fade 0.12 s); the interrupted one is dropped | ours (keeps the crash dive's call immediate; no other interrupts) |
| List size | at most 4 per speaker (`QueueSettings::max_pending`); on overflow the least urgent, then the oldest, of his list goes (the newcomer if it is the least urgent) | ours |
| Duplicates | a report whose speaker already waits with one of the same first voice line (the same report, perhaps with newer numbers) is merged: the newer words, the more urgent of the two priorities, the waiting one's place among equals, its age restarted from the newer | ours |
| Pause after an utterance | 0.4 s | ours |
| Intercom | off by default (`SpeechSettings::filter_intercom`: no intercom filter). When on: 2 × second-order high-pass at 350 Hz and low-pass at 3.2 kHz, `tanh` saturation (drive 2.5), input peak kept; filtered buffers cached (64) and played with `Audio::play_buffer` | ours |
| Volume | `SpeechSettings::volume` per utterance × the Speech bus × master | ours |

**Substituted reports.** In the packs the watch officer's smoke-on-the-horizon line
replaces a new contact's "Ship spotted", and the sound man's "Incoming torpedo" the homing
torpedo's drop line (`game/event-log.md`). The report after either is queued and said as
itself, like any other: no line replaces or silences it. The smoke line's file sits at the
speech folder's root under a different spelling in each pack (OAE with an underscore
between the words, GWX without); root lines are matched by their letters and digits without
the underscores (`SpeechIndex::path`; of several such files the smallest path, the match
logged at debug level), so the line is spoken in both packs, in each voice language whose
folder has it (OAE's German folder, GWX's both).

The parts of an utterance are scheduled back to back with start delays (no gap); the
speaking runs on the player's own clock (the `update` time), the waiting on the game clock
the caller sets, and the lists are kept per speaker in speaker order, so headless and
offline runs are deterministic. The waiting lists live in the sound, not in the saved
state: a loaded game starts with none.
