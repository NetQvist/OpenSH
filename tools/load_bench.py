#!/usr/bin/env python3
"""Load benchmark (documentation/game/load-benchmark/README.md).

Runs the game's window with `--bench` steps and collects its `bench-...` lines: start-up to
the main menu, a single mission and a career patrol launched from the menus, a save, back to
the menu, the save loaded, and repeated load -> menu cycles; time per phase, loading-screen
frames, play frames and memory per subsystem. Prints one table per scenario (median of the
runs, per data set) and writes every run's lines to the output folder.

  python tools/load_bench.py                         every scenario, stock, OAE, GWX, 3 runs
  python tools/load_bench.py --scenarios menu,mission --sets oae --runs 5
  python tools/load_bench.py --exe F:/build/x/release/opensh.exe --scenarios cycles

Scenarios: `menu` (start-up to the main menu), `mission` (the menus' first single mission:
load, play, save, menu, load the save, play, menu), `career` (a new career's first patrol
from the menus, the same steps), `cycles` (the first single mission loaded and left
--cycles times; memory per cycle: leaks), `stream` (a campaign patrol at time compression
with a per-frame log: streaming hitches; the window shows the map above the 3D limit).

Options: --exe PATH (default $OPENSH_BUILD/load-bench/release/opensh.exe, else
src/target/release/opensh.exe; build it with `cargo build --release -p opensh --features
memtrack` for the heap columns), --runs N, --cycles N, --frames N (frames per play step),
--width/--height, --out DIR (default tools/local/load_bench), --extra "ARGS" (more game
flags). Data sets come from OPENSH_DATA, OPENSH_DATA_OAE, OPENSH_DATA_GWX, else
assets/<set>. Runs are one at a time (they measure the whole machine); the file cache is
warm after the first run of a set (Windows has no unprivileged way to drop it).

Every timed run holds the machine's benchmark lock, the folder tools/local/bench.lock
(made atomically; the tool waits while another holder has it, and removes it after each
run): builds and other timed runs wait for it (`instructions/test-speed.md`). --lock-name
names the holder (written into the folder).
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
SETS = {"stock": "OPENSH_DATA", "oae": "OPENSH_DATA_OAE", "gwx": "OPENSH_DATA_GWX"}
# The menus' first single mission and a new career's first patrol (`menu::START_*`).
FIRST_MISSION = "click:4; click:1941; click:0x66000002"
NEW_CAREER = "click:3; click:212; click:0x3000001; click:4010; click:Mission; click:4010"


def data_root(name: str) -> Path:
    v = os.environ.get(SETS[name])
    return Path(v) if v else REPO / "assets" / name


def default_exe() -> Path:
    build = os.environ.get("OPENSH_BUILD")
    if build:
        p = Path(build) / "load-bench" / "release" / "opensh.exe"
        if p.exists():
            return p
    return REPO / "src" / "target" / "release" / ("opensh.exe" if os.name == "nt" else "opensh")


def steps(scenario: str, a: argparse.Namespace) -> tuple[str, list[str]]:
    """The `--bench` steps and the extra game flags of a scenario."""
    play = f"play:{a.frames}"
    if scenario == "menu":
        return "idle:60 | exit", []
    if scenario in ("mission", "career"):
        launch = FIRST_MISSION if scenario == "mission" else NEW_CAREER
        return (
            f"launch:{launch} | {play} | save:bench | menu | load:bench | {play} | menu | exit",
            ["--save-anywhere"],
        )
    if scenario == "cycles":
        one = f"launch:{FIRST_MISSION} | play:60 | menu"
        return " | ".join([one] * a.cycles) + " | exit", []
    if scenario == "stream":
        return f"play:{a.stream_frames} | exit", [
            "--campaign", "--at", a.stream_at, "--date", a.stream_date,
            "--compression", str(a.compression), "--script", "t=0:telegraph flank",
        ]
    raise SystemExit(f"unknown scenario {scenario}")


def parse(lines: list[str]) -> dict[str, float | str]:
    """`bench-…` lines as a flat dict; repeated keys get #2, #3, …."""
    out: dict[str, float | str] = {}

    def put(key: str, value: float | str) -> None:
        k, n = key, 1
        while k in out:
            n += 1
            k = f"{key} #{n}"
        out[k] = value

    load = 0
    for line in lines:
        parts = line.split(" ", 2)
        kind = parts[0]
        if kind in ("bench-mark", "bench-time") and len(parts) == 3:
            put(f"{kind[6:]}: {parts[2]}", float(parts[1]))
        elif kind == "bench-load" and len(parts) == 3:
            if parts[2] == "load start":
                load += 1
            put(f"load: {parts[2]}", float(parts[1]))
        elif kind in ("bench-play", "bench-idle", "bench-loadframes", "bench-save"):
            for kv in line.split()[1:]:
                k, _, v = kv.partition("=")
                put(f"{kind[6:]} {k}", float(v))
        elif kind == "bench-audio":
            label, _, rest = line[len("bench-audio "):].partition(":")
            for kv in rest.split():
                k, _, v = kv.partition("=")
                put(f"audio {label} {k}", float(v))
        elif kind == "bench-io":
            label, _, rest = line[len("bench-io "):].partition(":")
            for kv in rest.split():
                k, _, v = kv.partition("=")
                put(f"io {label} {k}", float(v))
        elif kind in ("bench-slow", "bench-part") and len(parts) == 3:
            put(f"{kind[6:]}: {parts[2]}", float(parts[1]))
        elif kind == "bench-mem":
            label, _, rest = line[len("bench-mem "):].partition(":")
            for kv in rest.split():
                k, _, v = kv.partition("=")
                put(f"mem {label} {k}", float(v))
        elif kind == "bench-step":
            put("step", line[len("bench-step "):])
    return out


