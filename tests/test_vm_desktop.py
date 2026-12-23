"""The desktop in the running test VM, driven like a person would: keys and clicks
through QMP, results checked on screenshots with 20x20 px patches.

Runs on workspace 7 (left empty), so only the panels change the picture.
"""
import time
from pathlib import Path

import pytest

import olaftest
from olaftest import widget_bin, widget_version, wait_for

pytestmark = pytest.mark.vm

BAR = 34  # bar height (BAR_H)
REFS = olaftest.REFS  # 20x20 px pictures of click targets


@pytest.fixture(scope="module")
def desk(vm):
    back = vm.out("swaymsg -t get_workspaces -r | python3 -c 'import json,sys;print(next(w[\"name\"] for w in json.load(sys.stdin) if w[\"focused\"]))'")
    vm.sh("swaymsg -q workspace number 7")
    assert vm.out("swaymsg -t get_tree -r | python3 -c 'import json,sys;t=json.load(sys.stdin);ws=[w for o in t[\"nodes\"] for w in o[\"nodes\"] if w[\"name\"]==\"7\"];print(len(ws[0][\"nodes\"])+len(ws[0][\"floating_nodes\"]) if ws else 0)'") == "0", "workspace 7 must be empty"
    yield vm
    vm.sh(f"swaymsg -q workspace {back}", check=False)


def where(vm, panel):
    """A point well inside the panel's card, by where the bar puts it."""
    w, h = vm.screen_size()
    if panel in ("keys", "clipboard", "overview", "confirm"):
        return w // 2, h // 2
    if panel in ("launcher", "layout", "workspaces"):
        return 160, BAR + 110
    return w - 140, BAR + 110  # right-aligned drop-downs


def shot(vm, tmp_path, name):
    vm.park_pointer()
    time.sleep(0.5)
    return vm.shot(tmp_path / f"{name}.png")


def test_olafctl_basics(vm):
    assert vm.out("olafctl --version").startswith("olafctl ")
    assert vm.sh("olafctl open nosuchpanel", check=False).returncode == 2
    assert vm.sh("olafctl layout set nosuchlayout", check=False).returncode == 2
    names = vm.out("olafctl theme list")
    assert vm.out("olafctl theme get") in names
    assert "olafbar" in vm.out("olafbar --help")  # never opens a window


@pytest.mark.parametrize("panel", ["launcher", "layout", "control", "wifi", "sound", "keys", "clipboard", "overview"])
def test_panel_opens_and_closes(desk, closed, tmp_path, panel):
    vm = desk
    x, y = where(vm, panel)
    before = shot(vm, tmp_path, "before").patch(x, y)
    vm.sh(f"olafctl open {panel}")
    time.sleep(0.8)
    opened = shot(vm, tmp_path, "open").patch(x, y)
    assert opened.diff(before) > 6, f"{panel}: nothing changed at {x},{y} (diff {opened.diff(before):.1f})"
    vm.key("esc")
    after = shot(vm, tmp_path, "after").patch(x, y)
    assert after.diff(before) < 3, f"{panel}: still showing after Esc (diff {after.diff(before):.1f})"


def test_click_on_bar_icon_opens_control_center(desk, closed, tmp_path):
    vm = desk
    w, _ = vm.screen_size()
    x, y = where(vm, "control")
    before = shot(vm, tmp_path, "before").patch(x, y)
    # the Control Center button is the right-most icon in the bar
    vm.click_checked(w - 31, BAR // 2 + 9, REFS / f"cc-icon-{w}.png", tmp_path)
    opened = shot(vm, tmp_path, "open").patch(x, y)
    assert opened.diff(before) > 6
    # a click outside the panel closes it (the scrim)
    vm.click(w // 3, vm.screen_size()[1] - 80)
    after = shot(vm, tmp_path, "after").patch(x, y)
    assert after.diff(before) < 3


def ensure_clipwatch(vm):
    if vm.sh("pgrep -f '^wl-paste --watch olafbar'", check=False).returncode != 0:
        vm.sh("setsid -f olafclipwatch </dev/null >/dev/null 2>&1")
        time.sleep(0.5)


def test_clipboard_search_and_copy_back(desk, closed):
    vm = desk
    ensure_clipwatch(vm)
    vm.sh("printf 'olaf zebra entry' | wl-copy >/dev/null 2>&1; sleep 0.5; printf 'olaf other entry' | wl-copy >/dev/null 2>&1; sleep 0.5")
    assert wait_for(lambda: "zebra" in vm.out("olafctl clipboard list"))
    vm.sh("olafctl open clipboard")
    time.sleep(0.6)
    vm.type("zebra")
    vm.key("ret")
    assert wait_for(lambda: vm.out("timeout 3 wl-paste", check=False) == "olaf zebra entry")
    # copied again: it moved to the top, no second entry
    lines = vm.out("olafctl clipboard list").splitlines()
    assert "zebra" in lines[0] or any("📌" in l for l in lines[:1])
    assert sum("zebra" in l for l in lines) == 1


def test_clipboard_ctrl_p_pins(desk, closed):
    vm = desk
    ensure_clipwatch(vm)
    vm.sh("printf 'olaf pin me' | wl-copy >/dev/null 2>&1; sleep 0.6")
    vm.sh("olafctl open clipboard")
    time.sleep(0.6)
    vm.type("pin me")
    vm.key("ctrl", "p")
    assert wait_for(lambda: any("📌" in l and "pin me" in l for l in vm.out("olafctl clipboard list").splitlines()))
    vm.key("ctrl", "p")
    assert wait_for(lambda: not any("📌" in l and "pin me" in l for l in vm.out("olafctl clipboard list").splitlines()))


def test_power_card_cancel(desk, closed, tmp_path):
    vm = desk
    # an open window means no countdown: the card waits for an answer
    vm.sh("setsid -f foot -a olafcheck sleep 120 </dev/null >/dev/null 2>&1")
    try:
        assert wait_for(lambda: "olafcheck" in vm.out("swaymsg -t get_tree"))
        x, y = where(vm, "confirm")
        before = shot(vm, tmp_path, "before").patch(x, y)
        vm.sh("olafctl poweroff")
        time.sleep(1.0)
        card = shot(vm, tmp_path, "card").patch(x, y)
        assert card.diff(before) > 6, "the power card did not show"
        vm.key("esc")
        time.sleep(0.5)
        # Esc is Cancel: nothing was closed, the system keeps running
        assert vm.sh("systemctl is-system-running", check=False).stdout.strip() in ("running", "degraded")
        assert "olafcheck" in vm.out("swaymsg -t get_tree")
        assert shot(vm, tmp_path, "after").patch(x, y).diff(before) < 3
    finally:
        vm.sh("swaymsg -q '[app_id=olafcheck] kill'", check=False)


def test_vm_runs_what_was_built(vm):
    """vm-push put this PC's build into the VM: same bytes, same version."""
    import hashlib
    for name in ("olafbar", "olafsettings", "olafctl"):
        local = widget_bin(name)
        if not local:
            pytest.skip("make widget first")
        there = vm.out(f"sha256sum ~/.local/bin/{name}").split()[0]
        assert there == hashlib.sha256(local.read_bytes()).hexdigest(), f"{name} in the VM is not the one in build/widget (make vm-push)"
        assert vm.out(f"{name} --version") == f"{name} {widget_version()}"
