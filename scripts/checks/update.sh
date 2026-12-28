#!/usr/bin/env bash
# Thử mọi trường hợp cập nhật trên macOS với một máy chủ giả trên máy này. Dùng bundle ID và tệp cài đặt riêng, không
# đụng tới Gõ Rush đang dùng. Cửa sổ thử tự hiện rồi tự đóng; ảnh chụp ở target/checks.
#
# Dùng: scripts/checks/update.sh
set -euo pipefail
cd "$(dirname -- "${BASH_SOURCE[0]}")/../.."

port=8123
GORUSH_TEST_RELEASES="http://localhost:$port/releases" \
    cargo build -q --release -p gorush-macos --features check --target-dir target/update-test
work="$(cd "$(mktemp -d)" && pwd -P)"
app="$work/app/GoRush.app"
exe="$app/Contents/MacOS/GoRush"
export GORUSH_SETTINGS="$work/data/settings.toml"
stop() { pkill -f "$work/app/" 2>/dev/null || true; }
trap 'stop; kill $(jobs -p) 2>/dev/null || true; rm -rf "$work"' EXIT
mkdir -p "$work/data" "$work/app" "$work/new" "$work/www" target/checks

current="$(sed -n 's/^version = "\(.*\)"/\1/p' crates/macos/Cargo.toml | head -1)"
next=99.0.0-beta.1
make_app() { # thư mục, phiên bản
    mkdir -p "$1/GoRush.app/Contents/MacOS"
    cp target/update-test/release/gorush-macos "$1/GoRush.app/Contents/MacOS/GoRush"
    sed -e "s/{version}/$2/" -e 's/vinhhd227\.gorush</vinhhd227.gorush.check</' \
        -e 's|^</dict>|    <key>NSAppTransportSecurity</key><dict><key>NSAllowsLocalNetworking</key><true/></dict>\n</dict>|' \
        crates/macos/res/Info.plist > "$1/GoRush.app/Contents/Info.plist"
    codesign --force --sign - "$1/GoRush.app" 2>/dev/null
}
reset_app() { stop; rm -rf "$work/app"; mkdir "$work/app"; make_app "$work/app" "$current"; }
version_of() { plutil -extract CFBundleShortVersionString raw "$app/Contents/Info.plist"; }
serve() { # phiên bản, mã băm
    cat > "$work/www/releases" <<JSON
[{"tag_name":"v$1","body":"## Có gì mới\n\n- **Tự cập nhật** trên macOS","draft":false,"prerelease":true,"assets":[
{"name":"GoRush-$1-macos.dmg","browser_download_url":"http://localhost:$port/none","digest":"sha256:$2"},
{"name":"GoRush-$1-macos.zip","browser_download_url":"http://localhost:$port/new.zip","digest":"sha256:$2"}]}]
JSON
}
wrong=0
check() { # tên, lệnh
    local name="$1"
    shift
    if "$@"; then echo "ok   $name"; else echo "SAI  $name"; wrong=$((wrong + 1)); fi
}
run() { # nút, tham số; ghi những gì cửa sổ nói vào $said
    GORUSH_PRESS="$1" "$exe" "$2" > "$work/said" 2>&1 &
    local id=$!
    for _ in $(seq 300); do
        kill -0 "$id" 2>/dev/null || break
        sleep 0.1
    done
    if kill "$id" 2>/dev/null; then echo "     (không tự đóng)"; fi
    wait "$id" 2>/dev/null || true
    said="$(cat "$work/said")"
}
says() { [[ "$said" == *"$1"* ]]; }
silent() { [[ -z "$said" ]]; }
is_version() { [[ "$(version_of)" == "$1" ]]; }
typing() { pgrep -f "$exe --updated" > /dev/null; }
only_the_app() { [[ "$(ls -A "$work/app")" == GoRush.app ]]; }

(cd "$work/www" && exec python3 -m http.server "$port" --bind localhost > /dev/null 2>&1) &
make_app "$work/new" "$next"
ditto -c -k --keepParent "$work/new/GoRush.app" "$work/www/new.zip"
hash="$(shasum -a 256 "$work/www/new.zip" | cut -d' ' -f1)"
reset_app
sleep 1

serve "$current" "$hash"
run later --update
check "đang dùng bản mới nhất" says "bản mới nhất, $current"

serve "$next" "$hash"
run later --update
check "báo bản mới kèm thay đổi" says "Có bản $next"
check "thay đổi không còn Markdown" says "• Tự cập nhật trên macOS"
check "để sau: chưa thay gì" is_version "$current"
run later --check-update
check "tự kiểm tra: im lặng vì hôm nay đã hỏi" silent
echo 'last = 0' > "$work/data/update.toml"
run skip --check-update
check "tự kiểm tra: báo bản mới" says "Có bản $next"
check "nhớ bản đã bỏ qua" grep -q "skipped = \"$next\"" "$work/data/update.toml"
printf 'last = 0\nskipped = "%s"\n' "$next" > "$work/data/update.toml"
run later --check-update
check "tự kiểm tra: im lặng với bản đã bỏ qua" silent

serve "$next" "$(printf '0%.0s' $(seq 64))"
run install --update
check "từ chối tệp bị đổi" says "không đúng bản gốc"
check "từ chối tệp bị đổi: chưa thay gì" is_version "$current"
serve 99.0.0-beta.2 "$hash"
run install --update
check "từ chối tệp của phiên bản khác" says "không phải bản đã báo"
rm "$work/www/releases"
run later --update
check "báo lỗi máy chủ" says "máy chủ trả lời 404"

serve "$next" "$hash"
chmod 555 "$work/app"
run later --update
check "thư mục không ghi được: chỉ sang trang tải" says "không tự thay được"
chmod 755 "$work/app"

run install --update
check "cài khi chưa mở bộ gõ" is_version "$next"
check "không mở bộ gõ nếu trước đó không chạy" bash -c "! pgrep -f '$exe' > /dev/null"
check "không để lại gì" only_the_app

reset_app
open -n --env GORUSH_SETTINGS="$GORUSH_SETTINGS" "$app"
"$exe" --settings > /dev/null 2>&1 &
settings=$!
sleep 2
run install --update
sleep 2
check "cài khi đang gõ" is_version "$next"
check "bộ gõ bản mới tự mở lại" typing
check "cửa sổ cài đặt cũ tự đóng" bash -c "! kill -0 $settings 2>/dev/null"
check "chỉ còn một bộ gõ" test "$(pgrep -f "$exe" | wc -l | tr -d ' ')" = 1
check "không để lại gì" only_the_app
check "chữ ký bản mới còn nguyên" codesign --verify --strict "$app"
echo "$wrong chỗ sai"
[[ "$wrong" == 0 ]]
