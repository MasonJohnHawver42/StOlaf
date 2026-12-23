#!/usr/bin/env bash
# Full install test, like a real machine: a VM boots the installer ISO as a USB STICK,
# installs onto its disk, powers off; the stick is pulled; the VM boots the installed
# system with a virtual 3D GPU; checks run over ssh. No sudo (libvirt group + rootless tools).
#
#   tests/vm-install.sh [windows|empty] [iso]
#     windows (default): the disk looks like a Windows laptop (ESP + MSR + NTFS with a
#                        marker file + a fake Windows boot manager) with free space after it;
#                        Windows must survive untouched.
#     empty:             a blank disk.
#     iso:               default build/olafcitrissurfer/<TAG>/install-test.iso (`make iso-test`)
#   GPU=2d tests/vm-install.sh   to use a 2D virtio GPU (software rendering in the guest)
#
# The VM (olafcitrissurfertest, or $OLAF_VM) is left running for tests/vm-features.sh; remove it with
# `virsh -c qemu:///system destroy olafcitrissurfertest; virsh -c qemu:///system undefine --nvram olafcitrissurfertest`.
set -euo pipefail
cd "$(dirname "$0")/.."
export LIBVIRT_DEFAULT_URI=qemu:///system
case=${1:-windows}
de=olaf${DE:-citrissurfer}
tag=${TAG:-$(scripts/version.sh next $de)test}
iso=${2:-build/$de/$tag/install-test.iso}
name=${OLAF_VM:-${de}test}   # OLAF_VM: another VM name, so the usual test VM is left alone
pool=/var/lib/libvirt/images/olaf
disk=$pool/$name.qcow2
windisk() { PYTHONPATH=tests python3 -m olaftest.windisk "$@"; }
log() { printf '[vm-install %s] %s\n' "$(date +%H:%M:%S)" "$*"; }
fail() { log "FAIL: $*"; exit 1; }
[ -f "$iso" ] || fail "no ISO at $iso (make iso-test TEST=1)"

work=$(mktemp -d); trap 'rm -rf -- "$work"' EXIT
if [ -n "${RESUME:-}" ]; then   # RESUME=1: skip disk + install, re-run the checks on the installed VM
  virsh destroy "$name" >/dev/null 2>&1 || true
else
if virsh dominfo "$name" >/dev/null 2>&1; then
  log "removing the previous $name"
  virsh destroy "$name" >/dev/null 2>&1 || true
  virsh undefine "$name" --nvram >/dev/null
fi

# ---------------------------------------------------------------- the disk
# windows: GPT with ESP 260M | MSR 16M | "Windows" NTFS 4G | free space (Linux goes here)
# (tests/olaftest/windisk.py, shared with the click-through install test)
if [ "$case" = windows ]; then windisk make "$disk"; else windisk empty "$disk"; fi
rm -f "$pool/$name.iso"; cp "$iso" "$pool/$name.iso"   # rm: libvirt may own the old copy
log "disk: $case; ISO: $iso as a USB stick"

# ---------------------------------------------------------------- install (from "USB")
if [ "${GPU:-3d}" = 3d ]; then
  video=(--video virtio,accel3d=yes --graphics spice,gl.enable=yes,listen=none)
else
  video=(--video virtio --graphics spice)
fi
virt-install --name "$name" --boot uefi --memory 6144 --vcpus 4 --cpu host-passthrough \
  --disk "path=$disk,format=qcow2,bus=virtio,boot.order=2" \
  --disk "path=$pool/$name.iso,device=disk,bus=usb,readonly=on,removable=on,boot.order=1" \
  --os-variant fedora-unknown --network network=default,model=virtio \
  "${video[@]}" --channel spicevmc --sound ich9 --noautoconsole \
  --import --events on_reboot=restart,on_poweroff=destroy >/dev/null
# (--import: no virt-install "install phase", which would treat the firmware's first-boot
#  reset as the end of the install; only the kickstart's poweroff stops the VM)
log "installer running (unattended test kickstart); waiting for it to power off"
sleep 60                                      # past the firmware reset
for _ in $(seq 1 240); do                     # up to 60 min
  sleep 15
  [ "$(virsh domstate "$name")" = "shut off" ] && break
done
[ "$(virsh domstate "$name")" = "shut off" ] || fail "installer did not finish in 60 min"
log "install finished"
fi

# ---------------------------------------------------------------- Windows untouched?
if [ "$case" = windows ]; then
  windisk check "$disk" || fail "Windows partitions changed"
  log "OK: Windows partitions, boot manager and files are untouched; Fedora boot files added to the ESP"
fi

# ---------------------------------------------------------------- boot the installed system
usb=$(virsh domblklist "$name" --details | awk -v f="$pool/$name.iso" '$4==f {print $3}')
[ -z "$usb" ] || virsh detach-disk "$name" "$usb" --config >/dev/null
log "USB stick removed; booting the installed system"
virsh start "$name" >/dev/null
ip=
for _ in $(seq 1 60); do sleep 5; ip=$(scripts/vm-ip.sh "$name" 2>/dev/null) && break; done
[ -n "$ip" ] || fail "installed system got no IP"
ssh_vm() { ssh -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o LogLevel=ERROR -o ConnectTimeout=5 -o BatchMode=yes "olaf@$ip" "$@"; }
for _ in $(seq 1 60); do ssh_vm true 2>/dev/null && break; sleep 5; done
ssh_vm true || fail "no ssh to olaf@$ip"
log "installed system up at $ip"

ssh_vm 'bash -s' <<'EOF' || fail "checks in the installed system"
fail=0
ok() { echo "  ok: $*"; }; bad() { echo "  FAIL: $*"; fail=1; }
grep -qw nomodeset /proc/cmdline && bad "kernel still has nomodeset: $(cat /proc/cmdline)" || ok "no nomodeset on the kernel command line"
ls /dev/dri/renderD* >/dev/null 2>&1 && ok "GPU render node: $(ls /dev/dri/renderD* | tr '\n' ' ')" || bad "no /dev/dri/renderD* (no GPU driver)"
echo olaf | sudo -S -p '' true 2>/dev/null && ok "olaf can sudo" || bad "olaf cannot sudo"
img=$(echo olaf | sudo -S -p '' bootc status --format json 2>/dev/null | python3 -c 'import json,sys; print(json.load(sys.stdin)["status"]["booted"]["image"]["image"]["image"])' 2>/dev/null)
[ -n "$img" ] && ok "bootc image: $img" || bad "bootc status unreadable"
systemctl is-active -q greetd && ok "greetd (login screen) running" || bad "greetd not running"
failed=$(systemctl --failed --no-legend --plain | awk '{print $1}' | tr '\n' ' ')
[ -z "$failed" ] && ok "no failed system services" || bad "failed services: $failed"
for b in olafbar olafsettings sway virsh podman lspci nautilus gnome-system-monitor; do command -v $b >/dev/null || bad "missing $b"; done
command -v steam >/dev/null && echo "  note: steam present (full build)" || ok "test build: no steam/code"
exit $fail
EOF
log "PASS ($case disk, GPU=${GPU:-3d}); VM $name left running at $ip for tests/vm-features.sh"
