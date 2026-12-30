#!/bin/sh
# Chạy trong container của Dockerfile bên cạnh. Dùng: package.sh <thư mục ra>
set -eu

out="$1"
# Git trên Windows đổi cuối dòng. Đây là bản chép trong container, không phải repo.
sed -i 's/\r$//' crates/linux/Cargo.toml crates/linux/res/gorush.xml assets/logo.svg LICENSE THIRD-PARTY.txt
version="$(sed -n 's/^version = "\(.*\)"/\1/p' crates/linux/Cargo.toml | head -1)"
grep -q "<version>$version</version>" crates/linux/res/gorush.xml || {
    echo "crates/linux/res/gorush.xml không ghi phiên bản $version" >&2
    exit 1
}
mkdir -p "$out/$version"

# Thư viện toàn viết bằng Rust, nên trình liên kết của Rust là đủ cho mọi loại máy, và một file chạy được trên mọi bản Linux
export RUSTFLAGS="-Clinker=rust-lld --remap-path-prefix=$HOME=~ --remap-path-prefix=$PWD=."
for machine in amd64:x86_64 arm64:aarch64; do
    target="${machine#*:}-unknown-linux-musl"
    machine="${machine%:*}"
    cargo build --release -p gorush-linux --target "$target"

    files="$(mktemp -d)"
    chmod 755 "$files"
    install -Dm755 "target/$target/release/gorush-ibus" "$files/usr/libexec/gorush-ibus"
    install -Dm644 crates/linux/res/gorush.xml "$files/usr/share/ibus/component/gorush.xml"
    install -Dm644 assets/logo.svg "$files/usr/share/icons/hicolor/scalable/apps/gorush.svg"
    install -Dm644 THIRD-PARTY.txt "$files/usr/share/doc/gorush/THIRD-PARTY.txt"
    install -Dm644 LICENSE "$files/usr/share/doc/gorush/copyright"
    mkdir "$files/DEBIAN"
    # Dấu ~ để bản chính thức được coi là mới hơn bản thử
    cat > "$files/DEBIAN/control" <<EOF
Package: gorush
Version: $(echo "$version" | sed 's/-/~/')
Architecture: $machine
Maintainer: vinhhd227 <vinhhd227@users.noreply.github.com>
Installed-Size: $(du -sk "$files/usr" | cut -f1)
Depends: ibus (>= 1.5.22)
Section: utils
Priority: optional
Homepage: https://github.com/vinhhd227/go-rush
Description: Bộ gõ tiếng Việt cho IBus
 Gõ Telex và VNI, giữ nguyên từ tiếng Anh dựa trên từ điển và các từ đứng trước.
EOF
    dpkg-deb --root-owner-group --build "$files" "$out/$version/GoRush-$version-linux-$machine.deb"
    rm -r "$files"
done
