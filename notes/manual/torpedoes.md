# Torpedo types and behaviour

| | |
|-|-|
| **Status** | Confirmed (stock manual); in-game behaviour still to be observed |
| **Provenance** | Stock English game manual: TDC torpedo data panel p. 20 (sheet 11), attack chapter p. 41 (sheet 21), torpedo armament section pp. 50–52 (sheets 26–27), text and page images, read 2026-12-11. Paraphrased, not copied. Sections marked *(our note)* are our own interpretation. |

The armament section (pp. 50–52) is written as history; the rules a simulation would need are
extracted here. How to use the settings in an attack: `torpedo-attacks.md`. Full TDC station
layout: `attack-stations.md`.

## Torpedo settings on the TDC (p. 20)

From the TDC station's description (the end of the dial list and the torpedo data panel):

| Control | Values / behaviour |
|---------|--------------------|
| **Gyro-Angle** | Feedback only; shows the resulting firing solution (not settable). |
| **Salvo switch** | Single shot (one tube) or salvo (several tubes); availability depends on the boat. |
| **Tube selection** | Lamp board at screen top (same as periscope/UZO) or historical rotating knobs. Only the knob for the current mode (salvo or single) is shown. **Salvos must be selected with the knob.** |
| **Spread angle** | Shown and set when a salvo is prepared: the fan angle covered by the torpedoes. |
| **Pistol** | **I** = impact only; **M** = magnetic plus impact. |
| **Depth** | Dial **0–25 m**; set it with regard to pistol mode and the ship's draft from the Recognition Manual. **Actual minimum running depth is 3 m** (*(our note)* so dial values 0–3 m presumably all run at 3 m). |
| **Torpedo speed** | Steam torpedoes only: slow **30 kt**, medium **40 kt**, fast **45 kt**. |
| **FaT/LuT settings** | When a pattern torpedo is loaded in a tube, a **green button** appears on top of that tube's status lamp. Pressing it swaps the dials to **Straight Run**, **Second Gyro Angle**, **Pattern Leg**, **Pattern Angle**; pressing again returns to the normal dials. |
| **Fire button** | Launches the selected tube(s). Shortcut **Enter**. |

## Types

| Type (model) | Diameter | Drive | Speed / range | Wake | Other stated facts | Page |
|--------------|----------|-------|---------------|------|--------------------|------|
| T I (G7a) | 533 mm | steam | slow 30 kt / 12,500 m; medium 40 kt / 7,500 m; fast 44 kt (p. 50) or 45 kt (pp. 20, 41) / 5,000 m | highly visible | doctrine: use only at night where possible; speed selectable | 20, 41, 50 |
| T III (G7e) | not stated | electric | 30 kt / 5,000 m | essentially wakeless | batteries need **pre-heating** to reach maximum range | 50 |
| T IIIa | not stated | electric | 30 kt / 7,500 m | wakeless (electric) | improved T III, developed **1942** | 50 |
| FaT (I) | – | fitted to both T I and T III bodies | not stated (as base torpedo) | as base | pattern runner, limited programmability (see below) | 52 |
| FaT II | – | electric | not stated | wakeless | runs a **circular** pattern after its initial run; meant for **defensive shots at escorts** | 52 |
| LuT | – | electric | not stated | wakeless | improved pattern runner; harder to program; **second gyroscope** for more flexible targeting; **only about 70 built** | 52 |
| T V | – | electric (based on T III) | **24.5 kt / 5,750 m** | wakeless (electric) | acoustic homing; speed reduced to cut self-noise (with longer range as side benefit) | 52 |

Notes and uncertainties:
- **T I fast speed:** 44 kt (p. 50) vs 45 kt (pp. 20, 41) — conflict; ranges agree.
- **FaT drive:** the manual says FaT guidance went on both the T I and the T III; it calls
  FaT II electric and says FaT I would run "until out of steam" (possibly figurative). It
  does not state explicitly whether in-game FaT I is steam, electric or both.
- The manual does not give in-game availability dates for any type except "1942" for T IIIa.
- "T1 and relatives" (p. 41) are the steam types with selectable speed; which relatives
  (e.g. steam FaT) is not listed.

## Guidance (p. 51)

