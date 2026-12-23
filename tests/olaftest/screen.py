"""Screenshots and patch checks: an 8-bit RGB(A) PNG reader on zlib only (what grim
writes) and a PPM reader (what QEMU's screendump writes), so the suite needs nothing
outside the standard library."""
from __future__ import annotations

import struct
import zlib
from pathlib import Path


class Screenshot:
    """An 8-bit RGB(A) PNG decoded with zlib only (what grim writes)."""

    def __init__(self, w: int, h: int, rows: list[bytes], bpp: int, path: Path | None = None):
        self.w, self.h, self.rows, self.bpp, self.path = w, h, rows, bpp, path

    @classmethod
    def load(cls, path: Path) -> "Screenshot":
        data = Path(path).read_bytes()
        if data[:2] == b"P6":
            return cls.from_ppm(data, Path(path))
        assert data[:8] == b"\x89PNG\r\n\x1a\n", "not a PNG"
        i, idat = 8, b""
        w = h = depth = ctype = interlace = 0
        while i < len(data):
            n, kind = struct.unpack(">I4s", data[i:i + 8])
            body = data[i + 8:i + 8 + n]
            if kind == b"IHDR":
                w, h, depth, ctype, _, _, interlace = struct.unpack(">IIBBBBB", body)
            elif kind == b"IDAT":
                idat += body
            i += 12 + n
        assert depth == 8 and ctype in (2, 6) and interlace == 0, f"PNG type {depth}/{ctype}/{interlace} not handled"
        bpp = 3 if ctype == 2 else 4
        raw = zlib.decompress(idat)
        stride = w * bpp
        rows, prev, p = [], bytearray(stride), 0
        for _ in range(h):
            f = raw[p]
            line = bytearray(raw[p + 1:p + 1 + stride])
            p += 1 + stride
            for x in range(stride):
                a = line[x - bpp] if x >= bpp else 0
                b = prev[x]
                c = prev[x - bpp] if x >= bpp else 0
                if f == 1:
                    line[x] = (line[x] + a) & 255
                elif f == 2:
                    line[x] = (line[x] + b) & 255
                elif f == 3:
                    line[x] = (line[x] + (a + b) // 2) & 255
                elif f == 4:
                    pa, pb, pc = abs(b - c), abs(a - c), abs(a + b - 2 * c)
                    line[x] = (line[x] + (a if pa <= pb and pa <= pc else b if pb <= pc else c)) & 255
            rows.append(bytes(line))
            prev = line
        return cls(w, h, rows, bpp, Path(path))

    @classmethod
    def from_ppm(cls, data: bytes, path: Path | None = None) -> "Screenshot":
        """A binary PPM (P6, maxval 255), as `virsh screenshot` returns it."""
        fields, i = [], 2
        while len(fields) < 3:
            while data[i:i + 1].isspace():
                i += 1
            if data[i:i + 1] == b"#":
                i = data.index(b"\n", i)
                continue
            j = i
            while not data[j:j + 1].isspace():
                j += 1
            fields.append(int(data[i:j]))
            i = j
        w, h, maxval = fields
        assert maxval == 255, f"PPM maxval {maxval} not handled"
        i += 1  # the single whitespace byte before the pixels
        stride = w * 3
        return cls(w, h, [data[i + y * stride:i + (y + 1) * stride] for y in range(h)], 3, path)

    def pixel(self, x: int, y: int) -> tuple[int, int, int]:
        r = self.rows[y]
        o = x * self.bpp
        return r[o], r[o + 1], r[o + 2]

    def patch(self, x: int, y: int, size: int = 20) -> "Patch":
        """The size x size square whose centre is (x, y)."""
        x0, y0 = max(0, x - size // 2), max(0, y - size // 2)
        px = [self.pixel(i, j) for j in range(y0, min(self.h, y0 + size)) for i in range(x0, min(self.w, x0 + size))]
        return Patch(px)

    def crop(self, x0: int, y0: int, w: int, h: int) -> "Patch":
        """The w x h rectangle with its top-left corner at (x0, y0)."""
        return Patch([self.pixel(i, j) for j in range(y0, y0 + h) for i in range(x0, x0 + w)], w)


class Patch:
    def __init__(self, px: list[tuple[int, int, int]], w: int = 0):
        self.px = px
        self.w = w or round(len(px) ** 0.5)  # width; square unless given

    def mean(self) -> tuple[float, float, float]:
        n = len(self.px)
        return tuple(sum(p[k] for p in self.px) / n for k in range(3))

    def spread(self) -> float:
        """How much the patch varies (0 = one flat colour): mean distance from its mean."""
        m = self.mean()
        return sum(sum(abs(p[k] - m[k]) for k in range(3)) for p in self.px) / len(self.px) / 3

    def diff(self, other: "Patch") -> float:
        """Mean per-channel difference to another patch of the same size (0-255)."""
        assert len(self.px) == len(other.px), f"patch sizes differ: {len(self.px)} vs {len(other.px)} px"
        return sum(sum(abs(a[k] - b[k]) for k in range(3)) for a, b in zip(self.px, other.px)) / len(self.px) / 3

    def near(self, rgb: tuple[int, int, int], tol: float = 24) -> bool:
        return all(abs(a - b) <= tol for a, b in zip(self.mean(), rgb))




def save_patch(patch: Patch, path: Path) -> None:
    """Write a patch as a small RGB PNG (a click target's or a screen's reference picture)."""
    w = patch.w
    h = len(patch.px) // w
    rows = b""
    for j in range(h):
        rows += b"\x00" + bytes(c for p in patch.px[j * w:(j + 1) * w] for c in p)

    def chunk(kind: bytes, body: bytes) -> bytes:
        return struct.pack(">I", len(body)) + kind + body + struct.pack(">I", zlib.crc32(kind + body) & 0xFFFFFFFF)

    Path(path).parent.mkdir(parents=True, exist_ok=True)
    Path(path).write_bytes(
        b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 2, 0, 0, 0)) + chunk(b"IDAT", zlib.compress(rows)) + chunk(b"IEND", b"")
    )


def load_patch(path: Path) -> Patch:
    """A reference picture as a patch: square ones like Screenshot.patch, others whole."""
    s = Screenshot.load(path)
    if s.w == s.h:
        return s.patch(s.w // 2, s.h // 2, size=s.w)
    return s.crop(0, 0, s.w, s.h)
