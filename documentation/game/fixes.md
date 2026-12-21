# Faults OpenSH fixes

Behaviour that would go wrong for the player in a known fault, and the rule OpenSH keeps
instead. Every row holds in every data set and every fidelity setting: a fault is never
offered behind a switch, never as an option and never as a pack setting
(`simulation/fidelity.md`). A pack whose numbers sit close to a fault keeps OpenSH's rule;
how its balance moves is measured, never restored with the fault.

Columns:
- **Fault avoided**: what a player could see go wrong.
- **OpenSH's rule**: the behaviour OpenSH guarantees; the topic file has the detail.
- **Sets**: the data sets the fault and the rule touch (stock, OAE, GWX).
- **Test**: the crate, the test module (`it` is the crate's `tests/it` binary) and the test
  that holds the rule; *real data* marks a real-data test. "No test yet" rows are listed in
  `missing.md`, "Fixes without a test".

A change that fixes a fault, or proves one cannot happen, adds its row here with its test.

## Crew and career

| Fault avoided | OpenSH's rule | Sets | Test |
|---|---|---|---|
| The captain's decorations come far too early, each patrol's renown counted again on every later patrol. | Decorations follow the career's earned renown, each patrol's renown counted once (`campaign/careers/awards-and-office.md`). | stock, OAE, GWX | `opensh-campaign` `awards::decorations_count_each_patrols_renown_once`; `it::real_career::real_career_medals_on_earned_renown` (*real data*) |
| The damage-control team is never hurt by hits in the room it works in. | The team's men share their room's hits like everyone in it (`simulation/crew.md`). | stock, OAE, GWX | `opensh-sim` `crew::roster::damage_control_men_share_their_rooms_hits` |
| A torpedo hit on a target gives the crew no morale. | A hit raises morale by the data's `TorpedoHit`; loading a save makes no morale jump. | stock, OAE, GWX | `opensh-sim` `crew::roster::a_torpedo_hit_raises_morale_by_the_datas_torpedo_hit`; `crew::save::loading_makes_no_morale_jump` |
| A decorated man loses his medals' extra hit points at the patrol's start or in his bunk. | The medals' hit points stay part of a man's ceiling, through the barracks and every bunk watch. | stock, OAE, GWX | `opensh-sim` `crew::roster::medal_hit_points_survive_a_bunk_watch`; `opensh-campaign` `barracks::medal_hit_points_reach_the_patrol_crew` |
| The wounded reach the bunks only by chance at high time compression. | While fatigue is held, every wounded man outside the quarters goes to a free bunk, a quarters with a medic first (`simulation/crew.md`, Wounded). | stock, OAE, GWX | `opensh-sim` `crew::roster::the_wounded_move_to_free_bunks`; `it::crew::the_wounded_go_to_the_bunks_while_fatigue_is_held` |
| Petty officers and officers are never marked as needing rest by their morale. | Each rank group is marked below its own morale limit, and anyone near his fatigue ceiling. | stock, OAE, GWX | `opensh-sim` `crew::view::every_rank_group_is_marked_below_its_morale_limit`, `crew::view::a_man_is_marked_at_nine_tenths_of_his_fatigue_ceiling` |
| On surfacing the bridge stays without its officer. | An empty bridge gets the watch officer back first, then a watch, in every set. | stock, OAE, GWX | `opensh-sim` `crew::model::the_watch_officer_reaches_the_bridge_first_on_surfacing` |
| A career sails on past the war's end, or a dockyard purchase moves the departure past it. | A career whose next patrol would leave on the war's last day or later ends; such a purchase is refused (`campaign/careers/getting-home-and-renown.md`). | stock, OAE, GWX | `opensh-campaign` `career::the_war_ends_careers_from_its_last_day`, `career::a_late_april_purchase_past_the_war_is_refused` |
| Spending renown sets the captain's rank back, a patrol that earns a great deal promotes by one step only, and the top rank is never reached by renown. | The rank goes by the renown earned (or the balance while the unspent starting renown lifts it higher), in the bands of `Basic.cfg` `[PLAYER_RENOWN] RankLevel1..3`: above `RankLevel3` the top rank, which skips the transfer wait. It never falls, and a patrol across several bands promotes straight to the highest one (`campaign/careers/getting-home-and-renown.md`). | stock, OAE, GWX | `opensh-campaign` `career::spending_renown_never_lowers_the_rank`, `career::earned_renown_past_the_third_level_gives_the_top_rank`, `career::a_jump_past_the_third_level_in_one_patrol_gives_the_top_rank`, `office::the_top_rank_reached_by_renown_transfers_at_once`; `it::real_career::real_career_rank_ladder_per_set` (*real data*) |

## Combat and sensors

| Fault avoided | OpenSH's rule | Sets | Test |
|---|---|---|---|
| A searchlight lights everything around it but a cone behind it, not just what its beam points at. | A lamp lights only the units in its forward beam, within its reach, by distance (`simulation/searchlights.md`). | stock, OAE, GWX | `opensh-sim` `sensors::beamlight::a_target_in_the_beam_is_lit_by_distance_and_line_of_sight`, `sensors::beamlight::nothing_off_the_beam_behind_the_lamp_or_beyond_its_reach_is_lit` |
| Escorts never keep one ship back to listen while the others attack. | The listener tactic is part of both escort doctrines; the listener never stalls and leaves her role when the attack is over (`simulation/escorts/hunt-and-plans.md`, Group roles). | stock, OAE, GWX | `opensh-sim` `asw::escort::plan::the_listener_is_picked_about_half_the_time_holds_near_the_contact_and_never_stalls` |
| An escort fires a star shell beside one still burning. | No new round while one burns near the aim point (`simulation/escorts/contacts-and-crews.md`, Star shells). | stock, OAE, GWX | `opensh-sim` `asw::escort::no_star_shell_while_one_burns_within_a_kilometre` |
| Repeated active-sonar pings home in on the exact range. | The ping's range error stays the same size on every ping, however many went before (`simulation/sensors-periscopes-acoustic.md`, Player sonar). | stock, OAE, GWX | `opensh-sim` `it::pings::the_ping_range_error_stays_within_five_percent_and_does_not_shrink`, `it::electronics::the_active_sonar_range_error_stays_within_five_percent_over_fifty_reports` |
| The packs' wolfpack eye is blind to the first targets it meets. | Every unit with the record sees every target within its range, the heaviest fog excepted (`simulation/sensors.md`, Detection rule). | OAE, GWX | `opensh-sim` `it::sensors::the_wolfpack_eye_sees_for_certain_within_its_far_range`; `sensors::pack_eye::certain_within_the_far_range_nothing_beyond_or_in_the_heaviest_fog` |
| Mines lie deeper than the mission's depth band, and mines below the sea floor stay harmless. | Mines lie inside the band the mission states; a mine laid below the floor is lifted onto it (`simulation/hazards.md`). | stock, OAE, GWX | `opensh-sim` `hazards::field::a_field_set_30_to_15_m_lays_every_mine_between_15_and_30_m`, `hazards::field::a_mine_below_the_floor_is_lifted_onto_it` |
| Exploding cargo ignores the data's strength for its kind. | A cargo blast is as strong as the set's multiplier for its cargo (`simulation/fires.md`). | stock, OAE, GWX | `opensh-sim` `fire::ignite::a_cargo_blast_is_as_strong_as_the_sets_multiplier_for_its_cargo`, `fire::data::reads_the_cargo_force_multipliers_or_keeps_the_fallbacks` |
| Other boats wreck their own diesels running hard. | The diesel overload rule rolls only for the player's boat, running ahead surfaced (`simulation/orders-and-power.md`). | OAE, GWX | `opensh-sim` `damage::overload::the_overload_never_rolls_for_an_ai_boat`, `damage::overload::the_overload_never_rolls_astern` |
| In a storm every boat's reload stops or goes on by the player's depth. | Each boat's reload is held by its own depth and its own storm limit (`simulation/weapons/torpedo-room.md`). | OAE, GWX | `opensh-sim` `it::weapons::a_storm_holds_the_reload_near_the_surface_by_the_boats_own_limit`, `it::tuning::storm_stops_reloads_near_the_surface` |
| Rigged for silent running deep, the depth gauge locks: shallower orders are refused, or the order is held after blowing ballast. | Every depth order is taken as usual during the creep, a shallower one too; an emergency blow sets the gauge to the surface (`simulation/depth/trim-snorkel-and-crash-dive.md`). | OAE | `opensh-sim` `it::tuning::silent_creep_takes_a_shallower_order`, `it::tuning::silent_creep_blow_sets_the_gauge` |
| An escort damages or sinks itself with its own charges. | Charges are set and thrown clear of the ship that drops them, and of her side (`simulation/escorts/attack-and-charges.md`). | stock, OAE, GWX | `opensh-sim` `asw::escort::own_charges_are_set_and_thrown_clear_of_the_ship`; `it::real_asw_kill` group (*real data*) |
| A sensor's bearing window written across north (say 340 to 20) covers the wrong side of the boat or nothing. | A window whose maximum is below its minimum runs the short way across north; a window with equal ends covers nothing and is logged. Limits written either side of the bow never run across north: a minimum above the maximum is logged and read from 0 (`simulation/sensors-radar.md`). | stock, OAE, GWX (no set's data has one: mods) | `opensh-sim` `sensors::library::a_window_written_across_north_runs_the_short_way`, `sensors::library::one_window_across_north_equals_its_two_halves`, `sensors::library::an_empty_window_is_logged_and_covers_nothing`, `sensors::acoustic::config::bow_arcs_never_run_across_north` |

