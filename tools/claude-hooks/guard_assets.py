r"""Claude Code PreToolUse hook: keep protected folders read-only.

Protected roots: <repo>/assets, and every path in OPENSH_GAME and OPENSH_PROTECTED
(';'-separated). Each variable is the union of the process environment and, on Windows, the
persistent user variable in the registry, so a `setx` switch during a session still protects
both the old and the new install.

Exit 2 blocks the call (stderr is shown to Claude). The hook FAILS CLOSED: any error -> exit 2.

File tools (Write/Edit/MultiEdit/NotebookEdit): blocked if the target resolves under a root.

Shell tools (Bash/PowerShell) use an ALLOWLIST once a command "touches" a protected root:
  touches = a token resolves under a root (relative to the hook's cwd), an unquoted glob
            could match a root or a folder above one, the text names a data variable
            ($OPENSH_GAME, $OPENSH_PROTECTED, $OPENSH_DATA*), it uses a variable or command
            substitution the hook cannot resolve, or the cwd itself is (or may be, after
            `cd $x`) inside a root.
  Before that, the command is normalised: variables assigned in the command itself, `for`
  loop values, $PWD and environment variables are expanded (one variant per loop value),
  braces are expanded, quotes inside words are removed (`"ass"ets`), and Windows path forms
  are normalised (\\?\, \\host\E$, trailing dots/spaces, :streams). git global options
  (-C, -c, ...) are parsed before the subcommand.
  A touching command is allowed only if every simple command in it is known to be read-only
  (ls, cat, grep, find without -delete/-exec, Get-ChildItem, pdftotext with an explicit
  output outside the roots, ...), copies only OUT of the
  roots, redirects output only outside them, or is an interpreter snippet without file-write
  calls, our own cargo/tools scripts, or a git command that cannot touch ignored files.
Regardless of touching: `git clean` with -x/-X and `git stash -a/--all` are always blocked
(assets/ is gitignored, so these would delete or move it).

Second layer: assets/ also carries an NTFS deny-write ACL for the user (instructions/assets.md),
so a command that slips past this hook still cannot change it.

Known limit: a program started from the command (a script, `cargo run`) is not inspected
beyond the rules above; our own code and tools must never write to protected paths
(instructions/assets.md).
"""
import fnmatch
import functools
import itertools
import json
import os
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
PROTECTED_VARS = ("OPENSH_GAME", "OPENSH_PROTECTED")
DATA_VAR_RE = re.compile(r"(?i)\$(\{)?(env:)?OPENSH_(GAME|PROTECTED|DATA\w*)\b")
DYNAMIC = "\x02"  # marks a variable the hook cannot resolve
SUBST = "\x01"    # marks a command substitution $(...) / `...`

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


def load_roots() -> tuple[list[Path], list[str]]:
    """Roots and a printable label for each. Labels never contain the expanded path: the
    install path holds the original game's name, and block messages end up in logs."""
    roots, labels = [(ROOT / "assets").resolve()], ["assets/"]
    for name in PROTECTED_VARS:
        for p in env_values(name):
            try:
                roots.append(Path(p).resolve())
                labels.append("$" + name)
            except (OSError, ValueError):
                continue  # unusable value: ignore it, assets/ stays protected
    return roots, labels


ROOTS, ROOT_LABELS = load_roots()
EXTRA = ROOTS[1:]  # used by the self-test


def win_path(t: str) -> str:
    """Normalise Windows spellings that reach the same file: Git Bash /c/x, \\\\?\\ and \\\\.\\
    prefixes, admin shares (\\\\host\\E$\\x -> E:\\x, any host, to be safe), trailing dots and
    spaces in components (Windows strips them) and alternate data streams (x:stream)."""
    if re.match(r"^/[a-zA-Z](/|$)", t):  # Git Bash drive path
        t = t[1] + ":" + (t[2:] or "/")
    if t.startswith("~"):
        t = os.path.expanduser(t)
    t = t.replace("/", "\\")
    m = re.match(r"^\\\\[?.]\\(UNC\\)?(.*)$", t, re.I)
    if m:
        t = ("\\\\" + m.group(2)) if m.group(1) else m.group(2)
    m = re.match(r"^\\\\[^\\]+\\([a-zA-Z])\$(\\.*)?$", t)
    if m:
        t = m.group(1) + ":" + (m.group(2) or "\\")
    drive, rest = (t[:2], t[2:]) if re.match(r"^[a-zA-Z]:", t) else ("", t)
    parts = [p if p in (".", "..") else p.split(":")[0].rstrip(" .") for p in rest.split("\\")]
    return drive + "\\".join(parts)


