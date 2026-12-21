# Game: settings file

## Settings file

`config.rs`: what the options pages edit (languages, video, sound, realism switches,
game rules, profile), as a small INI file written by the game, never in a data root or a game
install. Location, first match: `--config <file>`, `OPENSH_CONFIG` (a file path),
`%APPDATA%\OpenSH\settings.ini` (Windows), `$XDG_CONFIG_HOME/opensh/settings.ini`,
`$HOME/.config/opensh/settings.ini`. Sections `[Languages]` (`Text`, `Voice`, `Keyboard`:
`en`/`de`/`fr`, the options page offering those the set has; without a `Text` entry the
data's own text language, without a `Voice` entry the data profile's `[LANGUAGES]
DefaultVoice` (German on OAE, German speech only, and GWX, English on stock), without a
`Keyboard` entry the data's keyboard language: `game/languages.md`), `[Video]` (`EventCamera`, `FullScreen`, `VSync`, `HighTextures` 0/1,
`ParticleDensity` 0..100: `VSync` and `ParticleDensity` apply at once, `FullScreen` too;
`HighTextures` is kept but changes nothing: graphics settings are OpenSH's own, not the
stock options, and the textures are never reduced (no lower mip levels or size caps);
`Resolution=<w>x<h>` (OpenSH's own key, not the stock options value): the window's
size, or the exclusive full-screen mode's, written only when set; `--width`/`--height` on
the command line win at start, headless runs use only them; `CrewLook` 0/1, OpenSH's own
view setting "crew look at you", on by default: the crew's eyes turn to the view and a man
it looks at turns to it where his graph says so, outside and in the rooms, applied at once;
presentation only, never a game rule, `rendering/crew-life.md`, "Viewer attention"; the
Graphics page's "Crew look at you" row sets it;
the Graphics page's keys below), `[Sound]` (`Music` 0/1, `General`, `MusicVolume`, `Effects`,
`Speech` 0..1), `[Realism]` (the 17 `GameplaySettings.cfg` keys, 0/1), `[Fidelity]` (OpenSH's
own, the game rules below: `Profile`, `Escorts`, one line per extra set apart from the
profile) and `[Fidelity.<data profile>]` (the pack options set apart, per data profile),
`[Profile]`
(`Rank`, `Name`, `Names`: the profiles list, `|`-separated; default one profile "Player";
an empty `Name` keeps it), `[Spotting]` (the contact dialog's default answers set
with "Set as default action": `Warship`, `Merchant`, `Submarine`, `Aircraft`, `GroundUnit` =
`Engage`/`Maintain`/`Dive`; a missing key asks; written only when one is set; the
in-game options' "Reset default action" clears them all), `[Maps]` (OpenSH's own:
`AttackAids` 0/1, default 0: the attack map's extra plotting aids,
`game/maps.md`; written only when set), `[ModOptions]` (OpenSH's own: `Folder=` another
folder of optional-mod folders, `<data profile>=<name>|<name>` the chosen optional mods,
bottom layer first; `Order.<data profile>=<name>|...` the player's layer order of every
option, bottom first, kept only when it differs from the catalogue's; `Set.<name>=<data
profile>; <chosen>; <order>` a named mod set (names unique in any case, lists `|`-separated);
keys and profiles in any case; written only when set; `game/front-end.md`, "Mod options"), `[Replays]`
(OpenSH's own: `Record` 0/1, default 0: record every window game as a replay, `game/replays.md`;
written only when set; the Graphics page's "Record replays" row edits it), `[Interface]`
(OpenSH's own, below, "Interface"), `[Saves]` (OpenSH's own, below, "Saves"), `[Debug]` (OpenSH's
own, the units' debug views, `game/debug.md`: `Enabled` 0/1, default 0: their keys work
without `--debug`; `UnitLabels` `Off`/`Compact`/`Detailed`, `UnitList` 0/1, `MapReveal` 0/1:
on at the start (only while the keys work); `UnitRange` 1–500 km, default 20: the labels' and
the list's range; written only when set; no options page edits it), `[Academy]` (the
academy certificates, `<profile>=<per course grade:score or ->`, and OpenSH's own `Teaching`
0/1, default 0: the teaching overlays, `game/teaching.md`, written only when on, the academy
course page's check box edits it; a profile named `Teaching` keeps its certificate line, read
as one because its value is no 0/1). Missing or malformed values keep the defaults: the menus' own values,
the data's Normal realism, and a window rather than full screen (ours). Window mode reads
it at start and writes it on every `SettingsChanged`, atomically (a temporary file renamed
over the old one, `opensh_save::write_atomic`); headless runs read it only with
`--config` (and never write it); of the graphics options a headless still applies
`Clouds` (`headless/still.rs`), so stills can show the volumetric clouds.

Key overrides live beside it in `keys.ini` (`game/controls.md`), written by the options'
Controls page.

## Game rules

The fidelity setting new games start with (`simulation/fidelity.md`), in `[Fidelity]`, always
written, and the pack options per data profile in `[Fidelity.<profile>]` (`oae`, `gwx`; only
when one is set); the options' Advanced realism page edits it (`game/front-end.md`,
`ui/screens/front-end.md`; `opensh_ui::screens::advanced_realism`).

| Key | Values (default) | Meaning |
|-----|------------------|---------|
| `Profile` | `faithful`, `opensh+` (`faithful`) | the profile: the intended behaviour and numbers, or with OpenSH's own extras on; `corrected` reads as `faithful` |
| `Escorts` | `faithful`, `hard` (`faithful`) | the escort doctrine |
| `<switch>` | 0/1 | an extra set apart from the profile, by its name (`charge_deafening=0`); an unknown name or value is left out |
| `[Fidelity.<profile>]` `<switch>` | 0/1 | a pack option set apart from the data profile's shipped state (`pack_repair_time=0`); an extra or unknown name there is left out |

The data profile is the one the data roots show (`FidelityOptions::data_profile`, set when
the settings are read for the data, `config::load_for`; a headless menu script's,
`config::load_profiled`): its section's options join the overrides, the other profiles'
sections are kept as read and written back. A pack option an older file kept in `[Fidelity]`
applies to the active data profile and is written to its section; without a known data
profile (other headless reads) the options stay in `[Fidelity]`.

The page lists the profile, the escort doctrine and the switches: the pack options the
active data profile carries (`config::offered`, `Tuning::offers`; stock none) and every
extra. A switch row reads its value and its default (a pack option's the data profile's
shipped state, an extra's the profile's); stepping a switch back to its default drops the
choice. "Pack defaults" clears every override.

A new single mission, academy course or career patrol takes the setting at its load
(`menu::Launch::load_with`, `menu::start_fidelity`); a running game keeps the setting it
started with, and a loaded save or replay its own (`saves.md`, "What is in it"). A window
game started from the command line (`--mission`, `--campaign`, a built-in scenario) is
new and takes the setting too, or the flags' where any is given (`--fidelity`,
`--escorts`, `--switch`; `game/running.md`). Headless runs take the flags' for a new game
(a save loaded by a menu script keeps its own). A
lobby the window hosts takes the setting as its game rules, with no tunable overrides
(`game/multiplayer.md`, "Game rules"). Tests: `config/tests.rs`
`fidelity_round_trips_and_corrected_reads_as_faithful`,
`the_choice_becomes_the_simulations_setting`,
`the_rules_page_offers_pack_options_only_with_their_values`,
`pack_options_are_kept_per_data_profile`; `menu.rs`
`a_save_of_a_new_game_restores_its_fidelity_and_realism`,
`a_new_games_pack_options_apply_at_the_start_and_after_a_load`; `screens/fidelity.rs` and
`screens/advanced_realism.rs` unit tests.

## Graphics

OpenSH's own options (the Graphics page, `ui/screens/front-end.md`; the renderer side
`rendering/graphics.md`), in `[Video]`; mapped to the renderer in `graphics.rs` and applied
by the window (`window/shell/display.rs`). Everything applies at once, the MSAA count too
(the renderer remakes its pipelines and targets). Missing or malformed values keep the
defaults; out-of-range ones are clamped.

| Key | Values (default) | Effect |
|-----|------------------|--------|
| `FullScreen` | 0/1 (0) | the stock page's switch: a window, or full screen in `FullScreenMode` |
| `FullScreenMode` | `Borderless`, `Exclusive` (`Borderless`) | borderless: a frameless window the monitor's size; exclusive: the monitor's mode of `Resolution` (else its own size) with the highest refresh rate |
| `VSync`, `AdaptiveVSync` | 0/1 (0, 0) | off (present at once), on (`Fifo`), adaptive (`FifoRelaxed` where the surface offers it, else on) |
| `FrameCap` | 0 or 10–1000 fps (0) | frames no closer than 1/cap (the event loop waits until the next is due; steady pacing); the page steps Off, 10–60 by 5, 70–240 by 10 with 144 and 165, 250–500 by 50, 1000 |
| `RenderScale` | 50–200 % (100) | the 3D image's size; the interface stays at the window's |
| `Gamma` | 0.50–2.00 (1.00) | display gamma ("Brightness") |
| `AntiAliasing` | `Off`, `FXAA`, `TAA`, `MSAA2`, `MSAA4`, `MSAA8` (`MSAA4`) | TAA: temporal anti-aliasing without MSAA (`rendering/temporal.md`); counts the GPU lacks are not offered; `--msaa` on the command line wins (the page then leaves the count alone) |
| `Upscaling` | `Off`, `Quality`, `Balanced`, `Performance` (`Off`) | temporal upscaling from 1/1.5, 1/1.7, 1/2 of the window per axis; replaces `RenderScale` while on |
| `MotionBlur` | 0/1 (0) | blur along the camera's and objects' motion |
| `HdrOutput` | 0/1 (0) | HDR to the display (scRGB) where the window's surface offers it; the page shows the row only then |
| `PaperWhite` | 80–500 nits (200) | the brightness of white (the interface, paper) with HDR output; the page steps by 20 |
| `Anisotropy` | 1, 2, 4, 8, 16 (16) | the models' texture samplers |
| `Shadows` | `Off`, `Low`, `Medium`, `High` (`High`) | sun shadow cascades: off; 2 × 1024², 150 m; 3 × 2048², 250 m; 4 × 2048², 400 m |
| `Reflections` | `Off`, `Low`, `High` (`High`) | hulls, buildings and the coast mirrored in the sea ("Sea reflections"); Low draws them at half size (`rendering/reflections.md`) |
| `Clouds` | `Off`, `Flat`, `Volumetric` (`Flat`) | the weather's clouds ("Clouds"): none, the flat deck or the volumetric layer; the data's cloud banks with Flat and Volumetric (`rendering/clouds.md`, `rendering/sky-banks.md`) |
| `Bloom` | 0/1 (1) | glare around bright light |
| `FieldOfView` | 30–90 degrees vertical (50) | the outside cameras (external orbit, ship camera, free camera); the optics, gun and bridge cameras use the data's, the rooms 75° |
| `Sharpen` | 0–100 % (0) | contrast-adaptive sharpening of the 3D image; the page steps by 10 |
| `UiFilter` | `Smooth`, `Edges`, `Pixels` (`Edges`) | how the interface's images are magnified ("Interface scaling") |
| `CrispText` | 0/1 (1) | the interface fonts magnified with sharp edges |
| `SurfaceDetail` | 0/1 (0) | relief from the models' textures close up |
| `LingeringFoam` | 0/1 (1) | foam left on the sea after crests, wakes, splashes and sinkings, fading and drifting, and the calm band a ship leaves behind its foam for minutes (OpenSH enhancements, `rendering/ocean/lingering-foam.md`) |
| `UnderwaterVisibility` | 0/1 (0) | "Underwater visibility" lifts deep shadows and eases opaque dark tints when the external orbit camera is submerged. Also works in headless stills with `--config`. Optics, the event camera and crew spotting stay unchanged. |
| `HullMaps` | 1–8 (4) | how many of the ships nearest the camera raise their own bow crest, trough and stern wave in the sea ("Bow waves"); 1 is the nearest hull's surroundings alone; more is an OpenSH enhancement (`rendering/hulls-in-water.md`, "More than one map") |
| `FloodWater` | 0/1 (1) | water in the walk-around rooms as the damage screen reports their compartments' flooding, lamps flickering as it reaches them (an OpenSH enhancement, `rendering/interiors.md`, "Flood water"); off, the rooms stay dry and their lamps steady |

There is no texture option (the assets always load at full quality).
Headless runs and tests never read these: they keep the renderer's fixed defaults.

## Interface

OpenSH's interface scale and text size (`game/accessibility.md`), in `[Interface]`, written
only when one differs from the default; the Graphics page's three interface rows (HUD
scale, menu scale, message text size) edit it, and Apply takes it at once: the HUD of a
running game and the front end's pages (`window/shell/settings.rs`, `GameHud::set_interface`,
`menu::FrontEnd::draw`). Missing or malformed values keep the defaults; out-of-range scales
are clamped and rounded to the nearest step of 5 (`InterfaceOptions::sanitized`).

| Key | Values (default) | Effect |
|-----|------------------|--------|
| `HudScale` | 75–200 % (100) | the in-game HUD's size; each panel grows from its anchor up to the window and stays on it |
| `MenuScale` | 75–100 % (100) | the front end's pages' size; a page never exceeds the window |
| `LogTextSize` | `Small`, `Normal`, `Large` (`Normal`) | the message log's text at 85, 100 or 125 % of the layout font; wrapping and paging follow |

Test: `config/tests.rs` `interface_options_round_trip_and_default_to_the_data_look`.

## Saves

OpenSH's autosaves (`game/saving.md`, "Autosaves"), in `[Saves]`, written only when one
differs from the default; the Graphics page's three save rows (Autosave, Autosave every,
Autosaves kept, under the game options) edit it. Missing or malformed values keep the
defaults; out-of-range values are clamped (`SaveOptions::sanitized`).

| Key | Values (default) | Effect |
|-----|------------------|--------|
| `Autosave` | 0/1 (1) | autosaves at leaving port, at sea and before docking |
| `AutosaveHours` | 1–24 game hours (6, *ours*); the page steps 1, 2, 3, 4, 6, 8, 12, 24 | the time at sea between two autosaves |
| `AutosaveSlots` | 1–10 (3, *ours*) | autosaves kept per career or game |

Test: `config/tests.rs` `save_options_round_trip_and_default_to_autosave_on`.
