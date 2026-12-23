# St. Olaf

*St. Olaf's Linux, Atomic Fedora*

Fedora desktop distributed as a [bootc](https://bootc-dev.github.io/bootc/) container image. Base: [Fedora Atomic](https://fedoraproject.org/atomic-desktops/). Window manager: [Sway](https://swaywm.org). Compositor: [SwayFX](https://github.com/WillPower3309/swayfx). Desktop UI: Rust, [iced](https://iced.rs). x86_64 only.

Website: [masonhawver.com/stolaf](https://masonhawver.com/stolaf)

![Nidaros theme: fastfetch, vim and htop](site/docs/readme/nidaros-rice.jpg)

<p align="center"><img src="site/docs/readme/throne.gif" width="480" alt="St. Olaf steps off the altar frontal and splits the desktop into a Fibonacci layout"></p>

| | |
|---|---|
| ![Teton theme, Fibonacci layout](site/docs/readme/teton-layout-dwindle.jpg) | ![Dark theme, launcher](site/docs/readme/dark-launcher.jpg) |
| ![Light theme, Settings](site/docs/readme/light-settings.jpg) | ![Geiranger theme, Control Center](site/docs/readme/geiranger-control.jpg) |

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
