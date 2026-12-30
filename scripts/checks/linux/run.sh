#!/usr/bin/env bash
# Chạy trong container của Dockerfile bên cạnh: gõ cùng các ca trên X11 rồi trên Wayland.
set -uo pipefail
cd "$(dirname -- "${BASH_SOURCE[0]}")"

failed=0
for screen in x11 wayland; do
    echo "== $screen"
    export HOME="/tmp/$screen" XDG_RUNTIME_DIR="/tmp/$screen/run"
    mkdir -p "$XDG_RUNTIME_DIR" && chmod 700 "$XDG_RUNTIME_DIR"
    timeout 180 dbus-run-session -- "./$screen.sh" 2>"$HOME/log" || {
        failed=1
        echo "-- log"
        grep -v 'dbus-daemon\|SpiRegistry' "$HOME/log" | tail -20
    }
done
exit $failed