LOCK = REPO / "tools" / "local" / "bench.lock"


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


def run_one(exe: Path, data: Path, scenario: str, a: argparse.Namespace, tag: str) -> dict:
    bench, extra = steps(scenario, a)
    cfg_dir = Path(a.out) / f"config-{tag}"
    shutil.rmtree(cfg_dir, ignore_errors=True)
    cfg_dir.mkdir(parents=True)
    cmd = [
        str(exe), "--data", str(data), "--config", str(cfg_dir / "settings.ini"),
        "--width", str(a.width), "--height", str(a.height), "--bench", bench, *extra,
    ]
    if scenario == "stream":
        cmd += ["--perf-log", str(Path(a.out) / f"{tag}-perf.csv")]
    cmd += a.extra.split()
    with BenchLock(f"{a.lock_name}: {tag}"):
        t = time.perf_counter()
        # Quiet mode: an invisible window, sound to the null output (the mixer still runs).
        env = dict(os.environ, OPENSH_QUIET="1")
        p = subprocess.run(cmd, capture_output=True, text=True, encoding="utf-8", errors="replace",
                           env=env)
        wall = time.perf_counter() - t
    Path(a.out, f"{tag}.out").write_text(p.stdout, encoding="utf-8")
    Path(a.out, f"{tag}.err").write_text(p.stderr, encoding="utf-8")
    lines = [l for l in p.stdout.splitlines() if l.startswith("bench-")]
    r = parse(lines)
    r["wall s"] = wall
    if p.returncode != 0 or "bench-done" not in p.stdout:
        r["failed"] = f"exit {p.returncode}"
        print(f"  {tag}: FAILED (exit {p.returncode}); see {tag}.err", flush=True)
    if scenario == "stream":
        r.update(stream_summary(Path(a.out) / f"{tag}-perf.csv"))
    return r


