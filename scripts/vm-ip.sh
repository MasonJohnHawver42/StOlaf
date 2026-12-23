#!/usr/bin/env bash
# Print the IPv4 address of a libvirt VM.  usage: vm-ip.sh <name>
# Works before you've re-logged in after joining the libvirt group (falls back to `sg libvirt`).
set -euo pipefail
q="virsh -c qemu:///system domifaddr '$1'"
if out=$(eval "$q" 2>/dev/null); then :; else out=$(sg libvirt -c "$q"); fi
ip=$(awk '/ipv4/ {split($4,a,"/"); print a[1]; exit}' <<<"$out")
[ -n "$ip" ] || { echo "no IP for VM '$1' (is it running? make vm)" >&2; exit 1; }
echo "$ip"
