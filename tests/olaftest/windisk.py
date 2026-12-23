"""A fake Windows laptop disk for the install tests, built and checked without root:
GPT with an ESP (fake Windows boot manager), an MSR and a 4 GiB NTFS partition (a
marker file), then free space where Linux goes. After an install, check() proves
Windows was not touched. Image files only: never a real disk.

Command line (tests/vm-install.sh uses it):
    python3 -m olaftest.windisk make  <disk.qcow2> [size]   # default 48G
    python3 -m olaftest.windisk empty <disk.qcow2> [size]   # a blank disk
    python3 -m olaftest.windisk check <disk.qcow2>
"""
from __future__ import annotations

import json
import subprocess
import sys
import tempfile
from pathlib import Path

MiB = 2048  # sectors
TYPES = {
    "esp": "C12A7328-F81F-11D2-BA4B-00A0C93EC93B",
    "msr": "E3C9E316-0B5C-4DB8-817D-F92DF00215AE",
    "ntfs": "EBD0A0A2-B9E5-4433-87C0-68B6B72699C7",
}
# start, size (sectors) and type of the three Windows partitions, as created
LAYOUT = [
    (2048, 260 * MiB, TYPES["esp"]),
    (2048 + 260 * MiB, 16 * MiB, TYPES["msr"]),
    (2048 + 276 * MiB, 4096 * MiB, TYPES["ntfs"]),
]
MARKER = "windows-marker"
SFDISK = f"""label: gpt
start=2048, size=260MiB, type={TYPES["esp"]}, name="EFI system partition"
size=16MiB, type={TYPES["msr"]}, name="Microsoft reserved partition"
size=4GiB, type={TYPES["ntfs"]}, name="Basic data partition"
"""


def run(*cmd: str, **kw) -> subprocess.CompletedProcess:
    return subprocess.run(cmd, check=True, capture_output=True, text=True, **kw)


def partitions(raw: Path) -> list[dict]:
    return json.loads(run("sfdisk", "-J", str(raw)).stdout)["partitiontable"]["partitions"]


def make(disk: Path, size: str = "48G", windows: bool = True) -> None:
    """Write a qcow2 at `disk`: Windows-like (windows=True) or blank."""
    with tempfile.TemporaryDirectory() as t:
        w = Path(t)
        raw = w / "disk.raw"
        run("truncate", "-s", size, str(raw))
        if windows:
            run("sfdisk", "-q", str(raw), input=SFDISK)
            p = partitions(raw)
            esp, ntfs = w / "esp.img", w / "ntfs.img"
            run("truncate", "-s", str(p[0]["size"] * 512), str(esp))
            run("mkfs.vfat", "-F32", "-n", "SYSTEM", str(esp))
            run("mmd", "-i", str(esp), "::/EFI", "::/EFI/Microsoft", "::/EFI/Microsoft/Boot")
            (w / "bootmgfw.efi").write_text("fake\n")
            run("mcopy", "-i", str(esp), str(w / "bootmgfw.efi"), "::/EFI/Microsoft/Boot/")
            run("truncate", "-s", str(p[2]["size"] * 512), str(ntfs))
            run("mkntfs", "-q", "-F", "-Q", "-L", "Windows", str(ntfs))
            (w / "MARKER.txt").write_text(MARKER + "\n")
            run("ntfscp", "-f", str(ntfs), str(w / "MARKER.txt"), "MARKER.txt")  # no ntfs-3g mount without root
            for img, part in ((esp, p[0]), (ntfs, p[2])):
                run("dd", f"if={img}", f"of={raw}", "bs=512", f"seek={part['start']}", "conv=notrunc,sparse", "status=none")
                img.unlink()
        disk.unlink(missing_ok=True)
        run("qemu-img", "convert", "-O", "qcow2", str(raw), str(disk))


def check(disk: Path) -> list[str]:
    """What an install changed on Windows (empty list = untouched), plus a note per
    partition. Raises AssertionError with the reasons when Windows was touched."""
    with tempfile.TemporaryDirectory() as t:
        w = Path(t)
        raw = w / "after.raw"
        run("qemu-img", "convert", "-O", "raw", str(disk), str(raw))
        p = partitions(raw)
        notes = [f'{x.get("name", "?")} ({x["size"] * 512 // 2**20} MiB)' for x in p]
        # same place, size and type as created (GPT names may be re-cased by the installer; Windows ignores them)
        got = [(x["start"], x["size"], x["type"].upper()) for x in p[:3]]
        if got != LAYOUT:
            raise AssertionError(f"Windows partitions changed: {got} != {LAYOUT}; now: {', '.join(notes)}")
        if len(p) < 4:
            raise AssertionError(f"no Linux partitions were added: {', '.join(notes)}")
        esp, ntfs = w / "esp.img", w / "ntfs.img"
        for img, part, extra in ((esp, p[0], []), (ntfs, p[2], ["conv=sparse"])):
            run("dd", f"if={raw}", f"of={img}", "bs=512", f"skip={part['start']}", f"count={part['size']}", *extra, "status=none")
        raw.unlink()
        bad = []
        if subprocess.run(["mdir", "-i", str(esp), "::/EFI/Microsoft/Boot/bootmgfw.efi"], capture_output=True).returncode:
            bad.append("Windows boot manager gone from the ESP")
        if subprocess.run(["mdir", "-i", str(esp), "::/EFI/fedora"], capture_output=True).returncode:
            bad.append("no Fedora boot files on the ESP")
        r = subprocess.run(["ntfscat", "-f", str(ntfs), "MARKER.txt"], capture_output=True, text=True)
        if r.stdout.strip() != MARKER:
            bad.append("NTFS marker file gone or changed")
        if bad:
            raise AssertionError("; ".join(bad))
        return notes


def main(argv: list[str]) -> int:
    if len(argv) < 2 or argv[0] not in ("make", "empty", "check"):
        print(__doc__, file=sys.stderr)
        return 2
    disk = Path(argv[1])
    if argv[0] == "check":
        try:
            notes = check(disk)
        except AssertionError as e:
            print(f"windisk: FAIL: {e}", file=sys.stderr)
            return 1
        print("  partitions:", ", ".join(notes))
        return 0
    make(disk, argv[2] if len(argv) > 2 else "48G", windows=argv[0] == "make")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
