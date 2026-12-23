#!/usr/bin/env python3
"""All promotional screenshots and videos, driven through the olaftest module (installed
for this user with a .pth file pointing at tests/). Test VM at 1920x1200, scale 1.5,
real pixels.

Pictures: plan/proposals/branding/art/shots-1920/<theme>/
  desktop, <panel>, settings, rice, layout-<id>   for every theme
Videos:   plan/proposals/branding/art/videos/fib-<theme>.mp4
  the Fibonacci layout filling up, a different command typed into each window
  (its last frame is also shots-1920/<theme>/fib.png)

usage: python3 promo.py [--no-shots] [--no-videos] [theme ...]
"""
import base64
import subprocess
import sys
import time
from pathlib import Path

import olaftest as o
from olaftest.screen import Screenshot
from olaftest.video import Recorder
from olaftest.vm import SWAYENV

THEMES = ["dark", "light", "retro", "teton", "nidaros", "waterton", "geiranger"]
PANELS = ["launcher", "control", "clipboard", "overview", "themes", "keys", "layout", "sound", "wifi"]
WS = 9
FONT = 9
SRC = "/usr/share/olaf/src/crates/bar/src/main.rs"
FIELDS = "Title:Separator:OS:Kernel:Uptime:Packages:Shell:Display:WM:Terminal:CPU:GPU:Memory:Break:Colors"
NOWRAP = "/tmp/olafnowrap; "   # prints ESC[?7l: long lines are cut at the window edge, never wrapped
FETCH = NOWRAP + f"fastfetch -s {FIELDS}; exec sleep 3600"
SMALL = NOWRAP + f"fastfetch --logo small -s {FIELDS}; exec sleep 3600"
HTOP = "exec htop"
TOP = "exec top"
VIM = f"exec vim -R -c 'syntax on' -c 'set number nowrap' +1330 {SRC}"
LIST = NOWRAP + "ls -C --color=always /usr/share/olaf/src/crates/*/src; exec sleep 3600"
RICE = [FETCH, HTOP, VIM]
LAYOUTS = {   # id: terminals, the first is the main window
    "tile": [FETCH, HTOP, VIM],
    "bstack": [VIM, HTOP, SMALL],
    "dwindle": [FETCH, VIM, HTOP, LIST],
    "centered": [VIM, SMALL, HTOP, LIST, TOP],
    "middle": [FETCH, SMALL, HTOP, LIST],
    "grid": [SMALL, HTOP, VIM, LIST],
    "columns": [SMALL, HTOP, VIM],
    "rows": [HTOP, LIST, SMALL],
    "monocle": [FETCH, HTOP, VIM],
    "stacked": [VIM, HTOP, FETCH],
    "float": [SMALL, HTOP, VIM],
}
GATE = "until test -e /tmp/olafgo; do sleep 0.1; done; "   # programs start once the layout is final
FLOAT = [(40, 70, 560, 380), (650, 110, 590, 330), (300, 420, 640, 340)]

args = sys.argv[1:]
do_shots, do_videos = "--no-shots" not in args, "--no-videos" not in args
themes = [a for a in args if not a.startswith("--")] or THEMES
only = next((a.split("=", 1)[1].split(",") for a in args if a.startswith("--only=")), None)


def want(scene: str) -> bool:
    return only is None or scene in only
art = o.ROOT / "plan/proposals/branding/art"
base, vids = art / "shots-1920", art / "videos"
ip = o.vm_ip()
if not ip:
    sys.exit(f"promo: test VM {o.VM} is not running")
vm = o.Vm(o.VM, ip)
vm.unlock()


def q(cmd: str) -> str:
    return cmd.replace("'", "'\\''")


def focused_app() -> str:
    return vm.out("swaymsg -t get_tree -r | python3 -c 'import json,sys\n"
                  "def f(n):\n"
                  "    if n.get(\"focused\"): return n.get(\"app_id\") or \"\"\n"
                  "    for c in n.get(\"nodes\", []) + n.get(\"floating_nodes\", []):\n"
                  "        r = f(c)\n"
                  "        if r is not None: return r\n"
                  "print(f(json.load(sys.stdin)) or \"\")'").strip()