## World and campaign

| Fault avoided | OpenSH's rule | Sets | Test |
|---|---|---|---|
| A ship with land between her and her waypoint stops or shuttles ahead and astern for good. | Ships round headlands and back out of inlets; a waypoint they cannot reach is given up (`simulation/ai.md`). | stock, OAE, GWX | `opensh-sim` `it::avoid::coast_a_ship_rounds_a_peninsula_to_her_waypoint`, `it::avoid::coast_a_waypoint_past_closed_water_is_given_up_after_the_timer`; `ai::coast_rule_gives_up_a_waypoint_she_comes_no_nearer` |
| Radio contact reports count sunk ships and report a group already sunk. | Reports count the living ships only; a group with every ship sunk is not reported (`campaign/living-world.md`). | stock, OAE, GWX | `opensh-campaign` `world::reports::reports_count_only_the_living_ships` |
| A new patrol grid is lost at high compression or a month's end, granted more than once, or lost on load. | One request a patrol; every answer comes at or after its due hour, none lost; the granted grid is saved (`campaign/careers/requests-at-sea.md`). | OAE, GWX | `opensh-campaign` `career::requests::every_answer_comes_at_the_second_full_hour_and_is_never_lost`, `career::requests::the_checks_run_in_order_and_only_a_passing_request_is_spent`, `career::requests::a_granted_grid_is_saved_and_restored` |
| A wolfpack episode never ends in endless daylight or fog, and most new episodes are called off at once. | The fiftieth report places the pack even by day; an episode's first report takes no gap penalty (`campaign/living-world.md`). | OAE, GWX | `opensh-campaign` `world::pack_episode::the_fiftieth_report_places_the_pack_by_day`, `world::pack_episode::an_episodes_first_report_a_day_after_the_last_takes_no_gap_penalty` |
| A convoy whose leading escort is sunk stops, scatters or loses its way. | The lead passes to another escort; the formation keeps its route, stations and speed. | stock, OAE, GWX | `opensh-sim` `it::convoy::the_convoy_sails_on_when_its_leading_escort_is_sunk` |
| Removing a traffic group (sunk or streamed out) makes the next group of its layer skip a waypoint or a step. | Every group's place and route step depend on its template, the time and the seed alone; removing one never moves another (`campaign/layers.md`, Streaming). | stock, OAE, GWX | `opensh-campaign` `stream::removing_a_group_mid_route_moves_the_next_on_its_route_not_a_step` |
| A crippled ship beside the boat vanishes with her convoy and comes back intact. | A ship the player holds stays in play; a ship leaving and coming back keeps her hull damage and flooding. | stock, OAE, GWX | `opensh-campaign` `stream::a_crippled_ship_beside_the_boat_stays_while_her_convoy_leaves`, `world::save::a_damaged_ship_keeps_hull_and_flooding_over_a_despawn` |
| After a load a ship struck by another U-boat's torpedo sinks as nobody's kill, or as the player's. | The AI boats' torpedoes running, the ships they struck and each boat's last shot are saved with the world; after a load the sinking is still the firing boat's kill (`campaign/other-boats-attacking.md`). | stock, OAE, GWX | `opensh` `campaign::world::persist::a_torpedo_running_at_the_save_still_credits_its_boat`, `campaign::world::persist::what_the_restored_simulation_lacks_is_dropped`; `it::real_campaign::real_campaign_ai_torpedo_credit_survives_a_load` (*real data*) |
| An AI U-boat's torpedo from a tube whose door was shut is never followed: its hit and sinking are nobody's kill, and the boat fires again before her interval is up. | A shot that waits for its door counts as the boat's shot from the order on, and its torpedo is followed from its launch (`campaign/other-boats-attacking.md`). | stock, OAE, GWX | `opensh` `campaign::world::combat::an_ai_shot_from_a_shut_tube_is_followed_from_its_launch`; `it::real_campaign::real_campaign_ai_torpedo_credit_survives_a_load` (*real data*) |

