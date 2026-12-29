#!/usr/bin/env bash
# Build Gõ Rush cho macOS thành target/GoRush.app rồi mở. Chỉ để làm việc trên máy này, bản phát hành thì dùng
# scripts/package-macos.sh.
#
# Phải là .app: chạy trần từ Terminal thì macOS đòi quyền Trợ năng cho Terminal chứ không phải cho Gõ Rush.
# Có chứng chỉ tự ký "GoRush Signing" trong keychain thì macOS nhận ra app qua các bản build, chỉ phải cấp quyền một lần.
# Không có thì ký tạm: quyền gắn với đúng bản đó, build ra bản khác thì phải xóa Gõ Rush khỏi danh sách quyền rồi cấp lại.
#
# Dùng: scripts/run-macos.sh [--no-open]
set -euo pipefail
cd "$(dirname -- "${BASH_SOURCE[0]}")/.."

cargo build --release -p gorush-macos --features check
app=target/GoRush.app
exe="$app/Contents/MacOS/GoRush"
plist="$app/Contents/Info.plist"
icon=crates/macos/res/gorush.icns
app_icon="$app/Contents/Resources/gorush.icns"
identity="$(security find-identity -p codesigning | sed -n 's/.*) \([0-9A-F]*\) "GoRush Signing".*/\1/p' | sed -n 1p)"
version="$(sed -n 's/^version = "\(.*\)"/\1/p' crates/macos/Cargo.toml | head -1)"

mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
sed "s/{version}/$version/" crates/macos/res/Info.plist > "$plist.new"
# Không đổi gì thì không ký lại, để giữ quyền đã cấp
if ! cmp -s target/release/gorush-macos target/GoRush.built || ! cmp -s "$plist.new" "$plist" ||
    ! cmp -s "$icon" "$app_icon" || [[ "$(cat target/GoRush.signed 2>/dev/null)" != "${identity:--}" ]]; then
    if pgrep -qf "$PWD/$exe"; then
        rm "$plist.new"
        echo "Gõ Rush đang chạy. Thoát từ biểu tượng trên thanh menu rồi chạy lại lệnh này." >&2
        exit 1
    fi
    mv "$plist.new" "$plist"
    cp "$icon" "$app_icon"
    rm -f "$exe"
    cp target/release/gorush-macos "$exe"
    codesign --force --sign "${identity:--}" "$app"
    cp target/release/gorush-macos target/GoRush.built
    echo "${identity:--}" > target/GoRush.signed
    if [[ -n "$identity" ]]; then
        echo "Bản mới: $app"
    else
        echo "Bản mới: $app (ký tạm, cần cấp lại quyền Trợ năng)"
    fi
else
    rm "$plist.new"
fi
[[ "${1:-}" == "--no-open" ]] || open "$app"
