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
| Moonlight | full-moon impact 0.6, cloudy 0.6 of clear, overcast none, fading below 50°; under the switch "crew visuals correction" | `Moonlight`: the visual model's darkness (1 − daylight) × (1 − 0.6 × moon), moon = illuminated fraction × min(1, elevation / 50°) × sky (`sky_share`: clear 1 below 0.3 cover, cloudy 0.6, overcast 0 from 0.85: *our* limits, each blended over 0.1 of cover so a thickening deck dims the moon smoothly), from the sky clock's last light and its cloud cover (the weather's). Acts on the light on each target as the player's side sees it (`pass::as_seen`, by who looks: `TargetLight::towards`); the enemy's eyes get it only in a set without the night light factor (below), so in OAE the moon reaches them through that factor alone. The sky's own daylight already holds the moon's lux (`sensors-light-weather.md` Daylight); this is the pack's extra. |
| Night light factor | night light factors 1.4 (clear, cloudy, overcast, overcast with rain or mist), threshold −0.25 (the sun's tangent below the horizon), full-moon impact 0.6, cloudy 0.6 of clear, fading below 50°; outside the crew visuals switch; `Sim.cfg [Visual] Light factor` 1.3 by day | `NightLight`, `enemy_light_factor`, once a tick in `pass::light`: the light factor the enemy's (computer-controlled) eyes divide the light on a target by (`detect::ai_strength`: light ÷ factor, at most 1). The rule works in the light's weight, the factor's reciprocal (`light_weight`; the file: a night factor's "higher means less chance of detection", and its worked example lowers the factor under a full moon, 20 with an impact of 0.25 becoming 15). Sun up: `Sim.cfg`'s day value (weight 1 ÷ 1.3). Below the horizon a plain linear ramp in the sun's tangent from the day's weight to the weather's night weight, reached at −0.25 (about 14° down); the night weight is the file's factors' reciprocals blended by the sky's share in each class (`sky_classes`: the cover's classes as the moon's, any rain the fourth by the precipitation, whole from light rain, `rain_share`; *our reading*), OAE 1 ÷ 1.4 in every weather, so in full dark without a moon the enemy's eyes divide by 1.4, a little less sight than the day's 1.3 would give the same light. That weight is divided by 1 − 0.6 × the moon's share (1 if that is 0 or less), i.e. the factor × (1 − 0.6 × share), the share = min(1, b³ × `sensors.moon_albedo` (1, *reference*)) × min(1, moon elevation ÷ 50°) (none below the horizon) × the cloud share (clear 1, cloudy 0.6, overcast and rain none), b the phase's brightness 1 − phase angle ÷ 180° (0 new, 1 full, linear with the phase's position, `phase_brightness`): a half moon gives an eighth of a full moon's share (factor 1.4 × 0.925 ≈ 1.30), a clear full moon high 1.4 × 0.4 = 0.56, so the enemy sees farther under a bright moon, as the pack's guide reports. The northern lights add the night's base weight (before the moon's divisor) × J ÷ (1 − 0.15 × J) after it, J their strength (`northern_lights_share`; Northern lights, below), in the same function and before the same conversion as the moon's term, so the two always act the same way: the aurora, like the moon, lowers the factor and lets the enemy see farther, as the file's comment intends. The weight becomes the eyes' factor at one place (`eye_light_factor`, its reciprocal; no weight: no sight by the light). The sun and moon are the sky clock's last light at the player's place, the cover the sky's, the rain the weather's here; one value for every enemy eye. The player's crew is untouched (its own `Sensors.cfg` keys and the moonlight above). Stock and GWX: none, `Sim.cfg`'s factor all day. |
| Moon light multiplier | 3.2, outside the switch (the file: "the amount of moonlight and not so much detection"; clear the multiplier, cloudy × the cloudy share, overcast, rain and mist none) | `Moonlight::drawn_light`: the drawn moonlight on the scene (not the disc) × 3.2 × the sky's share above (`rendering/weather.md` Night); no effect on detection. Without the switch the moon keeps only this (impact 0). |
| Night light and fog keys | moon light multiplier 3.2; night light factors 1.4 (clear, cloudy, overcast, rain/mist); night `ObjectsRelativeZMax` full moon 0.35 / 0.30, new moon 0.25 / 0.20 / 0.15 / 0.09, new moon's impact 1.0; night visual fog factors full moon 1.40 / 1.35, new moon 1.2 / 1.0 / 1.0 / 1.2 | Meanings from the file's comments. The night visual fog factors replace `Sensors.cfg`'s visual fog factor at night (higher = shorter detection; 0 = the day's): `NightFog::factor`, under the moonlight's switch, the new-moon value of the fog level here (`fog_level_of`, nearest of the weather's levels) moved towards the full-moon one by the moon's weight (levels 2–3 have no full-moon value), eased in by the darkness (*our reading*); with OAE's `Sim.cfg` fog factor 0.8 the fog weight rises from 0.8 to 0.96–1 at night. The night `ObjectsRelativeZMax` values replace the day's of the sky scene's fog ranges (`EnvSim.FogDistances[]`, OAE 0.8 / 0.45 / 0.25 / 0.05; "higher = more distant fog and a longer detection range"): `NightFogDistance::visibility_scale`, the night's value over the day's at the fog level here (new moon × "Impact new moon" 1.0, moved towards the full moon's by the moon's weight; levels 2–3 the new moon's), eased in by the darkness; the visibility × that factor for the player's side (its watch and periscope, `sensors::observer`, with the night-vision cut) and for the drawn fog alike (*our reading*: the fog ranges are relative to one far distance); never for the enemy's eyes, which keep the weather's visibility (the file: "increase the range where the crew will detect ships"; the pack's guide: this block sets the player's and the crew's fog distance, and fog barely moves an escort's sighting). A dark clear night: 0.31 (new moon) to 0.44 (full moon) of the day's 20 km; level 3 fog 1.8 × its 2.1 km. The night light factors act on the enemy's eyes (Night light factor, above). |
| Northern lights | switch on; light multiplier 5, opacity multiplier 0.6; longest interval 12 h, longest duration 2 h; impact 0.15 on the night light factor; threshold −0.25 (the sun's tangent below the horizon); start zone 6 500 000 and end zone 7 000 000 map metres north (about 54° and 58° N) | Module `sensors::aurora` (`NorthernLights`, `aurora::now`): a strength J 0..1, one pure function of the mission's seed, the mission clock, the player's latitude (map metres north of the equator, the mission frame's origin without a player) and the sun's tangent from the sky clock's last light; nothing saved, so a save or replay shows the same aurora. Episodes (`episode_at`): a gap uniform in 0..12 h, then an episode uniform in 0..2 h, again and again from the mission's start (uniform draws under the file's maxima, *ours*: the file gives only the longest of each); the clock starts afresh with a gap every 1 024 mean cycles (`STRETCH_CYCLES`, *ours*: about 300 days with OAE's values, so finding the episode at an instant never walks further), where one gap may run up to twice the longest. J = in an episode × the latitude's share (0 up to the start zone, linear to 1 at the end zone; none in the south) × the darkness's share (0 with the sun on or above the horizon, linear in the tangent to 1 at −0.25, the file's comment). The enemy's night light weight gains base × J ÷ (1 − 0.15 × J), which lowers the factor (more enemy sight, Night light factor, above; J itself if that divisor is 0 or less, *ours*); the drawn aurora is the sky scene's own object at light 5 × J and opacity 0.6 × J (`NightLook::aurora_light`, `aurora_opacity`; `rendering/sky-banks.md`, Northern lights). The light multiplier acts on the picture only (the file: "the amount of Northern lights light only not detection"). Stock and GWX: none. |
| Random options | not in the data (the launcher's) | OAE profile `[SENSORS] RandomSonar=0.15`, `RandomThermocline=0.25` (*our choice*): per patrol, from its seed, the enemy's hydrophone and sonar ranges × factors in 1 ± 0.15 (`enemy_acoustic_scale`, apart for each) and the layer depth × a factor in 1 ± 0.25 (`thermocline_scale`). |

The night groups are read in one place (`SensorFactors::read_night`), which the profile
loader (`opensh::profile::sensor_factors`) calls with the global tuning file's keys; the
loader reads the northern lights beside them under their own switch
(`NorthernLights::from_keys`).

**One source for the watch and the picture.** `factors::night_look(state)` gives the
moon's weight, the fog level here, the drawn moonlight's multiple, the visibility factor and
the aurora object's light and opacity; the visual sensors use it each update and the snapshot
carries it to the game (`WeatherView::night`), which draws the moonlight
(`NightSky::moon_light_scale`), the fog's visibility (`sky::view_weather`) and the aurora
(`Renderer::set_sky_aurora`, each frame from `MissionSky::apply`) from it. Stock and GWX: none (`NightLook::NONE`). Not changed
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
below it, the random options per patrol, the moon's sky share and the night fog distance; the
night light's ramp at tangents 0, −0.125 and −0.25, the eyes' factor as the weight's reciprocal,
its moon share at full, half and new moon and at 25° (a clear full moon 0.56, a half moon 1.4 ×
0.925), the divisor's fallback, the weather classes, its keys outside the switch, the enemy's
factor moving at night while stock and the player's side keep theirs, the night fog distance left
off the enemy's visibility, the northern lights' term at strength 0.5 beside a moon and through
the state at 68° N, lowering the factor);
`sensors::aurora::tests` (the keys under the switch; none south of the start zone or by day,
rising across the zone and through twilight; ten days of episodes and gaps within the maxima,
the same for the same seed and others for another; the share, light and opacity; the
player's latitude and the sun from the state);
`asw::escort::tests` (the fire calls counted in launcher order, the message's event; an escort
with every launcher empty over the boat blinded under both doctrines);
`hydrophone::the_enemy_impairment_leaves_the_boats_hydrophone_alone` (charges going off all the
while: the boat's own hydrophone hears tick for tick as without the values); `real_profile_tuning`
(OAE's values and day fog distances, none in GWX); `real_night_light` (OAE: a destroyer
(`DDBourrasque`, 8 kn from 7 km) sighting a stopped, surfaced boat beam-on at night under a full,
half and new moon, clear and under heavy cloud, three seeds, beside the pack's detection guide,
mod-pack documentation `oae/nsap-detection-guide` (*reference*): full moon clear 4.2–4.6 km, half
2.2–2.3 km, new 1.0–1.3 km, heavy cloud 0.4–1.1 km. Measured: full moon clear 2.06 / 2.24 /
2.50 km, half 1.79 / 1.51 / 1.15 km, new 1.79 / 1.51 / 1.15 km, heavy cloud 1.50 / 1.02 /
1.15 km whatever the moon. Asserted: full ≥ half ≥ new by seed and the full moon's mean at least
1.2 × the new moon's; heavy cloud the same whatever the moon and no farther than a clear new
moon; the runs reach the new moon's and heavy cloud's bands. Not met: the full and half moon's
bands. The moon can lower the factor at most to 1.4 × 0.4 (the file's impact), 2.5 × the
weight; on OAE's night light on the boat (0.046, the light table's ambient alone, the moon no
light source) that moves the first sighting from about 1.5 to 2.3 km, where the guide's 4.4 km
would need about 3 × more; a half moon's cube-law share (an eighth) changes the factor by 7 %,
too little to move a sighting round.)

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
