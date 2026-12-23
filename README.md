# St. Olaf

*St. Olaf's Linux, Atomic Fedora*

Fedora desktop distributed as a [bootc](https://bootc-dev.github.io/bootc/) container image. Base: [Fedora Atomic](https://fedoraproject.org/atomic-desktops/). Window manager: [Sway](https://swaywm.org). Compositor: [SwayFX](https://github.com/WillPower3309/swayfx). Desktop UI: Rust, [iced](https://iced.rs). x86_64 only.

## Contents

| Component | Details |
|---|---|
| Layouts | 12: master/stack, bottom stack, Fibonacci, centered, middle, grid, columns, rows, monocle, stacked, floating, manual. Selected per workspace (`Super+\`). |
| Bar (`olafbar`) | Layer-shell bar: workspaces, layout picker, clock, Wi-Fi / Bluetooth / sound / battery drop-downs. |
| Control Center | Wi-Fi, Bluetooth, volume, brightness, power profile. |
| Launcher | `Super+Space`. Apps, Settings pages, layouts, power actions, calculator. |
| Clipboard history | `Super+V`. Text, images, files. |
| Overview | `Super+O`. All workspaces. |
| Cheat sheet | `Super+/`. All shortcuts. |
| Settings (`olafsettings`) | Tiled window, single instance. Pages: Layouts, Wi-Fi, Bluetooth, Sound, Power, Display, Appearance, Keyboard Guide. |
| Themes | 7: Dark (default), Light, Retro, Teton, Nidaros, Waterton, Geiranger. One TOML file each: colors, glass, blur, corners, gaps. |
| Apps | Firefox, GNOME Files, GNOME System Monitor, foot, Steam, VS Code. USB automount (udiskie). |

## Install

1. Write `install.iso` to a USB stick.
2. Boot it (HP: **Esc**, then **F9**).
3. Standard Fedora Anaconda installer: disk, user, timezone.

Dual boot with Windows:
- Before installing: back up the BitLocker recovery key, run `powercfg /h off`, shrink C: and leave the space unallocated.
- In Anaconda: use only the free space. Do not use "Reclaim space" while Windows is on the disk.

From an existing Fedora bootc system:

```sh
sudo bootc switch docker.io/mjh0x333/olafcitrissurfer:latest
```

## Update

```sh
sudo bootc upgrade     # newest image, applied on reboot
sudo bootc rollback    # previous image
```

`/usr` is read-only. `$HOME`, Flatpaks and containers persist across updates.

Custom packages: derive an image.

```Dockerfile
FROM docker.io/mjh0x333/olafcitrissurfer:latest
RUN dnf -y install <packages>
```

```sh
sudo podman build -t localhost/mine .
sudo bootc switch --transport containers-storage localhost/mine
```

## Shortcuts

| Keys | Action |
|---|---|
| `Super+Enter` | terminal |
| `Super+Space` / `Super+D` | launcher |
| `Super+Q` | close window |
| `Super+1…9` | workspace |
| `Super+\` | layout picker |
| `Super+[` / `Super+]` | cycle layouts |
| `Super+V` | clipboard history |
| `Super+O` | overview |
| `Super+,` | Settings |
| `Super+E` / `Super+B` | Files / Firefox |
| `Super+Esc` | lock |
| `Super+Shift+E` | log out / power |
| `Print` | region screenshot to clipboard |
| `Super+/` | full list |

## Modifying the desktop UI

Source is installed at `/usr/share/olaf/src`, with cargo and build dependencies.

```sh
olafdev src      # copy source to ~/src/olafwidget
olafdev          # cargo build --release -> ~/.local/bin, restart bar
olafdev reset    # revert to image binaries
```

## Build

Images: podman + bootc-image-builder. Root is required only inside the builder VM. Rust builds in a `rust:1-bookworm` container.

```sh
make build        # olafbase + olafcitrissurfer
make iso          # build/olafcitrissurfer/<version>/install.iso
make qcow2 vm     # VM disk, boot in KVM
make widget       # Rust UI -> build/widget/
make check        # pytest suite
make help         # all targets
```

```
overlay/base/              olafbase: Fedora bootc, network, firmware, audio, power, podman, libvirt
overlay/de/citrissurfer/   olafcitrissurfer: SwayFX, desktop UI, apps
widget/                    Rust + iced: olafbar, olafsettings, olafctl
site/                      website (make site)
tests/                     pytest (make check)
scripts/                   builder VM, publishing, VM helpers
```

## Credits

St. Olaf (Olaf II of Norway, c. 995–1030) imagery is public-domain historical art. Licenses:
- Wallpapers: `overlay/de/citrissurfer/files/usr/share/backgrounds/olaf/CREDITS`
- Website: `site/CREDITS`

Not affiliated with any church, college or brewery.
