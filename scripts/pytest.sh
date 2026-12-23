#!/usr/bin/env bash
# Run the olaf test suite (tests/test_*.py, helpers in tests/olaftest) with pytest from
# build/pylib (scripts/pylib.sh: pinned, checksummed, nothing installed on this PC).
# usage: scripts/pytest.sh [pytest arguments]
set -euo pipefail
cd "$(dirname "$0")/.."
lib=$(scripts/pylib.sh)
export PYTHONPATH="$lib:$PWD/tests" PYTHONDONTWRITEBYTECODE=1
exec python3 -m pytest -p no:cacheprovider "$@"
