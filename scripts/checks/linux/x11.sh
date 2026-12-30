#!/usr/bin/env bash
set -euo pipefail
export DISPLAY=:9 GDK_BACKEND=x11
Xvfb :9 -noreset -screen 0 800x600x24 &
sleep 1
openbox &
sleep 1
./typing.sh xdotool
