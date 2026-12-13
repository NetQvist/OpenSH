# Sensor factors and realistic sensors

## Sensor factors

Module `sensors::factors` (`src/crates/opensh-sim/src/sensors/factors.rs`): one mechanism for
the data sets' extra sensor effects, `Tuning::sensor_factors` (`SensorFactors`). Stock has
none (`SensorFactors::default()` changes nothing). OAE's values come from its global tuning
file in `data/Cfg/` (*data*; `notes/content/rules/misc.md`, "OAE-only global tuning file"),
read by `opensh::profile::sensor_factors` in `load_tuning`: each group only when the file's
switch for it is on and its keys are there. GWX has no such file (its `hsie.ini` has no
sensor keys besides the night factor, `tuning.md`), so GWX stays as stock here.

The file names each effect and its size but not the arithmetic; the forms are *our reading*:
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
| Thermal layers | polar / season / tropical: hydrophone 0.5 / 3.0 / 3.5, sonar 0.5 / 2.5 / 3.2, amplitude 230 / 100 / 40 m, offset 30 / 80 / 80 m, k −0.015 / −0.085 / −0.040; regions from 7 200 km (polar) and 3 600 km (season) north or south of the equator, transition 0.1 × the start; a move every 1 day; wind mixing to 200 m | The region at the player's latitude (map metres from the mission frame's origin), blended across the transitions. Layer depth = offset + amplitude × u, u drawn anew every `move_days` (a hash of the seed), at least 200 m × wind / 15 m/s. Listener and target on opposite sides: weight 1 − e^(k × (depth of the deeper − layer)). The random spread keys (960 / 250 / 250 m) and the interior sound attenuation are not read (meaning open). Applies to every listener; the year factor on AI ones. |
| Moonlight | full-moon impact 0.6, cloudy 0.6 of clear, overcast none, fading below 50°; under the switch "crew visuals correction" | `Moonlight`: the visual model's darkness (1 − daylight) × (1 − 0.6 × moon), moon = illuminated fraction × min(1, elevation / 50°) × sky (clear below 0.3 cover, cloudy below 0.85, overcast none: *our* thresholds), from the sky clock's last light. Applies to every observer (as `night_visibility`). The sky's own daylight already holds the moon's lux (`sensors.md` Daylight); this is the pack's extra. The file's light multipliers and night fog keys are not read. |

The depth-charge disturbance keys (duration 60 s) are read separately
(`Tuning::disturbance_time`, `sensors.md` Acoustic sensors). Not modelled: the file's
interior sound attenuation at a layer, the sound-deflection beyond the weight above.
Tests: `sensors::factors::tests` (stock changes nothing, the year softens shallow water).

## Realistic sensors

The realism switch `RealisticSensors` (`realism::Realism::realistic_sensors`; on in the
`[Normal]`, `[Hard]` and `[Realistic]` presets, *data*). The data names the switch only; the
menus' description (`notes/content/rules/realism.md`: detection with weather and noise
effects) is all there is, so the rule is *our reading*:

| On (default) | Off |
|--------------|-----|
| The full model (`sensors.md`): the player's lookouts and periscope limited by fog, rain, spray, waves and crest masking; the hydrophone by the sea's noise and the boat's own speed; hydrophone and sonar by the data set's factors above. | The player's own lookouts and periscope ignore fog, rain, spray, sea state and crest masking (night and the horizon still limit them); the player's hydrophone and sonar ignore the sea and the boat's own speed and the factors above. |

The enemy's sensors are the same either way. Read each tick from `SimState::realism`, so a
changed switch acts at once. Not built: what else the original may tie to it (unobserved).
