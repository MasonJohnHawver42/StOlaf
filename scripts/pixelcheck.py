#!/usr/bin/env python3
"""Pixel check at the laptop's screen (1920x1200) at 100 % and 150 %: two terminals
(one focused) and the Control Center, captured in real device pixels, then zoomed clips
of the corners and edges into tests/screenshots/pixels/<scale>/ with measurements.

usage: PYTHONPATH=tests scripts/pixelcheck.py [scale ...]     (default: 1.0 1.5)
"""
import json
import sys
from pathlib import Path
import time

import olaftest as o
from olaftest import pixels as px

scales = [float(s) for s in sys.argv[1:]] or [1.0, 1.5]
ip = o.vm_ip()
if not ip:
    sys.exit(f"pixelcheck: test VM {o.VM} is not running")
vm = o.Vm(o.VM, ip)
outs = json.loads(vm.out("swaymsg -t get_outputs -r"))
name = outs[0]["name"]
before = (outs[0]["current_mode"]["width"], outs[0]["current_mode"]["height"], outs[0]["scale"])
ws = vm.out("swaymsg -t get_workspaces -r | python3 -c 'import json,sys;print(next(w[\"num\"] for w in json.load(sys.stdin) if w[\"focused\"]))'")
if before[:2] == (1920, 1200):
    before = (1024, 768, 1.0)
rp = o.ROOT / "tests/screenshots/pixels/report.json"
report = json.loads(rp.read_text()) if rp.exists() else {}   # other scales' results stay
if vm.locked():
    sys.exit(f"{Path(__file__).name}: the VM's screen is locked; unlock it by hand first")
vm.keep_awake()
try:
    for scale in scales:
        out = o.ROOT / "tests/screenshots/pixels" / f"{int(scale * 100)}"
        out.mkdir(parents=True, exist_ok=True)
        vm.sh(f"swaymsg -q -- output {name} mode --custom 1920x1200; swaymsg -q output {name} scale {scale}")
        time.sleep(2)
        vm.key("esc")
        vm.sh("swaymsg -q workspace number 8")
        for k in (1, 2):
            # started by sway itself, so the window lands on workspace 8 whatever has focus
            vm.sh(f"swaymsg -q 'workspace number 8; exec foot -a olafpixel{k} sh -c \"echo olaf pixel check {k}; exec sleep 600\"'")
            o.wait_for(lambda: f"olafpixel{k}" in vm.out("swaymsg -t get_tree"), 10)
            time.sleep(0.5)
        vm.park_pointer()
        time.sleep(0.8)
        full = vm.shot(out / "windows.png", physical=True)
        vm.sh("olafctl open control")
        time.sleep(1.3)
        vm.park_pointer()
        time.sleep(0.4)
        panel = vm.shot(out / "panel.png", physical=True)
        vm.key("esc")
        tree = json.loads(vm.out("swaymsg -t get_tree -r"))
        wins = []

        def walk(n):
            if n.get("app_id", "") and str(n.get("app_id")).startswith("olafpixel"):
                wins.append((n["app_id"], n["focused"], n["rect"]))
            for c in n.get("nodes", []) + n.get("floating_nodes", []):
                walk(c)

        walk(tree)
        report[str(scale)] = {"windows": wins, "size": (full.w, full.h)}
        vm.sh("swaymsg -q '[app_id=\"^olafpixel\"] kill'", check=False)
        time.sleep(0.6)
        print(f"pixelcheck {int(scale * 100)} %: {full.w}x{full.h}, windows {[(a, f, (r['x'], r['y'], r['width'], r['height'])) for a, f, r in wins]}")
finally:
    vm.keep_awake(False)
    vm.sh("swaymsg -q '[app_id=\"^olafpixel\"] kill'", check=False)
    w, h, s = before
    vm.sh(f"swaymsg -q -- output {name} mode --custom {w}x{h}; swaymsg -q output {name} scale {s}; swaymsg -q workspace number {ws}", check=False)
rp.write_text(json.dumps(report, indent=1))
