"""Claude Code PreToolUse hook: keep protected folders read-only.

Protected roots: <repo>/assets, and every path in OPENSH_GAME and OPENSH_PROTECTED
(';'-separated). Each variable is the union of the process environment and, on Windows, the
persistent user variable in the registry, so a `setx` switch during a session still protects
both the old and the new install.

Exit 2 blocks the call (stderr is shown to Claude). The hook FAILS CLOSED: any error -> exit 2.

File tools (Write/Edit/MultiEdit/NotebookEdit): blocked if the target resolves under a root.

Shell tools (Bash/PowerShell) use an ALLOWLIST once a command "touches" a protected root:
  touches = a token resolves under a root (relative to the hook's cwd), or the text names a
            data variable ($OPENSH_GAME, $OPENSH_PROTECTED, $OPENSH_DATA*), or the cwd itself
            is inside a root.
  A touching command is allowed only if every simple command in it is known to be read-only
  (ls, cat, grep, find without -delete/-exec, Get-ChildItem, pdftotext with an explicit
  output outside the roots, ...), copies only OUT of the
  roots, redirects output only outside them, or is an interpreter snippet without file-write
  calls, our own cargo/tools scripts, or a git command that cannot touch ignored files.
Regardless of touching: `git clean` with -x/-X and `git stash -a/--all` are always blocked
(assets/ is gitignored, so these would delete or move it).

Known limit: a program started from the command (a script, `cargo run`) is not inspected
beyond the rules above; our own code and tools must never write to protected paths
(instructions/assets.md).
"""
import json
import os
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
PROTECTED_VARS = ("OPENSH_GAME", "OPENSH_PROTECTED")
DATA_VAR_RE = re.compile(r"(?i)\$(\{)?(env:)?OPENSH_(GAME|PROTECTED|DATA\w*)\b")

# ---------------------------------------------------------------- protected roots


def env_values(name: str) -> list[str]:
    vals = [os.environ.get(name, "")]
    if sys.platform == "win32":
        try:
            import winreg

            with winreg.OpenKey(winreg.HKEY_CURRENT_USER, "Environment") as k:
                vals.append(os.path.expandvars(winreg.QueryValueEx(k, name)[0]))
        except OSError:
            pass
    out = []
    for v in vals:
        out += [p.strip() for p in v.split(";") if p.strip()]
    return out


def load_roots() -> list[Path]:
    roots = [(ROOT / "assets").resolve()]
    for name in PROTECTED_VARS:
        for p in env_values(name):
            try:
                roots.append(Path(p).resolve())
            except (OSError, ValueError):
                continue  # unusable value: ignore it, assets/ stays protected
    return roots


ROOTS = load_roots()
EXTRA = ROOTS[1:]  # used by the self-test


def norm_path(tok: str, cwd: Path) -> Path | None:
    """Resolve a token that may be a path (bash /c/x, C:\\x, ~, relative). None if not a path."""
    t = tok.strip().strip("\"'")
    if not t or t.startswith("-") or "://" in t:
        return None
    t = re.split(r"[*?\[]", t, maxsplit=1)[0]  # cut globs
    if re.match(r"^/[a-zA-Z](/|$)", t):  # Git Bash drive path
        t = t[1] + ":" + (t[2:] or "/")
    if t.startswith("~"):
        t = os.path.expanduser(t)
    try:
        p = Path(t)
        if not p.is_absolute():
            p = cwd / p
        return p.resolve()
    except (OSError, ValueError):
        return None


def is_protected(p: Path | None) -> bool:
    if p is None:
        return False
    s = str(p).lower()
    return any(s == str(r).lower() or s.startswith(str(r).lower().rstrip("\\/") + os.sep)
               for r in ROOTS)


def tokens(text: str) -> list[str]:
    raw = re.findall(r"\"[^\"]*\"|'[^']*'|[^\s;&|<>()]+", text)
    out = []
    for t in raw:
        out.append(t)
        inner = t.strip("\"'")
        out += re.split(r"\s+", inner)          # words inside quoted strings
        out += re.split(r"[=:,]", inner)[1:]    # of=x, -Destination:x, --out=x
        out += re.findall(r"[\w.~$:/\\-]+", inner)  # paths inside quoted code
    return out


def touches(text: str, cwd: Path) -> bool:
    if DATA_VAR_RE.search(text):
        return True
    return any(is_protected(norm_path(t, cwd)) for t in tokens(text))


