# Campaign: air patrols

## Air patrols

Module `air` (`AirCover`, `AirPatrols`). The campaign's aircraft come from its air bases through
the air sessions that `data/Cfg/AirStrike.cfg` describes (`notes/content/rules/sim.md`); the
layers' own air groups (RND/SCR category 1, mods only) are streamed like sea groups.

| Part | Rule |
|------|------|
| Air bases | Every layer unit of `Type` 406 (`LargeAirBaseGB` ...; land layer), with its `CrewRating` as the base rating (Poor..Elite) and its entry/exit window (*data*). Side on the date from `DefSide.cfg`. |
| Squadrons | The base class's unit cfg `[AirGroup N]` lists (`StartDate`..`EndDate`, `Squadron<k>Class`, `Squadron<k>No`; *data*). The aircraft classes give the radius of action and the anti-submarine loadout (`opensh_sim::air`). |
| Sessions | Every `Logic Steps Between Air Sessions` × 90 s (stock 15 min, OAE 150 min, GWX 30 min; *data*). Each live enemy base rolls once: chance = coverage × strike probability × night × base rating × close-to-base (*data*: the file's algorithm). Coverage = 1 − distance / radius of its best anti-submarine type that reaches the boat, close-to-base = 1 − distance / `Maximum Aircraft Range` (both *guesses*: the formulas are not in the data). Night = the sun more than 6° under the horizon at the boat (OpenSH choice). |
| Probability | `Default Air Strike Probability` (stock 10 %) plus increases on radio messages (`radio_message_sent`), on detection (`player_detected`) and for the friendly side on contact reports (`contact_report_sent`), falling back by `Atenuation Factor` per session (*data*). |
| Launch | One aircraft of a type that reaches the boat, chosen by squadron size, with a search point inside the 10 km detection area around the boat (*data*: the file's 10 km). `AirLaunch::to_mis_group()` gives a `MisGroup`: the aircraft at the base at 300 m heading for the search point (one waypoint; then the sim's expanding-square search, attack, and the flight home on fuel) and the base itself (`Type` 406: not spawned; the sim adds it to `air.bases` once, the aircraft's home). |

Not modelled: more aircraft for a large target (step 3.4 of the file), friendly strikes on
reported ships, weather.

### Carriers

Carriers in the tactical bubble are air bases (*data*: the ships of `UnitType` 8, escort
carrier, and 9, carrier, whose cfg has `[AirGroup N]` lists, read from `data/Sea` into
`AirCover::carriers`; stock: the Bogue and Casablanca escort carriers and Illustrious; the
packs more, with GWX's CAM ship). `AirPatrols::update_with_carriers(&cover, t, boat,
player_side, &carriers)` takes the carriers afloat (`CarrierAtSea`: the sim's unit, class,
side, present place; crew rating the default medium, *our choice*) as more bases in every
session: the same chance formula and launch from where she is now, keys from
`CARRIER_KEY` up. Their launches carry `AirLaunch::carrier`; `to_mis_group` then leaves
out the land base unit, and the game makes the carrier the aircraft's home
(`opensh_sim::air::AirState::set_carrier`: the base follows her while she is afloat and the
aircraft lands on her within the landing radius, `simulation/aircraft.md`). Test
`a_carrier_at_sea_launches_and_is_the_aircraft_home` (unit) and the sim's
`a_carriers_aircraft_follows_her_and_lands_on_her`.

API for the game:
1. `AirCover::load(&vfs, &campaign)` once (bases, squadrons, types, settings).
2. `AirPatrols::new(seed)`; every few game minutes `update(&cover, t, boat_position,
   player_side)` returns the `AirLaunch`es of the sessions since the last call (deterministic
   for the seed).
3. For each launch `opensh_sim::mission::spawn_group(state, vfs, catalog,
   &launch.to_mis_group(), launch.at.date_code())`. The aircraft lands at its base by itself
   (`AircraftLanded`, removed by the sim); the game removes aircraft that fly beyond its
   streaming radius with `remove_units` like sea groups.
4. Call `radio_message_sent`, `player_detected`, `contact_report_sent` on those events.

Numbers (`tests/it/real_campaign.rs`, `real_campaign_air_biscay_1943`, a boat at 46 N 8 W, 24 h, seed 1):

| | stock | OAE | GWX |
|-|-:|-:|-:|
| Air bases (alive on the date / Allied) | 31 (28 / 21) | 117 (83 / 57) | 190 (126 / 95) |
| Aircraft types named by squadrons | 12 | 28 | 59 |
| Sessions | every 15 min, 10 %, night × 0.5 | every 150 min, 30 %, night × 0.3 | every 30 min, 35 %, night × 0.2 |
| Allied bases with an anti-submarine type that reaches the boat | 7 (851..1544 km; Sunderland, Liberator, Wellington, Catalina) | 3 (1243..1569 km; 2 Catalinas, 2 Wellingtons each) | several (the first launch came from 595 km) |
| Patrols launched in 24 h | 6 (2 at night) | 0 | 11 (0 at night; Wellington, Liberator, Catalina, Mosquito) |
| The layers' own air groups within 500 km in the day | 0 | 34 | 18 |
| First patrol flown in the sim | Sunderland, 851 km out: over the boat after 3.0 h, attacks, the boat is lost; lands at its base after 6.1 h | - | Wellington, 595 km out: over the boat after 2.0 h, attacks, the boat survives; lands after 4.2 h |

History (`notes/history/aircraft.md`): from 13 April 1943 about 75 long-range radar aircraft
patrolled the bay (Operation Derange), and patrols went on June to September 1943; boats
crossed submerged by day and surfaced at night in some reports
(`uboat-crew-and-patrols.md`). Six to eleven aircraft a day sent at one boat plus the mods'
own air groups is in that range. Stock has no air base nearer than 851 km (the coastal bases in Cornwall
are about 550 km away), and OAE's bases near the bay hold only two
aircraft each and its 150 min sessions with the 1500 km close-to-base term give nearly
nothing: in OAE the bay's air cover comes from its layers' own air groups.
