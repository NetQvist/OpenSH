#!/usr/bin/env python3
"""Make a release archive of the OpenSH binaries (documentation/building.md, "Release build").

  python tools/release.py [--target-dir DIR] [--out DIR] [--bins a,b] [--with-inspect]
                          [--skip-build] [--version X] [--allow-dirty]

Steps: pre-checks (clean tree, name check), a locked release build with local paths remapped,
a staged folder `opensh-<version>-<platform>` (binaries, LICENSE, THIRD-PARTY-NOTICES.md,
README.txt), a leak check of the staged folder (forbidden names, local paths, data files),
then a .zip (Windows) or .tar.gz and a SHA-256 file. Standard library only.
Exit 0 ok, 1 failure.
"""
import argparse
import hashlib
import os
import platform
import re
import shutil
import subprocess
import sys
import tarfile
import time
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SRC = ROOT / "src"
sys.path.insert(0, str(Path(__file__).resolve().parent))
import name_check  # noqa: E402

DATA_EXT = {".dat", ".sim", ".zon", ".cfg", ".tga", ".dds", ".eqp", ".upc", ".wav", ".ogg",
            ".mis", ".gr2", ".anm", ".snd"}
EXE = ".exe" if sys.platform == "win32" else ""


class Fail(Exception):
    pass


def run(cmd, **kw):
    return subprocess.run(cmd, cwd=kw.pop("cwd", ROOT), capture_output=True, text=True, **kw)


def workspace_version() -> str:
    text = (SRC / "Cargo.toml").read_text(encoding="utf-8")
    sec = re.search(r"^\[workspace\.package\](.*?)(?=^\[|\Z)", text, re.S | re.M)
    m = re.search(r'^version\s*=\s*"([^"]+)"', sec.group(1) if sec else "", re.M)
    if not m:
        raise Fail("no version in src/Cargo.toml [workspace.package]; pass --version")
    return m.group(1)


def platform_tag() -> str:
    osn = {"win32": "windows", "linux": "linux", "darwin": "macos"}.get(sys.platform, sys.platform)
    arch = platform.machine().lower().replace("amd64", "x86_64").replace("arm64", "aarch64")
    return f"{osn}-{arch}"


def commit_hash() -> str:
    return run(["git", "rev-parse", "HEAD"]).stdout.strip()


def public_url():
    r = run(["git", "remote", "get-url", "origin"])
    if r.returncode:
        return None
    u = r.stdout.strip()
    m = re.match(r"(?:https?://(?:[^@/]+@)?|git@|ssh://git@)github\.com[:/]([\w.-]+/[\w.-]+?)(?:\.git)?/?$", u)
    return f"https://github.com/{m.group(1)}" if m else None


def pre_checks(allow_dirty: bool):
    dirty = run(["git", "status", "--porcelain", "--untracked-files=no"]).stdout.strip()
    if dirty and not allow_dirty:
        raise Fail("the git tree has tracked changes (commit them or pass --allow-dirty):\n" + dirty)
    if dirty:
        print("note: building a dirty tree (--allow-dirty); the commit hash may not match")
    r = run([sys.executable, str(ROOT / "tools" / "name_check.py"), "--all"])
    if r.returncode == 2:
        raise Fail("OPENSH_FORBIDDEN_NAMES is not set; the name check cannot run (see "
                   "instructions/naming.md)")
    if r.returncode:
        raise Fail("name check failed:\n" + r.stderr[:2000])


def path_forms(p: Path) -> list[str]:
    s = str(p)
    return list(dict.fromkeys([s, s.replace("\\", "/"), s.replace("/", "\\")]))


def build_env(target: Path) -> dict:
    env = dict(os.environ)
    env["CARGO_TARGET_DIR"] = str(target)
    env.pop("CARGO_INCREMENTAL", None)
    env["CARGO_INCREMENTAL"] = "0"
    cargo_home = Path(os.environ.get("CARGO_HOME") or Path.home() / ".cargo")
    rustup_home = Path(os.environ.get("RUSTUP_HOME") or Path.home() / ".rustup")
    flags = []
    # Keep flags the caller already set; ours are appended.
    if env.get("CARGO_ENCODED_RUSTFLAGS"):
        flags += env["CARGO_ENCODED_RUSTFLAGS"].split("\x1f")
    elif env.get("RUSTFLAGS"):
        flags += env["RUSTFLAGS"].split()
    for src, dst in ((ROOT, "/opensh"), (cargo_home, "/cargo"), (rustup_home, "/rustup"),
                     (target, "/target"), (Path.home(), "/home")):
        for form in path_forms(src):
            flags += ["--remap-path-prefix", f"{form}={dst}"]
    if sys.platform == "win32":
        # Do not record the PDB's build path in the executable.
        flags += ["-C", "link-arg=/PDBALTPATH:%_PDB%"]
    env["CARGO_ENCODED_RUSTFLAGS"] = "\x1f".join(flags)
    env.pop("RUSTFLAGS", None)
    return env


