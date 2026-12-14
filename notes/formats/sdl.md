# .sdl — sound definition table

| | |
|-|-|
| **Status** | Confirmed for the container (all 1008 records in 3 files parse to the byte with no leftovers); Likely for field meanings (inferred from names, value ranges and file references). |
| **Provenance** | Bytes of the three `.sdl` files, cross-checked against the contents of `data/Sound/` in each data set. No documentation used. |
| **Files** | One per data set: `data/Sound/<abbreviation>.sdl` (the stem is the original game's abbreviation, so the name is not written here). Stock 77 617 bytes / 264 records; OAE 127 353 / 437; GWX 90 156 / 307. |
| **OpenSH parser** | `opensh_formats::sdl::SoundTable` (record tree, lookup by name, unknown keys kept); played by `opensh-audio` (`documentation/audio.md`). Real-data test `real_sdl_all_tables` confirms the counts below on all three sets. |

## Layout

The file is a plain concatenation of records, no file header, no footer, no count. Everything is
little-endian. A record is a self-describing property bag:

| Offset (in record) | Size | Type | Meaning | Confidence |
|--------------------|------|------|---------|------------|
| 0 | 2 | u16 | `L` = record length minus 2 (so the next record starts at `start + 2 + L`) | Confirmed (1008/1008, records tile the file exactly) |
| 2 | 2 | u16 | `L - 4` (length of everything after offset 6 plus 2, redundant); equals `L-4` in 1008/1008 | Confirmed |
| 4 | 2 | u16 | always 0 (reserved/flags) | Confirmed (1008/1008 zero) |
| 6 | 10 | cstring | record type tag `SoundInfo` + NUL; the only tag seen (1008/1008) | Confirmed |
| 16 | ... | properties | repeated until the record end | Confirmed |

A property is:

| Size | Type | Meaning |
|------|------|---------|
| 4 | u32 | `n` = byte length of the rest of the property |
| n | bytes | key as NUL-terminated ASCII, then the value bytes (`n - len(key) - 1` of them) |

The value type is implied by the key (no type tag; the value length is the only hint). Every
record has exactly these 16 properties in this order (1008/1008 records, identical order):

| Key | Value | Observed |
|-----|-------|----------|
| `Name` | cstring | unique within a file (264/437/307 distinct, 0 duplicates); dotted hierarchical path, e.g. `Ship.<class>`; up to 52 chars; latin-1 text |
| `WaveName` | cstring | file name of a sound under `data/Sound/` (see below); `sample.wav` as a placeholder in folder nodes |
| `IsFolder` | u8 bool | 1 = group node of the hierarchy (stock 43 / OAE 57 / GWX 53), 0 = leaf with a real sound |
| `Loop` | u8 bool | 1: looping sound (stock 119 of 264) |
| `Play` | u8 bool | 1 in 115/264 stock; Likely "start playing automatically" |
| `Volume` | f32 | 0..100 style percent; 100.0 in 140 stock records, otherwise 85..97 etc. |
| `VolumeVar` | f32 | random volume variation, mostly 0 (up to 2.0) |
| `Pitch` | f32 | 1.0 in 255/264 stock; 0.8 and 1.1 otherwise (up to 5.0 in one OAE record) |
| `PitchVar` | f32 | random pitch variation, 0 to 0.5 |
| `Is3D` | u8 bool | 1 = positional sound (stock 171) |
| `DopplerFactor` | f32 | 0 in 247/264 stock, 0.9 in 14 |
| `MinRadius` | f32 | metres, 2..3000 (10 most common); Likely distance at which attenuation starts |
| `MaxRadius` | f32 | metres, 30..3100; Likely distance where the sound is inaudible |
| `Category` | u32 | 0..6; 4 in 254/264 stock (the generic category); 0 = music, 3 = speech (inferred from the names) |
| `Priority` | u32 | 1 or 128 (0 in one OAE/GWX record) |
| `Delay` | f32 | seconds, mostly 0 (0.15, 0.5, 2, 3.2, 5 occur) |

Example: the first record is 282 bytes (`L = 280`) and has 16 properties; the 4-byte value of
`Volume` is the float 100.0 and the key `Name` is stored as `Name\0<path>\0` behind a length
prefix of `5 + len(path) + 1`.

### Name hierarchy

`Name` is a dotted path whose parent (the part before the last dot) is always a record with
`IsFolder=1` in the same file: 248/248 non-root records in stock (OAE: 380 of 385 non-root; GWX
287 of 288; the exceptions are a few mod entries with missing parents). The roots are the
top-level groups seen in `Name` prefixes: `Ship`, `Air`, `Submarine`, `Interior`, `Ambient`,
`Particles`, `Menu`, `Animations`, `Torpedo`, `Sonar`, `Collisions`, `Weapons`, `Music`,
`Speech`, `Effects`, `Fire`, and (OAE/GWX) `Land`. Whether folder nodes' values act as defaults for their children is Unknown.

### WaveName vs the Sound folder

Leaf records (`IsFolder=0`) name a file in `data/Sound/`:

- stock: 221 leaves; 203 match a top-level `.wav` by exact (case-insensitive) name, 13 more are
  found by file name in a sub-folder (`Menu/`, `Music/`...), 5 are non-file placeholders
  (strings that are not file names: `ignored`, `none`, `M`, `Gramophone`) or a name missing from
  the folder.
- OAE: 380 leaves; 293 top-level matches, 13 in sub-folders, 74 not found (mostly `Particles.*`
  and a few vehicle sounds: the audio files for these entries are not shipped in the data
  set, or live in another set).
- GWX: 254 leaves; 237 top-level matches, 13 sub-folder matches, 4 placeholders.

`data/Sound/` itself holds 211-318 top-level `.wav` files plus a very large number of `.ogg`
files (stock 19 189) in `Speech/<n>/`, `Speech_En/<n>/` and similar folders, one `.mp3` and one
config file. Those `.ogg` files (voice lines) are not referenced by this table, with one exception: the
record `Menu.Music.Track1` (all three sets) has `WaveName` = a relative path with a sub-folder
(`Music/<file>.ogg`), so `WaveName` may be a path relative to `data/Sound/` and the extension is
not always `.wav` (stock: 259 `.wav`, 1 `.ogg`, 4 without extension). Stock has 37 of 211 top-level `.wav` files that no record
references.

### Values per category and priority (from the parser, 2026-12-12)

Counts over leaf records (`IsFolder=0`); meanings Likely, from the names in each group:

| `Category` | Stock | OAE | GWX | Records |
|-----------:|------:|----:|----:|---------|
| 0 | 2 | 2 | 2 | `Music.Gramophone`, `Music.AudioTrack01` (music) |
| 2 | 5 | 5 | 5 | `Ambient.OceanSkyline`, `…Light`, `Ambient.Hydrophone`, `Ambient.Interior`, `Ambient.Underwater` (background beds) |
| 3 | 1 | 1 | 1 | `Speech.Voice` (speech; `WaveName` = `ignored`) |
| 4 | 211 | 358 | 244 | everything else (generic effects) |
| 5 | 2 | 6 | 2 | `Fire.ShipFire`, `Fire.ShipFireBig`; OAE adds four flare-launch records |
| 6 | 0 | 8 | 0 | OAE only: `Particles.WaterSplash*` and their `_hyd` versions |

Other `Ambient.*` records (wind, rain, harbour) use category 4. `Priority` over leaves:
stock 1 ×87 / 128 ×134; OAE 1 ×124 / 128 ×256; GWX 1 ×97 / 128 ×157. Menu, aircraft and
ambient-animation sounds tend to have 1, ship, submarine, weapon and explosion sounds 128;
which value wins is Unknown.

The five stock leaves without a file (GWX: the first four only, it ships the fifth file) are `Speech.Voice`
(`ignored`), `Music.AudioTrack01` (`M`), `Interior.Playlist.DepthCranks` (`none`),
`Music.Gramophone` (`Gramophone`, the name of the sub-folder that holds the one `.mp3`) and
`Animations.Fanfara02` (a `.wav` name not shipped). Name suffixes recur across groups:
`_hyd` records (hydrophone versions) are non-3D with large radii, `_int`/`_ext` pairs exist
for inside/outside the hull.

### Sound files the table does not reference

- Stock has 37 top-level `.wav` files no record names. Most continue a numbered series of
  which the table names one file (e.g. a seagull sound `_0` in the table, `_1`..`_6` not;
  `ShipSiren_01` vs `_02`..`_05`; nine numbered bullet-spark files), plus four
  `Creaks_Level1`..`Creaks_Level4` files (Likely hull creaks by depth: the table's
  `Interior.Playlist.DepthCranks` record points to `none`; the interiors' `.dsd` playlist of
  that name lists the four files, `dsd.md`), door-closing sounds, a
  bad-weather wave loop and a few one-offs. Whether the original picks random variants
  of a series is Unknown.
- Voice lines: `data/Sound/Speech/<n>/` (stock: folders 1-9, 1101-1103 files each) and
  `Speech_En/<n>/` hold `.ogg` files named `<Role>_<Mood>_<Line>.ogg`: a three-letter role
  code (`ChE`, `NaO`, `RaM`, `SoM`, `WaO`, `WeO`, and 12 `Ono…` files that do not follow
  the pattern), a mood letter `K`, `P` or `S` (about a third each; meaning Unknown) and the
  spoken text with `_` for spaces (`…_Contact`, `…_Tube_3_ready_sir`). Digits `0`-`9` exist
  as lines with and without an `_end` suffix (Likely for reading out numbers, the last
  digit with the closing intonation). A few files are crowd sounds (`Cheers01`,
  `Coughing01`, `Screams01` …). Role lines per set (parser count over all 9 sets): stock
  9803, OAE 9900, GWX 9804. The role codes match the message-log prefixes `SO`, `WE`, `CE`
  (observed in the observer's screenshots of the original (2026-12-11, `notes/observed/ui/hud.md`). Confidence: Likely (file names only).
- `data/Sound/Music/` holds the music `.ogg` files and a `music.cfg` with the playlists per situation: see `music-cfg.md`. The one MP3 (folder `Gramophone`, the `WaveName` of `Music.Gramophone`) is decoded by `opensh-audio` (`media.md`).

## Stock vs OAE vs GWX

| | Stock | OAE | GWX |
|-|-------|-----|-----|
| Records | 264 | 437 | 307 |
| Folder nodes | 43 | 57 | 53 |
| Names in common with stock | - | 263 | 264 (all) |
| Names not in stock | - | 174 | 43 |
| Stock names missing | - | 1 | 0 |
| Names shared by OAE and GWX | 305 | | |

GWX is stock plus 43 additions (spread over `Particles`, `Ship`, `Air`, ...; prefix counts: Air 23 -> 36, Ship 77 -> 91, Particles 43 -> 53); OAE adds 174 (mostly
`Particles.*`, aircraft, vehicles, harbour sounds, shake/scream sounds with names starting `@`)
and drops one. The record layout and the 16-property order are identical.

## Open questions

- Exact semantics: `Play`, `Category` values 0..6, `Priority` (1 vs 128), `Delay`, whether folder
  nodes provide defaults, and the real units of `Volume`, `MinRadius`/`MaxRadius`.
- How the engine finds the files for folder nodes (the `.ogg` voice files are not
  referenced here), how `Name` is looked up from other config files (some mission/cfg files use
  sound names, not yet cross-checked).
- OAE and GWX each contain one folder-type record named like a library file (`Sdl.dll`) whose
  `WaveName` holds a tool signature/copyright text with a person's handle; it is a mod-tool
  artefact, not a sound (it is among the "names not in stock" in the table above).
- Whether the second u16 header field is purely redundant.