# ---------------------------------------------------------------- shell analysis

READ_ONLY = {
    # POSIX
    "ls", "dir", "cat", "type", "head", "tail", "less", "more", "file", "stat", "du", "wc",
    "grep", "egrep", "fgrep", "rg", "xxd", "od", "hexdump", "strings", "md5sum", "sha1sum",
    "sha256sum", "cmp", "diff", "uniq", "cut", "tr", "echo", "printf", "test", "[", "true",
    "false", "cd", "pwd", "basename", "dirname", "realpath", "readlink", "column", "nl",
    "tree", "for", "while", "until", "if", "case", "do", "done", "then", "else", "elif", "fi",
    "esac", "read", "export", "local", "sleep", "jq",
    # PowerShell (cmdlets and aliases), lower-case
    "get-childitem", "gci", "get-content", "gc", "get-item", "gi", "get-itemproperty",
    "test-path", "resolve-path", "select-string", "sls", "select-object", "select",
    "where-object", "where", "?", "measure-object", "measure", "sort-object",
    "group-object", "format-table", "ft", "format-list", "fl", "out-string", "write-output",
    "write-host", "split-path", "join-path", "get-filehash", "get-location", "set-location",
    "sl", "foreach-object", "%", "foreach", "compare-object", "out-null",
}
COPY_CMDS = {"cp", "copy-item", "cpi", "copy"}
INTERPRETERS = {"python", "python3", "py"}
PS_DANGER = re.compile(
    r"(?i)(\.(delete|moveto|copyto|create|replace|encrypt|writealltext|writeallbytes)\s*\(|"
    r"\[(system\.)?io\.|remove-item|move-item|rename-item|new-item|set-content|add-content|"
    r"clear-content|out-file|set-item|invoke-expression|\biex\b|start-process)")
PY_WRITE = re.compile(
    r"(open\s*\([^)]*,\s*(mode\s*=\s*)?['\"][^'\"]*[wax+]|\.write_(text|bytes)\s*\(|"
    r"\b(remove|unlink|rmdir|removedirs|rmtree|rename|renames|replace|mkdir|makedirs|move|"
    r"copy|copy2|copyfile|copytree|chmod|truncate|symlink|link|touch|system|popen)\s*\(|"
    r"subprocess|shutil\.)")
HEREDOC = re.compile(r"<<-?\s*['\"]?(\w+)['\"]?([^\n]*)\n(.*?)\n[ \t]*\1[ \t]*(?=\n|$)", re.S)
REDIRECT = re.compile(r"(?<![<>&\d])(?:\d|&)?>[>|]?\s*(\"[^\"]*\"|'[^']*'|[^\s;&|()]+)")


def strip_heredocs(cmd: str) -> tuple[str, list[str]]:
    """Remove heredoc bodies. Bodies fed to an interpreter are returned for inspection."""
    code = []

    def repl(m: re.Match) -> str:
        head = m.string[max(0, m.start() - 200):m.start()].split("\n")[-1]
        first = (head.strip().split() or [""])[0].lower()
        if os.path.basename(first) in INTERPRETERS or first in ("sh", "bash", "pwsh", "node"):
            code.append(m.group(3))
        return m.group(2) + "\n"

    return HEREDOC.sub(repl, cmd), code


QUOTED = re.compile(r"\"[^\"]*\"|'[^']*'")


def statements(body: str) -> list[list[str]]:
    """Split into statements (;, &&, ||, newline, subshells, blocks), each a list of pipeline
    parts. Quoted strings are kept intact."""
    body = body.replace("\\\n", " ")
    saved: list[str] = []

    def keep(m: re.Match) -> str:
        saved.append(m.group(0))
        return f"\x00{len(saved) - 1}\x00"

    masked = QUOTED.sub(keep, body)
    masked = re.sub(r"(?m)(^|\s)#[^\n]*", r"\1", masked)         # comments
    masked = re.sub(r"\$\(|`|\(|\)|\{|\}", "\n", masked)         # subshells / blocks
    restore = lambda t: re.sub(r"\x00(\d+)\x00", lambda m: saved[int(m.group(1))], t)
    out = []
    for st in re.split(r"&&|\|\||;|\n", masked):
        parts = [restore(p).strip() for p in re.split(r"(?<![|>])\|(?!\|)", st)]
        parts = [p for p in parts if p]
        if parts:
            out.append(parts)
    return out


