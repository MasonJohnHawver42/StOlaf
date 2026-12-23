#!/usr/bin/env bash
# Boot a built qcow2 in KVM via libvirt.
# usage: vm.sh <name> <qcow2>
set -euo pipefail
name=$1 src=$2
pool=/var/lib/libvirt/images/olaf   # yours (scripts/host-olaf-setup.sh): no sudo
disk=$pool/$name.qcow2
export LIBVIRT_DEFAULT_URI=qemu:///system

# Must be able to ask libvirt first: if we can't, "VM exists?" would look like "no" and the
# copy below would overwrite the disk of a VM that is still running.
if ! virsh list >/dev/null 2>&1; then
  if [ -z "${OLAF_SG:-}" ] && id -nG "$USER" | grep -qw libvirt; then
    exec sg libvirt -c "OLAF_SG=1 $(printf '%q ' "$0" "$@")"   # group added, shell not re-logged yet
  fi
  echo "cannot reach libvirt (qemu:///system): add yourself to the libvirt group and re-login" >&2; exit 1
fi
if virsh dominfo "$name" >/dev/null 2>&1; then
  echo "VM $name already exists; run 'make vm-destroy' first or 'virt-manager' to open it" >&2; exit 1
fi
cp "$src" "$disk"

virt-install \
  --name "$name" \
  --import \
  --boot uefi \
  --memory 4096 --vcpus 4 \
  --cpu host-passthrough \
  --disk "path=$disk,format=qcow2,bus=virtio" \
  --os-variant fedora-unknown \
  --network network=default,model=virtio \
  --graphics spice,gl.enable=yes,listen=none --video virtio,accel3d=yes \
  --sound ich9 \
  --channel spicevmc \
  --noautoconsole

virt-viewer --connect "$LIBVIRT_DEFAULT_URI" "$name" >/dev/null 2>&1 &
echo "VM $name started (virt-viewer opening; or use virt-manager)."
