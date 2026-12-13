# Heavy storm (user screenshots)

| | |
|-|-|
| **Status** | Likely: visible facts are certain, but the install (stock or modded) and settings were not recorded |
| **Provenance** | Three screenshots of the running original game from the user's own play (user observation 2026-12-11, 960×720, 4:3). Local copies: `tools/local/observations/2026-12-11/storm/storm_1.jpg` to `storm_3.jpg` (not in git). |

The HUD layout matches the stock observations (`../ui/hud.md`: officer portraits, three-line
message log, three dials with `Kts` / `stb|Port` / `m` readouts, digital clock bottom right),
so the interface is stock or stock-like. Whether the water/weather rendering is stock cannot
be told from the images. Compare with the stock captures before treating it as the stock look.

## Shots
| Shot | View | Clock | HUD state |
|------|------|-------|-----------|
| `storm_1` | Bridge, surfaced, two lookouts in rain hats and oilskins in the foreground; a British destroyer (white ensign) very close on the left | 21:49 | 14 kn, rudder 2° starboard, 3 m; log reports torpedo-tube and bow-torpedo damage; event-camera inset open bottom left (dark, close button) |
| `storm_2` | Bridge camera with no crew in view, looking over the bow; an escort ploughing into a wave ahead | 21:57–21:58 | 15 kn, rudder 7° port, 11 m; log: sound operator reports no contact, repairs, "All stop" |
| `storm_3` | External camera behind and above the U-boat: the surfaced boat pitching bow-up on a swell, an escort beyond it with dark smoke | 21:57 | 5 kn (slowing after "All stop"), rudder 0, 7 m |

## Rendering
- **Sky:** uniform flat overcast, blue-grey, almost no gradient from top to horizon
  (sampled RGB ≈ 80, 85, 97 at the top and ≈ 78, 83, 94 at the horizon). No sun, no cloud
  structure, no lightning visible. Light level is dusk-like at 21:49–21:58.
- **Rain:** long thin semi-transparent white streaks, slanted (wind direction), fairly dense,
  drawn over the whole 3D view (in front of the ship and crew), not over the HUD. Streak
  length varies; they look like screen-space or camera-attached particles (our note).
- **Sea state:** very large, steep swells with breaking crests; wave height clearly above
  the bridge level of the escort; several wave scales (long swell + choppy secondary waves).
  - Colour dark slate grey-blue, sampled ≈ 35–45, 41–46, 45–50 mid-distance; wave faces
    facing the viewer show a lighter, translucent teal-green tint near the crests (light
    passing through the wave).
  - **Foam:** large irregular white foam patches and streaks lying on the water surface,
    stretched along the wave slopes, brighter near crests; whitecaps on crests.
  - No visible sky reflection or specular highlight (overcast).
- **Fog/haze:** visibility reduced; the horizon dissolves into grey haze of nearly the sky
  colour; distant wave crests appear as silhouettes against it.
- **Ships in the storm:** the escort pitches visibly with the waves (bow lifted on a crest);
  a big white spray/bow splash where the bow meets the wave; funnel smoke is dark and blown
  sideways by the wind. Ship lit flat and dull, no specular, no shadows.
- **The U-boat in the storm (`storm_3`):** surfaced, bow lifted high on a swell with the
  stern in a trough; a white splash ring where the hull meets the water; the boat's colour
  merges with the sea at this light level (sky ≈ 78, 80, 90; sea ≈ 53–58, 58–63, 64–67).
  Large foam fields cover the foreground wave faces. Rain streaks are drawn over the external
  view as well.
- **Crew models on the bridge:** foul-weather gear (rain hats, oilskins), lit by the same dull
  ambient light; texture detail high on faces.
- **Gameplay hints visible:** damage to tubes while surfaced in heavy seas (cause not shown);
  hydrophone reports no contact although an escort is close — consistent with sound sensors
  degrading in storms (our note, unverified).

## Comparison with our data notes
- Weather type 2 in `EnvColors` (`notes/formats/env.md`) is overcast with zero direct sun in
  the mod packs; the flat lighting here fits an overcast weather entry.
- Wind/wave parameters in missions (`notes/manual/mission-editor/mission-parameters.md`: wind
  0–15 m/s) — these shots presumably show the upper end.

## Open questions
- Stock or modded water? Repeat with a recorded install (stock, and OAE/GWX) in the same weather.
- Rain particle system: count, length and angle vs wind speed; does rain draw underwater/inside?
- Foam: texture-based on wave slope, or simulated? Wave model (spectrum, height vs wind).
- Exact fog distance in storms.
