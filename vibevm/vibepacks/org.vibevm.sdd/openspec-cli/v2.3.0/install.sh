#!/bin/sh
set -eu
: "${VIBE_SOURCES:?missing sources}" "${VIBE_OUT:?missing output}"

tarball=$(find "$VIBE_SOURCES/source" -type f -name '*.tgz' -print | head -n 1)
[ -n "$tarball" ] || { printf '%s\n' 'Missing verified OpenSpec tarball' >&2; exit 1; }

command -v node >/dev/null || { printf '%s\n' 'OpenSpec 2.3.0 requires Node.js >= 22.20.0 on PATH' >&2; exit 1; }
command -v npm >/dev/null || { printf '%s\n' 'OpenSpec 2.3.0 installation requires npm on PATH' >&2; exit 1; }
node -e '
const [maj, min] = process.versions.node.split(".").map(Number);
if (maj < 22 || (maj === 22 && min < 20)) process.exit(1);
' || { printf '%s\n' 'OpenSpec 2.3.0 requires Node.js >= 22.20.0' >&2; exit 1; }

lib="$VIBE_OUT/lib/openspec"
mkdir -p "$lib" "$VIBE_OUT/bin"
printf '%s\n' '{"name":"vibe-openspec-cli-root","private":true}' > "$lib/package.json"

npm install --prefix "$lib" --omit=dev --no-audit --no-fund --ignore-scripts "$tarball"

cat > "$VIBE_OUT/bin/openspec" <<'LAUNCH'
#!/bin/sh
set -eu
root=$(CDPATH= cd -- "$(dirname -- "$0")/../lib/openspec" && pwd)
exec node "$root/node_modules/@fission-ai/openspec/bin/openspec.js" "$@"
LAUNCH
chmod 755 "$VIBE_OUT/bin/openspec"
