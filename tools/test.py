#!/usr/bin/env python3
"""Run OpenSH test groups (instructions/test-runs.md).

Agents test only what they change; the coordinator runs the full suites on a clean snapshot
before a commit.

  python tools/test.py quick <crate> [<crate> ...]      unit tests of touched crates (no GPU)
  python tools/test.py unit  <crate> [<crate> ...]      unit + gpu tests of the crates
  python tools/test.py area  <area> [-p <crate>] [--sets stock,oae,gwx] [--slow]
                                                        one real-data group, e.g. `area tdc`
                                                        runs real_tdc_* (release); --slow adds
                                                        the slow and stress tests
  python tools/test.py real-fast [--sets ...]           all real-data groups except slow ones
  python tools/test.py full [--sets ...]                coordinator: fmt, clippy, all tests,
                                                        all ignored tests (real, slow, stress)
  python tools/test.py audit                            dependency advisories (cargo-audit,
                                                        RustSec database); also run by `full`

Options: --target-dir DIR (default: cargo's, i.e. src/target), --jobs N (CARGO_BUILD_JOBS),
--threads N (test threads), --dry-run (print the commands), --no-nextest (plain cargo test).
Extra arguments after `--` go to the test runner (e.g. a name filter for `cargo test`).

Data sets come from OPENSH_DATA, OPENSH_DATA_OAE, OPENSH_DATA_GWX; when one is unset the
default `../assets/<set>` (relative to src/) is used if it exists. `--sets` limits the run to
the named sets by leaving the other variables unset; `full` sets OPENSH_REQUIRE_DATA to the
chosen sets, so a real-data test of a set without data fails instead of skipping. Uses cargo-nextest when installed
(per-test times, parallel binaries, the profiles in src/.config/nextest.toml); otherwise
falls back to `cargo test`.
"""

from __future__ import annotations

import argparse
import os
import re
import shutil
import subprocess
import sys
import time
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
SRC = REPO / "src"
SETS = {"stock": "OPENSH_DATA", "oae": "OPENSH_DATA_OAE", "gwx": "OPENSH_DATA_GWX"}


def has_nextest() -> bool:
    try:
        r = subprocess.run(
            ["cargo", "nextest", "--version"], cwd=SRC, capture_output=True, text=True
        )
    except OSError:
        return False
    return r.returncode == 0


def data_env(sets: list[str]) -> dict[str, str]:
    """The environment with only the chosen data-set variables set."""
    env = dict(os.environ)
    for name, var in SETS.items():
        if name not in sets:
            env.pop(var, None)
            continue
        if not env.get(var) and (SRC / ".." / "assets" / name).is_dir():
            env[var] = f"../assets/{name}"
    missing = [n for n in sets if not env.get(SETS[n])]
    if missing:
        print(f"note: no data root for {', '.join(missing)}; those tests skip", file=sys.stderr)
    return env


def run(cmd: list[str], env: dict[str, str], dry: bool) -> int:
    print("+", " ".join(cmd), flush=True)
    if dry:
        return 0
    start = time.monotonic()
    code = subprocess.run(cmd, cwd=SRC, env=env).returncode
    print(f"  ({time.monotonic() - start:.0f} s, exit {code})", flush=True)
    return code


def area_targets(area: str) -> list[tuple[str, str]]:
    """(crate, test target) pairs whose files define a `real_<area>…` or `stress_<area>…`
    test, so that only those binaries are built."""
    pattern = re.compile(rf"\bfn\s+(?:real|stress)_{re.escape(area)}\w*\s*\(")
    out: set[tuple[str, str]] = set()
    for tests in (SRC / "crates").glob("*/tests"):
        crate = tests.parent.name
        for f in tests.rglob("*.rs"):
            try:
                text = f.read_text(encoding="utf-8", errors="replace")
            except OSError:
                continue
            if not pattern.search(text):
                continue
            rel = f.relative_to(tests)
            # tests/<name>.rs is target <name>; tests/<dir>/**.rs belongs to target <dir>.
            target = rel.stem if len(rel.parts) == 1 else rel.parts[0]
            out.add((crate, target))
    return sorted(out)


def packages(crates: list[str]) -> list[str]:
    out: list[str] = []
    for c in crates:
        out += ["-p", c if c == "opensh" or c.startswith("opensh-") else f"opensh-{c}"]
    return out


def common(args: argparse.Namespace) -> list[str]:
    out: list[str] = []
    if args.target_dir:
        out += ["--target-dir", args.target_dir]
    return out


def test_cmd(
    args: argparse.Namespace,
    pkgs: list[str],
    *,
    profile: str,
    release: bool,
    ignored: str,
    filterset: str | None = None,
    name_filter: str | None = None,
) -> list[str]:
    """One test command: nextest with a profile, or cargo test with the closest equivalent."""
    scope = pkgs or ["--workspace"]
    # Optimised builds use the `realtest` profile (release without LTO).
    if args.nextest:
        mode = ["--cargo-profile", "realtest"] if release else []
        cmd = ["cargo", "nextest", "run", *scope, *mode, *common(args), "--profile", profile]
        cmd += ["--run-ignored", ignored]
        if args.threads:
            cmd += ["--test-threads", str(args.threads)]
        if filterset:
            cmd += ["-E", filterset]
        return cmd + args.extra
    mode = ["--profile", "realtest"] if release else []
    cmd = ["cargo", "test", *scope, *mode, *common(args), "--"]
    cmd += {"default": [], "only": ["--ignored"], "all": ["--include-ignored"]}[ignored]
    if args.threads:
        cmd += [f"--test-threads={args.threads}"]
    if name_filter:
        cmd.append(name_filter)
    if profile == "real-fast":
        for name in slow_tests():
            cmd += ["--skip", name]
    return cmd + args.extra


