#!/usr/bin/env bash
# Pure-Python libraries for the test suite (pytest) and the website (Jinja), without
# touching the system Python: pinned files are fetched once from PyPI into build/wheels,
# checked against their sha256, and unpacked into build/pylib (used via PYTHONPATH).
# usage: scripts/pylib.sh            (prints the PYTHONPATH entry; safe to call often)
set -euo pipefail
cd "$(dirname "$0")/.."
lib=build/pylib wheels=build/wheels
# name/version/sha256 of py3-none-any wheels (markupsafe: its sdist, pure-Python fallback)
pins=(
  "pytest/9.2.0/07acdcf88ec174f907dc01af70bf52d49b014bbab03faeeade31c96b18c2e588"
  "pluggy/1.7.0/7dd7b0d8832ba3cb632c306926ded123429211b83641b35dc5c41ad2d34f9bec"
  "iniconfig/2.3.1/9121e2c1fdb355232495be3194c8dfe87ccc2d5dee45947b78e68f499790d7a7"
  "packaging/26.4/81383611a09c1bc0b08b76e0fd5829d7c6824c65b27a6aee339da133f4233ea2"
  "exceptiongroup/1.3.2/41c6a70dfec22050d3d8b43386b059a4dc0bca3f3d40a40971cb206fff1785af"
  "tomli/2.5.0/32a7b79ac57a2e83670ce329ccf675798bc5a2094783a63676866b70503f2e2b"
  "pygments/2.21.1/25abec17e464ad42ce80606a0f2f9d9097c59868e168ec41f28620c1d74f15e6"
  "typing_extensions/4.16.0/481caa481374e813c1b176ada14e97f1f67a4539ce9cfeb3f350d78d6370c2e8"
  "jinja2/3.1.6/85ece4451f492d0c13c5dd7c13a64681a86afae63a5f347908daf103ce6d2f67"
  "markupsafe/3.0.4/2e9ad7dd851bf45fab9f75cbff4cb493fee9979e8d8c7c9c3ee119022518edd6"
)
stamp=$(printf '%s\n' "${pins[@]}" | sha256sum | cut -c1-16)
if [ "$(cat "$lib/.ok" 2>/dev/null)" != "$stamp" ]; then
  mkdir -p "$wheels"
  rm -rf "$lib" && mkdir -p "$lib"
  for pin in "${pins[@]}"; do
    IFS=/ read -r name ver sum <<<"$pin"
    if [ "$name" = markupsafe ]; then file="$wheels/$name-$ver.tar.gz" want=tar.gz; else file="$wheels/$name-$ver-py3-none-any.whl" want=none-any.whl; fi
    if [ ! -f "$file" ]; then
      url=$(curl -fsS "https://pypi.org/pypi/$name/$ver/json" | python3 -I -c 'import json,sys;w=sys.argv[1];print(next(u["url"] for u in json.load(sys.stdin)["urls"] if u["filename"].endswith(w)))' "$want")
      curl -fsSL -o "$file" "$url"
    fi
    echo "$sum  $file" | sha256sum -c --quiet - >&2 || { echo "pylib.sh: checksum mismatch for $file" >&2; rm -f "$file"; exit 1; }
    case $file in
      *.whl) python3 -I -m zipfile -e "$file" "$lib/" ;;
      *.tar.gz) tar -xzf "$file" -C "$lib" --strip-components=2 "$name-$ver/src/$name" ;;
    esac
  done
  echo "$stamp" > "$lib/.ok"
fi
echo "$PWD/$lib"
