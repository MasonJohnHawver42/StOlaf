# olaf: two bootc layers  =  overlay/base  ->  overlay/de/<DE>
#
#   make build                 # build olafbase + olafcitrissurfer (next versions: overlay/*/version.txt)
#   make iso                   # USB installer for the current olafcitrissurfer version
#   make qcow2 vm              # VM disk image, boot it in KVM
#
# Image builds run in the builder VM (olafbuilder, scripts/builder-vm.sh): on this PC the
# image targets just forward to it. Images are tagged as they will be published
# ($(REGISTRY)/<image>:<version>) but stay in the local registry until `make publish`.

DE ?= citrissurfer
FEDORA_VERSION ?= 45

REGISTRY       ?= docker.io/mjh0x333
LOCAL_REGISTRY ?= 192.168.122.1:5000
# the local registry mirrors the public path: 192.168.122.1:5000/mjh0x333/<image>
LOCAL_PATH     := $(LOCAL_REGISTRY)/$(notdir $(REGISTRY))

BASE_NAME := olafbase
DE_NAME   := olaf$(DE)

# root filesystem for VM disk images
ROOTFS ?= ext4
export ROOTFS

ISO_CONFIG ?= overlay/config/iso.toml

# which build iso/qcow2/vm use: the current version, or with TEST=1 the test build
ifdef TEST
TAG = $(shell ./scripts/version.sh next $(DE_NAME))test
else
TAG = $(shell ./scripts/version.sh get $(DE_NAME))
endif
SSH_USER   ?= olaf

.PHONY: help check check-install site widget widget-test build build-base build-de build-widget iso qcow2 publish \
        test vm vm-iso vm-iso-check vm-view vm-ip vm-ssh vm-push screenshots clip vm-destroy clean images versions

help:
	@echo "olaf  (DE=$(DE))   versions: base $$(./scripts/version.sh get $(BASE_NAME)), $(DE) $$(./scripts/version.sh get $(DE_NAME))"
	@echo
	@echo "  widget         dev build of the Rust desktop UI (rootless, here) -> build/widget/"
	@echo "  widget-test    Rust unit tests"
	@echo "  check          the whole test suite (pytest): repo, Rust, image, desktop in the test VM"
	@echo "  site           build the website (site/) into build/site/ and build/site.zip (for Cloudflare Pages)"
	@echo "  check-install  check, plus a fresh USB install of the test VM first (slow)"
	@echo "  build          build-base + build-de (each bumps its version.txt)"
	@echo "  build-base     $(BASE_NAME)  -> $(REGISTRY)/$(BASE_NAME):<next>"
	@echo "  build-de       $(DE_NAME)    -> $(REGISTRY)/$(DE_NAME):<next>, on the current base version"
	@echo "  iso            USB installer for the current $(DE_NAME) -> build/$(DE_NAME)/<version>/install.iso"
	@echo "  qcow2          VM disk image (test user '$(SSH_USER)')    -> build/$(DE_NAME)/<version>/disk.qcow2"
	@echo "  publish        copy current versions from the local registry to $(REGISTRY)"
	@echo "  test           run tests/"
	@echo "  vm / vm-iso    boot the qcow2 / the ISO (as a USB stick) in KVM"
	@echo "  vm-push        copy configs + widget binaries into the running VM, reload sway"
	@echo "  vm-destroy     remove the test VMs and their disks"

versions:
	@echo "$(BASE_NAME) $$(./scripts/version.sh get $(BASE_NAME))"; echo "$(DE_NAME) $$(./scripts/version.sh get $(DE_NAME))"

# ---- Rust desktop UI (widget/), dev loop on this PC: rootless podman ----
RUST_DEV := localhost/olafrust
WIDGET_RUN = podman run --rm -v $(CURDIR)/widget:/src:Z -v olafcargo:/usr/local/cargo/registry \
	  -v olaftarget:/target -e CARGO_TARGET_DIR=/target -w /src
widget:
	$(NOT_ROOT)
	@mkdir -p build/widget
	podman build -q --target deps -t $(RUST_DEV) widget >/dev/null
	$(WIDGET_RUN) -v $(CURDIR)/build/widget:/out:Z $(RUST_DEV) \
	  sh -c 'cargo build --release && cp /target/release/olafbar /target/release/olafsettings /target/release/olafctl /out/ && rm -rf /out/assets && cp -r assets /out/assets'

widget-test:
	podman build -q --target deps -t $(RUST_DEV) widget >/dev/null
	$(WIDGET_RUN) $(RUST_DEV) cargo test -p olafsys -p olafui -p olafsettings

# the whole test suite in one command (pytest: tests/test_*.py, helpers in tests/olaftest): repo checks, Rust unit tests,
# the ISO and image when built, and the desktop in the running test VM (keys and clicks
# over QMP, checked on screenshots). Missing VMs are skipped, not failed.
check:
	./scripts/pytest.sh tests -m "not install"