## Mission logic

| Fault avoided | OpenSH's rule | Sets | Test |
|---|---|---|---|
| A timed event whose time falls on a later day fires at once, or never when midnight passes. | Time triggers count minutes from the script's start, whatever the clock reads: one due at or after midnight fires on its tick, not one earlier (`simulation/mission-script.md`). | stock, OAE, GWX | `opensh-sim` `it::mission_script::time_triggers_count_from_the_scripts_start`, `it::mission_faults::a_time_trigger_past_midnight_fires_at_its_minute_on_the_next_day`, `it::mission_faults::a_mission_started_just_before_midnight_keeps_its_timers`; `it::real_missions::real_missions_day_crossing_time_trigger` (*real data*) |
| An event naming a trigger that does not exist fires anyway, at once when every name is unknown, and the fault list grows every step. | The event never runs, whatever its other triggers do; the name is reported once, at load (`simulation/mission-script.md`). | stock, OAE, GWX | `opensh-sim` `it::mission_script::dangling_triggers_are_reported_and_harmless`, `it::mission_faults::an_event_naming_only_unknown_triggers_never_runs`, `it::mission_faults::an_event_naming_a_known_and_an_unknown_trigger_never_runs`, `it::mission_faults::the_report_of_unknown_trigger_names_does_not_grow_while_the_mission_runs` |
| Radio messages held while the boat cannot listen come in one per step once she can. | Every held message, mission or headquarters, is received at the first moment she can listen, all together (`simulation/mission-script.md`; `campaign/careers/flotilla-and-grids.md`). | stock, OAE, GWX | `opensh-sim` `it::mission_faults::held_messages_are_all_received_on_the_first_tick_the_boat_can_listen`; `opensh-campaign` `radio::held_messages_arrive_together_when_the_boat_can_listen` |
| A generated battle is placed in shallow water. | The shallow check covers a square centred on the battle's spot (`campaign/generated.md`). | stock, OAE, GWX | `opensh-campaign` `generated::the_shallow_check_is_a_20_km_square_centred_on_the_spot` |

