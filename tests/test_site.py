"""The website (make site): it builds, loads nothing from other sites, credits its pictures."""
import re
import subprocess

import pytest

from olaftest import ROOT


@pytest.fixture(scope="module")
def page():
    lib = subprocess.run([str(ROOT / "scripts/pylib.sh")], capture_output=True, text=True, check=True).stdout.strip()
    r = subprocess.run(["python3", str(ROOT / "site/build.py")], env={"PYTHONPATH": lib, "PATH": "/usr/bin:/bin"}, capture_output=True, text=True)
    assert r.returncode == 0, r.stderr
    return (ROOT / "build/site/index.html").read_text()


def test_no_tracking_or_external_assets(page):
    assert "<script" not in page
    # only links (href on <a>) may point elsewhere; styles, images and fonts are local
    for tag in re.findall(r"<(?:link|img|source|iframe)[^>]+>", page):
        assert "http" not in tag, tag
    css = (ROOT / "build/site/static/style.css").read_text()
    assert "http" not in css and "@import" not in css


def test_pictures_are_credited(page):
    credits = (ROOT / "build/site/CREDITS.txt").read_text()
    for art in (ROOT / "site/static/art").iterdir():
        assert art.name in credits, f"{art.name} has no credit in site/CREDITS"
    assert "Nidaros" in page and "Welonsky" in page and "Arbo" in page


def test_local_files_exist(page):
    for src in re.findall(r'(?:src|href)="((?:shots|static)/[^"]+)"', page):
        assert (ROOT / "build/site" / src).is_file(), src