def close_panels() -> None:
    vm.key("esc")
    time.sleep(0.6)


def clean() -> None:
    vm.sh("rm -f /tmp/olafgo; swaymsg -q '[app_id=\"^olafbrand\"] kill'; swaymsg -q '[app_id=olafsettings] kill'", check=False)
    close_panels()


def theme(name: str) -> None:
    vm.sh(f"olafctl theme set {name}")
    time.sleep(3.0)   # theme + wallpaper + the bar's wallpaper check (every 2 s)


def set_layout(layout: str, cmds: list[str]) -> None:
    vm.sh(f"olafctl layout set {layout}", check=False)
    if layout == "float":
        for k, (x, y, w, h) in enumerate(FLOAT[:len(cmds)]):
            vm.sh(f"swaymsg -q '[app_id=olafbrand{k}] resize set {w} {h}, move position {x} {y}'", check=False)
    vm.sh("swaymsg -q '[app_id=olafbrand0] focus'", check=False)


def terminals(layout: str, cmds: list[str]) -> str:
    """Fill workspace WS with `cmds` in `layout`; '' when right, else what is wrong."""
    vm.sh(f"swaymsg -q workspace number {WS}")
    vm.sh(f"olafctl layout set {layout}", check=False)
    time.sleep(0.5)
    for k in reversed(range(len(cmds))):   # the newest window becomes the main one
        vm.sh(f"swaymsg -q 'workspace number {WS}; exec foot -c /tmp/olafbrand.ini -a olafbrand{k} sh -c \"{q(GATE + cmds[k])}\"'")
        o.wait_for(lambda: f"olafbrand{k}\"" in vm.out("swaymsg -t get_tree"), 10)
        time.sleep(0.5)
    set_layout(layout, cmds)
    time.sleep(1.2)
    vm.sh("touch /tmp/olafgo")   # every window has its final size: the programs print now
    time.sleep(2.5)
    now = vm.out("olafctl layout get").strip()
    if now != layout:
        return f"layout is {now!r}"
    if focused_app() != "olafbrand0":
        return f"focused window is {focused_app()!r}"
    return ""


def filled(layout: str, cmds: list[str]) -> bool:
    for _ in range(3):
        clean()
        why = terminals(layout, cmds)
        if not why:
            return True
        print(f"promo: {layout}: {why}, again", flush=True)
    return False


def differs(a: Path, b: Path) -> float:
    """Per cent of sampled pixels that changed clearly: a small dark panel on a dark
    wallpaper still counts (an average over the whole screen would hide it)."""
    x, y = Screenshot.load(a), Screenshot.load(b)
    changed = n = 0
    for j in range(0, min(x.h, y.h), 20):
        for i in range(0, min(x.w, y.w), 20):
            p, r = x.pixel(i, j), y.pixel(i, j)
            changed += sum(abs(p[c] - r[c]) for c in range(3)) > 30
            n += 1
    return 100 * changed / max(n, 1)


def snap(dest: Path) -> None:
    vm.park_pointer()
    time.sleep(0.4)   # the pointer hides 100 ms after it last moved
    vm.shot(dest, physical=True)


class Slides(Recorder):
    """A video of chosen moments only: frames come from grim over ssh (never virsh
    screenshot, which can hang libvirt), each held as long as asked."""

    def _run(self) -> None:
        pass

    def _grab(self) -> bytes | None:
        if vm.locked():
            vm.unlock()
        vm.park_pointer()
        time.sleep(0.4)
        r = subprocess.run(["ssh", "-o", "BatchMode=yes", f"olaf@{ip}", SWAYENV + "grim -t ppm -"],
                           stdin=subprocess.DEVNULL, capture_output=True, timeout=60)
        return r.stdout if r.returncode == 0 and r.stdout.startswith(b"P6") else None

    def frame(self, hold: float) -> None:
        data = self._grab()
        if data:
            self.add(data, hold=hold)


