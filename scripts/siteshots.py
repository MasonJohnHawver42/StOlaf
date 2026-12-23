#!/usr/bin/env python3
"""Screenshots of the desktop for the website, from the running test VM.

Sets the VM's screen to the laptop's 1920x1200 (scale 1.25), opens a terminal and
Settings, captures the desktop and the main panels into tests/screenshots/<tag>/,
then puts the screen and windows back.

usage: PYTHONPATH=tests scripts/siteshots.py [tag]     (default tag: <version>dev)
"""
import sys
import time
from pathlib import Path

import olaftest as o

tag = sys.argv[1] if len(sys.argv) > 1 else f"{o.paths.version()}dev"
out = o.ROOT / "tests/screenshots" / tag
out.mkdir(parents=True, exist_ok=True)
ip = o.vm_ip()
if not ip:
    sys.exit(f"siteshots: test VM {o.VM} is not running")
vm = o.Vm(o.VM, ip)

out_name = vm.out("swaymsg -t get_outputs -r | python3 -c 'import json,sys;print(json.load(sys.stdin)[0][\"name\"])'")
before = vm.out(f"swaymsg -t get_outputs -r | python3 -c 'import json,sys;o=json.load(sys.stdin)[0];m=o[\"current_mode\"];print(m[\"width\"],m[\"height\"],o[\"scale\"])'").split()
if before[:2] == ["1920", "1200"] and before[2] == "1.25":
    before = ["1024", "768", "1.0"]  # left over from an interrupted run: the test VM's normal size
ws = vm.out("swaymsg -t get_workspaces -r | python3 -c 'import json,sys;print(next(w[\"num\"] for w in json.load(sys.stdin) if w[\"focused\"]))'")
if vm.locked():
    sys.exit(f"{Path(__file__).name}: the VM's screen is locked; unlock it by hand first")
vm.keep_awake()
try:
    vm.sh(f"swaymsg -q -- output {out_name} mode --custom 1920x1200; swaymsg -q output {out_name} scale 1.25")
    time.sleep(2)
    vm.key("esc")
    vm.sh("swaymsg -q workspace number 2")
    vm.sh("setsid -f foot -a olafshotterm sh -c 'fastfetch 2>/dev/null || uname -a; exec sleep 600' </dev/null >/dev/null 2>&1")
    time.sleep(0.8)
    vm.sh("setsid -f olafsettings --page appearance </dev/null >/dev/null 2>&1")
    time.sleep(2.5)
    vm.park_pointer()
    vm.shot(out / "desktop.png")
    vm.sh("swaymsg -q '[app_id=olafshotterm] kill'", check=False)
    time.sleep(0.8)
    vm.shot(out / "settings-appearance.png")
    vm.sh("swaymsg -q '[app_id=olafsettings] kill'", check=False)
    # panels over an empty workspace, so the real landscape shows behind the glass
    vm.sh("swaymsg -q workspace number 7")
    time.sleep(0.6)
    for panel in ["clipboard", "control", "overview", "themes", "keys", "layout", "wifi", "sound"]:
        vm.sh(f"olafctl open {panel}")
        time.sleep(1.3)
        vm.park_pointer()
        time.sleep(0.3)
        vm.shot(out / f"{panel}.png")
        vm.key("esc")
        time.sleep(0.4)
finally:
    vm.keep_awake(False)
    vm.sh("swaymsg -q '[app_id=olafsettings] kill'; swaymsg -q '[app_id=olafshotterm] kill'", check=False)
    w, h, scale = before
    for _ in range(3):
        vm.sh(f"swaymsg -q -- output {out_name} mode --custom {w}x{h}; swaymsg -q output {out_name} scale {scale}; swaymsg -q workspace number {ws}", check=False)
        time.sleep(1)
        now = vm.out(f"swaymsg -t get_outputs -r | python3 -c 'import json,sys;o=json.load(sys.stdin)[0];m=o[\"current_mode\"];print(m[\"width\"],m[\"height\"],o[\"scale\"])'").split()
        if now == before:
            break
    else:
        print(f"siteshots: WARNING: screen is {now}, not back to {before}", file=sys.stderr)
print(f"siteshots: {len(list(out.glob('*.png')))} pictures in {out.relative_to(o.ROOT)}")
