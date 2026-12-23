#!/usr/bin/env bash
# Copy tested images from the local registry to the public one, with this PC's own
# `podman login` (credentials never go to the builder VM or the repo).
#   publish.sh <public registry path> <local registry path> <image:version>...
# e.g. publish.sh docker.io/mjh0x333 192.168.122.1:5000/mjh0x333 olafbase:0.0.1 olafcitrissurfer:0.0.1
set -euo pipefail
pub=$1 local=$2; shift 2
for iv in "$@"; do
  img=${iv%%:*} ver=${iv#*:}
  echo "== $img:$ver -> $pub/$img:{$ver,latest}"
  podman pull --tls-verify=false "$local/$img:$ver"
  for t in "$ver" latest; do
    podman push "$local/$img:$ver" "docker://$pub/$img:$t"
  done
done
