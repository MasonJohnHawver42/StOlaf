#!/usr/bin/env bash
# Print a TEST-ONLY bootc-image-builder config: the real iso.toml's kickstart plus answers,
# so the installer runs unattended in tests/vm-install.sh. It installs into the FREE SPACE
# of the first virtio disk (vda) only, makes user olaf/olaf (+ $SSH_KEY), and powers off.
# Never write an ISO made from this to a USB stick.
#   SSH_KEY="ssh-ed25519 ..." iso-test-config.sh overlay/config/iso.toml > build/iso-test.toml
set -euo pipefail
src=$1
python3 - "$src" <<'PY'
import os, re, sys
s = open(sys.argv[1]).read()
key = os.environ.get("SSH_KEY", "").strip()
answers = f'''
# ---- TEST ONLY (scripts/iso-test-config.sh) ----
lang en_US.UTF-8
keyboard us
timezone UTC --utc
ignoredisk --only-use=vda
autopart --nohome --type=plain --fstype=ext4
user --name=olaf --password=olaf --plaintext --groups=wheel
sshkey --username=olaf "{key}"
rootpw --lock
poweroff
'''
s = s.replace("contents = '''\n", "contents = '''\n" + answers, 1)
print(s)
PY
