# .dsd — sound attachments for a model's nodes

| | |
|-|-|
| **Status** | Container Confirmed; payload = property trees (names Confirmed, semantics Likely) |
| **Provenance** | Byte inspection of every `.dsd` in `assets/{stock,oae,gwx}/data` (2026-12-11), cross-checked against the paired `.dat` files. |
| **Files** | stock 98 / OAE 289 / GWX 304 |
| **OpenSH parser** | not yet |

Container, controller records and property-tree encoding: see [dat.md](dat.md).

## Layout
Signature, header, begin marker, controller pairs (10 + 6), end marker (+ type 31 in mods).
Same-name `.dat` pairing and node targets: stock 98/98. All 1238 stock bodies parse as
property trees.

Classes (stock count): `SoundSource` 788 (`Name`, `Identifier` — strings naming a sound
definition), `AmbientVolume` 245 (`ObjectWaterLevel`, `Sounds`), `Label` 70 (`Label`),
`ShipSound` 49 (`StdByMaxRpm`, `LodDistance`), `SonarTarget` 28 (`SoundIdentifier`),
`SoundPlaylist2` 19 (`Name, Identifier, Directory, PlayMode, Preload, PreloadMode, WaitMode,
DelayMin, DelayMax, CanUseEqualizer, UseEqualizer, Sounds`), `AirplaneSound` 13,
`SplashWave` 8, `SubmarineSound` 8, `SoundPlaylist` 5, `SoundProxyStop` 3, `AmbientSound` 1,
`SonarSound` 1.

## Stock vs OAE vs GWX
Same 13 classes in all three. Mod files are more numerous; some targets are not in the
same-name `.dat` (OAE 18, GWX 12 files). 1 GWX `.dsd` contains name records without a local
target.

## Open questions
- How `Name`/`Identifier` map to the sound definitions (`.sdl`) and sound files.
