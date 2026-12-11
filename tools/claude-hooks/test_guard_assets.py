"""Self-test for guard_assets.py. Run: python tools/claude-hooks/test_guard_assets.py

Feeds synthetic tool calls to the hook; nothing is executed. A stand-in game folder (in the
system temp dir) is used as OPENSH_GAME so real install paths never appear in output.
"""
import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path

HOOK = Path(__file__).with_name("guard_assets.py")
REPO = HOOK.parents[2]
FAKE = Path(tempfile.gettempdir()) / "opensh_guard_fakegame"
FQ = str(FAKE).replace("\\", "/")
ENV = dict(os.environ, OPENSH_GAME=str(FAKE), OPENSH_PROTECTED="")

B, A = True, False  # block / allow
CASES = [
    # --- writes that must be blocked
    ("Bash", "rm -rf assets/oae/documentation", B),
    ("Bash", "echo hi > assets/x", B),
    ("Bash", "echo hi >| assets/x", B),
    ("Bash", "cp /tmp/x assets/stock/a.tga", B),
    ("Bash", "sed -i s/a/b/ assets/stock/x.cfg", B),
    ("Bash", "cd foo && touch ../assets/new", B),
    ("Bash", "cd assets && rm -rf stock/x", B),
    ("Bash", 'rm -rf "$OPENSH_GAME/data/x"', B),
    ("Bash", 'rm -rf "${OPENSH_GAME}/data/x"', B),
    ("Bash", 'echo hi > "$OPENSH_GAME/x.txt"', B),
    ("Bash", f'rm "{FQ}/x"', B),
    ("Bash", "mv assets/stock/a.tga /tmp/x", B),
    ("Bash", "python -c \"import shutil; shutil.rmtree('assets/stock')\"", B),
    ("Bash", "python -c \"import os; os.remove('assets/stock/a')\"", B),
    ("Bash", "python -c \"from pathlib import Path; Path('assets/stock/a').unlink()\"", B),
    ("Bash", "python - <<'EOF'\nimport os\nos.remove('assets/stock/a')\nEOF", B),
    ("Bash", "find assets -name '*.bak' -delete", B),
    ("Bash", "find assets -name '*.bak' | xargs rm", B),
    ("Bash", "git clean -fdx", B),
    ("Bash", "git clean -fdX", B),
    ("Bash", "git stash --all", B),
    ("Bash", "d=assets; rm -rf $d/stock", B),
    ("Bash", "cp -t assets/stock foo.txt", B),
    ("Bash", "cp foo.txt assets/stock/a.txt # note", B),
    ("Bash", "for f in *.txt; do cp $f assets/stock/; done", B),
    ("Bash", "time cp foo.txt assets/stock/a.txt", B),
    ("Bash", "(cp foo.txt assets/stock/a.txt)", B),
    ("Bash", "rm -rf \\\n  assets/x", B),
    ("Bash", "curl -o assets/x.bin http://example.invalid/x", B),
    ("Bash", "cd src && cargo run -p opensh -- --out ../assets/x", B),
    ("Bash", "cd src && cargo run -p opensh -- --data ../assets/stock", A),
    # timeout only wraps the command: judge the wrapped one
    ("Bash", "cd src; OPENSH_DATA=../assets/stock OPENSH_DATA_OAE=../assets/oae "
             "timeout 590 cargo test -p x --release -- --ignored 2>&1 | tail -30", A),
    ("Bash", "OPENSH_DATA=../assets/stock timeout -k 5 10m cargo.exe test", A),
    ("Bash", "timeout 10 rm -rf assets/stock", B),
    ("Bash", "timeout -s KILL 10 cp foo assets/stock/a", B),
    ("Bash", "timeout assets/stock", B),
    ("Bash", "git checkout -- assets", B),
    ("Bash", "tar -xf /tmp/a.tar -C assets/stock", B),
    ("Bash", "cd src && echo x > ../assets/y", B),
    ("Bash", "cd src && ls ../assets > ../list.txt", A),
    ("Bash", "pdftotext assets/stock/manual.pdf", B),               # writes manual.txt beside it
    ("Bash", "pdftotext assets/stock/manual.pdf assets/stock/m.txt", B),
    ("Bash", "pdftotext -layout /tmp/x.pdf assets/stock/m.txt", B),
    ("Bash", 'pdftotext assets/stock/manual.pdf "$OPENSH_GAME/m.txt"', B),
    ("Bash", "pdftotext -f 1 -l 3 assets/stock/manual.pdf > assets/m.txt", B),
    ("Bash", "pdftotext -bogus 3 assets/stock/manual.pdf /tmp/m.txt", B),  # unparsable
    ("Bash", "awk '{print $1 > \"assets/x\"}' assets/stock/a.cfg", B),
    ("Bash", "awk '{print $1 >> \"out.txt\"}' assets/stock/a.cfg", B),
    ("Bash", "cd assets && awk '{print > \"y\"}' stock/a.cfg", B),
    ("Bash", "awk '{printf \"%s\\n\", $1 > \"assets/x\"}' a.cfg", B),
    ("Bash", "awk '{print | \"rm assets/x\"}' assets/stock/a.cfg", B),
    ("Bash", "awk 'BEGIN{\"rm -rf assets\" | getline}'", B),
    ("Bash", "awk 'BEGIN{system(\"rm -rf assets\")}'", B),
    ("Bash", "gawk -i inplace '{print}' assets/stock/a.cfg", B),
    ("Bash", "awk -f prog.awk assets/stock/a.cfg", B),
    ("Bash", "gawk -o assets/x '{print}' a.cfg", B),
    ("Bash", "sed -n 'w assets/x' foo.txt", B),
    ("Bash", "sed 's/a/b/w assets/x' foo.txt", B),
    ("Bash", "sed -n '/re/W assets/x' foo.txt", B),
    ("Bash", "sed 's/.*/rm -rf &/e' assets/list.txt", B),
    ("Bash", "sed '1e rm -rf assets' foo.txt", B),
    ("Bash", "sed -e p -e 'w assets/x' foo.txt", B),
    ("Bash", "sed --expression='w assets/x' foo.txt", B),
    ("Bash", "sed -ne '1w assets/x' foo.txt", B),
    ("Bash", "sed -f prog.sed assets/stock/x.cfg", B),
    ("Bash", "sed --in s/a/b/ assets/stock/x.cfg", B),
    ("Bash", "sed -ni p assets/stock/x.cfg", B),
    ("Bash", "sed 's/a/b/;w assets/x' foo.txt", B),
    ("Bash", "sed '/x/{p;w assets/x\n}' foo.txt", B),
    ("Bash", "cd assets && sed -n 'w y' stock/a.cfg", B),
    # disguised paths: quotes, globs, braces, variables, substitutions, Windows path forms
    ("Bash", "rm -rf asse''ts/x", B),
    ("Bash", 'rm -rf "ass"ets/x', B),
    ("Bash", "rm -rf as*/x", B),
    ("Bash", "rm -rf asset[s]/x", B),
    ("Bash", "rm -rf asset?/x", B),
    ("Bash", "rm -rf *", B),
    ("Bash", "rm -rf as{s,}ets/x", B),
    ("Bash", "rm -rf $PWD/assets/x", B),
    ("Bash", "rm -rf $(pwd)/assets/x", B),
    ("Bash", "rm -rf `echo assets`", B),
    ("Bash", "rm -rf $(printf ass)ets/x", B),
    ("Bash", "d=ass; rm -rf ${d}ets/x", B),
    ("Bash", "for d in src assets; do rm -rf $d/x; done", B),
    ("Bash", "for d in ass bss; do rm -rf ${d}ets; done", B),
    ("Bash", "Y=$Z/x; Z=assets; rm $Y", B),
    ("Bash", "X=$PATH/x; PATH=assets; rm $X", B),
    ("Bash", "rm -rf $UNSET_VARIABLE_XYZ/x", B),
    ("Bash", "rm -rf //localhost/E$/AI/OpenSH/assets/x", B),
    ("Bash", "d=assets; echo hi > $d/x", B),
    ("Bash", "ls assets; echo hi > as\"sets\"/x", B),
    ("Bash", "echo hi >&assets/x", B),
    ("Bash", "d=assets; cp /tmp/x $d/a", B),
    ("Bash", "d=assets; dd if=/dev/zero of=$d/x", B),
    ("Bash", "d=assets; cd $d; echo hi > x", B),
    ("Bash", "cd -P assets; echo hi > x", B),
    ("Bash", "cd -- assets; echo hi > x", B),
    ("Bash", "cd $(git rev-parse --show-toplevel)/assets && rm x", B),
    ("Bash", "cd ass* && rm x", B),
    ("Bash", "sort -oassets/x a", B),
    ("Bash", "git -C . clean -fdx", B),
    ("Bash", "git -c a=b clean -fdx", B),
    ("Bash", "git -C . stash -a", B),
    ("Bash", "git -c alias.cl='clean -fdx' cl", B),
    ("Bash", "git -C assets init", B),
    ("PowerShell", "$d = 'assets'; Remove-Item \"$d\\x\"", B),
    ("Bash", "bash -c 'echo hi > assets/x'", B),
    ("Bash", 'find assets -name "*.bak" > "$TEMP/l.txt"; tr "\\n" "\\0" < "$TEMP/l.txt" | xargs -0 rm -f', B),
    ("Bash", "find assets -name '*.bak' > /tmp/l.txt; cat /tmp/l.txt | xargs rm", B),
    ("Bash", "cd assets && eval 'echo hi > y'", B),
    ("PowerShell", "Remove-Item assets\\gwx\\foo -Recurse", B),
    ("PowerShell", 'Remove-Item "$env:OPENSH_GAME\\data\\x"', B),
    ("PowerShell", "Move-Item assets\\stock\\a.tga C:\\tmp", B),
    ("PowerShell", "move assets\\stock\\a.tga C:\\tmp", B),
    ("PowerShell", "copy foo.txt assets\\stock\\a.txt", B),
    ("PowerShell", "Copy-Item -Destination assets\\stock -Path foo.txt", B),
    ("PowerShell", "robocopy empty assets\\stock /MIR", B),
    ("PowerShell", "xcopy foo.txt assets\\stock\\ /Y", B),
    ("PowerShell", "Get-ChildItem assets\\stock -Recurse -Filter *.bak | Remove-Item", B),
    ("PowerShell", "Get-ChildItem assets\\stock | ForEach-Object { $_.Delete() }", B),
    ("PowerShell", "ri assets\\x", B),
    ("PowerShell", "ni assets\\x.txt", B),
    ("PowerShell", "sc assets\\x.txt hi", B),
    ("PowerShell", "rd assets\\x", B),
    ("PowerShell", "md assets\\new", B),
    ("PowerShell", "[IO.File]::Delete('assets\\x')", B),
    ("PowerShell", "Remove-Item (Join-Path $PWD 'assets' 'x')", B),
    # data variables reached by bare name (no `$`)
    ("PowerShell", "Remove-Item ([Environment]::GetEnvironmentVariable('OPENSH_GAME')) -Recurse", B),
    ("Bash", "rm -rf \"$(printenv OPENSH_GAME)/x\"", B),
    ("Bash", "cmd //c \"del %OPENSH_GAME%\\x\"", B),
    ("Bash", "python - <<'EOF'\nimport os, shutil\nshutil.rmtree(os.environ['OPENSH_GAME'])\nEOF", B),
    ("Bash", "python - <<'EOF'\nimport os\nos.remove(os.path.expandvars('$OPENSH_GAME/x'))\nEOF", B),
    ("Bash", "python - <<'EOF'\nimport os\nos.remove(os.path.join('assets', 'x'))\nEOF", B),
    ("Bash", "python - <<'EOF'\nfrom pathlib import Path\nPath('assets/x').write_text('')\nEOF", B),
    ("Bash", "\"/tmp/venv/Scripts/python\" - <<'EOF'\nimport os\nos.remove('assets/x')\nEOF", B),
    ("Bash", "bash <<'EOF'\nrm -rf $OPENSH_GAME/x\nEOF", B),
    ("PowerShell", "$f = New-Object IO.FileInfo 'assets\\x'; $f.Delete()", B),
    ("PowerShell", "$f = New-Object IO.FileInfo $env:OPENSH_GAME; $f.Delete()", B),
    # --- reads and unrelated work that must be allowed
    ("Bash", "ls assets/stock 2>/dev/null", A),
    ("Bash", "find assets -name '*.dat' | head", A),
    ("Bash", "cp assets/stock/a.tga /tmp/x", A),
    ("Bash", 'cp -r assets/stock/data/Cfg "/tmp/My Dir"', A),
    ("Bash", "cat > README.md <<'EOF'\nrm assets/x\nEOF\necho ok", A),
    ("Bash", "grep -ri foo assets > out.txt", A),
    ("Bash", "mkdir -p src/crates/opensh-render/assets", A),
    ("Bash", 'git commit -m "docs: rm stale assets note"', A),
    ("Bash", "python -c \"print(open('assets/stock/data/Zones.cfg').read()[:100])\"", A),
    ("Bash", "python -c \"print(open('assets/stock/data/scene.dat','rb').read(16))\"", A),
    ("Bash", "tar -czf /tmp/out.tgz -C assets/stock data/Cfg", A),
    ("Bash", "dd if=assets/stock/data/scene.dat bs=1 count=64 | xxd", A),
    ("Bash", "cargo run -p opensh -- --data ../assets/stock > out.txt 2>&1", A),
    ("Bash", "python tools/x.py --input assets/stock --rm-cache", A),
    ("Bash", 'ls "$OPENSH_GAME" > list.txt', A),
    ("Bash", "grep -rn 'rm ' instructions/assets.md", A),
    ("Bash", "rm -rf src/target/tmp && ls assets", A),
    ('Bash', 'echo "never rm assets/x"', A),
    ("Bash", "unzip -l assets/stock/x.zip", A),
    ("Bash", "git status --short", A),
    ("Bash", "pdftotext assets/stock/manual.pdf /tmp/scratch/manual.txt", A),
    ("Bash", "pdftotext -layout -f 1 -l 3 -enc UTF-8 assets/stock/manual.pdf /tmp/m.txt", A),
    ("Bash", "pdftotext -layout assets/stock/manual.pdf - | head -50", A),
    ("Bash", 'pdftotext "$OPENSH_GAME/manual.pdf" /tmp/m.txt', A),
    ("PowerShell", "pdftotext.exe assets\\stock\\manual.pdf C:\\tmp\\m.txt", A),
    ("Bash", "rm -rf src/target/x", A),
    # `>` as a comparison inside a quoted awk program, run from inside assets/ (false
    # positive: it was read as a redirect to a relative file under assets/)
    ("Bash", "cd assets && for d in stock oae; do find $d -type f -printf '%s %f\\n' | "
             "awk '{n=split($2,a,\".\");e=(n>1)?tolower(a[n]):\"(none)\";c[e]++} "
             "END{for(e in c) printf \"%-8s %6d\\n\",e,c[e]}' | sort -k2 -rn | head; done", A),
    ("Bash", "awk '$3 > 100 {print $1}' assets/stock/a.cfg", A),
    ("Bash", "awk -F, '{if ($2>0) print ($2 > 5)}' assets/stock/a.cfg | head", A),
    ("Bash", "awk '{print $1}' assets/stock/a.cfg > out.txt", A),
    ("Bash", "grep -c 'a>b' assets/stock/a.cfg", A),
    ("Bash", 'S=/tmp/s; mkdir -p "$S"; for f in a b; do pdftotext -layout '
             '"assets/stock/$f.pdf" "$S/$f.txt"; done', A),
    ("Bash", "f=$(find assets -name '*.log' | head -1); head -c 300 \"$f\"", A),
    ("Bash", "for f in src/*.rs; do wc -l $f; done", A),
    ("Bash", "rm -f *.tmp && rm -rf src/target/x", A),
    ("Bash", "cd src; rm -rf target/x", A),
    ("Bash", "cd assets && ls 2>&1 | head", A),
    ("Bash", "ls assets >&2", A),
    ("Bash", "git -C . status", A),
    ("Bash", "git -c core.pager=cat log -1", A),
    ("Bash", "python - <<'EOF'\nimport glob\nfor p in glob.glob('notes/*.md'):\n"
             "    open(p + '.bak', 'w').write(open(p).read()[1:] * 2)\nEOF", A),
    ("Bash", "echo \"rm -rf as*\" > notes/x.txt", A),
    ("Bash", "sed -n '1,20p' assets/stock/a.cfg", A),
    ("Bash", "sed -n '/[Ww]ater/,/^$/p' assets/stock/a.cfg", A),
    ("Bash", "sed 's/wide/narrow/g; s|/w|/x|2' assets/stock/a.cfg | head", A),
    ("Bash", "sed -E -e 's/(\\w+)=.*/\\1/' -e '/^#/d' assets/stock/a.cfg", A),
    ("Bash", "sed -n '$=' assets/stock/a.cfg", A),
    ("Bash", "sed 's/a/b/I' assets/stock/a.cfg > out.txt", A),
    ("PowerShell", "Get-ChildItem assets\\stock", A),
    # inline Python editing notes: prose words and literal `$OPENSH_GAME` text are not paths
    # (false positives logged in mistakes.md)
    ("Bash", "python - <<'EOF'\np='notes/README.md'\ns=open(p,encoding='utf-8').read()\n"
             "s=s.replace('x','| `menu.md` | presentation assets, raw.md, env.md |')\n"
             "open(p,'w',encoding='utf-8').write(s)\nEOF", A),
    ("Bash", "python - <<'EOF'\np='instructions/original-install.md'\ns=open(p).read()\n"
             "s=s.replace('a','`cp` the screenshots out of `$OPENSH_GAME` first')\n"
             "open(p,'w').write(s)\nEOF", A),
    ("Bash", "printenv OPENSH_GAME", A),
    ("PowerShell", "[Environment]::GetEnvironmentVariable('OPENSH_GAME','User')", A),
    ("Bash", "powershell.exe -Command \"[Environment]::GetEnvironmentVariable('OPENSH_GAME')\"", B),
    ("Bash", "sed -i 's/x/std::env::var(\"OPENSH_DATA\")/' src/a.rs", A),
    # PowerShell object variables (image conversion outside the protected roots)
    ("PowerShell", "$src = \"C:\\tmp\\3.png\"\n$dst = \"C:\\tmp\\out\\3.jpg\"\n"
                   "Add-Type -AssemblyName System.Drawing\n"
                   "$img = [System.Drawing.Image]::FromFile($src)\n"
                   "$p = New-Object System.Drawing.Imaging.EncoderParameters 1\n"
                   "$p.Param[0] = New-Object System.Drawing.Imaging.EncoderParameter "
                   "([System.Drawing.Imaging.Encoder]::Quality), 90L\n"
                   "$img.Save($dst, $p); \"$($img.Width)x$($img.Height)\"; $img.Dispose()", A),
    ("PowerShell", 'Get-Content "$env:OPENSH_GAME\\x.log" | Select-String error', A),
]


