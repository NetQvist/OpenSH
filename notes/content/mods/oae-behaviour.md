# OAE mod pack: behaviour differences from stock that OpenSH must reproduce

| | |
|-|-|
| **Status** | Survey. "Stated" items are documented behaviour; values are checked against the OAE data where the data holds them (the data wins) |
| **Provenance** | Mod-pack documentation (clean-room rewrite, `oae/oae-edition-manual`, `oae/oae-1.5-readme`, `oae/campaign-economy-overhaul`, `oae/sound-update`, `oae/attack-disc-handbook`, `oae/hsie-patch-v16b1`, `oae/fistful-of-iron`, `oae/surface-attack-project`, `oae/nsap-detection-guide`, `oae/stiebler-4c-patch`), read 2026-12-12 under ADR 0020 (all fingerprints matching; the optional-mod lists read again 2026-12-15 against the OAE data set); compared with the OAE data notes (`../rules/career.md`, `../rules/crew.md`, `../rules/realism.md`, `../rules/misc.md`, `notes/formats/cfg.md`). Our own words throughout. |
| **Files** | `data/Cfg/Main.cfg`, `Basic.cfg`, `GameplaySettings.cfg`, `Sensors.cfg`, the OAE-only global tuning file in `data/Cfg` (`../rules/misc.md`; its name is not reproduced), campaign files. The executable-patch settings the documents mention (an options selector and its settings file) are **not** part of the OAE data set in `assets/oae`. |

Columns: **Data** = which data carries it (if any). **OpenSH** = *data* (read from the data
already), *profile* (a key in `opensh-app/profiles/oae.ini`, `documentation/decisions/0019-data-profiles.md`),
*done* (behaviour exists), *partial*, *no* (follow-up). Confidence: S = the document states it,
I = our inference, D = checked against the data.

How the pack is built matters for the reading: OAE is a data mod plus a set of executable
patches whose behaviour the documents describe ("hard-code fixes"). The manual says all realism
mods and hard-code fixes are **on by default** (S). Data changes are read by OpenSH like any
data; patch behaviour has no data and lives in the profile.

