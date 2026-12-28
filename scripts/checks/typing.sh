#!/usr/bin/env bash
# Gõ thử tự động trên macOS: phím đi đủ đường từ hệ thống, qua Gõ Rush, tới một ô chữ thật.
# Cần: target/GoRush.app (scripts/run-macos.sh --no-open) đã có quyền Trợ năng, bàn phím ABC hoặc U.S.,
# đã thoát mọi bộ gõ, kể cả Gõ Rush. Đừng chạm bàn phím trong chừng 40 giây.
#
# Dùng: scripts/checks/typing.sh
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
cat > "$work/settings.toml" <<'TOML'
[[shortcuts]]
trigger = "dc"
text = "được"
[[shortcuts]]
trigger = "dchi"
text = "Số 1 Đại Cồ Việt, phường Bách Khoa, quận Hai Bà Trưng, Hà Nội"
[[shortcuts]]
trigger = "ko"
text = "không"
TOML

open -n --env GORUSH_SETTINGS="$work/settings.toml" --env GORUSH_TEST_INPUT=1 "$app"
sleep 3
touch "$work/out"
open -n -W --stdout "$work/out" --stderr "$work/out" "$app" --args --check-typing
cat "$work/out"
grep -q '^0 chỗ sai$' "$work/out"
