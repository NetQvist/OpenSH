#!/usr/bin/env python3
"""Career patrol soak (documentation/game/tests.md, "Soak").

Builds the soak test binary once (`opensh/tests/stress_soak.rs`), then runs one process per
data set, start year and seed in parallel: a new career's first patrol, headless, from the
berth through the patrol grid and back, with a scripted captain (transit round the land,
torpedo attacks on merchants, dives from aircraft and escorts, U-tanker visits, radio
reports), save -> load -> continue checks, the heap and the time per simulated hour, and
every warning. Prints one line per run and the problems found.

  python tools/soak.py                                  stock, OAE, GWX x 1940, 1942, 1943, seed 1
  python tools/soak.py --sets stock --years 1941 --seeds 1,2,3
  python tools/soak.py --station-hours 6 --max-days 10  shorter patrols

Options: --jobs N (parallel runs, default half the cores), --target-dir DIR (default
$OPENSH_BUILD/soak, else src/target), --src DIR (the workspace to build, default src/; e.g. a
clean worktree's), --out DIR (logs and summaries, default tools/local/soak), --no-build (use
the binary last built into the same --out; fails when there is none). Data sets come from OPENSH_DATA, OPENSH_DATA_OAE, OPENSH_DATA_GWX,
else ../assets/<set> relative to src/. Exit code 1 when a run failed or found a problem.
"""

from __future__ import annotations

import argparse
import concurrent.futures
import json
import os
import subprocess
import sys
import time
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
SRC = REPO / "src"
SETS = {"stock": "OPENSH_DATA", "oae": "OPENSH_DATA_OAE", "gwx": "OPENSH_DATA_GWX"}
TEST = "stress_soak_career_patrol"


def data_env() -> dict[str, str]:
    # Quiet mode in case anything opens a window or sound (the soak itself is headless).
    env = dict(os.environ, OPENSH_QUIET="1")
    for name, var in SETS.items():
        if not env.get(var):
            default = REPO / "assets" / name
            if default.is_dir():
                env[var] = str(default)
        elif not Path(env[var]).is_absolute():
            env[var] = str((SRC / env[var]).resolve())
    return env


def build(src: Path, target: Path | None) -> Path:
    env = dict(os.environ)
    if target:
        env["CARGO_TARGET_DIR"] = str(target)
    env.setdefault("CARGO_INCREMENTAL", "0")
    cmd = [
        "cargo", "test", "--release", "-p", "opensh", "--test", "stress_soak",
        "--no-run", "--message-format=json",
    ]
    print("building:", " ".join(cmd), flush=True)
    r = subprocess.run(cmd, cwd=src, env=env, capture_output=True, text=True,
                       encoding="utf-8", errors="replace")
    exe = None
    for line in r.stdout.splitlines():
        try:
            msg = json.loads(line)
        except json.JSONDecodeError:
            continue
        if msg.get("reason") == "compiler-artifact" and msg.get("executable") and \
                msg.get("target", {}).get("name") == "stress_soak":
            exe = msg["executable"]
        if msg.get("reason") == "compiler-message":
            rendered = msg.get("message", {}).get("rendered", "")
            if msg.get("message", {}).get("level") == "error":
                print(rendered, file=sys.stderr)
    if r.returncode != 0 or not exe:
        print(r.stderr[-4000:], file=sys.stderr)
        sys.exit("build failed")
    return Path(exe)


def run_one(exe: Path, env: dict[str, str], spec: str, out: Path) -> dict:
    label = spec.replace(":", "-")
    log = out / f"{label}.log"
    e = dict(env)
    e["OPENSH_SOAK_RUN"] = spec
    e["OPENSH_SOAK_OUT"] = str(out)
    t = time.time()
    with open(log, "w", encoding="utf-8", errors="replace") as f:
        p = subprocess.run([str(exe), "--ignored", "--nocapture", "--exact", TEST],
                           env=e, stdout=subprocess.PIPE, stderr=f, text=True,
                           encoding="utf-8", errors="replace")
    stdout = p.stdout
    with open(log, "a", encoding="utf-8", errors="replace") as f:
        f.write("\n---- stdout ----\n" + stdout)
    summary = next((l for l in reversed(stdout.splitlines()) if l.startswith("SOAK ")), "")
    block, problems, keep = [], [], False
    for l in stdout.splitlines():
        if l.startswith("== soak"):
            keep = True
        if keep:
            block.append(l)
        if l.strip().startswith("problems ("):
            keep = "problems"
        elif keep == "problems" and l.startswith("    "):
            problems.append(l.strip())
        elif keep == "problems":
            keep = False
    if p.returncode != 0 and not problems and not summary:
        panic = [l for l in stdout.splitlines() if "panicked" in l]
        problems.append(f"exit {p.returncode}: {(panic or ['no summary'])[0]}")
    return {
        "spec": spec, "code": p.returncode, "summary": summary, "problems": problems,
        "block": block, "wall": time.time() - t, "log": log,
    }


