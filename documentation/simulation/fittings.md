# Boat fittings: radio aerial, interior hatches, flag, crew on deck

Module `opensh_sim::fittings`. The mod packs' keyboard files put keys on the officers'
commands for these fittings (`game/controls.md`, "The packs' officer keys"; OAE's file
comments them "open hatches", "crew on deck", "raise flags"; the packs' help files name the
D/F antenna, GWX's "interior hatches" and OAE's "command room hatch"). What the packs' models
do on those commands is in their state graphs (`notes/formats/dat/unit-assembly.md`,
"Fittings"); the rules below follow them, the rest is *our choice* (`open-values.md`). Stock
has no keys and no fitting graphs; the commands work in every set through the user's
`keys.ini`.

| Item | Rule |
|------|------|
| State | Per unit (`FittingsState`, saved as `[sim fittings]`): `aerial_up`, `hatches_open`, `flag_up`, `crew_on_deck`, all down at the start (the graphs start lowered), `changed`, the tick each last changed (`None`: never; saves without it load as never), the deck crew's wave (`waving`, `wave_ended`; saves without them: no wave) and `in_harbour` (lying in port; saves without it: at sea). The player's in `PlayerView::fittings`; `Fittings::since` gives the seconds since a change (the model's clips run on it). |
| Order | `Command::Fitting { fitting, up }` (submarines only). The aerial goes up or down at any depth, the interior hatches open and shut at any depth (data: their graph has no other branch). The flag and crew on deck need a surfaced boat (`SubmarineParams::surfaced`; *ours*); dived, raising them is refused (`SimEventKind::FittingRefused`). A carried-out order gives `SimEventKind::FittingSet`. |
| Triggers | Per boat class `FittingRules` (`SubmarineParams::fittings`), read at load from the state graphs of the class's model (`FittingRules::of_model`: per fitting graph and deck figure graph its idle state's event branches raise, its held state's lower, `GraphTriggers` in `opensh_assets::fittings`). Each condition maps to a cue of the simulation (`FittingCue`): `Crash_dive`, `Periscope_depth`, `Snorkel_depth`, `Dive`, `Set_depth` a depth order below the surface (`Command::Depth` deeper than `SURFACED_TOLERANCE`, `CrashDive`, `Snorkel(true)`); OAE's `Send_contact_report`, `Send_patrol_report`, `Report_weather` a radio report (`Command::Report`, which the game gives with each report the radio man sends); `Man_the_deck_gun`, `Man_the_flak_gun`, `Man_the_deck_and_flak_guns` guns manned (`GunCommand::Man`); `Rig_for_silent_running`; `Ahead_…` telegraph orders; GWX's flag graph's `UboatState InHarbor` / `InHarborNeutral` the boat coming into port (`Harbour`: `fittings::set_harbour`, fed by the campaign world each update with whether the boat lies docked at a home base or a foreign port; only the arrival raises it, *ours*: the graph holds the condition, here the player may lower the flag again in port; leaving changes nothing, as no graph lowers on it); `OnHitGreaterThan`, `TakingDamage` the boat hit or damaged (`Damaged`, torpedo, shell, bomb, homing torpedo or shore battery hits; *our reading*, any threshold); `OnCollision` a collision; an officer's order (`<officer>`, `<officer>_end`) the fitting command of the graph that raises on it. A fitting's own order is the key's (always carried out); without graphs (stock) every depth order lowers the aerial, the flag and the crew (the packs' common ground). Triggered changes are silent (the order or hit is reported already). OAE: a report raises the aerial (also the officers' weather report, the data's `Report_weather`, which sends `Command::Report(Weather)`); hits, collisions, guns manned, silent running, ahead full and flank send the deck crew below. GWX: the own orders, the depth orders and the flag up in port. |
| Waving | OAE's deck figures' graphs (`CoD_…`) wave on ahead slow or one third and stop on hits, collisions, depth orders, guns, silent running, ahead standard, full or flank and the command room hatch shut (`Maneuver_officer_end`, the data's): the rules' `FittingTarget::Wave`. `Fittings::waving` (since) and `wave_ended` (the last end), only while the crew is on deck (they end with them); `deck_crew_clock` gives the figures their run (from the crew coming up or the last wave's end) and the wave's start in it. |
| Leaving the surface | A boat that leaves the surface otherwise also has her flag and crew on deck taken in (`fittings::update`, after the seabed step), silently (*ours*). |
| Events | `fittings::react_to_events` runs after the damage step on the tick's events (hits, collisions). |
| Radio | The aerial changes nothing else: the radio receives and sends with it down (no data ties them; the packs' graphs only move the model). |
| Reports | The radio man (aerial), the chief (hatches), the watch officer (flag, crew) answer in the log: fallback texts ("Radio aerial raised!", "Hatches closed!", "Cannot raise the flag while submerged!"); no set has a string or voice line. |

The model shows them (`rendering/moving-parts.md`, "Fittings"): the aerial rises and turns,
the flag goes up, the crew on deck come up and wave, the rooms' hatches open. OAE's victory pennants
are the window's, not the simulation's (`rendering/moving-parts.md`, "Pennants").

Not modelled: the crew on deck are not men of the crew page and do nothing; the hatches
change nothing in flooding. Port outside a career patrol (a single mission starting in a
harbour) is no cue: only the campaign's dock knows a port.
