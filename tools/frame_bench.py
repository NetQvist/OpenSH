#!/usr/bin/env python3
"""Rendered-frame benchmark (documentation/rendering/frame-survey.md, "Benchmark").

Runs the game's window on a list of scenes with `--perf-log` and `--bench play:<n>`, and
summarises the measured frames of each run: CPU work by stage, `encode`, `finish`,
`submit`, `present`, GPU time per pass (timestamp queries), draw calls, triangles,
instances, particles, allocations per frame and wgpu's queued writes (with a `memtrack`
and `spans` build), and the spikes (p99, max, and for the worst frames the columns that
stood out). Each timed run holds the machine's benchmark lock (tools/local/bench.lock) and
sets OPENSH_QUIET=1 (an invisible window, no sound output); a build without that switch
shows its window: do not run it on a shared desktop.

  python tools/frame_bench.py                               every scene, stock, OAE, GWX
  python tools/frame_bench.py --scenes convoy-night,harbour --sets stock
  python tools/frame_bench.py --matrix --sets gwx           the graphics settings x 1080p/1440p
  python tools/frame_bench.py --scenes convoy-night --ab F:/build/new/release/opensh.exe --runs 3

Options: --exe PATH (default $OPENSH_BUILD/release/opensh.exe, else src/target/release/
opensh.exe; build with `--features spans,memtrack` for the allocation and wgpu columns),
--ab PATH (a second build, run alternately with --exe: A B A B ...), --runs N, --frames N
(measured frames, default 900), --warmup N (frames after loading not measured, default
300), --timeout S (a run's limit, default 600), --settings NAME (the scenes' settings,
default high), --matrix (the settings matrix on the matrix scene instead of the scene
list), --width/--height, --out DIR (default tools/local/frame_bench), --list, --no-budget
(skip the GPU forward-pass budget: a run over FORWARD_BUDGET_MS, scaled by the pixel
count, is reported and the script exits 3). Data sets come from OPENSH_DATA,
OPENSH_DATA_OAE, OPENSH_DATA_GWX, else assets/<set>. A scene a set cannot play (no such
mission) is skipped.
"""

from __future__ import annotations

import argparse
import csv
import os
import shutil
import statistics
import subprocess
import sys
import time
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
LOCK = REPO / "tools" / "local" / "bench.lock"

CONVOY = "data/SingleMissions/English/Happy Times/happy times.mis"
FLEET = "data/SingleMissions/English/XXI/XXI.mis"
# The fleet mission's boat fires a spread at the leading carrier (its course at 440 s);
# the torpedoes run from 445 s and reach the screen about three minutes later.
FLEET_SPREAD = ("t=440:fire 1 bearing=167; t=441:fire 0 bearing=164; t=442:fire 3 bearing=170; "
                "t=443:fire 4 bearing=166; t=444:fire 5 bearing=168")
HARBOUR = "data/SingleMissions/English/Gibraltar/Gibraltar.mis"
# The convoy, 2 km off: a surfaced boat at the attack periscope, the TDC locked on the
# nearest ship (orders: documentation/game/script.md).
LOCK_ON = "t=0:tdc lock"