## Realism and options
| Behaviour | Data | OpenSH | Conf. |
|---|---|---|---|
| All realism mods and hard-code fixes on by default; a launcher applies options and randomises sonar parameters, thermocline, campaign-start weather and optional seasonal waves (career start only) | `GameplaySettings.cfg` presets (OAE: `[Realistic] NoMapUpdate=false`) | data (presets); the launcher randomisation: **profile**, sizes and forms *our choice* (the documents give none): `[WEATHER] RandomStart` (a patrol's random starting weather, `opensh_sim::weather::start`), `[SENSORS] RandomSonar=0.15`, `RandomThermocline=0.25` (per patrol, `documentation/simulation/sensor-factors.md`); seasonal waves: no | S, D |
| Launcher features left inert on purpose (malfunction probability, shipyard sabotage) | – | nothing to do | S |
| Optional (alternative) mods, off by default, enabled by the player with the pack's mod enabler from its `MODS` folder (later enabled wins): the edition manual's list (Das Boot music, frozen harbours, the Black Sea, Indian Ocean and Mediterranean campaigns, late sensors compilation, late-war snorkel antennas, music for streaming, negative buoyancy, Arctic and Atlantic water, no U-mark, the IXC/40 and VIIC/41 models, boat skins, units without ponytails, the 1360x768 and 1366x768 widescreen layouts); the 1.5 readme's optional submods (the earlier environment, the U-Jagd stopwatch, the engine-room interior); the sound update's gramophone songs; the patch kit's oxygen gauges; the add-on's tower folder for the fixed and rotating radars (`oae/stiebler-4c-patch`, "install that folder only if you want the fix"). The FOI options folder and the readme's Discord downloads are separate downloads, not the pack's | none in our data set (no `MODS` folder, no alternative files) (D) | done: profile catalogue `[MOD OPTION LIST]` in `oae.ini` (23 entries; skins not listed, their folders show under their own names), the "Mod options" page, layers at the next start (`documentation/game/front-end.md`, "Mod options"); groups ours: `campaign`, `environment` (the two waters and the earlier environment), `screen layout`; the option names are ours, matched to folders as the documents spell them; tests `real_mod_options_oae_*` with stand-in files | S, D |

## Time compression
| Behaviour | Data | OpenSH | Conf. |
|---|---|---|---|
| Per-situation caps, `Maximum` the highest (1024 suggested for weak machines) | `Main.cfg [TIME COMPRESSION]` | data (`profile::time_compression_limit`) | S, D |
| A radio message drops compression to ×16, not ×1; war news no longer resets it | – | **profile** `[COMPRESSION RULES] RadioMessage=16`: a headquarters message of a career patrol drops compression to ×16 (`documentation/simulation/attention.md`); mission messages keep the data's `RadioReport=8` (data first) | S |
| Fog starting or ending cuts compression above ×16 to ×16 (at periscope depth or shallower) | – | **profile** `FogChange=16`, `FogChangeNearSurface=true` (the weather's `FogChanged` event, the attention cap at periscope depth or shallower) | S |
| Shift+N toggles a ×128 minimum so sightings near own bases do not drop compression (add-on: a minimum of 32, 64, 128 or 256, 128 by default; map view only; it overrides the warning-dialog rule below and also keeps aircraft from dropping compression) | `Commands_en.cfg` has no entry for the key (D) | **profile** `MinimumKey=128`, Shift+N the profile's fixed key (`[KEYS] Fixed`, command `Toggle_minimum_compression`): contacts (ships and aircraft) and the dialog do not drop compression below ×128 while at it or above (the map only, since off the map the cap is ×32); the add-on's 32/64/256 choice not offered | S, D |
| Warning dialog: after the first "warship spotted" style dialog (warship, merchant, submarine, ground unit) the following ones no longer drop compression to ×1; compression stays at the situation's cap (`EnemyDetected`, or the hunter-state value); the aircraft dialog always drops to ×1; at most ×128 while a dialog shows; normal again 6 game hours after the first dialog; drops by the watch or the hydrophone unchanged | dialog strings 2673–2677 (all three sets), `Main.cfg` `EnemyDetected=8`, `HunterState=32` (D) | **profile** `DialogLaterCap=128`, `DialogResetHours=6` (`Spotting::dialog_cap`, `documentation/game/hud.md` "Contact dialog"): the first dialog drops to ×1, later ones within 6 h only cap at ×128, aircraft always ×1; OpenSH has no hydrophone or watch drops besides the attention caps | S, D |

## Crew and fatigue
| Behaviour | Data | OpenSH | Conf. |
|---|---|---|---|
| Much slower fatigue (the pack's own fatigue model, adjustable in the launcher) | `Basic.cfg [FATIGUE_COEF]` and rank rows (OAE regular 0.0025, specific 0.005, bad weather 0.01, quarters 0; `../rules/crew.md`) | data | S, D |
| Officers with enough qualifications stop tiring once they hold the German Cross in Gold | – | **profile** `[CREW] FatigueImmune=officers`: officers holding the German Cross no longer tire (`CrewMember::fatigue_immune`); "enough qualifications" by `FatigueImmuneQualified=true`: every qualification his rank allows (no number given: our choice, `Crewman::fully_qualified`); every medal also lowers the fatigue ceiling by the data's `DecreaseFatigueMax` 0.1 (all sets, data) | S |
| Starting officers have four qualifications, can gain up to three each; ratings one | crew rosters | data (rosters) | S |
| The first watch officer goes to the bridge on surfacing (bow quarters first) | – | done (an empty bridge gets a watch on surfacing, `documentation/simulation/crew.md` Crew) | S |

## Air: oxygen model
| Behaviour | Data | OpenSH | Conf. |
|---|---|---|---|
| Oxygen instead of the stock CO2 build-up: 21 % falling submerged; at 17 % the engineer asks for breathing apparatus; renewable air lasts about 5–7 h, then a finite bottled supply (about 30–100 h by boat type, never refilled at sea); surfacing restores 21 % | `Dials.cfg` keeps the type-39 "CO2 level" dial (D) | **profile** `[AIR] OxygenModel=true` (`supplies::AirModel::Oxygen`; 6 h and 50 h at factor 1, `../rules/supplies.md`); the CO2 dial shows the bottles used | S, D |
| Consumption rises with crew, repairs, flooding work and reloading; falls under silent running | – | done (`supplies::atmosphere::breathing`; the amounts are guesses) | S |
| The chief reports the oxygen content as it falls ("Oxygen: 20 Percent" at 20 m under compression is the documents' check), back to normal at 21 %, and asks at the limit whether to surface or use the breathing cartridges | menu strings 4815–4817 (both packs; GWX's limit line says the supply is in use) (D) | done: text reports (`documentation/simulation/supplies.md`); the bottles open on their own | S, D |
| Renewable-air factor 3.5 (was 3.0), bottled factor 1 | – | **profile** `[AIR] RenewableFactor=3.5`, `BottledFactor=1`: 17 % after 21 h, bottles 50 h for the VIIC with 50 men | S |

## Repair and damage
| Behaviour | Data | OpenSH | Conf. |
|---|---|---|---|
| Equipment repairs take 60 times longer (stock 1–3 min even after a direct shell hit; a one-minute repair becomes an hour); flooding and compartment work unchanged; estimates in 1 h steps | – | done: the packs' patch settings file `Val1` = 60 (data) as `Tuning::equipment_repair_factor` on equipment repairs only, over OpenSH's stock pace (the observer, 2026-12-12: 15 s at 10 %, 45 s at 30 %, 1¾ min at 70 %, 2½ min at 95 %, so 15 min / 45 min / 1¾ h / 2½ h here, twice that with realistic repair); the 1 h steps: `[REPAIR] EstimateStep=3600` rounds the page's estimates up to whole hours (`documentation/simulation/damage.md` Damage control) | S |
| Silent running stops repairs, reloading and the bilge pumps | – | done (repairs and pumps; reloads: no) | S |
| Silent running below about 100 m: with the pumps off water seeps in, the boat grows heavier and, when too slow for the planes, sinks very slowly below the ordered depth; rising from great depth takes long (add-on, `oae/stiebler-4c-patch`: the ordered depth on the gauge creeps down with her; described by its author as preliminary, with gauge faults after blowing tanks) | – | **profile** `[REPAIR] SilentSeepageDepth=100`, `SilentSeepageRate=0.0002` (rate a guess), `[DIVING] SilentDepthCreep=true`: the ordered depth follows her down (`documentation/simulation/depth.md`); the add-on's two known gauge faults too: a blow from below the seepage depth leaves the gauge's ordered depth where it was until the next order, and an order a little shallower than a deep one (the document: 190 m after 200 m) is not taken | S |
| Ships ramming the player's boat do 8× pressure-hull damage (the patch's default; the packs' patch settings file (data) sets `Val17` = 16) | the patch settings file `Val17` = 16 | done: `Tuning::boat_collision_factor` from the patch settings file (profile stand-in `[REPAIR] BoatCollisionFactor=16` when the file is missing), on the boat's hull damage in any collision with a ship (`collision.rs`; test `the_collision_factor_scales_the_boats_damage_only`) | D |
| Batteries drain fully and the boat stops (stock kept a residue) | – | done (OpenSH's battery runs down to empty and the boat stops; the stock residue the documents mention is not modelled) | S |
| Diesel overload at the top telegraph step: chance of diesel damage by a half-life table (1 h at 1.0 with healthy diesels; shorter with damaged ones) | the packs' patch settings file (data) `Val9`..`Val16`: chance per second 2e-4 × factor × telegraph^exponent, factor 1 / 4 / 8 and exponent 200 / 20 / 10 for 0 / 1 / 2 damaged diesels, below 1e-6 never | done: `Tuning::diesel_overload` from the data (`damage::overload`; telegraph read as the engine throttle's share of flank; a failed diesel drops to half health, guess; tests `tests/battery.rs`) | S, D |
| Crash dive interrupted keeps control | – | done (no such fault) | S |
| Depth A = 80 m, 2A = 160 m critical; default crash dive to 75 m | unit cfgs (`Depths`) | data | S |
| Abandon ship / surrender: a radio-operator button marks the boat (irreversible), the next status report (surfaced) starts a 10-minute scuttle timer; the player sinks her; afterwards a random part of the crew dies, rescue by another U-boat (chance by hull integrity when the report went out) allows a new career from the loss date, rescue by the Allies ends it; sunk by the enemy after the report: no rescue; radio messages need two hours between them | menu strings 566, 2905, 4809–4810 (present in stock and GWX too, D); the layout keeps a "Report contacts" button (D) | partial: one shared mechanism, `documentation/campaign/careers.md` "Requests and outcomes at sea" (the 2905 button; a U-boat rescue ends the career and writes a new one from the loss date; the two-hour radio spacing not modelled) | S, D |

## Detection and night
| Behaviour | Data | OpenSH | Conf. |
|---|---|---|---|
| Depth-charge disturbance of hydrophone and sonar | tuning file: duration 60 s, effects per charge 3.0 / 0.3 (D) | **data**: duration read from the tuning file (`DisturbanceTime` stand-in in the profile) | S, D |
| Year-of-war factor on enemy sensors | tuning file: 1939–40 1.0, 1941 0.9, 1942 0.8, 1943 0.5, 1944 0.3, 1945 0.1 (D) | **data**: `Tuning::sensor_factors` year table, scaling the effects below on the enemy's sensors (`documentation/simulation/sensor-factors.md`; the form is our reading) | S, D |
| Thermal layers by region (polar, season, tropical), shallow-water and near-surface sensor effects | tuning file | **data**: `Tuning::sensor_factors` (forms our reading, incl. the random spread around a seasonal depth and the interior ambience lowered below a layer: the tuning file's own comments give the attenuation's meaning) | S, D |
| Moon phase and moonlight by weather on night visibility; night light factors; aurora | tuning file, `Sensors.cfg` | partial: the sky's daylight holds the moon's light; the tuning file's full-moon impact, cloudy share and fade elevation act on visual detection (`Tuning::sensor_factors.moonlight`); the night visual fog factors by fog level and moon act at night (`NightFog`); night light factors read for their meaning, no effect under OpenSH's capped light weight; the moon light multiplier on the drawn moonlight and the night fog distances on the watch's and the drawn visibility, one source (`sensors::factors::night_look`, `documentation/simulation/sensor-factors.md`); aurora not drawn | S, D |
| Convoy lane spacing configurable (about 1000 m historical; stock 500 m) | tuning file: the spacing used when the original rearranges a convoy, 1000 m (D) | nothing to act on: OpenSH never rearranges a convoy, which keeps its layer's `Spacing` (`documentation/simulation/convoys.md`) | S, D |
| Minimum water under the keel for a crash dive (periscope depth + 8 m) | tuning file: `Minimum depth under keel crash dive` 4 m with its switch on; its comment: the crash dive levels off at floor − periscope depth − the minimum (D) | done from the data (`Tuning::crash_dive_keel`): levelled off there, refused with "Depth under keel is … meters!" when that is no deeper than periscope depth | S, D |
| The player's hydrophone is useless while the diesels run (snorkel) | – | **profile** `[SENSORS] HydrophoneDeafOnSnorkel=true` | S |
| Officers' range reports rounded (50/100 m to 1 km, 100 m to 2 km, 200 m to 4 km, 500 m to 9 km, 1000 m to 12 km, 2000 m beyond) | – | **profile** `[REPORTS] RangeSteps` (our reading of "50/100 m to 1 km": 50 m to 500 m, then 100 m); applies to the metre ranges OpenSH reports (the sonar echo; the range classes are words) | S |
| Periscope view blurred above 5.0 kn and periscopes lowered above 7.5 kn (GWX: 4.5 and 7.0 kn) | the packs' patch settings file at the data root (data): `Val18` blur speed, `Val19` auto-lower speed | tuning `periscope_blur_speed` (a view flag, `PeriscopeView::blurred`; the game says so in the optic, a real image blur is a follow-up) and `periscope_max_speed` (auto-lower in the periscope state); **data** (`opensh_app::hsie`, read in `load_tuning`); profile stand-ins `[SENSORS] PeriscopeBlurSpeed=5`, `PeriscopeMaxSpeed=7.5` only when the file is missing (`documentation/simulation/sensors.md` Periscopes) | S, D |
| Visibility at night × 0.5 (GWX the same) | the packs' patch settings file (data): `Val2` | tuning `night_visibility`: every visual range × (1 − 0.5 × (1 − daylight)), applied to all observers (whether the setting is the player's or the AI's is not stated); **data** (the patch settings file), profile stand-in `[SENSORS] NightVisibility=0.5` when the file is missing | S, D |
| Radar switched off in high waves comes back on; radar off after loading | – | **profile** `[SENSORS] RadarResumesAfterWaves=true` (swamped from sea state 6, a guess); off after loading: the radar starts off in every scenario | S |
| Bow-on and stern-on aspect lower detection; storms lower sonar and hydrophone | `Sensors.cfg` | done (aspect and wave terms in the sensor model) | S |

## Torpedoes
| Behaviour | Data | OpenSH | Conf. |
|---|---|---|---|
| Failure rates by period (impact / magnetic): to June 1940 20 % / 35 %, to June 1942 10 % / 20 %, then 5 % / 10 % (the pack's patch settings file, supplied by the observer 2026-12-12; the patch's own defaults are 25/15, 10/10, 3/2; rates assume a torpedo set at depth ≥ 0.4 × wind speed) | – | **profile** `[TORPEDOES] FailurePeriods` | S |
| A torpedo set shallower than wind / 4 (m, wind in m/s) fails 98 %; the chance falls linearly to the base rate at 0.4 × wind; a failed torpedo runs at 25 m | – | **profile** `[TORPEDOES] WaveDepthFailure=true` | S |
| Internal reloads stop in a storm unless the boat is below 16 m | – | **profile** `[TORPEDOES] StormReloadWind=15`, `StormReloadDepth=16` | S |
| External reloads: not in a storm, slow speed, no diving, a 4–13 min interruption | menu strings 4819–4824 (the reload and "We must wait %2.0f minutes to dive" lines, with an alarm variant) (D) | **profile** `[TORPEDOES] ExternalReloadSlowOnly=true`, `ExternalReloadSecure=240,780`: surfaced, the boat's own deck-work weather limit, no enemy near, at most Ahead Slow; dives refused while it runs; an alarm (enemy near, crash dive) breaks it off and the deck is secured for 4–13 min (our reading of the interruption) before the boat can dive; the reload lines 4819–4821/4824 are shown by the interface | S, D |
| Pistol change applies to the whole salvo | – | done (one TDC pistol setting) | S |
| Steam torpedo speed settings, FaT/LuT four pattern values | torpedo data | done | S |

## Weather
| Behaviour | Data | OpenSH | Conf. |
|---|---|---|---|
| Random weather at campaign start; no week-long storms or calms; wind at most 15 m/s | campaign files; the packs' patch settings file (data) `Val22`/`Val23`: fog at most 1 weather interval, a storm at most 3 (the patch's defaults 3 / 5) | partial (`opensh_sim::weather`: the limits cut fog and storms, wind at most 15 m/s; the starting weather is random with the profile's `[WEATHER] RandomStart`, at every patrol start: our reading) | S, D |
| Snorkel limits by wind: 0–5 m/s a third of speed, 6–10 slow, 11+ impossible | the packs' patch settings file (data) `Val20`/`Val21`: above 10 m/s at most slow, above 13 m/s impossible (the patch's defaults 7 / 10) | done from the data: `Tuning::snorkel_wind` (above the first, at most Ahead Slow while snorkelling; above the second no snorkel); the documents' "a third of speed" below 6 m/s is not in the file and not modelled | S, D |
| Deck gun only up to 7 m/s of wind and not in rain | boat `.cfg` `StormConditions` (OAE 7-13 m/s by boat) | yes (wind and rain from the boat's `StormConditions`; rain 0.1 stops the gun, the observer, 2026-12-13) | S |

## Campaign economy and renown
| Behaviour | Data | OpenSH | Conf. |
|---|---|---|---|
| No grid-objective rewards, halved rank thresholds, larger medal scores | `Basic.cfg [RENOWN]`, `[PROMOTIONS]`, `medals.cfg` (`../rules/career.md`) | data | D |
| Equipment in three price tiers; prices fall as newer kit appears; boat prices fall by year | `Basic.cfg`, upgrade files | data (career rules read the data) | S |
| Torpedo loadouts by year | `Basic.cfg` default loads | data | S |
| U-tanker resupply (`oae/hsie-patch-v16b1` §12, `oae/oae-edition-manual` "Refuelling"): "Continue mission" alongside a U-tanker gives 1–4 air (G7a) torpedoes, loaded only into the first 4 places of the bow room's internal store, hull repairs (not equipment), fuel up to 30 %; not in heavy fog or wind above 10 m/s; again only after 2 weeks; U-tankers only, not ports. The edition manual also says "press Esc at least 25 km from the tanker" for a plain docking (wording unclear: no docking distance taken from it) | menu strings 4830–4833 (D) | done (`documentation/campaign/living-world.md`, "Resupply"): the weather limits and the four bow places from the documents (`ResupplyRules`, `WeaponsState::restock_tanker`) | S, D |
| Wolfpack (`oae/hsie-patch-v16b1` §16, `oae/oae-edition-manual` "Radio room"): after the player's contact report headquarters orders the player to attack alone when no boats are available, else to shadow and report hourly (at least 55 min between reports); the time to the attack follows the boats' distance; once the pack is there headquarters waits for dark and no fog and orders the attack (messages may come late or be lost); no pack boats in 1939, likely in 1942, from 1943 more often sunk on the way; packs only in the open Atlantic, not near land; missed reports and high wind make the pack miss or come late; radiograms are sent only surfaced | menu strings 4863–4892 (D) | done (`documentation/campaign/living-world.md`, "Orders and wolfpacks", "The packs' other wolfpack rules"): the attack order in the dark without fog, none in 1939, contact reports surfaced and at most every 55 min (**profile** `[REPORTS] ContactReportInterval=55`); late or lost headquarters lines and lost player reports (4836), losses on the way rising from 1943, packs only away from land, storm delays, the contact holder's hourly reports keeping the pack on the convoy (4867–4880, 4892), the pack giving up (4885–4892; the authors file 4889–4892 under the comment "Wolfpack cannot reach operation area due to massive enemy activity" in both packs' `en_menu.txt`, the only cue for 4889 "enemy reinforcements … tomorrow … attack tonight" and 4891 "strong enemy activity"; their triggers, a pack's losses and a pack due after tomorrow, are ours): `PackRules`, numbers ours | S, D |
| Patrol-grid change (radio-operator button, Shift+M): surfaced, over 50 % fuel, at least 24 h in the first grid, once per patrol; answer after about 2 game hours; half the requests are refused; the new grid is drawn from a list of busy grids for one of 16 Atlantic and North Sea areas; reaching it counts as patrolling it | answer strings 2920–2924 in OAE (and GWX; not stock) (D); no Shift+M entry in `Commands_en.cfg` (D) | done as a board request (`documentation/campaign/careers.md` "Requests and outcomes at sea"; the fixed key Shift+M, `documentation/game/hud.md`; the grid from the flotilla's pool, not the busy-grid lists) | S, D |
| Status-report replies graded by the tonnage sunk in the whole patrol so far | menu strings 4838–4842 (categories), 4851–4858 (acknowledgements) (D) | done: `hq::status_reply` (the category line; below 20 000 t a rolled acknowledgement, our choice) | S, D |
| A missing patrol grid after returning to another base or a U-tanker is replaced by a random grid by year, flotilla and boat type (12th: Cape Town or Far East, 29th: Mediterranean, 1945: North Atlantic) | `Flotilla.cfg` theatres `TO<n>` and pools (D) | done, our reading: `FlotillaTable::replacement_grid` draws from the pools of the flotillas of the same theatre, in 1945 of the first flotilla's (North Atlantic); boat type not used | S, D |

## Interface, keys, sound
| Behaviour | Data | OpenSH | Conf. |
|---|---|---|---|
| Widescreen interface, new dials (depth 25/200/260/400 m, rudder, speed), optics 1.5×/6× periscopes and 7× UZO, 1/16° reticles | menu layout, `Cameras.dat` | data (layout and optics read from the data) | S, D |
| New keys (Shift/Ctrl+U UZO, Shift+M grid, Shift/Ctrl+R radar, Shift+H/C/W hydrophone, Ctrl+J decoys, ...) | `Commands_en.cfg`: the UZO keys sit on `Watch_officer` / `Watch_officer_end` with the comments "UZO to bridge" / "UZO from bridge", `UZO_camera` has no key; Enter is `Time_compr_normal`, Ctrl+Enter fires (D) | data, read from the file (`documentation/game/controls.md`): radar, snorkel, decoys, gun orders, Enter = ×1; the UZO, hatch, crew-on-deck, flag and aerial keys by the **profile** `[KEYS] Aliases` (the file comments the first four; the aerial by the documentation's "Shift / Ctrl + V raise/lower antenna"), their effects ours (`documentation/simulation/fittings.md`); the hydrophone keys Shift+S/C/W give the sound man's orders (`opensh::sonar_watch`); Shift+N and Shift+M are the profile's fixed keys `[KEYS] Fixed` (not in the file; its help file `data/Menu/en_help.txt` lists Shift+M "New GRID request", Shift+K "Raise pennants (only works in base)" and Shift/Ctrl+H the "command room hatch"), on the table's `Request_New_grid` and `Toggle_minimum_compression`; the victory pennants not built (the file binds Shift+K to the flak's update target) | S, D |
| Nearly all sounds replaced; music removed | sound folders | data | S |

## Further add-on behaviours (`oae/stiebler-4c-patch`)
The add-on's features have switches in the executable patch's options selector, whose settings
are not in the OAE data set; on in OAE: the ones the OAE manual describes (seepage, patrol-grid
change, Shift+N, abandon ship, listed above). The rest are follow-ups; their state in OAE is
unknown.

| Behaviour | Data | OpenSH | Conf. |
|---|---|---|---|
| "Smoke on the horizon": a spoken and console report when a group of two or more non-Axis ships is first in sight of the surfaced boat in clear or lightly misty weather by day | no such line in the OAE menu text (D) | done: **profile** `[REPORTS] SmokeRange=25000` (our choice), `SmokeGroup=2`; the pack's voice file at the speech folder's root (`WaO_K_` line), our English text; "by day": not at night (the game's sun clock, `EventLog::set_night`) (`documentation/game/event-log.md`) | S, D |
| CAM ships: the catapult fighter is spent after up to five searches (up to 10 game hours) and stays spent until a reload | no catapult merchants or their fighter in the OAE data (D): inert | nothing to do | S, D |
| Shallow-water asdic: the hull area an echo needs grows as the sea gets shallower (over 150 m: 100 m²; over 100 m: 150; over 50 m: 200; shallower: 300); needs the ship-speed rule | the asdic minimum surfaces of the AI sensor library (not checked: OpenSH's sonar reader does not keep them) | no (follow-up) | S |
| Ship speeds (not the player's) fall with the wind speed in storms | – | no (follow-up) | S |
| Aircraft acoustic torpedo from 1 July 1943: an aircraft that would drop charges also drops one; warning, ×1; it searches 10 game minutes; slower boats are hit less; a hit costs 75 % of the boat's hit points | – | **profile** `[AIRCRAFT] HomingTorpedoFrom=19430701`, `HomingTorpedoSearch=600`, `HomingTorpedoHullShare=0.75` (`air::homing`, `documentation/simulation/aircraft.md`): dropped with the first stick of charges, closing slower on slow boats, the warning as an attacking aircraft (×1); no own message line yet | S |
| Weather meter: the noise meter shows visibility instead (five colours from clear to fog under 1000 m, medium fog split at a wind of 9 m/s; always clear below 20 m); the realism switch `NoNoiseMeter` renamed "No visibility report" (string 2325) | the layout's `Stealthmeter` keeps its item with five bitmap children `Fog_None;` … `Fog_Heavy;` (D); menu string 2325 (D) | done: the `Fog_*` levels by the weather's visibility and wind, **profile** `[REPORTS] VisibilityClearBelow=20`, the switch hides it (`documentation/ui/hud/strip.md`) | S, D |
| Towers with both a fixed front radar and a rotating side radar; radar and direction-finder aerials raised and lowered by keys | `Commands_en.cfg`: Shift+R continuous sweep (the toggle's Shift+R commented out), Ctrl+R radar off, Shift+V / Ctrl+V radio operator (D) | **profile** `[SENSORS] FixedFrontRadar=true`: a rotating radar keeps the boat's fixed forward set of its table beside it (`documentation/simulation/sensors.md`); both shown on the tower, placed by the mounts' positions (`documentation/rendering/moving-parts.md`); the keys come from the data once OpenSH reads the command file; aerials raised and lowered: no | S, D |
| Radar warning receivers on the snorkel head | `Basic.cfg` `[EQUIP5]` FuMB 37 sets per boat type from October 1944; their sets in a second sensor file of the library (D) | data: fitted with the snorkel by the table's date (`EquipmentTable::snorkel_receiver`), listening while snorkelling; the sets read from that file under their table names (checked on the real data 2026-12-13, `real_electronics`: all three, 7250 m receivers) | D |

## Not used
- The executable patches' memory option: no gameplay behaviour.

## Data against the documents
- Depth-charge disturbance: the documents give 120 s and a factor 2.75 per charge; the OAE data's
  tuning file has 60 s and 3.0 / 0.3. The data wins.
- Year-of-war factor: the documents' table has 1943 0.4 and 1944 0.2 (their own chart shows 0.5
  / 0.3); the data has 0.5 / 0.3. The data wins.
- Night and sensor tuning (the night-attack document's defaults, `oae/surface-attack-project`, against the OAE tuning file):
  night light factors 2.90 / 2.95 / 1.91 / 1.55 against 1.4 for every weather (the detection
  guide recommends 1.4, as the data has); full-moon impact 0.55 against 0.6; shallow-water effect
  hydrophone 0.5 / sonar 20 up to 40 m against 0 / 8 up to 100 m; thermal-layer offsets 30 / 50 /
  120 m against 30 / 80 / 80 m, amplitudes 320 / 90 / 40 m against 230 / 100 / 40 m, random
  spread 100 / 262 / 180 m against 960 / 250 / 250 m, mean days between moves 5 against 1, wind
  erosion depth 100 m against 200 m, interior sound attenuation 10 % against 40 %, hydrophone
  impact 0.01 / 2.5 / 3.2 against 0.5 / 3.0 / 3.5; crash-dive water under the keel "periscope
  depth + 8 m" against 4 m. The night `ObjectsRelativeZMax` and fog factors agree with the
  detection guide's recommendations. The data wins in every case.
- Binocular magnification: the manual says 7×, the readme 8×; the data's camera library decides
  (`read_optics`).
