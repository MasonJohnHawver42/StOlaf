#!/usr/bin/env bash
# Live-ricing loop: copy the WM's configs from the repo into the VM user's ~/.config
# and reload sway (which restarts the bar). No image rebuild, no sudo in the VM.
# Mapping: files/etc/sway/* -> ~/.config/sway/, files/etc/xdg/* -> ~/.config/,
#          files/usr/bin/* + build/widget binaries -> ~/.local/bin, files/usr/share/* -> ~/.local/share/
# usage: vm-push.sh <ssh target> <desktop dir, e.g. overlay/de/citrissurfer>
set -euo pipefail
target=$1 wm=$2
files=$(realpath "$wm/files")   # absolute: tar's -C options are cumulative

args=()
[ -d "$files/etc/sway" ] && args+=(-C "$files/etc" sway)
[ -d "$files/etc/xdg" ] && args+=(-C "$files/etc/xdg" .)
[ ${#args[@]} -gt 0 ] || { echo "nothing to push in $files/etc/{sway,xdg}" >&2; exit 1; }

tar -cf - "${args[@]}" \
  | ssh "$target" 'mkdir -p ~/.config && tar -C ~/.config -xf -'

# helper scripts (files/usr/bin/*) -> ~/.local/bin
if [ -d "$files/usr/bin" ]; then
  tar -C "$files/usr/bin" -cf - . | ssh "$target" 'mkdir -p ~/.local/bin && tar -C ~/.local/bin -xf -'
  # greetd sources ~/.profile at login; make sure ~/.local/bin is on the session PATH
  ssh "$target" 'bash -s' <<'EOF'
grep -qs 'olaf: local bin' ~/.profile && exit 0
cat >> ~/.profile <<'P'
# olaf: local bin (added by vm-push)
case ":$PATH:" in *":$HOME/.local/bin:"*) ;; *) PATH="$HOME/.local/bin:$PATH" ;; esac
export PATH
P
echo "added ~/.local/bin to PATH in ~/.profile -> log out and back in once"
EOF
fi

# data (wallpaper, ...) -> ~/.local/share
if [ -d "$files/usr/share" ]; then
  tar -C "$files/usr/share" -cf - . | ssh "$target" 'mkdir -p ~/.local/share && tar -C ~/.local/share -xf -'
fi

# Rust UI from `make widget` (glibc 2.36 build, runs on the VM's newer glibc)
widget=$(realpath "$(dirname "$0")/../build/widget")
if [ -x "$widget/olafbar" ]; then
  tar -C "$widget" -cf - olafbar olafsettings olafctl | ssh "$target" 'mkdir -p ~/.local/bin && tar -C ~/.local/bin -xf -'
  echo "pushed olafbar + olafsettings + olafctl"
fi
# assets: app tiles, icons, and the shipped themes (themes/<name>/<name>.toml + their icons and
# wallpapers); the image has them in /usr/share/olaf/assets
if [ -d "$widget/assets" ]; then
  tar -C "$widget/assets" -cf - . | ssh "$target" 'mkdir -p ~/.local/share/olaf/assets && tar -C ~/.local/share/olaf/assets -xf -'
fi

ssh "$target" '
  export SWAYSOCK=$(ls -t /run/user/$(id -u)/sway-ipc.*.sock 2>/dev/null | head -1)
  [ -n "$SWAYSOCK" ] || { echo "sway not running in VM (log in first)"; exit 1; }
  export PATH="$HOME/.local/bin:$PATH"
  # a session started before ~/.local/bin was on PATH cannot find our commands:
  # point the pushed config at them directly (no-op once you have re-logged in)
  # whole command words only (not tick payloads like olaflayout:move:left)
  sed -i -E "s#([ ])(olaf(poke|barlaunch|wallpaper|layout|settings|swayguide|idle|dev))([ ;]|\$)#\1$HOME/.local/bin/\2\4#g" ~/.config/sway/config
  # a Settings window still running an older binary (the image one, or one replaced by
  # this push) would write the old theme code back on its next Apply: close it
  for pid in $(pgrep -f "^[^ ]*olafsettings( |$)"); do
    [ "$(readlink /proc/$pid/exe)" = "$HOME/.local/bin/olafsettings" ] || kill "$pid"
  done
  command -v olafsettings >/dev/null && olafsettings --apply-theme
  # the layout daemon is single-instance (lock file), so a reload alone keeps the old
  # code running: stop it by its exact command line and let sway start the new one
  for pid in $(pgrep -f "^/usr/bin/python3 .*/olaflayout daemon$"); do kill "$pid"; done
  sleep 0.3
  swaymsg reload >/dev/null && echo "pushed + sway reloaded"
  command -v makoctl >/dev/null && makoctl reload 2>/dev/null || true
'
