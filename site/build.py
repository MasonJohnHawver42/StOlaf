#!/usr/bin/env python3
"""Build the St. Olaf website: site/templates + site/site.toml + site/static -> build/site/,
then zip it to build/site.zip (files at the top level, ready for Cloudflare Pages).

- static/*            copied to the top of the site (style.css, site.js, the two animation
                      pages, art/)
- shots/<theme>/*.jpg made from site.toml shots_dir/<theme>/*.png at shot_width px with the
                      localhost/olafffmpeg container; cached in build/site-cache/shots, so only
                      new or changed pictures are converted again
- videos/fib-*.mp4    copied from site.toml videos_dir
- index.html          templates/index.html rendered with site.toml
Run with `make site` (Jinja from build/pylib, see scripts/pylib.sh).
"""
import shutil
import subprocess
import sys
import zipfile
from pathlib import Path

try:
    import tomllib
except ModuleNotFoundError:  # Python 3.10
    import tomli as tomllib

from jinja2 import Environment, FileSystemLoader, StrictUndefined, select_autoescape

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent
OUT = ROOT / "build/site"
ZIP = ROOT / "build/site.zip"
CACHE = ROOT / "build/site-cache/shots"
FFMPEG = "localhost/olafffmpeg"
# scenes the page always shows (besides the layout and panel lists); throne-olaf.html
# also uses nidaros/layout-float and nidaros/layout-dwindle
FIXED_SCENES = ["desktop", "rice", "launcher"]


def make_shots(site: dict) -> int:
    """Convert every <theme>/<scene>.png to a cached JPEG; copy them into OUT/shots."""
    src = ROOT / site["shots_dir"]
    width = int(site.get("shot_width", 1440))
    todo = []
    for t in site["themes"]:
        for png in sorted((src / t["id"]).glob("*.png")):
            jpg = CACHE / t["id"] / (png.stem + ".jpg")
            if not jpg.exists() or jpg.stat().st_mtime < png.stat().st_mtime:
                jpg.parent.mkdir(parents=True, exist_ok=True)
                todo.append(f"{t['id']}/{png.stem}")
    if todo:
        print(f"site: converting {len(todo)} screenshots to {width} px JPEGs")
        if subprocess.run(["podman", "image", "exists", FFMPEG]).returncode != 0:
            subprocess.run(["podman", "build", "-t", FFMPEG, str(ROOT / "scripts/clip")], check=True)
        script = "set -e\n" + "".join(
            f"ffmpeg -nostdin -loglevel error -y -i /src/{n}.png -vf scale={width}:-2 -q:v 3 /out/{n}.jpg\n" for n in todo)
        subprocess.run(["podman", "run", "--rm", "-i", "--entrypoint", "sh",
                        "-v", f"{src}:/src:ro,Z", "-v", f"{CACHE}:/out:Z", FFMPEG, "-s"],
                       input=script.encode(), check=True)
    shutil.copytree(CACHE, OUT / "shots", ignore=lambda d, names: [n for n in names if n.endswith(".tmp")])
    return sum(1 for _ in (OUT / "shots").rglob("*.jpg"))


def check_scenes(site: dict) -> None:
    scenes = set(FIXED_SCENES) | {s for s, _, _ in site["layouts"]} | {p[0] for p in site["panels"]}
    for t in site["themes"]:
        for s in sorted(scenes):
            if not (OUT / "shots" / t["id"] / f"{s}.jpg").is_file():
                print(f"site: warning: no {t['id']}/{s}.png in {site['shots_dir']}", file=sys.stderr)
    for s in ("layout-float", "layout-dwindle"):
        if not (OUT / "shots/nidaros" / f"{s}.jpg").is_file():
            print(f"site: warning: throne-olaf.html needs nidaros/{s}.png", file=sys.stderr)


def copy_videos(site: dict) -> int:
    src = ROOT / site["videos_dir"]
    (OUT / "videos").mkdir()
    n = 0
    for t in site["themes"]:
        v = src / f"fib-{t['id']}.mp4"
        if v.is_file():
            shutil.copy(v, OUT / "videos" / v.name)
            n += 1
        else:
            print(f"site: warning: no {v.name} in {site['videos_dir']}", file=sys.stderr)
    return n


def make_zip() -> int:
    ZIP.unlink(missing_ok=True)
    files = sorted(p for p in OUT.rglob("*") if p.is_file())
    with zipfile.ZipFile(ZIP, "w", zipfile.ZIP_DEFLATED) as z:
        for p in files:
            # pictures and videos are already compressed
            kind = zipfile.ZIP_STORED if p.suffix in (".jpg", ".webp", ".mp4") else zipfile.ZIP_DEFLATED
            z.write(p, p.relative_to(OUT).as_posix(), compress_type=kind)
    return len(files)


def main() -> int:
    site = tomllib.loads((HERE / "site.toml").read_text())
    if OUT.exists():
        shutil.rmtree(OUT)
    shutil.copytree(HERE / "static", OUT)
    shutil.copy(HERE / "CREDITS", OUT / "CREDITS.txt")

    shots = make_shots(site)
    check_scenes(site)
    videos = copy_videos(site)

    env = Environment(loader=FileSystemLoader(HERE / "templates"), autoescape=select_autoescape(),
                      undefined=StrictUndefined, keep_trailing_newline=True)
    (OUT / "index.html").write_text(env.get_template("index.html").render(site=site))

    files = make_zip()
    mb = ZIP.stat().st_size / 1e6
    print(f"site: build/site/ ({shots} screenshots, {videos} videos), build/site.zip ({files} files, {mb:.1f} MB)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
