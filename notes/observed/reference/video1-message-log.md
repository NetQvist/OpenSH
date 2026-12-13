# Third-party gameplay video 1: HUD message log

| | |
|-|-|
| **Status** | Weak: an old recording of little use (user, 2026-12-12); superseded wherever a newer observation exists. Likely (video evidence only, partial); sampled every 10 s from the bottom log crop, gaps between samples are not transcribed |
| **Provenance** | Third-party gameplay video 1 (user-approved 2026-12-12, install: stock, stated by the user 2026-12-12; an old recording, about 15 years old, patch level unknown), 960x720, 29:15. Timestamps are video mm:ss. Frames local only: `tools/local/observations/video1/log/`. The user judged this video of little use and the experiment a failure; work was cut short. |

Boat shown on the U-boat screen: a Type VIIB, November 1939, renown 3048. Time compression varies in
this video (the game clock sometimes jumps by minutes within 10 s), so no 1x timings were taken
(see `video1-timings.md`).

## Log format
`HH:MM ROLE: text` with the clock as 4 digits and a colon only in the time (e.g. `06:25 WO:Ship
spotted, sir! Bearing 005! Short range!`); no space after the role colon. The log window is three
lines; newest line orange, older white; long lines wrap. Over the map screen the log sits on a
brown wood strip; clock in a small LCD box at the far right (bottom strip also shows speed `N Kts`,
rudder `N Port`/`N Stb`, depth `N m` under the three dials).

## Transcript (de-duplicated, sampled)
| Game time | Video | Line |
|-----------|-------|------|
| 06:24 | 04:40 | WO:Ship spotted, sir! Bearing 030! Medium range! |
| 06:24 | 04:40 | WO:Ship spotted, sir! Bearing 328! Medium range! |
| 06:25 | 04:40 | WO:Submarine spotted, sir! Bearing 311! Short range! |
| 06:25 | 05:10 | WO:Ship spotted, sir! Bearing 005! Short range! |
| 06:25 | 05:20 | NA: Following plotted course! |
| 06:25 | 05:30 | WO:Ship spotted, sir! Bearing 020! Medium range! |
| 06:27 | 08:10 | WO:Aircraft spotted, sir! Bearing 355! Medium range! |
| 06:27 | 08:10 | WO:Ship spotted, sir! Bearing 296! Short range! |
| 06:28 | 08:10 | NA: Following plotted course! |
| 08:35 | 08:20 | WO:Nearest visual contact at bearing 170, range 4800 meters! |
| 09:08 | 08:20 | WO:Ship spotted, sir! Bearing 096! Long range! |
| 09:24 | 08:20 | RA: Radio Message Received |
| 07:41 | 11:40 | NA: Following plotted course! |
| 07:42 | 11:40 | SO: Sound contact, sir! Warship Moving Fast Moving away! Bearing 014! Long range! |
| 07:42 | 11:50 | CE: Surface the boat |
| 09:57 | 15:10 | SO: Sound contact, sir! Merchant Moving Slow Closing! Bearing 044! Long range! |
| 09:58 | 15:10 | CE: Surface the boat |
| 10:01 | 15:50 | CE: Periscope depth |
| 10:01 | 15:50 | CE: Ahead slow |
| 10:02 | 15:50 | CE: Current depth 10 meters |
| 10:54 | 18:40 | CE: Oxygen reserve 100%, sir! |
| 12:27 | 18:40 | WO:Ship spotted, sir! Bearing 357! Long range! |
| 12:28 | 18:40 | CE: Periscope depth |
| 12:28 | 18:50 | CE: New course 178 degrees! |
| 12:29 | 19:00 | CE: Current depth 10 meters |
| 12:29 | 19:00 | SO: Sound contact, sir! Warship Moving Very Fast Closing! Bearing 113! Long range! |
| 13:18 | 22:10 | CE: Surface the boat |
| 13:18 | 22:10 | CE: Periscope depth |
| 13:19 | 22:10 | CE: Current depth 10 meters |
| 13:20 | 22:20 | CE: New course 002 degrees! |
| 13:25 | 22:30 | CE: New course 197 degrees! |
| 13:26 | 22:30 | SO: Sound contact, sir! Warship Medium Speed Closing! Bearing 127! Short range! |
| 13:26 | 22:40 | SO: Sound contact, sir! Warship Moving Fast Closing! Bearing 243! Medium range! |
| 13:28 | 23:10 | CE: New depth 19 meters! |
| 13:32 | 25:40 | SO: Depth charges in the water, sir! |
| 13:32 | 25:40 | CE: New depth 25 meters! |
| 13:34 | 25:40 | SO: Enemy is pinging us, sir! (repeats 13:37) |
| 13:38 | 26:10 | SO: Sound contact, sir! Warship Medium Speed Closing! Bearing 066! Long range! |
| 13:46 | 29:10 | CE: New course 175 degrees! |
| 13:48 | 29:10 | SO: Sound contact, sir! Warship Medium Speed Closing! Bearing 032! Long range! |

## Wording patterns
- Roles seen: WO (watch officer, visual), SO (sonar), CE (chief engineer), NA (navigator), RA (radio).
- Visual: `<Ship|Submarine|Aircraft> spotted, sir! Bearing NNN! <Short|Medium|Long> range!`;
  also `Nearest visual contact at bearing NNN, range NNNN meters!` (a query reply with metres).
  Bearings are three digits, absolute degrees (our note: compass bearing, not relative).
- Sound: `Sound contact, sir! <Warship|Merchant> <Moving Slow|Medium Speed|Moving Fast|Moving
  Very Fast> <Closing|Moving away>! Bearing NNN! <Short|Medium|Long> range!`. Speed classes seen:
  Moving Slow, Medium Speed, Moving Fast, Moving Very Fast.
- Orders echoed by CE without exclamation: `Surface the boat`, `Periscope depth`, `Ahead slow`;
  with exclamation: `New course NNN degrees!`, `New depth NN meters!`. Completion report:
  `Current depth 10 meters` (no exclamation; arrives at periscope depth).
- Navigator: `Following plotted course!` when a route is followed.
- Threat: `Depth charges in the water, sir!`, `Enemy is pinging us, sir!` (repeated every few game minutes).
- Status: `Oxygen reserve 100%, sir!`; radio: `Radio Message Received`.
- Instruments at the time: periscope depth reads 10 m; ordered 25 m read 23-24 m; surfaced depth 5 m.
  Telegraph dial changes to a ship-style dial with German labels at low speed (see `../ui/hud.md`
  telegraph); rudder shown `N Port`/`N Stb`, 40 at hard turns.
