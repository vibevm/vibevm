#!/bin/sh
set -u
: "${VIBE_ECOSYSTEM_LIST:?the list verb is run by vibe, which names the answer file}"
exec pacman -Qqe >"$VIBE_ECOSYSTEM_LIST"