@functools.lru_cache(maxsize=4096)  # one command repeats the same words many times;
# resolve() costs a filesystem call each (most of the hook's run time).
def norm_path(tok: str, cwd: Path) -> Path | None:
    """Resolve a token that may be a path (bash /c/x, C:\\x, ~, relative). None if not a path."""
    t = tok.strip().replace('"', "").replace("'", "")
    if not t or t.startswith("-") or "://" in t:
        return None
    t = win_path(t)
    t = re.split(r"[*?\[]", t, maxsplit=1)[0]  # cut globs
    if t.startswith("\\\\"):
        # Network path (admin shares were already mapped to drives above). Never resolve():
        # that contacts the host and can hang for ~20 s (e.g. the //host part of a URL).
        return Path(os.path.normpath(t))
    try:
        p = Path(t)
        if not p.is_absolute():
            p = cwd / p
        return p.resolve()
    except (OSError, ValueError):
        return None


def root_label(p: Path | None) -> str | None:
    """Label of the protected root that p is (or is under), else None."""
    if p is None:
        return None
    s = str(p).lower()
    for r, label in zip(ROOTS, ROOT_LABELS):
        if s == str(r).lower() or s.startswith(str(r).lower().rstrip("\\/") + os.sep):
            return label
    return None


def is_protected(p: Path | None) -> bool:
    return root_label(p) is not None


def mask_roots(text: str) -> str:
    """Replace expanded protected roots (any slash form) by their labels, for messages."""
    for r, label in sorted(zip(ROOTS[1:], ROOT_LABELS[1:]), key=lambda x: -len(str(x[0]))):
        pat = re.escape(str(r)).replace(r"\\", r"[\\/]+")
        text = re.sub(pat, lambda _m, lb=label: lb, text, flags=re.I)
    return text


def tokens(text: str) -> list[str]:
    raw = re.findall(r"\"[^\"]*\"|'[^']*'|[^\s;&|<>()]+", text)
    raw += [p for w in shell_words(text) for p in re.split(r"[;&|<>()]", w)]  # "ass"ets
    out = []
    for t in raw:
        out.append(t)
        inner = t.strip("\"'")
        out += re.split(r"\s+", inner)          # words inside quoted strings
        out += re.split(r"[=:,]", inner)[1:]    # of=x, -Destination:x, --out=x
        out += re.findall(r"[\w.~$:/\\-]+", inner)  # paths inside quoted code
        if re.match(r"^-[A-Za-z]", inner):      # glued short option: -oPATH
            out.append(inner[2:])
    return out


GLOB_CHARS = re.compile(r"[*?\[]")


def glob_may_touch(tok: str, cwd: Path) -> bool:
    """True if a glob could match a protected root, a path under one, or a folder above one
    (`as*/x`, `asset[s]`, `*` run from the repo root)."""
    t = tok.strip().replace('"', "").replace("'", "")
    if not GLOB_CHARS.search(t) or t.startswith("-") or "://" in t:
        return False
    t = win_path(t)
    if not re.match(r"^([a-zA-Z]:)?\\", t):
        t = str(cwd) + "\\" + t
    stack: list[str] = []
    for c in re.split(r"\\+", t):
        if c in ("", "."):
            continue
        if c == "..":
            if stack:
                stack.pop()
        else:
            stack.append(c.lower())
    for r in ROOTS:
        rc = [c.lower() for c in re.split(r"[\\/]+", str(r)) if c]
        hit = True
        for i, pc in enumerate(stack):
            if i >= len(rc) or pc == "**":
                break
            if not fnmatch.fnmatchcase(rc[i], pc):
                hit = False
                break
        if hit:
            return True
    return False


