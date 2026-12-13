# External view as a rendering reference

| | |
|-|-|
| **Status** | Confirmed (observed) for what is visible; interpretation marked "(our note)" |
| **Provenance** | User screenshots of the running original game, 2026-12-11, 1920×1440, analysed 2026-12-11. Screenshots: `tools/local/observations/2026-12-11/exterior-view/` (local only, not in git). |

Eight screenshots, referenced by timestamp. All show a German boat leaving or sitting in a
harbour basin/dry dock with cranes (a base scene, not open sea), in the free/external camera
("EXTERNAL VIEW" label top-left). Time on the HUD clock 13:48 (daylight). Compared with
`notes/manual/player-interface.md` (external camera). Open-ocean rendering is therefore only
seen indirectly; the sea close-ups are inside the harbour basin. For open-sea reference see
also the museum shots in `../ui/museum.md` (overcast open water, horizon, wake).

## Shot list
| Time | Content |
|------|---------|
| 19-25-40 | Camera high above the water looking down; boat submerged (9 m), wake band, seagulls, concrete quay blocks at the edges. |
| 19-25-44 | Camera low on the quay looking down the basin toward cranes and brick buildings; boat not visible. |
| 19-25-50 | Camera just above the water, looking along the surface toward the light: strong glare. |
| 19-25-53 | Camera underwater beside the boat at 8 m; surface seen from below. |
| 19-26-00 | Boat surfaced and moving in the basin, crew on the bridge, wake and bow spray. |
| 19-26-04 | Pause menu ("GAME PAUSED"), scene darkened. |
| 19-26-06 | Pause menu, Save dialog open. |
| 19-26-11 | "Game saved successfully!" paper dialog with OK. |

## Camera
- 19-25-40: elevated top-down-ish view, ~30-50 m above the surface (our note: estimate from
  boat size), the boat is under it. The camera follows/looks at the boat: an orange
  ring/arrow marker is drawn on the water ahead of the boat position (see HUD).
- 19-25-44: camera ~15-25 m up on the quay edge looking horizontally with ~60-70 degree
  horizontal FOV; strong perspective on the cranes (wide-angle look).
- 19-25-50: camera ~1-3 m above the surface.
- 19-25-53: camera below the surface at about boat depth, looking up at the hull's side.
- 19-26-00: camera ~10 m above water, behind and to the side of the boat, looking along the
  boat toward the basin mouth.
- The manual says the camera is free, from +50 m to -300 m; the high, low-surface and
  underwater positions here are consistent with that (confirms). Camera passes through
  the water surface (shots 19-25-50 to 19-25-53) with a clear above/below change.

## Sea surface
- **Colour**: dark blue-green/teal, desaturated; near-black teal in shadowed or deep areas,
  mid blue-grey at distance. Lighter, greyer/whiter toward the glare direction. Basin water
  (19-25-44, 19-26-00) is darker and slightly choppier than the museum open sea.
- **Waves**: multi-scale: broad low swell undulations (tens of metres) overlaid by fine
  ripples/chop (decimetre scale); ripples visible even at distance as fine noise (19-25-44).
  Normal-mapped look, no obvious geometric displacement, but silhouettes at the quay edges
  show small waviness (19-25-50: ragged edge where water meets the concrete block, with
  small wave crests lapping against it). Wave motion is animated (our note: from sequence of
  static frames we cannot tell the speed).
- **Specular / reflections**: at grazing angle toward the light (19-25-50) a broad bright
  grey-white sheen with soft streaky highlights follows the ripple normals; elsewhere the
  water is dark. Sky tint is visible in the sheen (pale grey-blue). No sharp planar reflection
  of objects (cranes, buildings, quay blocks) is visible in the water; the quay block in
  19-25-50 shows a dark smeared reflection/shadow-like band on the water beside it but no
  crisp mirror image (our note: looks like a blurred or screen-space tint, not a
  true planar reflection). Fresnel effect: steeper views (19-25-40) are darker and more
  transparent-looking than shallow views (19-25-50).
- **Transparency**: at 19-25-40 the submerged boat is visible only as a lighter diffuse
  streak; no hull detail. (our note: water is mostly opaque, hull fades by a few metres.)
