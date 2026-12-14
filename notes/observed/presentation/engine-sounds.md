# The own boat's engine, screw, wake and wave-lap sounds

| | |
|-|-|
| **Provenance** | The observer, 2026-12-13 (account in words, from play of the original); sound names, files, volumes and pitches from the sound definition table (`.sdl`) of all three sets (stock, OAE, GWX); rated revolutions from each boat's `.sim` (`Propulsion.eng_rpm`, `E_propulsion.eng_rpm`). |
| **Confidence** | Likely (the observer's account; figures approximate). Curve shapes between the given points are *our choice*. |
| **Code** | `opensh_gamesound::sound_map::{OwnBoat, OwnLoop, engine_pitch, engine_volume}`, `opensh_gamesound::audio` (`own_loop`); the snapshot's `PlayerView::{on_diesels, shaft_share, rated_rpm, hull_under_depth}`. |

## The loops (sound table, all three sets)
All loop, 3D, recorded pitch 1.0. Volumes (stock / OAE / GWX): `…Engine.DieselEx` 95 / 95 / 95,
`…Engine.DieselUw` 98 / 98 / 98, `…Engine.ElectricEx` 100 / 100 / 100, `…Propeller` 100 in all,
`Submarine.Shipwake` 94 / 86 / 93 (OAE radii 4–15 m, else 24–1000 m), `Submarine.WaveLap` 90 in
all (radii 25–200 m). OAE adds `7DD_Engine.DieselEx` and `9DD_Engine.DieselEx` (volume 100).
The stock VIIC's sound file gives every channel gain 1 in every place.

## The observer's account (2026-12-13)
- One engine loop at a time: DieselEx (diesels, heard outside or on the bridge), DieselUw
  (diesels, camera under water), ElectricEx (motors). The screws always run alongside the engine
  loop. Shipwake: bow wave and wake. WaveLap: waves slapping the hull.
- Pitch follows propeller revolutions, not speed through the water: a smooth climb, about 2/3
  of the recorded pitch at dead slow, exactly the recorded pitch at the engine's full rated
  revolutions (`eng_rpm` of that engine; stock VIIC 480 diesels, 290 motors).
- Volume barely changes: about 90 % at a crawl to about 98 % at full revolutions; below a few
  rpm it cuts out (all stop is quiet). The screws use the same pitch and volume.
- Since the plants have their own rated revolutions, Ahead Standard on the motors sits at a
  similar relative pitch to Ahead Standard on the diesels.
- Past the rating the pitch would keep climbing, to about 1.45× at twice the rated
  revolutions; a boat seldom runs much past her rating, so that range is rarely heard.
- A new speed rung does not step the note: it slides over several seconds as the shafts
  spin up or down, settling long before the boat reaches her new speed (the speed through
  the water lags well behind). Astern sounds like ahead at the same revolutions.
- Inside the boat everything is muffled, at about 86 % volume. Outside above water the engine
  fades as the boat goes deeper and is silent once the hull is fully under; rain on the sea
  joins if raining. Outside under water: the underwater diesel loop, slightly softer. The wake
  fades as she goes down, gone by about 6 m. Lying still near the surface (under about 5 rpm,
  shallower than about 7 m) the wave lap takes over, louder the shallower.
- Diving: tanks flood and the dive sounds play (alarm and dive sequence; about 10 s of siren on
  a crash dive; then flooding). As the hull goes under the "going under" sound plays and the
  outside engine noise fades and stops. About 5 s after fully submerged (10–15 s after the hull
  goes under) the diesels stop and the motors take over: the diesel loop stops and the electric
  loop starts at once, no crossfade, the pitch jumping to the motors' scale. Surfacing: the
  "surfacing" sound plays; the diesels come back only once she is fully up, about 8 s after
  the hull clears, switching back equally at once.

## OpenSH's reading (our note)
- Relative revolutions = the shafts' revolutions (the simulation's `shaft_rpm`: throttle ×
  the plant's power share × its `eng_rpm`, a second behind) over the `eng_rpm` of the plant
  driving (`diesels_running`); Ahead Slow is the telegraph's 0.40. Pitch = 0.45 + 0.55 ×
  share (a line through 0.67 at 0.40 and 1 at 1), held at 0.67 below it (the idle floor),
  past 1 rising 0.45 per rating to 1.45 at 2 and held beyond (*our choice* of shape).
  Astern equals ahead and the note follows the shafts' spin-up, not the hull's speed.
  Volume 0.90 + 0.08 × share, 0 under 3 rpm (*our choice* for "a few").
- Through the change from the diesels to the motors (the observer, 2026-12-14,
  `notes/observed/handling/dive-sequence.md`, "the changeover") the note falls with the
  shafts to the idle floor of about 2/3, is silent as they nearly stop (under 3 rpm), and
  rises with the motors' revolutions; surfacing it slides from the motors' revolutions to
  the diesels' as the shafts spin up. This replaces the earlier account's pitch jump at the
  switch: the loops still switch at once, but at near-still shafts.
- Depths are the keel gauge: the engine's outside fade runs from the surfaced keel to the keel
  depth with the tower under; the wake fades from the surfaced keel to 6 m (at least 1 m below
  the surfaced keel); the lap under 5 rpm and above 7 m (at least 2 m below it), 1 surfaced → 0
  there. Underwater diesels 0.9 (*our choice* for "slightly softer"); motors heard from under
  water at full. Inside: every own loop × 0.86, low-passed by an occlusion of 0.5 (*our choice*).
- The switch between engine loops fades over 0.02 s (only against a click).
