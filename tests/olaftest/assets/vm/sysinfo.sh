#!/bin/sh
# Main terminal in `make screenshots`: fastfetch (in the image), or a short summary.
clear
if command -v fastfetch >/dev/null; then
  fastfetch
else
  . /etc/os-release
  c='\033[1;36m' n='\033[0m'
  printf "\n  ${c}%s${n}@%s\n  ---------------\n" "$USER" "$(hostname)"
  printf "  ${c}OS${n}      %s\n" "$PRETTY_NAME"
  printf "  ${c}Kernel${n}  %s\n" "$(uname -r)"
  printf "  ${c}WM${n}      %s\n" "$(sway --version)"
  printf "  ${c}Uptime${n}  %s\n" "$(uptime -p)"
  printf "\n  (fastfetch ships in the image)\n"
fi
exec bash
