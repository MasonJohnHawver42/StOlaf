#!/usr/bin/env bash
# Screenshot the desktop UI running in the VM (grim over ssh) into a folder.
# Uses empty workspace 9; the terminals it opens (app_id olafshot) are closed again.
# usage: tests/olaftest/assets/vm/shots.sh <ssh target> [out dir, default plan/shots] [wallpaper image]
# A wallpaper (e.g. for side-by-side comparisons) is shown only while shooting; the
# normal one is put back afterwards, even on error.
set -euo pipefail
target=$1
out=${2:-plan/shots}
wall=${3:-${WALLPAPER:-}}
mkdir -p "$out"

# run a command in the VM's sway session
vm() {
  ssh "$target" "export SWAYSOCK=\$(ls -t /run/user/\$(id -u)/sway-ipc.*.sock 2>/dev/null | head -1) \
    WAYLAND_DISPLAY=\$(ls /run/user/\$(id -u)/ | grep -E '^wayland-[0-9]+\$' | head -1) \
    PATH=\$HOME/.local/bin:\$PATH; $1"
}
# shot <name> [delay]: grab the screen into $out/<name>.png
shot() {
  vm "sleep ${2:-2}; grim /tmp/olafshot.png"
  scp -q "$target:/tmp/olafshot.png" "$out/$1.png"
  echo "  $out/$1.png"
}
poke() { vm "olafpoke $1"; }

vm '[ -n "$SWAYSOCK" ]' || { echo "sway is not running in the VM (log in first)" >&2; exit 1; }
vm 'command -v grim olafbar >/dev/null' || { echo "need grim + olafbar in the VM (make widget vm-push)" >&2; exit 1; }
busy=$(vm "swaymsg -t get_tree | python3 -c 'import json,sys
def wins(n): return (1 if n.get(\"pid\") else 0) + sum(wins(c) for c in n.get(\"nodes\", []) + n.get(\"floating_nodes\", []))
def find(n):
    if n.get(\"type\") == \"workspace\" and n.get(\"name\") == \"9\": return wins(n)
    return sum(find(c) for c in n.get(\"nodes\", []))
print(find(json.load(sys.stdin)))'")
[ "$busy" = 0 ] || { echo "workspace 9 has windows; move them first" >&2; exit 1; }
back=$(vm "swaymsg -t get_workspaces | python3 -c 'import json,sys; print(next(w[\"name\"] for w in json.load(sys.stdin) if w[\"focused\"]))'")

if [ -n "$wall" ]; then
  [ -f "$wall" ] || { echo "no such wallpaper: $wall" >&2; exit 1; }
  ext=${wall##*.}
  scp -q "$wall" "$target:/tmp/olafshotwall.$ext"
  trap 'vm "olafwallpaper" || true' EXIT
  vm "swaymsg -q output '*' bg /tmp/olafshotwall.$ext fill"
fi

echo "bar + panels (workspace 9)"
vm 'swaymsg -q workspace number 9; olaflayout set tile'
shot desktop
for p in launcher control layout workspaces overview themes sound wifi bluetooth battery keys shot; do
  poke "$p"; shot "$p"; poke "$p"; sleep 0.5
done
vol=$(vm "wpctl get-volume @DEFAULT_AUDIO_SINK@ | cut -d' ' -f2")
vm 'wpctl set-volume @DEFAULT_AUDIO_SINK@ 0.62; olafpoke osd-volume'
shot osd 0.7
vm "wpctl set-volume @DEFAULT_AUDIO_SINK@ $vol"

echo "terminals in the fibonacci layout"
vm 'olaflayout set dwindle'
# first window = the big one: fastfetch; then a few more to fill the spiral
scp -q "$(dirname "$0")/sysinfo.sh" "$target:/tmp/olafsysinfo.sh"
vm "swaymsg -q exec 'foot --app-id=olafshot sh /tmp/olafsysinfo.sh'; sleep 1.2"
vm "swaymsg -q exec 'foot --app-id=olafshot top -d 2'; sleep 0.8"
vm "swaymsg -q exec 'foot --app-id=olafshot sh -c \"ls -l --color=always /etc/sway; exec bash\"'; sleep 0.8"
vm "swaymsg -q exec 'foot --app-id=olafshot'; sleep 0.8"
shot terminals 1.5
vm "swaymsg -q '[app_id=olafshot]' kill"
vm 'olaflayout set tile'

echo "settings pages"
vm 'pgrep -x olafsettings >/dev/null && echo running' | grep -q running && had_settings=1 || had_settings=0
if [ "$had_settings" = 1 ]; then
  vm 'swaymsg -q "[app_id=olafsettings] move to workspace number 9; workspace number 9"'
else
  # full path: an old session's sway may not have ~/.local/bin on its PATH
  vm 'rm -f "/run/user/$(id -u)/olafsettings.sock"   # stale: no settings process is running
      swaymsg -q exec "$(command -v olafsettings) --page layouts"
      for i in 1 2 3 4 5 6 7 8 9 10; do [ -S "/run/user/$(id -u)/olafsettings.sock" ] && break; sleep 0.5; done'
fi
sock_ok='[ -S "/run/user/$(id -u)/olafsettings.sock" ]'
vm "$sock_ok" || { echo "olafsettings did not start" >&2; exit 1; }
for pg in layouts wifi bluetooth sound power display appearance guide; do
  # only ever hand the page to the running window; never start a second one over ssh
  vm "$sock_ok && timeout 5 olafsettings --page $pg"
  shot "settings-$pg" 1.2
done
[ "$had_settings" = 1 ] || vm 'swaymsg -q "[app_id=olafsettings] kill"'

vm "swaymsg -q workspace '$back'"
echo "done: $(ls "$out" | wc -l) files in $out"