## Presentation and sound

| Fault avoided | OpenSH's rule | Sets | Test |
|---|---|---|---|
| A lookout ignores a contact dead ahead and turns the long way across north. | A contact at bearing 0 is looked at; turns take the short way across north (`rendering/animation-crew.md`). | stock, OAE, GWX | `opensh-assets` `crew::a_contact_at_bearing_0_is_looked_at`, `crew::a_turn_from_350_to_10_goes_across_north` |
| Animations with step keys stay frozen. | Step tracks hold each key until the next (`rendering/animation.md`). | stock, OAE, GWX | `opensh-assets` `anim::linear_step_and_bezier_join_the_keys` |
| A room's flooding effects follow its damage instead of its water. | Flood cues follow the water in the compartment (`rendering/interiors.md`). | stock, OAE, GWX | `opensh-present` `room_effects::flood_cue_follows_the_water_not_the_damage` |
| Ramming and running aground never shake the interior. | A collision or a hard grounding jolts the rooms and the crew, at most once per repeat limit. | stock, OAE, GWX | `opensh-present` `room_effects::collisions_and_groundings_jolt_once_per_repeat_limit`; `opensh` `world::crew::cues::collisions_and_hard_groundings_jolt_at_most_once_per_repeat` |
| The report after a substituted smoke or torpedo line is never said. | The next report is said as itself, voice included (`game/event-log.md`). | OAE, GWX | `opensh-gamesound` `events::the_report_after_a_substituted_one_is_said_normally` |
| The packs' flags jump to another part of their picture after a long time at sea. | A flag whose mesh covers its whole picture stays as drawn however long the game runs (`rendering/texture-animation.md`). | OAE, GWX | `opensh-assets` `texanim::uvs_on_one_tile_step_and_a_whole_picture_stays_still`; `it::real_texanim::real_texanim_flags_stay_still` (*real data*) |
| A destroyed snorkel stays standing. | A destroyed snorkel drops and is hidden like the other masts (`simulation/depth/snorkel-mast.md`). | stock, OAE, GWX | `opensh-sim` `sensors::periscope::snorkel_damage_slows_the_mast_and_a_destroyed_one_drops_and_hides`; `opensh` `world::masts::the_snorkel_swings_up_with_its_level_and_hides_when_destroyed` |
| The dive alarm rings for a crash dive that is not carried out. | A crash dive ordered at or below crash depth is ignored and rings no bell (`game/sound.md`). | stock, OAE, GWX | `opensh-gamesound` `sound_map::an_ignored_crash_dive_rings_no_bell`; `opensh-sim` `physics::orders::a_crash_dive_at_or_below_crash_depth_is_ignored` |

