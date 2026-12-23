"""Drive the graphical installer (Anaconda) in a libvirt VM like a person: there is no
ssh, so the screen is read with `virsh screenshot` and the mouse and keyboard are QMP
(absolute tablet axes and send-key, olaftest.vm.Qmp). Every screen is recognised by a
reference crop (assets/refs/installer/<name>.png) before anything on it is clicked, and
every click target is checked against its own 20x20 px reference first.

The references are checked in; a test run never records one. A missing or changed
reference fails the run, with the live screen saved next to it. To re-record after an
installer change, run the test with OLAF_RECORD_REFS=1 (missing click targets are then
saved from the live screen), look at every new picture, and check them in.

Command line, for looking at a VM and recording screen references by hand:
    python3 -m olaftest.installer <vm> shot <out.png>
    python3 -m olaftest.installer <vm> click <x> <y>
    python3 -m olaftest.installer <vm> key <qcode>...
    python3 -m olaftest.installer <vm> type <text>
    python3 -m olaftest.installer <vm> crop <name> <x0> <y0> <w> <h>   # save a screen reference
"""
from __future__ import annotations

import os
import subprocess
import sys
import tempfile
import time
from dataclasses import dataclass
from pathlib import Path

from .paths import REFS
from .screen import Patch, Screenshot, load_patch, save_patch
from .vm import URI, Qmp

INSTALLER_REFS = REFS / "installer"
RECORD = os.environ.get("OLAF_RECORD_REFS") == "1"


@dataclass(frozen=True)
class View:
    """A screen, recognised by the rectangle (x0, y0, w, h) looking like <folder>/<name>.png
    (refs/installer/ unless given). Click targets on it are <folder>/<name>-<target>.png."""
    name: str
    x0: int
    y0: int
    w: int
    h: int
    folder: Path = INSTALLER_REFS

    @property
    def ref(self) -> Path:
        return self.folder / f"{self.name}.png"


def save_png(shot: Screenshot, path: Path) -> Path:
    """A whole screenshot as a PNG (for failure reports: PPMs don't open everywhere)."""
    save_patch(shot.crop(0, 0, shot.w, shot.h), path)
    return path


class Console(Qmp):
    """A VM known only by its screen, keyboard and mouse."""

    def __init__(self, name: str, work: Path):
        self.name, self.work = name, work
        self._size: tuple[int, int] | None = None
        self.last: Screenshot | None = None
        self.recorder = None  # olaftest.video.Recorder, while a video is recorded

    def click(self, x: int, y: int, button: str = "left") -> None:
        if self.recorder is not None:
            self.recorder.click(x, y)
        super().click(x, y, button)

    def shot(self, dest: Path | None = None) -> Screenshot:
        dest = dest or self.work / "screen.ppm"
        if dest.suffix != ".ppm":  # virsh writes what QEMU gives it (PPM on QEMU 6.x), whatever the name
            dest = dest.with_suffix(".ppm")
        subprocess.run(["virsh", "-c", URI, "screenshot", self.name, str(dest)], check=True, capture_output=True, timeout=30)
        self.last = Screenshot.load(dest)
        self._size = (self.last.w, self.last.h)
        return self.last

    def screen_size(self) -> tuple[int, int]:
        if self._size is None:
            self.shot()
        return self._size

    def looks_like(self, view: View, tol: float = 10) -> tuple[bool, float, Patch | None]:
        try:
            s = self.shot()
        except subprocess.SubprocessError:  # display not up yet (VM starting or resetting)
            return False, 255.0, None
        if s.w < view.x0 + view.w or s.h < view.y0 + view.h:
            return False, 255.0, None
        live = s.crop(view.x0, view.y0, view.w, view.h)
        d = live.diff(load_patch(view.ref))
        return d <= tol, d, live

    def wait(self, view: View, timeout: float = 120, tol: float = 10, step: float = 2) -> None:
        """Wait until the screen shows `view`. On timeout, fail with the whole screen
        and the live crop saved in the work folder."""
        if not view.ref.exists() and RECORD:  # recording run: take the screen as it is once settled
            self.park_pointer()
            time.sleep(3)
            save_patch(self.shot().crop(view.x0, view.y0, view.w, view.h), view.ref)
            return
        assert view.ref.exists(), f"no reference {view.ref}: re-record with OLAF_RECORD_REFS=1 (then check the picture), or `python3 -m olaftest.installer <vm> crop {view.name} ...`"
        end = time.time() + timeout
        self.park_pointer()
        while True:
            ok, d, live = self.looks_like(view, tol)
            if ok:
                return
            if time.time() > end:
                msg = f"installer screen '{view.name}' did not appear in {timeout:.0f} s (diff {d:.1f} > {tol})"
                if self.last is not None:
                    msg += f"; screen: {save_png(self.last, self.work / f'{view.name}-screen.png')}"
                if live is not None:
                    save_patch(live, self.work / f"{view.name}-live.png")
                raise AssertionError(msg)
            time.sleep(step)

    def _target(self, view: View, target: str) -> Path:
        ref = view.folder / f"{view.name}-{target}.png"
        assert ref.exists() or RECORD, f"no reference {ref} (re-record with OLAF_RECORD_REFS=1, then check the picture)"
        return ref

    def click_on(self, view: View, target: str, x: int, y: int, tol: float = 12) -> None:
        """On screen `view`, click (x, y) after checking that its 20x20 px patch looks
        like <view folder>/<view>-<target>.png."""
        self.wait(view, timeout=60)
        self.click_checked(x, y, self._target(view, target), self.work, tol=tol)

    def expect(self, view: View, target: str, x: int, y: int, tol: float = 12) -> None:
        """On screen `view`, fail unless the 20x20 px patch at (x, y) looks like
        <view folder>/<view>-<target>.png (a ticked box, a chosen radio button ...)."""
        self.wait(view, timeout=60)
        self.check_patch(x, y, self._target(view, target), self.work, tol=tol)

    def type_into(self, view: View, target: str, x: int, y: int, text: str) -> None:
        """Click a text field (checked like click_on), empty it and type `text`."""
        self.click_on(view, target, x, y)
        self.key("ctrl", "a")
        self.type(text)


