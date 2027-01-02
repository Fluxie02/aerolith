#!/bin/sh
# Installs what is needed to build and test wm/. Arch/CachyOS or Debian/Ubuntu.
set -eu
sudo=; [ "$(id -u)" = 0 ] || sudo=sudo
if command -v pacman >/dev/null; then
  $sudo pacman -S --needed --noconfirm rust pkgconf clang mesa libinput seatd libxkbcommon \
    systemd-libs pam libpulse pixman wayland xwayland-satellite inter-font ttf-jetbrains-mono \
    foot wl-clipboard wtype swaylock weston jq
elif command -v apt-get >/dev/null; then
  $sudo apt-get update -qq
  DEBIAN_FRONTEND=noninteractive $sudo apt-get install -y -qq pkg-config clang libwayland-dev \
    libxkbcommon-dev libudev-dev libinput-dev libseat-dev libgbm-dev libegl1-mesa-dev \
    libgles2-mesa-dev libdrm-dev libdisplay-info-dev libpixman-1-dev libsystemd-dev libpam0g-dev libpulse-dev libdbus-1-dev \
    foot wl-clipboard wayland-utils wtype swaylock weston jq xvfb xwayland dbus-x11 fonts-inter fonts-jetbrains-mono >/dev/null
else
  echo "Unknown distribution: install the packages listed in $0 by hand." >&2; exit 1
fi
