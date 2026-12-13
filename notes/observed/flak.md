# Escort gunnery: light flak, main guns and rate of fire

Source: the owner, 2026-12-13, from play on the stock game and both mod packs (figures
reported by the owner; no screenshots). Values in brackets are the sim config's
`data/Cfg/Sim.cfg` blocks `[AI AA guns]` and `[AI Cannons]` of each set, which the owner
names as the source of the behaviour.

## Light flak

- The original plays light flak exactly as the data says. Light flak has **one open-fire
  distance**, the `[AI AA guns]` `Max fire range`, for whatever the flak gunners shoot at,
  a surfaced boat included: stock 1 km, OAE 2.5 km, GWX 3.5 km (1000 / 2500 / 3500 m).
- The weapon's own rated range (the 20 mm and 40 mm mounts' `Range.range` in the gun files,
  about 4.4–9.8 km) does not hold them back; the open-fire distance is the only limit.
- Target choice: an aircraft ranks higher; flak crews switch to a surfaced boat when there is
  nothing better.
- Spread about 5° in all three sets (`Max error angle` 5).
- Longest pause between bursts about 7 s stock, 6 s GWX, 4 s OAE (`Max fire wait` 7 / 6 /
  4); OAE's flak fires faster too.

## Main guns

- Ships' main guns open fire at the `[AI Cannons]` `Max fire range`: stock 6 km, OAE 20 km,
  GWX 31 km (6000 / 20 000 / 31 000 m).
- Stock: about 1.5 km off a merchant the boat takes only main-gun fire; within about 1 km the
  light guns join.

## Rate of fire (the owner, 2026-12-13)

Three layers set how fast an AI gun fires:

1. **The gun** (its weapon file, `wpn_Cannon`): the time between rounds within a volley
   (`recoil_time`: recoil and run-out, about 1 s for naval guns, 0.05–0.5 s for light flak);
   the ready-use load before a reload (`clip_size`: 1–3 shells for naval guns, 4–120 for
   flak); the reload time (`reload_time`: destroyer and cruiser guns 3–9 s in stock,
   battleship turrets about 29 s, flak 0.5–2 s). A twin 4-inch fires both barrels together,
   then waits its reload; a 20 mm sprays about 5 rounds a second until its magazine is
   empty.
2. **The pause before each volley** (the sim config's `Max fire wait`): when a gun is
   ready, the crew waits a random moment up to the maximum: ship's guns stock 12 s, OAE
   6 s, GWX 6 s; light flak stock 7 s, OAE 4 s, GWX 6 s. A volley is never more than about
   10 shots, even if the magazine holds more: a long flak magazine is fired in bursts with a
   pause between each.
3. **Crew skill**: the ship's crew rating sets the skill in even fifths: rating 0 to 4
   (green to elite) gives skill 0.2, 0.4, 0.6, 0.8, 1.0. The pause before a volley is up
   to (1.2 − skill) × `Max fire wait`: 1.0, 0.8, 0.6, 0.4, 0.2 of it, so a green crew
   pauses up to the full `Max fire wait` and an elite one up to a fifth. The aim spread is
   (1 − skill) of the config's error angle: 0.8, 0.6, 0.4, 0.2, 0, an elite crew dead on.
   Straight, even steps. A unit without a rating is rated 3. (This corrects an earlier
   account the same day that had a green crew pause up to about 1.2 × the maximum.)

Damage: a badly damaged mount stops reloading altogether: it fires its ready-use load and
falls silent.

Ships fire only at targets their lookouts have spotted; the open-fire distances are upper
limits. Losing the boat after 6–9 minutes on some runs, surfaced and stopped 900 m from a
veteran OAE escort, feels right (no timed figure from the original).

The packs: besides halving the pause, OAE and GWX retune reloads (the 4.7-inch about 5.5 s
instead of 4; heavy turrets 30–34 s) and enlarge the flak magazines.

## Damage to a surfaced boat (the owner, 2026-12-13)

- A hit that fails the armour check does no hull-integrity damage; equipment and men
  outside the pressure hull still take it. This is the general rule, not a cut for one
  weapon.
- 20 mm alone never sinks a surfaced boat in any of the three sets: it wrecks what stands
  outside the pressure hull and kills men on the bridge and at the guns. Boats are lost to
  main guns, ramming, or diving too damaged.
- The armour rules are in each set's zones config: `Penetration Threshold` 0.2 and
  `Armor Level Factor` 4. OAE gives the equipment far thinner armour (`Armor Level`,
  stock / OAE: periscopes 25 / 5; diesels and electric motors 25 / 10; bow tubes 20 / 5;
  hydrophone 15 / 5; UZO 15 / 5; radio, radar and pumps 10 / 5). So under OAE flak the boat
  is torn apart outside the pressure hull but stays afloat ("crippled but afloat"); in
  stock the same rounds mostly glance off.
- A boat beaten by flak alone that dives survives, unless heavy shells holed it.
- One crew rating gives one skill, (rating + 1) / 5, for everything the crew does: gun aim
  and pause, an escort's reaction, its depth-charge placement and its search persistence.

## In OpenSH

`documentation/simulation.md`, "Guns" (target choice, AI gunnery); test
`opensh-sim/tests/real_gunfire.rs`.
