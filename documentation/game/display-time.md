# Display time

The window shows the simulation through one smooth clock (`opensh/src/interp.rs`,
`Interpolator::advance`, once per frame): simulated seconds that advance by the frame's wall
time × the published rate, gently corrected (+10 % / −50 %) to stay a delay behind the
snapshots' timeline. The delay is one mean publish interval plus the worst recent lateness
of a snapshot (so it grows under load, up to 0.3 s, and shrinks over about 30 s). Poses are
interpolated at the clock's time between the held snapshots; the sea, effects, propellers,
gun lays and sound take the same time; crew clips run on the frame's wall time with their
bodies blended between baked frames (`opensh-assets` `crew.rs`, `BODY_BLEND_STEPS`). The
sea worker evaluates grids ahead of that time and each frame blends the two around it
(`opensh_app::sea::SeaWorker::present`, `game/rendering.md`, "Sea"). Headless runs do not use the
clock (they step and evaluate at exact ticks).

## The HUD clock
The game keeps one clock, the mission clock (`MissionInfo::time_at`): the log's times, the
chronometer and every rule run on it. The HUD clock alone (the strip's hour and minute
readouts and the packs' clock hands, dial types 8 and 9) shows the local time at the boat:
`opensh_hud::game_hud::hud_clock` moves the time of day by one hour per 15° of the boat's
longitude east (*reference*; 1 800 000 map metres at 120 000 m per degree), wrapped to the
day. The offset is whole hours, the longitude's nautical time zone rounded to the nearest
hour (*ours*; `opensh_sim::mission::clock_zone_hours`, the zone a mission file's start time
is read in), and it counts from UTC, so a mission file's clock, already on its origin's
zone, is not moved twice: at the mission's origin the HUD shows the briefed time, 30° further
east two hours more. Minutes and seconds stay the mission clock's. Without a player boat
the mission origin's longitude counts. Tests: `game_hud::model::clock_tests` (30° E is two
hours ahead, the wrap at midnight and across the date line, a zone clock not moved twice).

Measured on a fake clock (`interp/tests.rs`; temporary probe), per frame the
shown-time step divided by wall dt × rate (ideal 1): arrivals 2–32 ms late with 5 % a further
80 ms ("loaded"), frames ±15 % with 3 % 30 ms hitches; sea evaluations 5–12 ms idle,
8–30 ms loaded.

| Case | Before: sd / frozen frames / sea frozen | After: sd / frozen / sea frozen |
|---|---|---|
| 60 Hz ×1 idle | 0.000 / 0 / 0 | 0.000 / 0 / 0 |
| 144 Hz ×1 idle | 0.168 / 0 / 974 of 2306 | 0.003 / 0 / 0 |
| 144 Hz ×8 idle | 0.288 / 4 / 977 | 0.002 / 0 / 0 |
| 60 Hz ×1 loaded | 0.655 / 99 / 359 of 902 | 0.014 / 0 / 0 |
| 144 Hz ×1 loaded | 0.990 / 260 / 1421 of 2042 | 0.024 / 0 / 0 |
| 144 Hz ×8 loaded | 2.008 / 899 / 1493 of 2048 | 0.009 / 0 / 0 |

Before, the shown time was `prev + (curr − prev) × alpha` with `alpha` over the smoothed
arrival interval: a late snapshot froze it at the newest, an early one jumped it, and at
×8 (publishes every 6 ms) it ran a sawtooth; the sea showed the newest finished grids,
which at 144 Hz advanced only every second frame (one frame still, the next a double step).
