# 0008 — Aspect ratios and 2D UI scaling

**Status:** Accepted (2026-12-11)

**Context:** The original renders for 4:3 displays (the user's install runs at 1920×1440 with
the compatibility fix). Its 2D interface (menus, HUD, station screens, gauges, maps) is
bitmap art laid out for a fixed 4:3 screen; a menu layout file named for 1024×768 suggests
that is the authored size (`notes/data-layout.md`, Likely). OpenSH must run well on modern
displays.

**Decision:**

## Supported displays
- Any aspect ratio from **4:3 to 21:9** is supported. 4:3, 16:10, **16:9** and **21:9**
  (2560×1080, 3440×1440) are the required test targets; 32:9 should work but isn't a goal.
- Any resolution; HiDPI aware. Nothing may stretch non-uniformly.

## 3D views
- **Hor+**: the vertical field of view is fixed per view (taken from the original's 4:3
  values); wider screens see more horizontally. No cropping, no stretching.
- Optical views (periscopes, binoculars, UZO) keep their circular optic and reticle; the
  optic is sized by screen height and the area around it is masked/decorated, so optics,
  zoom and stadimeter maths behave exactly as at 4:3.

## 2D interface
- Layout works in the data set's **reference canvas** (the original's coordinates): 4:3
  1024x768 for stock, 16:9 1920x1080 for OAE and GWX, which keep the stock file name
  (`notes/formats/menu-ini/README.md`, amended 2026-12-12). The canvas is a property of the
  loaded data (per page where a mod mixes both), never assumed from the file name. Each element is
  scaled **uniformly** by `screen height / reference height` (plus a user UI-scale setting)
  and **anchored** to a screen edge, corner or the centre, so HUD panels sit at the screen
  edges on wide displays instead of floating in a 4:3 box.
- Full-screen 2D screens (menus, TDC, crew management, nav-map frame) are centred at their
  canvas aspect (4:3 stock, 16:9 for the mods);
  the side areas are filled with matching extended backgrounds (e.g. widened menu
  artwork, darkened/blurred continuation of the background), never black bars by default.
  The navigation map is not a fixed image: it uses the full width and simply shows more
  area.
- The anchoring of each original element is data in OpenSH (a per-screen layout
  description we write), not guessed at run time.

## Making the old 2D art look good at high resolution
Preference order for each element:
1. **Redraw procedurally at native resolution** where the element is geometric: dial
   scales and needles, reticles, grid lines, map plotting (lines, symbols), bars and
   frames. Shapes/positions come from the original art and data; drawing is ours (vector /
   SDF shaders, analytic anti-aliasing).
2. **Text** with signed-distance-field (MSDF) fonts so it stays sharp at any scale; match
   the original's look as closely as possible.
3. **Bitmaps** (backgrounds, photos, portraits, icons): high-quality sampling — mipmaps,
   premultiplied alpha (no dark halos), proper sRGB handling, bicubic/Lanczos-style
   upscaling with mild sharpening, optional edge-aware upscaling filter in the shader.
4. Optional, later: an **offline upscale cache** generated locally from the user's own
   data (never committed or distributed), used when present.
- Pixel-exact 1:1 scaling stays available as a setting for purists.

## Verification
The headless runner (ADR 0006) renders every UI screen of every data set at 4:3, 16:9 and
21:9; screenshots
are compared against each other and against observations of the original at 4:3.

**Consequences:** `opensh-ui` needs an anchor-based layout system and a vector/SDF drawing
path from the start; each original screen needs a layout description. More work than plain
stretching, but it is what makes wide screens usable.
