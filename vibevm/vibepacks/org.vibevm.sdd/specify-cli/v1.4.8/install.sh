#!/bin/sh
set -eu
: "${VIBE_SOURCES:?missing sources}" "${VIBE_OUT:?missing output}"

source=$(find "$VIBE_SOURCES/source" -name pyproject.toml -type f -print | head -n 1)
source=${source:+${source%/*}}
uv=$(find "$VIBE_SOURCES/uv" -type f -name uv -print | head -n 1)
[ -n "$source" ] && [ -n "$uv" ] || { printf '%s\n' 'Missing Spec Kit source or uv binary' >&2; exit 1; }

python=""
for candidate in python3 python; do
    if found=$(command -v "$candidate" 2>/dev/null); then
        if "$found" -c 'import sys; raise SystemExit(0 if sys.version_info >= (3, 11) else 1)' 2>/dev/null; then
            python="$found"
            break
        fi
    fi
done
[ -n "$python" ] || { printf '%s\n' 'Spec Kit 1.4.8 requires Python 3.11 or newer on PATH' >&2; exit 1; }

lib="$VIBE_OUT/lib/specify-cli"
mkdir -p "$lib" "$VIBE_OUT/bin"

UV_NO_CONFIG=1 UV_PYTHON_DOWNLOADS=never "$uv" venv --python "$python" "$lib/.venv"
UV_NO_CONFIG=1 UV_PYTHON_DOWNLOADS=never "$uv" pip install --python "$lib/.venv/bin/python" --no-cache "$source"

cat > "$lib/entry.py" <<'ENTRY'
import sys
from specify_cli import main

if __name__ == "__main__":
    sys.argv[0] = "specify"
    sys.exit(main())
ENTRY

cat > "$VIBE_OUT/bin/specify" <<'LAUNCH'
#!/bin/sh
set -eu
root=$(CDPATH= cd -- "$(dirname -- "$0")/../lib/specify-cli" && pwd)
exec "$root/.venv/bin/python" "$root/entry.py" "$@"
LAUNCH
chmod 755 "$VIBE_OUT/bin/specify"
