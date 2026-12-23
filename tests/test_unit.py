"""The Rust unit tests (cargo test in the Rust container), as one pytest case."""
import shutil
import subprocess

import pytest

from olaftest import ROOT


@pytest.mark.skipif(not shutil.which("podman"), reason="podman not installed")
def test_rust_unit_tests():
    r = subprocess.run(["make", "-s", "widget-test"], cwd=ROOT, capture_output=True, text=True, timeout=1200)
    tail = "\n".join((r.stdout + r.stderr).splitlines()[-40:])
    assert r.returncode == 0, tail
    assert "FAILED" not in r.stdout, tail
