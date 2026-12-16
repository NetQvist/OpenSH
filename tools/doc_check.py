"""Documentation consistency checker (read-only).

Checks `documentation/`, `notes/` and `instructions/` (never `assets/`):

  size    a .md file over 400 lines or over 32 KB (`instructions/documentation-workflow.md`:
          one topic per file; split along the file's own sections)
  index   a file or subfolder that its folder's README.md does not mention (a folder
          without a README.md may be indexed by a sibling `<folder>.md` instead)
  link    a backticked or markdown-linked repository path that does not exist: any `.md`
          path, and paths starting with `instructions/`, `documentation/`, `notes/` or
          `tools/`. Resolved from the repository root, the file's folder, and the tree's
          own root (documentation/ inside documentation/, notes/ inside notes/)
  date    an ISO date (YYYY-MM-DD) in `documentation/` outside `decisions/`: the engine
          documentation describes the current state; dates belong in `notes/`
  attrib  an attribution phrase in `documentation/` outside `decisions/` ("the observer's
          account / decision / choice / priority", "as the observer ..."): the documentation
          keeps the fact and its status tag, provenance lives in `notes/`. The sensor sense of
          "observer" (a unit that observes a target) is not matched
  crate   a backticked `src/crates/...` path that does not exist (checked in all three trees)

Inside `instructions/` a path may also be relative to `documentation/`. A token that is only an
extension (`.md`) is not a path. Fenced code blocks are skipped for `link`, `date`, `attrib`
and `crate`.

Allow-list: known-harmless findings are listed in the `ALLOW` table below (repository-relative
file -> {token: reason}). A `link` or `crate` finding whose path token is listed for its file is
not reported; `size`, `index`, `date` and `attrib` findings are never allowed (fix them). Add an
entry only with a reason (history links to removed folders, gitignored local files, examples).

Usage (from anywhere inside the repository):
  python tools/doc_check.py                 # every check, all three trees
  python tools/doc_check.py --kind size,link
  python tools/doc_check.py --tree documentation
Exit 0 clean, 1 findings.
"""
import argparse
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
TREES = ("documentation", "notes", "instructions")
MAX_LINES = 400
MAX_BYTES = 32 * 1024
DATE = re.compile(r"\b20\d\d-\d\d-\d\d\b")
TICKED = re.compile(r"`([^`\n]+)`")
LINKED = re.compile(r"\]\(([^)\s]+)\)")
ROOT_PREFIXES = ("instructions/", "documentation/", "notes/", "tools/")
SKIP_PARTS = ("tools/local/", "assets/", "src/target/")
ATTRIB = re.compile(r"\bthe observer's (account|decision|choice|priority)\b|\bas the observer\b", re.I)
CRATE_TOKEN = re.compile(r"^src/crates/[\w./-]*$")

# file -> {token: reason}: findings of kind link/crate on these tokens are known-harmless.
ALLOW: dict[str, dict[str, str]] = {
    "documentation/decisions/0022-remove-enforcement-tooling.md": {
        "tools/claude-hooks/": "history: the removed tool folder",
        "tools/git-hooks/": "history: the removed tool folder",
    },
    "instructions/agents.md": {
        "brief-code.md": "gitignored local brief (tools/local/)",
        "brief-common.md": "gitignored local brief (tools/local/)",
    },
    "instructions/testing.md": {
        "src/crates/tools": "history: a removed stray folder named as the cause of a mistake",
    },
    "instructions/build-folders.md": {
        "tools/src/target": "example of a build folder to avoid",
    },
    "instructions/documentation-workflow.md": {
        "simulation/core.md": "example of a documentation-relative path",
    },
}


def md_files(tree: str) -> list[Path]:
    return sorted(p for p in (ROOT / tree).rglob("*.md") if p.is_file())


def rel(p: Path) -> str:
    return p.relative_to(ROOT).as_posix()


def prose_lines(text: str):
    """(line number, line) outside fenced code blocks."""
    fence = False
    for n, line in enumerate(text.split("\n"), 1):
        if line.lstrip().startswith("```"):
            fence = not fence
            continue
        if not fence:
            yield n, line


def check_size(files: list[Path], out: list[str]) -> None:
    for p in files:
        data = p.read_bytes()
        lines = data.count(b"\n") + (0 if data.endswith(b"\n") or not data else 1)
        if lines > MAX_LINES:
            out.append(f"{rel(p)}:1: size: {lines} lines (cap {MAX_LINES})")
        if len(data) > MAX_BYTES:
            out.append(f"{rel(p)}:1: size: {len(data) // 1024} KB (cap {MAX_BYTES // 1024} KB)")


def check_index(tree: str, out: list[str]) -> None:
    base = ROOT / tree
    folders = [base] + sorted(d for d in base.rglob("*") if d.is_dir())
    for d in folders:
        files = sorted(f for f in d.iterdir() if f.is_file() and f.suffix == ".md" and f.name != "README.md")
        subs = sorted(s for s in d.iterdir() if s.is_dir() and any(s.rglob("*.md")))
        if not files and not subs:
            continue
        readme = d / "README.md"
        if not readme.exists():
            sibling = d.parent / (d.name + ".md")
            if sibling.exists() and d != base:
                text = sibling.read_text(encoding="utf-8", errors="replace")
                for f in files:
                    if f.name not in text and f"{d.name}/{f.name}" not in text:
                        out.append(f"{rel(f)}:1: index: not mentioned in {rel(sibling)}")
            else:
                out.append(f"{rel(d)}/:1: index: folder has no README.md")
            continue
        text = readme.read_text(encoding="utf-8", errors="replace")
        for f in files:
            numbered = re.match(r"\d{4}-", f.name) and f.name[:4] in text  # ADRs are listed by number
            if f.name not in text and not numbered:
                out.append(f"{rel(f)}:1: index: not mentioned in {rel(readme)}")
        for s in subs:
            if s.name + "/" not in text and s.name not in text:
                out.append(f"{rel(s)}/:1: index: folder not mentioned in {rel(readme)}")


