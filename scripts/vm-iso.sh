#!/usr/bin/env bash
# Test the USB installer ISO in KVM against a disk that looks like a Windows laptop:
#   GPT | ESP 260M (FAT32) | MSR 16M | "Windows" 30G (NTFS) | ~30G free
# Install into the free space, then check the NTFS partition and ESP survived.
# usage: vm-iso.sh <name> <install.iso>
set -euo pipefail
name=$1 iso=$2
pool=/var/lib/libvirt/images
disk=$pool/$name.qcow2
export LIBVIRT_DEFAULT_URI=qemu:///system

if virsh dominfo "$name" >/dev/null 2>&1; then
  echo "VM $name already exists; run 'make vm-destroy' first" >&2; exit 1
fi

raw=$(mktemp --suffix=.raw)
trap 'sudo losetup -d "${loop:-}" 2>/dev/null || true; rm -f "$raw"' EXIT
truncate -s 64G "$raw"
parted -s "$raw" mklabel gpt \
  mkpart ESP fat32 1MiB 261MiB set 1 esp on \
  mkpart msr 261MiB 277MiB set 2 msftres on \
  mkpart windows ntfs 277MiB 30997MiB set 3 msftdata on
loop=$(sudo losetup -Pf --show "$raw")
sudo mkfs.vfat -F32 -n SYSTEM "${loop}p1" >/dev/null
sudo mkfs.ntfs -Q -L Windows "${loop}p3" >/dev/null
# fake Windows boot manager + a marker file so we can verify nothing was touched
mnt=$(mktemp -d)
sudo mount "${loop}p1" "$mnt"; sudo mkdir -p "$mnt/EFI/Microsoft/Boot"; echo fake | sudo tee "$mnt/EFI/Microsoft/Boot/bootmgfw.efi" >/dev/null; sudo umount "$mnt"
sudo mount "${loop}p3" "$mnt"; echo "windows-marker" | sudo tee "$mnt/MARKER.txt" >/dev/null; sudo umount "$mnt"
rmdir "$mnt"
sudo losetup -d "$loop"; loop=
sudo qemu-img convert -O qcow2 "$raw" "$disk"

sudo cp "$iso" "$pool/$name.iso"

virt-install \
  --name "$name" \
  --boot uefi \
  --memory 4096 --vcpus 4 \
  --cpu host-passthrough \
  --disk "path=$disk,format=qcow2,bus=virtio" \
  --cdrom "$pool/$name.iso" \
  --os-variant fedora-unknown \
  --network network=default,model=virtio \
  --graphics spice --video virtio \
  --sound ich9 \
  --noautoconsole

virt-viewer --connect "$LIBVIRT_DEFAULT_URI" "$name" >/dev/null 2>&1 &
echo "Installer VM $name started. In Anaconda choose Installation Destination -> Custom/Automatic"
echo "using only free space. Afterwards, verify with: make vm-iso-check"
