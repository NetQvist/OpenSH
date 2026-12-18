# Sensors: radar, warning receivers and decoys

Part of [sensors.md](sensors.md).

## Radar, warning receivers and decoys

Modules `sensors::library` (the sets and the fit), `sensors::radar`, `sensors::warning`,
`sensors::decoy` (`src/crates/opensh-sim/src/sensors/`). Data: `notes/content/units/boat-electronics.md`.
Observed rules: radar and each warning receiver are fits bought for
renown with date windows; a receiver reports only that enemy radar is out there and
roughly whether it grows stronger, no bearing (Metox no more precise than that); Bold draws
escorts on active sonar for a short while, hydrophone listeners not for long, nothing against
a ship right overhead; own radar reports only contacts within its sweep and range and lets
enemy receivers pick the boat up.

**Library and fit.** `ElectronicsLibrary::load(vfs)` reads `data/Library/Sensors.dat`
`SensorData` controllers of `SensorType` 1 (radar) and 4 (warning receiver), named by the
set's root node *(data: the packs put the controller on a child node)*; `MaxRange`,
`PreciseRange`, `Surface`, `SweepPeriod`, `SweepArc` (beam), `ProbInsideArc`, `Revolving`,
the `Bearing` windows (relative, clockwise; merged across north: the fixed forward array
±20°), sensor heights. Decoys: `Sensors.sim` `BoldType1..5` nodes, each an `amun_Bold`
(`life_time` in minutes, 5 / 7.5 / 10 / 12.5 / 15 *(data: matches the menu descriptions'
"3–5 .. 12–15 minutes")*, `surface` 250–350 m², `noise` 0) with a `wpn_BoldsLauncher`
(`bolds_count` 10, `eject_speed` 5 m/s). Names the tables use but `Sensors.dat` lacks are
looked for in the other library files (`resolve_missing`); a set there is also filed under
a wanted name found on its controller's node chain (the packs' FuMB 37 sets hang below
another root: OAE's second sensor file, GWX's snorkel equipment file). Checked on the real
data (`real_electronics`): OAE's three FuMB 37 sets (VII, IX, IXD2) and GWX's VII set
resolve (7250 m, receivers); GWX's table also names IX and IXD2 sets that no GWX library
file holds, so those boats get no snorkel receiver (the data's gap). Enemy radars: `AI_Sensors.dat` radar sets with their `MinSurface`.
`EquipmentTable` reads `Basic.cfg` `[EQUIP4]` (radar), `[EQUIP5]` (receivers), `[EQUIP6]`
(decoys): menu string id, date, per boat type/version the set name. The boat's fit is the
career's `fit::BoatFit` (`SimState::fit`, slots `Radar`, `RadarWarningReceiver`,
`DecoyLauncher`) or, without a career, `BoatFit::year_default` (`[SUBMARINE_AMMO<n>]`
`Radar_<year>0` etc.). `library::equip(vfs, state, date)` (the mission loader, after
`asw::equip`) loads all and fits the player's boats; `library::refit(state)` re-applies a
changed `SimState::fit`; `fit_unit` fits one boat (a radar slot holding a receiver set, GWX's
`FuMO391`, fits the receiver). `fit_with_tower` then adds what comes with the tower and the
snorkel: the snorkel head's receiver (below) and the fixed forward radar beside a rotating
one (below).

