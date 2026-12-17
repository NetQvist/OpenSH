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
| `silent [on\|off]` | silent running (no argument: on) |
| `ping` | active sonar ping along the start view's bearing |
| `radar` [`on`\|`off`\|`focus`\|`sweep`] | radar on, off or toggled; `focus` rests the beam on the start view's bearing, `sweep` resumes the sweep |
| `decoy` | launch a sonar decoy |
| `crew man\|rest <compartment>` | man a compartment / send its men to quarters; names `bridge radio command diesel electric bow-torpedo bow-quarters stern-quarters stern-torpedo deck-gun flak damage-control` |
| `torpedo auto on\|off` | the weapons page's "Auto Loading" switch (`WeaponsCommand::AutoLoading`) |
| `torpedo move <from> <to>` | drag a torpedo (`WeaponsCommand::Move`); places `tube:<n>` (from 0, bow first), `fore:<n>`, `aft:<n>` (room stores; the bow room's extra places last), `fore-deck:<n>`, `aft-deck:<n>` |
| `fitting aerial\|hatches\|flag\|crew up\|down` | the fitting orders (`Command::Fitting`, `documentation/simulation/fittings.md`): radio aerial, interior hatches, flag, crew on deck |
| `gun deck\|flak <order>` | guns (`Command::Guns`): `man`, `rest` (crew below), `fire` (fire at will), `hold`, `target` (the TDC's lock, else the contact within 15° of the view bearing), `clear`, `ammo ap\|he\|aa\|ss`; the player's hand on the gun (`GunCommand::Lay` / `Fire`): `lay <bearing°> <elevation°> [mount]` (bearing from the bow; a headless screenshot at that gun shows where it points), `free` (back to the crew), `trigger` (one pull) |