## Interface

| Fault avoided | OpenSH's rule | Sets | Test |
|---|---|---|---|
| The external camera shows units the crew has never seen. | It steps through the player's boat and the contacts the crew holds only. | stock, OAE, GWX | `opensh` `view::the_external_camera_steps_through_the_boat_and_held_contacts_only` |

## Data reading

| Fault avoided | OpenSH's rule | Sets | Test |
|---|---|---|---|
| A flag padded with blanks before its comment reads false: crew efficiency scales no sensor, the packs' keels never roll their critical break, a padded room category is not found. | Values are read as written, blanks trimmed (`simulation/sensors-periscopes-acoustic.md`). | stock, OAE, GWX | `opensh-sim` `it::real_sensor_flags::real_sensor_flags_read_as_written`, `it::real_damage_control::real_damage_control_padded_zone_flags_read_as_written` (*real data*); `damage::keel::padded_flags_read_as_written`, `damage::flotation::padded_flags_and_categories_read_as_written` |
| A very long settings line ends the file silently. | A settings line of any length is read whole. | stock, OAE, GWX | No test yet |
| Pictures stored with 16 bits a pixel turn invisible. | 16-bit pictures decode opaque. | stock, OAE, GWX | `opensh-formats` `tga::sixteen_bit_pictures_are_opaque` |
| An OAE aircraft loses its gun block over a size two bytes too large. | A total just past its chunk is bounded by the chunk with a diagnostic; a larger overrun is refused. | OAE | `opensh-formats` `controllers::tree::a_total_two_bytes_past_its_chunk_is_bounded_by_the_chunk`, `controllers::tree::a_larger_overrun_or_a_record_past_the_chunk_is_refused` |
| The packs' effect launchers fire from the wrong place. | A launcher whose direction holds its position launches at its owner's origin along the forward axis. | OAE, GWX | `opensh-fxdata` `data_effects::a_nested_direction_launches_at_the_origin_along_the_forward_axis` |
| A damaged or huge picture header takes all memory or crashes the game. | Damaged files never panic; oversized run-length headers are refused. | stock, OAE, GWX | `opensh-formats` `robust_tests::damaged_input_never_panics`, `robust_tests::huge_run_length_headers_are_refused` |
| An imported career brings absurd kill counts, torpedoes in the wrong places, a pack's state as a crew man, or a career past the war's end (`campaign/career-import.md`). | Counts are clamped and reported; stale aft-tube places are dropped and the bow reserve refilled; a pack career's first crew record is no man; a career in port after the war ends as war over. | stock, OAE, GWX | `opensh-campaign` `import::kill_counts_near_two_billion_are_clamped_and_reported`, `import::stale_aft_tube_places_are_dropped_and_the_bow_reserve_refilled`, `import::a_pack_careers_crew_record_1_is_no_man`, `import::a_career_in_port_after_the_war_ends_as_war_over` |

