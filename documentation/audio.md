# Audio

How OpenSH plays sound: crate `opensh-audio` (layer 3) and the sound-table parser
`opensh_formats::sdl`. Decisions and library choices: `decisions/0018-audio.md`. The data
formats: `notes/formats/sdl.md` (the sound definition table) and `notes/formats/media.md`
(WAV, Ogg Vorbis).

## Pieces

| Module | What |
|--------|------|
| `opensh_formats::sdl` | `SoundTable::parse`: the full record tree (name, file, folder, loop, play, volume ± var, pitch ± var, 3D, Doppler, min/max radius, category, priority, delay; unknown keys kept), `find`/`get` by name, `parent`/`children`/`roots`, `sounds_under(prefix)`. |
| `bank` | `SoundBank::open(files)` finds the one `.sdl` under `data/Sound` by extension, resolves every `WaveName` (as a path below `data/Sound`, else by file name in any sub-folder), converts records to `SoundDef` (linear gain, bus, radii …), decodes lazily into an LRU cache with a byte budget (`with_budget`, default 256 MiB), `preload` for worker threads, `variants(path)` for numbered file series. `SoundFiles` abstracts the file source (`Vfs`, or `MemoryFiles` in tests). |
| `pcm` | `PcmBuffer` (interleaved `i16`, mono/stereo), `decode` by magic: own RIFF/WAVE reader, Ogg Vorbis via `lewton` (a stream it refuses, e.g. one GWX speech file, falls back to `symphonia` Vorbis through `mp3::Mp3Reader::vorbis`; see below), MP3 via `mp3`; `encode_wav` for tools. |
| `mp3` | `Mp3Reader`: pull decoder over `symphonia` (MP3 only, MPL-2.0; ADR 0018). |
| `stream` | Streaming decode: `PcmSource` (Vorbis, MP3, WAV), `Pump` fills a wait-free ring of stereo `i16` from a decoder thread (`spawn`; device and null backends) or on the caller's thread (`fill`: the offline backend keeps its pumps and `Audio::pump_streams` fills them before each render, so an offline mix with music or other streams is the same every run; `step` by hand); looping restarts the decoder and keeps pushing (no gap); `StreamShared` counters (pushed/consumed frames, underruns, ended). |
| `music` | `MusicPlayer`: a playlist per situation from `music.cfg` (`opensh_formats::music`), debounce, random pick (repeats allowed) or sequence, streamed tracks, equal-power cross-fades (`crossfade_gains`). |
| `creaks` | `HullCreaks` (seeded scheduler: depth, dive rate, damage -> level 1..4 and timing) and `CreakSounds` (the four files). |
| `spatial` | `Listener`, `distance_gain`, `pan`/`pan_gains`, `doppler`, `cutoff`/`lowpass_coefficient`, `occlusion_gain` — pure functions. |
| `mixer` | `Mixer` (audio thread) + `MixerLink` (game side): `Command`s in, `Event::Finished` out through `rtrb` rings. |
| `audio` | `Audio`: the game-thread API and the backends. |
| `speech` | `SpeechIndex`: crew voice lines by voice set, role, mood and line text; `MessageTable`: the crew messages of `Cfg/Message_*.cfg` (priority, timeout, slot alternatives; `find(file, phrase)`). |
| `speaker` | `SpeechQueue` (pure priority queue of utterances), `SpeechPlayer` (plays it on an `Audio`), `intercom_filter`; see "Crew speech". |
| `limit` | `OneShotLimiter`: the one-shot gate (distance, per source, per sound, global cap with priority); see "One-shot limits". |

## Using it

