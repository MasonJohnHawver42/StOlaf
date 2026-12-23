#!/usr/bin/env bash
# After an install in vm-iso: confirm the fake Windows partition and boot manager survived.
# usage: vm-iso-check.sh <name>   (VM must be shut off)
set -euo pipefail
name=$1
disk=/var/lib/libvirt/images/$name.qcow2
sudo modprobe nbd max_part=16
sudo qemu-nbd --read-only -c /dev/nbd0 "$disk"
mnt=$(mktemp -d)
trap 'sudo umount "$mnt" 2>/dev/null; sudo qemu-nbd -d /dev/nbd0 >/dev/null; rmdir "$mnt"' EXIT
sleep 1
sudo parted -s /dev/nbd0 print
sudo mount -o ro /dev/nbd0p3 "$mnt" && grep -q windows-marker "$mnt"/MARKER.txt && echo "OK: Windows partition intact"
sudo umount "$mnt"
sudo mount -o ro /dev/nbd0p1 "$mnt" && ls "$mnt"/EFI && [ -f "$mnt"/EFI/Microsoft/Boot/bootmgfw.efi ] && echo "OK: Windows boot manager intact"
