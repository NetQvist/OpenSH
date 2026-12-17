# Sensor factors and realistic sensors

## Sensor factors

Module `sensors::factors` (`src/crates/opensh-sim/src/sensors/factors.rs`): one mechanism for
the data sets' extra sensor effects, `Tuning::sensor_factors` (`SensorFactors`). Stock has
none (`SensorFactors::default()` changes nothing). OAE's values come from its global tuning
file in `data/Cfg/` (*data*; `notes/content/rules/misc.md`, "OAE-only global tuning file"),
read by `opensh::profile::sensor_factors` in `load_tuning`: each group only when the file's
switch for it is on and its keys are there. GWX has no such file (its patch settings file has no
sensor keys besides the night factor, `tuning.md`), so GWX stays as stock here.

The file names each effect and its size (its comments say what each does) but not the
arithmetic; the forms are *our reading*:
an effect `e` at weight `w` (0..1) divides a sensor's range by `1 + e × w` (`impairment`),
and on the enemy's (AI) sensors `w` is scaled by the year's factor (the file's comment: 1 =
"fully impacted by depth charges, thermal layers etc.", 0.1 = "slightly affected"). Weights
fall linearly with depth to the effect's maximum depth (the file's own linear/exponential
blend keys are not read).

| Effect | OAE data | Rule |
|--------|----------|------|
| Year of the war | 1939 1.0, 1940 1.0, 1941 0.9, 1942 0.8, 1943 0.5, 1944 0.3, 1945 0.1 | `year_factor`: the latest year not after the mission clock's year (`SensorState::sky`); scales every effect below on AI listeners. |
| Near the surface | hydrophone 1.5, sonar 0, to 40 m | The enemy hears a boat whose keel is shallower worse ("hiding in the waves"); the boat's own hydrophone hears worse near the surface (the file: it "will also affect the u-boat's hydrophone"; no year factor on the player's). |
| Shallow water | hydrophone 0, sonar 8, to 100 m of sea | The enemy's sonar against a boat over less water (the sea floor's depth under the boat, `SeabedState::depth_at`; deep ocean without a floor source). |
| Thermal layers | polar / season / tropical: hydrophone 0.5 / 3.0 / 3.5, sonar 0.5 / 2.5 / 3.2, amplitude 230 / 100 / 40 m, offset 30 / 80 / 80 m, random spread 960 / 250 / 250 m, k −0.015 / −0.085 / −0.040; regions from 7 200 km (polar) and 3 600 km (season) north or south of the equator, transition 0.1 × the start; a random move every 1 day (mean); wind mixing to 200 m; interior ambience 40 % lower past a layer | The region at the player's latitude (map metres from the mission frame's origin), blended across the transitions (`layer_here`). Layer depth = offset + amplitude × season + spread × (u − ½), never above the offset, at least 200 m × wind / 15 m/s; season (`season_of`) a cosine of the day of the year, 1 at the end of winter (1 March in the north, 1 September in the south), 0 half a year later; u drawn anew every `move_days` (a hash of the seed). Listener and target on opposite sides: weight 1 − e^(k × (depth of the deeper − layer)). Applies to every listener; the year factor on AI ones. The file's comment gives the attenuation's meaning: the interior's ambient sound is lowered when passing a layer; below it the interior ambience bed is lowered by 40 % × the same weight from the boat's depth (`interior_quiet`, `PlayerView::layer_quiet`, the sound's ambience). |
| Moonlight | full-moon impact 0.6, cloudy 0.6 of clear, overcast none, fading below 50°; under the switch "crew visuals correction" | `Moonlight`: the visual model's darkness (1 − daylight) × (1 − 0.6 × moon), moon = illuminated fraction × min(1, elevation / 50°) × sky (`sky_share`: clear 1 below 0.3 cover, cloudy 0.6, overcast 0 from 0.85: *our* limits, each blended over 0.1 of cover so a thickening deck dims the moon smoothly), from the sky clock's last light and its cloud cover (the weather's). Applies to every observer (as `night_visibility`). The sky's own daylight already holds the moon's lux (`sensors-light-weather.md` Daylight); this is the pack's extra. |
| Moon light multiplier | 3.2, outside the switch (the file: "the amount of moonlight and not so much detection"; clear the multiplier, cloudy × the cloudy share, overcast, rain and mist none) | `Moonlight::drawn_light`: the drawn moonlight on the scene (not the disc) × 3.2 × the sky's share above (`rendering/weather.md` Night); no effect on detection. Without the switch the moon keeps only this (impact 0). |
| Night light and fog keys | moon light multiplier 3.2; night light factors 1.4 (clear, cloudy, overcast, rain/mist); night `ObjectsRelativeZMax` full moon 0.35 / 0.30, new moon 0.25 / 0.20 / 0.15 / 0.09, new moon's impact 1.0; night visual fog factors full moon 1.40 / 1.35, new moon 1.2 / 1.0 / 1.0 / 1.2 | Meanings from the file's comments. The night visual fog factors replace `Sensors.cfg`'s visual fog factor at night (higher = shorter detection; 0 = the day's): `NightFog::factor`, under the moonlight's switch, the new-moon value of the fog level here (`fog_level_of`, nearest of the weather's levels) moved towards the full-moon one by the moon's weight (levels 2–3 have no full-moon value), eased in by the darkness (*our reading*); with OAE's `Sim.cfg` fog factor 0.8 the fog weight rises from 0.8 to 0.96–1 at night. The night `ObjectsRelativeZMax` values replace the day's of the sky scene's fog ranges (`EnvSim.FogDistances[]`, OAE 0.8 / 0.45 / 0.25 / 0.05; "higher = more distant fog and a longer detection range"): `NightFogDistance::visibility_scale`, the night's value over the day's at the fog level here (new moon × "Impact new moon" 1.0, moved towards the full moon's by the moon's weight; levels 2–3 the new moon's), eased in by the darkness; the visibility × that factor for the watch (the visual sensors' visibility and the visibility field's) and for the drawn fog alike (*our reading*: the fog ranges are relative to one far distance). A dark clear night: 0.31 (new moon) to 0.44 (full moon) of the day's 20 km; level 3 fog 1.8 × its 2.1 km. Not applied: the night light factors (with `Sensors.cfg`'s visual light factor 5 the light weight is capped at 1 by day already, so they change nothing). |
| Random options | not in the data (the launcher's) | OAE profile `[SENSORS] RandomSonar=0.15`, `RandomThermocline=0.25` (*our choice*; the documents say only that the launcher randomises sonar parameters and the thermocline): per patrol, from its seed, the enemy's hydrophone and sonar ranges × factors in 1 ± 0.15 (`enemy_acoustic_scale`, apart for each) and the layer depth × a factor in 1 ± 0.25 (`thermocline_scale`). |

**One source for the watch and the picture.** `factors::night_look(state)` gives the
moon's weight, the fog level here, the drawn moonlight's multiple and the visibility factor;
the visual sensors use it each update and the snapshot carries it to the game
(`WeatherView::night`), which draws the moonlight (`NightSky::moon_light_scale`) and the fog's
visibility (`sky::view_weather`) from it. Stock and GWX: none (`NightLook::NONE`). Not changed
by it: the watch officer's and the HUD's visibility reports (the weather's own).

The depth-charge disturbance keys (duration 60 s) are read separately
(`Tuning::disturbance_time`, `sensors-periscopes-acoustic.md` Acoustic sensors). Not modelled: the
sound-deflection beyond the weight above. Tests: `sensors::factors::tests` (stock changes
nothing, the year softens shallow water, the layer by season and spread and the interior
below it, the random options per patrol, the moon's sky share and the night fog distance);
`real_profile_tuning` (OAE's values and day fog distances, none in GWX).

## Realistic sensors

The realism switch `RealisticSensors` (`realism::Realism::realistic_sensors`; on in the
`[Normal]`, `[Hard]` and `[Realistic]` presets, *data*). The data names the switch only; the
menus' description (`notes/content/rules/realism.md`: detection with weather and noise
effects) is all there is, so the rule is *our reading*:

| On (default) | Off |
|--------------|-----|
| The full model (`sensors.md`): the player's lookouts and periscope limited by every term of the crew's detection rule ("Sensors", Detection rule); the hydrophone by the sea's noise and the boat's own speed; hydrophone and sonar by the data set's factors above. | The player's own lookouts and periscope keep only the rule's fog and light terms (2.5 (A); the horizon still limits them); the player's hydrophone and sonar ignore the sea and the boat's own speed and the factors above. |

The enemy's sensors are the same either way. Read each tick from `SimState::realism`, so a
changed switch acts at once. Not built: what else the original may tie to it (unobserved).