def split_commands(body: str) -> list[str]:
    return [p for st in statements(body) for p in st]


def first_word(seg: str) -> tuple[str, str]:
    """Return (command word, rest) after stripping assignments and prefix words."""
    words = re.findall(r"\"[^\"]*\"|'[^']*'|\S+", seg)
    while words and (re.match(r"^\$?[\w:]+\s*=", words[0]) or words[0] == "="
                     or words[0].lower() in ("time", "command", "nohup", "env", "!", "&",
                                             "xargs", "do", "then", "else", "{", "(")):
        if words[0].startswith("$") and len(words) > 1 and words[1] == "=":
            words = words[2:]
            continue
        words = words[1:]
    if not words:
        return "", ""
    return words[0].strip("\"'").lower(), " ".join(words[1:])


def git_safe(rest: str, cwd: Path) -> bool:
    w = rest.split()
    sub = w[0] if w else ""
    if sub in ("rm", "mv", "checkout", "restore", "clean", "stash", "worktree", "apply"):
        if any(is_protected(norm_path(t, cwd)) for t in w[1:]):
            return False
    return True


def segment_ok(seg: str, cwd: Path) -> bool:
    cmd, rest = first_word(seg)
    base = os.path.basename(cmd.replace("\\", "/"))
    if not cmd:
        return True
    if base in READ_ONLY:
        if re.search(r"-(delete|exec|execdir|ok|okdir|fprint\w*|fls)\b", rest):
            return False
        return not PS_DANGER.search(seg)
    if base == "find":
        return not re.search(r"-(delete|exec|execdir|ok|okdir|fprint\w*|fls)\b", rest)
    if base in ("sed", "awk", "sort", "gawk"):
        if base == "sed":
            return sed_ok(rest)
        if base == "sort" and re.search(r"(^|\s)(-o|--output)", rest):
            return False
        if base in ("awk", "gawk"):
            return awk_ok(rest)
        return True
    if base in COPY_CMDS:
        return copy_ok(rest, cwd)
    if base == "dd":
        m = re.search(r"\bof=(\S+)", rest)
        return not (m and is_protected(norm_path(m.group(1), cwd)))
    if base == "tar":
        mode = rest.split()[0] if rest.split() else ""
        if "x" in mode.lstrip("-") or "--extract" in rest:
            return False
        m = re.search(r"(?:-\w*f\s*|--file[= ])(\S+)", rest)
        return not (m and is_protected(norm_path(m.group(1), cwd)))
    if base == "unzip":
        return bool(re.search(r"(^|\s)-\w*[lvt]", rest))
    if base in ("pdftotext", "pdftotext.exe"):
        return pdftotext_ok(rest, cwd)
    if base == "git":
        return git_safe(rest, cwd)
    if base == "cargo":
        # Our own code, reviewed not to write to protected roots. Still refuse a protected
        # path passed to an output-like option.
        m = re.search(r"--?\w*(out|output|dest|destination|write|save|target-dir)\w*[= ](\S+)",
                      rest, re.I)
        return not (m and is_protected(norm_path(m.group(2), cwd)))
    if base in INTERPRETERS:
        m = re.search(r"(?:^|\s)-c\s+(\"[^\"]*\"|'[^']*')", rest)
        if m:
            return not PY_WRITE.search(m.group(1))
        script = (rest.split() or [""])[0]
        sp = norm_path(script, cwd)
        if script == "-":
            return True  # heredoc body is inspected separately
        return bool(sp and str(sp).lower().startswith(str(ROOT / "tools").lower()))
    return False


def shell_words(rest: str) -> list[str]:
    """Split into words and remove one level of shell quoting (good enough for option and
    script parsing; the raw text is checked separately for paths)."""
    out = []
    for w in re.findall(r"(?:\"(?:[^\"\\]|\\.)*\"|'[^']*'|[^\s\"'])+", rest):
        parts = re.findall(r"\"((?:[^\"\\]|\\.)*)\"|'([^']*)'|((?:\\.|[^\s\"'])+)", w)
        s = ""
        for dq, sq, bare in parts:
            if dq:
                s += re.sub(r"\\([\"\\$`])", r"\1", dq)
            elif sq:
                s += sq
            else:
                s += re.sub(r"\\(.)", r"\1", bare)
        out.append(s)
    return out


SED_SIMPLE = set("=dDgGhHlnNpPqQxz#")  # commands without file side effects (# = comment)
SED_LABEL = set(":btTv")