def build(bins: list[str], target: Path):
    target.mkdir(parents=True, exist_ok=True)
    env = build_env(target)
    t0 = time.time()
    for b in bins:
        print(f"building {b} ...", flush=True)
        r = subprocess.run(["cargo", "build", "--release", "--locked", "-p", b], cwd=SRC, env=env)
        if r.returncode:
            raise Fail(f"cargo build of {b} failed")
    print(f"build time: {time.time() - t0:.0f} s")


def mask(term: str) -> str:
    return f"{term[:1]}*x{len(term)}"


def forbidden_literals() -> list[str]:
    """Plain letters-and-digits form of every forbidden term (hard and soft)."""
    raw = ";".join(name_check.env_values(name_check.VAR))
    out = []
    for entry in raw.split(";"):
        _, _, term = entry.strip().partition(":")
        t = "".join(c for c in term.lower() if c.isalnum())
        if t:
            out.append((t, entry.strip().lower().startswith("soft")))
    return out


def printable_run(blob: bytes, off: int, length: int) -> int:
    lo = off
    while lo > 0 and 0x20 <= blob[lo - 1] < 0x7f and off - lo < 64:
        lo -= 1
    hi = off + length
    while hi < len(blob) and 0x20 <= blob[hi] < 0x7f and hi - off < 64:
        hi += 1
    return hi - lo


def hits(blob: bytes, needle: str, whole: bool = False):
    """Case-insensitive ASCII and UTF-16LE matches of needle; yields (offset, kind)."""
    n = needle.encode("utf-8", "replace")
    for kind, pat in (("ascii", n), ("utf16", needle.encode("utf-16-le"))):
        if not pat:
            continue
        if whole:  # abbreviations: whole tokens only (short strings occur by chance)
            rx = re.compile(b"(?<![A-Za-z0-9])" + re.escape(pat) + b"(?![A-Za-z0-9])", re.I)
        else:
            rx = re.compile(re.escape(pat), re.I)
        for m in rx.finditer(blob):
            if whole and kind == "ascii" and printable_run(blob, m.start(), len(pat)) < 12:
                continue  # a short token between code bytes is an immediate, not a string
            yield m.start(), kind, len(pat)


def context(blob: bytes, off: int, length: int, secret: str) -> str:
    seg = blob[max(0, off - 40): off + length + 40]
    txt = seg.replace(b"\0", b"").decode("ascii", "replace")
    txt = re.sub(r"[^\x20-\x7e]", ".", txt)
    return re.sub(re.escape(secret), "<hit>", txt, flags=re.I)


def leak_check(stage: Path, bins: list[str]) -> list[str]:
    problems = []
    terms = forbidden_literals()
    paths = {"repo path": ROOT, "home path": Path.home()}
    if os.environ.get("OPENSH_GAME"):
        paths["$OPENSH_GAME path"] = Path(os.environ["OPENSH_GAME"])
    for f in sorted(stage.rglob("*")):
        rel = f.relative_to(stage)
        if f.is_dir():
            continue
        if f.suffix.lower() in DATA_EXT:
            problems.append(f"{rel}: data file extension")
        low = str(rel).lower()
        for t, soft in terms:
            if not soft and t in re.sub(r"[^a-z0-9]", "", low) or (
                    soft and re.search(r"(?<![a-z0-9])" + t + r"(?![a-z0-9])", low)):
                problems.append(f"{rel}: file name holds forbidden term {mask(t)}")
        blob = f.read_bytes()
        is_bin = f.name in {b + EXE for b in bins}
        if is_bin or f.suffix.lower() in {".txt", ".md"}:
            for t, soft in terms:
                for off, kind, ln in hits(blob, t, soft):
                    problems.append(f"{rel}@{off} ({kind}): forbidden term {mask(t)}: "
                                    f"...{context(blob, off, ln, t)}...")
        if is_bin:
            for label, p in paths.items():
                for form in path_forms(p):
                    for off, kind, ln in hits(blob, form):
                        problems.append(f"{rel}@{off} ({kind}): {label}: "
                                        f"...{context(blob, off, ln, form)}...")
    return problems


