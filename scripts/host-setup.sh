#!/usr/bin/env bash
# One-time setup of the build/test host (Linux Mint 21 / Ubuntu 22.04).
# Installs KVM/libvirt and a podman new enough for bootc-image-builder (apt's 3.4 is too old).
set -euo pipefail

sudo apt-get update
sudo apt-get install -y \
  qemu-kvm qemu-utils libvirt-daemon-system libvirt-clients virtinst virt-manager virt-viewer ovmf \
  make curl uidmap iptables parted dosfstools ntfs-3g

sudo usermod -aG libvirt,kvm "$USER"
sudo systemctl enable --now libvirtd
sudo virsh net-autostart default >/dev/null 2>&1 || true
sudo virsh net-start default >/dev/null 2>&1 || true

podman_major() { podman --version 2>/dev/null | awk '{print $3}' | cut -d. -f1; }
if [ "$(podman_major || echo 0)" -ge 5 ] 2>/dev/null; then
  echo "podman $(podman --version) already installed"
else
  # static podman build (podman + crun + conmon + netavark): https://github.com/mgoltzsche/podman-static
  tmp=$(mktemp -d)
  tag=$(curl -fsSL https://api.github.com/repos/mgoltzsche/podman-static/releases/latest | grep -m1 '"tag_name"' | cut -d'"' -f4)
  echo "installing podman-static $tag"
  curl -fsSL -o "$tmp/podman.tar.gz" "https://github.com/mgoltzsche/podman-static/releases/download/$tag/podman-linux-amd64.tar.gz"
  tar -xzf "$tmp/podman.tar.gz" -C "$tmp"
  sudo cp -r "$tmp/podman-linux-amd64/usr" "$tmp/podman-linux-amd64/etc" /
  rm -rf "$tmp"
  hash -r
fi

sudo podman --version
echo
echo "Done. Log out and back in (or run 'newgrp libvirt') so the libvirt group applies."
