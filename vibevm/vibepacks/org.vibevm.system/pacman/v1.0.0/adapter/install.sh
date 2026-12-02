#!/bin/sh
set -u
[ "$#" -gt 0 ] || exit 0
if [ "$(id -u)" -eq 0 ]; then
    exec pacman -S --needed --noconfirm -- "$@"
else
    exec sudo -n -- pacman -S --needed --noconfirm -- "$@"
fi
