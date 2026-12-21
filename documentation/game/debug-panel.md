# Game: debug panel of weather and time

A testing aid of our own for checking the renderer, the sensors and the sound at a chosen
weather and hour while playing. It exists only when the game runs with `--debug` (so normal
players cannot open it by accident); Ctrl+F9 then opens and closes it (unbound in the
keyboard command tables of all three data sets). The panel draws at the top left over the
station HUD or the interim text HUD (`opensh::debug_weather`, wired in
`window/debug_weather.rs`). The units' debug views (labels, list, map reveal) and the other
debug aids: `debug.md`.

## What it shows

The mission clock (date, time, the clock's zone label) with the debug shift applied so far
and the sun's elevation at the boat; whether the weather is natural or held; wind speed and
heading, cloud level, precipitation (rain or snow, light or heavy), fog level with its fog
visibility, the visibility the sensors use and the cloud cover.

## Keys (while the panel is open)

The panel takes these keys before the data's key table; everything else works as usual.
Shift steps backwards.

| Key | Does |
|-----|------|
| Ctrl+F9, Esc | close the panel |
| `W` | wind ± 1 m/s (0..20) |
| `H` | wind heading ± 15° |
| `C` | clouds: clear, partly, overcast (wraps) |
| `P` | precipitation: none, rain light, rain heavy, snow light, snow heavy (wraps) |
| `F` | fog level 0..3 (wraps) |
| `N` | release: back to the natural weather |
| `M` | clock ± 10 minutes |
| `T` | clock ± 1 hour |
| `D` | date ± 1 day |
| `O` | date ± 1 month (the day kept within the month) |
| `1` / `2` / `3` / `4` | sunrise / local mean noon / sunset / local mean midnight of the local day at the boat (`opensh_core::astro::sun_events`; with no sunrise or sunset, noon ∓ 6 h) |
| `G` | type a time: digits `HHMM` (also `H`, `HH`, `HMM`), Backspace, Enter sets it on the same date, Esc cancels |
| `R` | reload the changed data files now (`debug.md`, "Hot reload of the data") |

The first weather key starts from the weather now (its nearest levels) and holds it with
the change; later keys step the held values.

## How it works

Every change is a simulation order (`Command::Debug`, `opensh_sim::debug::DebugCommand`)
for the player's boat, applied with the next tick's orders, so the run stays deterministic
and saves keep it:

- **Weather** (`HoldWeather`): the weather holds the values until released
  (`simulation/sensors-light-weather.md`, "Weather", Debug hold). The sensors' visibility, the sky's cloud
  cover, the radar clutter, the sea (rebuilt for the wind), the snapshot's `WeatherView`
  (picture and ambience) all follow within a simulated second.
- **Clock** (`ShiftClock`): moves the sky clock (`SkyClock::shift_s`) by whole seconds. The
  light, the sun and moon, the sensors' daylight (and what reads it: night tactics, crew)
  and the year and season of the sensor factors follow; the weather's month follows the
  new date (snow, a patrol's climate). The snapshot carries the shift
  (`Snapshot::clock_shift_s`); the game moves its mission clock by it (HUD clock, log
  times, the drawn sun and stars). Simulation time (ticks) does not jump: units do not
  move, nothing scheduled fires early. Without a sky clock (no date) the clock keys do
  nothing.

Not followed: the campaign layer's own patrol time (traffic schedules, headquarters) stays
on the patrol's clock. Headless runs have no panel; use `--weather-at` there.
