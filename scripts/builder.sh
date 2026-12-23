#!/usr/bin/env bash
# Run a make target inside the builder VM (olafbuilder), where root is the VM's own.
# Syncs the repo there first, then copies build/ results back.
#   builder.sh <make target> [VAR=value ...]
set -euo pipefail
cd "$(dirname "$0")/.."
host=${BUILDER:-olafbuilder}
virsh -c qemu:///system domstate "$host" 2>/dev/null | grep -q running \
  || { virsh -c qemu:///system start "$host" >/dev/null; sleep 20; }
rsync -a --delete \
  --exclude /build/ --exclude /plan/ --exclude /.git/ --exclude target/ --exclude __pycache__/ \
  ./ "$host":olaf/
ssh "$host" "cd olaf && make INBUILDER=1 $(printf '%q ' "$@")"
# results (ISOs, disk images) come back into build/ here
mkdir -p build
rsync -a "$host":olaf/build/ build/ 2>/dev/null || true
