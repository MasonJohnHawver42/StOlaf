#!/usr/bin/env bash
# Each image's version is one line in its own folder:
#   olafbase      -> overlay/base/version.txt
#   olaf<de>      -> overlay/de/<de>/version.txt   (e.g. olafcitrissurfer)
# Each build bumps the last number; "roll" (only when asked) bumps the middle or first.
#   version.sh get  <image>   current version
#   version.sh next <image>   what the next build will be (last number + 1), no change
#   version.sh set  <image> <x.y.z>
set -euo pipefail
root=$(dirname "$0")/..
cmd=$1 img=$2
case $img in
  olafbase) f=$root/overlay/base/version.txt ;;
  olaf*)    f=$root/overlay/de/${img#olaf}/version.txt ;;
  *) echo "unknown image '$img'" >&2; exit 1 ;;
esac
[ -f "$f" ] || { echo "no $f" >&2; exit 1; }
cur=$(head -1 "$f" | tr -d '[:space:]')
case $cmd in
  get)  echo "$cur" ;;
  next) IFS=. read -r a b c <<<"$cur"; echo "$a.$b.$((c+1))" ;;
  set)  echo "$3" > "$f" ;;
  *) echo "usage: version.sh get|next|set <image> [x.y.z]" >&2; exit 2 ;;
esac
