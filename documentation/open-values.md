# Open values

Constants the docs mark as guesses, stand-ins or "Likely" that black-box observation of the
original could confirm or replace (`instructions/original-install.md`; observed timings are the
reference; precedence: data,
observation, history, guess, see `simulation.md`). Priority: **A** = strongly shapes how the
game feels or is checked first by players, **B** = noticeable, **C** = detail. Doc columns
name the file and section where the value is documented; the code constant is marked there.

## Simulation: motion
| Pri | Value | Doc | What to observe |
|-----|-------|-----|-----------------|
| A | Max speed when cfg and `.sim` differ (IXD2: 19.3/6.9 vs 18.3/7.3 kt) | `simulation.md` Physics | Steady flank speed of the stock IXD2 surfaced and submerged. |
| A | Thrust/drag time constants: VIIC surfaced acceleration observed 2026-12-12 (throttle 1.0/s, constant-power thrust); submerged drag × 6 tuned to one crash dive | `simulation.md` Physics | Flank from rest in calm water (steady flank: 15 kt observed in a seaway against the data's 17); submerged acceleration from rest; coasting to 1 kt; full-astern stop; a large merchant. |
| A | Turning circle calibration, drift and speed loss in turns, merchant turn radii (3.4-4.0 L, escorts 3.0 L) | `simulation.md` Physics, `physics-review-ships.md` | Diameter and 360 degree time at hard over, flank/standard/slow, boat and merchant. |
| A | Dive timings: VIIC crash dive, periscope depth, deep dive and surfacing from depth observed 2026-12-12 (path 18 deg, 2 deg/s, flood 10 s, planes delay 6.5 s); one flood time for all classes; normal dive from the surface | `simulation.md` Physics, `notes/observed/diving.md` | Normal dive from the surface to periscope depth and to 40 m (order via the map, the D key or the command-room gauge); surfacing from 50 m to the surface; where a crash dive left alone levels off; depth rate at slow and standard; another class (IXC, IIA). |
| B | Battery endurance and recharge | `simulation.md` Physics | Hours at 4 kt and flank submerged; surface recharge time. |
| B | Heel limits (surface 10 deg, ships 20 deg, 4 s lag); hull pitch observed 2026-12-12 only crash-diving (11-12 deg) and rising (11-13 deg) | `simulation.md` Physics | Heel in a hard turn (external view from astern); hull pitch in a normal dive and near periscope depth (external side views). |
| B | Order acknowledgement delays: helm, telegraph observed 2026-12-12 (2.7 s); depth and crash-dive answers within 5 s; snorkel at once (not observed); thin or tired crew; order indicators set at once | `simulation.md` Physics | Depth-order message at finer than 5 s spacing; the same orders submerged and with a thinned crew; snorkel up/down. |
| B | Wave response: damping ratios 0.25/0.25/0.08, added mass, gyradii, wave masking 0.6 | `simulation.md` Waves | Roll/pitch amplitude and period at 5, 10, 15 m/s head and beam; motion at periscope depth. |
| C | Propeller rpm per knot, aircraft propeller 22 turns/s | `game.md` | Shaft and propeller speed on screen at each telegraph step. |
| C | Depth gauge: surfaced 6 m for `SurfaceDepth` 5.8 (observed); periscope depth held at 13 m for the data's 12 m; `BackEmergency` reachable | `simulation.md` Physics | Periscope depth reading on another class; all telegraph steps and their steady speeds. |

Next observations for motion (2026-12-12 list): a 40 m depth order (map, D key or the
command-room gauge) from the surface and from periscope depth; F4, F10 and F11 with the boat
surfaced; external side views for the hull pitch in a normal dive and near periscope depth;
steady speed at every telegraph step in calm water; a crash dive left alone to its end.

## Simulation: weapons, TDC, guns
| Pri | Value | Doc | What to observe |
|-----|-------|-----|-----------------|
| A | Torpedo load time (data x 600 s, unit Unknown), reload, transfer time | `simulation.md` Weapons | Reload per boat, with `RealisticReload` off, external container transfer. |
| A | Gyro turn radius, arming distance, minimum run depth, launch depth limit | `simulation.md` Weapons | Shortest range that still detonates; depth set vs run; turn size on the map. |
| A | FaT/LuT geometry (leg 800 m, angle 90 deg, straight run 1000 m, FaT II circle vs ladder) | `simulation.md` Weapons | Run shapes on the attack map; what the LuT dials do. |
| B | Acoustic seeker cone 30 deg, range 500 m, minimum target speed | `simulation.md` Weapons | Seeker range, cone, whether it acquires the firing boat. |
| B | Dud rate with `DudTorpedoes` | `simulation.md` Weapons | Duds per 100 shots. |
| B | TDC lock and auto-update at each realism setting; default depth, pistol, speed; salvo interval | `simulation.md` TDC | Whether range/bearing propagate; lock behaviour; refused-solution display. |
| B | Gun rate of fire with a normal crew; hit rates by range and sea state (errors 0.2-0.5 % of range) | `simulation.md` Guns | Rounds per minute, hit counts, hits to sink a merchant. |
| B | Gun crew dive delay (15/8/20 s), training time + 5 s, auto-target ranges 2.5/5 km | `simulation.md` Guns | Time before a dive with crews on deck; auto-fire ranges. |
| C | Shell hole diameter, bomb and depth-charge store sizes | `simulation.md` Guns, `game.md` | Damage from shell hits. |

## Simulation: damage, fires, crew
| Pri | Value | Doc | What to observe |
|-----|-------|-----|-----------------|
| A | Hits to sink and time to sink per ship class (hit points 12 x t^(2/3), hole 25 m2 scale, pump rates, 60 s + 0.02 s/t founder) | `simulation.md` Damage | Torpedo hits and time to sinking message and disappearance for small merchant, large cargo, tanker, liner, escort; trim/list; break in two. |
| A | Boat hit points (VIIC about 1100), depth-charge shock and lethal range, crush depth margin 30 m/minute | `simulation.md` Damage | Charge distance vs damage; depth beyond test depth. |
| B | Fire ignition chances by compartment (5-30 %), growth rates, spread 25 m, extinguish time constants | `simulation.md` Fires | Fire onset and duration on a boat and a tanker. |
| B | Leaks (0.2 m3/s), leak-stopping 600 s, silent-pump limits | `simulation.md` Damage | Leak rate vs damage; repair times. |
| B | Crew fatigue per hour, key-name guesses (`CoefFatigue`, `CoefMorale`), rough sea at sea state 4 | `simulation.md` Crew | Fatigue growth submerged vs surfaced; effect on efficiency. |
| C | Crew automatic moves on surfacing, wound recovery 1 hp/h | `simulation.md` Crew | Crew screen after a dive and surfacing. |

## Simulation: sensors, AI, aircraft
| Pri | Value | Doc | What to observe |
|-----|-------|-----|-----------------|
| A | Visual range (nominal 20 km, factor 0.5, eye height 5 m, detection time form) | `simulation.md` Sensors | First-sighting range and delay of a merchant by day, dusk, night, fog; periscope vs bridge. |
| A | Hydrophone and sonar ranges by speed and depth; silent-running factor 0.25; cavitation speed 4 kt | `simulation.md` Sensors | Hydrophone range per target, effect of silent running, sonar gain time and blind range. |
| A | Escort behaviour: investigate 10 kt, search legs 135 deg, ramming range 4 km | `simulation.md` Escorts | Reaction to a contact, attack speed, pattern count and spacing, search duration. |
| B | Time compression drops on events (levels 1 and 8, event ranges 2000/5000 m) | `simulation.md` Attention | Which events cut compression and to what level. |
| B | Aircraft patrol (expanding square 10/20/30 km), bank angles, fuel margin, attack range 20 km, strafe | `simulation.md` Aircraft | Patrol pattern and heights, detection ranges, attack height, stick size. |
| C | Merchants ramming, collision restitution 0.1, crumple fractions | `simulation.md` Collisions | Whether and from what range merchants ram. |

## Rendering and world
| Pri | Value | Doc | What to observe |
|-----|-------|-----|-----------------|
| B | Fog visibility 20/5/1.5/0.5 km per level; rain visibility; snow rule (`SeaType` 150, months) | `rendering.md` Weather | Visibility in each fog level and in rain; whether snow appears. |
| B | Weather enum names (Fog, Clouds, Precip) | `rendering.md` Weather | Names in the mission editor and in play. |
| B | Relief to metres scale and offset ("Likely": offset 3, 2000 m up to byte 206) | `world.md` | Heights of known peaks and coasts. |
| C | Water colour coefficients, splash strength `(size/0.1)^3.6`, spray above 11 m/s | `rendering.md` | Visual comparison with the original's screenshots. |
| C | Sinking posture and wake stand-ins in the renderer | `rendering.md` | Exterior views of sinking ships (`notes/observed/exterior-rendering.md`). |
| C | Periscope field angle and magnification ("Likely") | `game.md` | Field of view at each magnification. |

## Audio, UI, campaign
| Pri | Value | Doc | What to observe |
|-----|-------|-----|-----------------|
| B | Convoy formation layout (data gives only `ColumnsNo`, `Spacing`) | `campaign.md` | Station keeping on the navigation map. |
| B | Air session chance formula (coverage x strike x night x base rating) | `campaign.md` | Frequency of air contacts per patrol day. |
| C | Hull-creak stress mapping, engine pitch curve, hydrophone bearing model | `audio.md` | Creak onset by depth; engine pitch vs speed. |
| C | Name-based sound inferences (`_hyd`, `Ping_Coat`, `DieselUw`) | `audio.md` | Where each sound is heard. |
| C | `TextFlags` bits, gauge slot meanings for mod panels | `ui.md` | Text alignment on screens; mod gauge layouts. |
