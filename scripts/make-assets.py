#!/usr/bin/env python3
"""Generate the asset packs in widget/assets/.

  icons/                       the built-in UI icons (from crates/ui/src/icons.rs) as .svg files:
                   a starting point for a new pack (copy, edit, point a theme at it)
  themes/retro/icons/          12x12 pixel-art icons (bar, Settings sidebar, layouts)
  themes/retro/wallpapers/station.png (+ .thumb.jpg): a battle-station console wall

A theme points at its files with paths relative to assets/, e.g. in themes/retro/retro.toml:
    [assets]
    icons = "themes/retro/icons"
    wallpaper = "themes/retro/wallpapers/station.png"
Missing icons fall back to the built-in ones.

Needs Pillow (wallpaper only):  python3 scripts/make-assets.py
"""
import math
import random
import re
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent / "widget"
ASSETS = ROOT / "assets"


# ---------------------------------------------------------------- default icons
def export_default_icons():
    src = (ROOT / "crates/ui/src/icons.rs").read_text()
    out = ASSETS / "icons"
    out.mkdir(parents=True, exist_ok=True)
    head = ('<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="black" '
            'stroke-width="2" stroke-linecap="round" stroke-linejoin="round">')
    n = 0
    for name, body in re.findall(r'\("([a-z0-9-]+)", r#"(.*?)"#\)', src):
        (out / f"{name}.svg").write_text(f"{head}{body}</svg>\n")
        n += 1
    print(f"icons: {n} icons")


