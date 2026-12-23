#!/usr/bin/env bash
# Create the image-builder VM "olafbuilder" (Fedora Cloud + cloud-init), no host sudo needed.
# Root lives only inside this VM: rootful podman + bootc-image-builder run there.
# Disks/ISOs live in /var/lib/libvirt/images/olaf (owned by you; scripts/host-olaf-setup.sh).
# usage: builder-vm.sh            (create + start; prints the ssh command)
set -euo pipefail
export LIBVIRT_DEFAULT_URI=qemu:///system
name=olafbuilder
pool=/var/lib/libvirt/images/olaf
base=$pool/Fedora-Cloud-Base-Generic-45-1.4.x86_64.qcow2
disk=$pool/$name.qcow2
key=$(cat "$HOME/.ssh/id_ed25519.pub")

virsh dominfo "$name" >/dev/null 2>&1 && { echo "$name already exists" >&2; exit 1; }
[ -f "$base" ] || { echo "missing $base (Fedora Cloud Base Generic 45 qcow2)" >&2; exit 1; }

qemu-img convert -O qcow2 "$base" "$disk"
qemu-img resize -q "$disk" 150G

ud=$(mktemp); trap 'rm -f "$ud"' EXIT
cat > "$ud" <<EOF
#cloud-config
hostname: $name
users:
  - name: builder
    groups: [wheel]
    sudo: "ALL=(ALL) NOPASSWD:ALL"
    shell: /bin/bash
    lock_passwd: true
    ssh_authorized_keys: ["$key"]
growpart: {mode: auto, devices: ["/"]}
resize_rootfs: true
packages: [podman, git, make, rsync, xorriso, jq, tar]
runcmd:
  - [systemctl, enable, --now, podman.socket]
EOF

virt-install \
  --name "$name" \
  --memory 8192 --vcpus 6 \
  --cpu host-passthrough \
  --import --disk "path=$disk,format=qcow2,bus=virtio" \
  --os-variant fedora-unknown \
  --network network=default,model=virtio \
  --graphics none \
  --cloud-init "user-data=$ud" \
  --noautoconsole
echo "created $name; ssh builder@\$(scripts/vm-ip.sh $name) once cloud-init finishes (~1-2 min)"