def run(payload: dict | None, raw: bytes | None = None) -> int:
    data = raw if raw is not None else json.dumps(payload).encode("utf-8")
    return subprocess.run([sys.executable, str(HOOK)], input=data, capture_output=True,
                          env=ENV).returncode


def mask(s: str) -> str:
    return s.replace(FQ, "<GAME>").replace(str(FAKE), "<GAME>")


fails = 0
cwd = str(REPO)
for tool, cmd, want in CASES:
    got = run({"tool_name": tool, "tool_input": {"command": cmd}, "cwd": cwd}) == 2
    if got != want:
        fails += 1
        print(f"FAIL {tool}: {mask(cmd)!r} expected {'block' if want else 'allow'}")

SPECIAL = [
    ("bare rm with cwd inside assets",
     {"tool_name": "Bash", "tool_input": {"command": "rm foo.txt"},
      "cwd": str(REPO / "assets" / "stock")}, True),
    ("ls with cwd inside assets",
     {"tool_name": "Bash", "tool_input": {"command": "ls -la"},
      "cwd": str(REPO / "assets" / "stock")}, False),
    ("Write into assets", {"tool_name": "Write",
                           "tool_input": {"file_path": str(REPO / "assets" / "x.txt")}}, True),
    ("Write relative into assets", {"tool_name": "Write",
                                    "tool_input": {"file_path": "assets/x.txt"}, "cwd": cwd},
     True),
    ("Write upper-case ASSETS", {"tool_name": "Write",
                                 "tool_input": {"file_path": str(REPO / "ASSETS" / "x.txt")}},
     True),
    ("Write Git Bash style path", {"tool_name": "Write", "tool_input": {
        "file_path": "/" + cwd[0].lower() + cwd[2:].replace("\\", "/") + "/assets/x.txt"}},
     True),
    ("Write into game", {"tool_name": "Write", "tool_input": {"file_path": str(FAKE / "x")}},
     True),
    ("Write via admin share", {"tool_name": "Write", "tool_input": {
        "file_path": "\\\\localhost\\" + cwd[0] + "$" + cwd[2:] + "\\assets\\x"}}, True),
    ("Write via \\\\?\\ prefix", {"tool_name": "Write", "tool_input": {
        "file_path": "\\\\?\\" + cwd + "\\assets\\x"}}, True),
    ("Write with trailing space", {"tool_name": "Write", "tool_input": {
        "file_path": cwd + "\\assets \\x"}}, True),
    ("Write to a data stream", {"tool_name": "Write", "tool_input": {
        "file_path": cwd + "\\assets\\x::$DATA"}}, True),
    ("Write into notes", {"tool_name": "Write",
                          "tool_input": {"file_path": str(REPO / "notes" / "x.md")}}, False),
    ("command=None", {"tool_name": "Bash", "tool_input": {"command": None}}, True),
]
for label, payload, want in SPECIAL:
    got = run(payload) == 2
    if got != want:
        fails += 1
        print(f"FAIL {label}: expected {'block' if want else 'allow'}")
if run(None, raw=b"not json") != 2:
    fails += 1
    print("FAIL garbage stdin: expected block (fail closed)")

total = len(CASES) + len(SPECIAL) + 1
print(f"{total - fails}/{total} passed" if fails else f"all {total} passed")
sys.exit(1 if fails else 0)