def shots(made: int, failed: list[str]) -> int:
    for t in themes:
        out = base / t
        out.mkdir(parents=True, exist_ok=True)
        clean()
        theme(t)
        vm.sh(f"swaymsg -q workspace number {WS}")
        snap(out / "desktop.png")
        made += 1
        for panel in [x for x in PANELS if want(x)]:
            dest = out / f"{panel}.png"
            for _ in range(3):
                clean()
                vm.sh(f"olafctl open {panel}")
                time.sleep(1.8)
                snap(dest)
                if differs(out / "desktop.png", dest) > 1.5:
                    break
            else:
                failed.append(f"{t}/{panel}")
            made += 1
        clean()
        if want("settings"):
            settings_shot(out)
            made += 1
        for shot, lay, cmds in [("rice", "tile", RICE)] + [(f"layout-{k}", k, v) for k, v in LAYOUTS.items()]:
            if not want(shot):
                continue
            if not filled(lay, cmds):
                failed.append(f"{t}/{shot}")
                continue
            snap(out / f"{shot}.png")
            made += 1
        print(f"promo: {t} done ({made} pictures so far)", flush=True)
    return made


def settings_shot(out: Path) -> None:
        vm.sh(f"swaymsg -q workspace number {WS}; olafctl layout set tile", check=False)   # not the last theme's float
        vm.sh(f"swaymsg -q 'workspace number {WS}; exec olafsettings --page appearance'")
        o.wait_for(lambda: "olafsettings" in vm.out("swaymsg -t get_tree"), 10)
        time.sleep(2.2)
        snap(out / "settings.png")


TYPED = [   # biggest window first; typed key by key, as a person would
    "fastfetch",
    "htop",
    "ip -c -br a",
    "uptime -p",
    "cal",
]


def wait_window(app: str) -> None:
    o.wait_for(lambda: f'"{app}"' in vm.out("swaymsg -t get_tree"), 10)


def fib(t: str, failed: list[str]) -> None:
    """Theme t, Fibonacci (dwindle) layout: open the terminals one by one and type a
    different command into each; a video of it, and the finished desktop as fib.png."""
    clean()
    theme(t)
    vm.sh(f"swaymsg -q workspace number {WS}")
    vm.sh("olafctl layout set dwindle", check=False)
    time.sleep(0.6)
    rec = Slides(vm, vids / f"fib-{t}.mp4").start()
    rec.frame(1.2)
    # all windows first (foot re-wraps text when a window shrinks); the newest gets the
    # big slot, so open them last to first
    for k in reversed(range(len(TYPED))):
        app = f"olafbrand{k}"
        vm.sh(f"swaymsg -q 'workspace number {WS}; exec foot -c /tmp/olafbrand.ini -a {app} sh -c \"/tmp/olafnowrap; exec bash\"'")
        wait_window(app)
        time.sleep(0.9)
        rec.frame(0.6)
    for k, cmd in enumerate(TYPED):
        vm.sh(f"swaymsg -q '[app_id=olafbrand{k}] focus'", check=False)
        time.sleep(0.5)
        vm.type(cmd)
        rec.frame(0.6)
        vm.key("ret")
        time.sleep(1.6)
        rec.frame(1.0)
    vm.sh("swaymsg -q '[app_id=olafbrand0] focus'", check=False)
    time.sleep(1.2)
    if vm.out("olafctl layout get").strip() != "dwindle":
        failed.append(f"{t}/fib (layout)")
    rec.frame(2.5)
    print(f"promo: {rec.stop()}", flush=True)
    snap(base / t / "fib.png")


# ------------------------------------------------------------------ setup / restore
outs = vm.out("swaymsg -t get_outputs -r | python3 -c 'import json,sys;o=json.load(sys.stdin)[0];m=o[\"current_mode\"];print(o[\"name\"],m[\"width\"],m[\"height\"],o[\"scale\"])'").split()
name, before = outs[0], outs[1:]
if before[:2] == ["1920", "1200"]:
    before = ["1024", "768", "1.0"]