def glob_words(text: str) -> list[str]:
    """Words with a glob character outside quotes (quoted globs are not expanded by the
    shell); quoted parts are kept, without their quotes, as literal text."""
    masked, _ = mask_quotes(text)
    saved = QUOTED.findall(text)
    out = []
    for w in re.findall(r"[^\s;&|<>()]+", masked):
        if GLOB_CHARS.search(re.sub(r"\x00\d+\x00", "", w)):
            out.append(re.sub(r"\x00(\d+)\x00", lambda m: saved[int(m.group(1))][1:-1], w))
    return out


# A data variable's bare name: [Environment]::GetEnvironmentVariable('OPENSH_GAME'),
# os.environ["OPENSH_GAME"], printenv OPENSH_GAME, %OPENSH_GAME% all reach the install
# without a `$`.
ENV_NAME_RE = re.compile(r"(?i)(?<![A-Za-z0-9])OPENSH_(GAME|PROTECTED|DATA\w*)\b")
# The bare name counts only next to a way of reading an environment variable; elsewhere it
# is prose or code text (docs, Rust's std::env::var("OPENSH_DATA") in a sed edit). In a
# script (Python/Node heredoc) the same applies to `$OPENSH_GAME`, which only a shell expands.
ENV_ACCESS = re.compile(
    r"(?i)\benviron\b|\bgetenv\b|expandvars|putenv|subprocess|\bsystem\s*\(|popen|"
    r"\bexec\w*\s*\(|\beval\b|GetEnvironmentVariable|(?<!:)\benv:(?!:)|process\.env|"
    r"%OPENSH_|winreg|child_process|\bprintenv\b|\benv\b(?!::)|\breg(\.exe)?\s+query|"
    r"HKEY_|HKCU|Get-ItemProperty|\bset\b|\bdeclare\s+-p|\bexport\s+-p|\bcompgen\b")
SCRIPT_LITERAL = re.compile(r"\"([^\"\n]*)\"|'([^'\n]*)'")


def script_tokens(code: str) -> list[str]:
    """Path candidates in a script: every whole string literal (`"assets"`, a path with
    spaces) plus every word that looks like a path (has a separator, a drive or ~). Plain
    words in prose ("presentation assets") are not paths."""
    out = [a or b for a, b in SCRIPT_LITERAL.findall(code)]
    out += [w for w in re.findall(r"[\w.~$:/\\-]+", code)
            if re.search(r"[/\\]|^~|^[A-Za-z]:", w)]
    return out


def touch_reason(text: str, cwd: Path, code: str = "") -> str | None:
    """Why text touches a protected root (short, never the expanded path), or None.
    code="": shell words. code="shell": a shell heredoc body (no glob matching).
    code="script": a Python/Node heredoc body (literal text, see script_tokens)."""
    if code == "script":
        if ENV_NAME_RE.search(text) and ENV_ACCESS.search(text):
            return "reads an OPENSH_* data variable"
        toks = script_tokens(text)
    else:
        if DATA_VAR_RE.search(text):
            return "uses an OPENSH_* data variable"
        if ENV_NAME_RE.search(text) and ENV_ACCESS.search(text):
            return "reads an OPENSH_* data variable by name"
        m = re.search(DYNAMIC + r"(\w*)" + DYNAMIC, text)
        if m:
            return (f"uses ${m.group(1)}, whose value the hook cannot resolve" if m.group(1)
                    else "uses a ${...} expansion the hook cannot resolve")
        if SUBST in text:
            return "uses a command substitution the hook cannot resolve"
        toks = tokens(text)
    for t in toks:
        label = root_label(norm_path(t, cwd))
        if label:
            return f"mentions a path under {label}"
    if not code:
        for t in glob_words(text):
            if glob_may_touch(t, cwd):
                return "has a glob that may match a protected root"
    return None


def touches(text: str, cwd: Path, code: str = "") -> bool:
    return touch_reason(text, cwd, code) is not None


# ---------------------------------------------------------------- shell analysis

