#!/usr/bin/env bash
# Đóng gói bản phát hành macOS, phiên bản lấy trong crates/macos/Cargo.toml:
#   target/dist/<phiên bản>/GoRush-<phiên bản>-macos.dmg    app, hướng dẫn và lối tắt tới Applications
#   target/dist/<phiên bản>/GoRush-<phiên bản>-macos.zip    chỉ có app
# App chạy trên cả Apple silicon và Intel. Chưa có chứng chỉ của Apple nên người tải phải tự bấm cho mở lần đầu. Ký bằng chứng chỉ
# tự ký "GoRush Signing": bản nào cũng phải cùng chứng chỉ này thì cập nhật xong mới giữ được quyền đã cấp.
#
# Dùng: scripts/package-macos.sh
set -euo pipefail
cd "$(dirname -- "${BASH_SOURCE[0]}")/.."

version="$(sed -n 's/^version = "\(.*\)"/\1/p' crates/macos/Cargo.toml | head -1)"
# Đổi chứng chỉ là mọi người dùng phải cấp lại quyền
identity=F4FC3CE36334599323E23CF4A78B3D33CE4074BD
if ! security find-identity -p codesigning | grep -q "$identity"; then
    echo "Keychain chưa có khóa GoRush Signing. Nhập từ bản sao lưu .p12, đừng tạo chứng chỉ mới." >&2
    exit 1
fi
cargo run --quiet -p gorush-app --example third_party -- --check

# Thông báo lỗi của Rust ghi tên tệp nguồn: bỏ thư mục của người build
separator=$'\x1f'
export CARGO_ENCODED_RUSTFLAGS="--remap-path-prefix=$HOME=~${separator}--remap-path-prefix=$PWD=."
export MACOSX_DEPLOYMENT_TARGET
MACOSX_DEPLOYMENT_TARGET="$(plutil -extract LSMinimumSystemVersion raw crates/macos/res/Info.plist)"
exes=()
for target in aarch64-apple-darwin x86_64-apple-darwin; do
    cargo build --release -p gorush-macos --target "$target"
    exes+=("target/$target/release/gorush-macos")
done

files=target/package-macos
app="$files/GoRush.app"
rm -rf "$files"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
lipo -create "${exes[@]}" -output "$app/Contents/MacOS/GoRush"
if grep -qaF "$HOME" "$app/Contents/MacOS/GoRush"; then
    echo "Tệp chạy còn ghi $HOME" >&2
    exit 1
fi
sed "s/{version}/$version/" crates/macos/res/Info.plist > "$app/Contents/Info.plist"
cp crates/macos/res/gorush.icns LICENSE THIRD-PARTY.txt "$app/Contents/Resources/"
codesign --force --sign "$identity" "$app"
codesign --verify --strict -R="identifier \"io.github.vinhhd227.gorush\" and certificate leaf = H\"$identity\"" "$app"

dist="target/dist/$version"
name="GoRush-$version-macos"
mkdir -p "$dist"
rm -f "$dist/$name.dmg" "$dist/$name.zip"
ditto -c -k --keepParent "$app" "$dist/$name.zip"

# Dấu thứ tự byte ở đầu để TextEdit nhận ra UTF-8
{ printf '\xef\xbb\xbf'; sed "s/{version}/$version/" scripts/README-macos.txt; } > "$files/Hướng dẫn.txt"
ln -s /Applications "$files/Applications"
# Cỡ cửa sổ, chỗ đặt biểu tượng và ảnh nền: xem scripts/dmg. DS_Store tìm ảnh nền theo tên ổ đĩa và tên tệp này.
cp assets/dmg/background.tiff "$files/.background.tiff"
cp assets/dmg/DS_Store "$files/.DS_Store"
hdiutil create -quiet -volname "Gõ Rush" -srcfolder "$files" -fs HFS+ -format UDZO "$dist/$name.dmg"
hdiutil verify -quiet "$dist/$name.dmg"
(cd "$dist" && shasum -a 256 "$name.dmg" "$name.zip")
