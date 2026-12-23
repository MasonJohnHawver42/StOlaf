"""Where things are: the repo, versions, and the built artifacts on this PC."""
from __future__ import annotations

import os
import subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
# assets that belong to the package: click-target references, scripts run inside the VM
ASSETS = Path(__file__).resolve().parent / "assets"
REFS = ASSETS / "refs"
DE = os.environ.get("DE", "citrissurfer")
DE_NAME = f"olaf{DE}"
DE_DIR = ROOT / "overlay/de" / DE
REGISTRY = "docker.io/mjh0x333"


def version(image: str = DE_NAME) -> str:
    """The current version of an image (overlay/*/version.txt), e.g. 0.0.3."""
    return subprocess.run([str(ROOT / "scripts/version.sh"), "get", image], capture_output=True, text=True, check=True).stdout.strip()


def tag() -> str:
    """The tag under test: TAG from the environment (make check TAG=0.0.4test), else the current version."""
    return os.environ.get("TAG") or version()


def image_ref(t: str | None = None) -> str:
    return f"{REGISTRY}/{DE_NAME}:{t or tag()}"


def is_test_tag(t: str | None = None) -> bool:
    """TEST=1 builds leave the big apps (Steam, VS Code) out."""
    return (t or tag()).endswith("test")


def iso(t: str | None = None) -> Path | None:
    """The installer ISO for a tag, if it was built (make iso / make iso-test)."""
    d = ROOT / "build" / DE_NAME / (t or tag())
    for name in ("install.iso", "install-test.iso"):
        if (d / name).is_file():
            return d / name
    return None


WIDGET_BUILD = ROOT / "build/widget"
WIDGET_BINS = ("olafbar", "olafsettings", "olafctl")


def widget_bin(name: str) -> Path | None:
    """A binary from `make widget`, if built."""
    p = WIDGET_BUILD / name
    return p if p.is_file() else None


def widget_version() -> str:
    """The version in widget/Cargo.toml; every binary prints it for --version."""
    for line in (ROOT / "widget/Cargo.toml").read_text().splitlines():
        if line.startswith("version"):
            return line.split('"')[1]
    raise LookupError("no version in widget/Cargo.toml")


def image_scripts() -> list[Path]:
    """The scripts the image installs to /usr/bin (overlay/de/<de>/files/usr/bin)."""
    d = DE_DIR / "files/usr/bin"
    return sorted(p for p in d.iterdir() if p.is_file() and p.read_bytes()[:2] == b"#!")
