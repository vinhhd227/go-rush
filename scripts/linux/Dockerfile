# Đóng gói và gõ thử bản Linux. Chỉ cần Docker, chạy từ thư mục gốc của repo.
#
# Đóng gói, ra target/dist/<phiên bản>/GoRush-<phiên bản>-linux-<máy>.deb cho amd64 và arm64:
#
#   docker build --target packages --output target/dist -f scripts/linux/Dockerfile .
#
# Cài gói đó rồi gõ thử vào một ô chữ thật, trên màn hình ảo X11 và Wayland:
#
#   docker build -t gorush-linux-check -f scripts/linux/Dockerfile .
#   docker run --rm gorush-linux-check
#
# Thêm --build-arg SYSTEM=debian:12 để thử trên bản Linux khác.
ARG SYSTEM=ubuntu:24.04

FROM rust:1-slim-bookworm AS build
RUN rustup target add x86_64-unknown-linux-musl aarch64-unknown-linux-musl
WORKDIR /source
COPY . .
RUN --mount=type=cache,target=/usr/local/cargo/registry --mount=type=cache,target=/source/target \
    sh scripts/linux/package.sh /packages

FROM scratch AS packages
COPY --from=build /packages /

FROM $SYSTEM AS check
ENV DEBIAN_FRONTEND=noninteractive LANG=C.UTF-8
RUN apt-get update && apt-get install -y --no-install-recommends \
        dbus dbus-x11 xvfb xdotool x11-xkb-utils openbox sway wtype procps \
        ibus ibus-gtk3 dconf-gsettings-backend gsettings-desktop-schemas \
        python3-gi gir1.2-gtk-3.0 at-spi2-core fonts-dejavu-core
COPY --from=build /packages /packages
RUN apt-get install -y --no-install-recommends /packages/*/*-"$(dpkg --print-architecture)".deb
COPY scripts/linux/check/ /check/
# Windows không giữ quyền chạy của file
RUN chmod +x /check/*.sh && useradd --create-home tester
USER tester
WORKDIR /check
CMD ["./run.sh"]
