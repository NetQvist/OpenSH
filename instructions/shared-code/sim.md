# Shared code: simulation and campaign

Building blocks of `opensh-sim` (layer 2) and `opensh-campaign` (layer 3). Rules and the crate index: `README.md`.

### opensh-sim

| Need | Use | Crate |
|------|-----|-------|
| Orders as text, recording and playing a game back, state hashes (`documentation/game/replays.md`) | `opensh_sim::order_text::{write, read}`; `opensh::replay::{Replay, Recorder, Playback, state_hash, full_hash, run_to_end, ..}`; the thread's `sim_thread::ReplayMode` | `opensh-sim`, `opensh` |
| Whether a death is the player's (the player's torpedo, shell or ram hit it; mission script and career kills alike) | `opensh_sim::credit::PlayerCredit` (`documentation/simulation/mission-script.md`, Credit) | `opensh-sim` |
| The player's boat fit (tower, guns, systems by `Basic.cfg` slot; the year's standard fit) that the career buys and the simulation and sensors read | `opensh_sim::fit::{BoatFit, Slot, GunPos}` (`opensh_campaign::refit` re-exports) | `opensh-sim` |
| Data read for every mission's load, once: a unit class, a submarine's torpedo fit for a year, the set's tables (anti-submarine library, lamps, hazard sizes, library scan) kept across the loads of one catalogue; a boat's assembled geometry model for its readers in a load | `UnitCatalog::{load, submarine_fit, hold_set_tables}`; `data::boat_model` (crate-private, `opensh_assets::shared`; the key: `opensh_assets::shared::file_key`) | `opensh-sim`, `opensh-assets` |
| The boat rules file `Basic.cfg` read and parsed in the simulation (one path, one reader); a torpedo class by name or type index | `opensh_sim::weapons::load::{BASIC_CFG, read_basic, find_torpedo_class}`, `UnitCatalog::torpedo_class` | `opensh-sim` |
| The boats' radar, warning-receiver and decoy sets by name, the `[EQUIP4..6]` purchase tables, fitting a boat from a `BoatFit` (`documentation/simulation/sensors-radar.md`) | `opensh_sim::sensors::library::{ElectronicsLibrary, EquipmentTable, fit_unit, equip, refit}` | `opensh-sim` |
| A boat's conning tower and fitted guns as pictures (dockyard, crew screen) from the towers' `conning_barracks_<i>.cfg`; a class's `[SUBMARINE<t>]` version from its name | `career_desk::{tower_picture_in, gun_pictures, tower_picture_paths}`; `opensh_sim::fit::class_boat` | `opensh-ui`, `opensh-sim` |
| The simulation's random draws: seed, tick, unit and a salt from a named stream (add a `Stream` variant for a new kind of draw, never an inline hex salt) | `rng::{unit_random, Stream, seed_key}` (crate-private) | `opensh-sim` |
| Units near a point or near each other (any pairwise query: sensors, collisions, avoidance; never a loop over every pair): a superset within a radius, then the caller's exact test; ids in id order | `broad::{SweepIndex, IdSet}` (crate-private; rebuilt per tick into a `scratch` buffer); `SimState::set_brute_force_pairs` for comparison tests | `opensh-sim` |
| A per-unit table with one value per other unit (observer × target: tracks, reports): never a dense row over every unit id (ids are never reused) | `broad::SparseRow<T>` (crate-private; `step`, `retain`); used by `sensors::TrackTable` | `opensh-sim` |
| A unit taken out for good (streamed out, landed): free what every system keeps for it; a new system with per-unit lists adds its `release(id)` to `SimState::release_rows` | `SimState::release_units` / `release_unit` (`mission::remove_units` calls it unless `MissionScript::may_return`), `save::load_slice_or_released` (crate-private) | `opensh-sim` |
| How far a unit's sensors reach another (the visual pass's culling bound, the largest acoustic, radar and warning-receiver range); never a hand-built range from the data | `sensors::{ReachLook, Reach}` (crate-private; `ReachLook::new` once per check) | `opensh-sim` |
| Whether a unit runs at full detail, kinematically or in a convoy's group (a system that skips units out of play asks here, never the camera); whether its sensors look | `state.detail.{full, observes, watches, level}` (`documentation/simulation/detail-levels.md`) | `opensh-sim` |
| The contacts a unit holds (its fire-at-will targets): only the targets its tracks are busy with, in id order, never a walk over every unit with `holds` | `state.sensors.held_by(id)` (`documentation/simulation/sensors.md`) | `opensh-sim` |
| The simulation's per-tick buffers, refilled in place (not saved; a cloned state starts empty): a system `mem::take`s its buffers from the state, refills them, puts them back; one struct per system | `scratch::{Scratch, refill, fill_live}` (crate-private, `SimState::scratch`; `ai::AiScratch`, `asw::AswScratch`, ..) | `opensh-sim` |
| The units a per-unit loop visits: every row except the units removed from play (never `0..units.len()` or `ids()` where the body skips the dead anyway); a per-unit buffer filled for those rows only | `SimState::live_ids` (`LiveIds`), `scratch::fill_live` | `opensh-sim` |
| The light where a unit is, and the bright background behind a hull (twilight glow, the moon's glitter path) | `sensors::daylight::place::{sky_at, PlaceSky::backlight_lux}` | `opensh-sim` |
| The weather's clutter on any radar (boat, escort, aircraft) | `sensors::clutter::{at_unit, Clutter::through, Clutter::range_factor}` | `opensh-sim` |
| Resupply a boat: torpedoes into empty reserve places, part or all of the hull damage repaired | `WeaponsState::restock`, `DamageState::repair_hull` (with `supplies::replenish`) | `opensh-sim` |
| How much of a shell gets through a boat's hull (its `AP` against armour × factor, threshold share) | `DamageState::hull_share` (equipment: `equipment::Penetration::share`) | `opensh-sim` |
| A data effect (`AmmoDamageInfo`: shells, mines, depth charges) as a damage-model charge and back, on the set's own torpedo record (never a copied 150) | `damage::EffectScale` (`state.damage.scale`, read with the keel zones) | `opensh-sim` |
| A unit model's `.zon` damage boxes placed in model space; a class's hull `ColisionableObject` property tree; a class's collision hull (boxes, restitution) | `fire::data::placed_boxes`; `damage::equipment::colisionable_object`; `collision::hull::{HullData, HullShape}` (`state.collisions.hulls`) | `opensh-sim` |
| Searchlights burning now (ships' and shore, swept), for the picture | `searchlight::beams` → `CombatView::searchlights` → `opensh_render::SearchBeam` | `opensh-sim`, `opensh`, `opensh-render` |
| A unit's shown pose (position, heading, pitch, roll), its rotation, a model point carried by it | `pose::{UnitPose, pose_rotation, pose_point}` (interpolation between snapshots: `opensh::interp`) | `opensh-sim` |
| What standard orders stand for: hard over, periscope depth (the class's or the default) | `orders::{HARD_RUDDER_DEG, PERISCOPE_DEPTH, periscope_depth}` | `opensh-sim` |
| Whether an officer's order is carried out now (his post, the radio's depth, the equipment fitted); which officer holds a post; the refusal of an order to a missing gun | `opensh_hud::officer_gate::{refusal, Refusal, no_gun, post, officer, at_radio_depth}`; `crew::posts::{post_of, refusal}`, `Crew::at_post`; `Depths::radio_depth`; `messages::post_refusal` | `opensh-hud`, `opensh-sim`, `opensh-gamesound` |
| A headless run's tick cost: every tick's wall time and its slowest system, each system's share | `opensh::session::TickTiming` (`Session::timing`), over `opensh_sim::{StepProbe, step_probed}` | `opensh`, `opensh-sim` |

### opensh-campaign

| Need | Use | Crate |
|------|-----|-------|
| A crew placed from roster entries (a data roster or an imported career's crew file): men aboard up to the complement, start compartments | `opensh_campaign::barracks::Barracks::from_entries` (`new_crew` uses it) | `opensh-campaign` |
| Campaign traffic at a time and place, streaming around the player | `Campaign::load`, `spawns_in`, `Area`, `CampaignTime`, `Streamer`, `SpawnGroup::to_mis_group` | `opensh-campaign` |
| Menu string lines by id with printf-like filling (`%s`, `%d`, `%1.0f`), fallback text | `world::{WorldTexts, fill}` | `opensh-campaign` |