# name -> (what it shows, game arguments). Missions are vpaths in the data; times are UTC.
SCENES: dict[str, tuple[str, list[str]]] = {
    "sea-calm": ("open sea, calm, day, bridge",
                 ["--scenario", "slice", "--station", "bridge", "--start-hour", "12",
                  "--weather-at", "t=0:calm"]),
    "sea-storm": ("open sea, storm, day, bridge",
                  ["--scenario", "slice", "--station", "bridge", "--start-hour", "12",
                   "--weather-at", "t=0:storm"]),
    "convoy-day": ("convoy in view, day, bridge",
                   ["--mission", CONVOY, "--station", "bridge", "--start-hour", "12",
                    "--weather-at", "t=0:clear"]),
    "convoy-dusk": ("convoy in view, dusk, bridge",
                    ["--mission", CONVOY, "--station", "bridge", "--start-hour", "19",
                     "--weather-at", "t=0:clear"]),
    "convoy-wakes": ("convoy in view, day, bridge, at x32 time compression: the wakes grow to "
                     "their full length and width (run with --warmup 3000 or more)",
                     ["--mission", CONVOY, "--station", "bridge", "--start-hour", "12",
                      "--weather-at", "t=0:clear", "--compression", "32"]),
    "convoy-night": ("convoy, night, storm, bridge (the heavy scene)",
                     ["--mission", CONVOY, "--station", "bridge", "--start-hour", "23",
                      "--weather-at", "t=0:storm"]),
    "convoy-flares": ("convoy, night, star shells from the deck gun, bridge",
                      ["--mission", CONVOY, "--station", "bridge", "--start-hour", "23",
                       "--weather-at", "t=0:clear", "--script",
                       "t=0:gun deck man; t=0:gun deck ammo ss; t=1:gun deck target; "
                       "t=2:gun deck fire"]),
    "periscope-zoom": ("attack periscope zoomed on a convoy ship, day",
                       ["--mission", CONVOY, "--station", "attack-periscope", "--zoom",
                        "--start-hour", "12", "--weather-at", "t=0:clear", "--script",
                        LOCK_ON]),
    "burning": ("convoy ships hit by torpedoes: fire, smoke, explosions (attack periscope)",
                ["--mission", CONVOY, "--station", "attack-periscope", "--start-hour", "12",
                 "--weather-at", "t=0:clear", "--compression", "8", "--script",
                 "t=0:tdc lock; t=1:fire 0; t=3:tdc unlock; t=4:tdc lock; t=5:fire 1; "
                 "t=7:fire 2; t=9:fire 3"]),
    "fleet-wakes": ("the fleet mission (a carrier group and its screen), outside 300 m from the "
                    "leading carrier, x8 time compression: the trails grow over the first minutes "
                    "and the boat's torpedoes run in (run with --warmup 6000 or more)",
                    # (`--view` spelled other than the default: the mission starts outside,
                    # not in the command room.)
                    ["--mission", FLEET, "--view", "External", "--focus", "0", "--distance",
                     "300", "--pitch", "10", "--compression", "8", "--script", FLEET_SPREAD]),
    "harbour": ("harbour with land and many buildings, many ships, bridge",
                ["--mission", HARBOUR, "--station", "bridge", "--start-hour", "12",
                 "--weather-at", "t=0:clear"]),
    "underwater": ("under the sea: the attack periscope of a boat diving to 30 m, day",
                   ["--mission", CONVOY, "--station", "attack-periscope", "--start-hour",
                    "12", "--weather-at", "t=0:clear", "--compression", "16", "--script",
                    "t=0:depth 30"]),
    "command-room": ("interior: the command room", ["--mission", CONVOY, "--station",
                                                    "command-room", "--start-hour", "12"]),
    "radio-room": ("interior: the radio room", ["--mission", CONVOY, "--station",
                                                "radio-room", "--start-hour", "12"]),
    "nav-map": ("the navigation map", ["--mission", CONVOY, "--station", "nav-map"]),
    "attack-map": ("the attack map", ["--mission", CONVOY, "--station", "attack-map"]),
    "rain": ("convoy, rain, bridge",
             ["--mission", CONVOY, "--station", "bridge", "--start-hour", "12",
              "--weather-at", "t=0:rain"]),
    "fog": ("convoy, fog, bridge",
            ["--mission", CONVOY, "--station", "bridge", "--start-hour", "12",
             "--weather-at", "t=0:fog"]),
    "base": ("a campaign patrol's start off the flotilla's base (1941, France): harbour, "
             "land and buildings round an open roadstead, bridge",
             ["--campaign", "--date", "1941-03-01T08:34", "--at", "48.35N,4.52W",
              "--station", "bridge", "--weather-at", "t=0:clear", "--radius-km", "20"]),
    "snow": ("open sea, Arctic winter, precipitation as snow, bridge",
             ["--campaign", "--date", "1942-01-15T12:00", "--at", "71N,20E", "--station",
              "bridge", "--weather-at", "t=0:rain", "--radius-km", "20"]),
}

MATRIX_SCENE = "convoy-night"

# GPU budget of the forward pass (ms, mean over the measured frames) at 1920x1080 with the
# `high` settings, scaled by the pixel count for other sizes: about twice the surveyed
# baseline's worst scene (documentation/rendering/frame-survey.md: 0.2-3.1 ms on the
# reference RTX 4090). A run over it is reported and the script exits 3, so a shader
# change that multiplies the forward pass's cost (a per-fragment loop over wakes grown
# with the trails' widths once made it ten times heavier) is caught. `--no-budget` skips
# the check (another machine, another GPU).
FORWARD_BUDGET_MS = 6.0