## Saves and robustness

| Fault avoided | OpenSH's rule | Sets | Test |
|---|---|---|---|
| Loading an older save deletes the later ones, even when the load then fails. | The load comes first; a refused load keeps every save on disk (`game/saving.md`). | stock, OAE, GWX | `opensh` `saves::a_refused_load_after_the_discard_question_leaves_the_later_saves`; `opensh-ui` `screens::saves::deleting_removes_the_later_saves_and_loading_keeps_them_for_the_game` |
| A save cut short by a full disk or a crash leaves a half-written file. | Saves are written whole or not at all (`saves.md`). | stock, OAE, GWX | `opensh-save` `tests::atomic_write_replaces_and_reads_back` |
| A damaged save hangs the load or loads half. | A truncated or altered save is refused with a reason. | stock, OAE, GWX | `opensh` `saves::truncated_and_bit_flipped_saves_are_refused_with_a_reason`; `opensh-save` `tests::other_kinds_profiles_and_damage_are_refused`; `opensh-campaign` `save::bad_saves_are_refused` |
| A save made before a mod changed under the same folder name loads into lists of another length (compartments, zones, mounts, storage slots) and fails later. | Each save records every data root's fingerprint; such a save loads only when every unit's data-sized lists still fit, else it is refused with a report naming the layer, the unit, the list and both lengths; every restore checks those lengths first (`saves.md`, Restoring). | stock, OAE, GWX | `opensh-sim` `save::a_unit_with_one_compartment_fewer_than_the_data_is_refused_by_name`, `save::a_ship_class_changed_under_its_name_is_refused_and_released_units_are_left_out`; `opensh` `saves::a_save_names_the_data_roots_changed_since_it_was_made`; `it::real_saves::real_saves_after_a_layer_changed_under_its_name` (*real data*) |
| Sunk ships come back after a load. | Ships gone from play stay gone; a wreck at rest loads as saved. | stock, OAE, GWX | `opensh-sim` `save::a_released_unit_saves_smaller_and_loads_back`, `save::a_wreck_released_at_rest_saves_and_loads_back` |
| After a load, ships near the boat forget their orders: no waypoints, lookouts, zig-zag or hunt. | Every helmsman's route and alert and every hunting escort's state are saved; a loaded game runs on as saved (`saves.md`). | stock, OAE, GWX | `opensh-sim` `ai::save::ai_state_round_trips`, `asw::escort::save::hunting_escort_round_trips`; `it::real_save::real_save_escort_scenario_resumes_identically` (*real data*) |
| Shore batteries and searchlights fall silent after a load. | Land sites and their lights are saved with their state. | stock, OAE, GWX | `opensh-sim` `land::save::land_round_trip`, `searchlight::save::searchlights_round_trip` |
| A ship that sinks after a load is not credited to the player. | The units the player hit are saved with the career patrol (`saves.md`). | stock, OAE, GWX | No test yet |
| The weather jumps on a load. | The weather, the change under way and its timer are saved and run on as before. | stock, OAE, GWX | `opensh-sim` `weather::saved_weather_resumes`, `save::restored_state_equals_the_saved_one_and_runs_on_identically` |
| The sun and the date are wrong after a load. | The sky clock and the light by place are saved; a loaded game runs on at the saved hour. | stock, OAE, GWX | `opensh-sim` `sensors::daylight::save::the_light_by_place_round_trips_mid_update`, `debug::debug_weather_and_clock_reach_the_snapshot_and_survive_a_save` |
| A crew report still waiting to be said is lost when the game is saved and loaded. | Every waiting report of every officer is kept in the patrol save with its priority, timeout and age and said after the load in the same order; one being said at the save is said again from its start (`audio/crew-speech.md`). | stock, OAE, GWX | `opensh-audio` `speaker::waiting_reports_survive_a_snapshot_with_their_order_and_ages`, `speaker::the_utterance_being_said_at_a_save_is_said_again_from_its_start`; `opensh` `saves::waiting_crew_reports_round_trip_through_a_patrol_save` |
| A fight ends differently at high time compression or a different frame rate. | The simulation runs one fixed tick; compression and frame time never reach it, so the same game ends in the same state at every compression, saved and loaded on the way or not; the data sets' fatigue hold above `3DRender` is the one rule that follows compression (`game/threads.md`, "Time compression"). | stock, OAE, GWX | `opensh` `sim_thread::outcomes_do_not_depend_on_compression_or_frame_rate`, `sim_thread::real_threads_outcomes_do_not_depend_on_compression` (*real data*) |
| A crash leaves no trace and loses the patrol. | A crash writes a report and an emergency save (`game/diagnostics.md`). | stock, OAE, GWX | `opensh` `crash::a_synthetic_panic_gives_the_report_text`, `crash::the_emergency_save_goes_through_the_simulation_thread` |
| A graphics error ends the game. | Graphics errors are logged and counted, never a panic (`rendering/gpu.md`). | stock, OAE, GWX | `opensh-render` `context::uncaptured_errors_are_logged_then_counted_never_a_panic` |
| More flotillas, aces, ships sunk or longer names than a fixed table holds overflow it. | Career and crew lists have no fixed length. | stock, OAE, GWX | No test yet |
| A route looping back on itself hangs the game. | A looping route is fast-forwarded by whole laps. | stock, OAE, GWX | `opensh-campaign` `route::endless_cycle_is_fast_forwarded` |

