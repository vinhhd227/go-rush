#!/usr/bin/env bash
set -euo pipefail
unset DISPLAY
export GDK_BACKEND=wayland WLR_BACKENDS=headless WLR_LIBINPUT_NO_DEVICES=1 WLR_RENDERER=pixman
printf 'xwayland disable\noutput HEADLESS-1 resolution 800x600\n' > "$HOME/sway"
sway -c "$HOME/sway" &
for _ in $(seq 50); do
    socket="$(find "$XDG_RUNTIME_DIR" -name 'wayland-?' | head -1)"
    [[ -n "$socket" ]] && break
    sleep 0.1
done
export WAYLAND_DISPLAY="${socket##*/}"
./typing.sh wtype
