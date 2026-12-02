#!/bin/sh
set -u
if [ "$(id -u)" -eq 0 ]; then
    exec pacman -Syu --noconfirm
else
    exec sudo -n -- pacman -Syu --noconfirm
fi
