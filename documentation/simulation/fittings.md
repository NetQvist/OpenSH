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
| State | Per unit (`FittingsState`, saved as `[sim fittings]`): `aerial_up`, `hatches_open`, `flag_up`, `crew_on_deck`, all down at the start (the graphs start lowered), and `changed`, the tick each last changed (`None`: never; saves without it load as never). The player's in `PlayerView::fittings`; `Fittings::since` gives the seconds since a change (the model's clips run on it). |
| Order | `Command::Fitting { fitting, up }` (submarines only). The aerial goes up or down at any depth, the interior hatches open and shut at any depth (data: their graph has no other branch). The flag and crew on deck need a surfaced boat (`SubmarineParams::surfaced`; *ours*); dived, raising them is refused (`SimEventKind::FittingRefused`). A carried-out order gives `SimEventKind::FittingSet`. |
| Depth orders | A dive, crash dive or depth order below the surface (`Command::Depth` deeper than `SURFACED_TOLERANCE`, `Command::CrashDive`) takes in the aerial, the flag and the crew on deck at once, silently (data: the graphs lower them on `Crash_dive`, `Dive`, `Periscope_depth`, `Snorkel_depth`, `Set_depth`); not the hatches. |
| Leaving the surface | A boat that leaves the surface otherwise also has her flag and crew on deck taken in (`fittings::update`, after the seabed step), silently (*ours*). |
| Radio | The aerial changes nothing else: the radio receives and sends with it down (no data ties them; the packs' graphs only move the model). |
| Reports | The radio man (aerial), the chief (hatches), the watch officer (flag, crew) answer in the log: fallback texts ("Radio aerial raised!", "Hatches closed!", "Cannot raise the flag while submerged!"); no set has a string or voice line. |

The model shows them (`rendering/moving-parts.md`, "Fittings"): the aerial rises and turns,
the flag goes up, the crew on deck come up, the rooms' hatches open. OAE's victory pennants
are the window's, not the simulation's (`rendering/moving-parts.md`, "Pennants").

Not modelled: the crew on deck are not men of the crew page and do nothing; the hatches
change nothing in flooding; the packs' graphs also raise the aerial on OAE's report orders
(contact, patrol and weather reports) and lower the crew on deck on hits, collisions, manning
the guns, silent running and flank speed, which OpenSH does not do.