def sed_script_ok(script: str) -> bool:
    """Accept a sed script only if every command parses and none can write or execute:
    refuses w/W/e commands, s///w and s///e flags (and anything unparsable)."""
    s, i, n = script, 0, len(script)

    def skip_regex(j: int, delim: str) -> int:
        # j points just after the opening delimiter; return index after the closing one
        while j < n:
            c = s[j]
            if c == "\\":
                j += 2
                continue
            if c == "\n":
                return -1
            if c == delim:
                return j + 1
            j += 1
        return -1

    while i < n:
        c = s[i]
        if c in " \t\n;{}!":
            i += 1
            continue
        # address(es)
        while i < n:
            c = s[i]
            if c.isdigit() or c in "$,~+":
                i += 1
            elif c == "/":
                i = skip_regex(i + 1, "/")
                if i < 0:
                    return False
                while i < n and s[i] in "IM":
                    i += 1
            elif c == "\\" and i + 1 < n:
                i = skip_regex(i + 2, s[i + 1])
                if i < 0:
                    return False
            else:
                break
        while i < n and s[i] in " \t!":
            i += 1
        if i >= n:
            return False  # address without command
        c = s[i]
        if c in "{}":
            continue
        if c in SED_SIMPLE:
            if c == "#":
                j = s.find("\n", i)
                i = n if j < 0 else j
            else:
                i += 1
            if c in "qQlL":  # optional exit code / line length
                while i < n and (s[i].isdigit() or s[i] in " \t"):
                    i += 1
            continue
        if c in SED_LABEL:  # label to end of command
            j = i + 1
            while j < n and s[j] not in ";\n":
                j += 1
            i = j
            continue
        if c in "aic":  # text to end of line
            j = s.find("\n", i)
            i = n if j < 0 else j
            continue
        if c in "rR":  # read a file: harmless; file name to end of line
            j = s.find("\n", i)
            i = n if j < 0 else j
            continue
        if c in "sy":
            if i + 1 >= n or s[i + 1] in "\\\n":
                return False
            d = s[i + 1]
            j = skip_regex(i + 2, d)
            if j < 0:
                return False
            j = skip_regex(j, d)
            if j < 0:
                return False
            if c == "s":
                while j < n and (s[j].isdigit() or s[j] in "gpiImM"):
                    j += 1
                if j < n and s[j] not in " \t\n;}":
                    return False  # w, e or unknown flag
            i = j
            continue
        return False  # w, W, e, F, unknown: refuse
    return True


SED_VALUE_OPTS = {"-l", "--line-length"}


def sed_ok(rest: str) -> bool:
    words = shell_words(rest)
    scripts, i, explicit = [], 0, False
    while i < len(words):
        w = words[i]
        if w == "--":
            i += 1
            break
        if w.startswith("--"):
            name, _, val = w.partition("=")
            # getopt accepts any unambiguous prefix of a long option
            if len(name) > 2 and any(o.startswith(name) for o in ("--in-place", "--file")):
                return False
            if len(name) > 2 and "--expression".startswith(name):
                if not val:
                    if i + 1 >= len(words):
                        return False
                    val = words[i + 1]
                    i += 1
                scripts.append(val)
                explicit = True
            i += 1
            continue
        if w.startswith("-") and w != "-":
            flags = w[1:]
            for k, f in enumerate(flags):
                if f in "if":
                    return False
                if f == "e":
                    val = flags[k + 1:]
                    if not val:
                        if i + 1 >= len(words):
                            return False
                        val = words[i + 1]
                        i += 1
                    scripts.append(val)
                    explicit = True
                    break
                if f == "l":
                    if not flags[k + 1:]:
                        i += 1
                    break
                if f not in "nErsuz":
                    return False
            i += 1
            continue
        break
    if not explicit:
        if i >= len(words):
            return False
        scripts.append(words[i])
    return all(sed_script_ok(sc) for sc in scripts)


# awk options that take a value. -f (program file: not inspectable) and the gawk options that
# write files or load code (-i/--include incl. inplace, -l/--load, -o, -p, -d, -D, -E, -e)
# are refused outright.
AWK_VALUE_OPTS = {"-F", "-v", "--field-separator", "--assign"}
AWK_REFUSED_OPT = re.compile(
    r"^(-\w*[fiolpdDEe]|--(file|include|load|pretty-print|profile|dump-variables|debug|exec|"
    r"source)\b)")
