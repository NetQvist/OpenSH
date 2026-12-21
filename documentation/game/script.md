# Game: scripted orders

## Scripted orders (`--script`)

Entries separated by `;` or newlines, each `t=<seconds>:<order>` (the time prefix is
optional, default 0); entries are given at the start of the first tick at or after their
time, same-time entries in their written order.

The window carries out the same script on simulation time (`Game::run_script`): an entry
is given with the first snapshot at or after its time (from the start of the mission, the
clock that starts when loading ends), so at high time compression it can come up to one
published snapshot late; `tdc …` orders go through the attack station as in headless runs
and `fire` goes through the TDC as the fire key does, as headless. Example:
`--campaign --at 54.2N,7.5E --script "t=0:telegraph flank"`.

| Order | Meaning |
|-------|---------|
| `telegraph stop\|slow\|third\|standard\|full\|flank\|slow-astern\|half-astern\|full-astern\|emergency-astern` | telegraph |
| `course <deg>` / `turn <deg>` | steer to a course / change the ordered course |
| `rudder <deg>` | hold the rudder (positive = starboard) |
| `depth <m>`, `deeper`, `shallower`, `dive`, `surface`, `periscope`, `crash` | depth orders (`dive`: the D key, on down towards `MaxDepth`) |
| `periscope up` / `periscope down` / `periscope stop` [`obs`] | raise / lower the attack (with `obs` the observation) periscope all the way, or stop it where it is (`Action::PeriscopeStop`); a headless run looking through a periscope (`--view periscope`, `--station attack-periscope`/`obs-periscope`) starts with it raised and keeps it up as a player at the station would: on a data set with a periscope speed limit (GWX 7 kn, OAE 7.5 kn) the simulation lowers it while the boat is faster, and the run orders it up again once she is slow enough (`Session::station_scope`); a scripted order for that periscope ends this |
| `fire [tube] [bearing=<deg>] [depth=<m>] [speed=<n>]` | fire; tubes count from 0. Without `bearing=` through the TDC as the fire key does: the tube, depth and speed set on it, the view bearing as its input unless it is locked, then along its solution; with `bearing=` straight on that course, bypassing the TDC |
| `tdc lock` / `tdc unlock` | lock on the contact nearest the view bearing / unlock |
| `tdc range <m>`, `tdc aob <deg>[s\|p]`, `tdc speed <kn>`, `tdc mast <m>` | notepad entries (AOB: `s`/no sign starboard, `p`/negative port) |
| `tdc book`, `tdc page <n>`, `tdc identify` | recognition manual: open/close, open page n (0-based), identify (mast to the notepad) |
| `tdc stadimeter [deg]` | stadimeter with the masthead angle; without: a perfect reading of the locked target (its true mast at its true range, divided by the notepad's mast) |
| `tdc clock` | speed clock: first a sighting, the second gives speed and AOB |
| `tdc send`, `tdc reset`, `tdc fire` | the card's tick (estimate or notepad → TDC), reset, fire along the solution |
| `tdc open`, `tdc close` | open / close the selected tube's door (`Q` / `W`) |
| `tdc weapons`, `tdc card <type>` | open the weapons screen; open the card of torpedo type n (`[TORPEDO_TYPEn]`) |
| `tdc tube <n>`, `tdc salvo <n,n,…>`, `tdc single`, `tdc spread <deg>`, `tdc depth <m>` | tube, salvo tubes (salvo on), single shot, spread, running depth |
| `snorkel [up\|down]` | raise or lower the snorkel (`Command::Snorkel`; no argument: the X key's toggle); the crew refuses to raise it while the keel is below the snorkel line, so order the depth first and the snorkel once there (`depth 12; t=60:snorkel up`) |
| `silent [on\|off]` | silent running (no argument: on) |
| `ping` | active sonar ping along the start view's bearing |
| `radar` [`on`\|`off`\|`focus`\|`sweep`] | radar on, off or toggled; `focus` rests the beam on the start view's bearing, `sweep` resumes the sweep |
| `decoy` | launch a sonar decoy |
| `crew man\|rest <compartment>` | man a compartment / send its men to quarters; names `bridge radio command diesel electric bow-torpedo bow-quarters stern-quarters stern-torpedo deck-gun flak damage-control` |
| `torpedo auto on\|off` | the weapons page's "Auto Loading" switch (`WeaponsCommand::AutoLoading`) |
| `torpedo move <from> <to>` | drag a torpedo (`WeaponsCommand::Move`); places `tube:<n>` (from 0, bow first), `fore:<n>`, `aft:<n>` (room stores; the bow room's extra places last), `fore-deck:<n>`, `aft-deck:<n>` |
| `fitting aerial\|hatches\|flag\|crew up\|down` | the fitting orders (`Command::Fitting`, `documentation/simulation/fittings.md`): radio aerial, interior hatches, flag, crew on deck |
| `gun deck\|flak <order>` | guns (`Command::Guns`): `man`, `rest` (crew below), `fire` (fire at will), `hold`, `target` (the TDC's lock, else the contact within 15° of the view bearing), `clear`, `ammo ap\|he\|aa\|ss`; the player's hand on the gun (`GunCommand::Lay` / `Fire`): `lay <bearing°> <elevation°> [mount]` (bearing from the bow; a headless screenshot at that gun shows where it points), `free` (back to the crew), `trigger` (one pull) |

## World orders

Besides the player boat's orders a script can set up any situation in a headless run
(`opensh_sim::scenario_ops`; the window's script ignores them with a warning). Every order
logs a `script: …` line in the event log (what was done, or why not), so a run's dump shows it.

Units are named by the numeric id the state dump shows, or `player`. Places are given as a
navigator gives them: `at=<unit>:<bearing>/<range_m>`, the compass bearing in degrees
clockwise from north (0 north, 90 east) and the range in metres from that unit's present place;
`at=<unit>` alone is the unit's own place. (The world frame is x east, north −z; the script never
shows it.)

| Order | Meaning |
|-------|---------|
| `spawn <class> side=axis\|allies\|neutral at=<place> [heading=<deg>] [speed=<kn>] [depth=<m>] [height=<m>] [crew=<0-4>] [name=<word>]` | adds a unit of any ship, boat or aircraft class of the data set (class id or folder name) through the mission loader's own path (`mission::spawn_group`): class, fit for the mission's date, guns, ASW and sensor fit, hull and damage rows, AI route (it holds heading and speed), aircraft route. `depth` is a boat's keel depth, `height` an aircraft's height (default 300 m). It takes the next free id, logged. |
| `place <unit> at=<place> [heading=<deg>] [speed=<kn>] [depth=<m>]` | moves a unit; an AI unit given a heading or speed gets a plain route at them (its old route would turn it back) |
| `order <unit> course=<deg> speed=<kn> [depth=<m>]` | steers an AI unit by hand: until `order <unit> release`, the helm orders of its helmsman, convoy, escort AI and boat tactics are dropped and it holds this course, speed and depth (`ai::manual`; collision avoidance still works on it). Saved with the AI table. Not for the player's boat |
| `order <unit> release` | gives the unit back to its AI |
| `damage <unit> <0..1>` | raises the unit's structural damage to that share of its hull's hit points (`DamageState::script_damage`; never repairs) |
| `sink <unit>` | breaks the hull as a critical hit does: the compartments flood and the unit goes down |
| `remove <unit>` | takes the unit out of the scenario (`mission::remove_units`) |
| `alarm <unit\|all> at=<place>` | gives escorts on patrol the place as a datum to investigate, as a report of a hostile boat there; other ships (merchants) are alerted to it. Escorts already hunting are skipped and named |
| `weather wind=<m/s> [heading=<deg>]` | holds the wind (the debug panel's hold, 0–20 m/s; the sea follows within a second) |
| `sea state=<0-9>` | holds the wind whose sea has that WMO (Douglas) sea state (found on the modelled spectrum; the strongest wind if the sea cannot get that high) |
| `weather release` | the weather changes naturally again |
| `note <text>` | a marker line in the event log (the text runs to the end of the entry: no `;`) |

A scenario without a changing weather (the built-in ones) sets the sea for the wind directly.
`spawn` needs the data set: a headless run hands it over (`Session::set_data`); without it
`spawn` is refused. A spawned unit is an ordinary unit of its side: enemies in reach engage it
at once (an Allied destroyer spawned 150 m from an Axis battleship is sunk in seconds); spawn
it `neutral` or out of their reach to watch it unharmed.

### Aimed fire

`fire [tube] at=<unit> [depth=<m>] [speed=<n>]` fires on the bearing that meets the unit with a
straight run: from the boat's place, the unit's present place and velocity, and the speed of
the torpedo loaded in the tube at its speed setting (`WeaponsState::torpedo_speed`;
`script::intercept`, the earliest meeting of the two paths). The event log line gives the bearing,
range, torpedo speed and run time. Like `fire … bearing=` it bypasses the TDC. The torpedo
leaves when the tube's door is open (about 5 s after the order if it was shut, `tdc open` first
to avoid it), and the boat or the target may have moved by then; a target that outruns the torpedo
is refused with a log line.

## Checks

A headless run can assert things about the state: `expect` entries sit in the script among the
orders and give nothing to any unit (`ScriptAction::Expect`, `script::check`; the window
ignores them).

| Entry | Meaning |
|-------|---------|
| `t=<s>:expect <condition>` | holds in the state after tick `<s>` (without `t=`: the state before the first tick) |
| `t=<a>..<b>:expect <condition>` | holds at every whole second of the window, and at both its ends |
| `t=<a>..<b>:expect eventually <condition>` | holds at least once in the window (decided at the first success) |

Conditions (`=` `!=` `<` `<=` `>` `>=`; a unit is its id or `player`; text is not case sensitive):

| Condition | Reads |
|-----------|-------|
| `unit <u> alive` / `unit <u> sunk` | the unit's `alive` flag (a unit that is not in play fails both) |
| `unit <u> <field> <op> <n>` | `integrity` and `flooding` (0..1), `fires` (count), `depth` (m, positive down), `speed` (kn), `heading` (compass °), `range-to=<u>` (horizontal metres to that unit, written `unit 3 range-to=1 < 5000`) |
| `unit <u> <field> =\|!= <word>[\|<word>…]` | the inspector's `mode` (the escort's: `Patrol`, `Investigate`, `Attack`, `Search`, `Sweep`; `--` for a unit that is no escort), `sonar` and `alarm` (`on`/`off`, also `true`/`false`), `target` (an id or `none`); `|` lists alternatives |
| `unit <u> label~<text>` | the unit's debug label contains the text (to the end of the entry) |
| `player <field> <op> <n>` | `depth` (keel, m), `speed` (kn), `integrity`, `heading`, `oxygen` (percent: the breathing air left as the chief reports it) |
| `contact <id> held-by <u> [eye\|hydro\|sonar\|radar]` | the unit holds a contact on the target (by that sensor) |
| `event ~<text>` | a line of the event log, or a simulation event (its name and fields, e.g. `TorpedoHit`, `ShellHit`), contains the text; `at` and `always` look at everything up to now, `eventually` at the window up to now |
| `gun <u> fired <op> <n>` | rounds the unit's guns have fired so far |
| `torpedoes running <op> <n>` | torpedoes in the water |

Each check prints `expect PASS|FAIL t=<s>[..<s>] [eventually ]<condition> (got <value>)` on
stderr when it is decided and again, in the same words, after the state dump (one JSON object
per check with `--dump-format json`). A check not decided when the run ends (its time never
came, or the window was not complete) fails. A script that does not parse is an error at the
start. The process exits 1 if any check failed (after the dump is written), else 0; `--scenario-file`
(`running.md`, "Scenario files") puts a run and its checks in one file.
