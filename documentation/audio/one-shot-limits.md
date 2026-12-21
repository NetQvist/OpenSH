# Audio: one-shot limits and gun reports

## One-shot limits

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
| Distance | the table's `MaxRadius` | A positional one-shot farther from the listener is not started (`OutOfRange`): a source beyond its range is stopped outright, so a one-shot that starts out there is never heard (the mixer ends one carried out of range too). |
| Per source | 0.3 s | One source (a gun mount, `sound_map::mount_source`) starts the same sound at most every 0.3 s; faster rounds merge into the voice already sounding (`SourceRepeat`). |
| Per sound | 4 starts per 0.5 s, 8 sounding | More voices of one sound merge into those (`SameSound`). |
| Global | 32 one-shots | When full, a new one replaces the quietest sounding one if it is louder (`OneShot::loudness`: the record's level with the cue's factor and the inverse-distance fall-off in air, `limit::heard_gain`; *ours*; the table's `Priority` is no importance) (`Replace`: the old voice is stopped with a 50 ms fade), else it is dropped (`Busy`). |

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

## Gun reports

Each gun sounds the table's report of its own muzzle effect (`wpn_Cannon` `Fire.effect`,
*data*): the table names effect sounds `Particles.P<nn>_<effect>`,
so `sound_map::particle_sounds` maps the effect name to the record (light flak
`$MGun_muzzle_flash` → `P02`, 3- to 8-inch guns `$Gun_muzzle_flash` → `P09`, battleship
turrets `$Big_muzzle_flash` → `P03`, GWX's `P27_$MGunBr_muzzle_flash`, the mods' air-raid
siren `P26`); an effect without a record (stock 20 mm quadruple `$AA_Gun_muzzle_flash`) or
no link sounds by the bore (`calibre_sound`: under 45 mm `P02`, under 160 mm `P09`, else
`P03`). In the measured engagements every light-flak round now sounds `P02` (before: `P03`,
the big gun's, for every ship gun firing at the boat).
