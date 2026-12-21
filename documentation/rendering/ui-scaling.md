# Rendering: low-resolution art on large screens

The data's 2D art (HUD dials, panels, buttons, menu backdrops, map art, bitmap fonts) is
drawn for a 1024×768 canvas and is magnified 1.41× at 1080 lines, 1.88× at 1440 and 2.81×
at 2160 (uniform scale from the 4:3 canvas); many 3D textures are small for
today's close-ups. This file covers what the renderer does about it: the interface's
magnifying filters, crisp text, sharpening of the 3D image, surface detail on textures,
the texture filtering already in place, the measurements behind the choices, and the
proposal for the larger steps not built (an upscaled cache, ML upscaling). The options
are graphics settings (`graphics.md`; the page and keys: `documentation/game/settings.md`,
"Graphics"). Nothing here changes the assets: they always load at full quality and are
never written.

## Options and defaults

| Option (`GraphicsSettings`) | Values | Renderer default | Game default | Why the game default |
|---|---|---|---|---|
| `ui_filter` | `Smooth` (Catmull-Rom), `Edges` (edge-directed), `Pixels` (sharp bilinear) | `Smooth` | `Edges` | the same art with cleaner arcs, rings and diagonals; no ringing; not dearer (below) |
| `crisp_text` | on/off | off | on | same glyph shapes, sharp edges at 1440 and 2160 lines; also the shape fields of glyphs and needles (off: every bitmap drawn as before) |
| `sharpen` | 0–1 | 0 | 0 | a matter of taste; changes the 3D look |
| `surface_detail` | 0–1 (the page: on/off) | 0 | off | adds relief the art does not have; kept opt-in for a faithful default |

The renderer's defaults draw exactly what it drew before these options (headless images
and tests unchanged; the CPU raster `opensh_ui::raster` stays the reference for the
default filter only).

## Interface scale and text size

The player can also change how large the interface is drawn, on top of the uniform scale
from the canvas: the HUD scale (75–200 %), the menu scale (75–100 %) and the message log's
text size (85, 100 or 125 %), all 100 % by default (`documentation/game/accessibility.md`;
placement: `documentation/ui/placement.md`, "Interface scale"). They change only the
quads' sizes and places; the art is magnified by the filters below as at any other scale,
and crisp text and the shape fields keep glyphs and needles sharp at the larger sizes.

## The interface's magnifying filter

Where a quad is magnified (≤ 1 texel per pixel) the 2D layer's shader (`ui2d.wgsl`)
samples level 0 with the chosen filter; minifying stays trilinear over the mip chain.
All filters keep the layer's rules (`ui-backend.md`): `textureLoad` fetches premultiplied
in linear light, clamped to the quad's source window (no bleeding between sprite cells).