AWK_STRING = re.compile(r'"(?:[^"\\\n]|\\.)*"')


def awk_ok(rest: str) -> bool:
    """awk reads files and prints to stdout unless the program redirects (`print > f`,
    `print | cmd`, `cmd | getline`), calls system(), or loads code. `>` is a redirect only
    inside a print/printf statement outside parentheses/brackets; elsewhere it is a
    comparison, e.g. `(n>1)`. Anything that does not parse cleanly is refused."""
    words = re.findall(r"\"(?:[^\"\\]|\\.)*\"|'[^']*'|\S+", rest)
    prog = None
    i = 0
    while i < len(words):
        w = words[i].strip("\"'") if words[i][:1] in "\"'" else words[i]
        if w == "--":
            i += 1
            break
        if w.startswith("-") and w != "-":
            if AWK_REFUSED_OPT.match(w):
                return False
            i += 2 if w in AWK_VALUE_OPTS else 1
            continue
        break
    if i >= len(words):
        return False
    prog = words[i]
    if prog.startswith("'"):
        prog = prog[1:-1]
    elif prog.startswith('"'):
        prog = prog[1:-1].replace('\\"', '"').replace("\\$", "$").replace("\\\\", "\\")
    if re.search(r"system\s*\(|@\s*(load|include)", prog):
        return False
    code = AWK_STRING.sub(' 0 ', prog)
    if '"' in code:  # unbalanced string literal: unsure, refuse
        return False
    if re.search(r"(?<!\|)\|(?!\|)", code):  # print | cmd, cmd | getline, |& coprocess
        return False
    for m in re.finditer(r"\bprintf?\b", code):
        depth = 0
        for ch in code[m.end():]:
            if ch in ";}\n":
                break
            if ch in "([":
                depth += 1
            elif ch in ")]":
                depth -= 1
            elif ch == ">" and depth <= 0:
                return False
    return True


def copy_ok(rest: str, cwd: Path) -> bool:
    words = [w.strip("\"'") for w in re.findall(r"\"[^\"]*\"|'[^']*'|\S+", rest)]
    dest = None
    for i, w in enumerate(words):
        lw = w.lower()
        if lw in ("-t", "--target-directory", "-destination") and i + 1 < len(words):
            dest = words[i + 1]
        elif lw.startswith("--target-directory=") or lw.startswith("-destination:"):
            dest = w.split("=", 1)[-1].split(":", 1)[-1]
    if dest is None:
        args = [w for w in words if not w.startswith("-")]
        if len(args) < 2:
            return False
        dest = args[-1]
    return not is_protected(norm_path(dest, cwd))


# pdftotext (poppler/xpdf) options that take a value; all others are plain flags.
PDFTOTEXT_VALUE_OPTS = {"-f", "-l", "-r", "-x", "-y", "-w", "-h", "-fixed", "-enc", "-eol",
                        "-opw", "-upw", "-colspacing", "-cfg"}


def pdftotext_ok(rest: str, cwd: Path) -> bool:
    """`pdftotext [opts] <pdf> <out>` reads <pdf> and writes only <out>. Without <out> it
    writes <pdf minus .pdf>.txt next to the input, so an explicit output is required: '-'
    (stdout, redirects are checked separately) or a path outside the protected roots.
    Anything that does not parse as exactly two positionals is refused (fail closed)."""
    words = [w.strip("\"'") for w in re.findall(r"\"[^\"]*\"|'[^']*'|\S+", rest)]
    pos, i = [], 0
    while i < len(words):
        w = words[i]
        if w.startswith("-") and w != "-":
            i += 2 if w.lower() in PDFTOTEXT_VALUE_OPTS else 1
            continue
        pos.append(w)
        i += 1
    if len(pos) != 2:
        return False
    out = pos[1]
    if out == "-":
        return True
    return not (DATA_VAR_RE.search(out) or "$" in out or is_protected(norm_path(out, cwd)))


def always_blocked(cmd: str) -> str | None:
    for seg in split_commands(cmd):
        c, rest = first_word(seg)
        if os.path.basename(c) == "git":
            w = rest.split()
            if w[:1] == ["clean"] and any(re.match(r"^-\w*[xX]", a) for a in w[1:]):
                return "`git clean -x/-X` would delete the gitignored assets/."
            if w[:1] == ["stash"] and any(a in ("-a", "--all") or re.match(r"^-\w*a", a)
                                          for a in w[1:]):
                return "`git stash --all` would move the gitignored assets/."
    return None


