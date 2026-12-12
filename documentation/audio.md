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
| `pcm` | `PcmBuffer` (interleaved `i16`, mono/stereo), `decode` by magic: own RIFF/WAVE reader, Ogg Vorbis via `lewton`; `encode_wav` for tools. |
| `spatial` | `Listener`, `distance_gain`, `pan`/`pan_gains`, `doppler`, `cutoff`/`lowpass_coefficient`, `occlusion_gain` — pure functions. |
| `mixer` | `Mixer` (audio thread) + `MixerLink` (game side): `Command`s in, `Event::Finished` out through `rtrb` rings. |
| `audio` | `Audio`: the game-thread API and the backends. |
| `speech` | `SpeechIndex`: crew voice lines by voice set, role, mood and line text. |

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
```

- `PlayParams` defaults to the table's values; it can override loop, bus, delay, add a
  fade-in, occlusion, "exterior", force 3D, or pick a random numbered variant.
- `play_file(path, bus, params)` plays any file (voice lines) with neutral values.
- Positions are `f32` metres in the engine frame around the local origin (ADR 0011/0014);
  the listener and sources must use the same frame.
- Backends: `Audio::open_device` (cpal), `Audio::null` (headless: `update(dt)` advances
  the mixer), `Audio::offline` (returns the `Mixer`; call `render(&mut buf, channels)`).
- One owner thread for `Audio` (single-producer ring). `SoundBank` is `Send + Sync`.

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
  linear-interpolation resampling from the file's rate.
- **Low-pass**: one-pole; exterior voices get the environment cut-off (inside the hull,
  under water), every voice its occlusion cut-off (20 kHz → 400 Hz).
- **Loops, delay, fades**: `Loop` loops seamlessly; `Delay` holds the start; stops fade
  (at least one 256-frame block, click-free); gains, pitch, buses and master ramp linearly.
- **Voice limit** (`MixerSettings::max_voices`, default 96): a new voice replaces the
  least important (table `Priority`, larger = more important — semantics Unknown), then
  quietest, voice; a less important new voice is dropped.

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
| Memory | 16-bit samples: about 5.3 MiB per minute of 44.1 kHz stereo; budgeted cache |

## Event → sound mapping for the game

From the table's names and folders (stock; OAE/GWX add more classes) and the files in
`data/Sound`. "Likely" marks inferences from names. Suffixes: `_hyd` = heard through the
hydrophone (non-3D, large radii; the game positions it itself by bearing at the sound
station), `_int` = heard inside the hull, `_ext` = outside, `_mix` = Unknown (non-3D,
looping, one per ship class; Likely the distant/combined noise of the ship).

| Game event | Table names (and how to drive them) |
|------------|-------------------------------------|
| Own boat engines by telegraph | Surfaced: `Submarine.UB9.Engine.DieselEx` (3D loop); submerged: `…Engine.ElectricEx`; `…Engine.DieselUw` (Likely: diesel heard from an under-water camera). Start/stop on engine state with a fade; `set_pitch`/`set_volume` from shaft revolutions (e.g. pitch 0.7 at Ahead Slow → 1.15 at Flank, volume ramps 0.5 s). |
| Own propeller and wake | `Submarine.UB9.Propeller`, `Submarine.Shipwake` (3D loops); volume by speed; `Submarine.WaveLap` and `Submarine.SplashWave` on the surface in waves. |
| Other ships | `Ship.<class>.Engine`, `.Propeller`, `.Shipwake` (3D loops with the table's radii, `Play` = 1: start with the unit); `Ship.<class>._hyd` (or `Ship._hyd_propeller_4/_5` as generic) at the hydrophone; `Ship.<class>._mix`. Unknown classes: fall back to a class of similar size. |
| Diving / surfacing | `Submarine.DiveSiren` (alarm), `Submarine.DiveSequence`, `Submarine.DiveIn`, `Submarine.ToSurface`, `Submarine.TanksFlood`, `Submarine.TanksBlow`. |
| Torpedo launch | `Submarine.TorpDoor` (tube door) then `Submarine.TorpPush` (launch); `Menu.Periscope.Fire` for the firing button. |
| Torpedo run | `Torpedo.Cruise` (3D loop attached to the torpedo, Doppler 0) and `Torpedo.Cruise_hyd` at the hydrophone; stop with a short fade on hit or run end. |
| Torpedo hit | `Particles.P11_@ref_torp_great_explosion` (3D, radii 400-4000 m) + its `_hyd`; then `Ship.Sink` / `Ship.Sink_hyd` loops while sinking, `Fire.ShipFire`/`ShipFireBig` for fires. |
| Torpedo dud | `Torpedo.Dud` (3D) + `Torpedo.Dud_hyd`. |
| Depth charges | Near: `Particles.P05_DepthCharge_Explosion_int` inside the hull (plus a shake), far / outside: `Particles.P05_@Depthcharge_explosion` (3D, 300-3000 m), deep: `Particles.P14_@Depthcharge_deepwater`; hydrophone: the `_hyd` versions. Choose by distance to the boat and listener inside/outside; then interior damage sounds. |
| Interior damage | `Interior.PipeBreak`, `PipeSteamBreak`, `SteamBurst`, `WaterBurst`, `ElectricSparkPanou`, `ElectricSparkCutie`, `GlassBreak1..4` (3D, 2-30 m: place them in the compartment). |
| Sonar pings | Escort ASDIC: `Sonar.Ping` (2D); ping hitting the hull: `Sonar.Ping_Coat` / `Sonar.Ping_Coat_imp` (Likely: the hull "coat"; `imp` an impulse variant). Own echo sounder: `Menu.Echolot_ping`. |
| Hull creaks by depth | Not in the table (`Interior.Playlist.DepthCranks` is a placeholder with `WaveName` "none"); the data has four unreferenced files `Creaks_Level1..4` (`SoundBank::variants` returns them in order): play level 1-4 by depth band below test depth (thresholds are ours to choose), as interior one-shots at random intervals. |
| Gunfire and shells | `Particles.P02_$MGun_muzzle_flash`, `P03_$Big_muzzle_flash`, `P09_$Gun_muzzle_flash` (guns firing), `Weapons.ShellNoise` / `BigShellNoise` (incoming shell, 3D loop), `P01`/`P08` shell water explosions, `P06` splinter, `P10` shell fire explosion, `P04_@Bulet_spark` (+ unreferenced numbered variants). |
| Aircraft | `Air.<type>.Engine` (3D loop), `.EngineDmg` when damaged, `Air.JU87Stuka.Siren`; bombs: `Particles.P17_@ref_bomb_explosion`, crash: `P12`/`P13`; hedgehog `P20`. |
| Collisions | `Collisions.ShipImpact`, `Collisions.AntiSubmarineNet_ext` / `_int`. |
| Officers' voice lines | Not in the table: `SpeechIndex` over `data/Sound/Speech/<set>/` (9 sets; `Speech_En/` likewise). Roles: `SoM` sonar man (`SO` in the message log, e.g. "Sound contact" + bearing read as digits, last digit `_end`: `SpeechIndex::number_lines`), `WeO` weapons officer (`WE`), `ChE` chief engineer (`CE`), `NaO` navigator, `RaM` radio man, `WaO` watch officer. Mood letter `K`/`P`/`S` (Unknown; pick one per situation). Play with `play_file(path, Bus::Speech, …)`, chain parts on `finished()`. Crowd sounds (`Cheers01` …) via `SpeechIndex::crowd`. |
| Ambience by weather and view | Surface/bridge: `Ambient.OceanSkyline` (or `…Light` in calm sea), `Ambient.Wind` (volume by wind speed), `Ambient.Rain` / `Ambient.RainLocal` when raining, thunder `Particles.P21..P24_@Lightning0n` with lightning; an unreferenced `Wave Bad Weather` file exists for storms. Under water camera: `Ambient.Underwater`. Inside: `Ambient.Interior`, radio room `Ambient.RadioRoom`, sound station `Ambient.Hydrophone`, `Interior.Clock`. Harbour: `Ambient.Harbour`, `Ambient.SantierSub` (yard), `Animations.*` (crowd, band, tools), `Animations.Seagulls.Seagull` (`random_variant` over `Seagull_0..6`), `Ambient.ShipSirens.ShipSiren`. Cross-fade beds over 1-2 s when the view changes; inside the hull set `Environment::exterior_cutoff_hz` ≈ 900 Hz. |
| Interface | `Menu.Click`, `Confirm`, `Back`, `Scroll`, `Check_ON/OFF`, `TypeWriter`, `Arrows_*`, `Snd_Mute/UnMute`; TDC dials `Menu.TDC.*`; periscope `Menu.Periscope.Move/RotClick*/Chrono`. |
| Music | `Menu.Music.Track1` (menu, Vorbis); the other tracks are `Music/*.ogg` with a `music.cfg` (not parsed yet; names suggest Battle, Tension, Stalker, Victory, Defeat …). The gramophone (`Music.Gramophone`, `WaveName` = the `Gramophone` folder, an MP3) is not playable yet; `Music.GramophoneNoise` is its crackle loop. |

## Tests

- Unit (default): mixer maths (pass-through, centre level, gain sums, mono down-mix),
  looping, resampling and pitch, delay, stealing, buses and ramps, pan, attenuation curve,
  low-pass, Doppler, determinism; WAV round trip/chunks/8-bit; bank resolution, variants,
  cache eviction; speech index; `sdl` round trip, tree and error cases.
- Real data (`#[ignore]`): `real_sdl_*` (formats), `real_audio_*` (resolved files per set,
  WAV + Vorbis + voice-line decode, decode of every table sound, offline render
  determinism). Stress: `stress_audio_mixer_voices`.
- The example browses and plays:
  `cargo run --release -p opensh-audio --example play -- --data ../assets/stock --list [prefix]`,
  `--sound <name> [--at X,Y,Z] [--seconds S] [--render out.wav]`, `--file <path>`,
  `--speech`, `--decode-all`.

## Open items

- Music playlists (`Music/music.cfg`) and the gramophone's MP3; streaming decode for long
  music.
- Exact meaning of `Play`, `Priority`, `Category` 1/5/6, `_mix`, mood letters.
- Hull-creak thresholds, engine pitch curve and hydrophone bearing model are game-side
  choices still to make.
