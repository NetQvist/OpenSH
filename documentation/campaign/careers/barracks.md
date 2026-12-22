# Campaign: careers, the barracks

## Between patrols: the barracks (`barracks`)

- **Barracks** (`barracks`; the page in `ui/screens/career.md`, "Career pages"): the career's men (`Crewman`: name from the data's rosters
  `crew_config_<type>_<tier>.cfg`, grade, experience, patrols, qualifications 0..8, medals,
  compartment, wounded), the recruits and the pending promotions and medals (`Tokens`).
  The start crew (`Barracks::new_crew`) is the boat type's roster of the career's start tier
  (`start_tier_of`: 1939-1940 tier 1, 1941-1942 tier 2, from 1943 tier 3; the Type XXI 1943 and
  before tier 1, 1944 tier 2, 1945 tier 3), the men aboard in roster order up to the group maxima, each in
  his roster entry's start compartment (`RosterEntry::start_compartment`: the tier-1 rosters'
  electric-room men in the bow torpedo room; a stern-torpedo man of a boat without that room in
  the quarters of his roster slot, else not aboard) and the gun
  crews on the bridge's empty places, else in the bow quarters (`start_compartments`; in port,
  also at sea, `simulation/crew.md`). A IIA of 1939 so starts with 4 officers, 6 petty
  officers and 13 sailors, its bow torpedo room manned. The men who can be enlisted: "Recruits" below. Group sizes are `[SUBMARINE<n>]
  NrMin/Max Off/PO/Seamen`; ranks and experience `[CREW_0..8]`; promotions
  `[PROMOTIONS] RenownStep0..3`; crew medals `[MEDALS_CREW]` and the wound badge (`Medal::Wound`,
  string 338: only for a man wounded on the last patrol, else refused with the data's 1760;
  one earned per man so wounded, *ours*). `Career::enlist`
  (price: "Recruits"), `dismiss`, `assign` (the compartment a man starts the next patrol in: the roster entry's
  compartment for the simulation's crew), `qualify` (once per patrol; seamen none, a petty
  officer one only while his list is empty, an officer up to three in all whatever his rank
  (an officer holding three is refused before anything else is asked), each added
  at the end of the list, no repeats, never radioman: `Crewman::max_qualifications`; the recruits' own counts by rank, 1 to 3, are
  `rank_qualifications`; refusals with the data's strings 1772..1776), `promote` (changes only
  the rank: the qualification list is kept as it was, never replaced or cut), `award` (the
  Iron Cross 2nd, 1st, German Cross and Knight's Cross are a ladder, each needing the one
  below; the clasp, the badge and the wound badge once each in any order; the wound badge by
  the last patrol's wounds; the Oak Leaves grades never awarded). The Iron Cross
  first class adds `[MEDALS_CREW] HpStep1stClass` hit points and the front clasp `HpStep` (10 / 5 in
  every set, *data*; which decoration gives which: *reference*) to the man's `Crewman::hp_bonus`; the
  Iron Cross second class multiplies the experience he has by `Experience` (1.25, *data*) once, on
  its award (*reference*; test `medals_in_order_with_their_effects`); the bonus stays his through placement changes,
  patrols and saves, and reaches the patrol crew (`Crewman::roster_entry`: his hit points and
  his ceiling aboard are the rank's `Hp` plus the bonus, `CrewMember::hp_bonus`), where the
  bunks heal him back to it (`simulation/crew.md`, "Wounded"; test
  `medal_hit_points_reach_the_patrol_crew`). A man's figure shows one qualification badge
  (`Qualification::badge`: his compartment's when he holds it, else his first; *ours*). The man's personnel file (`opensh::campaign::desk` `file_bars`, shown by
  `ui/screens/career.md`, "Career pages"; tests `bars_follow_the_rank_and_the_medals`,
  `a_nearly_empty_bar_keeps_a_sliver`, `medals_pick_their_picture`) gives four bars: **morale**
  full for a man with the German Cross or the Knight's Cross, else his rank's `morale_max`;
  **endurance** full (in base nobody is tired); **resilience** his hit points (the rank's plus
  his medals' bonus) over the highest rank's; **experience** toward the next rank's (the highest
  rank's toward its own); a bar not empty never shows under 1.25 % (`BAR_LEAST`). The medals he
  holds show as the file's decoration pictures (the medal strings' order: Iron Cross 2nd, 1st,
  German Cross, the Knight's Cross grades, front clasp, U-boat badge, wound badge; the grades
  of the Knight's Cross show only the one he holds). The bars' mapping and the sliver are
  *ours*.
  After a patrol (`crew_after_patrol`): every man aboard gains experience (one point
  for a patrol ended at "Dock at" (a patrol left at sea pays no point; its ships, aircraft and
  tonnage count), one per ship sunk, the aircraft shot down divided by three and one per
  10 000 t, each rounded down to whole points, tonnage counted only above 10 000 t (one or two
  aircraft give nothing, exactly 10 000 t nothing; `PatrolTally`, `patrol_experience`); the same whole number to every man
  and a patrol, the patrol earns promotions and medals (`Tokens`: the badge by the patrol's
  renown over `RenownStep`, each other medal by the patrol's tonnage over its threshold, rounded
  down, several of one medal in a patrol being normal, at most one per man aboard *ours*), the men who came
  back wounded are marked (`Crewman::wounded_at`, the file's "Was wounded on last patrol"
  1766) and earn a wound badge each, the wounded come back from hospital (`crew_returned`, from the simulation's crew health), the dead
  are struck off and replaced from the recruits. In port every man is rested
  (`opensh/src/campaign/outfit.rs` `career_crew`).
- **Recruits** (`barracks/recruits.rs`, `Barracks::refresh_recruits`): the men in base for a
  stay, drawn with the career's seed when the boat comes in and when the captain buys a boat of
  another type. 4 to 7 officers, 10 to 19 petty officers and 10 to 19 seamen (*reference*), by rank
  (*reference*): the first officer a lieutenant jr. or, about every second time, a lieutenant
  sr., the next two lieutenants jr., the others sub-lieutenants; two petty officers of the
  highest grade, about a quarter of the middle one, the rest of the lowest; about a quarter of
  the seamen one grade up, the rest of the lowest. A man has his rank's `[CREW_<n>] Experience`
  (*data*). His price in renown is that experience, nothing for the lowest rank of each group
  (*reference*; `Crewman::value`: lieutenant jr. 400, lieutenant sr. 500 in every set). When the
  crew lacks more men for the boat's `NrMin*` than the pool has free ones, as many free men are
  added (*ours*), so a captain without renown can always man his boat
  (`Barracks::can_be_manned`); an older save whose recruits cannot gets new ones on load. Each man
  comes from the boat type's rosters, one of his own rank when there is one, named from the rosters' first names
  and surnames recombined, not borne by another man (*ours*); officers hold exactly the
  qualifications their rank gives (1 to 3; never radioman). Tests
  `the_men_in_base_by_group_and_rank`, `a_lost_crew_can_be_replaced_for_nothing`,
  `real_career_start_recruits`.
- **Leaving base** (`Career::crew_can_sail`, *reference*): the patrol starts only with a crew of
  the boat type's `NrMin*` to `NrMax*` men in each group (*data*). Start on the orders page else
  answers with the data's string (417 to 419 not enough officers, petty officers, sailors, then
  420 to 422 too many; `CareerDesk::may_sail`) and the boat stays in base. Tests
  `a_boat_sails_only_with_a_crew_of_her_size`, `start_is_refused_while_the_crew_is_too_small`.