def write_readme(stage: Path, version: str, commit: str, url, bins: list[str]):
    lines = [
        f"OpenSH {version}",
        "",
        "OpenSH is an open-source (GPL-3.0-or-later) game engine for an old Second World War",
        "submarine game. It ships NO game data: you need your own copy of the game's data.",
        "",
        "Run:   " + " ".join(f"{b}{EXE}" for b in bins[:1]) + " --data <path to the data root>",
        "       (or set the OPENSH_DATA environment variable)",
        "Needs: a Vulkan-capable GPU and driver, 64-bit "
        + platform_tag().split("-")[0].capitalize()
        + ".",
        "Settings: %APPDATA%\\OpenSH\\settings.ini on Windows, else $XDG_CONFIG_HOME/opensh/"
        "settings.ini or ~/.config/opensh/settings.ini (override with OPENSH_CONFIG).",
        "",
        "Files: " + ", ".join(f"{b}{EXE}" for b in bins) + ", LICENSE, THIRD-PARTY-NOTICES.md",
        f"Built from commit {commit}.",
    ]
    if url:
        lines.append(f"Source: {url}")
    (stage / "README.txt").write_text("\n".join(lines) + "\n", encoding="utf-8", newline="\n")


def sha256(p: Path) -> str:
    h = hashlib.sha256()
    with p.open("rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def archive(stage: Path, out: Path) -> Path:
    if sys.platform == "win32":
        arc = out / (stage.name + ".zip")
        with zipfile.ZipFile(arc, "w", zipfile.ZIP_DEFLATED, compresslevel=9) as z:
            for f in sorted(stage.rglob("*")):
                if f.is_file():
                    z.write(f, f"{stage.name}/{f.relative_to(stage).as_posix()}")
    else:
        arc = out / (stage.name + ".tar.gz")
        with tarfile.open(arc, "w:gz") as t:
            t.add(stage, arcname=stage.name)
    return arc


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    bm = os.environ.get("OPENSH_BUILD")
    ap.add_argument("--target-dir", help="absolute cargo target folder (default "
                    "$OPENSH_BUILD/release if set, else src/target/release-build)")
    ap.add_argument("--out", default=str(ROOT / "dist"), help="output folder (default dist/)")
    ap.add_argument("--bins", default="opensh,opensh-viewer")
    ap.add_argument("--with-inspect", action="store_true", help="also ship opensh-inspect")
    ap.add_argument("--skip-build", action="store_true")
    ap.add_argument("--version")
    ap.add_argument("--allow-dirty", action="store_true")
    a = ap.parse_args()
    try:
        bins = [b for b in a.bins.split(",") if b]
        if a.with_inspect and "opensh-inspect" not in bins:
            bins.append("opensh-inspect")
        if a.target_dir:
            target = Path(a.target_dir)
        elif bm:
            target = Path(bm) / "release"
        else:
            target = SRC / "target" / "release-build"
        if not target.is_absolute():
            raise Fail("--target-dir must be absolute (a relative one is read from the folder "
                       "cargo runs in; instructions/build-folders.md)")
        version = a.version or workspace_version()
        pre_checks(a.allow_dirty)
        commit = commit_hash()
        if not a.skip_build:
            build(bins, target)
        out = Path(a.out).resolve()
        out.mkdir(parents=True, exist_ok=True)
        stage = out / f"opensh-{version}-{platform_tag()}"
        if stage.exists():
            shutil.rmtree(stage)
        stage.mkdir()
        for b in bins:
            src = target / "release" / (b + EXE)
            if not src.is_file():
                raise Fail(f"missing binary {src.name} in the target folder")
            shutil.copy2(src, stage / src.name)
        shutil.copy2(ROOT / "LICENSE", stage / "LICENSE")
        shutil.copy2(ROOT / "THIRD-PARTY-NOTICES.md", stage / "THIRD-PARTY-NOTICES.md")
        write_readme(stage, version, commit, public_url(), bins)
        problems = leak_check(stage, bins)
        if problems:
            for p in problems[:40]:
                print("LEAK:", p, file=sys.stderr)
            if len(problems) > 40:
                print(f"... and {len(problems) - 40} more", file=sys.stderr)
            raise Fail(f"leak check failed ({len(problems)} hits); staged folder kept at {stage}")
        arc = archive(stage, out)
        digest = sha256(arc)
        sumfile = arc.with_name(arc.name + ".sha256")
        sumfile.write_text(f"{digest}  {arc.name}\n", encoding="utf-8", newline="\n")
        shutil.rmtree(stage)
        print(f"commit {commit}")
        with (zipfile.ZipFile(arc) if arc.suffix == ".zip" else tarfile.open(arc)) as z:
            items = ([(i.filename, i.file_size) for i in z.infolist()] if arc.suffix == ".zip"
                     else [(m.name, m.size) for m in z.getmembers() if m.isfile()])
        for n, s in items:
            print(f"  {n}  {s:,} bytes")
        print(f"archive {arc} ({arc.stat().st_size:,} bytes)")
        print(f"sha256  {digest}  ({sumfile.name})")
        return 0
    except Fail as e:
        print(f"release: {e}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    sys.exit(main())