```rust
let files: Arc<dyn SoundFiles> = vfs.clone();            // Arc<Vfs>
let bank = Arc::new(SoundBank::open(files)?);
let (mut audio, _device) = Audio::open_device_or_null(bank, MixerSettings::default(), Some(512));
let engine = audio.play("Ship.Destroyer.Engine", PlayParams::at(pos))?;   // loops (table)
audio.set_listener(Listener { position, forward, up, velocity });
audio.set_position(engine, pos, vel);
audio.set_pitch(engine, 1.2, 0.5);                       // ramp over 0.5 s
audio.set_environment(Environment { exterior_cutoff_hz: 900.0, exterior_gain: 0.6, ..Default::default() });
audio.set_bus_volume(Bus::Music, 0.5, 1.0);
audio.stop(engine, 0.3);                                 // fade out
audio.update(dt);                                        // once per frame; audio.finished()

// Music: playlists per situation (`Music/music.cfg`), streamed, cross-faded.
let cfg = MusicConfig::parse(&bank.read_file(&bank.resolve("Music/music.cfg").unwrap()).unwrap())?;
let mut music = MusicPlayer::new(cfg, seed);             // shuffle; .with_order(Order::Sequence)
music.set_situation(Situation::Battle);                  // takes effect after the config's timing rules
music.update(&mut audio, dt);                            // every frame, after audio.update(dt)
music.play_file(&mut audio, &bank.resolve("Menu_Master LOOP.ogg").unwrap(), true)?; // menu/credits

// Any long file: decoded ahead on its own thread, never on the audio thread.
let id = audio.play_stream(&path, StreamParams { looping: true, ..Default::default() })?;
audio.stream_info(id);                                   // queued seconds, underruns, ended

// Hull creaks: the game feeds depth, dive rate and damage.
let mut creaks = HullCreaks::new(CreakConfig { test_depth: 100.0, ..Default::default() }, seed);
let sounds = CreakSounds::from_bank(&bank);
if let Some(c) = creaks.update(dt, &HullState { depth, depth_rate, damage }) { sounds.play(&mut audio, &c); }
```

- `PlayParams` defaults to the table's values; it can override loop, bus, delay, add a
  fade-in, occlusion, "exterior", force 3D, or pick a random numbered variant.
- `play_file(path, bus, params)` plays any file (voice lines) with neutral values.
- Positions are `f32` metres in the engine frame around the local origin (ADR 0011/0014);
  the listener and sources must use the same frame.
- Streams (`play_stream`) are 2D stereo on a bus (music by default) with gain and fades through `set_volume`/`stop`; up to 8 at once; the ring holds 4 s by default, so the player sees a piece end 4 s ahead and can start the next one under the fade.
- Backends: `Audio::open_device` (cpal), `Audio::null` (headless: `update(dt)` advances
  the mixer), `Audio::offline` (returns the `Mixer`; call `Audio::pump_streams` and then
  `render(&mut buf, channels)`; `GameAudio::render_until` does both).
- One observer thread for `Audio` (single-producer ring). `SoundBank` is `Send + Sync`.

## Mixing rules

- **Gain** = table volume/100 (± `VolumeVar`/100, random per play) × play volume × bus ×
  master × distance × occlusion (−6 dB at full) × environment gain (exterior voices).
- **Distance** (3D voices with a position): 1 inside `MinRadius`, `min/d` beyond, tapering
  linearly to 0 over the last 20 % before `MaxRadius` (our curve; the radii's meaning is
  Likely, `notes/formats/sdl.md`).
- **Pan**: equal-power from the side component of the direction in listener space; sources
  inside `MinRadius` move towards the centre. Non-3D mono plays centred at 1/√2 per
  channel, stereo files pass through.
- **Pitch**: table pitch (± `PitchVar`) × play pitch × Doppler (scaled by
  `DopplerFactor`, speed of sound from the environment: air 343 m/s, water 1500 m/s);
  linear-interpolation resampling from the file's rate. `set_pitch` replaces the play
  pitch (callers pass table pitch × factor) and ramps to it per block;
  `Mixer::voice_pitch` reads a voice's rate factor now (pitch × Doppler), and
  `GameAudio::loop_pitches` lists a unit's sounding loops with it (offline output; tests).
- **Low-pass**: one-pole; exterior voices get the environment cut-off (inside the hull,
  under water), every voice its occlusion cut-off (20 kHz → 400 Hz).
- **Loops, delay, fades**: `Loop` loops seamlessly; `Delay` holds the start; stops fade
  (at least one 256-frame block, click-free); gains, pitch, buses and master ramp linearly.
