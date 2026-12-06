#!/usr/bin/env bash
# Operator entry from the consumer root; the CLI owns all state transitions.
set -eu
if [[ $# != 2 || -z ${2:-} ]]; then
    printf 'Usage: %s TRACK NONEMPTY-CREATION-KEY\n' "$0" >&2
    exit 2
fi
track=$1
case "$track" in
    bridge|upgrade|deslop|import|adopt) ;;
    *) printf 'Unknown track: %s; choose bridge, upgrade, deslop, import or adopt.\n' "$track" >&2; exit 2 ;;
esac
bin=${VIBE_BIN:-vibe}
for verb in start status next decide diagnose; do
    if ! "$bin" workflow "$verb" --help >/dev/null 2>&1; then
        printf 'Unsupported workflow verb: %s; use a capable binary.\n' "$verb" >&2
        exit 1
    fi
done
"$bin" workflow diagnose
if start=$("$bin" --json workflow start --track "$track" --creation-key "$2"); then
    session=$(printf '%s\n' "$start" | python3 -c '
import json, sys
session = json.load(sys.stdin)["session_id"]
if not isinstance(session, str) or not session.strip():
    sys.exit("Invalid workflow start response: expected a nonempty session_id.")
print(session)')
else
    rc=$?
    printf '%s\nRequested track: %s; required capability: workflow start --track %s.\n' "$start" "$track" "$track" >&2
    exit "$rc"
fi
"$bin" workflow status --session "$session"
"$bin" workflow next --session "$session"