READ_ONLY = {
    # POSIX
    "ls", "dir", "cat", "type", "head", "tail", "less", "more", "file", "stat", "du", "wc",
    "grep", "egrep", "fgrep", "rg", "xxd", "od", "hexdump", "strings", "md5sum", "sha1sum",
    "sha256sum", "cmp", "diff", "uniq", "cut", "tr", "echo", "printf", "test", "[", "true",
    "false", "cd", "pwd", "basename", "dirname", "realpath", "readlink", "column", "nl",
    "tree", "for", "while", "until", "if", "case", "do", "done", "then", "else", "elif", "fi",
    "esac", "read", "export", "local", "sleep", "jq", "printenv",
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
REDIRECT = re.compile(r"(?<![<>&\d])(?:\d|&)?>[>|]?\s*(&?(?:\"[^\"]*\"|'[^']*'|[^\s;&|()]+))")


SHELL_INTERPRETERS = {"sh", "bash", "pwsh", "powershell", "powershell.exe", "pwsh.exe", "cmd",
                      "cmd.exe"}


def strip_heredocs(cmd: str) -> tuple[str, list[tuple[str, str]]]:
    """Remove heredoc bodies. Bodies fed to an interpreter are returned for inspection as
    (kind, body): kind "script" (Python/Node) or "shell"."""
    code = []

    def repl(m: re.Match) -> str:
        head = m.string[max(0, m.start() - 200):m.start()].split("\n")[-1]
        first = (head.strip().split() or [""])[0].strip("\"'").lower().replace("\\", "/")
        first = os.path.basename(first)  # "$S/venv/Scripts/python" - <<EOF is python too
        if first in INTERPRETERS or first in ("node", "node.exe", "python.exe"):
            code.append(("script", m.group(3)))
        elif first in SHELL_INTERPRETERS:
            code.append(("shell", m.group(3)))
        return m.group(2) + "\n"

    return HEREDOC.sub(repl, cmd), code


QUOTED = re.compile(r"\"[^\"]*\"|'[^']*'")


def statements(body: str, ps: bool = False) -> list[list[str]]:
    """Split into statements (;, &&, ||, newline, subshells, blocks), each a list of pipeline
    parts. Quoted strings are kept intact."""
    body = body.replace("\\\n", " ")
    saved: list[str] = []

    def keep(m: re.Match) -> str:
        saved.append(m.group(0))
        return f"\x00{len(saved) - 1}\x00"

    masked = QUOTED.sub(keep, body)
    masked = re.sub(r"(?m)(^|\s)#[^\n]*", r"\1", masked)         # comments
    if ps:
        masked = re.sub(r"`\r?\n", " ", masked)                  # PowerShell line continuation
        masked = re.sub(r"\$\(", SUBST + "\n", masked)
    else:
        masked = re.sub(r"\$\(|`", SUBST + "\n", masked)   # command substitution
    masked = re.sub(r"\(|\)|\{|\}", "\n", masked)                 # subshells / blocks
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
    # `timeout [opts] DURATION cmd ...` only wraps cmd: judge cmd instead.
    if words and os.path.basename(words[0].strip("\"'").replace("\\", "/")).lower() in (
            "timeout", "timeout.exe"):
        i = 1
        while i < len(words) and words[i].startswith("-"):
            i += 2 if words[i] in ("-s", "-k", "--signal", "--kill-after") else 1
        if i + 1 < len(words) and re.fullmatch(r"\d+(\.\d+)?[smhd]?", words[i]):
            return first_word(" ".join(words[i + 1:]))
    if not words:
        return "", ""
    return words[0].strip("\"'").lower(), " ".join(words[1:])


GIT_VALUE_GLOBALS = {"-C", "-c", "--git-dir", "--work-tree", "--namespace", "--super-prefix",
                     "--config-env"}


def git_parse(rest: str) -> tuple[list[tuple[str, str]], str, list[str]]:
    """Split `git [global options] <sub> [args]` (global options such as -C <dir> or
    -c k=v come before the subcommand)."""
    w = shell_words(rest)
    opts, i = [], 0
    while i < len(w) and w[i].startswith("-"):
        name, eq, val = w[i].partition("=")
        if not eq and name in GIT_VALUE_GLOBALS and i + 1 < len(w):
            opts.append((name, w[i + 1]))
            i += 2
        else:
            opts.append((name, val))
            i += 1
    return opts, (w[i] if i < len(w) else ""), w[i + 1:]


def git_safe(rest: str, cwd: Path) -> bool:
    opts, sub, args = git_parse(rest)
    for name, val in opts:
        if name in ("-C", "--git-dir", "--work-tree"):
            if re.search(r"[$\x01\x02`]", val):
                return False
            p = norm_path(val, cwd)
            if is_protected(p) or glob_may_touch(val, cwd):
                return False
            if name == "-C" and p is not None:
                cwd = p
    if sub in ("rm", "mv", "checkout", "restore", "clean", "stash", "worktree", "apply"):
        if any(is_protected(norm_path(t, cwd)) or glob_may_touch(t, cwd) for t in args):
            return False
    return True


def segment_ok(seg: str, cwd: Path) -> bool:
    cmd, rest = first_word(seg)
    base = re.sub(r"\.exe$", "", os.path.basename(cmd.replace("\\", "/")))
    if not cmd:
        return True
    if re.fullmatch(r"\[(system\.)?environment\]::(getenvironmentvariables?|expandenvironmentvariables)",
                    cmd):
        return True  # reads only; its arguments are separate (literal) statements
    if re.fullmatch(r"""(\s*('[^']*'|"[^"$`]*"|\d+)\s*,?)+""", seg):
        return True  # a bare literal, e.g. the argument list of a method call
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
        if os.path.basename(c) in ("git", "git.exe"):
            opts, sub, w = git_parse(rest)
            if any(n in ("-c", "--config-env") and v.lower().startswith("alias.")
                   for n, v in opts):
                return "git aliases defined on the command line are not allowed."
            if sub == "clean" and any(re.match(r"^-\w*[xX]", a) for a in w):
                return "`git clean -x/-X` would delete the gitignored assets/."
            if sub == "stash" and any(a in ("-a", "--all") or re.match(r"^-\w*a", a)
                                      for a in w):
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


# ---------------------------------------------------------------- variables and braces

VAR_REF = re.compile(r"(?<!\\)\$(?:\{([^{}]*)\}|(env:[A-Za-z_]\w*)|([A-Za-z_]\w*|[?#@*$!0-9-]))",
                     re.I)
# Shell/PowerShell variables that are never a path the command builds (left as they are).
SPECIAL_VARS = {"?", "#", "@", "*", "$", "!", "-", "_", "psitem", "null", "true", "false",
                "lastexitcode", "args", "input", "matches", "error", "this", "^"} | set("0123456789")
MAX_VARIANTS = 16
# PowerShell values that build an object rather than a path string: `New-Object T args`,
# `[T]::Method(args)`, a number, an array/hash literal. Their arguments are part of the
# command text and are checked there like any other words (a protected path or OPENSH_*
# variable in them still makes the command touching), so the variable itself gets a neutral
# stand-in instead of "unknown" (which would make every such script touching).
PS_OBJECT_VALUE = re.compile(r"(?i)^\s*(New-Object\b|\[[\w.]+\]|\d[\d.]*[A-Za-z]{0,2}\s*$|@[({])")
OBJECT_VALUE = "_object_"


def collect_vars(body: str, ps: bool) -> dict[str, list[str]]:
    """Values assigned in the command itself: NAME=v (also export/local/declare), $name = v
    (PowerShell) and `for NAME in words`. A value that is not a plain word is unknown (None)."""
    found: dict[str, list[str | None]] = {}

    def add(name: str, val: str | None) -> None:
        if val is not None and (SUBST in val or DYNAMIC in val):
            val = None
        found.setdefault(name.lower() if ps else name, []).append(val)

    for parts in statements(body, ps):
        for part in parts:
            m = re.match(r"^\s*for\s+([A-Za-z_]\w*)\s+in\s+(.*)$", part, re.S)
            if m:
                for v in shell_words(m.group(2)) or [None]:
                    add(m.group(1), v)
                continue
            m = re.match(r"^\s*\$(env:)?([A-Za-z_]\w*)\s*=(?!=)\s*(.*)$", part, re.S | re.I)
            if m:
                w = shell_words(m.group(3))
                if len(w) != 1 and ps and PS_OBJECT_VALUE.match(m.group(3)):
                    add(m.group(2), OBJECT_VALUE)
                    continue
                add(m.group(2), w[0] if len(w) == 1 else None)
                continue
            m = re.match(r"^\s*(?:for|while|until|read)\b(.*)$", part, re.S)
            if m:  # read x / while read x: unknown values
                for n in re.findall(r"\b([A-Za-z_]\w*)\b", m.group(1)):
                    add(n, None)
                continue
            words = shell_words(part)
            while words and words[0] in ("export", "local", "declare", "typeset", "readonly"):
                words = words[1:]
                while words and words[0].startswith("-"):
                    words = words[1:]
            for w in words:
                m = re.match(r"^([A-Za-z_]\w*)=(.*)$", w, re.S)
                if not m:
                    break
                add(m.group(1), m.group(2))
    # resolve values that refer to other variables (a few passes, no recursion)
    resolved: dict[str, list[str]] = {}
    for _ in range(4):
        for name, vals in found.items():
            if None in vals:
                continue
            out = []
            for v in vals:
                ok = True

                def sub(m: re.Match) -> str:
                    nonlocal ok
                    n = var_name(m)
                    if n is None or n.upper().startswith("OPENSH_") or (
                            (n.lower() if ps else n) in found
                            and (n.lower() if ps else n) not in resolved):
                        ok = False  # wait until that variable is resolved
                        return ""
                    r = lookup(n, resolved, ps)
                    if r is None or len(r) != 1:
                        ok = False
                        return ""
                    return r[0]
                v2 = VAR_REF.sub(sub, v)
                if not ok:
                    break
                out.append(v2)
            else:
                resolved[name] = out
    for name, vals in found.items():
        if name not in resolved:
            resolved[name] = None  # type: ignore[assignment]
    return resolved


def var_name(m: re.Match) -> str | None:
    """Plain variable name of a reference; None for ${x:-y} and other operators."""
    if m.group(1) is not None:
        inner = m.group(1)
        return inner if re.fullmatch(r"[A-Za-z_]\w*", inner) else None
    if m.group(2) is not None:
        return m.group(2)[4:]
    return m.group(3)


def lookup(name: str, assigned: dict, ps: bool) -> list[str] | None:
    key = name.lower() if ps else name
    if key in assigned:
        return assigned[key]
    if name.upper() == "PWD":
        return ["."]
    if name.upper() == "HOME":
        return [os.path.expanduser("~")]
    for k, v in os.environ.items():
        if k.upper() == name.upper():
            return [re.sub(r"[;&|<>(){}`$\n]", " ", v)]
    return None


def expand_vars(body: str, assigned: dict, ps: bool) -> list[str]:
    """Bodies with variables replaced by their values, one per combination of multi-valued
    (for-loop) variables. OPENSH_* stay as they are (DATA_VAR_RE handles them), special
    variables stay, anything unresolvable becomes DYNAMIC. Single-quoted text is literal."""
    multi = sorted(n for n, v in assigned.items() if v is not None and len(v) > 1)
    combos = list(itertools.islice(itertools.product(*(assigned[n] for n in multi)),
                                   MAX_VARIANTS + 1))
    if len(combos) > MAX_VARIANTS:
        assigned = {n: (None if n in multi else v) for n, v in assigned.items()}
        multi, combos = [], [()]
    out = []
    for combo in combos:
        choice = dict(zip(multi, combo))

        def sub(m: re.Match) -> str:
            n = var_name(m)
            if n is None:
                return DYNAMIC + DYNAMIC
            if n.upper().startswith("OPENSH_"):
                return "$env:" + n if m.group(2) else "$" + n
            if m.group(2) is None and n.lower() in SPECIAL_VARS:
                return m.group(0)
            key = n.lower() if ps else n
            if key in choice:
                return choice[key]
            r = lookup(n, assigned, ps)
            # DYNAMIC<name>DYNAMIC: unknown value; the name is kept for the block message
            return r[0] if r is not None and len(r) == 1 else DYNAMIC + n + DYNAMIC

        def outside_single(m: re.Match) -> str:
            t = m.group(0)
            return t if t.startswith("'") else VAR_REF.sub(sub, t)

        out.append(re.sub(r"'[^']*'|\"[^\"]*\"|[^'\"]+|['\"]", outside_single, body))
    return out


BRACE = re.compile(r"(?<![$\\])\{([^{}\s]*,[^{}\s]*|[^{}\s]*\.\.[^{}\s]*)\}")


def expand_braces(body: str) -> str:
    """Brace expansion outside quotes: as{s,}ets -> asss assets; {a..z} -> * (a glob)."""
    masked, restore = mask_quotes(body)
    for _ in range(10):
        m = BRACE.search(masked)
        if not m:
            break
        start = max(masked.rfind(c, 0, m.start()) for c in " \t\n;|&") + 1
        ends = [i for i in (masked.find(c, m.end()) for c in " \t\n;|&") if i >= 0]
        end = min(ends) if ends else len(masked)
        pre, post = masked[start:m.start()], masked[m.end():end]
        alts = ["*"] if ".." in m.group(1) and "," not in m.group(1) else m.group(1).split(",")
        masked = masked[:start] + " ".join(pre + a + post for a in alts) + masked[end:]
    return restore(masked)


def shell_verdict(cmd: str, cwd: Path, ps: bool = False) -> str | None:
    """Return a reason to block, or None to allow."""
    why = always_blocked(cmd)
    if why:
        return why
    body, code_blocks = strip_heredocs(cmd)
    for kind, code in code_blocks:
        if kind == "shell":  # a shell script on stdin: the same rules as a command
            why = shell_verdict(code, cwd, ps=False)
            if why:
                return why
            continue
        if PY_WRITE.search(code) or PS_DANGER.search(code):
            why = touch_reason(code, cwd, code=kind)
            if why:
                return f"Inline script writes files and {why}."
    assigned = collect_vars(body, ps)
    for variant in expand_vars(body, assigned, ps):
        why = analyse(expand_braces(variant), cwd, ps)
        if why:
            return why
    return None


def analyse(body: str, cwd: Path, ps: bool) -> str | None:
    # Walk statements, following cd, to find which ones touch a protected path. A cd to a
    # place the hook cannot know (variable, substitution, glob, `cd -`) is treated as a cd
    # into a protected root.
    unknown_dir = ROOTS[0]
    walked = []
    run_cwd = cwd
    for parts in statements(body, ps):
        walked.append((parts, run_cwd))
        c, rest = first_word(parts[0])
        if c in ("cd", "set-location", "sl", "pushd", "chdir"):
            words = shell_words(rest)
            args = [a for a in words if not a.startswith("-")]
            if "-" in words or re.search(r"[$`*?\[\x01\x02]", rest):
                run_cwd = unknown_dir
            elif args:
                run_cwd = norm_path(args[0], run_cwd) or unknown_dir
            else:
                run_cwd = Path.home()
    reasons = [(f"runs inside {root_label(wd)}" if is_protected(wd) else None)
               or next((r for r in (touch_reason(p, wd) for p in parts) if r), None)
               for parts, wd in walked]
    touched = [r is not None for r in reasons]
    why = next((r for r in reasons if r), None) or touch_reason(body, cwd)
    if not why:
        return None
    # xargs takes its arguments from stdin (e.g. a list of protected files made earlier in
    # the same command), which the hook cannot see: check it like a touching statement.
    touched = [hit or any(re.match(r"^\s*(\S*[\\/])?xargs(\.exe)?\b", p) for p in parts)
               for (parts, _), hit in zip(walked, touched)]
    if PS_DANGER.search(body):
        return ("PowerShell file-changing call in a command that touches a protected path "
                f"(the command {why}).")
    for target in redirect_targets(body):
        if target.lower() in ("/dev/null", "$null", "nul") or re.fullmatch(r"&(\d+-?|-)", target):
            continue
        target = target.lstrip("&")
        if (DATA_VAR_RE.search(target) or DYNAMIC in target or SUBST in target
                or any(is_protected(norm_path(target, wd)) or glob_may_touch(target, wd)
                       for _, wd in walked)):
            return f"Output redirected into a protected path (the command {why})."
    for (parts, wd), hit in zip(walked, touched):
        joined = " ".join(parts)
        if hit or "$" in joined or DYNAMIC in joined:
            for seg in parts:
                if not segment_ok(strip_redirects(seg), wd):
                    word = mask_roots(first_word(strip_redirects(seg))[0])[:40]
                    return (f"Command `{word}` not on the read-only allowlist while touching "
                            f"a protected path: `{mask_roots(seg)[:80]}` (the command {why}).")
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
        why = shell_verdict(cmd, cwd, ps=(tool == "PowerShell"))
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
