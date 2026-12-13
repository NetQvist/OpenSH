# Game: settings file

## Settings file

`config.rs`: what the options pages edit (languages, video, sound, realism switches,
profile), as a small INI file written by the game, never in a data root or the original
install. Location, first match: `--config <file>`, `OPENSH_CONFIG` (a file path),
`%APPDATA%\OpenSH\settings.ini` (Windows), `$XDG_CONFIG_HOME/opensh/settings.ini`,
`$HOME/.config/opensh/settings.ini`. Sections `[Languages]` (`Text`, `Voice`, `Keyboard`:
`en`/`de`/`fr`; without a `Voice` entry the data profile's `[LANGUAGES] DefaultVoice`: German on
OAE (German speech only) and GWX, English on stock), `[Video]` (`EventCamera`, `FullScreen`, `VSync`, `HighTextures` 0/1,
`ParticleDensity` 0..100: `VSync` and `ParticleDensity` apply at once, `FullScreen` too; `HighTextures` has no hook yet, and the window size is `--width`/`--height`), `[Sound]` (`Music` 0/1, `General`, `MusicVolume`, `Effects`,
`Speech` 0..1), `[Realism]` (the 17 `GameplaySettings.cfg` keys, 0/1), `[Profile]`
(`Rank`, `Name`, `Names`: the profiles list, `|`-separated; default one profile "Player",
observed in the original stock game, `notes/observed/career/career.md`;
an empty `Name` keeps it), `[Spotting]` (the contact dialog's default answers set
with "Set as default action": `Warship`, `Merchant`, `Submarine`, `Aircraft`, `GroundUnit` =
`Engage`/`Maintain`/`Dive`; a missing key asks; written only when one is set; the
in-game options' "Reset default action" clears them all). Missing or malformed values keep the defaults: the menus' values in screenshots of the original (`notes/observed/ui/front-end-menus.md`),
the data's Normal realism, and a window rather than full screen (ours). Window mode reads
it at start and writes it on every `SettingsChanged`, atomically (a temporary file renamed
over the old one, `opensh_save::write_atomic`); headless runs read it only with
`--config` (and never write it).
