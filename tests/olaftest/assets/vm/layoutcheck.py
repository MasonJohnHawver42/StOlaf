#!/usr/bin/python3
"""Layout checks, run INSIDE the VM's sway session (sway IPC only).

For each layout and window count, on the empty workspace 9:
  - new:   the window opened last takes the main slot (OLAF_NEW_WINDOW=master)
  - zoom:  after Super+Shift+Enter on the smallest window, it has the biggest area
  - ratio: with 2 windows, the master in tile / dwindle has ~55 % of the area
Prints one JSON line per case and exits 1 if any case fails.

usage: layoutcheck.py [layout ...]     (default: tile bstack dwindle centered middle grid)
"""
import json
import subprocess
import sys
import time

import i3ipc

APP = "olafcheck"
WS = "9"
COUNTS = (2, 3, 6, 7)
# layouts where a "main slot" exists (columns / rows / grid-of-equals have none, except
# that grid's first cell must be at least as big as any other)
MASTER = {"tile", "bstack", "dwindle", "centered", "middle", "grid"}

i3 = i3ipc.Connection()


def wins():
    ws = next((w for w in i3.get_tree().workspaces() if w.name == WS), None)
    return [] if ws is None else [c for c in ws.leaves() if c.app_id == APP]


def area(c):
    return c.rect.width * c.rect.height


def wait(pred, t=8.0):
    end = time.monotonic() + t
    while time.monotonic() < end:
        if pred():
            return True
        time.sleep(0.1)
    return False


def settle():
    """Wait until the geometry stops changing (the daemon's rebuild is done)."""
    last, same = None, 0
    for _ in range(60):
        now = sorted((c.id, c.rect.x, c.rect.y, c.rect.width, c.rect.height) for c in wins())
        same = same + 1 if now == last else 0
        if same >= 3:
            return
        last = now
        time.sleep(0.1)


def clear():
    for c in wins():
        i3.command(f"[con_id={c.id}] kill")
    wait(lambda: not wins())


def open_one():
    before = {c.id for c in wins()}
    i3.command(f"exec foot --app-id {APP} sleep 600")
    wait(lambda: len(wins()) == len(before) + 1)
    settle()
    new = [c for c in wins() if c.id not in before]
    return new[0].id if new else None


def biggest(ws_wins, wid, tol=0.97):
    a = {c.id: area(c) for c in ws_wins}
    return wid in a and a[wid] >= max(a.values()) * tol


def main():
    layouts = sys.argv[1:] or ["tile", "bstack", "dwindle", "centered", "middle", "grid"]
    focused = next(w.name for w in i3.get_workspaces() if w.focused)
    i3.command(f"workspace number {WS}")
    if any(c.app_id != APP for c in next(w for w in i3.get_tree().workspaces() if w.name == WS).leaves()):
        print(json.dumps({"error": "workspace 9 has other windows"}))
        return 2
    fails = 0
    try:
        for lay in layouts:
            subprocess.run(["olaflayout", "set", lay], check=True)
            time.sleep(0.3)
            for n in COUNTS:
                clear()
                last = None
                for _ in range(n):
                    last = open_one()
                w = wins()
                res = {"layout": lay, "n": len(w)}
                tot = sum(area(c) for c in w) or 1
                res["new_is_main"] = biggest(w, last) if lay in MASTER else None
                if n == 2 and lay in ("tile", "dwindle"):
                    share = max(area(c) for c in w) / tot
                    res["master_share"] = round(share, 2)
                    res["ratio_ok"] = 0.52 <= share <= 0.6
                # zoom the smallest (last in area) window
                small = min(w, key=area)
                i3.command(f"[con_id={small.id}] focus")
                i3.command("nop")
                i3.send_tick("olaflayout:zoom")
                time.sleep(0.3)
                settle()
                res["zoom_ok"] = biggest(wins(), small.id) if lay in MASTER else None
                # centered / middle with 2 windows: two equal halves, any is "main"
                ok = all(v is not False for k, v in res.items() if k.endswith("_ok") or k == "new_is_main")
                res["pass"] = ok
                fails += 0 if ok else 1
                print(json.dumps(res), flush=True)
    finally:
        clear()
        i3.command(f"workspace {focused}")
    return 1 if fails else 0


if __name__ == "__main__":
    sys.exit(main())
