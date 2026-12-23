"""The built image, run in the builder VM (olafbuilder) where it was built.

`Image(ref).sh("command")` runs a command in a throwaway container of the image
(`sudo podman run --rm`), so tests can look inside it the way the installed system
will see it. Nothing is changed in the image.
"""
from __future__ import annotations

import shlex
import subprocess

BUILDER = "olafbuilder"


def builder_up() -> bool:
    r = subprocess.run(["virsh", "-c", "qemu:///system", "domstate", BUILDER], capture_output=True, text=True)
    if "running" not in r.stdout:
        return False
    return subprocess.run(["ssh", "-o", "BatchMode=yes", "-o", "ConnectTimeout=5", BUILDER, "true"], capture_output=True).returncode == 0


def _ssh(cmd: str, timeout: int = 300) -> subprocess.CompletedProcess:
    return subprocess.run(["ssh", "-o", "BatchMode=yes", BUILDER, cmd], stdin=subprocess.DEVNULL, capture_output=True, text=True, timeout=timeout)


class Image:
    def __init__(self, ref: str):
        self.ref = ref

    def exists(self) -> bool:
        return _ssh(f"sudo podman image exists {shlex.quote(self.ref)}").returncode == 0

    def sh(self, cmd: str, check: bool = True, timeout: int = 300) -> subprocess.CompletedProcess:
        r = _ssh(f"sudo podman run --rm --network=none {shlex.quote(self.ref)} sh -c {shlex.quote(cmd)}", timeout=timeout)
        if check and r.returncode != 0:
            raise AssertionError(f"in image {self.ref}: {cmd!r} -> {r.returncode}\n{r.stdout}\n{r.stderr}")
        return r

    def out(self, cmd: str, **kw) -> str:
        return self.sh(cmd, **kw).stdout.strip()

    def has_command(self, name: str) -> bool:
        return self.sh(f"command -v {shlex.quote(name)}", check=False).returncode == 0

    def has_file(self, path: str) -> bool:
        return self.sh(f"test -e {shlex.quote(path)}", check=False).returncode == 0

    def grep(self, pattern: str, paths: str) -> list[str]:
        """Files under `paths` (shell words) whose text contains `pattern`."""
        r = self.sh(f"grep -rIlF -e {shlex.quote(pattern)} {paths} 2>/dev/null", check=False)
        return [l for l in r.stdout.splitlines() if l and l != "/etc/passwd"]
