"""The running test VM: a shell in its sway session over ssh, keys and clicks over
QMP (libvirt's qemu:///system socket, no root), screenshots with grim. Qmp, the
keys and clicks, also drives VMs without ssh (olaftest.installer)."""
from __future__ import annotations

import json
import os
import subprocess
import time
from pathlib import Path

from .paths import ROOT
from .screen import Screenshot, load_patch, save_patch

VM = os.environ.get("OLAF_VM", "olafcitrissurfertest")
URI = "qemu:///system"
# a session inside the VM: sway's socket and the Wayland display, ~/.local/bin first (vm-push)
SWAYENV = (
    "export SWAYSOCK=$(ls -t /run/user/$(id -u)/sway-ipc.*.sock 2>/dev/null | head -1) "
    "WAYLAND_DISPLAY=$(ls /run/user/$(id -u)/ | grep -E '^wayland-[0-9]+$' | head -1) "
    "PATH=$HOME/.local/bin:$PATH; "
)


def vm_ip(name: str = VM) -> str | None:
    r = subprocess.run([str(ROOT / "scripts/vm-ip.sh"), name], capture_output=True, text=True)
    ip = r.stdout.strip()
    return ip if r.returncode == 0 and ip else None


class Qmp:
    """Keys and clicks for a libvirt VM over QMP: absolute tablet axes and send-key, as a
    person's mouse and keyboard would. Subclasses say how big the screen is and how to
    take a screenshot of it (shot)."""

    name: str

    def qmp(self, command: str, **arguments) -> dict:
        msg = json.dumps({"execute": command, "arguments": arguments} if arguments else {"execute": command})
        r = subprocess.run(["virsh", "-c", URI, "qemu-monitor-command", self.name, msg], capture_output=True, text=True, timeout=15)
        if r.returncode != 0:
            raise AssertionError(f"QMP {command}: {r.stderr.strip()}")
        return json.loads(r.stdout)

    def key(self, *keys: str, hold_ms: int = 60) -> None:
        """Press keys together and release them (qcodes: 'ret', 'esc', 'down', 'ctrl', 'p', 'meta_l' ...)."""
        self.qmp("send-key", keys=[{"type": "qcode", "data": k} for k in keys], **{"hold-time": hold_ms})
        time.sleep(0.15)

    def type(self, text: str) -> None:
        """Type lower-case letters, digits and spaces; upper case and shifted symbols with shift."""
        shifted = {"!": "1", "@": "2", "#": "3", "$": "4", "%": "5", "^": "6", "&": "7", "*": "8", "(": "9", ")": "0", "_": "minus", "+": "equal"}
        plain = {" ": "spc", "-": "minus", "=": "equal", ".": "dot", ",": "comma", "/": "slash"}
        for ch in text:
            if ch in shifted:
                self.key("shift", shifted[ch])
            elif ch.isupper():
                self.key("shift", ch.lower())
            else:
                self.key(plain.get(ch, ch))

    def screen_size(self) -> tuple[int, int]:
        raise NotImplementedError

    def shot(self, dest: Path) -> Screenshot:
        raise NotImplementedError

    def click(self, x: int, y: int, button: str = "left") -> None:
        """Click at screen pixel (x, y) with the absolute tablet."""
        w, h = self.screen_size()
        ax, ay = round(x * 32767 / (w - 1)), round(y * 32767 / (h - 1))
        move = [{"type": "abs", "data": {"axis": "x", "value": ax}}, {"type": "abs", "data": {"axis": "y", "value": ay}}]
        self.qmp("input-send-event", events=move)
        time.sleep(0.08)
        for down in (True, False):
            self.qmp("input-send-event", events=[{"type": "btn", "data": {"down": down, "button": button}}])
            time.sleep(0.06)
        time.sleep(0.2)

    def check_patch(self, x: int, y: int, ref: Path, work: Path, tol: float = 12) -> None:
        """Fail unless the 20x20 px patch at (x, y) looks like the reference picture `ref`
        (tests/olaftest/assets/refs/...), with the live patch saved next to it. A missing
        reference is recorded from the live screen (check it in once it looks right)."""
        self.park_pointer()
        time.sleep(0.3)
        live = self.shot(work / "before-click.png").patch(x, y)
        if not ref.exists():
            save_patch(live, ref)
        want = load_patch(ref)
        d = live.diff(want)
        if d > tol:
            save_patch(live, work / f"{ref.stem}-live.png")
            raise AssertionError(f"{ref.name} at {x},{y} looks different (diff {d:.1f} > {tol}); live patch: {work / (ref.stem + '-live.png')}")

    def click_checked(self, x: int, y: int, ref: Path, work: Path, tol: float = 12) -> None:
        """Click (x, y) only if the patch there still looks like `ref` (check_patch): if the
        UI moved, fail instead of clicking blind."""
        self.check_patch(x, y, ref, work, tol)
        self.click(x, y)

    def park_pointer(self) -> None:
        """Move the pointer to the bottom-right corner, out of every patch."""
        self.qmp("input-send-event", events=[{"type": "abs", "data": {"axis": "x", "value": 32767}}, {"type": "abs", "data": {"axis": "y", "value": 32767}}])