# ---------------------------------------------------------------- retro icons
# 12x12 bitmaps, '#' = lit pixel. Drawn as 2x2 squares in a 24x24 viewBox.
PIX = {
    "search": """
        ............
        ..####......
        .#....#.....
        #......#....
        #......#....
        #......#....
        #......#....
        .#....#.....
        ..#####.....
        .......##...
        ........##..
        .........##.""",
    "wifi": """
        ............
        ....####....
        ..##....##..
        .#........#.
        #...####...#
        ..##....##..
        .#........#.
        ....####....
        ...#....#...
        ............
        .....##.....
        .....##.....""",
    "ethernet": """
        ....####....
        ....#..#....
        ....####....
        .....##.....
        .....##.....
        .##########.
        .##......##.
        .##......##.
        ####....####
        #..#....#..#
        ####....####
        ............""",
    "bt": """
        .....#......
        .....##.....
        ..#..#.#....
        ...#.#..#...
        ....####....
        .....#......
        ....####....
        ...#.#..#...
        ..#..#.#....
        .....##.....
        .....#......
        ............""",
    "vol": """
        .....#......
        ....##...#..
        ...###....#.
        ####.#.#..#.
        #..#.#..#.#.
        #..#.#..#.#.
        #..#.#..#.#.
        ####.#.#..#.
        ...###....#.
        ....##...#..
        .....#......
        ............""",
    "vol-low": """
        .....#......
        ....##......
        ...###......
        ####.#.#....
        #..#.#..#...
        #..#.#..#...
        #..#.#..#...
        ####.#.#....
        ...###......
        ....##......
        .....#......
        ............""",
    "mute": """
        .....#......
        ....##......
        ...###......
        ####.#.#...#
        #..#.#..#.#.
        #..#.#...#..
        #..#.#..#.#.
        ####.#.#...#
        ...###......
        ....##......
        .....#......
        ............""",
    "help": """
        ............
        ...######...
        ..##....##..
        ........##..
        .......##...
        .....##.....
        .....##.....
        ............
        .....##.....
        .....##.....
        ............
        ............""",
    "cc": """
        ............
        ............
        .###........
        ############
        .###........
        ............
        ............
        ........###.
        ############
        ........###.
        ............
        ............""",
    "grid": """
        ............
        .####..####.
        .#..#..#..#.
        .#..#..#..#.
        .####..####.
        ............
        ............
        .####..####.
        .#..#..#..#.
        .#..#..#..#.
        .####..####.
        ............""",
    "palette": """
        ............
        .####..####.
        .####..#..#.
        .####..#..#.
        .####..####.
        ............
        ............
        .####..####.
        .#..#..####.
        .#..#..####.
        .####..####.
        ............""",
    "power": """
        .....##.....
        ..#..##..#..
        .#...##...#.
        #....##....#
        #..........#
        #..........#
        #..........#
        .#........#.
        ..##....##..
        ....####....
        ............
        ............""",
    "lock": """
        ............
        ....####....
        ...#....#...
        ...#....#...
        ..########..
        ..########..
        ..###..###..
        ..###..###..
        ..########..
        ..########..
        ............
        ............""",
    "settings": """
        .....##.....
        ..#.####.#..
        .##########.
        ..###..###..
        .###....###.
        ####....####
        ####....####
        .###....###.
        ..###..###..
        .##########.
        ..#.####.#..
        .....##.....""",
    "keyboard": """
        ............
        ............
        ############
        #..........#
        #.#.#.#.#..#
        #..........#
        #.#.#.#.#..#
        #..........#
        #..######..#
        #..........#
        ############
        ............""",
    "monitor": """
        ............
        ############
        #..........#
        #..........#
        #..........#
        #..........#
        #..........#
        ############
        .....##.....
        .....##.....
        ...######...
        ............""",
    "zap": """
        .......##...
        ......##....
        .....##.....
        ....##......
        ...########.
        ......###...
        .....###....
        ....##......
        ...##.......
        ..##........
        .##.........
        ............""",
    "sun": """
        .....##.....
        .#...##...#.
        ..#......#..
        ....####....
        ...######...
        ##.######.##
        ##.######.##
        ...######...
        ....####....
        ..#......#..
        .#...##...#.
        .....##.....""",
    "moon": """
        ............
        ....#####...
        ..####......
        .####.......
        .###........
        .###........
        .###........
        .####.......
        ..#####..##.
        ...#######..
        .....###....
        ............""",
    "check": """
        ............
        ............
        ..........##
        .........##.
        ........##..
        .......##...
        ##....##....
        .##..##.....
        ..####......
        ...##.......
        ............
        ............""",
    "chev": """
        ............
        ...##.......
        ....##......
        .....##.....
        ......##....
        .......##...
        ......##....
        .....##.....
        ....##......
        ...##.......
        ............
        ............""",
    "chevron-down": """
        ............
        ............
        ............
        .##......##.
        ..##....##..
        ...##..##...
        ....####....
        .....##.....
        ............
        ............
        ............
        ............""",
    "file": """
        ..######....
        ..#....##...
        ..#....#.#..
        ..#....####.
        ..#.......#.
        ..#.###...#.
        ..#.......#.
        ..#.####..#.
        ..#.......#.
        ..#.......#.
        ..#########.
        ............""",
    "terminal": """
        ............
        ############
        #..........#
        #.#........#
        #..#.......#
        #...#......#
        #..#.......#
        #.#..####..#
        #..........#
        ############
        ............
        ............""",
    "app": """
        ............
        .##########.
        .#........#.
        .#.######.#.
        .#.#....#.#.
        .#.#....#.#.
        .#.#....#.#.
        .#.#....#.#.
        .#.######.#.
        .#........#.
        .##########.
        ............""",
    "layout-tile": """
        ############
        #.....#....#
        #.....#....#
        #.....#....#
        #.....######
        #.....#....#
        #.....#....#
        #.....######
        #.....#....#
        #.....#....#
        #.....#....#
        ############""",
    "layout-bstack": """
        ############
        #..........#
        #..........#
        #..........#
        #..........#
        #..........#
        ############
        #...#..#...#
        #...#..#...#
        #...#..#...#
        #...#..#...#
        ############""",
    "layout-dwindle": """
        ############
        #....#.....#
        #....#.....#
        #....#.....#
        #....#.....#
        #....#######
        #....#..#..#
        #....#..#..#
        #....#..####
        #....#..#..#
        #....#..#..#
        ############""",
    "layout-centered": """
        ############
        #..#....#..#
        #..#....#..#
        #..#....#..#
        #..#....#..#
        ####....####
        #..#....#..#
        #..#....#..#
        #..#....#..#
        #..#....#..#
        #..#....#..#
        ############""",
    "layout-middle": """
        ############
        #....#.....#
        #....#.....#
        ############
        #..........#
        #..........#
        #..........#
        #..........#
        ############
        #....#.....#
        #....#.....#
        ############""",
    "layout-grid": """
        ############
        #....#.....#
        #....#.....#
        #....#.....#
        #....#.....#
        ############
        #....#.....#
        #....#.....#
        #....#.....#
        #....#.....#
        #....#.....#
        ############""",
    "layout-columns": """
        ############
        #...#..#...#
        #...#..#...#
        #...#..#...#
        #...#..#...#
        #...#..#...#
        #...#..#...#
        #...#..#...#
        #...#..#...#
        #...#..#...#
        #...#..#...#
        ############""",
    "layout-rows": """
        ############
        #..........#
        #..........#
        #..........#
        ############
        #..........#
        #..........#
        ############
        #..........#
        #..........#
        #..........#
        ############""",
    "layout-monocle": """
        ############
        #....#.....#
        #....#.....#
        ############
        #..........#
        #..........#
        #..........#
        #..........#
        #..........#
        #..........#
        #..........#
        ############""",
    "layout-stacked": """
        ############
        #..........#
        ############
        #..........#
        ############
        #..........#
        #..........#
        #..........#
        #..........#
        #..........#
        #..........#
        ############""",
    "layout-float": """
        ....########
        ....#......#
        ....#......#
        ....#......#
        #######....#
        #.....#....#
        #.....######
        #.....#.....
        #.....#.....
        #.....#.....
        #######.....
        ............""",
    "layout-manual": """
        ############
        #..........#
        #....##....#
        #....##....#
        #..######..#
        #..######..#
        #....##....#
        #....##....#
        #..........#
        #..........#
        #..........#
        ############""",
}


