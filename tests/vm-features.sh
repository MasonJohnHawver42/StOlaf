#!/usr/bin/env bash
# Desktop features in the VM that tests/vm-install.sh installed (olafcitrissurfertest):
# GPU, simulated Wi-Fi and Bluetooth, then screenshots of the bar, every popup and every
# Settings page into tests/screenshots/<tag>/ as proof.
#
# Test-only changes, made in the VM (never in the image):
#   - greetd logs olaf straight into the desktop (initial_session)
#   - `bootc usr-overlay` (until reboot) + kernel-modules-internal (mac80211_hwsim: virtual
#     Wi-Fi radios) and hostapd/dnsmasq: one radio is an access point "OlafTestNet"
#   - btvirt (BlueZ's virtual controllers) for Bluetooth, if available
set -euo pipefail
cd "$(dirname "$0")/.."
export LIBVIRT_DEFAULT_URI=qemu:///system
de=olaf${DE:-citrissurfer}
tag=${TAG:-$(scripts/version.sh next $de)test}
name=${OLAF_VM:-${de}test}   # OLAF_VM: another VM name, so the usual test VM is left alone
out=tests/screenshots/$tag
log() { printf '[vm-features %s] %s\n' "$(date +%H:%M:%S)" "$*"; }
fail() { log "FAIL: $*"; exit 1; }

ip=$(scripts/vm-ip.sh "$name") || fail "VM $name not running (tests/vm-install.sh first)"
ssh-keygen -R "$ip" >/dev/null 2>&1 || true
ssh-keyscan -T 5 "$ip" 2>/dev/null >> "$HOME/.ssh/known_hosts"
t=olaf@$ip
v() { ssh -o BatchMode=yes -o ConnectTimeout=5 "$t" "$@"; }
envs='export SWAYSOCK=$(ls -t /run/user/$(id -u)/sway-ipc.*.sock 2>/dev/null | head -1) WAYLAND_DISPLAY=$(ls /run/user/$(id -u)/ | grep -E "^wayland-[0-9]+$" | head -1)'
S() { v "echo olaf | sudo -S -p '' sh -c $(printf '%q' "$1")"; }   # root in the VM

# ---------------------------------------------------------------- log into the desktop
log "autologin olaf into the desktop (test VM only)"
S 'grep -q initial_session /etc/greetd/config.toml || printf "\n[initial_session]\ncommand = \"olafswaysession\"\nuser = \"olaf\"\n" >> /etc/greetd/config.toml; rm -f /run/greetd.run; systemctl restart greetd'
# (restarting greetd leaves the old session's socket behind: wait until a sway answers)
sleep 3
for _ in $(seq 1 30); do v "$envs; swaymsg -t get_version" >/dev/null 2>&1 && break; sleep 2; done
v "$envs; swaymsg -t get_version" >/dev/null 2>&1 || fail "sway did not start"
sleep 6   # bar + wallpaper
v 'pkill -x swayidle' || true   # test VM: no idle lock in the middle of the screenshots
log "sway is running"

# ---------------------------------------------------------------- GPU
# virgl = the VM's 3D GPU (rendered on the host's GPU); sway + the bar must draw through the
# render node, not the software renderer
S 'journalctl -k -b | grep -q "features: +virgl"' && log "GPU: virtio-gpu with 3D (virgl)" || log "GPU: no virgl (2D / software rendering)"
for p in sway olafbar; do
  S "ls -l /proc/\$(pgrep -xo $p)/fd | grep -q renderD" && log "  $p renders on the GPU" || log "  $p: software rendering"
done

# ---------------------------------------------------------------- Wi-Fi (simulated)
log "Wi-Fi: virtual radios + access point OlafTestNet"
S 'bootc usr-overlay >/dev/null 2>&1 || true
   rpm -q hostapd >/dev/null 2>&1 || dnf -y -q install "kernel-modules-internal-$(uname -r)" hostapd dnsmasq >/dev/null 2>&1
   modprobe mac80211_hwsim radios=2' || log "  (could not set up simulated Wi-Fi)"