# Graphics settings (`[Video]`, documentation/game/settings.md). The game has no presets;
# these are the benchmark's: low, medium, high (the defaults), TAA, TAA with upscaling.
SETTINGS: dict[str, dict[str, str]] = {
    "low": {"Clouds": "Flat", "AntiAliasing": "FXAA", "Shadows": "Low", "Reflections": "Off", "Bloom": "0",
            "Anisotropy": "4"},
    "medium": {"Clouds": "Flat", "AntiAliasing": "MSAA2", "Shadows": "Medium", "Reflections": "Low",
               "Bloom": "1", "Anisotropy": "8"},
    "high": {"Clouds": "Volumetric", "AntiAliasing": "MSAA4", "Shadows": "High", "Reflections": "High", "Bloom": "1",
             "Anisotropy": "16"},
    "taa": {"Clouds": "Volumetric", "AntiAliasing": "TAA", "Shadows": "High", "Reflections": "High", "Bloom": "1",
            "Anisotropy": "16"},
    "taa-up": {"Clouds": "Volumetric", "AntiAliasing": "TAA", "Upscaling": "Quality", "Shadows": "High",
               "Reflections": "High", "Bloom": "1", "Anisotropy": "16"},
}
SIZES = [(1920, 1080), (2560, 1440)]

STAGES = ["sim", "hud_build", "audio", "world", "land", "effects", "sea", "hud_upload",
          "map", "other"]
GPU = ["shadow", "reflect", "forward", "effects", "precip", "exposure", "bloom", "ui",
       "tonemap", "compose"]
COUNTS = ["draw_calls", "instances", "triangles", "shadow_draw_calls", "reflection_draw_calls",
          "ui_draw_calls", "particles", "allocs", "alloc_kb", "wgpu_writes"]


def data_root(name: str) -> Path:
    var = {"stock": "OPENSH_DATA", "oae": "OPENSH_DATA_OAE", "gwx": "OPENSH_DATA_GWX"}[name]
    return Path(os.environ.get(var) or REPO / "assets" / name)


def default_exe() -> Path:
    build = os.environ.get("OPENSH_BUILD")
    if build and (Path(build) / "release" / "opensh.exe").exists():
        return Path(build) / "release" / "opensh.exe"
    return REPO / "src" / "target" / "release" / "opensh.exe"


class BenchLock:
    """The machine's benchmark lock (a folder; mkdir is atomic)."""

    def __init__(self, name: str) -> None:
        self.name = name

    def __enter__(self) -> "BenchLock":
        LOCK.parent.mkdir(parents=True, exist_ok=True)
        waited = False
        while True:
            try:
                LOCK.mkdir()
                break
            except FileExistsError:
                if not waited:
                    print("  waiting for the benchmark lock", flush=True)
                    waited = True
                time.sleep(2)
        (LOCK / "holder.txt").write_text(self.name, encoding="utf-8")
        return self

    def __exit__(self, *exc: object) -> None:
        shutil.rmtree(LOCK, ignore_errors=True)


def mission_exists(data: Path, args: list[str]) -> bool:
    if "--mission" not in args:
        return True
    return (data / args[args.index("--mission") + 1]).exists()


def write_settings(path: Path, settings: str, extra: list[str] | None = None) -> None:
    video = {"VSync": "0", "FrameCap": "0", **SETTINGS[settings]}
    for kv in extra or []:
        k, _, v = kv.partition("=")
        video[k.strip()] = v.strip()
    lines = ["[Video]"] + [f"{k}={v}" for k, v in video.items()]
    path.write_text("\n".join(lines) + "\n", encoding="utf-8")


def run_one(exe: Path, set_name: str, scene: str, settings: str, size: tuple[int, int],
            a: argparse.Namespace, tag: str) -> dict | None:
    data = data_root(set_name)
    _, extra = SCENES[scene]
    if not mission_exists(data, extra):
        print(f"  {tag}: skipped (no such mission in {set_name})")
        return None
    # Absolute: the game runs in src/ and reads the settings and log paths from there.
    out = Path(a.out).resolve()
    out.mkdir(parents=True, exist_ok=True)
    cfg = out / f"{tag}.ini"
    write_settings(cfg, settings, a.video)
    log = out / f"{tag}.csv"
    cmd = [str(exe), "--data", str(data), "--config", str(cfg), "--width", str(size[0]),
           "--height", str(size[1]), "--audio", "off", "--perf-log", str(log), "--bench",
           f"play:{a.warmup}|play:{a.frames}", *extra]
    with BenchLock(f"frame_bench: {tag}"):
        t = time.monotonic()
        try:
            # An invisible window and no sound output (the frames are still presented).
            env = dict(os.environ, OPENSH_QUIET="1")
            p = subprocess.run(cmd, cwd=REPO / "src", capture_output=True, text=True,
                               encoding="utf-8", errors="replace", timeout=a.timeout,
                               env=env)
        except subprocess.TimeoutExpired:
            # A window that gets no redraws (minimised, hidden) stops: no result.
            print(f"  {tag}: timed out after {a.timeout} s")
            return None
        wall = time.monotonic() - t
    (out / f"{tag}.log").write_text(p.stdout + "\n" + p.stderr, encoding="utf-8")
    if p.returncode != 0 or not log.exists():
        print(f"  {tag}: failed (exit {p.returncode}), see {out / (tag + '.log')}")
        return None
    s = summarise(log, a.frames)
    s.update(set=set_name, scene=scene, settings=settings, size=f"{size[0]}x{size[1]}",
             wall_s=round(wall, 1))
    return s