def slow_tests() -> list[str]:
    """What `real-fast` leaves out, for the `cargo test` fallback: the slow list of
    src/.config/nextest.toml plus `_slow_` and `stress_` names."""
    try:
        text = (SRC / ".config" / "nextest.toml").read_text(encoding="utf-8")
    except OSError:
        text = ""
    section = text.split("[profile.real-fast]", 1)[-1].split("\n[profile.", 1)[0]
    return ["_slow_", "stress_", *re.findall(r"test\(/\\b(\w+)\$/\)", section)]


# Dependency advisories: fails on a known vulnerability; unmaintained crates only warn.
AUDIT = ["cargo", "audit"]


def main() -> int:
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    p.add_argument("command", choices=["quick", "unit", "area", "real-fast", "full", "audit"])
    p.add_argument("names", nargs="*", help="crates (quick/unit) or one area (area)")
    p.add_argument("-p", "--package", action="append", default=[], help="crate(s) for area")
    p.add_argument("--sets", default="stock,oae,gwx", help="data sets, comma-separated")
    p.add_argument("--slow", action="store_true", help="area: include slow and stress tests")
    p.add_argument("--target-dir")
    p.add_argument("--jobs", type=int)
    p.add_argument("--threads", type=int)
    p.add_argument("--dry-run", action="store_true")
    p.add_argument("--no-nextest", action="store_true")
    argv = sys.argv[1:]
    extra: list[str] = []
    if "--" in argv:
        i = argv.index("--")
        argv, extra = argv[:i], argv[i + 1 :]
    args = p.parse_args(argv)
    args.extra = extra
    args.nextest = not args.no_nextest and has_nextest()
    if not args.nextest and not args.no_nextest:
        print("note: cargo-nextest not found; using cargo test", file=sys.stderr)

    sets = [s.strip() for s in args.sets.split(",") if s.strip()]
    for s in sets:
        if s not in SETS:
            p.error(f"unknown data set {s!r} (stock, oae, gwx)")
    env = data_env(sets)
    if args.jobs:
        env["CARGO_BUILD_JOBS"] = str(args.jobs)
    dry = args.dry_run

    if args.command in ("quick", "unit"):
        if not args.names:
            p.error(f"{args.command}: name the crates you changed (e.g. `quick sim`)")
        profile = "quick" if args.command == "quick" else "default"
        cmd = test_cmd(args, packages(args.names), profile=profile, release=False, ignored="default")
        if not args.nextest and args.command == "quick":
            cmd += ["--skip", "gpu_"]
        return run(cmd, env, dry)

    if args.command == "area":
        if len(args.names) != 1:
            p.error("area: give one area name, e.g. `area tdc` for real_tdc_*")
        area = args.names[0].removeprefix("real_").removeprefix("stress_")
        # Without --slow the real-fast profile's filter (no slow, no stress) applies too.
        fs = f"test(/(^|::)(real|stress)_{area}/)"
        scope = packages(args.package)
        if not scope:
            targets = area_targets(area)
            if not targets:
                p.error(f"area: no test named real_{area}* or stress_{area}* found")
            for crate, target in targets:
                scope += ["-p", crate, "--test", target]
        cmd = test_cmd(
            args,
            scope,
            profile="real-full" if args.slow else "real-fast",
            release=True,
            ignored="only",
            filterset=fs,
            name_filter=f"real_{area}",
        )
        return run(cmd, env, dry)

    if args.command == "audit":
        return run(AUDIT, env, dry)

    if args.command == "real-fast":
        cmd = test_cmd(args, [], profile="real-fast", release=True, ignored="only", name_filter="real_")
        return run(cmd, env, dry)

    # full: the coordinator's check on a clean snapshot. A chosen set without data fails its
    # tests instead of skipping them (opensh-testkit, OPENSH_REQUIRE_DATA).
    env.setdefault("OPENSH_REQUIRE_DATA", ",".join(sets))
    steps = [
        ["cargo", "fmt", "--all", "--check"],
        ["cargo", "clippy", "--workspace", "--all-targets", *common(args), "--", "-D", "warnings"],
        test_cmd(args, [], profile="default", release=False, ignored="default"),
        test_cmd(args, [], profile="real-full", release=True, ignored="only"),
    ]
    if shutil.which("cargo-audit"):
        steps.append(AUDIT)
    else:
        print("note: cargo-audit not found; skipping the dependency audit", file=sys.stderr)
    if args.nextest:
        # nextest does not run doctests.
        steps.insert(3, ["cargo", "test", "--workspace", "--doc", *common(args)])
    failed = 0
    for cmd in steps:
        failed |= run(cmd, env, dry) != 0
    return 1 if failed else 0


if __name__ == "__main__":
    shutil.which("cargo") or sys.exit("cargo not on PATH")
    sys.exit(main())
