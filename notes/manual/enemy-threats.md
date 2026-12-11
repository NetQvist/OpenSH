# Enemy forces, sensors and ASW weapons

| | |
|-|-|
| **Status** | Confirmed (stock manual); in-game behaviour still to be observed |
| **Provenance** | Stock English game manual, pages 55–58 (threats chapter), plus cross-references to p. 15, p. 52 and p. 53, read 2026-12-11. Paraphrased, not copied. |

The threats chapter (p. 55–58) is short and qualitative. Apart from the Hedgehog salvo size
(24) and the depth-charge anecdote ("a few hundred"), it gives **no numbers**: no detection
ranges, sensor arcs, weapon damage radii, sink rates, depth settings or timings. All of those
must be observed in-game.

Context (p. 55): the U-boat arm's main target is merchant shipping, especially ships supplying
Britain; Britain organised defences in response. The manual lists the following obstacles.

## Unit classes (p. 55–56)

| Class | Role and behaviour described |
|-------|------------------------------|
| **Escorts** | The player's **main enemy** (merchants are the target). Have sensors, performance and weapons to stop the boat. **Early war:** few available to Britain; assigned to convoy or task-force escort, or patrolling home waters and ports. **Later:** dedicated **hunter-killer groups** appear that keep prosecuting a U-boat contact for as long as it takes to destroy it, and do so effectively. |
| **Aircraft** | The **most effective** anti-U-boat means. Reason: before the snorkel the boat is nearly immobile submerged, so it scouts for convoys on the surface and needs surface speed to overtake a target. Aircraft cover large distances fast, detect boats approaching or shadowing a convoy, and at least **force them under**; they can **vector other forces** to the spot and sometimes **attack before the boat has submerged**. **Early war:** visual contest between aircraft and the bridge watch; the boat is easier to see, but usually the plane is spotted early enough to escape; **at night boats are safe**. **With centimetric radar:** night no longer protects; aircraft can arrive **overhead without warning**. **Later still:** stronger air patrols and **escort carriers** close the **mid-Atlantic air gap**. |
| **Warships** | Met as convoy escorts or in task forces. **Generally carry no anti-submarine weapons** (too unwieldy for that role), but their **direct-fire guns are devastating** against a surfaced boat; even **auxiliary cruisers** dispose of a U-boat easily. |
| **Merchants** | Mainly targets, but not always defenceless: **more and more armed** with guns and machine guns as the war goes on, able to **pierce the pressure hull** even with poorly trained crews. **Any merchant, even a small one, may ram** a U-boat given the chance; the mass difference decides the outcome. |

Additional aircraft details from the gun chapter (p. 53, see `deck-and-flak-guns.md`): Allied
patrol aircraft (Catalina, Sunderland, Liberator types are named) carry **centimetric radar and
depth charges**, and made the **Bay of Biscay** almost impassable in the second half of the
war; before the snorkel, boats had to cross to the convoy lanes largely on the surface, diving
only when attacked. The manual's advice there: against anything that can shoot back, diving
deep and avoiding aircraft is better than fighting.

## Enemy sensors (p. 56–57)

| Sensor | Users | Rules and counters described |
|--------|-------|------------------------------|
| **Eyes (watch)** | all | Most important at **close range**. An alert watch easily spots **periscopes, torpedo wakes and partly surfaced conning towers**. Counters: stay fully submerged; when you must look or run on diesels, keep the exposed profile (tower or scope) **as low as possible**; use **darkness**; keep the scope up **no longer than needed**. |
| **ASDIC** (active sonar) | escorts (primary ASW sensor all war) | Sends sound pulses and listens for echoes from submerged objects. **Early sets:** an almost **horizontal beam covering the forward hemisphere**, **cannot tilt vertically** → (1) target **depth can only be guessed**, (2) contact is **lost as the escort closes** on the target (blind spot). Echo strength depends on the **silhouette presented**: a minimal silhouette may give a weak echo that is ignored or lost. Another counter, "use the vertical": **run surfaced** — surface waves distort the sound so ASDIC cannot work properly. (Whether later sets fix the depth/blind-spot limits is not stated.) |
| **Hydrophone** (passive) | escorts (secondary) | Not enough for an attack on its own, but can **detect a boat and trigger an ASDIC search**. Counters: **Rig for Silent Running** and engines at **Slow** speed (least cavitation and noise). |
| **Radar** | aircraft and escorts | Detects targets **miles away, beyond visual range**; same echo principle as ASDIC but with radio waves. **Late war: even a snorkel head becomes detectable.** Echo strength depends on the profile presented, but this matters little **except near the radar's maximum range**. Best defence: **submerge** (no profile at all). |

Own-boat detectability factors shown by the stealth meter (p. 15, see `player-interface.md`):
propeller speed, silhouette height, waves, light level, flares.

## ASW weapons (p. 57–58)

Once detected, expect a **quick** prosecution. Surfaced/visible boats face **gunfire or
ramming**; submerged boats face the weapons below.

### Depth charges (p. 57)

- Dropped from **stern racks** or fired from **side projectors (throwers)**.
- Essentially unchanged since the First World War: an explosive-filled barrel that **sinks
  slowly to a preset depth**, where it detonates.
- Must explode **close to the hull** to do significant damage. Together with the early-war
  lack of target-depth information, this made it quite ineffective; boats are known to have
  survived attacks of **a few hundred** depth charges.
- Screenshot on p. 57: an escort with two depth-charge water columns in its wake (stern-rack
  pattern).
- **Evasion rule:** wait until the approaching escort **speeds up for its attack run**; at that
  moment the boat is in the **ASDIC blind spot** and the escort is **deafened by its own
  speed**, so order **full speed** safely and gain as much **distance and depth** as possible
  just before the charges go off.
- **After explosions:** acoustic conditions in that area are spoiled **for some time**; both
  **ASDIC and hydrophone become ineffective** there (duration and radius not given).

### Hedgehog (p. 58)

- Forward-throwing weapon, described as a **bigger threat** than depth charges.
- One salvo = **24 projectiles** landing **at the same time** in an **elliptical pattern** over
  the boat's suspected position.
- Fired while the escort **still holds ASDIC contact** → much more accurate.
- **Contact fuzes only**: projectiles explode only on hitting the boat, so **no ASDIC blind
  zone** (acoustic disturbance) is created unless something hits.
- **Small charge**: a single Hedgehog hit **cannot cause a catastrophic kill**.
- Little can be done: **increase speed and depth and change course**.
- Warning: without the **external camera**, the only cue is the **sound of 24 projectiles
  entering the water**, which may come too late.
- Screenshot on p. 58: an escort with the projectile salvo in flight ahead of it.

### Other

- Allied **decoys against acoustic torpedoes** were easy to devise because the T-V seeker
  needs a loud target (p. 52, see `torpedoes.md`).
- Own decoys (Chief Engineer orders): `officer-orders.md`.

## Inconsistencies and open questions

- No numeric sensor or weapon data anywhere in the chapter; everything quantitative must be
  observed.
- ASDIC limitations are stated for **early** models only; whether later escorts gain depth
  finding or lose the close-range blind spot is not said.
- "Hunter-killer groups", "escort carriers" and "centimetric radar" are given as later-war
  developments without dates; whether the original game ties them to dates is unknown.
- The manual says warships are "generally" without ASW weapons — exceptions are not named.
- The depth-charge evasion rule relies on the escort being deafened at speed; it is implied
  (not stated) that escort hydrophone/sonar performance degrades with the escort's own speed.
