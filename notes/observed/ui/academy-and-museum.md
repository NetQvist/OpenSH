# Naval Academy and museum: the observer's account

| | |
|-|-|
| **Status** | Likely (an account, no figures) |
| **Provenance** | user observation (2026-12-13): the observer's account from play of the original (no screenshots, no figures); the screens themselves in the observer's screenshots of 2026-12-11 (`front-end-menus.md`, "Naval Academy"; `museum.md`). |

## Naval Academy

- Training missions in navigation, diving, gunnery and torpedo attacks.
- Each is **scored**; **passing earns a certificate**.

Comparison: **confirms** the manual's pass or fail per course and the certificate on the
academy screen (`notes/manual/game-modes-and-menus.md`, "Naval Academy"). Diving is taught
in the navigation course (its manual pages), gunnery in the two artillery courses (our
note). How the score is computed is not described; OpenSH's reading of the data is in
`notes/content/rules/career.md`, "[NAVAL_ACADEMY]".

## Museum

- A viewer where the player **rotates** the ship, aircraft and U-boat models and reads
  their details.

Comparison: **confirms** `museum.md` (the orbiting camera there was inferred from changing
views between screenshots; the observer states that the player turns the model).

Further account (the observer, 2026-12-13):

- The view is a **small live scene**: the original runs the data's museum mission
  (`data/Museum/Museum.mis`) and shows the chosen model in its sea under its sky. The
  observer's reading of the stock file: 1 January 1945, 15:45, light cloud, wind 5 m/s, no
  fog or rain, calm sea; a merchant steaming slow laps at 5 kn, a Liberator flying a wide
  circuit, the player's VIIC parked 150 m down out of the way.
- **Countries** are listed in the order of the `data/Roster` folders (alphabetical) and
  the page opens on the first one (in the mods: Albania).
- Classes are **grouped by roster folder**: OAE files its floating dock and tug under
  `data/Roster/Environmental`, and the museum shows them there.

Comparison with the data (checked 2026-12-13): every set has `data/Museum/Museum.mis`
with three units. Stock matches the observer's reading. OAE and GWX differ in the header (OAE
12:45, no wind; GWX 13:45, fog 1, wind 6 m/s) and in the VIIC, which runs submerged laps
at 3 kn there (15–20 m down) instead of lying stopped 150 m down. Stock's
`Roster/Environmental` holds only the seven icebergs, none with a museum log; the mods'
logged exhibits there are the floating dock, the tug and the harbour barrier (OAE, GWX),
plus a cargo ship, a fishing boat, two junks and the buoys (GWX). The listing order on
the file system is case-insensitive ("RedCross", "Romania", "RSI" in the mods).
