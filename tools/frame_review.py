#!/usr/bin/env python3
"""Sweep of headless stills with their buffers (documentation/rendering/frame-capture.md,
"Sweeping scenes").

Renders a list of scenes on the data sets with `--frame-dump`, prints a line for each (its
brightness, exposure, GPU time, draws and whatever is wrong with the frame) and, with
`--against`, how far each still is from the same one of an earlier sweep. Runs in quiet
mode (OPENSH_QUIET=1): no window, no sound.

  python tools/frame_review.py                              every scene on every set
  python tools/frame_review.py --scenes convoy-day,night-sea --sets stock
  python tools/frame_review.py --out tools/local/before     ... change a shader, build ...
  python tools/frame_review.py --out tools/local/after --against tools/local/before
  python tools/frame_review.py --video default,AntiAliasing=TAA

Options: --exe PATH (default $OPENSH_BUILD/release/opensh.exe, else src/target/release/
opensh.exe; opensh-inspect is taken from the same folder), --video LIST (default `default`:
the game's own graphics settings), --jobs N (runs at once, default 3; the GPU times are only
comparable with 1), --width/--height, --out DIR (default tools/local/frame_review), --list.
Exit 1 when a frame is faulty or a run fails.
"""

from __future__ import annotations

import argparse
import json
import os
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from frame_bench import CONVOY, SCENES as BENCH_SCENES, data_root, default_exe, mission_exists

# Simulated seconds of a scene, where the default is too short to show it.
SECONDS = {"burning": 150, "underwater": 90, "convoy-flares": 25, "convoy-wakes": 60}
DEFAULT_SECONDS = 5
# Long simulations or no 3D picture: left out unless named.
SKIPPED = {"fleet-wakes", "nav-map", "attack-map"}
OUTSIDE = ["--scenario", "slice", "--distance", "90", "--pitch", "8"]
# Stills the benchmark has no use for: lights and angles that show the renderer's faults.
EXTRA: dict[str, tuple[str, list[str]]] = {
    "hull-day": ("the boat under way from outside, day",
                 [*OUTSIDE, "--start-hour", "12", "--weather-at", "t=0:partly",
                  "--script", "t=0:telegraph full"]),
    "hull-low-sun": ("the boat from outside, low sun",
                     [*OUTSIDE, "--start-hour", "19", "--weather-at", "t=0:clear"]),
    "hull-close": ("the boat's tower from close by, day",
                   ["--scenario", "slice", "--distance", "28", "--pitch", "12",
                    "--start-hour", "10", "--weather-at", "t=0:clear"]),
    "night-sea": ("the boat from outside, clear night",
                  [*OUTSIDE, "--start-hour", "0", "--weather-at", "t=0:clear"]),
    "below-hull": ("the dived boat from outside, day",
                   [*OUTSIDE, "--start-hour", "12", "--weather-at", "t=0:clear",
                    "--script", "t=0:depth 25"]),
    "convoy-ship": ("a convoy ship from outside, day",
                    ["--mission", CONVOY, "--focus", "39", "--distance", "220", "--pitch",
                     "6", "--view", "External", "--start-hour", "10", "--weather-at",
                     "t=0:clear"]),
    "storm-outside": ("the boat from outside, storm, day",
                      [*OUTSIDE, "--start-hour", "12", "--weather-at", "t=0:storm"]),
}
SECONDS |= {"hull-day": 60, "below-hull": 90}
# Every fog level under every sky (`fog,clouds,precip,wind`): `--scenes fog-grid`; left out
# of the sweep unless named.
SKIES = {"clear": "0,0,5", "partly": "1,0,7", "overcast": "2,0,8", "rain": "2,1,9", "storm": "2,2,16"}
FOG_GRID = {
    f"fog{fog}-{sky}": (f"the boat from outside, fog level {fog}, {sky}, day",
                        [*OUTSIDE, "--start-hour", "12", "--weather-at", f"t=0:{fog},{levels}"])
    for sky, levels in SKIES.items() for fog in range(4)
}
SKIPPED |= FOG_GRID.keys()
SCENES = BENCH_SCENES | EXTRA | FOG_GRID


def settled(args: list[str]) -> list[str]:
    """`args` with the weather there from the start: the benchmark's `--weather-at t=0:X`
    only begins to turn to X, which a still of the first seconds does not show."""
    out = list(args)
    if "--weather-at" in out:
        i = out.index("--weather-at")
        out[i:i + 2] = ["--start-weather", out[i + 1].removeprefix("t=0:")]
    return out


