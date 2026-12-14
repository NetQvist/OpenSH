# Periscope and tower against the water; the depth gauge's datum (as observed)

| | |
|-|-|
| **Status** | Confirmed (observed) for what is stated, approximate figures; interpretation marked "(our note)" |
| **Provenance** | The observer, 2026-12-13, from play on the stock game, Type VIIC unless stated. Reported as figures, no screenshots in the repository. |

## Figures
- Surfaced the boat draws about 4½ m.
- At 12 m on the depth gauge the surfaced waterline mark sits about 7½ m under the surface.
- The top of the conning tower stands about 6 m above the waterline surfaced; at periscope
  depth it is about 1½ m under water: nothing of the boat shows.
- Coming shallower, the tower top breaks the surface at about 10½ m on the gauge.
- Attack periscope housed: the head about level with the bridge, about 5 m above the
  waterline mark. Fully raised (5 m more) about 10 m above it, so about 2½–3 m clears calm
  water at periscope depth: "a thin pole about half as tall as the tower would be if
  surfaced".
- A third raised leaves about 1 m out.
- Observation periscope (stock): the same 5 m travel, a little further aft; it shows about
  the same.
- A swell of 1–2 m often dips the scope under.

## What this shows (our note)
- The gauge reads the keel: its zero lies the surfaced draught (about 4½ m) below the
  surfaced waterline (12 − 7½ = 4½). It is not the data's `SurfaceDepth` (VIIC 5.8 m).
- The earlier observation "a surfaced VIIC reads 6 m" (`orders.md`, `diving.md`; by an agent
  playing the original stock game, 2026-12-12) was read 30–60 s after surfacing from
  periscope depth, in a mission with a seaway (the gauge swinging 4–6 m in the same
  session). The calm-sea runs of the same day read the draught: VIIC 5 m at a standstill
  and at flank, IXC 5 m and IIA 4 m at flank (`notes/content/units/boat-handling.md`). So the
  freshly surfaced boat rides about 1–1½ m deeper than her draught for a minute or more;
  speed (squat, the bow wave) does not change the reading.
- With the model's figures (stock VIIC hull keel 4.53 m below the waterline, tower top
  5.72 m above, housed attack head 5.26 m, travel 5 m): at 12 m on the gauge the raised
  head clears calm water by 2.8 m, the tower top is 1.75 m under and breaks the surface at
  10.25 m. A third of the linear travel would leave the head 0.5 m under, so "a third
  raised" does not match a linear raise of the drawn head (open).

## Not yet observed
- The gauge every 10 s for several minutes after surfacing in a calm sea.
- The head against the water at each raise step at periscope depth in a calm sea.
- The same figures on another class (IIA, IXC, XXI) and in a mod pack.

## OpenSH use
`src/crates/opensh-sim/src/physics/params.rs` (`Depths::keel`, `Depths::datum`),
`src/crates/opensh-sim/src/data.rs` (`model_keel`); test `real_periscope_head_at_periscope_depth`
(`src/crates/opensh-sim/tests/it/real_submarines.rs`); `documentation/simulation/depth.md`, "Depth
datum".

## In a seaway (the observer, 2026-12-13)
Requests and remarks from playing OpenSH, with the original in mind; no figures.
- The wave motion matters on the surface: a surfaced boat should feel big waves (heave,
  pitch, roll, the bow burying and lifting); "the boat does not seem to be affected by huge
  waves that much" (of OpenSH at the time).
- Submerged the boat should not be affected by the waves: no wave motion of the hull at
  periscope depth or deeper. The periscope's view of the waves stays; a head washed over
  in a big sea is a matter of the periscope, not of the hull.
- "The periscope should be very hard to use with heavy waves due to them covering it at
  times."
- In the original a surfaced boat in a storm rides the swell and takes green water over
  the bow at times; the sea never forms a solid hump of water over the whole casing (of
  an OpenSH picture that showed one in very heavy waves).
