"""Checks on the repo itself: no VM, a few seconds."""
import re
import subprocess
from pathlib import Path

import pytest

from olaftest import DE_DIR as DE, ROOT, image_scripts

SCRIPTS = image_scripts()


@pytest.mark.parametrize("script", SCRIPTS, ids=lambda p: p.name)
def test_scripts_parse(script):
    first = script.read_text().splitlines()[0]
    if "python" in first:
        # parse only: py_compile would leave a __pycache__ (with this PC's paths) in the image tree
        subprocess.run(["python3", "-I", "-c", "import ast,sys; ast.parse(open(sys.argv[1]).read())", str(script)], check=True)
    else:
        shell = "bash" if "bash" in first else "sh"
        subprocess.run([shell, "-n", str(script)], check=True)


@pytest.mark.parametrize("script", SCRIPTS, ids=lambda p: p.name)
def test_scripts_executable(script):
    assert script.stat().st_mode & 0o111, f"{script.name} is not executable"


def test_names_have_no_dashes():
    # olaf naming: olafbar, olafctl ... (the ISO label is the one exception)
    bad = [p.name for p in SCRIPTS if "-" in p.name]
    assert not bad, bad


def test_sway_binds_point_at_known_panels():
    poke = (DE / "files/usr/bin/olafpoke").read_text()
    known = set(re.search(r"olafpoke <([^>]+)>", poke).group(1).split("|"))
    config = (DE / "files/etc/sway/config").read_text()
    used = set(re.findall(r"^bindsym .*?olafpoke ([a-z-]+)", config, re.M))
    assert used <= known, used - known


def test_super_v_is_the_clipboard():
    config = (DE / "files/etc/sway/config").read_text()
    assert "bindsym $mod+v exec olafpoke clipboard" in config
    assert "splitv" not in config
    assert "exec olafclipwatch" in config


def test_lock_uses_absolute_path():
    config = (DE / "files/etc/sway/config").read_text()
    idle = (DE / "files/usr/bin/olafidle").read_text()
    assert re.search(r"^set \$lock /usr/bin/swaylock", config, re.M)
    assert 'lock="/usr/bin/swaylock' in idle


def test_no_personal_data_in_image_files():
    # the image must not carry a username, host name, keys or the personal wallpaper
    import getpass, socket
    me, host = getpass.getuser(), socket.gethostname()
    hits = []
    for p in (DE / "files").rglob("*"):
        if p.is_file() and p.suffix not in (".png", ".jpg", ".svg"):
            t = p.read_text(errors="ignore")
            if re.search(rf"\b{re.escape(me)}\b", t) or re.search(rf"\b{re.escape(host)}\b", t) or "PRIVATE KEY" in t:
                hits.append(str(p.relative_to(ROOT)))
    assert not hits, hits
    assert not list((DE / "files").rglob("mjh.svg"))
    assert not list((DE / "files").rglob("__pycache__")), "compiled Python caches in the image tree"


def test_man_pages_render():
    for page in (ROOT / "widget/man").glob("*.1"):
        r = subprocess.run(["man", "-l", "-Tutf8", str(page)], capture_output=True, text=True, env={"MANWIDTH": "80", "PATH": "/usr/bin:/bin"})
        plain = re.sub(".\b", "", r.stdout)  # drop bold/underline overstrikes
        assert r.returncode == 0 and "SEE ALSO" in plain, page.name
        assert "warning" not in r.stderr.lower(), r.stderr


def test_built_in_themes_have_edges():
    for t in (ROOT / "widget/assets/themes").glob("*/*.toml"):
        assert t.parent.name == t.stem, f"{t}: one folder per theme, named like the file"
    for name in ("dark", "light"):
        text = (ROOT / f"widget/assets/themes/{name}/{name}.toml").read_text()
        assert "[edges]" in text and "focused" in text


def test_iso_rules():
    from olaftest.iso import problems
    assert problems("graphical\nuser --name=x\n") == []
    assert any("clearpart" in p for p in problems("graphical\nclearpart --all\n"))
    assert any("autopart" in p for p in problems("graphical\nautopart\n"))
    assert any("graphical" in p for p in problems("text\n"))
    assert problems("") == ["no kickstart found on the ISO"]
