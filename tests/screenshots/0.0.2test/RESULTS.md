# 0.0.2test test run (2026-12-21)

Image `docker.io/mjh0x333/olafcitrissurfer:0.0.2test` (TEST=1: no Steam / VS Code), base 0.0.1.
VM `olafcitrissurfertest`: UEFI, 4 vCPU, 6 GB, virtio-gpu with 3D (virgl) + SPICE GL on the host's GTX 1070.

## tests/vm-install.sh windows: PASS
- The installer ISO (`install-test.iso`) boots as a **USB stick** (removable USB disk, boot order 1). GRUB shows "Install olafcitrissurfer (basic graphics)" as the default.
- The disk already holds a Windows-like layout (ESP 260M with `EFI/Microsoft/Boot/bootmgfw.efi`, MSR 16M, NTFS 4G with a marker file). The unattended test kickstart installs into the free space only. The install took about 9 minutes.
- After the install:
  - ESP, MSR and NTFS have the same position, size and type;
  - the Windows boot manager and the NTFS marker are untouched;
  - `EFI/fedora` was added.
  - (The installer re-cased the ESP's GPT name to "EFI System Partition", which is harmless.)
- The installed system:
  - no `nomodeset`;
  - `/dev/dri/renderD128`;
  - `olaf` can sudo;
  - bootc image `docker.io/mjh0x333/olafcitrissurfer:0.0.2test`;
  - greetd running;
  - no Steam or VS Code.
- **Found:** `tuned-ppd.service` failed (wrong SELinux label on `/var/log/tuned`). Fixed for 0.0.2, and the test now checks for failed services.

## tests/vm-features.sh: PASS (Bluetooth not testable yet)
- **Desktop:** SwayFX 0.6 (sway 1.12) started through greetd. The **GPU** is virtio-gpu `+virgl`; sway and olafbar both render through `renderD128` (no software rendering).
- **Wi-Fi:** `mac80211_hwsim` radios, with hostapd running a WPA2 access point "OlafTestNet". It shows up in NetworkManager's scan and in the bar's Wi-Fi popup. Connecting with a password works, and DHCP gave 10.42.99.x (`wifi.png`, `wifi-connected.png`, `settings-wifi.png`, the Control Center tile in `control.png`).
- **Bluetooth:** there's no virtual controller because Fedora has no `btvirt`. The popup and Settings show their "no adapter" state (`bluetooth.png`, `settings-bluetooth.png`).
- **Found and fixed during the run** (in the widgets pushed to the VM, and in 0.0.2):
  - Settings › Wi-Fi said "No Wi-Fi adapter found" while scanning;
  - the battery popup said "On battery 0%" without a battery;
  - the bluetooth and battery popups couldn't be opened from `olafpoke`;
  - Settings looked solid: the default "Window opacity" for Settings and terminals is now 0.80 (was 0.92) in the Dark and Light themes, so the blurred wallpaper shows through (`settings-*.png`). Retro stays solid.

## Screenshots
| File | What |
|---|---|
| desktop | bar + wallpaper |
| launcher, control, layout, workspaces, overview, themes, sound, wifi, bluetooth, battery, keys, shot | each bar popup |
| osd | volume on-screen display |
| terminals | foot windows tiled (fibonacci), fastfetch + top |
| settings-{layouts,wifi,bluetooth,sound,power,display,appearance,guide} | every Settings page |
| wifi-connected | Wi-Fi popup after joining OlafTestNet |
