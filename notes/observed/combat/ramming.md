# A destroyer that rammed the boat burst into fire

| | |
|-|-|
| **Status** | Report about OpenSH (not an observation of the original) |
| **Provenance** | user observation (2026-12-18): the observer's report from playing OpenSH; the data set was not named, so stock, OAE and GWX were all checked. |

## The observer's report (2026-12-18)

- "A destroyer also exploded into fire from ramming me as a XXI on default settings. I feel
  like that is implausible." A destroyer rammed the observer's Type XXI and the destroyer
  itself caught fire and exploded.

No collision or ram between hulls has been observed in the original
(`documentation/simulation/collisions.md`); this report is about OpenSH's behaviour only.

## What OpenSH did

Reproduced headless (`real_collision_destroyer_rams_a_type_xxi`: `DDJClass` and `DDTribal`,
1 717–2 601 t by the sets' hull masses, ramming the stopped XXI of 1 647 t surfaced, 1 848 t
dived, beam-on and 30° glancing, 15–30 kt, surfaced and at periscope depth, all three sets).
The chain before the fix:

- The pair's figure was right by the rule (twoteam/behaviour_spec_two_team.md 6.18 (A)): one
  energy, each hull's figure that energy × 10 ÷ its own mass, so the destroyer took about
  0.7 of the boat's figure, not the boat's share.
- Each hull's charge was 8 × its figure (an earlier calibration of ours): a stock `DDJClass`
  ramming the surfaced XXI beam-on at 15 kt (7.7 m/s closing) took a charge of 779, 73 % of
  her hull's hit points in one blow; at 20 kt her whole hull.
- Each of the destroyer's struck bow boxes then set off an equal share of that charge at its
  box's centre with the weapons' fall-off (inverse square, no outer reach) on every burn
  zone of the ship, with no armour bar: her `FireMedium` zone reached 1.5 × its hit points
  and lit (a `FireStarted` on the rammer in every ram at 15 kt and above, every set), her
  bubble zones 70 × theirs; a `DDTribal` at 20–25 kt (or 15 kt glancing at periscope depth)
  drove her fore magazine (`AmmoBunker`) to 13–23 × its hit points: three cargo blasts
  and seven fires. Her keel boxes lay 9–12 m from the stem and were not broken.

## What the specification says and what OpenSH does now

- 6.18 (A): a collision lands like a small blast at the contact point on each hull (radii
  about 1 m and 5 m, A?), with no armour piercing, so a zone whose armour bar (6.5) is above
  the blow takes nothing. 6.6 and 6.8 (A): a zone's effects and fire follow its damage, and a
  cargo box explodes when its own damage reaches whole, whatever the cause. So a ram can set
  off a magazine only if the magazine lies within a few metres of the contact point and the
  blow clears its bar.
- OpenSH now lands the figure that way on a ship's zones and keel boxes, and reads the
  figure as hit points of the data's hull scale (4 charge units per unit, *ours*; the item
  leaves the unit open). The same rams now light nothing and blow nothing up in any set
  (no zone of the destroyer is even damaged: her bar is 80–120 against figures of 92–274
  and only zones within about 2 m of the stem could clear it; the stock `DDJClass`'s
  magazines lie more than 8 m from it); stock `DDJClass` at 15 kt keeps 0.63 of her
  hull and the boat 0.69 (before: she kept 0.27 after the first blow alone), at 20 kt 0.35 and
  0.45, at 25 kt her hull is gone (she stays afloat on her flooding: a ship with keel boxes
  breaks only by her keel). Figures and per-case results: `documentation/simulation/
  collisions.md`, "Damage".
- Asked of the analysis team (`tools/local/twoteam/questions-for-analysis-team.md`,
  "ramfire"): whether a ship's hull armour stops a collision's blow on her hull, the unit of
  the figure, and whether a ram's blow ever reaches a rammer's magazine in the original.
- Answered (twoteam/answers_round9_weapons.md ramfire, all four items (A)): the hull's own bar
  (`ArmorLevel` × 4) does stop a collision's blow on the hull's hit points; the figure is
  J/kg × 10 taken off `Hit_Points` as it stands (stock `DDJClass` into a stopped XXI at 15 kt:
  97 and 140, the destroyer's under her bar of 120, so her hull is untouched, the boat losing
  140 of 450); a ram can set off a rammer's magazine whose box lies within about 1.5 m of the
  contact (a stock `[AmmoBunker]`, 50 hit points, armour -1); every tick the pair closes is a
  new blow. OpenSH follows these since round 9 (2026-12-19). The zones now meet only their own
  bars (none for armour -1, no fall-back to the hull's), so zones near the stem can take
  damage they did not before.
- Measured on OpenSH after the round-9 rules (2026-12-19, `real_collision_destroyer_rams_a_
  type_xxi`, all three sets): the first blow matches the worked example (stock `DDJClass`
  beam-on 15 kt: the boat 140 of 450, the destroyer under her bar). No rammer's magazine
  went up in any set or case. A fire on the rammer remained in a few cases (stock
  `DDJClass` beam-on 25 kt, GWX `DDJClass` 25 kt and `DDTribal` 20 kt): not from the ram's
  first blow but from later touches while she lay against the boat, small blows (figures
  0.1–0.6) on her side about 35 m from midships, where a `FireMedium` spot (20 hit points,
  armour -1) lay at the contact and lit by 6.6. A first build of the per-tick blow made
  dozens of large repeat blows (the closing speed was taken at the centres, without the
  boat's sideways motion or the turn, and the energy as if each hull moved freely along the
  normal); fixed by taking both at the contact point with each hull's own ways of answering.
  The destroyer, still driving at her ordered speed, shoves the boat ahead and touches her
  again each time the boat's sideways resistance slows her: up to 20–50 touches in 60 s,
  each a figure or less, under the boat's hull bar in stock. Asked whether that is so in the
  original (`questions-for-analysis-team.md`, "r9weap").