def num(row: dict, key: str) -> float | None:
    v = row.get(key, "")
    try:
        return float(v)
    except (TypeError, ValueError):
        return None


def mean(rows: list[dict], key: str) -> float:
    v = [x for x in (num(r, key) for r in rows) if x is not None]
    return statistics.fmean(v) if v else float("nan")


def pct(values: list[float], q: float) -> float:
    if not values:
        return float("nan")
    v = sorted(values)
    return v[min(len(v) - 1, int(round(q * (len(v) - 1))))]


def summarise(log: Path, frames: int) -> dict:
    with log.open(encoding="utf-8", newline="") as f:
        rows = list(csv.DictReader(f))
    # The measured step's frames are the last rows (the log's last row is the frame before
    # the exit).
    rows = rows[-frames:]
    s: dict = {}
    work = [num(r, "cpu_ms") - num(r, "present_ms") - num(r, "gpu_wait_ms") for r in rows]
    s["cpu_work"] = statistics.fmean(work)
    s["cpu_p99"] = pct(work, 0.99)
    s["cpu_max"] = max(work)
    frame = [num(r, "frame_ms") for r in rows if num(r, "frame_ms")]
    s["frame"] = statistics.fmean(frame)
    s["frame_p99"] = pct(frame, 0.99)
    s["frame_max"] = max(frame)
    for k in STAGES:
        s[k] = mean(rows, f"{k}_ms")
    for k in ["encode", "finish", "submit", "present", "gpu_wait"]:
        s[k] = mean(rows, f"{k}_ms")
    # `submit_ms` of older builds included the finish.
    for k in GPU + ["total"]:
        s[f"gpu_{k}"] = mean(rows, f"gpu_{k}_ms")
    for k in COUNTS:
        s[k] = mean(rows, k)
    # The worst frames by CPU work: the columns furthest above their medians.
    cols = [f"{k}_ms" for k in STAGES] + ["encode_ms", "finish_ms", "submit_ms",
                                         "wgpu_create_ms", "wgpu_maintain_ms"]
    med = {c: statistics.median([num(r, c) or 0.0 for r in rows]) for c in cols}
    worst = sorted(range(len(rows)), key=lambda i: work[i], reverse=True)[:5]
    spikes = []
    for i in worst:
        r = rows[i]
        excess = sorted(((num(r, c) or 0.0) - med[c], c) for c in cols)[-1]
        made = [f"{k}={r.get(k)}" for k in ["wgpu_pipelines", "wgpu_textures",
                                             "wgpu_buffers", "wgpu_shaders"]
                if (num(r, k) or 0) > 0]
        spikes.append(f"{work[i]:.1f}ms:{excess[1][:-3]}+{excess[0]:.1f}"
                      + (f"({','.join(made)})" if made else ""))
    s["spikes"] = " ".join(spikes)
    return s


def forward_budget(size: str) -> float:
    """The forward pass's GPU budget (ms) at `size` ("WxH"): FORWARD_BUDGET_MS per
    1920x1080 pixel count."""
    w, h = (int(v) for v in size.split("x"))
    return FORWARD_BUDGET_MS * max(1.0, (w * h) / (1920 * 1080))


def over_budget(results: list[dict]) -> list[tuple[dict, float]]:
    """The runs whose mean GPU forward time is over the budget (no GPU times: no check)."""
    over = []
    for r in results:
        v = r.get("gpu_forward")
        limit = forward_budget(r["size"])
        if isinstance(v, float) and v == v and v > limit:
            over.append((r, limit))
    return over


def fmt(v: object) -> str:
    if isinstance(v, float):
        if v != v:
            return "-"
        return f"{v:.0f}" if abs(v) >= 1000 else f"{v:.2f}"
    return str(v)


TABLE = ["set", "scene", "settings", "size", "cpu_work", "cpu_p99", "cpu_max", "world",
         "land", "effects", "hud_build", "encode", "finish", "submit", "gpu_total",
         "gpu_forward", "draw_calls", "reflection_draw_calls", "triangles", "particles",
         "allocs", "wgpu_writes", "frame_p99", "frame_max"]