def candidate(token: str) -> str | None:
    """The path part of a backticked token, or None when it is not a checkable path."""
    t = token.strip()
    if not t or any(c in t for c in " *<>{}$%|=,;()[]\"'\\#…") or "://" in t:
        return None
    t = re.sub(r":\d+(?::\d+)?$", "", t)  # file.md:12
    t = t.rstrip(".:,;")
    if t == ".md" or t.startswith("."):
        return None
    if not (t.endswith(".md") or t.startswith(ROOT_PREFIXES)):
        return None
    if t.startswith(("/", "~")):
        return None
    return t


_NAMES: set[str] | None = None


def known_names() -> set[str]:
    """Every .md basename in the three trees and at the repository root."""
    global _NAMES
    if _NAMES is None:
        _NAMES = {p.name for t in TREES for p in md_files(t)} | {p.name for p in ROOT.glob("*.md")}
    return _NAMES


def exists(path: str, src: Path, tree: str) -> bool:
    """A path resolves from the root, the file's folder or the tree's root. A bare file name
    (no folder) is accepted when a file of that name exists anywhere in the trees: the docs
    name a file in another folder by its short name."""
    if any(s in path for s in SKIP_PARTS) or path.startswith("tools/local"):
        return True
    clean = path.rstrip("/")
    if "NNNN" in clean:
        return True
    bases = [ROOT, src.parent, ROOT / tree]
    if tree == "instructions":
        bases.append(ROOT / "documentation")
    for b in bases:
        if (b / clean).exists():
            return True
    if "/" not in clean and clean.endswith(".md"):
        return clean in known_names()
    return False


def allowed(p: Path, token: str) -> bool:
    return token in ALLOW.get(rel(p), {})


def check_links(files: list[Path], tree: str, out: list[str]) -> None:
    for p in files:
        text = p.read_text(encoding="utf-8", errors="replace")
        seen: set[tuple[int, str]] = set()
        for n, line in prose_lines(text):
            toks = [m.group(1) for m in TICKED.finditer(line)]
            toks += [m.group(1).split("#")[0] for m in LINKED.finditer(line) if not m.group(1).startswith(("http", "mailto", "#"))]
            for tok in toks:
                path = candidate(tok)
                if path is None or (n, path) in seen:
                    continue
                seen.add((n, path))
                if not exists(path, p, tree) and not allowed(p, path):
                    out.append(f"{rel(p)}:{n}: link: `{path}` does not exist")


def check_crates(files: list[Path], out: list[str]) -> None:
    for p in files:
        text = p.read_text(encoding="utf-8", errors="replace")
        for n, line in prose_lines(text):
            for m in TICKED.finditer(line):
                tok = re.split(r":", m.group(1).strip())[0].rstrip("/")
                if not CRATE_TOKEN.match(tok) or tok.endswith(("/", ".")) or allowed(p, tok):
                    continue
                if not (ROOT / tok).exists():
                    out.append(f"{rel(p)}:{n}: crate: `{tok}` does not exist")


def check_dates(files: list[Path], out: list[str]) -> None:
    for p in files:
        r = rel(p)
        if r.startswith("documentation/decisions/"):
            continue
        text = p.read_text(encoding="utf-8", errors="replace")
        for n, line in prose_lines(text):
            m = DATE.search(line)
            if m:
                out.append(f"{r}:{n}: date: {m.group(0)} (provenance belongs in notes/)")


def check_attrib(files: list[Path], out: list[str]) -> None:
    for p in files:
        r = rel(p)
        if r.startswith("documentation/decisions/"):
            continue
        text = p.read_text(encoding="utf-8", errors="replace")
        for n, line in prose_lines(text):
            m = ATTRIB.search(line)
            if m:
                out.append(f"{r}:{n}: attrib: \"{m.group(0)}\" (state the fact with its status tag; provenance belongs in notes/)")


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--kind", default="size,index,link,date,attrib,crate", help="comma-separated checks to run")
    ap.add_argument("--tree", choices=TREES, help="only this tree")
    args = ap.parse_args()
    kinds = {k.strip() for k in args.kind.split(",") if k.strip()}
    out: list[str] = []
    for tree in ([args.tree] if args.tree else TREES):
        files = md_files(tree)
        if "size" in kinds:
            check_size(files, out)
        if "index" in kinds:
            check_index(tree, out)
        if "link" in kinds:
            check_links(files, tree, out)
        if "crate" in kinds:
            check_crates(files, out)
        if "date" in kinds and tree == "documentation":
            check_dates(files, out)
        if "attrib" in kinds and tree == "documentation":
            check_attrib(files, out)
    for line in out:
        print(line)
    counts = {k: sum(1 for o in out if f": {k}:" in o) for k in ("size", "index", "link", "date", "attrib", "crate")}
    print(f"doc_check: {len(out)} findings " + " ".join(f"{k}={v}" for k, v in counts.items()), file=sys.stderr)
    return 1 if out else 0


if __name__ == "__main__":
    sys.exit(main())
