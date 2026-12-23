#!/usr/bin/env python3
"""hygiene.sh says what it found on every bash, and a crash is neither clean nor a match.

CI runs bash 5, where an empty array's "${a[@]}" is fine under `set -u`. A
stock Mac runs bash 3.2, where it aborts. Such an abort reaches an EXIT trap with
$? = 0 on bash 3.2, so a scan that had read nothing once passed as clean (#236),
and with 1 on bash 5, which is the scan's own word for a match (#242).

So this reads the script for the two properties that keep it whole on a shell
that is not here:

  1. every array expansion is guarded: ${a+"${a[@]}"}, never bare "${a[@]}";
  2. exactly one `trap ... EXIT`, so no second trap replaces the first.

And it runs a copy of the script on a small tree, under each bash that is here:
one that crashes, early and late, in the shell and in the literal scan, exits 2,
one with something forbidden exits 1, and a clean one exits 0.

Exit 0 when all hold, 1 naming each that does not, 2 if the file is unreadable.
"""

import pathlib
import re
import shutil
import subprocess
import sys
import tempfile

ROOT = pathlib.Path(__file__).resolve().parent.parent

# Each crash: what it is, the file it is written into, the line it goes before,
# and the text.
EARLY, LATE = 'tree=""\n', "decoded_count=0\n"
CRASHES = (
    ("an unset variable", "hygiene.sh", EARLY, ': "$nope"\n'),
    ("an unset variable, later", "hygiene.sh", LATE, ': "$nope"\n'),
    ("a failing command", "hygiene.sh", EARLY, "false\n"),
    ("a failing command, later", "hygiene.sh", LATE, "false\n"),
    ("a traceback in the literal scan", "check-hashes.py", "def main(", "def main(argv):\n    raise RuntimeError\n\ndef unused("),
)


def problems(text: str) -> list[str]:
    found = []
    for n, line in enumerate(text.splitlines(), 1):
        if line.lstrip().startswith("#"):
            continue
        for m in re.finditer(r'(?<![+])"\$\{([A-Za-z_]+)\[@\]\}"', line):
            found.append(f"line {n}: \"${{{m.group(1)}[@]}}\" is unguarded; bash 3.2 aborts on it under set -u")
    traps = [n for n, line in enumerate(text.splitlines(), 1)
             if re.match(r"\s*trap\s.*\bEXIT\b", line)]
    if len(traps) != 1:
        found.append(f"{len(traps)} EXIT trap(s) at line(s) {traps}; one, or a later one replaces the first")
    return found


def exits(path: pathlib.Path) -> list[str]:
    """What copies of the script at `path` exit with, where that is not what they should."""
    found = []
    shells = sorted({pathlib.Path(s).resolve() for s in (shutil.which("bash"), "/bin/bash") if s and pathlib.Path(s).exists()})
    with tempfile.TemporaryDirectory() as work:
        clean, bad = pathlib.Path(work, "clean"), pathlib.Path(work, "bad")
        for tree, text in ((clean, "nothing here"), (bad, "AKIA" + "ABCDEFGH" * 2)):
            tree.mkdir()
            (tree / "a.txt").write_text(text + "\n", encoding="utf-8")
        runs = [("a clean tree", clean, None, 0), ("something forbidden", bad, None, 1)]
        runs += [(what, clean, crash, 2) for what, *crash in CRASHES]
        for at, (what, tree, crash, code) in enumerate(runs):
            scripts = pathlib.Path(work, str(at))
            shutil.copytree(path.parent, scripts)
            if crash:
                name, before, text = crash
                held = (scripts / name).read_text(encoding="utf-8")
                if held.count(before) != 1:
                    found.append(f"{what}: {name} has no one line {before!r} to write it before")
                    continue
                held = held.replace(before, text if text.endswith("(") else text + before)
                (scripts / name).write_text(held, encoding="utf-8")
            for shell in shells:
                done = subprocess.run([str(shell), str(scripts / path.name), "--tree", str(tree)], capture_output=True)
                if done.returncode != code:
                    found.append(f"{what} exits {done.returncode} and not {code} under {shell}")
    return found


def main(argv: list[str]) -> int:
    path = pathlib.Path(argv[0]) if argv else ROOT / "scripts" / "hygiene.sh"
    try:
        text = path.read_text(encoding="utf-8")
    except OSError as err:
        print(f"check-hygiene-portable: {err}", file=sys.stderr)
        return 2
    found = problems(text) or exits(path)
    for line in found:
        print(f"check-hygiene-portable: {path.name}: {line}", file=sys.stderr)
    if found:
        return 1
    print(f"check-hygiene-portable: {path.name} is guarded, trapped once, and says what it found")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