## Multiplayer

| Fault avoided | OpenSH's rule | Sets | Test |
|---|---|---|---|
| A bad length word or garbage from a peer hangs or crashes the game. | Frames over the limit are refused; bad bytes never panic. | stock, OAE, GWX | `opensh-net` `codec::frames_round_trip_and_refuse_over_limit`, `codec::bad_bytes_never_panic`, `codec::trailing_and_unknown_are_errors` |
| A silent or departed peer leaves the others waiting for ever. | A silent client times out; kicks, leaves and a closing host end cleanly. | stock, OAE, GWX | `opensh-net` `host::silent_client_times_out`; `session::kick_and_leave_and_close` |
| A peer's orders act on another player's boat. | Orders are checked against the sender's boat. | stock, OAE, GWX | `opensh` `net_game::lockstep::orders_are_checked_against_the_senders_boat` |
| Peers play with different settings and drift apart. | The lobby carries every setting that changes outcomes (`game/multiplayer.md`). | stock, OAE, GWX | `opensh-net` `codec::the_lobby_carries_every_outcome_changing_setting` |

## OpenSH's own options

OpenSH's own extras and the packs' optional rules are switches, not fixes. Every one, its
kind and its default is in `simulation/fidelity.md`; the escort doctrines (Faithful and
Hard) are there too.