# ---------------------------------------------------------------------------- the screens
# Anaconda (GTK) at 1280x800, the installer's default "basic graphics" mode.
GRUB = View("grub", 336, 238, 336, 19)                       # "*Install olafcitrissurfer (basic graphics)" highlighted
WELCOME = View("welcome", 252, 92, 350, 30)                  # "WELCOME TO FEDORA LINUX 45."
HUB_START = View("hub-start", 662, 330, 112, 18)             # Installation Destination: "Kickstart insufficient"
DESTINATION = View("destination", 18, 12, 232, 24)           # "INSTALLATION DESTINATION"
HUB_DEST_DONE = View("hub-dest-done", 403, 308, 80, 36)      # rows moved: Keyboard / English (US)
HUB_NEED_TIME = View("hub-need-time", 403, 452, 155, 36)    # Time & Date / Americas/New York timezone
HUB_NEED_USER = View("hub-dest-done-user", 918, 380, 130, 40)  # User Creation / "No user will be created"
KEYBOARD = View("keyboard", 18, 12, 160, 24)                 # "KEYBOARD LAYOUT"
DATETIME = View("datetime", 18, 12, 100, 24)                 # "TIME & DATE"
CREATE_USER = View("createuser", 6, 6, 105, 24)              # "CREATE USER"
HUB_READY = View("hub-ready", 918, 320, 140, 40)             # Root Account: "Root account is disabled", no warning
COMPLETE = View("complete", 860, 700, 414, 40)               # "Fedora Linux is now successfully installed ..."
DONE = (51, 52)                                              # the Done button of every spoke
# the installed system, 1024x768
GREETER = View("greeter", 206, 336, 196, 16)                 # tuigreet: "Authenticate into fedora"
DESKTOP = View("desktop", 16, 12, 190, 28)                   # olafbar's left end: search, layout, workspace 1


def click_through_install(c: Console, full_name: str, user: str, password: str) -> None:
    """From power-on to the finished install, as a person does it with the mouse:
    boot entry, language, Installation Destination (the disk's free space, nothing
    removed or shrunk), keyboard, time, a new administrator, Begin Installation,
    then Reboot System once it is complete."""
    c.wait(GRUB, timeout=300)
    c.key("ret")                                             # the default entry (basic graphics)
    c.wait(WELCOME, timeout=900)
    c.click_on(WELCOME, "continue", 1224, 771)

    c.wait(HUB_START, timeout=180)
    c.click_on(HUB_START, "destination", 637, 323)
    c.wait(DESTINATION, timeout=60)
    time.sleep(3)                                            # the disk list fills in
    c.expect(DESTINATION, "disk-selected", 117, 262)         # the one disk, ticked
    c.expect(DESTINATION, "automatic", 30, 542)              # Storage Configuration: Automatic
    c.expect(DESTINATION, "free-up-off", 30, 566)            # NOT "free up space by removing or shrinking"
    c.expect(DESTINATION, "encrypt-off", 30, 616)
    c.click_on(DESTINATION, "done", *DONE)                   # -> the free space after Windows

    c.wait(HUB_DEST_DONE, timeout=120)                       # storage checked (non-fatal: Windows' ESP < 500 MiB)
    c.click_on(HUB_DEST_DONE, "keyboard", 378, 320)
    c.click_on(KEYBOARD, "done", *DONE)
    # (the spoke just left stays highlighted on the hub: wait on the next one, never on it)
    c.wait(HUB_NEED_TIME, timeout=60)
    c.click_on(HUB_NEED_TIME, "time", 378, 466)
    c.click_on(DATETIME, "done", *DONE)

    c.wait(HUB_NEED_USER, timeout=60)
    c.click_on(HUB_NEED_USER, "user", 896, 395)
    c.wait(CREATE_USER, timeout=60)
    c.type_into(CREATE_USER, "fullname", 900, 110, full_name)
    c.type_into(CREATE_USER, "username", 900, 152, user)    # replaces the name Anaconda made up
    c.expect(CREATE_USER, "admin-on", 477, 188)             # administrator (wheel), the default
    c.expect(CREATE_USER, "password-on", 477, 219)
    c.type_into(CREATE_USER, "password", 850, 256, password)
    c.type_into(CREATE_USER, "confirm", 850, 325, password)
    time.sleep(1)
    c.expect(CREATE_USER, "strong", 935, 291)                # "Strong": Done needs one press, not two
    c.click_on(CREATE_USER, "done", 40, 46)

    c.wait(HUB_READY, timeout=120)
    c.click_on(HUB_READY, "begin", 1199, 746)
    c.wait(COMPLETE, timeout=3600, step=15)
    c.click_on(COMPLETE, "reboot", 1206, 771)