- **Voice limit** (`MixerSettings::max_voices`, default 96): a new voice replaces the
  least important (table `Priority`, larger = more important — semantics Unknown), then
  quietest, voice; a less important new voice is dropped.

### One-shot limits

`opensh_audio::limit::OneShotLimiter` gates every one-shot the game starts for an event
(`GameAudio::play_cue`), before it reaches the mixer; the mixer's voice cap stays behind it.
A ship's light flak fires several rounds a second per mount (`documentation/simulation/guns.md`,
"Guns": up to 90 rounds in one second from one ship), and each round was a voice: an OAE
Tribal engaging the surfaced boat at 900 m started 21 voices a second, 205 sounding at once
with the old mapping (every ship gun the big gun's long report), far over the mixer's 96, so
the voice stealing churned constantly. The rules, in order (values *our choice*,
`LimitSettings::default`):

| Rule | Value | Effect |
|------|-------|--------|
| Distance | the table's `MaxRadius` | A positional one-shot farther from the listener is not started (`OutOfRange`). |
| Per source | 0.3 s | One source (a gun mount, `sound_map::mount_source`) starts the same sound at most every 0.3 s; faster rounds merge into the voice already sounding (`SourceRepeat`). |
| Per sound | 4 starts per 0.5 s, 8 sounding | More voices of one sound merge into those (`SameSound`). |
| Global | 32 one-shots | When full, a new one replaces the least important (table `Priority`), then farthest one if it is more important or nearer (`Replace`: the old voice is stopped with a 50 ms fade), else it is dropped (`Busy`). |

Lengths come from the decoded buffer (÷ the table pitch, + the start delay). Counts:
`GameAudio::one_shot_stats()` (`LimitStats`: started, replaced, merged per source and per
sound, culled, busy, peak). Measured (`real_gun_audio_escort_engagement`, the escort class
with the most firing mounts of each set, stopped broadside 900 m from the boat, 90 s,
listener on the bridge; voices started per second / sounding at once):

| Set (class) | Rounds | Old mapping, no gate | Own reports, no gate | Gate |
|-------------|--------|----------------------|----------------------|------|
| stock (Fletcher, 12 mounts) | 1013 | 11.3 / 145 | 11.3 / 48 | 0.5 / 7 (the 20 mm report's radius ends short of 900 m: 967 culled) |
| OAE (Tribal, 9 mounts) | 1861 | 20.7 / 205 | 20.7 / 110 | 3.0 / 16 (452 merged per gun, 1137 per sound) |
| GWX (Type 7, 19 mounts) | 1710 | 19.0 / 224 | 19.0 / 57 | 0.7 / 6 (1642 culled) |

Every main-gun round keeps its report (stock 46, OAE 91, GWX 68 in the 90 s).

### Gun reports

Each gun sounds the table's report of its own muzzle effect (`wpn_Cannon` `Fire.effect`,
*data*; `notes/formats/sim/README.md`): the table names effect sounds `Particles.P<nn>_<effect>`,
so `sound_map::particle_sounds` maps the effect name to the record (light flak
`$MGun_muzzle_flash` → `P02`, 3- to 8-inch guns `$Gun_muzzle_flash` → `P09`, battleship
turrets `$Big_muzzle_flash` → `P03`, GWX's `P27_$MGunBr_muzzle_flash`, the mods' air-raid
siren `P26`); an effect without a record (stock 20 mm quadruple `$AA_Gun_muzzle_flash`) or
no link sounds by the bore (`calibre_sound`: under 45 mm `P02`, under 160 mm `P09`, else
`P03`). In the measured engagements every light-flak round now sounds `P02` (before: `P03`,
the big gun's, for every ship gun firing at the boat).

### Buses

| Bus | Records |
|-----|---------|
| Music | `Category` 0, `Music.*`, `Menu.Music.*` |
| Ambience | `Category` 2 (`Ambient.OceanSkyline`, `…Light`, `Hydrophone`, `Interior`, `Underwater`), other `Ambient.*` (wind, rain, harbour) |
| Speech | `Category` 3 (`Speech.Voice`, a placeholder) and all voice lines (`play_file`) |
| Effects | everything else (`Category` 4, the generic one; 5 = fires and flares, 6 = water splashes in OAE) |

The options screen's General / Music / FX / Speech dials map to master / Music / Effects
(+ Ambience) / Speech.

## Numbers (release build, this development PC)

| What | Result |
|------|--------|
| Parse the table | 0.26 ms (stock, 264 records), 0.42 ms (OAE, 437) |
| Open the bank (table + index of ~19 000 files under `data/Sound`) | 25-45 ms |
| Decode every table sound | stock 187 files / 1007 s of audio / 93 MiB in 1.0 s (≈ 975× real time); OAE 269 files / 139 MiB in 1.3 s; GWX 219 files / 281 MiB in 2.2 s |
| Decode the menu music (Vorbis, stereo, 116-257 s) | 0.3-0.7 s (≈ 240-450× real time) — preload it on a worker |
| Mixer load, 48 kHz, looping 3D voices with Doppler, low-pass and resampling | 16 voices 0.7 %, 64 voices 3.2 %, 96 voices 4.6 % of one core |
| Device latency | 512-frame period accepted (5.3 ms at 96 kHz, 10.7 ms at 48 kHz) + the OS mixer |
| Stream decode (pump to the ring, release) | stock music 32 tracks, 2803 s: 7.5-9.7 s (about 290-370x real time); GWX 6 tracks 559 s in 1.6-1.9 s |
| MP3 (the gramophone file, 109.5 s) | whole-file decode 0.13-0.18 s (600-870x real time) |
| Music player, 180 s offline render with 3 situation changes (stock) | 0.8 s, zero underruns |
| Streaming ring | 4 s of stereo `i16` per stream (768 KiB at 48 kHz, 705 KiB at 44.1 kHz) |
| Memory | 16-bit samples: about 5.3 MiB per minute of 44.1 kHz stereo; budgeted cache |

## Event → sound mapping for the game

From the table's names and folders (stock; OAE/GWX add more classes) and the files in
`data/Sound`. "Likely" marks inferences from names. Suffixes: `_hyd` = heard through the
hydrophone (non-3D, large radii; the game positions it itself by bearing at the sound
station), `_int` = heard inside the hull, `_ext` = outside, `_mix` = the ship's combined distant sound (3D,
looping, one per ship class; played beyond the model's `ShipSound.LodDistance`, `documentation/game/sound.md`).

| Game event | Table names (and how to drive them) |
|------------|-------------------------------------|
| Own boat engines by shaft revolutions | One loop at a time by the simulation's engine state (`PlayerView::on_diesels`): `…Engine.DieselEx` (diesels, outside or on the bridge or inside), `…Engine.DieselUw` (diesels, camera under water, × 0.9), `…Engine.ElectricEx` (motors). Pitch 0.45 + 0.55 × revolutions share of the plant's `eng_rpm` (0.67 at Ahead Slow, 1 at full; past the rating 0.45 more per rating, 1.45 at twice it, held beyond; astern as ahead), volume 0.90 → 0.98, cut out under 3 rpm; outside above water fading to 0 as the tower goes under; inside × 0.86, muffled (occlusion 0.5). Diesels ↔ motors switch at once (0.02 s). `sound_map::OwnBoat`; observed account `notes/observed/presentation/engine-sounds.md`. |
| Own propeller, wake and wave lap | `Submarine.UB9.Propeller` with the engine loop's pitch and volume; `Submarine.Shipwake` by speed, fading by keel depth to 0 at 6 m; `Submarine.WaveLap` under 5 rpm and above 7 m keel depth, louder the shallower. |
| Other ships | `Ship.<class>.Engine`, `.Propeller`, `.Shipwake` (3D loops with the table's radii, `Play` = 1: start with the unit); `Ship.<class>._hyd` (or `Ship._hyd_propeller_4/_5` as generic) at the hydrophone; `Ship.<class>._mix`. Unknown classes: fall back to a class of similar size. |
| Diving / surfacing | `Submarine.DiveSiren` (alarm), `Submarine.DiveSequence`, `Submarine.DiveIn`, `Submarine.ToSurface`, `Submarine.TanksFlood`, `Submarine.TanksBlow`. |
| Torpedo launch | `Submarine.TorpDoor` (tube door) then `Submarine.TorpPush` (launch); `Menu.Periscope.Fire` for the firing button. |
| Torpedo run | `Torpedo.Cruise` (3D loop attached to the torpedo, Doppler 0) and `Torpedo.Cruise_hyd` at the hydrophone; stop with a short fade on hit or run end. |
| Torpedo hit | `Particles.P11_@ref_torp_great_explosion` (3D, radii 400-4000 m) + its `_hyd`; then `Ship.Sink` / `Ship.Sink_hyd` loops while sinking, `Fire.ShipFire`/`ShipFireBig` for fires. |
| Torpedo dud | `Torpedo.Dud` (3D) + `Torpedo.Dud_hyd`. |
| Depth charges | Near: `Particles.P05_DepthCharge_Explosion_int` inside the hull (plus a shake), far / outside: `Particles.P05_@Depthcharge_explosion` (3D, 300-3000 m), deep: `Particles.P14_@Depthcharge_deepwater`; hydrophone: the `_hyd` versions. Choose by distance to the boat and listener inside/outside; then interior damage sounds. |
| Interior damage | `Interior.PipeBreak`, `PipeSteamBreak`, `SteamBurst`, `WaterBurst`, `ElectricSparkPanou`, `ElectricSparkCutie`, `GlassBreak1..4` (3D, 2-30 m: place them in the compartment). |
| Sonar pings | Escort ASDIC: `Sonar.Ping` (2D); ping hitting the hull: `Sonar.Ping_Coat` / `Sonar.Ping_Coat_imp` (Likely: the hull "coat"; `imp` an impulse variant). Own echo sounder: `Menu.Echolot_ping`. |
| Hull creaks by depth | Not in the table (`Interior.Playlist.DepthCranks` is a placeholder with `WaveName` "none"); the four files `Creaks_Level1..4` are named by the interiors' command-room `.dsd` playlist of that name (`notes/formats/dsd.md`: `PlayMode` 0, `RandomDelay` 0, OAE's VIIC 10; no depths or pacing). `HullCreaks` maps the keel depth as a share of the boat's effective crush depth (`damage::DamageState::crush_depth`: the `.zon`'s `CrashDepth`, shrunk with the hull) to level 0 (silent) / 1..4 from 10 / 100 / 150 / 200 m of a 300 m `MaxDepth` (observed, stock VIIC: faint creaks below about 10 m about every 30 s, louder past 100 m, again past 150 m, worst past 200 m, heard only from inside the boat). The share is of the effective crush depth, which now follows the diving specification (twoteam/diving_spec_two_team.md 8.2 (A)): a healthy stock VIIC's is 346 m, so its levels begin at about 12 / 115 / 173 / 231 m, not the observed 10 / 100 / 150 / 200 m (the specification wins; `opensh-gamesound` `audio::tests` creaks). Average interval 30 s at the first level falling to 12 s at 0.8 of `MaxDepth` *(guess)*, random factor 0.5-1.5, one creak in five a level lower; volume by level 0.3 / 0.55 / 0.8 / 1.0 *(guess)*; dive rate and damage weights 0. Played only while listening inside the hull, submerged, at 1× (`opensh_gamesound::audio::creak_state`). `CreakSounds::play` plays the file as an interior one-shot (not low-passed). |
| Gunfire and shells | `Particles.P02_$MGun_muzzle_flash`, `P03_$Big_muzzle_flash`, `P09_$Gun_muzzle_flash` (guns firing), `Weapons.ShellNoise` / `BigShellNoise` (incoming shell, 3D loop), `P01`/`P08` shell water explosions, `P06` splinter, `P10` shell fire explosion, `P04_@Bulet_spark` (+ unreferenced numbered variants). |
| Aircraft | `Air.<type>.Engine` (3D loop), `.EngineDmg` when damaged, `Air.JU87Stuka.Siren`; bombs: `Particles.P17_@ref_bomb_explosion`, crash: `P12`/`P13`; hedgehog `P20`. |
| Collisions | `Collisions.ShipImpact`, `Collisions.AntiSubmarineNet_ext` / `_int`. |
| Officers' voice lines | Not in the table: `SpeechIndex` over `data/Sound/Speech/<set>/` (9 sets; `Speech_En/` likewise). Roles: `SoM` sonar man (`SO` in the message log, e.g. "Sound contact" + bearing read as digits, last digit `_end`: `SpeechIndex::number_lines`), `WeO` weapons officer (`WE`), `ChE` chief engineer (`CE`), `NaO` navigator, `RaM` radio man, `WaO` watch officer. Mood letter `K`/`P`/`S` (Likely calm / pressed / silent running). Played through `SpeechPlayer` ("Crew speech"); which report says what: `documentation/game/sound.md` "Sound" and the game's `speech.rs`. Crowd sounds (`Cheers01` …) via `SpeechIndex::crowd`. Files at the folder root (OAE/GWX, 2 lines) form the pseudo set `SHARED_SET` (0), tried after the numbered sets. The voice language picks one folder (`audio::speech_index`; the folder is the `Localization.cfg` `[Speech]` entry of the language, `audio::speech_folder`): a language whose folder the data lacks has **no** voice lines (OAE has German only: English chosen = silence, no fallback); the option stays as the data's menu has it, the default is `en` (`Main.cfg` `VoicesLanguage=0` is index 0 of `Localization.cfg` `[Speech]` = English). |
| Ambience by weather and view | Surface/bridge: `Ambient.OceanSkyline` (or `…Light` in calm sea), `Ambient.Wind` (volume by wind speed), `Ambient.Rain` / `Ambient.RainLocal` when raining, thunder `Particles.P21..P24_@Lightning0n` with lightning; an unreferenced `Wave Bad Weather` file exists for storms. Under water camera: `Ambient.Underwater`. Inside: `Ambient.Interior` only, no wind, rain or sea bed (*data* level; the listener is inside at a periscope, on a station screen (maps, crew screen, recognition manual), on a 2D page (mission orders, i.e. the briefing, captain's log, radio messages) and in the boat's rooms (command room, its free camera, radio room), whatever camera is behind them: `opensh::window::frame::heard_inside` → `ViewMode::vantage`; menus and the loading screen play no beds at all) (OAE: lowered below a thermal layer by the layer's attenuation, `PlayerView::layer_quiet`, `simulation/sensor-factors.md`), radio room `Ambient.RadioRoom`, sound station `Ambient.Hydrophone`, `Interior.Clock`. Harbour: `Ambient.Harbour`, `Ambient.SantierSub` (yard), `Animations.*` (crowd, band, tools), `Animations.Seagulls.Seagull` (`random_variant` over `Seagull_0..6`), `Ambient.ShipSirens.ShipSiren`. Cross-fade beds over 1-2 s when the view changes; inside the hull set `Environment::exterior_cutoff_hz` ≈ 900 Hz. |
| Interface | `Menu.Click`, `Confirm`, `Back`, `Scroll`, `Check_ON/OFF`, `TypeWriter`, `Arrows_*`, `Snd_Mute/UnMute`; TDC dials `Menu.TDC.*`; periscope `Menu.Periscope.Move/RotClick*/Chrono`. Played: `Click`, `Check_ON/OFF`, the dials named by `Dials.cfg` `SndList`, `Periscope.Move`, `Periscope.Chrono` and `Interior.Clock` (`game/sound.md`, "Interface sounds"); the rest not yet. |
| Music | `Menu.Music.Track1` (menu, a looping Vorbis file: `MusicPlayer::play_file`); in a mission `MusicPlayer` over `Music/music.cfg` (`notes/formats/music-cfg.md`): 8 situations (`Situation`: Begin, Normal, Battle, Tension, HighTension, Victory, Defeat, Joy), set by the game from the simulation. Timing from the config (1 s certainty, 20 s minimum play, 2 s fade; meanings Likely); a plain seeded random pick, repeats allowed, is the default (twoteam/behaviour_spec_two_team.md 8.4 (A)); files with `LOOP` in the name repeat until the situation changes (ours); a new situation waits for the minimum play time, `MinDuration` raised to at least `FadeTime` + 4 s (`effective_min_duration`), and only Victory and Defeat cut in, after 4 s of the current track (twoteam 8.4 (A)); missing files are skipped and a situation with nothing playable keeps the current music, but a set of only placeholder `Empty` tracks fades the music out to silence (twoteam 8.4 (A)). The gramophone is the one MP3 (`data/Sound/Gramophone/`, 109.5 s, `audio.play_stream` or `play_file`); `Music.GramophoneNoise` is its crackle loop (play both while the gramophone runs). |

## Crew speech

The crew's reports (`notes/content/presentation/sound-and-voice.md`, `notes/content/rules/misc.md`) play through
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
| Priority, timeout | per message: `Priority` 1 (most urgent, said first) .. 10, `Timeout` in **game minutes** (stock 20, tube messages 5; the packs' weapons officer also 30): a report still waiting past it is dropped silently. `SpeechRequest::timeout` holds game seconds (× 60) | data (`Message_*.cfg`, all three sets read); meaning *observed* |
| Clock | ages on the game clock (`SpeechQueue::set_game_time`, the simulation's time: under time compression a report ages as fast as the game); speaking and pauses on the audio clock; a game clock set back (a loaded game) restarts the ages of what waits | *observed* (game minutes) |
| Lines no message lists | the alarm orders' echoes (crash dive, blow ballast) priority 1, 6 game s; other order echoes 3, 6 game s; other reports 5, 20 game minutes (`opensh_gamesound::speech`); crowd lines 6, 4 game s | ours |
| Waiting lists | one per speaker (officer); each said in priority order, then age; across speakers the same order picks who gets a free voice | *observed* |
| Order | the most urgent waiting utterance first, then the oldest | *observed* (priority); age ours |
| Whole utterances | a chosen report's voice lines play in order, back to back, never mixed with another of the same speaker | *observed* |
| Speakers at once | 2 (`QueueSettings::max_speakers`); never two utterances of one speaker | *observed* (the original allows two voices at once) |
| Interrupt | an utterance of priority 1 (`urgent_priority`) stops a running less urgent one when no voice is free or its speaker talks (fade 0.12 s); the interrupted one is dropped | ours (keeps the crash dive's call immediate; no other interrupts are observed) |
| List size | at most 4 per speaker (`QueueSettings::max_pending`); on overflow the least urgent, then the oldest, of his list goes (the newcomer if it is the least urgent) | ours |
| Duplicates | a report whose speaker already waits with one of the same first voice line (the same report, perhaps with newer numbers) is merged: the newer words, the more urgent of the two priorities, the waiting one's place among equals, its age restarted from the newer | ours |
| Pause after an utterance | 0.4 s | ours |
| Intercom | off by default (`SpeechSettings::filter_intercom`; *observed*: no intercom filter in the original). When on: 2 × second-order high-pass at 350 Hz and low-pass at 3.2 kHz, `tanh` saturation (drive 2.5), input peak kept; filtered buffers cached (64) and played with `Audio::play_buffer` | ours |
| Volume | `SpeechSettings::volume` per utterance × the Speech bus × master | ours |

The parts of an utterance are scheduled back to back with start delays (no gap); the
speaking runs on the player's own clock (the `update` time), the waiting on the game clock
the caller sets, and the lists are kept per speaker in speaker order, so headless and
offline runs are deterministic. The waiting lists live in the sound, not in the saved
state: a loaded game starts with none.

## Tests

- Unit (default): mixer maths (pass-through, centre level, gain sums, mono down-mix),
  looping, resampling and pitch, the pitch ramp (`set_pitch`), delay, stealing, buses and ramps, pan, attenuation curve,
  low-pass, Doppler, determinism; WAV round trip/chunks/8-bit; bank resolution, variants,
  cache eviction; speech index; message-table parsing; speech queue order, interrupts,
  per-speaker exclusion, per-speaker lists and their bound, duplicate merging, timeouts in
  game minutes at 1024× and a clock set back, whole utterances in order; intercom filter band (Goertzel, 60 Hz and
  12 kHz at least 20 dB under 1 kHz); `sdl` round trip, tree and error cases; the one-shot
  gate (`limit`: radius, per-source merging, per-sound window, global cap and replacement, a
  30 s flood of ten mounts).
- Streaming and music (`tests/it/streaming.rs`, default, offline backend with synthetic WAV files in
  memory, streams pumped before each render): equal-power curve, a stream plays once and ends,
  the same mix twice from the same start, a 120 s
  looping render (resampled 22.05 -> 48 kHz) with zero underruns and no step at the loop point,
  playlist in sequence and as a seeded random pick, debounce / minimum duration / victory
  override / `LOOP`, cross-fade without a gap, placeholder and missing tracks; unit tests for the
  pump, the creak model and `MusicConfig`.
- Real data (`#[ignore]`): `real_sdl_*` (formats), `real_audio_*` (resolved files per set,
  WAV + Vorbis + voice-line decode, decode of every table sound, `decode_every_sound_file`
  (every .ogg/.wav of each set, whole-file and streaming open), offline render
  determinism, `music_config` on all three sets, `stream_music_matches_full_decode`,
  `mp3_gramophone`, `music_player_offline`, `hull_creak_files`); in the game crate
  `real_gun_audio_escort_engagement` (gun reports and voices, see "One-shot limits"); in
  opensh-gamesound `real_sound_engine_pitch_follows_the_telegraph` (the stock VIIC per
  telegraph order, surfaced on the bridge and at 30 m inside: the own engine loop's and the
  screws' rate in the mixer equals `engine_pitch` of the order's share). Stress: `stress_audio_mixer_voices`.
- The example browses and plays:
  `cargo run --release -p opensh-audio --example play -- --data ../assets/stock --list [prefix]`,
  `--sound <name> [--at X,Y,Z] [--seconds S] [--render out.wav]`, `--file <path>`,
  `--speech`, `--decode-all`.

## Open items

- Whether the original shuffles and cross-fades the way `MusicPlayer` does (the config only gives
  three timing values); the situation rules beyond what is observed
  (`documentation/game/sound.md`, "Music").
- Exact meaning of `Play`, `Priority`, `Category` 1/5/6, mood letters.
- Hull-creak intervals deeper than the first level and the volumes are guesses (see above), engine pitch curve and hydrophone bearing model
  are game-side choices still to make.
- Game wiring: the game must call `MusicPlayer::update` after `Audio::update`, feed the
  situation, and add the long ambience beds as streams if memory matters (short loops stay
  buffers).
- Crew speech: whether a third report waits (the data's timeouts) or is dropped; the
  interrupt rule is ours.

## Vorbis decoder fallback

`lewton` decodes every Vorbis file in the stock and OAE sets and all but one in GWX: a German
speech file at the speech folder's root fails with "Vorbis bitstream header decode problem".
Its Ogg framing, identification and comment headers are ordinary and the setup header (3.9 KB,
44 codebooks, 2 floor-1 configs, 2 residue-2, 2 mappings, 2 modes) parses cleanly to its
framing bit by an independent reader, so the stream is valid; the refusal is `lewton`'s
setup-header strictness (the file uses many sparse codebooks, one ordered lookup codebook and
an unusual value range, any of which its checker may reject). Fix: `pcm::decode_vorbis` and
`stream::open_source` retry a refused stream with `symphonia`'s Vorbis decoder
(`mp3::Mp3Reader::vorbis`, features `ogg` and `vorbis` on the crate dependency); all other files
still go through `lewton` unchanged. A scan of every .ogg/.wav in the three sets finds no other
failure (stock 19412, OAE 10340, GWX 19499 files, all decoding now; before the fix GWX had the one failure).

Why both decoders stay: `symphonia` alone opens and decodes every .ogg of the three sets
(stock 19 189, OAE 10 011, GWX 19 230), but not to the same samples. It does not cut the last
packet to the stream's final granule position, so nearly every file comes out a few hundred
to about two thousand samples longer (padding at the end: a gap at every `LOOP` music seam
and speech that ends late), and on a chained GWX gramophone record it plays every logical
stream where `lewton` stops after the first (4× the length). Only 111 / 97 / 118 files per set
come out the same length. Dropping `lewton` would need our own end trimming to the granule
position first; until then `lewton` decodes and `symphonia` is only the fallback.
