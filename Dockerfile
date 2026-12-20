# syntax=docker/dockerfile:1
# Fedora 45 = GNOME 50 SDK: GTK 4.24, libadwaita 1.10, Rust 1.100, and the
# LLVM C++ runtime (libc++, libc++abi, libunwind) the prebuilt static TDLib links against.
FROM registry.fedoraproject.org/fedora:45 AS dev
RUN dnf install -y --setopt=install_weak_deps=False \
      cargo rust rustfmt clippy gcc pkgconf-pkg-config \
      gtk4-devel libadwaita-devel \
      libcxx-devel libcxxabi-devel llvm-libunwind-devel \
      adwaita-icon-theme glycin-loaders adwaita-sans-fonts adwaita-mono-fonts patchelf google-noto-color-emoji-fonts \
      gstreamer1-devel gstreamer1-plugins-base gstreamer1-plugins-good gstreamer1-plugin-libav gstreamer1-plugin-openh264 gstreamer1-plugins-bad-free \
      pipewire-gstreamer \
      mesa-dri-drivers mesa-vulkan-drivers \
      file findutils glibc-common glibc-langpack-en glibc-langpack-uk perf \
      gettext gettext-devel unzip \
 && dnf clean all

# AppImage tooling (make appimage). linuxdeploy only publishes rolling "continuous" builds.
# The AppImages run without FUSE through APPIMAGE_EXTRACT_AND_RUN.
ARG LINUXDEPLOY=https://github.com/linuxdeploy
RUN mkdir -p /opt/linuxdeploy \
 && cd /opt/linuxdeploy \
 && curl -fsSLO $LINUXDEPLOY/linuxdeploy/releases/download/continuous/linuxdeploy-x86_64.AppImage \
 && curl -fsSLO $LINUXDEPLOY/linuxdeploy-plugin-appimage/releases/download/continuous/linuxdeploy-plugin-appimage-x86_64.AppImage \
 && curl -fsSLO https://raw.githubusercontent.com/linuxdeploy/linuxdeploy-plugin-gtk/master/linuxdeploy-plugin-gtk.sh \
 && curl -fsSLO https://raw.githubusercontent.com/linuxdeploy/linuxdeploy-plugin-gstreamer/master/linuxdeploy-plugin-gstreamer.sh \
 && chmod +x /opt/linuxdeploy/*

# Headless Wayland compositor for `make bench`: the layout benchmark resizes a real window
# without opening one on the host session.
RUN dnf install -y --setopt=install_weak_deps=False weston && dnf clean all

# Faster linking: mold through clang, set up in .cargo/config.toml.
RUN dnf install -y --setopt=install_weak_deps=False mold clang && dnf clean all

ENV CARGO_HOME=/cargo \
    CARGO_TARGET_DIR=/cargo-target \
    XDG_DATA_HOME=/data \
    PATH=/opt/linuxdeploy:$PATH \
    APPIMAGE_EXTRACT_AND_RUN=1
WORKDIR /app
CMD ["cargo", "run"]
