# Rendering: the buffers behind a still

A still shows the end of the frame; most faults start earlier (a NaN under the interface, an
empty shadow map, a pass that draws nothing). `--frame-dump <dir>` writes what lies behind a
headless `--screenshot`. The stills themselves: `screenshots.md`; the flags:
`game/running.md`.

```
opensh --data ../assets/stock --seconds 5 --screenshot ../tools/local/x.png \
    --video default --frame-dump ../tools/local/x
```

## What is written

| File | Holds |
|------|-------|
| `picture.png` | the picture without debug overlays |
| `hdr.png`, `hdr-ev.png` | the scene's radiance before bloom and tonemapping, at the frame's exposure; as false colours over log2 radiance −14 … 6, the same range in every dump |
| `depth.png`, `depth-normals.png` | distance on a log scale (0.5 m to 40 km); normals from the depth |
| `bloom.png`, `reflection.png`, `shadow-N.png` | the bloom chain's first level, the sea's mirrored picture (both also `-ev`), each shadow cascade |
| `motion.png`, `mask.png` | motion vectors (grey: still; full at 32 pixels) and the temporal mask, when temporal passes run |
| `frame.json` | adapter, settings, camera, light, exposure, what was drawn, the GPU time of each pass (the fastest of 12 frames), each buffer's range and bad pixels, the picture's brightness, the faults |

In the false-colour pictures a NaN is magenta, an infinity cyan and a wrongly negative
value red. Any of them, or an error the GPU reported, is a **fault**: it is printed and the
run ends with exit code 1, after the files are written.

A buffer the frame did not draw is left out (no reflection picture in a room).

Code: `Renderer::capture_frame` (`renderer/capture.rs`, `pass/capture.rs`,
`shaders/capture.wgsl`) resolves each target to plain floats and reads it back;
`opensh_render::capture` has the statistics; `opensh/src/headless/frame_dump.rs` the files.
Nothing runs or is allocated for it in the game's window.

## The settings of a still

Without `--config` and `--video` a still uses the renderer's plain defaults, so test images
stay the same. `--video default` takes the Graphics page's defaults, what a player sees;
`--video "default,Clouds=Volumetric,AntiAliasing=TAA"` changes some of them (the `[Video]`
keys, `game/settings.md`). An unknown key or a value that is not taken is an error. Temporal
anti-aliasing builds up over frames: `--settle-frames` draws the frame that many times
first (32 by default under it).

## Comparing two stills

```
cargo run -p opensh-inspect -- image-diff a.png b.png [--threshold N] [--output diff.png] [--max-mean X]
```

prints the mean and largest difference (levels 0–255), the share and the bounds of the
pixels over the threshold and the shift in brightness; `--output` draws the differences over
the darkened first picture (red darker, green brighter, blue another colour; `--gain`), and
`--max-mean` makes a larger mean difference exit with 1.

## Sweeping scenes

`python tools/frame_review.py` draws a list of scenes (`--list`) in the three sets with
their dumps and prints a line each: brightness, black and white share, exposure, GPU time,
draws and triangles, and the faults. `--scenes fog-grid` draws every fog level under every
sky (20 stills a set; not part of the usual sweep). `--scenes`, `--sets`, `--video` choose; `--out` the
folder (under `tools/local/`); `--against <earlier folder>` compares with an earlier sweep.
Exit code 1 if a scene failed or has a fault.

GPU times from a sweep are for finding what is out of line, not for costs: several scenes
share the GPU and it runs at whatever clock the load asks for. Costs: `tools/frame_bench.py`.
