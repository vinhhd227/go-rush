#!/usr/bin/env bash
# Cấp quyền Trợ năng cho target/GoRush.app trên máy ảo CI, nơi không ai bấm được trong Cài đặt hệ thống.
# Ghi thẳng vào cơ sở dữ liệu quyền của macOS nên chỉ chạy trên máy dùng một lần.
set -euo pipefail
cd "$(dirname -- "${BASH_SOURCE[0]}")/../.."

[[ "${GITHUB_ACTIONS:-}" == true ]] || { echo "Chỉ dành cho máy ảo của GitHub Actions." >&2; exit 1; }

sw_vers
csrutil status
bundle="$(/usr/libexec/PlistBuddy -c 'Print CFBundleIdentifier' target/GoRush.app/Contents/Info.plist)"
for service in kTCCServiceAccessibility kTCCServicePostEvent kTCCServiceListenEvent; do
    sudo sqlite3 '/Library/Application Support/com.apple.TCC/TCC.db' \
        "INSERT OR REPLACE INTO access
            (service, client, client_type, auth_value, auth_reason, auth_version, indirect_object_identifier, flags)
         VALUES ('$service', '$bundle', 0, 2, 4, 1, 'UNUSED', 0);"
done
sudo killall tccd 2>/dev/null || true
echo "Đã cấp quyền cho $bundle"