def stream_summary(path: Path) -> dict[str, float]:
    """Frames over 33 ms in a `--perf-log` file and the stage that took most of each."""
    if not path.exists():
        return {}
    rows = list(csv.DictReader(path.open(encoding="utf-8", newline="")))
    out: dict[str, float] = {"stream frames": len(rows)}
    stages = [c for c in (rows[0].keys() if rows else []) if c.endswith("_ms")
              and c not in ("frame_ms", "cpu_ms") and not c.startswith("gpu_")]
    slow = [r for r in rows if float(r["frame_ms"] or 0) > 33.3]
    out["stream over33"] = len(slow)
    out["stream max frame"] = max((float(r["frame_ms"] or 0) for r in rows), default=0)
    for r in slow:
        top = max(stages, key=lambda c: float(r[c] or 0))
        key = f"stream hitch cause {top[:-3]}"
        out[key] = out.get(key, 0) + 1
    for c in stages:
        vals = [float(r[c] or 0) for r in rows]
        if vals:
            out[f"stream mean {c[:-3]}"] = statistics.fmean(vals)
            out[f"stream max {c[:-3]}"] = max(vals)
    return out


def table(scenario: str, results: dict[str, list[dict]], a_spread: bool = True) -> None:
    keys: list[str] = []
    for runs in results.values():
        for r in runs:
            keys += [k for k in r if k not in keys]
    sets = list(results)
    print(f"\n== {scenario} (median ± half the range of the runs; ms, MB) ==")
    print(f"{'':52}" + "".join(f"{s:>12}" for s in sets))
    for k in keys:
        cells = []
        for s in sets:
            vals = [r[k] for r in results[s] if k in r]
            if not vals:
                cells.append(f"{'-':>12}")
            elif isinstance(vals[0], str):
                cells.append(f"{vals[0][:11]:>12}")
            else:
                med = statistics.median(vals)
                spread = (max(vals) - min(vals)) if len(vals) > 1 else 0.0
                cells.append(f"{med:>7.1f}+-{spread / 2:<3.0f}" if a_spread else f"{med:>12.1f}")
        print(f"{k[:52]:52}" + "".join(cells))


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--exe", type=Path, default=None)
    ap.add_argument("--sets", default="stock,oae,gwx")
    ap.add_argument("--scenarios", default="menu,mission,career,cycles")
    ap.add_argument("--runs", type=int, default=3)
    ap.add_argument("--cycles", type=int, default=5)
    ap.add_argument("--frames", type=int, default=300)
    ap.add_argument("--width", type=int, default=1280)
    ap.add_argument("--height", type=int, default=720)
    ap.add_argument("--compression", type=int, default=256)
    ap.add_argument("--stream-frames", type=int, default=3000)
    ap.add_argument("--stream-at", default="54.2N,7.5E")
    ap.add_argument("--stream-date", default="1941-06-01T12:00")
    ap.add_argument("--out", default=str(REPO / "tools" / "local" / "load_bench"))
    ap.add_argument("--extra", default="")
    ap.add_argument("--lock-name", default="load_bench")
    ap.add_argument("--exes", default="",
                    help="A/B: comma-separated binaries run interleaved (A B A B …) per set")
    a = ap.parse_args()
    exes = [Path(e) for e in a.exes.split(",") if e] or [a.exe or default_exe()]
    for exe in exes:
        if not exe.exists():
            print(f"no game binary at {exe}", file=sys.stderr)
            return 2
    Path(a.out).mkdir(parents=True, exist_ok=True)
    failed = False
    for scenario in a.scenarios.split(","):
        results: dict[str, list[dict]] = {}
        for s in a.sets.split(","):
            # A/B runs interleave (A B A B …), so a change of the machine's load hits both.
            for i in range(a.runs):
                for k, exe in enumerate(exes):
                    col = s if len(exes) == 1 else f"{s}:{'AB'[k] if k < 2 else k}"
                    tag = f"{scenario}-{col.replace(':', '-')}-{i + 1}"
                    print(f"running {tag}", flush=True)
                    r = run_one(exe, data_root(s), scenario, a, tag)
                    failed |= "failed" in r
                    results.setdefault(col, []).append(r)
        table(scenario, results)
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
