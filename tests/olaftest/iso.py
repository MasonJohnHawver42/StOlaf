"""The installer ISO's kickstart must never install without asking: no wiping disks
(clearpart / zerombr), no automatic layout (autopart / part / reqpart / ignoredisk),
no locked root without a user, and it must be graphical (interactive).

Command line (make iso runs it):  python3 -m olaftest.iso build/<de>/<version>/install.iso
"""
from __future__ import annotations

import re
import subprocess
import sys
from pathlib import Path

UNSAFE = re.compile(r"^\s*(clearpart|zerombr|autopart|part |reqpart|ignoredisk|rootpw --lock)", re.M)


def kickstarts(iso: Path) -> str:
    """The text of every *.ks file on the ISO (isoinfo, from genisoimage)."""
    names = subprocess.run(["isoinfo", "-J", "-f", "-i", str(iso)], capture_output=True, text=True, check=True).stdout.split()
    return "\n".join(
        subprocess.run(["isoinfo", "-J", "-i", str(iso), "-x", n], capture_output=True, text=True, check=True).stdout
        for n in names if n.endswith(".ks")
    )


def problems(ks: str) -> list[str]:
    """What's wrong with a kickstart (empty list = safe)."""
    if not ks.strip():
        return ["no kickstart found on the ISO"]
    bad = [f"line {ks[:m.start()].count(chr(10)) + 1}: {ks.splitlines()[ks[:m.start()].count(chr(10))].strip()}" for m in UNSAFE.finditer(ks)]
    if not re.search(r"^\s*graphical", ks, re.M):
        bad.append("no 'graphical' line: the installer would not be interactive")
    return bad


def main(argv: list[str]) -> int:
    if len(argv) != 1:
        print("usage: python3 -m olaftest.iso <install.iso>", file=sys.stderr)
        return 2
    iso = Path(argv[0])
    if not iso.is_file():
        print(f"iso: no ISO at {iso}", file=sys.stderr)
        return 1
    bad = problems(kickstarts(iso))
    if bad:
        print("iso: UNSAFE installer - its kickstart would install without asking:", *bad, sep="\n  ", file=sys.stderr)
        return 1
    print("iso: OK - the installer asks for the disk and the user")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
