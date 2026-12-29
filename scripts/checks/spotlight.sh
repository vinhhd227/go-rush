#!/usr/bin/env bash
# Gõ thử tự động trong Spotlight rồi đọc lại chữ trong ô, từ 250 xuống 15 ms mỗi phím.
# Cần như scripts/checks/typing.sh. Đừng chạm bàn phím và chuột trong chừng 1 phút.
#
# Dùng: scripts/checks/spotlight.sh
set -euo pipefail
cd "$(dirname -- "${BASH_SOURCE[0]}")/../.."

app="$PWD/target/GoRush.app"
[[ -d "$app" ]] || { echo "Chưa có $app. Chạy scripts/run-macos.sh --no-open trước." >&2; exit 1; }
if others="$(pgrep -lx 'GoRush|GoNhanh|OpenKey|EVKey|UniKey|GoTiengViet')"; then
    printf 'Thoát các bộ gõ này trước:\n%s\n' "$others" >&2
    exit 1
fi

work="$(mktemp -d)"
trap 'pkill -f "$app/Contents/MacOS/GoRush" 2>/dev/null || true; rm -rf "$work"' EXIT
touch "$work/settings.toml" "$work/out"
open -n --env GORUSH_SETTINGS="$work/settings.toml" --env GORUSH_TEST_INPUT=1 "$app"
sleep 3
open -n -W --stdout "$work/out" --stderr "$work/out" "$app" --args --check-spotlight
cat "$work/out"
grep -q '^0 chỗ sai$' "$work/out"
