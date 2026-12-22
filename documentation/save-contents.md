# What a patrol save holds

The members of a patrol save (`saves.md`, "Patrol saves"): the simulation's, each
subsystem's table in the `subsystems!` list, then the parts the game, a campaign or career
patrol and the window add. How the save is restored: `saves.md`, "Restoring".

**What the simulation members hold** (the list in `subsystems!`; each type's
`#[serde(skip)]` fields are those it leaves to the rebuild):

| Member | Holds |
|---------|-------|
| `physics` | per unit: helm, rudder, throttle, battery, ballast and trim, compressed air, snorkel, wave motion (with the ticks to its next sample); the player's pending crew orders |
| `supplies` | per unit: fuel, CO2, oxygen and bottled oxygen, the diesel flags |
| `sea`, `seabed` | the sea model's keys and state (rebuilt if it changed); the floor samples and grounding |
| `avoid`, `ram`, `collisions` | collision avoidance, ramming runs, contacts in progress (between hulls, and of hulls with quays and piers: touching, exempt, tested last tick; the quays' walls are rebuilt from the data) |
| `weapons`, `tdc` | torpedoes in the tubes and in the reload racks, reloads part-way, torpedoes running, the TDC's inputs, lock and solution |
| `sensors`, `crew` | environment, sky clock and the light by place of its last update, every observer's visual, hydrophone and sonar tracks, each enemy sonar's last look at the player boats (the pings heard between its rounds), masts and snorkel masts (missing in older saves: stowed), radar, warning receiver, decoys and the enemy's radar intercepts, the enemy impairment's charge ring, out-of-charges count and blinding (`AcousticState::impairment`; missing in older saves: empty), each player boat's last hydrophone-block cause tick (missing in older saves: none), the gun flashes still fading on their ships and boats (`SensorState::gun_flash`; missing in older saves: none); every man's fatigue, morale, health, post and the watch; whether fatigue is held (`crew.fatigue_held`; missing in older saves: not held) |
| `weather` | the weather now, the change under way, its timer and the forced changes still to come (the weather does not jump on reload) |
| `ai`, `convoy`, `air`, `fire`, `mission` | helmsmen's routes and alerts, convoys and their stations, aircraft and falling stores, the air bases and the date of the latest fit (a patrol adds them as groups stream in), fires and burning oil, the mission script's triggers, objectives and dormant groups |
| `damage`, `guns`, `asw` | hull and equipment damage, repairs part-way, flooding (with which boat compartments stand above the sea, read by the first tick's hits and repairs); guns, reloads and shells; escorts' hunts (with their plans and night sweeps), depth charges in the water, the units hostile to neutrals and until when |
| `land` | the land defence sites near the boat (batteries, flak, searchlights; their guns' next round, target, rounds and hits) and their shells in flight; a site out of play keeps only its inline values (no guns, empty name, class and model; a save that kept them whole is freed on load) |
| `searchlights` | every ship's and shore searchlight (observer, mount node) and the contact it lights since when |
| `hazards` | minefields and nets, the mines set off, the boats held in a net, survivors in the water and the ships that put them out (the measured models are rebuilt) |

An `Option` that is a whole subsystem (the weather, the mission script) is `null` when
there is none.

The game adds `map` (the maps' marks, rulers, circles, protractor and speed tools and
the plotted course) and `campaign` (a campaign patrol's streaming: the groups present
and their units, the next update; under `world` the living world: the air sessions'
probability and last session, the launches waiting for take-off and where the friendly
bases search after the player's contact report (`friendly_target`), the CAM ships already
launched (`cam_spent`; missing in older saves: none), the aircraft in play, the contact reports' slots, the orders
and their packs with the packs' reserve list (`orders.reserve`: the boats still waiting off
the map; a load takes it as saved, so a pack's boats never wait again; missing in older
saves: the list made when the world is rebuilt, less the boats a saved pack took), the
resupply state with the last U-tanker supply, the other boats'
attacks (`attacks`: their kills, the ships gone by group, each boat's last attack and count),
the port docked at, the pack boats brought into play, its message log and counts, the AI
boats' torpedoes running (`ai_torpedoes`: torpedo, boat, last position), the ships they
struck (`struck`: ship, boat), each AI boat's last shot (`last_shots`) and the AI shots
waiting for their tube's door (`waiting_shots`: boat, tube; the simulation saves the
waiting shot, so its torpedo is still followed after the load),
`campaign/living-world.md` "The living world"; missing in older saves: none). At the first
tick after a load a saved AI torpedo whose torpedo the restored simulation does not hold
(no such unit, not a torpedo, or released) is dropped with a log line, as is a struck pair
whose ship or boat it does not hold; a torpedo still running hits and credits its boat as
it would have without the load.

A **career patrol** adds `career` (the career run: the career file's name, never a
path, found again in the careers folder; the language of the headquarters messages; the
next check, the ships already counted, the units the player hit (`credit_hit`, `credit_weapon`), the men's health and the boat's damaged equipment (`damaged`, data slot names) at the last check, the world's
objectives, the grid request (`grid_change`) and the abandon order (`abandon`); under `tracker` the patrol tracker: phase, grid reached, time on station,
kills, the radio log, the radio messages still to come by table index, and the base the
flotilla moved to; under `career` the career itself as at the patrol's start, but for its
last U-tanker supply (`Career::last_tanker`, which follows the patrol's), as a career save
holds it). Loading
rebuilds the patrol from the career's orders and outfit, attaches a new run and reads the
saved state into it; when the patrol ends, the career file is written as usual. A career
patrol already back in base is not saved ("the patrol is over").

The window adds `log` (the message log's lines with their ticks, the radio
messages page, the captain's log; the log's other state, the reports last seen, starts as
at a mission start, and a career board's radio lines are not repeated), `notepad`
(under `notepad` the attack notepad's class, mast height, range, AOB and speed and a running
speed clock's first sighting (`clock`); the panel's tube, running depth and speed setting are
the TDC's, saved with the simulation), `view` (the station shown, set again on load, then
under `view` the camera: mode, orbit, look angles, zoom, each periscope's own aim in
`scope_aims` (attack, observation): train, elevation, power; gun and flak sight, free and
ship cameras (the ship camera's ridden ship, its held bearing and zoom step too; a save
without them rides the player's boat), focus; the model's eyes and the optic size are set
again), `crew` (the crew figures' reaction clocks: the running time, the last alarm, depth
charge, damage, torpedo and shock, the boat's torpedoes still running, the mounts' last
shots, the contact the bridge watch looks at; a frame's events and the harbour, set again
each frame, are not; the men's fatigue, morale and places are the simulation's and saved)
and `marks` (the hits on the hulls by unit number: `at` in the unit's model frame, `side`,
`damage`, `kind` (`shell`, `torpedo`, `from_above`); from which the damage marks follow,
`rendering/hull-marks.md`), and `speech` (the crew's spoken reports still waiting: the
game clock `game` and under `waiting`, in the order queued, each report's `speaker`,
`priority`, `timeout` in game seconds, `intercom`, voice-line `files` and the game time it
was `queued`; a report being said at the save is written as waiting, aged from the save,
and said again from its start after the load; `audio/crew-speech.md`, "Saved reports").
A part that does not read is logged and left as at a mission start. A save without `fire`
keeps the panel's selection, one without `crew` starts the crew calm, one without `marks`
has clean hulls, one without `speech` starts with no report waiting.