def pixel_svg(rows):
    """Lit pixels as merged horizontal runs of 2x2 squares (few, crisp rects)."""
    rects = []
    for y, row in enumerate(rows):
        x = 0
        while x < len(row):
            if row[x] == "#":
                s = x
                while x < len(row) and row[x] == "#":
                    x += 1
                rects.append(f'<rect x="{s * 2}" y="{y * 2}" width="{(x - s) * 2}" height="2"/>')
            else:
                x += 1
    return ('<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="black" '
            f'shape-rendering="crispEdges">{"".join(rects)}</svg>\n')


def retro_icons():
    out = ASSETS / "themes/retro/icons"
    out.mkdir(parents=True, exist_ok=True)
    for name, art in PIX.items():
        rows = [r.strip() for r in art.strip("\n").splitlines()]
        assert len(rows) == 12 and all(len(r) == 12 for r in rows), f"{name}: bitmap must be 12x12"
        (out / f"{name}.svg").write_text(pixel_svg(rows))
    # wifi-off: wifi with a slash
    rows = [list(r.strip()) for r in PIX["wifi"].strip("\n").splitlines()]
    for i in range(12):
        rows[i][i] = "#"
    (out / "wifi-off.svg").write_text(pixel_svg(["".join(r) for r in rows]))
    print(f"themes/retro/icons: {len(PIX) + 1} icons")


