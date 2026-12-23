#!/usr/bin/env bash
# Run bootc-image-builder on a locally built image.
# usage: bib.sh <image> <type: qcow2|raw|anaconda-iso> <config.toml> <output dir>
set -euo pipefail
image=$1 type=$2 config=$3 out=$4
BIB_IMAGE=${BIB_IMAGE:-quay.io/centos-bootc/bootc-image-builder:latest}

[ -f "$config" ] || { echo "missing $config (see overlay/config/)" >&2; exit 1; }
mkdir -p "$out"

tty=; [ -t 0 ] && tty=-it
sudo podman run --rm $tty --privileged --pull=newer \
  --security-opt label=type:unconfined_t \
  -v "$(realpath "$config")":/config.toml:ro \
  -v "$(realpath "$out")":/output \
  -v /var/lib/containers/storage:/var/lib/containers/storage \
  "$BIB_IMAGE" \
  --type "$type" --rootfs "${ROOTFS:-ext4}" --use-librepo=True \
  "$image"

sudo chown -R "$(id -u):$(id -g)" "$out"
