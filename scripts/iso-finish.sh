#!/usr/bin/env bash
# Finish bootc-image-builder's installer ISO (it has no option for these):
#   - volume label OLAF-S-dvd-x86_64-45 (the USB stick's name; the installer finds its
#     files by this label, so every grub.cfg that names it is changed too)
#   - boot menu: "Install <image> (basic graphics)" first and default (nomodeset: starts
#     on any GPU), then the normal-graphics entry. The installed system does not keep
#     nomodeset (iso.toml's kickstart %post removes it).
# Runs in the builder VM, as root (xorriso, mtools).
#   iso-finish.sh <bib install.iso> <output.iso> <image name>
set -euo pipefail
in=$1 out=$2 name=$3
label=OLAF-S-dvd-x86_64-45
command -v mcopy >/dev/null || dnf -y -q install mtools
command -v xorriso >/dev/null || dnf -y -q install xorriso

old=$(xorriso -indev "$in" -pvd_info 2>/dev/null | awk -F': ' '/^Volume Id/ {gsub(/ /,"",$2); print $2}')
[ -n "$old" ] || { echo "iso-finish: cannot read the volume label of $in" >&2; exit 1; }
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT

# grub.cfg for UEFI (EFI/BOOT), BIOS (boot/grub2), and the copy inside the EFI boot image
xorriso -osirrox on -indev "$in" \
  -extract /EFI/BOOT/grub.cfg "$work/efi.cfg" \
  -extract /boot/grub2/grub.cfg "$work/bios.cfg" \
  -extract /images/efiboot.img "$work/efiboot.img" 2>/dev/null
chmod u+w "$work"/*
mcopy -n -i "$work/efiboot.img" ::/EFI/BOOT/grub.cfg "$work/img.cfg"

for f in efi bios img; do
  python3 - "$work/$f.cfg" "$old" "$label" "$name" <<'PY'
import re, sys
path, old, label, name = sys.argv[1:]
s = open(path).read().replace(old, label)
# the first "Install ..." entry: put a basic-graphics copy of it in front, as the default
m = re.search(r"^menuentry 'Install [^']*'.*?^}\n", s, re.M | re.S)
if m and "basic graphics)" not in s:
    entry = m.group(0)
    normal = re.sub(r"^menuentry '[^']*'", f"menuentry 'Install {name}'", entry, count=1, flags=re.M)
    basic = re.sub(r"^menuentry '[^']*'", f"menuentry 'Install {name} (basic graphics)'", entry, count=1, flags=re.M)
    basic = re.sub(r"^(\s*linux(efi)?\s.*?)( quiet)?$", r"\1 nomodeset\3", basic, count=1, flags=re.M)
    s = s[:m.start()] + basic + normal + s[m.end():]
s = re.sub(r"^set default=.*$", 'set default="0"', s, flags=re.M)
open(path, "w").write(s)
PY
done
mcopy -o -i "$work/efiboot.img" "$work/img.cfg" ::/EFI/BOOT/grub.cfg

rm -f "$out"
xorriso -indev "$in" -outdev "$out" -boot_image any replay \
  -volid "$label" -joliet on \
  -update "$work/efi.cfg" /EFI/BOOT/grub.cfg \
  -update "$work/bios.cfg" /boot/grub2/grub.cfg \
  -update "$work/efiboot.img" /images/efiboot.img \
  -append_partition 2 0xef "$work/efiboot.img" 2>&1 | grep -iE "error|fail|sorry" >&2 || true
[ -s "$out" ] || { echo "iso-finish: no output ISO" >&2; exit 1; }
[ "$(id -u)" = 0 ] && chown "${SUDO_UID:-0}:${SUDO_GID:-0}" "$out"
echo "iso-finish: $out  label=$label  default entry: Install $name (basic graphics)"
