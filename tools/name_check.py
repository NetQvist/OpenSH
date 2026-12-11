"""Forbidden-name checker.

The forbidden terms are NOT stored in the repository. They come from the environment
variable OPENSH_FORBIDDEN_NAMES: the union of the process value and, on Windows, the
persistent user variable in the registry. Format: entries separated by ';', each
"hard:<term>" or "soft:<term>".

  * hard terms are always forbidden: any case, any separators or punctuation between their
    letters (also across line breaks), accents, zero-width characters, HTML entities, URL
    escapes and common look-alike letters are normalised away.
  * soft terms (abbreviations) are matched as whole tokens (with separators), and also when
    glued to a preceding word ("Open" + abbreviation). They are allowed only on lines that
    carry the marker `name-check: allow-abbrev`.

Not caught (accepted): words inserted into a title, spelled-out numbers, digit-for-letter
swaps. Reviewers must still read for these.

Usage (from anywhere inside the repository):
  python tools/name_check.py --staged      # staged files + paths (pre-commit)
  python tools/name_check.py --all         # every tracked file
  python tools/name_check.py --msg FILE    # a commit message (commit-msg)
  python tools/name_check.py FILE...       # arbitrary files
Exit 0 clean, 1 violation, 2 OPENSH_FORBIDDEN_NAMES not set.
"""
import os
import re
import subprocess
import sys
import unicodedata

VAR = "OPENSH_FORBIDDEN_NAMES"
ALLOW = "name-check: allow-abbrev"
SEP = r"[\W_]*"
HOMOGLYPHS = str.maketrans("аеорсхуіјѕԁԛԝАЕОРСХУІЈЅΑΒΕΖΗΙΚΜΝΟΡΤΥΧ",
                           "aeopcxyijsdqwAEOPCXYIJSABEZHIKMNOPTYX")


def env_values(name: str) -> list[str]:
    vals = [os.environ.get(name, "")]
    if sys.platform == "win32":
        try:
            import winreg

            with winreg.OpenKey(winreg.HKEY_CURRENT_USER, "Environment") as k:
                vals.append(winreg.QueryValueEx(k, name)[0])
        except OSError:
            pass
    return [v for v in vals if v.strip()]


def normalise(text: str) -> str:
    """Same length is not preserved; callers map matches back by line only."""
    t = re.sub(r"&(nbsp|#160|#x0*a0|thinsp|ensp|emsp|shy);", " ", text, flags=re.I)
    t = re.sub(r"&#x?[0-9a-f]+;", " ", t, flags=re.I)
    t = re.sub(r"%[0-9a-f]{2}", " ", t, flags=re.I)
    t = re.sub(r"[​-‏⁠﻿­]", "", t)
    t = unicodedata.normalize("NFKD", t)
    t = "".join(c for c in t if not unicodedata.combining(c))
    return t.translate(HOMOGLYPHS)


def fuzzy(term: str) -> str:
    return SEP.join(re.escape(c) for c in term.lower() if c.isalnum())


def load_rules():
    raw = ";".join(env_values(VAR))
    if not raw.strip():
        return None
    hard, soft = [], []
    for entry in raw.split(";"):
        kind, _, term = entry.strip().partition(":")
        term = term.strip()
        if not term:
            continue
        if kind.lower() == "hard":
            hard.append(re.compile(fuzzy(term), re.I))
        elif kind.lower() == "soft":
            after = r"(?![0-9])" if term[-1].isdigit() else r"(?![a-z])"
            exact = re.escape("".join(c for c in term.lower() if c.isalnum()))
            soft.append(re.compile(r"(?<![a-z0-9])" + fuzzy(term) + after, re.I))
            soft.append(re.compile(r"(?<=[a-z])" + exact + after, re.I))  # glued to a word
    return hard, soft


def check_text(label: str, text: str, rules) -> list[str]:
    hard, soft = rules
    out = []
    lines = text.splitlines()
    norm_lines = [normalise(l) for l in lines]
    whole = "\n".join(norm_lines)
    starts, pos = [], 0
    for l in norm_lines:
        starts.append(pos)
        pos += len(l) + 1

    def line_of(i: int) -> int:
        lo = 0
        for n, s in enumerate(starts):
            if s <= i:
                lo = n
        return lo + 1

    bad_lines = set()
    for p in hard:
        for m in p.finditer(whole):
            bad_lines.add(line_of(m.start()))
    for n in sorted(bad_lines):
        out.append(f"{label}:{n}: forbidden name")
    for n, (orig, line) in enumerate(zip(lines, norm_lines), 1):
        if n in bad_lines or ALLOW in orig:
            continue
        if any(p.search(line) for p in soft):
            out.append(f"{label}:{n}: forbidden abbreviation (add '{ALLOW}' only if unavoidable)")
    return out


def decode(blob: bytes) -> str | None:
    if blob[:2] in (b"\xff\xfe", b"\xfe\xff"):
        return blob.decode("utf-16", errors="replace")
    if blob[:3] == b"\xef\xbb\xbf":
        return blob[3:].decode("utf-8", errors="replace")
    head = blob[:8000]
    if head and head.count(b"\0") > len(head) // 4 and (head[1::2].count(b"\0") > len(head) // 3
                                                     or head[0::2].count(b"\0") > len(head) // 3):
        return blob.decode("utf-16-le" if head[1::2].count(b"\0") else "utf-16-be",
                           errors="replace")
    if b"\0" in head:
        return None  # binary
    return blob.decode("utf-8", errors="replace")


def git(*args: str) -> bytes:
    return subprocess.run(["git", *args], capture_output=True, check=True).stdout


def main(argv: list[str]) -> int:
    rules = load_rules()
    if rules is None:
        print(f"name_check: {VAR} is not set; cannot check names.", file=sys.stderr)
        return 2
    problems: list[str] = []
    if argv[:1] == ["--msg"]:
        with open(argv[1], "rb") as f:
            problems += check_text("commit message", decode(f.read()) or "", rules)
    elif argv[:1] in (["--staged"], ["--all"]):
        os.chdir(git("rev-parse", "--show-toplevel").decode().strip())
        staged = argv[0] == "--staged"
        files = (git("diff", "--cached", "--name-only", "--diff-filter=ACMR") if staged
                 else git("ls-files", "--cached", "--others", "--exclude-standard")).decode("utf-8", errors="replace").splitlines()
        for path in files:
            problems += [f"path '{path}': {m.split(': ', 1)[1]}"
                         for m in check_text("path", path, rules)]
            try:
                blob = git("show", f":{path}") if staged else open(path, "rb").read()
            except (subprocess.CalledProcessError, OSError):
                continue
            text = decode(blob)
            if text is not None:
                problems += check_text(path, text, rules)
    else:
        for path in argv:
            with open(path, "rb") as f:
                text = decode(f.read())
            if text is not None:
                problems += check_text(path, text, rules)
    for p in problems:
        print(p, file=sys.stderr)
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
