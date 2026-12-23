"""What the builds left on this PC: the widget binaries (make widget) and the
installer ISO (make iso). Each check skips when its artifact isn't built."""
import os
import shutil
import subprocess

import pytest

from olaftest import ROOT, iso, tag, widget_bin
from olaftest import installer as anaconda
from olaftest import windisk
from olaftest.video import Recorder
from olaftest.iso import kickstarts, problems
from olaftest.paths import DE_NAME

BINS = ["olafbar", "olafsettings", "olafctl"]


@pytest.mark.parametrize("name", BINS)
def test_widget_binary_is_x86_64_elf(name):
    p = widget_bin(name)
    if not p:
        pytest.skip("make widget first")
    head = p.read_bytes()[:20]
    assert head[:4] == b"\x7fELF" and head[4] == 2, "not a 64-bit ELF"
    assert int.from_bytes(head[18:20], "little") == 0x3E, "not x86-64"
    assert p.stat().st_mode & 0o111


def test_widget_assets_built():
    d = ROOT / "build/widget/assets/themes"
    if not d.is_dir():
        pytest.skip("make widget first")
    assert (d / "dark/dark.toml").is_file() and (d / "light/light.toml").is_file()


def test_iso_never_installs_without_asking():
    path = iso()
    if not path:
        pytest.skip("no ISO built for this tag (make iso)")
    assert not problems(kickstarts(path)), problems(kickstarts(path))


@pytest.mark.install
def test_usb_install_then_desktop_features():
    """Whole-machine run: install from the ISO as a USB stick onto a Windows-like disk
    (Windows must survive), boot it with a virtual GPU, then Wi-Fi/Bluetooth/screenshots.
    Replaces the test VM, so it is opt-in: make check-install."""
    for script, args, limit in (("vm-install.sh", ["windows"], 5400), ("vm-features.sh", [], 1800)):
        r = subprocess.run([str(ROOT / "tests" / script), *args], cwd=ROOT, capture_output=True, text=True, timeout=limit)
        assert r.returncode == 0, (r.stdout + r.stderr)[-3000:]


# the user a person would make in the installer
FULL_NAME, USER, PASSWORD = "Olaf Tester", "olaf", "Stiklestad1030Nidaros"
CLICK_VM = os.environ.get("OLAF_CLICK_VM", f"{DE_NAME}click")  # never the test VM (olafcitrissurfertest)


@pytest.mark.install
def test_usb_install_by_clicking(tmp_path):
    """The install a person does: boot the normal installer ISO (make iso) as a USB stick
    on a Windows-like disk and click through Anaconda (free space next to Windows, a new
    administrator), with every screen and click target checked against a reference
    picture first. Then Windows must be untouched, and the new user must be able to log
    in to the desktop of the installed system. Unattended: no person and no AI in the
    loop. Uses its own VM (OLAF_CLICK_VM, default olafcitrissurferclick), never the test
    VM. It is left running, logged in, for test_desktop_clicks.py (and as it was, for a
    look, when the test fails); the next run replaces it.
    OLAF_VIDEO=1 also records the run: build/videos/install-click-<tag>.mp4."""
    if not shutil.which("virsh") or not shutil.which("virt-install"):
        pytest.skip("virsh / virt-install not installed")
    path = ROOT / "build" / DE_NAME / tag() / "install.iso"
    if not path.is_file():
        pytest.skip(f"no installer ISO at {path} (make iso)")
    assert not problems(kickstarts(path)), "this ISO installs without asking; the click test needs the interactive one"

    disk, stick = anaconda.POOL / f"{CLICK_VM}.qcow2", anaconda.POOL / f"{CLICK_VM}.iso"
    anaconda.remove_vm(CLICK_VM)
    windisk.make(disk)
    stick.unlink(missing_ok=True)  # libvirt may own the old copy
    shutil.copyfile(path, stick)
    anaconda.create_vm(CLICK_VM, disk, stick)
    c = anaconda.Console(CLICK_VM, tmp_path)
    rec = Recorder(c, ROOT / "build/videos" / f"install-click-{tag()}.mp4").start() if os.environ.get("OLAF_VIDEO") == "1" else None
    try:
        anaconda.click_through_install(c, FULL_NAME, USER, PASSWORD)
        # Reboot System: the firmware comes back to the stick's boot menu; a person pulls it out now
        c.wait(anaconda.GRUB, timeout=300)
        anaconda.virsh("destroy", CLICK_VM)
        anaconda.pull_stick(CLICK_VM, stick)

        notes = windisk.check(disk)                             # raises if Windows was touched
        print("partitions after the install:", ", ".join(notes))

        anaconda.virsh("start", CLICK_VM)
        anaconda.log_in(c, USER, PASSWORD)                      # greeter -> the desktop's bar
    finally:
        if rec is not None:
            print("video:", rec.stop())
    stick.unlink(missing_ok=True)  # the stick is out; its copy is no longer needed