- **Smooth**: Catmull-Rom bicubic, 16 fetches (the CPU raster's filter).
- **Edges**: edge-directed after FSR 1 EASU (credits below): 12 fetches round the 2×2
  footprint; the local edge's direction and strength from four bilinear-weighted crosses
  of a perceptual luma (premultiplied colour over mid grey, so edges of alpha count); an
  anisotropic Lanczos-2-like kernel stretched along the edge; the result clamped to the
  four nearest texels' range (no halos). Written with named taps: an earlier version with
  locally indexed arrays cost 4–6 ms per 4K layer on the test GPU (the arrays spill to
  slow memory), the unrolled one less than Catmull-Rom.
- **Pixels**: sharp bilinear: nearest inside a texel, a one-pixel blend between texels.
  For players who want the art's pixels visible; blocky on painted and photographic art.

### Comparison (tracked tools)

`cargo run --release -p opensh-ui --example ui_scaling -- --data ../assets/stock --out
../tools/local/upscale` writes, per sample and screen height (1080, 1440, 2160), a sheet
with one labelled tile per filter at 1:1 and a sheet of the tiles' middles enlarged 3×,
and prints fidelity (the result box-filtered back to the source size, PSNR against the
source over a dark backdrop), sharpness (mean luma gradient per source pixel) and CPU
time. Samples: a dial strip (amperemeter), a gauge face with scale numbers, a
photographic menu backdrop, map art (compass rose), a small and a large line of text in
data fonts. Real pages through the GPU: `cargo run --release -p opensh-ui --example page
-- --data ../assets/stock --page "Page TDC" --height 2160 --gpu --ui-filter edges
--crisp-text --crop 2540,330,380,440 --out …` (`--bench N` adds the GPU time of the
interface pass, the layer redrawn every frame).

Filters compared on the CPU (the same code as the shader where one was built): nearest,
bilinear, sharp bilinear, Catmull-Rom, Mitchell–Netravali (B = C = 1/3), Lanczos-2,
Lanczos-3, Catmull-Rom + RCAS, EASU, EASU + RCAS, xBR 2× (level 1) then Catmull-Rom.

Findings (judged on the 1:1 and enlarged sheets; the numbers rank the same way but differ
little: at 2160 lines PSNR 28.0 Catmull-Rom, 28.0 EASU, 28.6 Lanczos-3, 25.1 bilinear on
the dial strip; nearest scores highest because box-filtering it back gives the source
exactly, which is why fidelity alone cannot pick a filter):

- **Dials, gauge rings, needles, map lines**: EASU gives the cleanest arcs and diagonals
  (Catmull-Rom shows the source's stair-steps on rings at 1440 and 2160), with no ringing.
  xBR also smooths diagonals but posterises gradients; Lanczos-3 is sharper but rings (dark
  halos beside light lines).
- **Photographic backdrops**: Catmull-Rom, Lanczos and EASU are close; EASU is a little
  flatter in fine texture (paper grain). Mitchell and bilinear are visibly soft.
- **Pixel-art scalers (xBR, ScaleFX family)**: they look for exact or near-exact colour
  runs; the interface art is anti-aliased and painted, so they either do nothing or
  posterise. Not built.
- **RCAS after magnification** (FSR 1's full chain, EASU + RCAS): crisper edges again with
  no halos (sharpness 0.139 → 0.159 on the dial strip at 2160 lines, fidelity up too);
  the best-looking result on dials and maps. It needs a second pass over the finished
  interface layer (RCAS reads its neighbours' results), so it is not built yet: the next
  step for the interface, as an option on top of Edges.

### Cost

GPU time of the interface pass with the layer redrawn every frame, 3840×2160, RTX 4090
(Vulkan), median of 10–30 frames (the GPU was shared with other work: ±0.5 ms noise on
the larger page):

| Page | Smooth | Edges | Pixels | Smooth + crisp text |
|---|---|---|---|---|
| Torpedo computer page (dials only) | 0.24 ms | 0.17 ms | 0.08 ms | 0.21 ms |
| Main menu (full backdrop, side extension) | 0.37 ms | 0.29–0.31 ms | – | within the noise |

The layer is only redrawn when the interface changes (`ui-backend.md`), so most frames
pay none of this.

## Crisp text

The fonts are bitmap atlases (`.off` + `.tga`, white glyphs with anti-aliased coverage in
alpha). Magnified bicubically they turn soft at 1440 and 2160 lines. Two ways were
compared (`ui_scaling` text samples):

- **Distance field at load**: the coverage Catmull-Rom-upsampled 4×, cut at one half,
  both sides distance-transformed (Felzenszwalb–Huttenlocher), sampled bilinear and
  re-cut with a one-pixel ramp. Sharp, but 16× the atlas memory and load-time work, and
  its shapes are those of the cut upsampled coverage, so it adds no information.
  A multi-channel distance field (MSDF) keeps sharp corners only when built from vector
  outlines, which bitmap fonts do not have: OpenSH traces them from the coverage (below,
  "Shape fields").
- **Crisp coverage** (built): the bicubic coverage itself re-cut at one half with a ramp
  one screen pixel wide, `a' = clamp((a − ½) · scale + ½)`. Anti-aliased glyph coverage
  changes by about one per texel, so `(a − ½) · scale` is about the distance to the outline
  in pixels: an implicit distance field, at no memory or load cost. Same outlines as the
  distance field; on the samples it looked as good or better (no stair-steps from the
  thresholded upsample).

The shader applies it to unturned quads of atlases the interface marks as fonts (mode 3,
`Renderer::set_ui_texture_text`), only when magnifying; colour is kept. An atlas is marked
when its glyphs are opaque with anti-aliased rims: of its texels with coverage above
0.1, at least 5 % reach 0.85 (`opensh_ui::assets::crisp_text_atlas`). Every stock face
passes but one whose strokes are mostly half transparent (a stencil-like face; re-cutting
at one half would thin it out), which keeps the soft filter. A mod pack's coloured face
with hard alpha passes and is only smoothed.

## Shape fields

The outlines of the glyphs and of the turning pieces (dial needles, pointers) are traced
from the data's pictures at load into multi-channel distance fields
(`documentation/ui/pipeline.md`, "Shape fields", which also lists what gets one and what
keeps its bitmap). The interface hands each texture's fields to the renderer as an atlas
with a table of source rectangles (`Renderer::set_ui_texture_field`, `ui2d::UiField`, at
most `MAX_UI_FIELD_RECTS` = 256 a texture); they sit in the texture's bind group (binding
1 the atlas, RGBA8 linear; binding 2 the table, a uniform of 8 KB; textures without fields
share a 1×1 empty one). The vertex shader looks the quad's source window up in the table
(to 0.02 texel, mirrored or not) and passes the field's atlas position on. With crisp text
on, a magnified quad (footprint below 1) with a field takes its coverage from the field:
the median of the three channels, bilinear and clamped to the rectangle's field, as a
distance in screen pixels through a one-pixel ramp. Its colour is the magnifying filter's
as before, blended toward the texels' straight bilinear colour where the filtered sample
has little coverage (at a restored corner just past the covered texels). Drawn 1:1 or
smaller, or with crisp text off, nothing changes; quads without a field keep crisp
coverage (glyphs) or the plain filter. Art drawn soft (shadows, fading tails, faint rims)
also has a layers block in the atlas, the field's size (red the alpha inside the outline,
green outside; the table row's `zw`, -1 for none, `UiFieldRect::layers`): such a quad is
the inner layer inside the outline and the outer outside, each coloured from the 2×2
texels on its own side (the filter's colour where all four are). The CPU raster draws the
same (`opensh_ui::field::FieldView::shade`).

Checks: `gpu_ui_fields` (synthetic art: identical at 1:1 with both filters; magnified 6×
the square's rim pixels down to a third and its corner sharp, the turned needle's rim
halved, both in the same place and with the same light; a soft needle with a drop shadow
and a fading tail, turned and magnified 4×, as the CPU raster draws it to within 1/255,
with fewer rim pixels than its bitmap and the same light); comparison images by the `page`
example with `--crisp-text` and `--no-fields` (`documentation/ui/pipeline.md`).

Cost: GPU time of the interface pass redrawn every frame at 2880×2160 with crisp text
(the `page` example's `--bench 40`, median, four interleaved rounds; the spread within a
case 0.002 ms but for single loaded runs):

| Page | Before the fields | Fields off (`--no-fields`) | Fields |
|------|-------------------|----------------------------|--------|
| TDC (172 items) | 0.168 ms | 0.179 ms | 0.179 ms |
| HUD layout (271 items) | 0.363 ms | 0.389 ms | 0.390 ms |

The step of about 7 % comes with the wider bind group and the table lookup in the vertex
shader, whether a texture has fields or not; drawing from the fields adds nothing
measurable. Most frames reuse the layer (`ui-backend.md`) and pay none of it.

## 3D textures

### What is already in place
- **Anisotropic filtering** (the Graphics page, default 16×) is on the two material
  samplers every forward material binds (repeat and clamp), so it reaches hulls, decks,
  interiors, crew and land models alike; the terrain and ocean samplers have fixed 16×.
  Only the effect sprites (camera-facing particles) have none, which they do not need.
- **Mip chains**: generated on the CPU for every texture (`opensh-gfx` `mipmap.rs`): full chains, 2×2
  box in linear light for sRGB textures, alpha-weighted colour for coverage alpha. Correct;
  a sharper downsampling kernel is in the proposal below.

### Sharpening (built)
Contrast-adaptive sharpening after FSR 1 RCAS in the compose pass (`compose.wgsl`,
`graphics.md`): a negative lobe on the four cross neighbours one source texel or output
pixel apart, as strong as it can be without pushing the centre outside the neighbours'
range (no halos, no clipping), scaled by the option. Works on the display-encoded 3D
image only (the interface is composited after it). Most useful with a render scale below
100 % or for distant detail; on magnified close-up textures it changes little. Cost at
1920×1080: the last pass 0.013 → 0.03 ms (0.03 → 0.08 ms on a busier frame).

### Surface detail (built)
Where a base-texture texel covers several pixels, the texture's perceptual brightness
(square root of its luminance) becomes a height and tilts the shading normal: rivets,
plate seams and louvres painted into the hull texture catch the sun. The slope is
taken from four extra samples a texel apart (`textureSampleGrad`, so it is smooth and has
no 2×2-quad steps; a first version with screen derivatives of the height showed them)
and turned into world space with the surface's own uv derivatives (a cotangent frame, no
stored tangents). The height is measured in texel widths (relief 3), so the effect is the
same at any texture density; it fades in from 1.33 to 4 pixels per texel and is off for
tiny (flat-colour) textures. Bright means raised: right for rivets and rust streaks,
wrong for light paint on dark recesses, hence opt-in. Cost on a hull close-up at
1920×1080: forward 0.129 → 0.138 ms. The strength travels in the frame uniform's free
`shadow_params.w`.

Comparison: `cargo run --release -p opensh-app --example texture_detail -- ../assets/stock
data/Submarine/<unit>/<unit>.dat ../tools/local/upscale/3d 5` (off, sharpen, detail, both;
GPU times printed).

Not built: tiling detail textures at close range (they need our own detail art or a
procedural pattern per material class, and a way to tell steel from wood, canvas and
skin; the data has no such classes), normal maps derived offline (the cache below).

## Proposal: a load-time upscaled cache (not built)

Idea: on first load, upscale every interface image (and optionally 3D textures) 2× or 4×
with a deterministic CPU filter and keep the results under the build output root
(`$OPENSH_BUILD/…`, keyed by a hash of the source bytes and the filter's version), never
in the data. Measured with `ui_scaling --cache` (all 353 stock interface images under
`data/Menu`, 39.9 Mpx; the prototype is unoptimised and single-threaded: per-tap `powf`,
no SIMD, so a production pass on all cores would be one to two orders of magnitude
faster): The cache would be a derived-data store and needs its
location, key, invalidation and clean-up settled before it is built.

| Candidate | Time (one core) | Size, raw RGBA8 |
|---|---|---|
| Source (1×) | – | 152 MB |
| xBR 2× | 151 s | 608 MB |
| EASU 2× | 206 s | 608 MB |
| EASU 4× | 795 s | 2.4 GB |

Assessment: the edge-directed filter at draw time already gives what a 2× EASU cache
would (the cache only saves its ALU, which is below the Catmull-Rom cost); a cache pays
only for a filter too slow for draw time, i.e. ML.

**ML upscaling** (options as published by their projects; licences to be re-checked
before any use): Real-ESRGAN (BSD-3-Clause code and released weights; general model
about 64 MB, the anime-art model about 18 MB), waifu2x (MIT; small models for drawn
art), Real-CUGAN (drawn art). Pure-Rust inference: `tract` (ONNX, MIT/Apache-2.0),
`candle` and `burn` (MIT/Apache-2.0); `ort` wraps the C++ ONNX Runtime (not pure Rust).
Not recommended now: the models invent detail (texture, lettering) that the data's art
does not have, which conflicts with a faithful default; the weights would be the largest
files we ship; and a 4× pass over the interface takes seconds to minutes on a CPU. If
wanted later: an optional, offline step that writes to the build cache, with the model
downloaded by the user, never a default.

**3D textures** in the same cache: a sharper mip filter (Kaiser- or Lanczos-windowed 2×
downsample instead of the box; crisper distant hulls, about 4× the mip CPU time, which is
a measurable part of scene loading) and offline normal maps from albedo (the same
height-from-brightness as surface detail, at load, with a wider kernel). Both change the
default look and are left for a decision.

## Credits

- FSR 1 (EASU, RCAS): AMD FidelityFX Super Resolution 1.0, MIT licence; our shaders are
  written from the published algorithm description (the edge analysis, the anisotropic
  Lanczos-2 approximation with its clamp, the RCAS lobe limit), not copied.
- Sharp bilinear: a long-standing emulator scaling technique (nearest within texels,
  linear blend at texel borders).
- xBR (Hyllian, MIT) for the comparison only (`ui_scaling`).
- Bump mapping without tangents: Morten Mikkelsen, "Bump Mapping Unparametrized Surfaces
  on the GPU" (2010); Christian Schüler, "Normal Mapping without Precomputed Tangents"
  (2013).
- Distance transform: Felzenszwalb and Huttenlocher, "Distance Transforms of Sampled
  Functions" (2012); distance-field text: Chris Green, "Improved Alpha-Tested
  Magnification for Vector Textures and Special Effects" (2007).
