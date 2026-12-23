"""Pixel checks on live screenshots: zoomed clips of corners and edges, and numbers for
what the eye sees there (rim width, dark fringes, stair-stepped curves).

    clip(shot, x, y, w, h, zoom)  -> a zoomed RGB picture (nearest neighbour)
    save(path, pic)               -> PNG
    sheet(path, [(label, pic)])   -> clips side by side, for looking at
    profile(shot, x0, y, x1)      -> one row of pixels, e.g. across a rim
    rim(profile, background)      -> (rim width in px, darkest fringe below the background)
    staircase(shot, ...)          -> how jagged a rounded corner is (0 = smooth)
"""
from __future__ import annotations

import struct
import zlib
from pathlib import Path

from .screen import Screenshot

Pic = list[list[tuple[int, int, int]]]  # rows of RGB


def clip(shot: Screenshot, x: int, y: int, w: int, h: int, zoom: int = 8) -> Pic:
    rows: Pic = []
    for j in range(max(0, y), min(shot.h, y + h)):
        line = [shot.pixel(i, j) for i in range(max(0, x), min(shot.w, x + w))]
        big = [p for p in line for _ in range(zoom)]
        rows.extend([big] * zoom)
    return rows


def save(path: Path, pic: Pic) -> None:
    h, w = len(pic), len(pic[0])
    raw = b"".join(b"\x00" + bytes(c for p in row for c in p) for row in pic)

    def chunk(kind: bytes, body: bytes) -> bytes:
        return struct.pack(">I", len(body)) + kind + body + struct.pack(">I", zlib.crc32(kind + body) & 0xFFFFFFFF)

    Path(path).parent.mkdir(parents=True, exist_ok=True)
    Path(path).write_bytes(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 2, 0, 0, 0)) + chunk(b"IDAT", zlib.compress(raw, 6)) + chunk(b"IEND", b""))


def sheet(path: Path, clips: list[tuple[str, Pic]], gap: int = 12, bg=(24, 24, 28)) -> None:
    """Clips in one row with a gap (labels go in the file name list printed by the caller)."""
    h = max(len(p) for _, p in clips)
    rows: Pic = []
    for j in range(h):
        line: list[tuple[int, int, int]] = []
        for k, (_, p) in enumerate(clips):
            w = len(p[0])
            line.extend(p[j] if j < len(p) else [bg] * w)
            if k < len(clips) - 1:
                line.extend([bg] * gap)
        rows.append(line)
    save(path, rows)


def profile(shot: Screenshot, x0: int, y: int, x1: int) -> list[tuple[int, int, int]]:
    step = 1 if x1 >= x0 else -1
    return [shot.pixel(x, y) for x in range(x0, x1, step)]


def luma(p) -> float:
    return 0.2126 * p[0] + 0.7152 * p[1] + 0.0722 * p[2]


def rim(px: list[tuple[int, int, int]], inside: int = 6) -> tuple[int, float]:
    """Walking from outside (px[0]) into a panel: how many pixels differ clearly from
    both the outside and the panel's inside (the rim band), and the darkest dip below
    the darker of the two (a dark fringe, in luma levels; 0 = none)."""
    out, inn = luma(px[0]), sum(luma(p) for p in px[-inside:]) / inside
    lo, hi = min(out, inn), max(out, inn)
    band = [luma(p) for p in px[1:-inside]]
    width = sum(1 for v in band if v > hi + 6 or v < lo - 6)
    fringe = max(0.0, lo - min(band)) if band else 0.0
    return width, round(fringe, 1)


def staircase(shot: Screenshot, x0: int, y0: int, size: int, bg_dark: bool = True) -> float:
    """A rounded corner whose box starts at (x0, y0): for each row, how many pixels are
    'partly covered' (between the outside and inside colour). A smooth anti-aliased curve
    has 1-2 such pixels on most rows; a hard staircase has none. Returns the share of rows
    near the curve with no in-between pixel (0 = smooth, 1 = all steps)."""
    hard = rows = 0
    for j in range(y0, y0 + size):
        line = [luma(shot.pixel(i, j)) for i in range(x0, x0 + size)]
        lo, hi = min(line), max(line)
        if hi - lo < 20:
            continue
        rows += 1
        mid = [v for v in line if lo + 0.2 * (hi - lo) < v < hi - 0.2 * (hi - lo)]
        if not mid:
            hard += 1
    return round(hard / rows, 2) if rows else 0.0
