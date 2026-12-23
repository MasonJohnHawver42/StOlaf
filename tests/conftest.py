"""Fixtures. VM tests are skipped (not failed) when the test VM isn't running;
`make check` says so in its summary."""
import shutil
import subprocess

import pytest

import olaftest
from olaftest import image as img


@pytest.fixture(scope="session")
def image():
    """The built desktop image (TAG, else the current version), in the builder VM."""
    if not shutil.which("virsh") or not img.builder_up():
        pytest.skip("builder VM olafbuilder is off")
    i = olaftest.Image(olaftest.image_ref())
    if not i.exists():
        pytest.skip(f"{i.ref} is not built")
    return i


def pytest_configure(config):
    config.addinivalue_line("markers", "vm: needs the running test VM (olafcitrissurfertest)")
    config.addinivalue_line("markers", "install: reinstalls the test VM from the ISO (slow, opt-in: make check-install)")
    config.addinivalue_line("markers", "builder: needs the builder VM and a built image")


@pytest.fixture(scope="session")
def vm():
    if not shutil.which("virsh"):
        pytest.skip("virsh not installed")
    ip = olaftest.vm_ip()
    if not ip:
        pytest.skip(f"test VM {olaftest.VM} is not running")
    v = olaftest.Vm(olaftest.VM, ip)
    if v.sh("true", check=False).returncode != 0:
        pytest.skip(f"no ssh to olaf@{ip}")
    if v.sh("pgrep -x olafbar", check=False).returncode != 0:
        pytest.skip("olafbar is not running in the VM (not logged in?)")
    return v


@pytest.fixture
def closed(vm):
    """Start and end with no panel open."""
    vm.sh("pgrep -x olafbar >/dev/null && swaymsg -q -t send_tick olafbar:noop", check=False)
    vm.key("esc")
    vm.park_pointer()
    yield vm
    vm.key("esc")