# ---------------------------------------------------------------- retro wallpaper
def retro_wallpaper(W=2560, H=1440):
    from PIL import Image, ImageDraw, ImageFilter, ImageFont

    rnd = random.Random(1977)
    mono = "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf"
    try:
        font = ImageFont.truetype(mono, 18)
        small = ImageFont.truetype(mono, 14)
    except OSError:
        font = small = ImageFont.load_default()

    RED, AMBER, GREEN = (255, 42, 26), (255, 176, 0), (60, 255, 106)

    # gunmetal wall: vertical gradient
    img = Image.new("RGB", (W, H))
    d = ImageDraw.Draw(img)
    for y in range(H):
        t = y / H
        c = int(34 - 14 * t)
        d.line([(0, y), (W, y)], fill=(c, c + 1, c + 3))

    # wall panels: bands with grooves and staggered seams, vents, bolts
    band = 160
    for i, y in enumerate(range(80, H, band)):
        d.line([(0, y), (W, y)], fill=(6, 7, 8), width=3)
        d.line([(0, y + 3), (W, y + 3)], fill=(44, 46, 50), width=1)
        off = (i % 2) * 210
        for x in range(off, W, 420):
            d.line([(x, y), (x, y + band)], fill=(8, 9, 10), width=2)
            d.line([(x + 2, y), (x + 2, y + band)], fill=(38, 40, 44), width=1)
            for bx, by in ((x + 14, y + 14), (x + 14, y + band - 16)):
                d.ellipse([bx - 3, by - 3, bx + 3, by + 3], fill=(48, 50, 55), outline=(10, 10, 12))
        if i % 3 == 1:  # vent slots
            for x in range(off + 60, W, 420):
                for k in range(6):
                    d.rounded_rectangle([x + k * 22, y + 50, x + k * 22 + 10, y + 110], 3, fill=(9, 10, 11))

    # indicator light strips (with glow)
    glow = Image.new("RGB", (W, H))
    g = ImageDraw.Draw(glow)
    for y in (80 + band * 2 + 60, 80 + band * 5 + 60):
        for x in range(120, 1240, 26):
            r = rnd.random()
            col = RED if r < 0.22 else AMBER if r < 0.36 else GREEN if r < 0.46 else None
            box = [x, y, x + 16, y + 9]
            d.rectangle(box, fill=col or (30, 32, 36), outline=(6, 6, 7))
            if col:
                g.rectangle(box, fill=col)
    # control console readouts (bottom left)
    cx0, cy0 = 120, H - 330
    d.rectangle([cx0 - 20, cy0 - 30, cx0 + 760, cy0 + 220], fill=(10, 11, 13), outline=(52, 54, 58), width=2)
    for k in range(5):
        y = cy0 + k * 40
        lvl = rnd.randint(140, 620)
        d.rectangle([cx0 + 200, y + 6, cx0 + 200 + 520, y + 20], fill=(24, 8, 6))
        d.rectangle([cx0 + 200, y + 6, cx0 + 200 + lvl, y + 20], fill=RED if k == 2 else AMBER)
        g.rectangle([cx0 + 200, y + 6, cx0 + 200 + lvl, y + 20], fill=RED if k == 2 else AMBER)
    labels = ["REACTOR CORE", "SHIELD GRID", "HULL STRESS", "TRACTOR BEAM", "LIFE SUPPORT"]
    for k, lab in enumerate(labels):
        d.text((cx0, cy0 + k * 40 + 2), lab, font=font, fill=(200, 196, 186))
    d.text((cx0 - 4, cy0 - 26), "DECK 07 // SECTOR C // STATUS", font=small, fill=RED)

    # porthole: starfield, a planet limb, heavy ring
    px, py, pr = int(W * 0.68), int(H * 0.47), int(H * 0.30)
    port = Image.new("RGB", (W, H), (2, 3, 6))
    p = ImageDraw.Draw(port)
    for _ in range(1400):
        x, y = rnd.randint(px - pr, px + pr), rnd.randint(py - pr, py + pr)
        b = rnd.choice([90, 120, 160, 220, 255])
        s = 1 if b < 200 else 2
        p.rectangle([x, y, x + s - 1, y + s - 1], fill=(b, b, min(255, b + 20)))
    # planet: big disc low-left in the window, lit edge
    plx, ply, plr = px - int(pr * 0.55), py + int(pr * 1.05), int(pr * 0.95)
    for k in range(plr, 0, -4):
        t = k / plr
        p.ellipse([plx - k, ply - k, plx + k, ply + k], fill=(int(20 + 30 * t), int(40 + 70 * t), int(60 + 90 * t)))
    p.ellipse([plx - plr, ply - plr, plx + plr, ply + plr], outline=(150, 210, 240), width=3)
    mask = Image.new("L", (W, H), 0)
    ImageDraw.Draw(mask).ellipse([px - pr, py - pr, px + pr, py + pr], fill=255)
    img.paste(port, (0, 0), mask)
    for k, col in ((pr + 70, (14, 15, 17)), (pr + 56, (60, 63, 68)), (pr + 40, (30, 32, 35)), (pr + 8, (8, 8, 9))):
        d.ellipse([px - k, py - k, px + k, py + k], outline=col, width=16)
    for a in range(0, 360, 30):  # ring bolts
        bx = px + int((pr + 48) * math.cos(math.radians(a)))
        by = py + int((pr + 48) * math.sin(math.radians(a)))
        d.ellipse([bx - 6, by - 6, bx + 6, by + 6], fill=(70, 72, 78), outline=(10, 10, 12))
    # targeting reticle in the window
    d.line([(px - pr + 40, py), (px - 60, py)], fill=(255, 42, 26), width=1)
    d.line([(px + 60, py), (px + pr - 40, py)], fill=(255, 42, 26), width=1)
    d.line([(px, py - pr + 40), (px, py - 60)], fill=(255, 42, 26), width=1)
    d.line([(px, py + 60), (px, py + pr - 40)], fill=(255, 42, 26), width=1)
    d.ellipse([px - 40, py - 40, px + 40, py + 40], outline=(255, 42, 26), width=2)
    d.text((px + pr - 210, py - pr + 70), "RANGE 4.20E6 KM", font=small, fill=RED)

    # glow for the lights
    from PIL import ImageChops
    bloom = glow.filter(ImageFilter.GaussianBlur(10))
    img = ImageChops.add(img, bloom.point(lambda v: int(v * 0.6)))

    # HUD frame: corner brackets
    m, L = 36, 90
    for (x, y, sx, sy) in ((m, 70, 1, 1), (W - m, 70, -1, 1), (m, H - m, 1, -1), (W - m, H - m, -1, -1)):
        d2 = ImageDraw.Draw(img)
        d2.line([(x, y), (x + sx * L, y)], fill=RED, width=3)
        d2.line([(x, y), (x, y + sy * L)], fill=RED, width=3)

    # CRT: scanlines and vignette
    scan = Image.new("L", (W, H), 255)
    sd = ImageDraw.Draw(scan)
    for y in range(0, H, 3):
        sd.line([(0, y), (W, y)], fill=215)
    vig = Image.radial_gradient("L").resize((W, H)).point(lambda v: 255 - int(v * 0.55))
    img = ImageChops.multiply(img, Image.merge("RGB", [scan] * 3))
    img = ImageChops.multiply(img, Image.merge("RGB", [vig] * 3))

    out = ASSETS / "themes/retro/wallpapers"
    out.mkdir(parents=True, exist_ok=True)
    img.save(out / "station.png", optimize=True)
    img.resize((320, 180), Image.LANCZOS).save(out / "station.thumb.jpg", quality=88)
    print("themes/retro/wallpapers: station.png")


if __name__ == "__main__":
    export_default_icons()
    retro_icons()
    retro_wallpaper()