def run_scene(opts: argparse.Namespace, scene: str, set_name: str) -> dict | None:
    """One still with its dump; None when the set has no such mission."""
    data = data_root(set_name)
    args = SCENES[scene][1]
    if not mission_exists(data, args):
        return None
    out = opts.out / set_name / scene
    out.mkdir(parents=True, exist_ok=True)
    # An old dump must not pass for this run's.
    for old in [*out.glob("*.png"), out / "frame.json"]:
        old.unlink(missing_ok=True)
    cmd = [str(opts.exe), "--data", str(data), "--width", str(opts.width), "--height",
           str(opts.height), "--video", opts.video, "--seconds",
           str(SECONDS.get(scene, DEFAULT_SECONDS)), *settled(args),
           "--screenshot", str(out / "still.png"), "--frame-dump", str(out)]
    env = dict(os.environ, OPENSH_QUIET="1", NO_COLOR="1")
    with open(out / "run.log", "w", encoding="utf-8", newline="\n") as log:
        try:
            code = subprocess.run(cmd, stdout=log, stderr=subprocess.STDOUT, env=env,
                                  timeout=opts.timeout, check=False).returncode
        except subprocess.TimeoutExpired:
            code = -1
    frame = out / "frame.json"
    result = {"set": set_name, "scene": scene, "code": code}
    if frame.exists():
        result["frame"] = json.loads(frame.read_text(encoding="utf-8"))
    if opts.against:
        result["diff"] = compare(opts, out, set_name, scene)
    return result


def compare(opts: argparse.Namespace, out: Path, set_name: str, scene: str) -> dict | None:
    before = opts.against / set_name / scene / "still.png"
    inspect = opts.exe.with_name("opensh-inspect" + opts.exe.suffix)
    if not before.exists() or not (out / "still.png").exists():
        return None
    run = subprocess.run([str(inspect), "image-diff", str(before), str(out / "still.png"),
                          "--output", str(out / "diff.png")],
                         capture_output=True, text=True, encoding="utf-8", check=False)
    return json.loads(run.stdout) if run.returncode == 0 else None


def line(r: dict, against: bool) -> str:
    head = f"{r['set']:6}{r['scene']:16}"
    f = r.get("frame")
    if f is None:
        return head + f"no frame (exit {r['code']}, see run.log)"
    p, drawn = f["picture"], f["drawn"]
    ev = f["exposure"]["ev"] if f["exposure"] else 0.0
    gpu = f["gpu_ms"]["total"] if f["gpu_ms"] else 0.0
    text = (f"luma {p['mean_luma']:5.1f}  black {p['black_share'] * 100:4.1f}%  "
            f"white {p['white_share'] * 100:4.1f}%  ev {ev:+6.2f}  gpu {gpu:5.2f} ms  "
            f"draws {drawn['draw_calls']:5}  tris {drawn['triangles'] / 1000:6.0f}k")
    if against:
        d = r.get("diff")
        text += (f"  diff {d['mean']:6.3f} (max {d['max']}, {d['changed_share'] * 100:.1f}%)"
                 if d else "  diff -")
    faults = "".join(f"\n        FAULT {x}" for x in f["faults"])
    if r["code"] != 0 and not f["faults"]:
        faults = f"\n        exit {r['code']}, see run.log"
    return head + text + faults


def main() -> int:
    p = argparse.ArgumentParser(description=(__doc__ or "").splitlines()[0])
    p.add_argument("--exe", type=Path, default=default_exe())
    p.add_argument("--scenes")
    p.add_argument("--sets", default="stock,oae,gwx")
    p.add_argument("--video", default="default")
    p.add_argument("--out", type=Path, default=Path(__file__).resolve().parent / "local"
                   / "frame_review")
    p.add_argument("--against", type=Path)
    p.add_argument("--jobs", type=int, default=3)
    p.add_argument("--width", type=int, default=1280)
    p.add_argument("--height", type=int, default=720)
    p.add_argument("--timeout", type=int, default=600)
    p.add_argument("--list", action="store_true")
    opts = p.parse_args()
    if opts.list:
        for name, (what, _) in SCENES.items():
            print(f"{name:16}{what}{' (only when named)' if name in SKIPPED else ''}")
        return 0
    if not opts.exe.exists():
        p.error(f"no build at {opts.exe} (--exe)")
    if opts.against and opts.against.resolve() == opts.out.resolve():
        p.error("--against is the folder this sweep writes (--out)")
    scenes = opts.scenes.split(",") if opts.scenes else [s for s in SCENES if s not in SKIPPED]
    scenes = [s for name in scenes for s in (FOG_GRID if name == "fog-grid" else [name])]
    if unknown := [s for s in scenes if s not in SCENES]:
        p.error(f"unknown scenes {unknown} (--list)")
    jobs = [(scene, s) for s in opts.sets.split(",") for scene in scenes]
    bad = 0
    with ThreadPoolExecutor(max(1, opts.jobs)) as pool:
        for r in pool.map(lambda j: run_scene(opts, *j), jobs):
            if r is None:
                continue
            print(line(r, opts.against is not None), flush=True)
            bad += r["code"] != 0 or "frame" not in r
    print(f"{bad} faulty or failed; stills and dumps in {opts.out}")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
