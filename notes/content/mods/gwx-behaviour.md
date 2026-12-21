# GWX mod pack: behaviour differences from stock that OpenSH must reproduce

| | |
|-|-|
| **Status** | Survey. "Stated" items are documented behaviour; values are checked against the GWX data where the data holds it (the data wins) |
| **Provenance** | Mod-pack documentation (`gwx/gwx3-legacy/manual`, `gwx/gwx3-legacy/changelog`, `gwx/kc-manual`, `gwx/kc-revised-game-manual`, `gwx/kc-gui-guide`), read 2026-12-12 (all fingerprints matching); the mission, ship and aircraft lists and the history chapters were skimmed only. `gwx/mod-enabler` read 2026-12-14 (the optional mods' folder layout). Compared with the GWX data notes (`../rules/career.md`, `../rules/crew.md`, `../rules/realism.md`, `notes/formats/menu-ini/README.md`). Our own words throughout. |
| **Files** | `data/Cfg/Main.cfg`, `Basic.cfg`, `GameplaySettings.cfg`, `Sensors.cfg`, `Commands_*.cfg`, the menu layout, unit and campaign files. The KC edition's executable-patch settings (an options selector and its settings file) and its launcher are **not** part of the data set in `assets/gwx`. |

Columns as in `oae-behaviour.md`: **Data**, **OpenSH** (*data*, *profile*, *done*, *partial*,
*no*), confidence S (stated), I (inferred), D (checked against the data). **Ed.**: L = the GWX 3
documents (`gwx3-legacy`), KC = the later edition's documents (`kc-*`).

**Which edition is our data?** The KC edition (confirmed by the user, 2026-12-12); its
interface is laid out on a 1920x1080 canvas (`notes/formats/menu-ini/README.md`). The GWX 3 manual
(`gwx3-legacy`) is the older document bundled with it: where the two disagree, the KC documents
win (after the data). The KC documents describe a set of executable-patch fixes "enabled" in
that edition (all on except the torpedo failure model); the GWX profile follows them.

## Realism and options
| Behaviour | Ed. | Data | OpenSH | Conf. |
|---|---|---|---|---|
| Optional mods off by default (16 km atmosphere, light harbour traffic, open hatch, damage effects, integrated orders, regional campaigns) | L | layers a user adds | data (`--mod` layers) | S |
| The KC edition's 15 optional mods (names and effects in section 6), enabled with the mod enabler from a `MODS` folder in the game folder, each mod folder holding game-style folders, later enabled wins (gwx/mod-enabler) | KC | none in our data set (no mod folders) | done: profile catalogue `[MOD OPTION LIST]` in `gwx.ini`, the "Mod options" page, layers at the next start (`documentation/game/front-end.md`, "Mod options"); exclusive groups ours | S |
| Presets: `[Hard]` gains realistic sinking time; `[Realistic]` without map-update and noise-meter switches | – | `GameplaySettings.cfg` | data | D |
| The stock hull-integrity percentage not shown (L); a coloured ring grey 90–100 %, yellow 60–89 %, red below (KC), coloured only with the launcher's "Hull Integrity %" text setting on Show (Hide: the ring stays grey; KC recommends Show); no realism switch is tied to it | L, KC | layout: a paper mask with a ring cut out over the hull text (item `0x…0406`, GWX only) (D) | done: with the mask the hull text takes the band's colour, as with Show (`documentation/game/hud.md`) | S, D |
| AI lookouts without "night vision"; detection by speed, size, aspect, range, platform stability, crew rating and light | L | `Sensors.cfg`, unit sensors | done in form (the sensor model has these terms) | S |
| Periscope view blurred above 4.5 kn, periscopes lowered above 7.0 kn, visibility at night × 0.5 | – | the packs' patch settings file at the data root (data): `Val18`, `Val19`, `Val2` | tuning `periscope_blur_speed`, `periscope_max_speed`, `night_visibility`; **data** (the patch settings file, read in `load_tuning`), stand-ins in `gwx.ini` `[SENSORS]` when the file is missing (`documentation/simulation/sensors-periscopes-acoustic.md` Periscopes) | D |

## Time compression
| Behaviour | Ed. | Data | OpenSH | Conf. |
|---|---|---|---|---|
| Per-situation caps | L, KC | `Main.cfg [TIME COMPRESSION]` | data | D |
| Fatigue builds and recovers only at or below the 3D-view cap (×32 by default); none above | L, KC | `Main.cfg 3DRender` | **profile** `[COMPRESSION RULES] FatigueUpTo3DRender=true`: above the data's `3DRender` the game holds fatigue (`CrewState::fatigue_held`) | S, D |
| Fog starting or ending cuts compression above ×16 to ×16; radio messages and the first convoy sighting no longer force ×1; optional Shift+N ×128 minimum | KC | – | **profile** `FogChange=16`, `FogChangeNearSurface=true` (the watch's fog warning: into or out of weather level 3, keel shallower than the type depth + 2 m, `[SENSORS] PackTypeDepth`; `documentation/simulation/attention.md`), `MinimumKey=128` (Shift+N); `RadioMessage=none` (radio messages never force ×1); the first-convoy-sighting rule: `DialogLaterCap=none`, `DialogResetHours=6` (*guess*: the first ship dialog drops to ×1, later ones within 6 h keep compression; aircraft always ×1; `documentation/game/hud.md`) | S |

## Crew and fatigue
| Behaviour | Ed. | Data | OpenSH | Conf. |
|---|---|---|---|---|
| An "8-hour" fatigue model: about one shift change a day instead of about 16 (stock reaches minimum efficiency about 80 minutes after going on duty) | L, KC | `Basic.cfg [FATIGUE_COEF]` | data | S, D |
| Rates per compartment surfaced / submerged: torpedo rooms 0.045 / 0.045, quarters −0.0000003, radio and control room 0.01 / 0.01, bridge 0.01, diesels 0.01 / 0.00075, motors 0.00075 / 0.01, guns 0.05, damage control 0.02 / 0.02 | L, KC | the same values in `[FATIGUE_COEF]` | data | S, D |
| Awards raise resilience; the German Cross in Gold makes a man immune to fatigue; the Knight's Cross raises his compartment's efficiency | KC | – | the game's rule in every set: every holder of the German Cross or the Knight's Cross has fatigue 0 and morale 1.0, whatever his rank; the wound badge lowers the fatigue ceiling by the data's `DecreaseFatigueMax` 0.1 (*Likely*); no profile key, no compartment boost (the "efficiency bonus" is this same rule) | D |
| The idle engine room serves as rest space | L, KC | – | not built: only the quarters rest in every set; GWX's engine rooms merely gain 0.00075 per 10 min in calm surface running (`SpecificFactor`, data) | D |

The stock statement (minimum efficiency after about 80 minutes on duty) bears on OpenSH's guessed
time unit of the fatigue rates (per hour, `documentation/simulation/crew.md` Crew); the unit stays open
(`documentation/open-values.md`).

## Air, battery
| Behaviour | Ed. | Data | OpenSH | Conf. |
|---|---|---|---|---|
| Oxygen model: 21 % falling to 17 % in about 5–7 h submerged, then bottled oxygen (about 30–100 h, never refilled at sea); consumption by crew, repairs, flooding work, reloading, less silent; the CO2 gauge shows the bottled supply; the edition ships the duration factors at 2.0 and 2.5 | KC | `Dials.cfg` names the type-39 dial "O2 level" (`RealVal=1,0`) (D) | **profile** `[AIR] OxygenModel=true`, `RenewableFactor=2`, `BottledFactor=2.5` (`supplies`, per type since 2026-12-18: 17 % after 12.5 h, bottles 110 h for the VIIC with its reference 37 men; `../rules/supplies.md`) | S, D |
| Batteries drain fully and the boat stops | KC | – | done (OpenSH's battery runs down to empty; the stock residue is not modelled) | S |

## Repair and damage
| Behaviour | Ed. | Data | OpenSH | Conf. |
|---|---|---|---|---|
| Diesels damaged by running hard (shipped off) | – | the packs' patch settings file (data) `Val9`..`Val16`: chance per second 2e-4 × factor × telegraph^exponent (1 / 4 / 8, 200 / 20 / 10 by damaged diesels), below 1e-6 never | done: values from the data, on only with the profile's `[DAMAGE] DieselOverload` (the pack ships the rule off; `damage::overload`) | D |
| Equipment repair times × 60; flooding and compartment work unchanged; estimates in 1 h steps | KC | – | done: the packs' patch settings file `Val1` = 60 (data) as `Tuning::equipment_repair_factor` on equipment repairs only, over OpenSH's stock pace; the 1 h steps: `[REPAIR] EstimateStep=3600` rounds the page's estimates up to whole hours (`documentation/simulation/damage-control.md` Damage control) | S |
| Ships ramming the player's boat do 8× hull damage | KC | the patch settings file `Val17` = 8 | done: `Tuning::boat_collision_factor` from the patch settings file (profile stand-in `[REPAIR] BoatCollisionFactor=8` when the file is missing), on the boat's hull damage in any collision with a ship (`collision.rs`) | D |
| Deck-gun hits do about half the damage; only hits at or below the waterline flood | L | zone and gun data | data in part | S |
| Near depth charges move the boat up or down; heavy seas slow the boat | L | – | **profile** `[DIVING] ChargePush=3` (m at full jolt, a guess; `documentation/simulation/damage.md` Jolt): searched 2026-12-14, no number in the GWX data (its patch settings file has no such key), the KC documents or the GWX 3 manual, which says only that a charge below "may throw the boat temporarily to the surface" and one just above may drive her deeper; heavy seas: wave drag | S |
| Player silent running at 2 kt; VIIC snorkel depth 12 m | L | unit cfgs | data | S |

## Detection
| Behaviour | Ed. | Data | OpenSH | Conf. |
|---|---|---|---|---|
| Officers' range reports rounded (as OAE) | KC | – | **profile** `[REPORTS] RangeSteps`, OAE's steps | S |
| Visibility report instead of the stealth meter, hidden below about 13 m (a later version of OAE's weather meter, which hid below 20 m: `gwx/kc-dev-team-and-credits`); the realism switch `NoNoiseMeter` renamed "No visibility report" (string 2325), its help (2355) says it shows surfaced or down to about 13 m and does not change renown | KC | layout: `Stealthmeter` children `Fog_None` … `Fog_Heavy` as texts 5014–5017 (D); menu strings 2325, 2355 (D) | done: **profile** `[REPORTS] VisibilityHiddenBelow=13`; the switch hides it (`documentation/ui/hud/strip.md`) | S, D |
| Radar comes back on after high waves; off after loading | KC | – | **profile** `[SENSORS] RadarResumesAfterWaves=true` | S |
| Radar warning receivers on the snorkel (from October 1944 about 7.5 km; Type XXI from January 1945 about 9.5 km) | L, KC | equipment data: `[EQUIP5]` FuMB 37 from October 1944; the set in the snorkel's equipment file (D) | data: fitted with the snorkel by the table's date (`EquipmentTable::snorkel_receiver`), listening while snorkelling (checked on the real data 2026-12-13, `real_electronics`: the VII's set resolves, 7250 m; the IX and IXD2 sets the table names are in no GWX library file, so those boats get none: a data gap); the Type XXI's January 1945 set: no | S, D |
| Leigh lights on patrol aircraft from the start of the war; aircraft drop depth charges | L | aircraft data | data | S |

## Torpedoes
| Behaviour | Ed. | Data | OpenSH | Conf. |
|---|---|---|---|---|
| Failure model as OAE (wind/4 and 0.4 × wind depths, 98 %, period rates 25/15, 10/10, 3/2 %, failed runs at 25 m), **optional and off by default** | KC | – | profile keys exist, off in `gwx.ini` (commented values for a user override) | S |
| Internal reloads stop in a storm unless below 16 m | KC | – | **data** each boat's own `StormConditions` wind and the patch settings' `Val24` against her own gauge, as OAE | S |
| External reloads barred in bad weather, slow speed, no diving, 4–13 min interruption | KC | menu strings 4819–4824 (D) | **profile** `[TORPEDOES] ExternalReloadSpeedCap=0.25`, `ExternalReloadSecure=270,781`, as OAE (`documentation/simulation/weapons/torpedo-room.md`) | S, D |
| Pistol change applies to the whole salvo | KC | – | done | S |
| Loadouts (Type II 5, IXB 22, external reserves G7a) and availability dates | L | `Basic.cfg`, upgrade data | data | S |
| Torpedo ranges and speeds | L, KC | torpedo data | data (the documents disagree with each other; the data decides) | S |

## Weather
| Behaviour | Ed. | Data | OpenSH | Conf. |
|---|---|---|---|---|
| Snorkelling limited by the wind | – | the packs' patch settings file (data) `Val20`/`Val21` (see `notes/formats/patch-settings.md`) | done from the data: `Tuning::snorkel_wind` (above the first wind at most Ahead Slow while snorkelling, above the second no snorkel) | D |
| Weather changes more often (L); storms and fog cannot persist beyond 5 and 3 periods, the weather timer starts at a random point (KC) | L, KC | the packs' patch settings file (data) `Val22`/`Val23`: fog 3, storm 5 intervals | yes, since 2026-12-18: stock's seasonal intervals with the first one's clock at a random point, a wind walk past 15 m/s folded twice within 72 h of a storm's start, then 3 m/s and light fog, no wind under 3 m/s (**profile** `[WEATHER] RandomFirstChange`, `WindPastMax=Fold`, `LeastWind=3`); `Val22`/`Val23` read but used by no rule (*Likely*) | S, D |
| Computer-controlled ships' and boats' ordered speed cut by the wind: 0.85 from 10 m/s, 0.70 from 14 m/s | – | – | done: **profile** `[WEATHER] WindCutsOrders=true` (`physics::heavy_weather`); that the player's boat is spared: *Likely* | S |

## Renown and campaign
| Behaviour | Ed. | Data | OpenSH | Conf. |
|---|---|---|---|---|
| Renown only for sinking enemy ships and aircraft; penalties for friendly and neutral kills; no patrol-area or return-to-base renown; lower rank thresholds; 20 days in base | L, KC | `Basic.cfg [RENOWN]`, `[PROMOTIONS]` (`../rules/career.md`) | data | S, D |
| Career start 1 August 1939; new flotillas and bases by date | L | `Flotilla.cfg`, campaign files | data | S |
| Longer boat ranges (+25 %, Type II +33 %) | L, KC | unit cfgs | data | S |
| Engine upgrades give no speed | L | upgrade data | data | S |
| Wolfpack contact reports, headquarters replies, patrol-grid change, abandon / surrender, U-tanker resupply, "smoke on the horizon" | KC | menu strings 2919–2925, 2905, 4809, 4838–4850, 4863–4892 (D) | done; "smoke on the horizon" by **profile** `[REPORTS] SmokeInterval` (in place of a first sighting) with the pack's voice file (`documentation/campaign/living-world.md`, `documentation/campaign/careers/requests-at-sea.md` "Requests and outcomes at sea") | S |
| Wolfpack (KC manual 7.13): as OAE's (the same patch), but contact reports "about hourly, minimum interval about 25 minutes"; headquarters orders the attack when dark and no fog; no pack boats in 1939; from 1943 more lost on the way; north and south Atlantic only, not near land; higher wind, more late arrivals | KC | menu strings 4863–4892 (D) | partial, as OAE (`documentation/campaign/living-world.md`, "The packs' other wolfpack rules"; numbers ours): **profile** `[REPORTS] ContactReportInterval=25` | S |
| U-tanker (KC manual 7.9): 1–4 G7a into the first 4 places of the bow room's internal store, some hull repair (not equipment), fuel up to 30 %; not in heavy fog, wind at most 10 m/s; again after 2 weeks; not at ports | KC | menu strings 4830–4833 (D) | done (`documentation/campaign/living-world.md`, "Resupply"): on the end page's Continue mission; the fuel as +0.3 of the tanks' capacity, capped at full (*reference*), not filled up to 30 %; the two weeks counted across patrols | S |
| Air bases send no aircraft in medium fog; the layers' scripted aircraft fly in all weather (KC manual 8.9, the visibility report) | KC | – | done for GWX only: **profile** `[CAMPAIGN WORLD] GroundingFogLevel=2` (`AirPatrols::grounding_fog_level`, `documentation/campaign/air-patrols.md`); stock's file has no fog term | S |

## Interface and keys
| Behaviour | Ed. | Data | OpenSH | Conf. |
|---|---|---|---|---|
| Systems panel, extra dials, attack disc, night lighting | KC | layout | data (layout) | S |
| Keys: Shift+R radar, Ctrl+Enter fires (Enter no longer does), Shift+N, ... | L, KC | `Commands_*.cfg` (en, de, fr) | data, read from the file in the keyboard language (`documentation/game/controls.md`): radar, snorkel, Shift/Ctrl+U UZO, Ctrl+C depth under keel, Ctrl+L the weapons officer's solution, Enter = ×1; Shift+N the profile's fixed key (`[KEYS] Fixed`); the officer keys named by the pack's help file (`data/Menu/en_help.txt`: Shift/Ctrl+D show/hide crew on deck, F raise/lower flag, H open/close interior hatches, V fully raise/lower the rotating D/F antenna, R the FuMo antenna, U the UZO binoculars), mapped by the **profile** `[KEYS] Aliases` (`documentation/simulation/fittings.md`); its file keeps `Request_New_grid` without a key (Shift+M commented out); the profile puts Shift+M on `Request_New_grid` as a fixed key (`[KEYS] Fixed`) | S, D |

## Where the documents disagree
- Periscope magnification: GWX 3 says up to 10×, KC 1.5× and 6×. The data's camera library decides
  (`read_optics`).
- Torpedo ranges (GWX 3 14 / 8 / 5 km for the steam torpedo, KC 12.5 / 7.5 / 5 km): the data
  decides.
- Default boats by flotilla and year: the tables differ; the data (`Flotilla.cfg`) decides.
- Time-compression advice (×64 vs ×256 near patrols): advice only.