| Step | Rule |
|------|------|
| Radar on/off | `Command::Radar(RadarCommand::Power(bool))`; off at the start. Works only surfaced (depth ≤ 0.5 m) with set (slot 6) and aerial (slot 3) health > 0; health = min of the two × the radio crew's efficiency when `Sensors.cfg` `Radar uses crew efficiency` is true *(data: packs true, stock false)*. |
| Sweep | The beam turns clockwise through the set's own covered arcs (its `Bearing` windows) at their total width per `SweepPeriod` (the whole circle for an all-round set: 15 s), skipping each dead arc by jumping from one arc's end to the next arc's start and from the last arc's end back to the first's start (`radar::beam_at`; GEMA: one pass of its 40 degrees per 5 s, then back to the start; twoteam/answers_round5_misc.md B 8.6 (A)). A frame's beam is the arc from the step's start (the beam itself after a jump: nothing in between is crossed) clockwise to the new position, widened ahead (clockwise) by `SweepArc`, never behind (`radar::swept`; no centred window). The holding mode, `RadarCommand::Focus { bearing }`, is not a sector of its own: the beam turns the shorter way to the bearing at the same rate and rests there (a bearing outside the arcs: the nearest arc edge), covering the `SweepArc` arc clockwise from it, looked at every `FOCUS_DWELL` (1 s, *guess*); `Sweep` resumes the sweeping. That the scope's "focus" setting is this mode is A?. |
| Range | max range × `Radar` family `range factor` × (echo / `Surface`)^¼ (≤ 1) × health, capped by the radar horizon 4120 m × (√aerial + √target top); the echo first passes the weather's clutter (next row). Echo: ships length × 0.4 × mast side on (end on by `aspect`), surfaced boats length × 2.5 m, a snorkel 0.5 m², a raised periscope 0.1 m², aircraft 16 m² (`air`). Aerial 6 m *(guess: tower top)*. |
| Weather clutter | **Off** (`Tuning::radar_clutter`, default false; twoteam/behaviour_spec_two_team.md 2.15 (A): no clutter apart from `Sim.cfg [Radar] Waves factor`; `clutter::at_unit` returns none). The model below stays for mods that switch it on. `sensors::clutter` (*ours*: the data's `Radar waves factor` and `Radar fog factor` are 0 in every set, so the range takes nothing from the weather; `open-values.md`): at the set, sea clutter from the sea state where it is (0 at sea state 2, 1 at 6) and rain clutter from the precipitation there (`clutter::at_unit`). The clutter's echo at range r is 10 m² × sea × exp(−(r / R)²), R = 4 km × √(aerial / 10 m), plus the rain's 0.2 / 3 / 8 m² (metre / 10 cm / 3 cm) × rain; a target's echo a counts as a² / (a + clutter), and rain takes 0 / 10 / 30 % off the range by band. A ship's or a surfaced boat's echo barely changes; a periscope (0.1 m²) or a snorkel near the set in a rough sea, or under a 3 cm set in heavy rain, is lost. The boats' own sets are metre sets; escorts' and aircraft's sets (`asw::radar`, `air::radar_sweep`) take their band from `MinSurface` ("Bands") and the clutter where they are (an aircraft's aerial is its height, so its sea clutter reaches far). The radar page shows it as speckle (`opensh::radar_page`: the sea's thick round the centre to its reach, `RadarView::clutter_range`, the rain's over the whole scope). |
| High waves | A surfaced boat's radar is swamped from sea state 6 where it is (`SWAMP_SEA_STATE`, *guess*): it does not work, and in stock it is switched off (ordered on again by hand). With `Tuning::radar_resumes_after_waves` (the packs, profile `[SENSORS] RadarResumesAfterWaves`; mod-pack documentation, `notes/content/mods/oae-behaviour.md`, `gwx-behaviour.md`) it stays on and works again when the sea falls. |
| Detection | A target is checked when the beam crosses its bearing; it is gained with `ProbInsideArc` (0.95) per crossing → `RadarContact` event (once per new track). Tracks are held for max(family `decay` 150 s, 2 periods) after the last echo. Only contacts inside the windows and range: the fixed forward array sees nothing abeam. |
| Fixed forward radar beside a rotating one | With `Tuning::fixed_front_radar` (OAE: its towers carry both, mod-pack documentation; stock off) a boat whose radar revolves also keeps the newest fixed forward set of its `[EQUIP4]` table by the date (not revolving, not all round: GEMA, ±20°) (`RadarState::front_radar`). It shares the radar's switch, health and contacts and sweeps its own window at its own period while the main set sweeps or rests; its echoes join the main set's tracks. Shown on the tower with the main set (`documentation/rendering/moving-parts.md`, "Fitted conning tower"); the packs' radar keys (continuous sweep, radar off) are the interface's. |
| Aerial | `RadarState::aerial(id)`: the beam (relative bearing, clockwise from the bow) of a switched-on set that revolves (`Revolving`), else `None`; the snapshot's `UnitView::radar_aerial` turns the set's aerial on the tower (`documentation/rendering/moving-parts.md`, "Radar aerials"). |
| Ranges | `sensors::sensor_ranges(state, id)` (`UnitView::sensor_ranges`): the data's range of the unit's eye band, hydrophone, active sonar and radar (m; 0 where it has none), for the navigation map's circles round a clicked ship (`game/maps.md`). |
| Emission | A radar on and working radiates (`RadarState::emitting`): enemy receivers hear it as a metre-band set. |
| Receiver | On from the start (`Command::RadarWarning(bool)`). Hears every enemy radar on and in range (ships' `asw` sets, aircraft radars, AI boats' radars) of a band it covers, out to its `MaxRange` × the `Radar Warning` family factor (1) × health (slot 40 × radio crew where the data says so); aerial up only surfaced (snorkel-head sets also snorkelling). A boat with a snorkel also gets the snorkel head's receiver of its `[EQUIP5]` table by the date (`EquipmentTable::snorkel_receiver`: the newest item whose set works on the snorkel, the packs' FuMB 37 from October 1944; stock's tables have none) (`WarningState::snorkel_receiver`); it shares the switch and listens while the boat snorkels when the bought set cannot. Scans every `SweepPeriod`. Reports `RadarSignal` with the number of radars heard, a strength 0..1 (1 − range / reach of the strongest) and its trend since the last report (`New`, `Stronger` past +0.05, `Steady`, `Weaker`; `TREND_STEP` *(guess)*); a new signal at once, a stronger one at most once a minute (`REPORT_INTERVAL` *(guess)*). **No bearing.** Signals drop after the family's decay (30 s). |
| Bands | Enemy sets by their data `MinSurface`: 1.5 → metre waves, 0.3 → 10 cm, 0.03 → 3 cm *(our reading; history agrees: ASV I/II metre, ASV III and Type 271 10 cm)*; `MinSurface` 0 (stock generic set) metre *(guess)*. Receivers by name: Metox and Borkum metre *(data descriptions: Borkum 3–0.75 m; history: Metox ~1.5 m)*, Naxos 10 cm *(description 9–12 cm)*, Tunis 3 cm *(description)* and 10 cm *(guess)*; others (packs' snorkel sets, GWX's) all bands *(guess)*. |
| Decoy launch | `Command::LaunchDecoy`: refused (`DecoyRefused`) when not fitted, none left, surfaced, launcher (slot 42) destroyed, or within 10 s of the last (`RELOAD_TIME` *(guess)*). A decoy leaves the stern at `eject_speed` and stops in 4 s (`STOP_TIME` *(guess)*), keeps the boat's depth, works `life_time` minutes (`DecoyLaunched`, `DecoyExpired`). |
| Decoy lure | In the acoustic update: an escort whose sonar or hydrophone would gain or hold the boat while one of her decoys is in the water and itself within the set's arc and range (sonar: the decoy's `surface` as the echo) may take the decoy for the boat, for the decoy's whole data `life_time` (twoteam/behaviour_spec_two_team.md 2.14 (A): never seen through; no time window, no plotting apart, no overhead exception). Chance per escort and decoy d / (d + b), d = decoy echo (250-350 m2 in the data), b = the boat's echo area (one roll per pair: `fooled`), so a decoy larger than the boat is often preferred; then the fix lands on the decoy (the nearest such decoy). *(Guess: the chance rule; the data's decoy nodes carry only life time, echo surface, noise, count and eject speed.)* |
| Enemy intercept | **Off** (`Tuning::enemy_radar_intercept`, default false; twoteam/behaviour_spec_two_team.md 2.13 (A): nothing in the original detects the boat's radar or radio; `intercept::update` returns at once, so no fixes, no aircraft homing and no "We have been detected" report). The rule below stays for mods that switch it on. `sensors::intercept` (*our choice*: no AI unit carries a warning receiver in any set's data): a hostile AI warship or aircraft notices a boat radar emitting within 1.5 × its set's range (`INTERCEPT_RANGE_FACTOR`; one way against the echo's two) and inside the radar horizon (aerial 6 m, ship listener 10 m, an aircraft its height) for 30 s (`NOTICE_TIME`); then it knows the bearing and a range off by up to ±30 % (`RANGE_ERROR`, drawn per listener and minute) until the data's decay for imprecise sensor contacts after the last emission heard (`Contacts.cfg` `Decay Time For Imprecise Sensor Contacts`, 600 s in every set: the hold of a hydrophone bearing, the same kind of fix; *data*, our use). Escorts take it as a hydrophone-grade fix (`asw::escort::best_fix`, quality 0), patrolling aircraft fly to it (`air::patrol_goal`). Checked once a second; saved with the patrol (a save without the table loads with no intercepts). The first listener to notice a boat that no listener held raises `SimEventKind::RadarIntercepted { boat, by }`; for the player's boat the weapons officer reports "We have been detected, sir!" (`Report::RadarDetected`: string 601, OAE "We may have been detected, sir!", GWX's commented out so the stock text; the data's voice line `We_have_been_detected_sir`), in the log, at most once a minute. Telling the player at all is *our choice* (the data has no intercept report). What the data has and what it lacks: the AI sensor library (`AI_Sensors.dat`) holds only visual, radar, hydrophone and sonar sets (types 0–3, no warning receiver) in every set, and the AI sensor settings (`Sim.cfg`) have no receiver section, so who listens, from how far and how soon stay ours. |
| Saves | `RadarState`, `WarningState`, `DecoyState` persist (`sensors/save.rs`): radar on, working, mode, sweep phase, beam (the fixed forward set's too; a save without them restarts its sweep), tracks (an older save's `clutter` is ignored: the weather gives it); receiver on, signals, strength, trend, last report; launcher rounds and last launch, decoys in the water, the lured pairs, the id counter. The sets come back from the fit. |

The lure sits in the acoustic sensors' fix, which the escorts' hunt reads; the escorts read
the radar intercept beside their other fixes. Views: `PlayerView::radar`, `radar_warning`,
`decoys`; `radar::view`, `warning::view`, `decoy::view`.

Numbers (stock): GEMA sees a merchant 7.5 km ahead, a periscope 1.7 km; Metox hears a metric
escort radar at 4 km and nothing of 10 cm sets; Naxos 10 cm sets at 7.5 km. In the scenario
test (escort pinging at 1.2 km, boat 60 m down launching one decoy and creeping off) the
escort's sonar sat on the decoy in 7 of 8 seeds, its first pattern still landed within
70–110 m of the boat. Tests: `tests/it/electronics.rs` (scenarios), `sensors::clutter` unit tests (small echoes
drown near the set in a rough sea, rain hurts the short waves most), `tests/it/real_electronics.rs`
(group `real_electronics`: sets, fits by boat and date, ranges, the player's fit, all three
sets).
