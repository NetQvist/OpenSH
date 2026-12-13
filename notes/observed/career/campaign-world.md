# The campaign world around a patrol (the owner's account)

| | |
|-|-|
| **Status** | The owner's description of the original (no screenshots); interpretation marked "(our note)" |
| **Provenance** | The owner, 2026-12-13, describing play of the original in all three sets (stock, OAE, GWX), relayed by the coordinator. No figures beyond those quoted. |

Implemented in `opensh-campaign::world`, `opensh_sim::land` and the game's campaign patrol
(`documentation/campaign/living-world.md`, "The living world"). Where this account settles a value, it
replaces our guess; the rest stays in `documentation/open-values.md`.

## Wolfpacks and contact reports
- Other U-boats sail the same ocean.
- Headquarters radios convoy sightings and contact reports.
- AI boats sometimes join an attack.
- GWX does more with this than stock (our note: stock's layers hold no German submarine, so
  stock's reports come from headquarters only; `documentation/campaign/README.md`).

## Land units
- Harbours and coasts have shore batteries and flak that open up on a surfaced boat in range.
- Harbours also hold parked vehicles and other ground units that can be shot.

## Air traffic
- Patrol aircraft come from airfields and carriers; more of them, and more dangerous, as the
  war goes on.
- They attack a surfaced boat with bombs, depth charges and guns.

## Resupply
- **Milk cow (U-tanker):** none in stock. In OAE and GWX: meet a U-tanker and choose
  "Continue mission" at the dock prompt: 1–4 torpedoes, some hull repair, up to 30 % fuel;
  only in reasonable weather, and again only after about two weeks.
- **Friendly and neutral ports:** entering a friendly base or a supply port brings up the dock
  prompt: refit (torpedoes, fuel, repairs) and continue the patrol, or end it there. GWX adds
  secret supply points such as the Spanish ports.

## Objectives
- The patrol's assigned grid, with about a day expected in it.
- Radio orders can add tasks during the patrol, for example to intercept a reported convoy.

## End of patrol
- Docking at a home or friendly base, or choosing return to base from the menu.
- Then the debriefing counts tonnage, renown and whether the orders were followed.

## Searchlights (the owner, 2026-12-13)
- A searchlight's reach is fixed and the same in all three sets: about 2 km, for ships and
  shore batteries alike. (The `restr_dist = 200` under `Debug` in every turret block,
  searchlights included, is a debug value, not the light's range.)
- Off by day. At night it comes on when a contact its side has spotted is inside about
  2 km, aims at the nearest spotted contact inside 2 km and sweeps back and forth around it:
  about ±45° while the contact is only a vague sighting, about ±22° once it is firmly
  identified. It goes dark when nothing is left inside 2 km.
- Order: spotting first, then the beam swings on. The light shows the boat she has been
  seen; it does not help them see her: night spotting stays the normal lookouts
  (`Sim.cfg` `[Visual]`).

## Shore batteries against the hull (the owner, 2026-12-13)
- Stock shore batteries do hurt the hull: several heavy hits on a surfaced stock boat take
  visible bites, and a long exposure off Dover can sink her. A handful of heavy hits leaves
  the hull at about 0.9, as in the packs.

## Leaving a mission at sea: abandon or surrender (the owner, 2026-12-13)
- There is no surrender button, key or end-of-patrol choice, and no capture scene.
- A surrender happens only when the player leaves a mission at sea through the in-game menu
  (Esc, then quit / abandon) while the enemy has the boat detected (escorts on her track,
  aircraft that have seen her).
- The game asks "Abandon mission?" (menu string 102) with a warning line in front of it:
  - no enemy aware of the boat: "You will abandon mission." (545); the debriefing's
    headline is "U-Boat abandoning mission." (546);
  - the enemy has detected her: "You will surrender your U-Boat." (566); the headline is
    "U-Boat surrenders." (568).
- Nothing more happens: no white flag, no crew on deck, no prisoner screen; the mission just
  ends on the debriefing.
- The other headlines: "U-Boat returning to base." (547) for a normal end of patrol,
  "U-Boat lost." (569) with the cause when she is sunk.
- Unknown: whether a surrender has a lasting career effect beyond ending that patrol.
- (our note) The packs reuse 566 for their scuttling line ("Scuttling charges set! ..."), so
  a pack's surrender warning reads as their data has it; 102, 545, 546, 568 are the same
  in all three sets.
