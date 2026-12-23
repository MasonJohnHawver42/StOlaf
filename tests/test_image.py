"""Inside the built desktop image (run in the builder VM): our programs, data and
docs are there, and nothing personal is. Uses olaftest.Image."""
import getpass
import socket

import pytest

from olaftest import image_scripts, is_test_tag, widget_version

pytestmark = pytest.mark.builder

OURS = ["olafbar", "olafsettings", "olafctl"] + [p.name for p in image_scripts()]
SYSTEM = ["sway", "nautilus", "gnome-system-monitor", "virsh", "podman", "lspci", "wl-paste", "grim", "swaylock"]
APPS = ["steam", "code"]  # left out of TEST=1 builds
FILES = [
    "/usr/share/olaf/src/Cargo.toml",
    "/usr/share/backgrounds/olaf/teton.jpg",
    "/usr/share/olaf/assets/themes/dark/dark.toml",
    "/usr/share/olaf/assets/themes/light/light.toml",
    "/usr/share/olaf/assets/themes/retro/wallpapers/station.png",
    "/usr/lib/bootc/kargs.d/05-quiet.toml",
    "/usr/share/man/man1/olafctl.1",
    "/usr/share/man/man1/olafbar.1",
    "/usr/share/man/man1/olafsettings.1",
]


@pytest.mark.parametrize("cmd", OURS + SYSTEM)
def test_has_command(image, cmd):
    assert image.has_command(cmd), f"{cmd} missing from {image.ref}"


@pytest.mark.parametrize("cmd", APPS)
def test_has_app(image, cmd):
    if is_test_tag(image.ref.rsplit(":", 1)[1]):
        pytest.skip("test build: apps left out")
    assert image.has_command(cmd)


@pytest.mark.parametrize("path", FILES)
def test_has_file(image, path):
    assert image.has_file(path), f"{path} missing from {image.ref}"


@pytest.mark.parametrize("name", ["olafbar", "olafsettings", "olafctl"])
def test_binaries_are_this_version_and_never_open_a_window(image, name):
    # no display in the container: --version / --help must not need one
    assert image.out(f"{name} --version") == f"{name} {widget_version()}"
    assert name in image.out(f"{name} --help")


def test_nothing_personal(image):
    me, host = getpass.getuser(), socket.gethostname()
    where = "/etc /usr/bin/olaf* /usr/share/olaf /usr/share/applications"
    assert not image.grep(me, where), f"'{me}' found in the image"
    assert not image.grep(host, where), f"'{host}' found in the image"
    assert not image.has_file("/usr/share/backgrounds/olaf/mjh.svg")
    assert image.out("find /usr/bin /usr/share/olaf -name __pycache__ | head -1") == ""


def test_no_old_names(image):
    assert image.out("ls /usr/bin | grep -c '^overlay-' || true") == "0"
    assert not image.has_file("/usr/share/olaf/theme.toml"), "the old single theme file is back"


def test_super_v_is_clipboard_in_image(image):
    cfg = image.out("cat /etc/sway/config")
    assert "olafpoke clipboard" in cfg and "splitv" not in cfg
