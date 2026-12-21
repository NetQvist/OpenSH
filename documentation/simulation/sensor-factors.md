# Sensor factors and realistic sensors

## Sensor factors

Module `sensors::factors` (`src/crates/opensh-sim/src/sensors/factors.rs`): one mechanism for
the data sets' extra sensor effects, `Tuning::sensor_factors` (`SensorFactors`). Stock has
none (`SensorFactors::default()` changes nothing). OAE's values come from its global tuning
file in `data/Cfg/` (*data*),
read by `opensh::profile::sensor_factors` in `load_tuning`: each group only when the file's
switch for it is on and its keys are there. GWX has no such file (its patch settings file has no
sensor keys besides the night factor, `tuning.md`), so GWX stays as stock here.

The acoustic groups (year, charges, near the surface, shallow water, thermal layers, out of
charges) act on the enemy's (computer-controlled) hydrophones and sonars only, through one
total per sensor kind ("Impairment totals" below); nothing cuts a range. The player's own
hydrophone and sonar get nothing from them (the layer still lowers the interior ambience,
below).

| Effect | OAE data | Rule |
|--------|----------|------|
| Year of the war | 1939 1.0, 1940 1.0, 1941 0.9, 1942 0.8, 1943 0.5, 1944 0.3, 1945 0.1 | `SensorFactors::year_factor`: linear by the hour of the year from this year's value to the next year's (the mission clock, `SensorState::sky`; the last entry holds after the table; 1 without a clock): 1 July 1943 about 0.40. Scales the four environmental terms of the totals. |
| Depth charges | duration 60 s, fading point 0.00, hydrophone 3.0 and sonar 0.3 per charge; the boat's own hydrophone 0.0 per charge (read, never applied) | A ring of 32 detonation end times (`impairment::ImpairmentState`, `CHARGE_RING_SLOTS`, *reference*): each detonation (hedgehog bombs too) takes a free slot or overwrites the one that ends first, ending its duration later. Each live slot adds its per-charge values × min(1, time left ÷ (duration × (1 − fading point))): with OAE's 0 a straight fade from whole to nothing over 60 s. Global, not by distance. |
| Near the surface | hydrophone 1.5, sonar 0, to 40 m | Only while the player's boat is deeper than her surfaced depth and her keel shallower than 40 m: weight 1 − keel ÷ 40; the hydrophone's share × the effect × wind ÷ 15 m/s (none in a calm, whole from 15 m/s; the tunable `sensors.near_surface_max_wind`, *reference*: the data has no such key), the sonar's × its effect (0 in OAE). |
| Shallow water | hydrophone 0, sonar 8, to 100 m of sea; linear share 0.30, exponential factor 0.1 | Only while she is submerged over a floor shallower than 100 m (`SeabedState::depth_at`; deep ocean without a floor source): W = (100 − sea depth) ÷ 100, weight 0.3 × W + 0.7 × W × e^(−water under her keel ÷ (0.1 × 100 m)), × each effect. The exponential's length scales with the maximum depth (*our reading*: both are 100 m in OAE). 50 m of sea with 10 m under her keel: sonar total 3.23 (year 1). |
| Thermal layers | polar / season / tropical: hydrophone 0.5 / 3.0 / 3.5, sonar 0.5 / 2.5 / 3.2, amplitude 230 / 100 / 40 m, offset 30 / 80 / 80 m, random spread 960 / 250 / 250 m, k −0.015 / −0.085 / −0.040; regions from 7 200 km (polar) and 3 600 km (season) north or south of the equator, transition 0.1 × the start; a random move every 1 day (mean); wind mixing to 200 m; interior ambience 40 % lower past a layer | The region at the player's latitude (map metres from the mission frame's origin), blended across the transitions (`layer_here`). Layer depth = offset + amplitude × season + spread × (u − ½), never above the offset, at least 200 m × wind / 15 m/s; season (`season_of`) a cosine of the day of the year, 1 at the end of winter (1 March in the north, 1 September in the south), 0 half a year later; u drawn anew every `move_days` (a hash of the seed); these forms are *our reading*. Only the player boat's own keel below the layer counts: each region effect × (1 − e^(k × depth below the layer)). The file's comment gives the attenuation's meaning: the interior's ambient sound is lowered when passing a layer; below it the interior ambience bed is lowered by 40 % × the same weight from the boat's depth (`interior_quiet`, `PlayerView::layer_quiet`, the sound's ambience). |
| Out of charges | switch on, 60 attempts, 2.0 hours, message id 0 | One simulation-wide count of the escorts' rack and K-gun fire calls (`escorts/attack-and-charges.md`, Out of charges): each call that finds no charge adds 1, each that releases one sets it back to 0. At 60, + 1000 on both totals (after the year factor, `BLIND_TERM`, *reference*) for 2 game hours; then the blinding and the count reset. A message id other than 0 (another mod) sends `SimEventKind::EscortsOutOfCharges { message }` as the blinding starts; OAE's 0 sends nothing and leaves time compression alone. |
| Moonlight | full-moon impact 0.6, cloudy 0.6 of clear, overcast none, fading below 50°; under the switch "crew visuals correction" | `Moonlight`: the visual model's darkness (1 − daylight) × (1 − 0.6 × moon), moon = illuminated fraction × min(1, elevation / 50°) × sky (`sky_share`: clear 1 below 0.3 cover, cloudy 0.6, overcast 0 from 0.85: *our* limits, each blended over 0.1 of cover so a thickening deck dims the moon smoothly), from the sky clock's last light and its cloud cover (the weather's). Applies to every observer (as `night_visibility`). The sky's own daylight already holds the moon's lux (`sensors-light-weather.md` Daylight); this is the pack's extra. |
| Moon light multiplier | 3.2, outside the switch (the file: "the amount of moonlight and not so much detection"; clear the multiplier, cloudy × the cloudy share, overcast, rain and mist none) | `Moonlight::drawn_light`: the drawn moonlight on the scene (not the disc) × 3.2 × the sky's share above (`rendering/weather.md` Night); no effect on detection. Without the switch the moon keeps only this (impact 0). |
| Night light and fog keys | moon light multiplier 3.2; night light factors 1.4 (clear, cloudy, overcast, rain/mist); night `ObjectsRelativeZMax` full moon 0.35 / 0.30, new moon 0.25 / 0.20 / 0.15 / 0.09, new moon's impact 1.0; night visual fog factors full moon 1.40 / 1.35, new moon 1.2 / 1.0 / 1.0 / 1.2 | Meanings from the file's comments. The night visual fog factors replace `Sensors.cfg`'s visual fog factor at night (higher = shorter detection; 0 = the day's): `NightFog::factor`, under the moonlight's switch, the new-moon value of the fog level here (`fog_level_of`, nearest of the weather's levels) moved towards the full-moon one by the moon's weight (levels 2–3 have no full-moon value), eased in by the darkness (*our reading*); with OAE's `Sim.cfg` fog factor 0.8 the fog weight rises from 0.8 to 0.96–1 at night. The night `ObjectsRelativeZMax` values replace the day's of the sky scene's fog ranges (`EnvSim.FogDistances[]`, OAE 0.8 / 0.45 / 0.25 / 0.05; "higher = more distant fog and a longer detection range"): `NightFogDistance::visibility_scale`, the night's value over the day's at the fog level here (new moon × "Impact new moon" 1.0, moved towards the full moon's by the moon's weight; levels 2–3 the new moon's), eased in by the darkness; the visibility × that factor for the watch (the visual sensors' visibility and the visibility field's) and for the drawn fog alike (*our reading*: the fog ranges are relative to one far distance). A dark clear night: 0.31 (new moon) to 0.44 (full moon) of the day's 20 km; level 3 fog 1.8 × its 2.1 km. Not applied: the night light factors (with `Sensors.cfg`'s visual light factor 5 the light weight is capped at 1 by day already, so they change nothing). |
| Random options | not in the data (the launcher's) | OAE profile `[SENSORS] RandomSonar=0.15`, `RandomThermocline=0.25` (*our choice*): per patrol, from its seed, the enemy's hydrophone and sonar ranges × factors in 1 ± 0.15 (`enemy_acoustic_scale`, apart for each) and the layer depth × a factor in 1 ± 0.25 (`thermocline_scale`). |

**One source for the watch and the picture.** `factors::night_look(state)` gives the
moon's weight, the fog level here, the drawn moonlight's multiple and the visibility factor;
the visual sensors use it each update and the snapshot carries it to the game
(`WeatherView::night`), which draws the moonlight (`NightSky::moon_light_scale`) and the fog's
visibility (`sky::view_weather`) from it. Stock and GWX: none (`NightLook::NONE`). Not changed
by it: the watch officer's and the HUD's visibility reports (the weather's own).

## Impairment totals

Module `sensors::impairment` (`src/crates/opensh-sim/src/sensors/impairment.rs`). At the start of
each acoustic update (`acoustic::detection::update`) the ring drops its spent detonations, a
blinding that has run out ends, and `impairment::compute` works out per player boat:

  hydrophone total = 1 + year × (charges + shallow water + near surface + thermal layer) + out of charges

and the sonar total from the sonar values. The result (`Impairment`) is read-only for every
listener's passes: no per-pair work. An enemy listener uses the totals of the boat it listens
for, else the first player boat's (in single play the totals are the world's; with several
player boats each has its own, *our choice*). On the data's own keys
(`AcousticFamily::impaired`, read by `ai_keys`):

| Enemy set | Key | Under total T |
|-----------|-----|---------------|
| Sonar | `Sim.cfg [Sonar] Detection time` | × T: slower to gain |
| Sonar | `Sim.cfg [Sonar] Sensitivity` | ÷ T |
| Sonar | `Sim.cfg [Sonar] Lose time` (the slip of a held contact) | ÷ T: loses sooner |
| Hydrophone | `Sim.cfg [Hydrophone] Noise factor` | × T: the boat is heard as if quieter |

The hydrophone's sensitivity, detection time and lose time stay; a set's own record sensitivity
(`obj_Sensor`) is not touched. Every term degrades the enemy except the sonar sensitivity
division, which lowers the threshold as the detection time rises (built as stated). The decoys'
echoes take the totals of the boat that launched them. The patrol's random sonar factor stays
on the enemy's set health (`enemy_acoustic_scale`). The player's own hydrophone and sonar are
never touched. Stock and GWX carry none of the groups: every total is 1 and nothing changes.
The ring, the count and the blinding live in `AcousticState::impairment` and are saved with it
(a save without them loads empty).

The extra `charge_deafening` (`fidelity.md`) keeps its own 400 m blanket in any set where it is
switched on (`sensors-periscopes-acoustic.md`, Disturbance).

Tests: `sensors::impairment::tests` (the totals from OAE's values: near the surface in a calm and
in 15 m/s wind, shallow water, the layer, six charges at 0, 30 and 60 s and the full ring, 59
empty calls and a release, 60 blinding for 2 hours, the keys under a total, stock at 1);
`sensors::factors::tests` (the year by the hour, the layer by season and spread and the interior
below it, the random options per patrol, the moon's sky share and the night fog distance);
`asw::escort::tests` (the fire calls counted in launcher order, the message's event; an escort
with every launcher empty over the boat blinded under both doctrines);
`hydrophone::the_enemy_impairment_leaves_the_boats_hydrophone_alone` (charges going off all the
while: the boat's own hydrophone hears tick for tick as without the values); `real_profile_tuning`
(OAE's values and day fog distances, none in GWX).

## Realistic sensors

The realism switch `RealisticSensors` (`realism::Realism::realistic_sensors`; on in the
`[Normal]`, `[Hard]` and `[Realistic]` presets, *data*). The data names the switch only; the
menus' description (detection with weather and noise
effects) is all there is, so the rule is *our reading*:

| On (default) | Off |
|--------------|-----|
| The full model (`sensors.md`): the player's lookouts and periscope limited by every term of the crew's detection rule ("Sensors", Detection rule); the hydrophone by the sea's noise and the boat's own speed. | The player's own lookouts and periscope keep only the rule's fog and light terms (the horizon still limits them); the player's hydrophone and sonar ignore the sea and the boat's own speed. |

The enemy's sensors are the same either way. Read each tick from `SimState::realism`, so a
changed switch acts at once. Not built: anything else the switch may tie to (open).