- Basic straight runners (T I and T III): a **mechanical depth keeper** plus a **gyroscope**;
  in principle the torpedo holds a straight course at fixed depth until it hits something or
  its energy runs out.
- Gyro angle limits for the initial turn: ±90° early war, ±135° later (p. 42, see
  `torpedo-attacks.md`).

## Pistols (pp. 20, 41, 51)

- Two detonator types, combined in the torpedoes: **impact** (contact, triggered by frontal
  impact on a solid object; the historical design used "whiskers" on the nose) and
  **magnetic influence** (triggered by the ship's magnetic field above the torpedo).
- Magnetic design intent: the torpedo passes **under the keel** and detonates there, causing
  catastrophic structural damage; in-game, an under-keel hit vents the full blast into the
  ship and can sink even a battleship with one hit (p. 41).
- Settings: I (impact only) and M (magnetic + impact).
- Depth for magnetic: draft + 1–2 m; too deep → field not sensed (p. 41).

## Failure modes (pp. 41, 51)

Historical problems described on p. 51 (resolved progressively during the early months of
the war by redesigned torpedoes):

| Fault | Effect | Historical workaround |
|-------|--------|-----------------------|
| Faulty depth keeper | torpedo runs **deeper than set** | crews ordered to set depth **0** until a fixed mechanism arrived |
| Over-sensitive magnetic pistol | **premature detonation** once the torpedo has **armed** | magnetic pistols disabled, impact only, until a new pistol came; many commanders kept disabling it afterwards |
| Impact pistol ("whiskers") fault | failure probability **increases as impact angle departs from 90°** | – |

In-game statements (p. 41): magnetic pistols are unreliable (premature detonations),
especially in **bad weather** and **certain regions of the globe**; too great a depth below
the hull can leave the magnetic pistol untriggered. *(our note)* The manual does not say
whether the early-war depth-keeper and impact-angle faults are simulated, nor how
reliability changes over time.

- Arming: torpedoes arm after some run distance (p. 42 "arming distance", p. 51 "once the
  torpedo had armed itself"); no figure is given.

## Pattern-running torpedoes (pp. 41, 52)

Purpose: run normally for an initial distance, then, if nothing was hit, switch to a search
mode that advances along the convoy's track to find another target.

### FaT (Federapparat) — ladder pattern
1. **Initial straight run** under gyro control; its length is **set by the torpedo officer**
   and is meant to carry the torpedo into the middle of the convoy.
2. If no hit: a **180° turn**, to **port or starboard** (selectable), running back to search.
3. If still no hit: run a leg of **800 m or 1,600 m** (selectable), then another **180° turn
   in the opposite direction**.
4. Repeat step 3 until a hit or until the torpedo's energy runs out.
- Result: a pattern like the **rungs of a ladder**, designed to advance at a fixed speed
  along the convoy's direction of motion.
- Ideal firing position: boat close to **directly abeam of the convoy**, firing **across**
  the convoy's path.
- *(our note)* Mapping to the TDC dials (p. 20): Straight Run = initial run length; Pattern
  Leg = 800/1,600 m leg; Pattern Angle = presumably the turn direction/geometry; Second Gyro
  Angle = presumably the LuT's second-gyro heading. The manual does not define these dials
  individually or give their ranges.

### FaT II — circular pattern
- Electric. After its initial run length it runs a **circle**. Intended as a defensive
  weapon against **escorts**. No dimensions given.

### LuT
- Designed to overcome FaT I limitations; electric (wakeless).
- Guidance harder to program, with a **second gyroscope** giving more flexible targeting.
- About **70** produced (historical). No pattern geometry given.

## Acoustic homing — T V (pp. 41, 52)

- Based on the T III; top speed cut to **24.5 kt** to reduce **self-noise** (a persistent
  problem for acoustic seekers); range becomes **5,750 m**.
- Steers towards a ship's engine noise, which removes small aiming errors and defeats the
  target's evasion.
- Limitations:
  - needs a fairly loud engine: practical only against targets doing **12–15 kt or more**;
  - easily drawn off by **decoys**;
  - the seeker is as likely to **acquire the firing U-boat** as a target, so the standard
    practice was to **dive after firing** (historically this also hid the result from the
    commander, leading to exaggerated success claims);
  - historical effectiveness probably only about **30 %**.
- Intended to keep **escorts** occupied safely.
