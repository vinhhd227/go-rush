# Gõ thử bản Linux vào một ô chữ thật, trên màn hình ảo. Chỉ cần Docker, chạy từ thư mục gốc của repo:
#
#   docker build -t gorush-linux-check -f scripts/checks/linux/Dockerfile .
#   docker run --rm gorush-linux-check
FROM rust:1-slim-bookworm AS build
WORKDIR /source
COPY . .
RUN --mount=type=cache,target=/usr/local/cargo/registry --mount=type=cache,target=/source/target \
    cargo build --release -p gorush-linux && cp target/release/gorush-ibus /gorush-ibus

FROM ubuntu:24.04
ENV DEBIAN_FRONTEND=noninteractive LANG=C.UTF-8
RUN apt-get update && apt-get install -y --no-install-recommends \
        dbus dbus-x11 xvfb xdotool x11-xkb-utils openbox sway wtype \
        ibus ibus-gtk3 dconf-gsettings-backend gsettings-desktop-schemas \
        python3-gi gir1.2-gtk-3.0 at-spi2-core fonts-dejavu-core \
    && rm -rf /var/lib/apt/lists/*
COPY --from=build /gorush-ibus /usr/libexec/gorush-ibus
COPY crates/linux/res/gorush.xml /usr/share/ibus/component/gorush.xml
COPY scripts/checks/linux/ /check/
# Windows không giữ quyền chạy của file
RUN chmod +x /check/*.sh
WORKDIR /check
CMD ["./run.sh"]
