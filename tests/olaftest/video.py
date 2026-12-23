"""Record a test run as a video: a frame of the VM's screen every second (virsh
screenshot) plus one at every click with a red ring where the pointer goes in. Frames
that don't change are merged and long still stretches are cut to a few seconds, so a
20-minute install that mostly waits plays in a few minutes. Encoded to MP4 by the
localhost/olafffmpeg container (scripts/clip, built on first use); the host needs only
podman.

    rec = Recorder(console, ROOT / "build/videos/install.mp4")
    rec.start(); ...; rec.stop()      # stop() writes the MP4 (also after a failure)
"""
from __future__ import annotations

import shutil
import subprocess
import tempfile
import threading
import time
from pathlib import Path

from .paths import ROOT
from .vm import URI

FFMPEG = "localhost/olafffmpeg"
RING = (230, 40, 40)
SAMPLE = 97  # compare every 97th byte of two frames


def alike(a: bytes, b: bytes, frac: float = 0.002) -> bool:
    """Two frames' byte samples differ in under `frac` of their bytes: a spinner turning
    or a progress bar creeping is no change worth showing."""
    if len(a) != len(b):
        return False
    return sum(x != y for x, y in zip(a, b)) < frac * len(a)


def ppm_header(data: bytes) -> tuple[int, int, int]:
    """(width, height, offset of the first pixel) of a binary PPM."""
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
    return fields[0], fields[1], i + 1


def draw_ring(data: bytes, x: int, y: int, r: int = 16, width: int = 4) -> bytes:
    """The PPM with a ring around (x, y): where a click goes in."""
    w, h, off = ppm_header(data)
    px = bytearray(data)
    for j in range(max(0, y - r - width), min(h, y + r + width + 1)):
        for i in range(max(0, x - r - width), min(w, x + r + width + 1)):
            d2 = (i - x) ** 2 + (j - y) ** 2
            if (r - width / 2) ** 2 <= d2 <= (r + width / 2) ** 2:
                o = off + (j * w + i) * 3
                px[o:o + 3] = bytes(RING)
    return bytes(px)


class Recorder:
    def __init__(self, console, out: Path, every: float = 1.0, max_hold: float = 2.5):
        self.c, self.out, self.every, self.max_hold = console, Path(out), every, max_hold
        self.dir = Path(tempfile.mkdtemp(prefix="olafvideo-"))
        self.frames: list[list] = []  # [file name, seconds shown]
        self.last_hash = None
        self.open_since = 0.0
        self.lock = threading.Lock()
        self.stopping = threading.Event()
        self.thread = threading.Thread(target=self._run, daemon=True)

    # ------------------------------------------------------------ frames
    def _grab(self) -> bytes | None:
        tmp = self.dir / f"grab-{threading.get_ident()}.ppm"
        r = subprocess.run(["virsh", "-c", URI, "screenshot", self.c.name, str(tmp)], capture_output=True, timeout=30)
        if r.returncode != 0:  # the VM is off or resetting: no frame
            return None
        return tmp.read_bytes()

    def add(self, data: bytes, hold: float | None = None) -> None:
        """Add a frame. The last frame stays open (shown) until a different picture
        comes; then it gets the time it was really on screen, at most max_hold, so
        long still stretches play short. A frame with a fixed `hold` is never merged."""
        now = time.time()
        h = data[::SAMPLE]
        with self.lock:
            if self.frames and self.frames[-1][1] is None:
                if hold is None and self.last_hash is not None and alike(h, self.last_hash):
                    return  # (almost) the same picture: the open frame just stays on screen
                self.frames[-1][1] = min(now - self.open_since, self.max_hold)
            name = f"{len(self.frames):06d}.ppm"
            (self.dir / name).write_bytes(data)
            self.frames.append([name, hold])
            self.last_hash, self.open_since = (h, now) if hold is None else (None, now)

    def click(self, x: int, y: int) -> None:
        """A frame of the screen with a ring where the click goes in (shown 0.8 s)."""
        data = self._grab()
        if data:
            self.add(draw_ring(data, x, y), hold=0.8)

    def _run(self) -> None:
        while not self.stopping.is_set():
            try:
                data = self._grab()
                if data:
                    self.add(data)
            except (subprocess.SubprocessError, OSError):
                pass
            self.stopping.wait(self.every)

    # ------------------------------------------------------------ start / stop
    def start(self) -> "Recorder":
        self.c.recorder = self
        self.thread.start()
        return self

    def stop(self) -> Path | None:
        """Stop recording and write the MP4. Returns its path (None if nothing was recorded)."""
        self.stopping.set()
        self.thread.join(timeout=60)
        self.c.recorder = None
        try:
            if not self.frames:
                return None
            if self.frames[-1][1] is None:
                self.frames[-1][1] = min(time.time() - self.open_since, self.max_hold)
            lines = ["ffconcat version 1.0"]
            for name, secs in self.frames:
                lines += [f"file '{name}'", f"duration {max(secs, 0.04):.3f}"]
            lines.append(f"file '{self.frames[-1][0]}'")  # the concat demuxer needs the last one twice
            (self.dir / "list.ffconcat").write_text("\n".join(lines) + "\n")
            if subprocess.run(["podman", "image", "exists", FFMPEG]).returncode != 0:
                subprocess.run(["podman", "build", "-q", "-t", FFMPEG, str(ROOT / "scripts/clip")], check=True, capture_output=True, timeout=1800)
            subprocess.run([
                "podman", "run", "--rm", "-v", f"{self.dir}:/w:Z", FFMPEG, "-y", "-loglevel", "error",
                "-f", "concat", "-safe", "0", "-i", "list.ffconcat",
                # firmware, boot console, installer and desktop differ in size: fit each on one canvas
                "-vf", "scale=1280:800:force_original_aspect_ratio=decrease,pad=1280:800:(ow-iw)/2:(oh-ih)/2,setsar=1,fps=25,format=yuv420p", "-c:v", "libx264", "-crf", "24",
                "-movflags", "+faststart", "out.mp4",
            ], check=True, capture_output=True, timeout=3600)
            self.out.parent.mkdir(parents=True, exist_ok=True)
            shutil.move(str(self.dir / "out.mp4"), self.out)
            return self.out
        finally:
            shutil.rmtree(self.dir, ignore_errors=True)