def print_table(results: list[dict]) -> None:
    print("| " + " | ".join(TABLE) + " |")
    print("|" + "---|" * len(TABLE))
    for r in results:
        print("| " + " | ".join(fmt(r.get(k, "")) for k in TABLE) + " |")


def main() -> int:
    p = argparse.ArgumentParser(description=__doc__,
                                formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("--exe", type=Path, default=None)
    p.add_argument("--ab", type=Path, default=None)
    p.add_argument("--sets", default="stock,oae,gwx")
    p.add_argument("--scenes", default=",".join(SCENES))
    p.add_argument("--settings", default="high", choices=list(SETTINGS))
    p.add_argument("--matrix", action="store_true")
    p.add_argument("--runs", type=int, default=1)
    p.add_argument("--frames", type=int, default=900)
    p.add_argument("--warmup", type=int, default=300)
    p.add_argument("--width", type=int, default=1920)
    p.add_argument("--height", type=int, default=1080)
    p.add_argument("--out", default=str(REPO / "tools" / "local" / "frame_bench"))
    p.add_argument("--timeout", type=int, default=600, help="seconds a run may take")
    p.add_argument("--list", action="store_true")
    p.add_argument("--video", action="append", default=[], metavar="KEY=VALUE",
                   help="a [Video] setting over the settings' (repeatable), e.g. RenderScale=200")
    p.add_argument("--no-budget", action="store_true",
                   help="skip the GPU forward-pass budget check")
    a = p.parse_args()
    if a.list:
        for k, (what, _) in SCENES.items():
            print(f"{k:16} {what}")
        return 0
    exes = [("a", a.exe or default_exe())]
    if a.ab:
        exes.append(("b", a.ab))
    for _, e in exes:
        if not e.exists():
            print(f"no build at {e}", file=sys.stderr)
            return 2
    jobs: list[tuple[str, str, str, tuple[int, int]]] = []
    for set_name in a.sets.split(","):
        if a.matrix:
            for size in SIZES:
                for st in SETTINGS:
                    jobs.append((set_name, MATRIX_SCENE, st, size))
        else:
            for scene in a.scenes.split(","):
                if scene not in SCENES:
                    print(f"unknown scene {scene} (--list)", file=sys.stderr)
                    return 2
                jobs.append((set_name, scene, a.settings, (a.width, a.height)))
    results: list[dict] = []
    for set_name, scene, st, size in jobs:
        for run in range(a.runs):
            for name, exe in exes:
                tag = f"{set_name}-{scene}-{st}-{size[1]}p-{name}{run}"
                print(f"{tag} ...", flush=True)
                r = run_one(exe, set_name, scene, st, size, a, tag)
                if r:
                    r["build"] = name
                    results.append(r)
                    print(f"  cpu work {r['cpu_work']:.2f} ms (p99 {r['cpu_p99']:.2f}), "
                          f"GPU {fmt(r['gpu_total'])} ms, {r['draw_calls']:.0f} draws; "
                          f"spikes {r['spikes']}", flush=True)
    if not results:
        return 1
    out = Path(a.out).resolve()
    keys = sorted({k for r in results for k in r})
    with (out / "summary.csv").open("w", encoding="utf-8", newline="") as f:
        w = csv.DictWriter(f, fieldnames=keys)
        w.writeheader()
        w.writerows(results)
    print()
    print_table(results)
    over = [] if a.no_budget else over_budget(results)
    for r, limit in over:
        print(f"OVER BUDGET: {r['set']} {r['scene']} ({r['settings']}, {r['size']}, build "
              f"{r['build']}): GPU forward {r['gpu_forward']:.2f} ms > {limit:.2f} ms")
    if a.ab:
        print("\nA/B (b - a), mean over runs, with the runs' spread:")
        for set_name, scene, st, size in jobs:
            pick = [r for r in results if (r["set"], r["scene"], r["settings"],
                                           r["size"]) == (set_name, scene, st,
                                                          f"{size[0]}x{size[1]}")]
            for k in ["cpu_work", "encode", "finish", "submit", "world", "effects", "land",
                      "gpu_total", "allocs"]:
                va = [r[k] for r in pick if r["build"] == "a"]
                vb = [r[k] for r in pick if r["build"] == "b"]
                if va and vb:
                    print(f"  {set_name} {scene} {k}: {statistics.fmean(va):.3f} -> "
                          f"{statistics.fmean(vb):.3f} (a {min(va):.3f}..{max(va):.3f}, "
                          f"b {min(vb):.3f}..{max(vb):.3f})")
    return 3 if over else 0


if __name__ == "__main__":
    sys.exit(main())
