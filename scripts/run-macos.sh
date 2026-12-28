#!/usr/bin/env bash
# Build Gõ Rush cho macOS thành target/GoRush.app rồi mở. Chỉ để làm việc trên máy này, bản phát hành thì dùng
# scripts/package-macos.sh.
#
# Phải là .app: chạy trần từ Terminal thì macOS đòi quyền Trợ năng cho Terminal chứ không phải cho Gõ Rush.
# Quyền gắn với đúng bản đã ký, nên build ra bản khác thì phải tắt rồi bật lại Gõ Rush trong Cài đặt hệ thống.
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
version="$(sed -n 's/^version = "\(.*\)"/\1/p' crates/macos/Cargo.toml | head -1)"

mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
sed "s/{version}/$version/" crates/macos/res/Info.plist > "$plist.new"
# Không đổi gì thì không ký lại, để giữ quyền đã cấp
if ! cmp -s target/release/gorush-macos target/GoRush.built || ! cmp -s "$plist.new" "$plist" ||
    ! cmp -s "$icon" "$app_icon"; then
    if pgrep -qf "$PWD/$exe"; then
        rm "$plist.new"
        echo "Gõ Rush đang chạy. Thoát từ biểu tượng trên thanh menu rồi chạy lại lệnh này." >&2
        exit 1
    fi
    mv "$plist.new" "$plist"
    cp "$icon" "$app_icon"
    rm -f "$exe"
    cp target/release/gorush-macos "$exe"
    codesign --force --sign - "$app"
    cp target/release/gorush-macos target/GoRush.built
    echo "Bản mới: $app (cần cấp lại quyền Trợ năng)"
else
    rm "$plist.new"
fi
[[ "${1:-}" == "--no-open" ]] || open "$app"
