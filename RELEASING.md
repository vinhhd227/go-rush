# Phát hành

1. Đổi phiên bản trong `Cargo.toml` của `engine`, `app`, `windows`, `macos`, `linux`, trong `crates/windows/res/gorush.rc` và `crates/linux/res/gorush.xml`.
2. Đóng gói, kết quả nằm ở `target/dist/<phiên bản>`:
   - Windows: chạy `scripts/package.ps1` bằng PowerShell 7, tạo file `.zip` và manifest cho WinGet.
   - macOS: chạy `scripts/package-macos.sh`, tạo file `.dmg` và `.zip`. Cần cả hai target:
     `rustup target add aarch64-apple-darwin x86_64-apple-darwin`.
   - Linux: `docker build --target packages --output target/dist -f scripts/linux/Dockerfile .`, tạo hai file `.deb`. Chạy được từ mọi máy có Docker.
3. Tạo release `v<phiên bản>` trên GitHub, đính kèm `.zip` của Windows, `.dmg` và `.zip` của macOS. Giữ nguyên tên file:
   app tìm bản cập nhật theo đuôi `-win-x64.zip` và `-macos.zip`. `.dmg` dành cho người cài lần đầu. Ghi chú phát hành được hiển thị cho người
   dùng trước khi cập nhật.
4. Gửi thư mục `winget` lên [microsoft/winget-pkgs](https://github.com/microsoft/winget-pkgs).

## Chữ ký macOS

`scripts/package-macos.sh` ký bằng chứng chỉ self-signed `GoRush Signing`, khóa nằm trong keychain của người phát hành và không có trong repo.
macOS nhận ra app qua chứng chỉ này, nên quyền đã cấp được giữ khi cập nhật. Mất khóa hoặc đổi chứng chỉ thì mọi người dùng phải cấp lại quyền,
vì vậy cần có bản sao lưu `.p12`.

## Kiểm tra trên macOS

`scripts/checks/typing.sh` gõ vào một ô chữ riêng, `scripts/checks/spotlight.sh` gõ vào Spotlight. Cả hai cần `target/GoRush.app` đã được cấp quyền.

## Giấy phép thư viện

`THIRD-PARTY.txt` được tạo từ Cargo, không sửa tay. Chạy lại sau khi thay đổi thư viện; script đóng gói sẽ dừng nếu file đã cũ.

```sh
cargo run -p gorush-app --example third_party
```

## Logo và từ điển

- Khi đổi `assets/logo.svg`, cần vẽ lại `crates/windows/res/gorush.ico` và `crates/macos/res/gorush.icns`. Render bằng trình duyệt vì AppKit không
  hỗ trợ hiệu ứng blur trong SVG. Icon macOS đặt logo 824 px giữa khung 1024 px.
- Cửa sổ `.dmg`: ảnh nền và bố cục nằm ở `assets/dmg`, tạo bằng hai script trong `scripts/dmg`. Chỉ chạy lại khi đổi chữ, icon hoặc vị trí.
- Các file `assets/*-small.svg` dùng cho kích thước từ 24 px trở xuống.
- `scripts/count-words.ps1` tạo lại hai file từ điển trong `crates/engine/data`.
