#!/usr/bin/env bash
# One-time host setup so Claude can build + test without your sudo password (plan "Option A").
# Run once:  sudo ./scripts/host-olaf-setup.sh
#
# What it does (and nothing else):
#   1. creates /var/lib/libvirt/images/olaf owned by you, for VM disks/ISOs (builder VM,
#      test VMs). libvirt (qemu:///system, which your `libvirt` group already allows)
#      can use files there; AppArmor already permits /var/lib/libvirt/images/**.
#   2. if ufw is active: lets VMs on the libvirt network (virbr0) reach the local
#      container registry on this PC, port 5000 (only from virbr0, not your LAN).
# All image building then happens inside a builder VM, where root is the VM's own.
set -euo pipefail
[ "$(id -u)" = 0 ] || { echo "run with sudo" >&2; exit 1; }
user=${SUDO_USER:?run via sudo from your normal account}

dir=/var/lib/libvirt/images/olaf
install -d -o "$user" -g "$user" -m 0755 "$dir"
echo "ok: $dir (owner $user)"

if command -v ufw >/dev/null && ufw status | grep -q '^Status: active'; then
  ufw allow in on virbr0 to any port 5000 proto tcp comment 'olaf: VMs -> local registry'
  echo "ok: ufw allows virbr0 -> :5000"
else
  echo "ok: ufw not active, no firewall change needed"
fi