def log_in(c: Console, user: str, password: str) -> None:
    """At the installed system's login screen, log in as `user` and wait for the desktop."""
    c.wait(GREETER, timeout=600, step=5)
    time.sleep(2)                                            # boot messages may still land on the console
    c.type(user)
    c.key("ret")
    time.sleep(2)
    c.type(password)
    c.key("ret")
    c.wait(DESKTOP, timeout=180)


# ---------------------------------------------------------------------------- the VM
POOL = Path("/var/lib/libvirt/images/olaf")


def virsh(*args: str, check: bool = True, timeout: int = 60) -> subprocess.CompletedProcess:
    return subprocess.run(["virsh", "-c", URI, *args], capture_output=True, text=True, check=check, timeout=timeout)


def remove_vm(name: str) -> None:
    """Destroy and undefine a VM (its files are left; the caller owns them)."""
    if virsh("dominfo", name, check=False).returncode == 0:
        virsh("destroy", name, check=False)
        virsh("undefine", name, "--nvram", check=False)


def create_vm(name: str, disk: Path, stick: Path) -> None:
    """A UEFI laptop-like VM: `disk` inside, the installer image `stick` plugged in as
    a USB stick and booted first. 2D virtio graphics, so screenshots can be read."""
    subprocess.run([
        "virt-install", "--connect", URI, "--name", name, "--boot", "uefi", "--memory", "6144", "--vcpus", "4",
        "--cpu", "host-passthrough",
        "--disk", f"path={disk},format=qcow2,bus=virtio,boot.order=2",
        "--disk", f"path={stick},device=disk,bus=usb,readonly=on,removable=on,boot.order=1",
        "--os-variant", "fedora-unknown", "--network", "network=default,model=virtio",
        "--video", "virtio", "--graphics", "vnc,listen=none", "--input", "tablet,bus=usb",
        "--noautoconsole", "--import", "--events", "on_reboot=restart,on_poweroff=destroy",
    ], check=True, capture_output=True, text=True, timeout=120)


def pull_stick(name: str, stick: Path) -> None:
    """Take the USB stick out of the (stopped) VM, so it boots from its disk."""
    out = virsh("domblklist", name, "--details").stdout
    for line in out.splitlines():
        f = line.split()
        if len(f) == 4 and f[3] == str(stick):
            virsh("detach-disk", name, f[2], "--config")


def main(argv: list[str]) -> int:
    if len(argv) < 2:
        print(__doc__, file=sys.stderr)
        return 2
    name, cmd, args = argv[0], argv[1], argv[2:]
    with tempfile.TemporaryDirectory() as t:
        c = Console(name, Path(t))
        if cmd == "shot":
            c.park_pointer()
            time.sleep(0.3)
            print(save_png(c.shot(), Path(args[0])))
        elif cmd == "click":
            c.click(int(args[0]), int(args[1]))
        elif cmd == "key":
            c.key(*args)
        elif cmd == "type":
            c.type(" ".join(args))
        elif cmd == "crop":
            c.park_pointer()
            time.sleep(0.3)
            x0, y0, w, h = map(int, args[1:5])
            v = View(args[0], x0, y0, w, h)
            save_patch(c.shot().crop(x0, y0, w, h), v.ref)
            print(v.ref)
        else:
            print(__doc__, file=sys.stderr)
            return 2
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