def mask_quotes(text: str):
    """Replace quoted strings with placeholders; return (masked, restore function)."""
    saved: list[str] = []

    def keep(m: re.Match) -> str:
        saved.append(m.group(0))
        return f"\x00{len(saved) - 1}\x00"

    masked = QUOTED.sub(keep, text)
    return masked, lambda t: re.sub(r"\x00(\d+)\x00", lambda m: saved[int(m.group(1))], t)


def redirect_targets(body: str) -> list[str]:
    """Targets of shell output redirects. A `>` inside quotes is literal text for the shell
    (an awk/python comparison, a message), so quoted strings are masked before matching and
    restored in the target, e.g. `> "$OPENSH_GAME/x"`. Commands that re-parse a string as
    shell (bash -c, eval, pwsh) are not on the allowlist, so they stay blocked anyway."""
    masked, restore = mask_quotes(body)
    return [restore(m.group(1)).strip("\"'") for m in REDIRECT.finditer(masked)]


def strip_redirects(seg: str) -> str:
    """Remove shell redirects (checked separately) but keep quoted text intact, so a `>`
    inside an awk/python program is still seen by segment_ok."""
    masked, restore = mask_quotes(seg)
    return restore(REDIRECT.sub(" ", masked))


def shell_verdict(cmd: str, cwd: Path) -> str | None:
    """Return a reason to block, or None to allow."""
    why = always_blocked(cmd)
    if why:
        return why
    body, code_blocks = strip_heredocs(cmd)
    for code in code_blocks:
        if touches(code, cwd) and (PY_WRITE.search(code) or PS_DANGER.search(code)):
            return "Inline script writes files and mentions a protected path."
    # Walk statements, following cd, to find which ones touch a protected path.
    walked = []
    run_cwd = cwd
    for parts in statements(body):
        walked.append((parts, run_cwd))
        c, rest = first_word(parts[0])
        if c in ("cd", "set-location", "sl", "pushd") and rest and "$" not in rest:
            nxt = norm_path(rest.split()[0], run_cwd)
            if nxt is not None:
                run_cwd = nxt
    touched = [is_protected(wd) or any(touches(p, wd) for p in parts) for parts, wd in walked]
    if not any(touched) and not touches(body, cwd):
        return None
    if PS_DANGER.search(body):
        return "PowerShell file-changing call in a command that touches a protected path."
    for target in redirect_targets(body):
        if target.lower() in ("/dev/null", "$null", "nul") or target.startswith("&"):
            continue
        if DATA_VAR_RE.search(target) or any(is_protected(norm_path(target, wd))
                                             for _, wd in walked):
            return "Output redirected into a protected path."
    for (parts, wd), hit in zip(walked, touched):
        if hit or "$" in " ".join(parts):
            for seg in parts:
                if not segment_ok(strip_redirects(seg), wd):
                    return ("Command not on the read-only allowlist while touching a "
                            f"protected path: `{seg[:80]}`.")
    return None


# ---------------------------------------------------------------- main


def block(msg: str) -> None:
    print(f"BLOCKED: {msg} assets/ and the original install are strictly read-only "
          "(instructions/assets.md, instructions/original-install.md). Read with Read/Glob/Grep "
          "or read-only commands; write to the scratchpad or src/target/. If this is a false "
          "positive, use another read-only route and log it in mistakes.md.", file=sys.stderr)
    sys.exit(2)


def main() -> None:
    data = json.loads(sys.stdin.buffer.read().decode("utf-8"))
    tool = data.get("tool_name", "")
    inp = data.get("tool_input") or {}
    cwd = Path(data.get("cwd") or os.getcwd())
    if tool in ("Write", "Edit", "MultiEdit", "NotebookEdit"):
        p = inp.get("file_path") or inp.get("notebook_path") or ""
        if is_protected(norm_path(str(p), cwd)):
            block(f"{tool} targets a protected path.")
    elif tool in ("Bash", "PowerShell"):
        cmd = inp.get("command")
        if not isinstance(cmd, str):
            block("Unreadable command.")
        why = shell_verdict(cmd, cwd)
        if why:
            block(why)


if __name__ == "__main__":
    try:
        main()
    except SystemExit:
        raise
    except Exception as e:  # fail closed
        print(f"BLOCKED: guard hook error ({type(e).__name__}: {e}); failing closed.",
              file=sys.stderr)
        sys.exit(2)
