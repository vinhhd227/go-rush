#!/usr/bin/env bash
# Bật IBus với Gõ Rush rồi để cases.py gõ. Dùng: typing.sh xdotool|wtype
set -euo pipefail
export GTK_IM_MODULE=ibus XMODIFIERS=@im=ibus GORUSH_SETTINGS="$HOME/settings.toml"
cat > "$GORUSH_SETTINGS" <<'TOML'
[[shortcuts]]
trigger = "ko"
text = "không"
TOML
ibus-daemon -drx --panel disable
for _ in $(seq 50); do
    ibus engine gorush 2>/dev/null && break
    sleep 0.2
done
[[ "$(ibus engine)" == gorush ]] || { echo "IBus không mở được Gõ Rush"; exit 1; }
python3 cases.py "$1"