class Vm(Qmp):
    def __init__(self, name: str, ip: str):
        self.name, self.ip = name, ip

    # ------------------------------------------------------------ shell
    def sh(self, cmd: str, timeout: int = 30, check: bool = True) -> subprocess.CompletedProcess:
        """Run `cmd` in the VM user's sway session. stdin is closed and output is
        captured, so background programs (wl-copy) can never hold the call open."""
        r = subprocess.run(
            ["ssh", "-o", "BatchMode=yes", "-o", "ConnectTimeout=5", f"olaf@{self.ip}", SWAYENV + cmd],
            stdin=subprocess.DEVNULL, capture_output=True, text=True, timeout=timeout,
        )
        if check and r.returncode != 0:
            raise AssertionError(f"in VM: {cmd!r} -> {r.returncode}\n{r.stdout}\n{r.stderr}")
        return r

    def out(self, cmd: str, **kw) -> str:
        return self.sh(cmd, **kw).stdout.strip()

    # ------------------------------------------------------------ QMP input (Qmp)
    def screen_size(self) -> tuple[int, int]:
        o = json.loads(self.out("swaymsg -t get_outputs -r"))
        f = next(x for x in o if x.get("active"))
        return f["rect"]["width"], f["rect"]["height"]

    # ------------------------------------------------------------ screenshots
    def locked(self) -> bool:
        """The lock screen is up (then every screenshot is just the lock colour)."""
        return self.sh("pgrep -x swaylock >/dev/null", check=False).returncode == 0

    def unlock(self, timeout: float = 15) -> None:
        """Get past the lock screen of a test VM: type its test password over QMP (as
        a person at the keyboard would) and wait for swaylock to go. Test VMs only."""
        if not self.locked():
            return
        password = os.environ.get("OLAF_VM_PASSWORD", "olaf")
        for _ in range(3):
            self.key("shift")          # wakes a blanked screen
            time.sleep(0.5)
            self.key("ctrl", "u")      # swaylock: clear anything half typed
            self.type(password)
            self.key("ret")
            end = time.time() + timeout / 3
            while time.time() < end:
                if not self.locked():
                    return
                time.sleep(0.5)
        raise RuntimeError(f"{self.name}: still locked after typing the test password")

    def keep_awake(self, on: bool = True) -> None:
        """While on: a small window of our own on workspace 10 holds sway's idle
        inhibitor, so the idle lock never starts during a long run. It never touches a
        lock that is already up."""
        if on:
            if "olafawake" not in self.out("swaymsg -t get_tree"):
                cur = self.out("swaymsg -t get_workspaces -r | python3 -c 'import json,sys;print(next(w[\"name\"] for w in json.load(sys.stdin) if w[\"focused\"]))'")
                self.sh("swaymsg -q 'workspace number 10; exec foot -a olafawake sleep 7200'")
                for _ in range(50):
                    if "olafawake" in self.out("swaymsg -t get_tree"):
                        break
                    time.sleep(0.2)
                self.sh(f"swaymsg -q '[app_id=olafawake] inhibit_idle open'; swaymsg -q workspace {cur}", check=False)
        else:
            self.sh("swaymsg -q '[app_id=olafawake] kill'", check=False)

    def shot(self, dest: Path, physical: bool = False) -> "Screenshot":
        """The screen as a PNG. Logical pixels (like click coordinates) by default; with
        physical=True the real device pixels, for checking edges at 125 / 150 %.
        Unlocks the test VM first if its lock screen is up (it would only capture the lock)."""
        if self.locked():
            self.unlock()
        self.sh(f"grim {'' if physical else '-s 1 '}-t png /tmp/olaftest.png")
        subprocess.run(["scp", "-q", "-o", "BatchMode=yes", f"olaf@{self.ip}:/tmp/olaftest.png", str(dest)], check=True, timeout=30)
        return Screenshot.load(dest)