- **Foam / bow wave / wake**: 
  - Surfaced boat (19-26-00): bright white-grey foam wash along both sides of the hull and
    behind the stern, 2-3 boat widths wide at the stern, with a thin breaking foam arc at
    the bow; foam is a textured, soft-edged semi-transparent mottled layer (flat sprite/decal
    on the surface) and fades into a long streak astern. A white splash cloud at the bow
    (billboard-like puff). In 19-26-04 (dimmed) the bow splash is a white fluffy cloud.
  - Submerged boat (19-25-40): long diffuse pale wake band over the boat with a bright
    centre streak, widening aft; looks like a texture strip aligned with the boat track.
  - Museum shots (see `../ui/museum.md`) show similar bow/stern foam on surface ships.
- **Spray / bubbles**: underwater (19-25-53) many small round bubbles rising near the
  conning tower and behind the stern (billboard dots, 2-5 px), plus a pale cyan cloud of
  turbulence/air behind the screw at right.
- **Shore interaction**: faint ripple lines/lapping along the quay walls (19-25-50, 19-26-00),
  no foam line.
- **Underwater look** (19-25-53): ambient grey-teal fog, lighter toward the surface; the
  surface seen from below as a silvery-grey layer with wave-shaped light bands and
  horizontal streaks; god-ray-like pale streak near the top right. Visibility ~30-50 m
  (the boat's far end fades). The concrete quay wall is visible underwater lower-left as a
  flat dark-grey vertical face fading into blue-grey. The seabed is not visible.

## Sky, fog, horizon
- Sky (19-25-44, 19-26-00): pale blue-grey, fairly uniform, lighter near the horizon, no
  distinct clouds or sun disc visible; a very soft haze gradient. Horizon is low and hazy with
  distant flat land strip (19-25-44) and a thin water strip. (our note: an overcast or hazy
  day; sun direction implied by the glare in 19-25-50 and the lit sides of the boat.)
- Atmospheric haze is mild: buildings 100-200 m away keep nearly full saturation; far land
  turns bluish-grey.
- No visible rain, mist volumes or sea fog.

## Lighting and shadows
- Daylight, warm-neutral directional light with a bright sheen on the water and on the
  boat's wet side. No sharp cast shadows are visible from the cranes or buildings onto
  the quay (19-25-44, 19-26-00); the quay has a dark patch (19-25-44 bottom right) that
  could be a baked or blob shadow/stain. The boat's own shadow on the water is not visible.
- The sea in 19-25-50 shows a darker band beside the quay block that looks like a shadow
  or reflection. Cannot be confirmed.
- Paused view: the whole 3D scene is dimmed and cooled (blue-grey tint, brightness about
  -40 %) behind the menu (19-26-04).

## Models and level of detail
- **Boat (Type VII-like hull; our note: type not stated)**:
  - Surfaced (19-26-00): detailed conning tower with 3 crewmen standing on the bridge (small
    humanoid models), railing, periscope/mast and aerial wires running bow to tower to stern,
    wooden deck planking texture with rust-brown colour, a wide flak gun platform behind the
    tower (not clearly resolved), a red-and-white round marker on the deck (disc or lifebuoy
    shape), free-flooding slots (dark dashes) along the hull side, grey-green hull with
    weathering. Bow has a mast with a white tip.
  - Close underwater (19-25-53): hull plating panels, rivet/seam lines (very subtle
    normal/detail), rust streaks along the top edge, row of dark dash-shaped slots on the
    upper hull, bridge with an open railing, stern with screw guard, rudder and hydroplane
    visible. Antenna wire from tower to bow. Detail is high for the era; textures are
    mid-resolution (blurry at a metre-scale zoom). Light patterns (caustics-like mottling)
    appear on the hull from the surface.
  - No visible hull numbers, tower emblem or national markings are legible on the tower in
    these shots (19-25-53 shows a small red mark on the tower top, too small to read).
- **Cranes and buildings**: low-poly models with hand-painted textures: yellow lattice crane
  jibs with cable and hook lines, blue steel crane bodies with rivets and a legible small
  stencil ("CR-29t", 19-26-00), red-brick blocks with window grids, white-rendered halls,
  chimney tower. Textures are crisp but simple; geometry blocky (flat roofs, boxy walls).
  Small human figures (tiny sprites/low-poly) stand on the quay (19-25-44 right).
- **Quay/dock walls**: grey concrete boxes with a noisy dark texture and stepped edges;
  geometry is crude (large chunky blocks, visible seam gaps).
- **Seagulls** (19-25-40): two white gulls with spread wings, small flat models, not
  animated visibly at this resolution.
- No decals for oil, no floating debris visible.

## Particle effects seen
- Bow splash puff, stern foam, wake strip (above).
- Underwater bubbles (billboards).
- Seagulls (not particles but ambient life).
- No funnel smoke here (U-boat); museum ships show smoke puffs.

## HUD overlaid in external view
- **Top-left label** "EXTERNAL VIEW" in a dark translucent box with white condensed text.
  Present in 19-25-40 only; it is absent in the later shots (it fades after a few seconds,
  our note).
- **Left edge**: a narrow vertical strip of station icons (about 20 px wide, y 0-900),
  greyscale icons for stations (too small to read individually).
- **Bottom bar** (about 245 px tall, y 1195-1440), dark with olive/green tint:
  - Left: 6 crew portrait tiles (officer in cap, second officer, three crew incl. one with
    headset, one grey silhouette placeholder).
  - Centre: message log, white text with timestamp and initials (e.g. "WE:", "SO:", "CE:"),
    newest line in orange; scroll arrows at left. A green submarine silhouette (damage/status
    display) at the top right of this panel.
  - Right: three round gauge dials with brass look: engine telegraph (German labels, dial
    needle on half/ahead), compass with cardinal letters, and a depth gauge ("Tiefenmesser")
    with white second hand; below each a small green button and readouts "7 Kts", "0 Port",
    "9 m" (changing to 8 m and 5 m between shots, so the numeric depth readout follows the
    boat). Far right: time-compression plus/minus buttons, a "P" button and the clock "13:48".
- **World markers**: an orange dashed ring with a small arrow on the water (19-25-40,
  19-25-50), the position of the player boat, shown when the boat is submerged and not
  visible (our note: a locator).
- Mouse cursor: cream paper-arrow.
- Pause screen (19-26-04): left vertical black panel (about 480 px wide, x 90-570) with a
  green underwater light-shaft image at the top, menu items **Options, Save, Continue,
  Exit Patrol, Save and exit** (highlighted orange on hover), an illustration of a sinking
  ship and torpedo at the bottom; "GAME PAUSED" text in outlined type at the centre of the
  3D view. Save dialog (19-26-06): "Edit" text field, a list box with up/down arrows and the
  word SAVE. Confirmation (19-26-11): yellowed paper note "Game saved successfully!" with OK.

## Comparison with the manual
- **Confirms**: free camera reachable, can go above and below sea level, can look at the
  boat from outside, HUD (engine telegraph, compass, depth gauge, officers, message log,
  time controls) as described for the main interface. The manual's 50 m / 300 m limits are
  consistent with the observed positions.
- **New**: the exact look of the external HUD (label, bottom bar layout, gauge styles),
  that depth is displayed in whole metres in the bottom-right gauge readout, the
  pause/save screens.
- **Differs**: none found; the manual does not describe rendering.

## Install state
- No version number, mod pack branding or third-party overlay (FPS counter, launcher) is
  visible. Everything shown (HUD, pause menu) is the standard front end. The boat model is
  detailed; (our note) the harbour scene looks cruder than the boat and may be stock data.
- Savegame confirmation indicates a save was made, so the install is writable and has a
  profile; save name field was empty (19-26-06).

## Open questions
- Is the sea reflection a true environment map or a screen-space effect? Needs shots over
  open water at different sun angles.
- Does the sun cast moving shadows (boat shadow on water), and is there a cloud layer in
  open sea? Only a hazy flat sky seen here.
- How the water surface blends with the quay (stencil or depth fade).
- What wake/foam textures look like at different speeds (only 7 knots here).
- Real draw distance and fog start/end; the horizon here is blocked by buildings.
- Night, rain and storm looks, and periscope-depth surface views, not shown.