def fields(summary: str) -> dict[str, str]:
    out = {}
    for item in summary.split()[2:]:
        if "=" in item:
            k, v = item.split("=", 1)
            out[k] = v
    return out


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__,
                                 formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--sets", default="stock,oae,gwx")
    ap.add_argument("--years", default="1940,1942,1943")
    ap.add_argument("--seeds", default="1")
    ap.add_argument("--jobs", type=int, default=max(1, (os.cpu_count() or 4) // 2))
    ap.add_argument("--max-days", type=float)
    ap.add_argument("--station-hours", type=int)
    ap.add_argument("--src", type=Path, default=SRC)
    ap.add_argument("--target-dir", type=Path)
    ap.add_argument("--out", type=Path, default=REPO / "tools" / "local" / "soak")
    ap.add_argument("--no-build", action="store_true")
    a = ap.parse_args()

    target = a.target_dir
    if target is None and os.environ.get("OPENSH_BUILD"):
        target = Path(os.environ["OPENSH_BUILD"]) / "soak"
    a.out.mkdir(parents=True, exist_ok=True)
    stamp = a.out / "exe.txt"
    if a.no_build:
        # Never build behind --no-build: a fresh --out has no stamp, and building would take
        # the default --src (the working tree), not the build meant.
        if not stamp.exists():
            sys.exit(f"--no-build: no {stamp} (run once without --no-build into this --out)")
        exe = Path(stamp.read_text().strip())
    else:
        exe = build(a.src.resolve(), target)
        stamp.write_text(str(exe))
    env = data_env()
    if a.max_days:
        env["OPENSH_SOAK_MAX_DAYS"] = str(a.max_days)
    if a.station_hours:
        env["OPENSH_SOAK_STATION_HOURS"] = str(a.station_hours)
    sets = [s for s in a.sets.split(",") if s]
    missing = [s for s in sets if not env.get(SETS.get(s, ""))]
    if missing:
        print("no data for:", ", ".join(missing), "(skipped)")
    specs = [f"{s}:{y}:{seed}" for s in sets if s not in missing
             for y in a.years.split(",") for seed in a.seeds.split(",")]
    print(f"{len(specs)} runs, {a.jobs} at a time; logs in {a.out}", flush=True)
    results = []
    with concurrent.futures.ThreadPoolExecutor(a.jobs) as pool:
        futures = {pool.submit(run_one, exe, env, s, a.out): s for s in specs}
        for f in concurrent.futures.as_completed(futures):
            r = f.result()
            results.append(r)
            state = "ok" if r["code"] == 0 else "FAIL"
            print(f"  {r['spec']:<16} {state:<4} {r['wall']:6.0f} s  {len(r['problems'])} problems",
                  flush=True)
    results.sort(key=lambda r: specs.index(r["spec"]))
    cols = ["days", "ended", "grid", "attacks", "torpedoes", "kills", "dives", "evasions",
            "tows", "roundtrips", "s_per_hour", "tick_p50_us", "tick_p99_us", "reached_x",
            "heap_mb", "warnings"]
    print()
    print(f"{'run':<16} {'res':<4} " + " ".join(f"{c:>10}" for c in cols))
    for r in results:
        f = fields(r["summary"])
        state = "ok" if r["code"] == 0 else "FAIL"
        print(f"{r['spec']:<16} {state:<4} " + " ".join(f"{f.get(c, '-'):>10}" for c in cols))
    print()
    failed = 0
    for r in results:
        if r["code"] != 0 or r["problems"]:
            failed += 1
        f = fields(r["summary"])
        classes = f.get("warn_classes", "")
        if r["problems"] or classes:
            print(f"{r['spec']}: (log {r['log']})")
            for p in r["problems"]:
                print("   ", p[:600])
            if classes:
                print("    warnings:", classes)
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
