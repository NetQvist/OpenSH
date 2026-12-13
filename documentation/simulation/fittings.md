# Deck fittings: radio aerial, hatches, flag, crew on deck

Module `opensh_sim::fittings`. The mod packs' keyboard files put keys on the officers'
commands for these fittings (`game/controls.md`, "The packs' officer keys"; OAE's file
comments them "open hatches", "crew on deck", "raise flags", its documentation names the D/F
aerial keys); the data says nothing about what they do, so the rules below are *our choice*
(`open-values.md`). Stock has no keys for them; the commands work in every set through the
user's `keys.ini`.

| Item | Rule |
|------|------|
| State | Per unit (`FittingsState`, saved as `[sim fittings]`): `aerial_up` (start: up), `hatches_open`, `flag_up`, `crew_on_deck` (start: in). The player's in `PlayerView::fittings`. |
| Order | `Command::Fitting { fitting, up }` (submarines only). The aerial goes up or down at any depth. Hatches, flag and crew on deck need a surfaced boat (`SubmarineParams::surfaced`); dived, raising them is refused (`SimEventKind::FittingRefused`). A carried-out order gives `SimEventKind::FittingSet`. |
| Diving | A boat that leaves the surface has her hatches, flag and crew on deck taken in (`fittings::update`, after the seabed step), silently. |
| Radio | With the aerial down the radio receives nothing: mission messages repeated until received wait (`mission::script::can_receive`: `can_listen` and the aerial), the career patrol's radio traffic waits (`opensh::campaign::career`); and sends nothing: status, weather, grid and contact reports get "Could not send report!" (4812). The packs' fog rule for "near the surface" (`attention`) does not look at the aerial. |
| Reports | The radio man (aerial), the chief (hatches), the watch officer (flag, crew) answer in the log: fallback texts ("Radio aerial raised!", "Hatches closed!", "Cannot open the hatches while submerged!"); no set has a string or voice line. |

Not modelled: the parts of the boat's model do not move (the packs' models have raisable
aerials, flag and pennants and crew on deck; `rendering/moving-parts.md`); the crew on deck
are not men of the crew page and do nothing; the hatches change nothing in flooding.
