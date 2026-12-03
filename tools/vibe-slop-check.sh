#!/bin/sh -p
# CI provisions the reviewed script, interpreter, commit, digest and immutable release directory.
set -eu
export PATH=/usr/bin:/bin LC_ALL=C bin=${VIBE_SLOP_TRUSTED_BIN:-}
refuse() { printf '%s\n' "WF-PREREQUISITE-MISSING: $1" >&2; exit 1; }
[ "$#" = 0 ] || { [ "$#" = 2 ] && [ "$1" = --baseline ] && [ -n "$2" ]; } || refuse 'expected [--baseline path]'
case $bin in /*) ;; *) refuse 'absolute reviewed executable required';; esac
[ -f "$bin" ] && [ -x "$bin" ] && [ "$(realpath -e -- "$bin")" = "$bin" ] || refuse 'not a canonical executable'
[ -z "$(find "$bin" -prune -perm /222 -print)" ] || refuse 'writable comparator'
root=$(env -i PATH="$PATH" git rev-parse --show-toplevel) || refuse 'consumer Git root required'
case "$bin" in "$root"|"$root"/*) refuse 'comparator inside candidate tree';; esac
sum=$(sha256sum < "$bin")
[ "${sum%% *}" = "${VIBE_SLOP_TRUSTED_SHA256:-}" ] || refuse 'release digest mismatch'
rev=${VIBE_SLOP_REVIEWED_REVISION:-}
case "$rev" in ''|*[!0-9a-f]*) refuse 'reviewed commit ID required';; esac
[ "${#rev}" = 40 ] || [ "${#rev}" = 64 ] || refuse 'full commit ID required'
exec env -i PATH="$PATH" LC_ALL=C HOME=/nonexistent GIT_CONFIG_NOSYSTEM=1 GIT_CONFIG_GLOBAL=/dev/null VIBE_SLOP_TRUSTED_BIN="$bin" VIBE_SLOP_REVIEWED_REVISION="$rev" /bin/sh -p -c 'exec "$VIBE_SLOP_TRUSTED_BIN" workflow slop --auto-control enforce-ratchet "$@"' slop "$@"
