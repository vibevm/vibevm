#!/bin/sh
set -eu
: "${VIBE_SOURCES:?}" "${VIBE_OUT:?}"
set -- "$VIBE_SOURCES"/wheel/hermes_agent-*.whl
[ "$#" -eq 1 ] && [ -f "$1" ] || { printf '%s\n' 'Expected one verified Hermes wheel' >&2; exit 1; }
wheel=$1
uv=$(find "$VIBE_SOURCES/uv" -type f -name uv -print -quit)
[ -n "$uv" ] || exit 1
python=$(command -v python3.14)
project="$VIBE_OUT/lib/hermes"
mkdir -p "$project" "$VIBE_OUT/bin"
export UV_NO_CONFIG=1 UV_PYTHON_DOWNLOADS=never
"$uv" venv --relocatable --python "$python" "$project/.venv"
"$uv" pip install --python "$project/.venv/bin/python" "$wheel"
"$project/.venv/bin/python" -I -c 'import importlib.metadata as m,json,sys; v=m.version("hermes-agent"); print(json.dumps(dict(baseVersion=v,displayVersion=v,source="pypi-wheel",updateMechanism="external")))' > "$project/install-stamp.json"
cat > "$VIBE_OUT/bin/hermes" <<'LAUNCH'
#!/bin/sh
root=$(CDPATH= cd -- "$(dirname -- "$0")/../lib/hermes" && pwd) || exit 1
exec "$root/.venv/bin/python" -m hermes_cli.main "$@"
LAUNCH
chmod 755 "$VIBE_OUT/bin/hermes"