# also reinstall the test VM from the ISO first (slow; replaces olafcitrissurfertest)
check-install:
	TAG=$(TAG) ./scripts/pytest.sh tests

# the website: site/ (Jinja templates, site.toml, static/) -> build/site/ + build/site.zip
site:
	PYTHONPATH=$$(./scripts/pylib.sh) python3 site/build.py

# quick checks (no VMs): ISO safety, image contents
test:
	@for t in tests/*.sh; do case $$t in tests/vm-*) continue;; esac; echo "== $$t"; "$$t" || exit 1; done

# VM tests: install from the ISO as a USB stick (Windows-like disk), then the desktop
# features + screenshots into tests/screenshots/<tag>/. Use TEST=1 for the test build.
test-vm:
	TAG=$(TAG) ./tests/vm-install.sh windows
	TAG=$(TAG) ./tests/vm-features.sh

ifndef INBUILDER
# ================= on this PC: forward image work to the builder VM =================
build: build-base build-de

build-base:
	$(NOT_ROOT)
	./scripts/builder.sh in-build-base VERSION=$$(./scripts/version.sh next $(BASE_NAME))
	./scripts/version.sh set $(BASE_NAME) $$(./scripts/version.sh next $(BASE_NAME))

# TEST=1: a test build without the big apps (apps.txt: Steam, VS Code), tagged
# <next version>test (e.g. 0.0.2test). No version bump, no `latest`; never published.
build-de:
	$(NOT_ROOT)
ifdef TEST
	./scripts/builder.sh in-build-de DE=$(DE) VERSION=$(TAG) APPS=0 NOLATEST=1 \
	  BASE_VERSION=$$(./scripts/version.sh get $(BASE_NAME))
else
	./scripts/builder.sh in-build-de DE=$(DE) VERSION=$$(./scripts/version.sh next $(DE_NAME)) \
	  BASE_VERSION=$$(./scripts/version.sh get $(BASE_NAME))
	./scripts/version.sh set $(DE_NAME) $$(./scripts/version.sh next $(DE_NAME))
endif

# iso / iso-test / qcow2 use the current version, or the test build with TEST=1
iso:
	$(NOT_ROOT)
	./scripts/builder.sh in-iso DE=$(DE) VERSION=$(TAG)
	PYTHONPATH=tests python3 -m olaftest.iso build/$(DE_NAME)/$(TAG)/install.iso

# the same installer with a test-only kickstart (unattended: free space on the first disk,
# user olaf/olaf + your ssh key, power off when done) for tests/vm-install.sh. Never for USB.
iso-test:
	$(NOT_ROOT)
	./scripts/builder.sh in-iso-test DE=$(DE) VERSION=$(TAG) SSH_KEY="$$(cat $$HOME/.ssh/id_ed25519.pub)"

qcow2:
	$(NOT_ROOT)
	./scripts/builder.sh in-qcow2 DE=$(DE) VERSION=$(TAG) SSH_KEY="$$(cat $$HOME/.ssh/id_ed25519.pub)"

publish:
	$(NOT_ROOT)
	./scripts/publish.sh $(REGISTRY) $(LOCAL_PATH) \
	  $(BASE_NAME):$$(./scripts/version.sh get $(BASE_NAME)) $(DE_NAME):$$(./scripts/version.sh get $(DE_NAME))

images:
	@curl -s http://127.0.0.1:5000/v2/_catalog; echo
	@for i in $(BASE_NAME) $(DE_NAME); do printf '%s: ' $$i; curl -s http://127.0.0.1:5000/v2/$(notdir $(REGISTRY))/$$i/tags/list; echo; done

else
# ================= inside the builder VM (root is the VM's) =================
PODMAN := sudo podman

build-widget:
	$(PODMAN) build -t localhost/olafwidget:latest widget

in-build-base:
	$(PODMAN) build --build-arg FEDORA_VERSION=$(FEDORA_VERSION) \
	  --label olaf.version=$(VERSION) \
	  -t $(REGISTRY)/$(BASE_NAME):$(VERSION) -t $(REGISTRY)/$(BASE_NAME):latest overlay/base
	$(MAKE) push IMG=$(BASE_NAME) VERSION=$(VERSION)

APPS ?= 1
in-build-de: build-widget
	$(PODMAN) build --build-arg BASE=$(REGISTRY)/$(BASE_NAME):$(BASE_VERSION) \
	  --build-arg WIDGET=localhost/olafwidget:latest --build-arg APPS=$(APPS) \
	  --label olaf.version=$(VERSION) --label olaf.base.version=$(BASE_VERSION) \
	  -t $(REGISTRY)/$(DE_NAME):$(VERSION) $(if $(NOLATEST),,-t $(REGISTRY)/$(DE_NAME):latest) overlay/de/$(DE)
	$(MAKE) push IMG=$(DE_NAME) VERSION=$(VERSION) NOLATEST=$(NOLATEST)

push:
	for t in $(VERSION) $(if $(NOLATEST),,latest); do \
	  $(PODMAN) push $(REGISTRY)/$(IMG):$$t $(LOCAL_PATH)/$(IMG):$$t || exit 1; done

# bib's ISO, then ours: volume label OLAF-S-dvd-x86_64-45, basic graphics as the default entry
in-iso:
	./scripts/bib.sh $(REGISTRY)/$(DE_NAME):$(VERSION) anaconda-iso $(ISO_CONFIG) build/$(DE_NAME)/$(VERSION)
	sudo ./scripts/iso-finish.sh build/$(DE_NAME)/$(VERSION)/bootiso/install.iso build/$(DE_NAME)/$(VERSION)/install.iso $(DE_NAME)

in-iso-test:
	@mkdir -p build/$(DE_NAME)/$(VERSION)/test
	SSH_KEY="$(SSH_KEY)" ./scripts/iso-test-config.sh $(ISO_CONFIG) > build/iso-test.toml
	./scripts/bib.sh $(REGISTRY)/$(DE_NAME):$(VERSION) anaconda-iso build/iso-test.toml build/$(DE_NAME)/$(VERSION)/test
	sudo ./scripts/iso-finish.sh build/$(DE_NAME)/$(VERSION)/test/bootiso/install.iso build/$(DE_NAME)/$(VERSION)/install-test.iso $(DE_NAME)

in-qcow2:
	@mkdir -p build/$(DE_NAME)/$(VERSION)
	printf '[[customizations.user]]\nname = "$(SSH_USER)"\npassword = "$(SSH_USER)"\nkey = "%s"\ngroups = ["wheel"]\n\n[[customizations.filesystem]]\nmountpoint = "/"\nminsize = "40 GiB"\n' \
	  "$(SSH_KEY)" > build/vm-user.toml
	./scripts/bib.sh $(REGISTRY)/$(DE_NAME):$(VERSION) qcow2 build/vm-user.toml build/$(DE_NAME)/$(VERSION)
	mv build/$(DE_NAME)/$(VERSION)/qcow2/disk.qcow2 build/$(DE_NAME)/$(VERSION)/disk.qcow2
endif

# ---- KVM testing (on this PC; libvirt group, no sudo) ----
VERSION_DE = $(TAG)
NAME := $(DE_NAME)

vm:
	./scripts/vm.sh $(NAME) build/$(DE_NAME)/$(VERSION_DE)/disk.qcow2

vm-iso:
	./scripts/vm-iso.sh $(NAME)iso build/$(DE_NAME)/$(VERSION_DE)/install.iso

vm-iso-check:
	./scripts/vm-iso-check.sh $(NAME)iso

NOT_ROOT = @if [ "$$(id -u)" = 0 ]; then echo "error: run 'make $@' without sudo" >&2; exit 1; fi

vm-view:
	@setsid -f virt-viewer --connect qemu:///system $(NAME) >/dev/null 2>&1

vm-ip:
	@./scripts/vm-ip.sh $(NAME)

vm-ssh:
	ssh -o StrictHostKeyChecking=accept-new $(SSH_USER)@$$(./scripts/vm-ip.sh $(NAME))

vm-push:
	$(NOT_ROOT)
	./scripts/vm-push.sh $(SSH_USER)@$$(./scripts/vm-ip.sh $(NAME)) overlay/de/$(DE)

# screenshots / recorded clips of the live UI (local testing only: the helper scripts are
# gitignored and only feed plan/)
SHOTS ?= plan/shots
WALLPAPER ?=
screenshots:
	$(NOT_ROOT)
	./tests/olaftest/assets/vm/shots.sh $(SSH_USER)@$$(./scripts/vm-ip.sh $(NAME)) $(SHOTS) $(WALLPAPER)

CLIP ?= scripts/clips/panels.clip
clip:
	$(NOT_ROOT)
	podman image exists localhost/olafffmpeg || podman build -t localhost/olafffmpeg scripts/clip
	python3 scripts/vm-clip.py -d $(NAME) --ssh $(SSH_USER)@$$(./scripts/vm-ip.sh $(NAME)) \
	  -o plan/clips/$$(basename $(CLIP) .clip) $(CLIP)

vm-destroy:
	-virsh -c qemu:///system destroy $(NAME) 2>/dev/null
	-virsh -c qemu:///system undefine $(NAME) --nvram --remove-all-storage 2>/dev/null
	-virsh -c qemu:///system destroy $(NAME)iso 2>/dev/null
	-virsh -c qemu:///system undefine $(NAME)iso --nvram --remove-all-storage 2>/dev/null

clean:
	rm -rf build
