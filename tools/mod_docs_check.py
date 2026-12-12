#!/usr/bin/env python3
"""Check the approved mod-pack documents against the register (ADR 0020).

Reads the register table in notes/mod-docs/README.md, recomputes each document folder's
fingerprint under $OPENSH_MOD_DOCS and reports documents that changed since their audit (a
changed document must not be used until it is audited again) and folders that are not in the
register (not approved). Read-only: it never writes to the documentation set.

Fingerprint: SHA-256 over the lines "<sha256 of file>  <path>\n" of every file in the folder,
paths relative to the set's root with forward slashes, sorted by path; first 16 hex digits.

Exit codes: 0 all registered documents match, 1 a mismatch or a missing document, 2 usage.
"""

import hashlib
import os
import re
import sys
from pathlib import Path

REGISTER = Path(__file__).resolve().parent.parent / "notes" / "mod-docs" / "README.md"
ROW = re.compile(r"^\| `([^`]+)` \| `([0-9a-f]{16})` \|")


def fingerprint(root: Path, folder: str) -> str:
    base = root / folder
    files = sorted(p.relative_to(root).as_posix() for p in base.rglob("*") if p.is_file())
    outer = hashlib.sha256()
    for rel in files:
        digest = hashlib.sha256((root / rel).read_bytes()).hexdigest()
        outer.update(f"{digest}  {rel}\n".encode())
    return outer.hexdigest()[:16]


def main() -> int:
    env = os.environ.get("OPENSH_MOD_DOCS")
    if not env:
        print("OPENSH_MOD_DOCS is not set", file=sys.stderr)
        return 2
    root = Path(env)
    rows = [m.groups() for line in REGISTER.read_text(encoding="utf-8").splitlines()
            if (m := ROW.match(line))]
    bad = 0
    for folder, want in rows:
        if not (root / folder).is_dir():
            print(f"missing: {folder}")
            bad += 1
            continue
        got = fingerprint(root, folder)
        if got != want:
            print(f"changed since audit (do not use): {folder} {got} != {want}")
            bad += 1
    registered = {f for f, _ in rows}
    for pack in sorted(p for p in root.iterdir() if p.is_dir()):
        for doc in sorted(d for d in pack.rglob("*") if d.is_dir() and d.name != "images"):
            rel = doc.relative_to(root).as_posix()
            if any(f.startswith(rel + "/") for f in registered) or rel in registered:
                continue
            if any(rel.startswith(f + "/") for f in registered):
                continue
            print(f"not in the register (not approved): {rel}")
    print(f"{len(rows) - bad} of {len(rows)} approved documents match")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