wifi_ok=0
if v 'ls /sys/class/net | grep -q wlan1'; then
  S 'pkill -x hostapd; [ -f /tmp/olafdnsmasq.pid ] && kill $(cat /tmp/olafdnsmasq.pid); sleep 1   # a re-run
     nmcli dev set wlan1 managed no
     ip addr add 10.42.99.1/24 dev wlan1 2>/dev/null; ip link set wlan1 up
     cat > /tmp/olafap.conf <<EOF
interface=wlan1
driver=nl80211
ssid=OlafTestNet
hw_mode=g
channel=6
wpa=2
wpa_passphrase=olaftest123
wpa_key_mgmt=WPA-PSK
rsn_pairwise=CCMP
EOF
     firewall-cmd -q --zone=trusted --add-interface=wlan1   # DHCP to the test client
     for i in 1 2 3 4 5; do sleep 2; hostapd -B /tmp/olafap.conf >/dev/null && break; done   # NM lets go of wlan1 slowly
     pgrep -x hostapd >/dev/null
     dnsmasq --interface=wlan1 --bind-interfaces --dhcp-range=10.42.99.10,10.42.99.50,12h --port=0 --pid-file=/tmp/olafdnsmasq.pid' \
    && wifi_ok=1
fi
[ $wifi_ok = 1 ] && log "  access point up" || log "  Wi-Fi simulation not available"

# ---------------------------------------------------------------- Bluetooth (simulated)
log "Bluetooth: virtual controllers"
bt_ok=0
if S 'command -v btvirt >/dev/null || dnf -y -q install bluez-deprecated >/dev/null 2>&1 || true; command -v btvirt' >/dev/null 2>&1; then
  S 'modprobe hci_vhci 2>/dev/null; (setsid btvirt -l2 >/tmp/btvirt.log 2>&1 &); sleep 3; systemctl restart bluetooth; sleep 2' || true
  v 'bluetoothctl list' | grep -q Controller && bt_ok=1
fi
[ $bt_ok = 1 ] && log "  $(v 'bluetoothctl list' | wc -l) virtual controller(s)" || log "  Bluetooth simulation not available (no btvirt)"

# ---------------------------------------------------------------- screenshots
mkdir -p "$out"
log "screenshots -> $out"
# (nmcli over ssh is not a local session, so polkit says no: the test's own nmcli runs as root;
#  in the desktop session the bar is allowed)
if [ $wifi_ok = 1 ]; then S 'nmcli dev wifi rescan; sleep 6; nmcli -f SSID,SIGNAL,SECURITY dev wifi list' | sed 's/^/  /' || true; fi
tests/olaftest/assets/vm/shots.sh "$t" "$out"

if [ $wifi_ok = 1 ]; then
  log "Wi-Fi: connect to OlafTestNet (as the popup would) and shoot the connected state"
  S 'nmcli dev wifi connect OlafTestNet password olaftest123 ifname wlan0' | sed 's/^/  /' || fail "Wi-Fi connect failed"
  v 'ip -4 addr show wlan0 | grep -q 10.42.99.' && log "  connected: wlan0 has a 10.42.99.x address" || fail "Wi-Fi: no DHCP address"
  sleep 3
  v "$envs; olafpoke wifi; sleep 6; grim /tmp/s.png; olafpoke wifi" \
    && scp -q "$t:/tmp/s.png" "$out/wifi-connected.png" && echo "  $out/wifi-connected.png"
fi
if [ $bt_ok = 1 ]; then
  v "$envs; bluetoothctl power on >/dev/null; olafpoke bluetooth; sleep 2; grim /tmp/s.png; olafpoke bluetooth" \
    && scp -q "$t:/tmp/s.png" "$out/bluetooth-on.png" && echo "  $out/bluetooth-on.png"
fi

log "done: $(ls "$out" | wc -l) screenshots in $out"