ws0 = vm.out("swaymsg -t get_workspaces -r | python3 -c 'import json,sys;print(next(w[\"num\"] for w in json.load(sys.stdin) if w[\"focused\"]))'")
theme0 = vm.out("olafctl theme get").strip() or "dark"
vm.sh(f"swaymsg -q workspace number {WS}")
layout0 = vm.out("olafctl layout get").strip()

# the wallpapers the VM's (older) image does not ship yet: a user copy wins (see assets.rs)
vm.sh("mkdir -p ~/.local/share/backgrounds/olaf")
for w in ("nidaros", "geiranger"):
    for suffix in (".jpg", ".thumb.jpg"):
        subprocess.run(["scp", "-q", "-o", "BatchMode=yes", str(o.DE_DIR / f"files/usr/share/backgrounds/olaf/{w}{suffix}"), f"olaf@{ip}:.local/share/backgrounds/olaf/{w}{suffix}"], check=True)
# terminals: the desktop's own foot settings with a smaller font; the no-wrap helper
vm.sh(f"printf '[main]\\ninclude=~/.config/foot/foot.ini\\n[main]\\nfont=JetBrains Mono:size={FONT}, DejaVu Sans Mono:size={FONT}\\n' > /tmp/olafbrand.ini")
helper = chr(35).encode() + b"!/bin/sh\nprintf '\\033[?7l'\n"
vm.sh(f"echo {base64.b64encode(helper).decode()} | base64 -d > /tmp/olafnowrap && chmod +x /tmp/olafnowrap")
# something in the clipboard history (text, a command, a picture)
for t in ("sudo bootc upgrade && systemctl reboot", "https://docs.fedoraproject.org/en-US/bootc/", "I am the vine; you are the branches. John 15:5"):
    vm.sh(f"printf %s '{q(t)}' | wl-copy >/dev/null 2>&1; sleep 0.6")
vm.sh("wl-copy -t image/jpeg < /usr/share/backgrounds/olaf/waterton.thumb.jpg >/dev/null 2>&1; sleep 0.6")
vm.sh("swaymsg -q seat '*' hide_cursor 100", check=False)
vm.keep_awake()
made, failed = 0, []
try:
    vm.sh(f"swaymsg -q -- output {name} mode --custom 1920x1200; swaymsg -q output {name} scale 1.5")
    time.sleep(2)
    if do_shots:
        made = shots(made, failed)
    if do_videos and want("fib"):
        for t in themes:
            (base / t).mkdir(parents=True, exist_ok=True)
            fib(t, failed)
finally:
    clean()
    vm.keep_awake(False)
    vm.sh("swaymsg -q seat '*' hide_cursor 0; rm -f /tmp/olafbrand.ini /tmp/olafnowrap", check=False)
    vm.sh(f"swaymsg -q workspace number {WS}", check=False)
    if layout0:
        vm.sh(f"olafctl layout set {layout0}", check=False)
    vm.sh(f"olafctl theme set {theme0}", check=False)
    w, h, s = before
    for _ in range(3):
        vm.sh(f"swaymsg -q -- output {name} mode --custom {w}x{h}; swaymsg -q output {name} scale {s}; swaymsg -q workspace number {ws0}", check=False)
        time.sleep(1)
        now = vm.out(f"swaymsg -t get_outputs -r | python3 -c 'import json,sys;o=json.load(sys.stdin)[0];m=o[\"current_mode\"];print(m[\"width\"],m[\"height\"],o[\"scale\"])'").split()
        if now == before:
            break
    else:
        print(f"promo: WARNING: screen is {now}, not back to {before}", file=sys.stderr)
print(f"promo: {made} pictures in {base}, videos in {vids}" + (f"; FAILED: {', '.join(failed)}" if failed else ""))
