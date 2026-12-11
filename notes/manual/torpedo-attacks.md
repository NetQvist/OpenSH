# Torpedo attack procedure

| | |
|-|-|
| **Status** | Confirmed (stock manual); in-game behaviour still to be observed |
| **Provenance** | Stock English game manual, chapter on conducting torpedo attacks, printed pages 38–43 (sheets 20–22, text and page images incl. the AOB diagram), read 2026-12-11. Paraphrased, not copied. Sections marked *(our note)* are our own derivations, not manual content. |

Station widgets (TDC dials, notepad, lamp board) are described in `attack-stations.md`; torpedo
types, pistols and pattern settings in `torpedoes.md`; officer assistance in `officer-orders.md`.

## Overview (p. 38)

The chapter frames the attack as a sequence the captain performs, optionally helped by the
Weapons Officer for some of the steps:

| # | Step | Section below |
|---|------|---------------|
| 1 | Approach | [Approach](#approach-p-38) |
| 2 | Data collection (range, AOB, speed) | [Data collection](#data-collection-p-3840) |
| 3 | Sending data to the TDC | [Sending data](#sending-data-to-the-tdc-p-40) |
| 4 | Tube selection (can be done at any point) | [Tube selection](#tube-selection-p-42) |
| 5 | Attack (fire) | [Attack](#attack-p-42) |

The manual also describes "advanced" settings (depth, pistol, speed, pattern/guided torpedoes)
on p. 41 and multi-target (convoy) attacks on p. 43.

## Approach (p. 38)

- Torpedoes, early-war ones in particular, are described as unreliable and awkward weapons,
  so the boat should close the target as much as possible: **within 1000 m** for best results.
- Rationale given: at short range, even if the boat or its torpedoes are detected and the
  target starts evasive manoeuvres, the reaction comes too late.
- Relative position matters as much as distance. The recommended initial position is
  **"ahead of the beam"**, defined as up to **45° to either side of the target's course**
  (i.e. forward of the target, off its bow). From there, there is time to collect the data
  and the boat is still well placed for a bow or beam shot.

## Data collection (p. 38–40)

- Every attack is presented as a trigonometric problem; historically solved with tables and
  disc calculators, here by the boat's electro-mechanical fire-control computer (the TDC).
- The player must supply three target values: **range**, **angle on bow (AOB)**, **speed**.
- Data are collected at one of the two attack stations: the **periscope** (submerged attacks)
  or the **UZO** (surface binoculars). Both carry all needed tools.
- Late war, with a **Type XXI**, the advanced **Nibelung** sonar can supply enough data for
  a submerged attack without raising the periscope.
- Difficulty dependence:
  - lower difficulty settings: all data are acquired automatically whenever the crosshair
    passes over a viable target;
  - **Historical** setting: every step must be done manually by the player.

### Range (p. 39)

1. **Identify the target first** — range from a known height is easy. Open the Recognition
   Manual (key **M**), page until the ship seen in the optic matches, and tick the empty box
   on that page. This identifies the ship and automatically writes its **mast height** (the
   tallest point of the ship) onto the notepad.
   - Hint: identification is easiest when viewing the target from abeam (90° to its side).
2. Click the notepad's **Range** section to open that page.
3. Read the target's apparent height as an **angle α** in the optic. Both optics have
   graduated reticles for this, plus a stadimeter-like tool that measures automatically.

#### Reticle graduations (table, p. 39)

| Optic (magnification) | Small mark | Large mark |
|-----------------------|-----------|------------|
| Periscope, 1× or 1.5× | 1° | 5° |
| Periscope, 4× or 6× | 0.25° (0°15') | 1.25° (1°15') |
| UZO, 7× | 0.2° (0°12') | 1° — printed with "(0°15')" |

**Inconsistency:** the UZO large-mark row prints the minute form as 0°15', which equals
0.25°, not 1° (1° would be 1°00'). Which figure is right must be determined by observing the
reticle in-game. All other rows are internally consistent (decimal and minute forms agree).
Note the 1×/1.5× and 4×/6× periscope ratio is exactly 4 (5°→1.25°, 1°→0.25°), i.e. the
reticle covers four times fewer degrees per mark at high magnification.

#### Stadimeter tool (p. 39)

1. Put the crosshair on the target's **waterline**.
2. Click the icon in the **lower left corner of the notepad**.
3. The mouse is captured and now moves a **horizontal line** in the optic view; move it to
   the target's highest point (the **masthead**).
4. **Left-click** when satisfied; the range is computed automatically into the notepad.
5. If the result is acceptable, **tick** it, which returns to the notepad's main page.

#### Manual range formula (p. 39)

```
range = Mast / sin(α)
```

- `Mast` = mast height from the recognition manual; `α` = angle between waterline and
  masthead read from the reticle.
- *(our note)* Geometrically the exact relation for a vertical mast seen from sea level is
  `range = Mast / tan(α)`; for the small angles involved sin and tan are practically equal
  (difference under 0.1 % below about 2.5°). The manual prints sin. Example (illustrative,
  not from the manual): mast 30 m subtending 1° → 30 / 0.01745 ≈ 1719 m; the same mast
  subtending 4 small marks at 4× (4 × 0.25° = 1°) gives the same answer.
- A speed-estimate hint (p. 40) notes that range errors propagate strongly into the speed
  measurement; see [Speed](#speed-p-40).

### Angle on bow (p. 39–40)

- Definition: the **bearing at which the target would see the U-boat**, i.e. it expresses
  the target's course relative to the boat.
- **Diagram (p. 39):** a target ship drawn heading "up" with a dashed line extending its
  course ahead of the bow; a U-boat lies off to one side (lower right in the drawing); a
  dashed line of sight joins target and U-boat; the arc between the target's course line
  and the line of sight is labelled "Angle on Bow". So AOB is measured at the target, from
  its bow toward the observer.
- Notepad AOB page: click the notepad's AOB section; it shows the AOB tool. **Drag the
  outer-ring icon** (which stands for the submarine) to the correct position, then **tick
  the box in the lower right corner**.
- Methods for obtaining the value:
  1. **Visual estimation** — fastest but quite inaccurate; the Recognition Manual's AOB page
     helps produce a reasonable value quickly.
  2. **Matching course** — slower and harder but more accurate: steer until the lateral
     separation between the two ships stays constant and both head the same way (parallel
     courses), then
     ```
     AOB = 180° − bearing
     ```
     *(our note)* with `bearing` = relative bearing of the target from the boat's bow.
     Example: target on the boat's beam at 90° → AOB 90°; target bearing 30° → AOB 150°.
     The manual does not say how port/starboard sides are distinguished.

### Speed (p. 40)

- Notepad **Speed** section: it takes timed sightings (**range + bearing**) of the target;
  combined with own speed and course, it derives the target's speed.
- Procedure:
  1. **Left-click the clock icon**: takes the first sighting and starts the timer. The target
     should preferably be **locked** at this moment.
  2. Wait — a **longer interval is better**.
  3. **Left-click again**: ends the measurement and shows the result.
  4. **Tick** the result if satisfied.
- Hint: this method depends heavily on accurate **range**; implausible ("off the scale")
  speeds mean the range should be rechecked.
- Alternative 1 — **match speed and course**: adjust own course and speed until bearing
  *and* range to the target stay constant; the boat then runs parallel at the target's
  speed, and that speed can be entered **directly into the TDC**.
- Alternative 2 — **estimate** from recognition-manual data, visual observation and
  experience.
- *(our note)* Implied model for the clock method: two fixes (range r₁, bearing b₁ at t₁;
  r₂, b₂ at t₂) converted to positions relative to the boat, corrected by the boat's own
  displacement over Δt from its course and speed; target speed = target displacement / Δt.
  The manual gives no explicit formula.

## Sending data to the TDC (p. 40)

- When range, AOB and speed are complete they must reach the TDC.
- Lower difficulty: happens automatically along with data collection, as the crosshair passes
  over a target.
- **Historical** difficulty: the player sends each value by **ticking it on the notepad**.
- **Reset (X icon on the notepad):** resets TDC and data. Among other effects it sets the
  TDC's **Target Speed dial to 0**, which turns the optic into a **point-and-shoot** sight:
  until new data arrive, torpedoes are fired along the bearing the current optic points at.
- Data age: even for a non-manoeuvring target, AOB and range change over time, so collected
  data degrade quickly. However, **once entered, the TDC automatically corrects AOB for any
  change in target bearing** (as the optic is moved). *(our note)* This implies the TDC keeps
  the target's true course (derived from AOB and bearing at entry) and recomputes
  AOB = f(course, current bearing). The manual does not say whether range is also propagated.

## Advanced settings (p. 41)

The manual tells advanced players to also consider the following:

### Torpedo running depth
- Choose depth together with the detonation method.
- For a **magnetic ("MZ") detonation**, the torpedo should pass **directly under the keel**:
  set depth = **Draft (from the Recognition Manual) + 1–2 m**.
- Large waves can change the ship's effective draft considerably.
- If the torpedo runs too far below the hull, the pistol may **fail to sense the ship's
  magnetic field** (no detonation).
- Dial range and the 3 m minimum: see `torpedoes.md` (TDC torpedo data panel, p. 20).

### Detonation method (pistol)
- The torpedoes have combined pistols, triggered by a frontal **impact** with a solid object
  or by sensing the **magnetic field** of a ship passing overhead.
- Two settings: **Impact Only** and **Magnetic + Impact**.
- A detonation **under the keel** vents the whole blast into the ship and cripples it; even a
  **battleship can be sunk by one such hit**. Only the magnetic part of the pistol can
  produce this effect.
- Main drawback of magnetic: **poor reliability**, shown as **premature detonations** from
  over-sensitive, insufficiently tested mechanisms; worse in **bad weather** and in
  **specific zones of the globe** (the manual does not name the zones).
- Reference to the torpedo armament section (see `torpedoes.md`).

### Running speed (steam torpedoes)
Steam torpedoes ("T1 and relatives") have selectable speed, which also changes range:

| Setting | Speed (kt) | Range (hm) | Range (m) |
|---------|-----------|------------|-----------|
| Slow | 30 | 125 | 12,500 |
| Medium | 40 | 75 | 7,500 |
| Fast | 45 | 50 | 5,000 |

**Inconsistency:** the historical section (p. 50) gives the fast setting as **44 kt**;
pp. 20 and 41 give 45 kt. Ranges agree.

### Pattern-running and guided torpedoes (p. 41)
- Introduced because stronger Allied ASW made close approaches hard; firing from greater
  range makes misses more likely.
- Pattern runners: after a miss on the initial run, they follow a trajectory which, with a
  proper shot set-up, makes it likely the target or another convoy ship is eventually hit.
- Acoustic guidance: the torpedo tracks the target itself, cancelling small aiming errors.
- Settings and behaviour: see `torpedoes.md`.

## Tube selection (p. 42)

Can be done **at any point** in the attack. Three questions:

1. **Bow or stern shot?** Other things equal, keep the torpedo's **gyro-angle turn as small
   as possible**. Gyro-angle limits: **±90° at the start of the war, ±135° later** (the
   manual gives no switch-over date).
2. **Which torpedo?** Reloading before the attack is impractical (slow), so the **current
   loadout** decides the tube. Loaded types are shown on the **Weapons Status panel**.
3. **More than one torpedo?** Large targets may need several hits, as a **salvo (fan shot)**
   or a **succession** of single shots.
   - Aim each torpedo at a **different point** on the target — e.g. under the mast, at the
     funnels, or any other perceived weak spot.
   - Successive single shots: aim each by placing the optic crosshair on the desired impact
     point; the TDC simply takes the **current bearing** as the aim point, giving very
     precise shots.
   - Salvo spread, quick method: point the optic at both **ends of the desired impact zone**,
     note the **bearing interval** between them, and enter that interval as the **spread**
     in the TDC.
   - Salvo to guarantee a hit on a possibly manoeuvring target: set the spread to cover
     **all routes the target could take**, taking its forward motion into account as a
     factor in how far it can manoeuvre.

## Attack (p. 42)

- Ready to fire. To save time and avoid last-moment data changes spoiling the shot, **start
  opening the tubes before acquiring the data**.
- Final check before firing — rules of thumb:
  - other things equal, **shorter range is better**, provided the **arming distance** is met
    (no figure given in the manual);
  - **higher torpedo speed** → less chance the target evades;
  - the closer the target **bearing is to 0°** (to **180° for stern shots**), the less
    range-estimation errors matter;
  - best to attack from **abeam (AOB ≈ 90°)**.
- *(our note)* Rationale implied by the bearing rule: with a near-zero gyro angle the
  torpedo runs almost along the line of sight, so a range error shifts the intercept point
  mainly along the torpedo track rather than across the target.

## Multiple-target (convoy) attacks (p. 43)

- Historical framing: night-time surface attacks on convoys were the primary U-boat method.
- Key fact: **all ships in a convoy share course and speed**. Having solved these for one
  merchant, the boat can quickly attack many targets, limited by torpedo loadout.
- For a non-manoeuvring target the TDC continuously corrects AOB from the bearing sent by the
  optic (pure calculation, since the course is constant). Pointing the optic at **another
  ship on the same course** therefore also yields a correct AOB automatically.
- *(our note)* Range is not mentioned; presumably it must be re-measured per target.

## Implementation-relevant summary *(our note)*

- Inputs per target: range, AOB, speed (+ optic bearing continuously). Per torpedo: depth,
  pistol mode, speed (steam), pattern settings (pattern types), single/salvo, spread.
- TDC derived outputs: gyro angle (feedback only), with a clamp of ±90° or ±135° by period.
- Difficulty flag: automatic target data on crosshair pass vs fully manual (Historical).
- Reset → target speed 0 → straight shot along optic bearing.
- AOB auto-update from bearing changes, applicable to any target sharing the solved course.
