#!/bin/sh
set -eu
: "${VIBE_SOURCES:?missing sources}" "${VIBE_OUT:?missing output}"
source=$(find "$VIBE_SOURCES/source" -name pyproject.toml -type f -print | while IFS= read -r f; do [ -f "${f%/*}/uv.lock" ] && { printf '%s\n' "${f%/*}"; break; }; done)
uv=$(find "$VIBE_SOURCES/uv" -type f -name uv -print | while IFS= read -r f; do printf '%s\n' "$f"; break; done)
[ -n "$source" ] && [ -n "$uv" ] || { printf '%s\n' 'Missing source or uv' >&2; exit 1; }
command -v python3.14 >/dev/null || { printf '%s\n' 'Hermes requires system CPython 3.14' >&2; exit 1; }
mkdir -p "$VIBE_OUT/lib/hermes" "$VIBE_OUT/bin"
cp -a "$source/." "$VIBE_OUT/lib/hermes/"
project="$VIBE_OUT/lib/hermes"
printf '%s\n' '{"commit":"8fc0374447313e276f6b9a2764bfc750190c966a","baseVersion":"0.23.4","displayVersion":"0.23.4","source":"commit-build","updateMechanism":"external"}' > "$project/install-stamp.json"
UV_NO_CONFIG=1 UV_PYTHON_DOWNLOADS=never "$uv" sync --project "$project" --frozen --no-dev --no-install-project --python "$(command -v python3.14)"
cat > "$VIBE_OUT/bin/hermes" <<'LAUNCH'
#!/bin/sh
set -eu
root=$(CDPATH= cd -- "$(dirname -- "$0")/../lib/hermes" && pwd)
PYTHONPATH="$root${PYTHONPATH:+:$PYTHONPATH}" exec "$root/.venv/bin/python" -m hermes_cli.main "$@"
LAUNCH
chmod 755 "$VIBE_OUT/bin/hermes"
