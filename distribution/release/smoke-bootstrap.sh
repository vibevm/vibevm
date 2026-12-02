#!/usr/bin/env sh
# Smoke one built vibe bootstrap: init a scratch project, install the wal flow
# from a local registry, and require the tree to list it.
# usage: smoke-bootstrap.sh <bootstrap-path> <registry-dir>
set -eu

if [ "$#" -ne 2 ]; then
    printf '%s\n' 'usage: smoke-bootstrap.sh <bootstrap-path> <registry-dir>' >&2
    exit 2
fi
vibe=$1
registry=$2
if [ ! -f "$vibe" ]; then
    printf 'smoke-bootstrap: bootstrap not found: %s\n' "$vibe" >&2
    exit 2
fi
case $vibe in
    /*) ;;
    *) vibe=$PWD/$vibe ;;
esac
chmod 0755 "$vibe"

work=$(mktemp -d "${TMPDIR:-/tmp}/vibevm-smoke.XXXXXX")
cleanup() {
    rm -rf -- "$work"
}
trap cleanup 0 HUP INT TERM
project=$work/project
settings=$work/settings
mkdir -- "$project" "$settings"

VIBE_SETTINGS=$settings "$vibe" init --path "$project" --no-registry --no-progress || {
    status=$?
    printf 'smoke-bootstrap: init failed (exit %s)\n' "$status" >&2
    exit 1
}
VIBE_SETTINGS=$settings "$vibe" install flow:org.vibevm.world/wal --path "$project" \
    --registry "$registry" --assume-yes --no-progress || {
    status=$?
    printf 'smoke-bootstrap: install failed (exit %s)\n' "$status" >&2
    exit 1
}
VIBE_SETTINGS=$settings "$vibe" tree --path "$project" --plain > "$work/tree.txt" || {
    status=$?
    printf 'smoke-bootstrap: tree failed (exit %s)\n' "$status" >&2
    exit 1
}
if ! grep -F 'org.vibevm.world/wal' "$work/tree.txt"; then
    printf '%s\n' 'smoke-bootstrap: tree does not list org.vibevm.world/wal' >&2
    exit 1
fi
printf '%s\n' 'smoke-bootstrap: ok'
