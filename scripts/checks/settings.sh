#!/usr/bin/env bash
# Chụp mọi trang của cửa sổ cài đặt macOS vào target/checks, với một tệp cài đặt tạm.
# Terminal cần quyền Ghi màn hình (Cài đặt hệ thống > Quyền riêng tư và bảo mật).
#
# Dùng: scripts/checks/settings.sh
set -euo pipefail
cd "$(dirname -- "${BASH_SOURCE[0]}")/../.."

cargo build -q -p gorush-macos
out=target/checks
mkdir -p "$out"
work="$(mktemp -d)"
trap 'kill $(jobs -p) 2>/dev/null || true; rm -rf "$work"' EXIT

cat > "$work/settings.toml" <<'TOML'
[[shortcuts]]
trigger = "dc"
text = "được"
[[shortcuts]]
trigger = "dchi"
text = "Số 1 Đại Cồ Việt, phường Bách Khoa, quận Hai Bà Trưng, thành phố Hà Nội, Việt Nam"
[apps]
"Visual Studio Code" = false
"Zalo" = true
TOML

cat > "$work/window.swift" <<'SWIFT'
import CoreGraphics
let id = Int32(CommandLine.arguments[1])!
let windows = CGWindowListCopyWindowInfo(.optionOnScreenOnly, kCGNullWindowID) as! [[String: Any]]
for window in windows where window["kCGWindowOwnerPID"] as? Int32 == id {
    print(window["kCGWindowNumber"]!)
    break
}
SWIFT
swiftc -o "$work/window" "$work/window.swift"

for page in 0 1 2 3 4; do
    GORUSH_SETTINGS="$work/settings.toml" GORUSH_PAGE=$page target/debug/gorush-macos --settings &
    app=$!
    window=""
    for _ in $(seq 50); do
        window="$("$work/window" "$app")"
        [[ -n "$window" ]] && break
        sleep 0.1
    done
    [[ -n "$window" ]] || { echo "trang $page: không thấy cửa sổ" >&2; exit 1; }
    sleep 0.7
    screencapture -x -o -l"$window" "$out/macos-$page.png"
    kill "$app"
    wait "$app" 2>/dev/null || true
    echo "ok  $out/macos-$page.png"
done
