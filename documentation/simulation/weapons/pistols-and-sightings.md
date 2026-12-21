# Weapons: pistols, failures and sightings

**Pistols and failures** (`weapons::reliability`). The TDC's pistol setting (`Pistol::Impact` / `Magnetic`,
now `weapons::Pistol`, re-exported as `tdc::Pistol`) goes with every shot
(`Shot::pistol`, `TorpedoRun::pistol`; plain `Command::Fire` takes the TDC's).
- *Magnetic + impact*: from its arming
  distance the pistol feels the nearest surface within 2 m of the torpedo's centre, all round
  (`MAGNETIC_REACH`, the same for every type, set and date): the boxes the torpedo is tested
  against and the sea bed. Its reading is how steep that surface's direction is
  (1 straight overhead) when the vertical part of the unit direction to it is above 0.7
  (`MAGNETIC_STEEP`: within about 45.6° of straight above or below), else 0
  (`run::magnetic_reading`). It fires as soon as the reading falls more than 0.05 below the
  highest it has had on the run (`MAGNETIC_FALL`, a fixed step of the 0..1 reading, not a
  share of the peak; `TorpedoRun::magnetic_peak`): passing within 2 m under a flat bottom it
  fires near the bottom's far side, under a narrow one soon after the keel; one more than 2 m
  under a hull, or passing alongside, never fires. Under a hull: `TorpedoHit` +
  `TorpedoUnderKeel` + `Explosion { strength: impulse }`, **one warhead**: there is no
  under-keel multiplier (`UNDER_KEEL_FACTOR` is gone). What an under-keel burst does more
  than a side hit comes from where it goes off, which the damage model works out (the
  zones and the hull under the keel: `simulation/damage-ships.md`, `simulation/damage.md`).
  Tests `under_keel_explosion_is_one_warhead`,
  `the_magnetic_pistol_reads_steep_surfaces_and_fires_on_a_fall_of_0_05`. At the sea bed a
  `TorpedoPremature` and `Explosion` with no target. A contact still fires the impact part.
  There is no chance of failing to sense; the only random failures are the
  premature (below) and, in OAE, the packs' failure at firing below.
- *Failures* with a mission date (`WeaponsConfig::date`, `YYYYMMDD`; `None` = no dated
  failures). The stock data has the `DudTorpedoes` switch but no rates. The torpedo types
  fall into three groups by the data's `type` (`TorpedoFamily::of_type`: the index of
  `Basic.cfg` `[TORPEDO_TYPEn]`, whose comments name the types, *data*; `TypeGroup`): early (the `T_I` family before 1943-07-01,
  `T_II`), middle (the `T_III` family; the `T_I` family from 1943-07-01) and late (`T_IV`,
  `T_V`, `T_XI`, `T_VII`); that date is the only one. The date is the running date of the
  mission clock when the torpedo enters its tube (only the year and
  month count), not the moment of firing: its pistol, dud chances, magnetic rating,
  arming distance, gyro limit and the packs' failure rate are those of that day,
  including tubes loaded at the start and on a save load. Each loaded tube is stamped at the
  next tick after the torpedo enters it (the start, a finished reload, a move from a store; the
  stamp is saved with the tube, a save without one stamps anew; `flight::stamp_tubes`, `Tube::loaded_on`) with
  `flight::running_date`: the sky clock's UTC date at the present second, or without a sky
  the start date (`WeaponsConfig::date`) plus the whole days run; the fired torpedo carries
  it (`TorpedoRun::dated`). **Dated arming distance** (`TorpedoParams::arming_on`):
  the `T_I` family (types 0, 1, 7) 250 m before 1943-07-01 and 150 m from then; `T_II` 250 m;
  the `T_III` family, `T_XI` and `T_VII` (3, 4, 8, 9, 10) 150 m; `T_IV` 400 m; `T_V` 300 m;
  without a date the class's data. **Dated gyro limit** (`TorpedoParams::gyro_limit_on`,
  `LoadedTube::max_gyro`): 95° before 1941-05-01, 135° from then (without
  a date 135°, *ours*), for every type in every set; it replaces the class's own
  `max_turn_angle` (GWX's 90° has no effect on the run);
  the launch and the TDC's plot clamp the gyro angle to it. With the switch **off** every chance
  is a quarter (`OPTION_OFF_SCALE`, `Reliability::scaled`), except a graze past 90 degrees,
  which always fails. Rolled at launch from
  the seed, the tick and the torpedo (`launch_faults`, `Faults`;
  `reliability::reliability(date, family, propulsion)`):

  | Rate | Early | Middle | Late | Source |
  |---|---|---|---|---|
  | Impact, under 40 degrees off square | 1 % | 1 % | 1 % | |
  | Impact, 40 to 69 degrees | 33 % | 5 % | 1 % | |
  | Impact, 69 to 85 degrees | always | always | 1 % | |
  | Impact, 85 to 90 degrees | always | always | 50 % | |
  | Impact, past 90 degrees (running along or away from the face) | always | always | always | |
  | Magnetic premature: rating | 0.5 | 0.15 | 0.05 | |
  | Magnetic fails to sense | none | none | none | |
  | Depth error, circular runs | none | none | none | |

  The angle off square is taken to the face of the box the torpedo strikes
  (`run::off_square`: the side or the end nearest the contact point; 0 square on, past 90
  degrees when a faster ship's bow overtakes the torpedo); `Reliability::impact_dud`,
  `IMPACT_BANDS`. A magnetic premature is a hazard per second of sea figure × rating ×
  speed (kn) ÷ the speed setting's range (m), so a constant hazard per metre past the
  arming distance, the same at every speed (`Reliability::premature_hazard`, drawn once at
  launch into `Faults::premature_at`): a full run carries about 1.9 × sea figure × rating;
  none in a calm. The sea figure is the modelled sea's mean rise or fall in metres
  (`H_s` / 4 × √(2/π): about 0.6 m at 10 m/s of wind, 1.0 m at 15 m/s), the same figure as
  the escorts' waves term (`launch::sea_figure`, `sensors::detect::wave_figure`; *rule*). It detonates as `TorpedoPremature` + `Explosion` at the torpedo,
  which still damages a ship close by. No torpedo runs deeper than set or in circles
  (nothing was found that makes it, apart from the packs' failure at firing, 25 m);
  the historical G7e depth fault and circular runners are not
  modelled, and `TorpedoCircling` is never sent.
  `WeaponsConfig::dud_chance` adds a flat dud chance on top (tests, mods). A dud on an
  armed pistol that is only a soft graze runs on (the exact speed a *guess*), and so
  does a soft graze of a pistol **not yet armed** (which does not fire in either case): the
  torpedo's speed into the struck face, relative to the target, is below 0.4 m/s
  (`run::SOFT_GRAZE_SPEED`, `run::closing_speed`: at 15-22 m/s within about 1-1.5 degrees of
  parallel). It is put back exactly on the face (no clearance) and
  bounces relative to the struck ship (`run::graze`): its velocity into
  the face, relative to her, comes back out at 0.3× (`GRAZE_BOUNCE`), the motion along the
  face is kept, and its heading follows the new velocity over the ground (the stand-in for
  "along the face"), the pistol stays as it was, and once armed it can strike again and fire
  (the same impact roll against the new angle). A harder dud ends the run (`TorpedoDud`: it
  stops and is gone), so nearly every dud does.
- *The packs' failure at firing* (`Tuning::torpedo`, profile `[TORPEDOES]
  WaveDepthFailure`: on in OAE, off in GWX and stock). Added to the failures above, it replaces nothing and does not depend
  on `DudTorpedoes`: a torpedo fails at firing with its period's rate for the pistol set
  (`FailurePeriods`, read from the packs' patch settings file `Val3`..`Val8`: OAE impact
  20 %, from 15 June 1940 10 %, from 15 June 1942 5 %; magnetic 35 %, 20 %, 10 %; the
  period starts `opensh_app::patch_settings::FAILURE_PERIOD_STARTS` are *reference*, the
  file holds only the rates; the period is the one in force on the firing date, the
  date the torpedo entered its tube without a running date; the dated failures above keep
  the tube-entry date; test `the_failure_period_at_firing_follows_the_firing_date`) when set at
  least 0.4 × wind deep (m, wind in m/s), 98 % when shallower than wind / 4, linear between
  (`TorpedoTuning::launch_failure_chance`), and then runs at 25 m (`wave_depth_fault`).
- *Torpedoes seen by lookouts* (`weapons::wake`): a ship turns away from a torpedo only
  when a lookout sees it: it watches every torpedo closing on it
  faster than 0.1 m/s (`CLOSING_MIN`) at any distance up to the visibility, counted as at
  least 10 m and at most 600 m (`VIS_MIN`, `VIS_MAX`); there is no shortest sighting
  distance and no near-miss distance. The mean time to notice one is 30 s (`NOTICE_TIME`) ×
  (distance ÷ visibility) ÷ daylight × (1 + sea figure) (`notice_rate`, `sea_factor`; the
  sea figure the sea's mean rise or fall in metres where the ship is, the same as the
  escorts' waves term, *rule*: × about 1.6 at 10 m/s of wind, × 2 at 15 m/s; about 15 s at 300 m
  in clear daylight and a calm sea, very long at night), in 0.4 of that time on a ship
  already holding contacts, whose lookouts are alert (hunting, or holding a hostile ship,
  boat or aircraft; `ALERT_TIME` = 0.4, so the rate × 2.5). The light is
  the sky's own sunlight from the mission's light table (`sensors::daylight::night_light`:
  the table's sun term at the sun's elevation for the mission's cloud cover, no ambient
  glow, no moon; star shells, fires and searchlights do not count; an overcast sky whose
  table sun gives nothing even at noon is read as the broken sky, so an overcast day is still
  day, and overcast alone never makes night; without a light table the environment's
  daylight as set by hand), held between `LIGHT_FLOOR` = 0.0001 and 1 (the floor 0.0001 of full daylight, the light capped at 1; at the floor a torpedo at 300 m in 600 m visibility in a calm takes about 150 000 s on average, so on a dark night it is effectively never seen). Only
  the `T_I` family (`TorpedoFamily::visible_track`) is ever seen; every other type, the
  electric ones included, is never seen and never dodged.
  A torpedo closing at its own speed from beyond the visibility is first seen
  where that rate summed over its run reaches the pair's one fixed exponential draw
  (`sight_distance` = vis × exp(−draw × 30 s × (1 + sea figure) × speed ÷ (daylight × share ×
  vis)), *ours*: the closed form of the rule, rounds taken as continuous); at 40 kn in a
  calm sea by day a typical first sighting is about 200 m. A torpedo already seen is seen
  again at once on the following rounds (the pair's fixed draw keeps it seen while it
  closes).
  `wake::sighted_torpedoes(state, ship)` lists the running `T_I` torpedoes a live
  ship (or surfaced boat) sees, with the closest approach, its time, a `threat` flag
  (passes within half the hull length + 30 m) and a `first` flag (seen for the first time
  this tick; a first sighting gives the escorts a contact, "Escorts", Torpedo alarm);
  `wake::dodge_side` is the rudder side away from it. Every AI ship (convoy members and
  hunting escorts too) puts the rudder hard over away from the nearest threatening torpedo
  she sees, at full speed, and holds it until that torpedo has passed (no longer closing
  faster than `CLOSING_MIN`) or stopped (`wake::still_closing`: no new sighting draw, a
  torpedo already seen stays seen; *reference*; `ai.md`, Torpedo evasion). The drive (`TorpedoParams::propulsion` from the
  designation: `G7a` steam, `G7e`/`G7es` electric, `G7ut` turbine) still decides the
  visible surface wake (rendering).

**Open:** decoys and seeker search patterns; torpedo model path is the
whole library `.dat` (`UnitClass::model`), the torpedo's root node name is the class name
suffix; no event for a refused fire order.
