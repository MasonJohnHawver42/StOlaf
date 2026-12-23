"""The olaf desktop used like a person uses it: mouse clicks and keys only (QMP), on the
system that test_artifacts.py::test_usb_install_by_clicking just installed and logged in
to (VM olafcitrissurferclick, 1024x768). No ssh and nothing installed in the VM: the
screen is read with `virsh screenshot`. Every click target and every result is checked
against a checked-in reference picture (assets/refs/desktop/); a screenshot of each
step goes to tests/screenshots/<tag>/clicks/.

Runs with the install tests (marker `install`, make check-install), after the install;
skipped when that VM isn't up and logged in. Each test starts and ends on the plain
desktop of workspace 1. Re-record the references with OLAF_RECORD_REFS=1 (then look at
every new picture before checking it in). OLAF_VIDEO=1 records the run as
build/videos/desktop-clicks-<tag>.mp4.
"""
import os
import shutil
import subprocess
import time

import pytest

from olaftest import ROOT, tag
from olaftest import installer as ui
from olaftest.installer import View, save_png
from olaftest.paths import REFS
from olaftest.video import Recorder
from test_artifacts import CLICK_VM

pytestmark = pytest.mark.install

R = REFS / "desktop"
DESKTOP = View("desktop", 16, 12, 190, 28, R)          # bar's left end: search, layout, workspace 1 current
WORKSPACE_2 = View("workspace-2", 94, 14, 44, 24, R)   # workspace bubbles 1 and 2: 2 is the current one
BAR_Y = 26
# Desktop screens render the same every time (a reference matches its own screen with diff
# 0.0), while some wrong screens come close: "Sound" vs "Power" titles 7.0, the terminal's
# dark area vs the Settings window 3.8. So the limit is far below the installer's 10.
TOL = 2

# bar icon -> (x on the bar, the panel it opens, recognised by its header)
PANELS = {
    "launcher": (30, View("panel-launcher", 64, 62, 150, 30, R)),     # "Search apps, settings, ..." (after the text cursor)
    "layout": (68, View("panel-layout", 18, 62, 200, 30, R)),         # "Layout  Workspace 1"
    "themes": (857, View("panel-themes", 18, 282, 200, 30, R)),       # "Appearance" strip
    "keys": (891, View("panel-keys", 110, 64, 250, 36, R)),           # "Keyboard shortcuts"
    "network": (925, View("panel-network", 702, 62, 180, 40, R)),     # "Wi-Fi" / Ethernet
    "sound": (959, View("panel-sound", 702, 62, 180, 30, R)),         # "Sound"
    "control": (993, View("panel-control", 682, 62, 200, 40, R)),     # control center tiles
}

SETTINGS = View("settings", 20, 70, 100, 24, R)                       # the window's "Settings" title
# Settings sidebar: page -> y of its row (x = 90)
SETTINGS_PAGES = {"layouts": 116, "wifi": 150, "bluetooth": 186, "sound": 222, "power": 258,
                  "display": 294, "appearance": 330, "guide": 366}
TERMINAL = View("terminal", 600, 420, 200, 100, R)                    # an empty stretch of a new foot window


@pytest.fixture(scope="module")
def desk(tmp_path_factory):
    if not shutil.which("virsh"):
        pytest.skip("virsh not installed")
    state = subprocess.run(["virsh", "-c", ui.URI, "domstate", CLICK_VM], capture_output=True, text=True)
    if state.stdout.strip() != "running":
        pytest.skip(f"{CLICK_VM} is not running (test_usb_install_by_clicking leaves it logged in)")
    c = ui.Console(CLICK_VM, tmp_path_factory.mktemp("desk"))
    ok, _, _ = c.looks_like(DESKTOP, TOL) if DESKTOP.ref.exists() else (True, 0, None)
    if not ok:
        c.key("esc")
        c.key("meta_l", "1")
        time.sleep(1)
        if not c.looks_like(DESKTOP, TOL)[0]:
            pytest.skip(f"{CLICK_VM} is not on the logged-in desktop")
    rec = Recorder(c, ROOT / "build/videos" / f"desktop-clicks-{tag()}.mp4").start() if os.environ.get("OLAF_VIDEO") == "1" else None
    yield c
    if rec is not None:
        print("video:", rec.stop())


@pytest.fixture
def home(desk):
    """Start and end on workspace 1 with nothing open."""
    desk.key("esc")
    desk.wait(DESKTOP, timeout=15, tol=TOL)
    yield desk
    desk.key("esc")
    desk.key("meta_l", "1")


def keep(c, name: str) -> None:
    """Save the screen as tests/screenshots/<tag>/clicks/<name>.png."""
    c.park_pointer()
    time.sleep(0.4)
    save_png(c.shot(), ROOT / "tests/screenshots" / tag() / "clicks" / f"{name}.png")


@pytest.mark.parametrize("panel", list(PANELS))
def test_bar_icon_opens_its_panel(home, panel):
    """Click a bar icon: its panel opens; Esc closes it again."""
    x, view = PANELS[panel]
    home.click_on(DESKTOP, f"icon-{panel}", x, BAR_Y)
    home.wait(view, timeout=10, tol=TOL)
    keep(home, f"panel-{panel}")
    home.key("esc")
    home.wait(DESKTOP, timeout=10, tol=TOL)


@pytest.mark.parametrize("page", list(SETTINGS_PAGES))
def test_settings_tab_by_mouse(home, page):
    """Super+, opens Settings; clicking a sidebar row shows that page."""
    home.key("meta_l", "comma")
    home.wait(SETTINGS, timeout=20, tol=TOL)
    home.click_on(SETTINGS, f"tab-{page}", 90, SETTINGS_PAGES[page])
    home.wait(View(f"settings-{page}", 258, 76, 250, 30, R), timeout=10, tol=TOL)  # the page's title
    keep(home, f"settings-{page}")
    home.key("meta_l", "q")                                               # Super+Q closes the window
    home.wait(DESKTOP, timeout=10, tol=TOL)


def test_super_enter_opens_a_terminal(home):
    home.key("meta_l", "ret")
    home.wait(TERMINAL, timeout=15, tol=TOL)
    keep(home, "terminal")
    home.key("meta_l", "q")
    home.wait(DESKTOP, timeout=10, tol=TOL)


def test_super_d_opens_the_launcher(home):
    home.key("meta_l", "d")
    home.wait(PANELS["launcher"][1], timeout=10, tol=TOL)
    keep(home, "launcher-by-key")
    home.key("esc")
    home.wait(DESKTOP, timeout=10, tol=TOL)


def test_super_number_switches_workspace(home):
    home.key("meta_l", "2")
    home.wait(WORKSPACE_2, timeout=10, tol=TOL)
    keep(home, "workspace-2")
    home.key("meta_l", "1")
    home.wait(DESKTOP, timeout=10, tol=TOL)
