"""olaftest: helpers for the olaf test suite (the tests are the test_*.py files next
to this package; `make check` runs them).

- paths:  the repo, versions, built artifacts (build/widget, ISOs, image refs)
- image:  look inside the built image (podman in the builder VM)
- vm:     drive the running test VM (ssh, QMP keys and clicks, grim screenshots)
- screen: PNG decoding and 20x20 px patch checks
"""
from .image import Image, builder_up
from .paths import ASSETS, DE_DIR, REFS, ROOT, image_ref, image_scripts, is_test_tag, iso, tag, widget_bin, widget_version
from .screen import Patch, Screenshot
from .util import wait_for
from .vm import VM, Vm, vm_ip

__all__ = [
    "ASSETS", "DE_DIR", "REFS", "ROOT", "VM", "Image", "Patch", "Screenshot", "Vm", "builder_up", "image_ref", "image_scripts",
    "is_test_tag", "iso", "tag", "vm_ip", "wait_for", "widget_bin", "widget_version",
]
